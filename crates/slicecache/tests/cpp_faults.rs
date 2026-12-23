//! Faults of slicecache on the C/C++ launcher path: a stopped, slow or full slicecache. Each test
//! checks four things: the compile or the build exits with 0, each object is byte-equal to the
//! object of a plain compile with the same flags, a sign shows that the fault fired, and, for a
//! slow fault, the compile ends inside a time limit.

mod common;

use common::cpp::{CppSandbox, pid_on, prefix_maps, slow_compiler};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The number of C sources of the parallel build: 4 batches of `make -j4`.
const SOURCES: usize = 16;

/// A project at `root` with an empty `.git`, `SOURCES` C files in `src/` (the first one returns
/// `__FILE__`), and a Makefile that compiles them with `CC = <linked sccache> <compiler>`.
fn parallel_project(root: &Path, compiler: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    for n in 0..SOURCES {
        let body = if n == 0 {
            "const char *f0(void) { return __FILE__; }\n".to_owned()
        } else {
            format!("int f{n}(int x) {{ return x * {n} + {}; }}\n", n * n)
        };
        std::fs::write(root.join(format!("src/s{n:02}.c")), body).unwrap();
    }
    let makefile = format!(
        "CC = {} {}\nCFLAGS = -g\nOBJS = $(patsubst %.c,%.o,$(wildcard src/*.c))\n\
         all: $(OBJS)\n%.o: %.c\n\t$(CC) $(CFLAGS) -c $< -o $@\n\
         clean:\n\trm -f $(OBJS)\n",
        env!("CARGO_BIN_EXE_sccache"),
        compiler.display(),
    );
    std::fs::write(root.join("Makefile"), makefile).unwrap();
}

/// Compile `source` (relative to `root`) with plain `cc` in `root`, with `flags`, the maps of
/// slicecache and `-o <output>`. Returns the object.
fn reference(cache: &CppSandbox, root: &Path, flags: &[&str], source: &str, out: &str) -> Vec<u8> {
    let mut c = cache.command("cc", root);
    c.args(flags).args(["-c", source]).args(prefix_maps(root));
    let done = c.args(["-o", out]).output().unwrap();
    let stderr = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "cc {source}: {stderr}");
    std::fs::read(root.join(out)).unwrap()
}

/// Each object of the parallel build is byte-equal to its reference.
fn objects_are_right(cache: &CppSandbox, root: &Path) {
    std::fs::create_dir_all(root.join("ref")).unwrap();
    for n in 0..SOURCES {
        let (source, object) = (format!("src/s{n:02}.c"), format!("src/s{n:02}.o"));
        let wanted = reference(cache, root, &["-g"], &source, &format!("ref/s{n:02}.o"));
        let got = std::fs::read(root.join(&object)).unwrap();
        assert!(
            got == wanted,
            "{object} differs from a compile without the cache"
        );
    }
}

/// The lines of the marker file of the slow compiler.
fn lines(marker: &Path) -> usize {
    std::fs::read_to_string(marker).map_or(0, |t| t.lines().count())
}

/// Poll `done` every 50 ms for at most `limit`. Panics with `what` at the limit.
fn poll(limit: Duration, what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "{what} after {limit:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Run `make -j4` in `root` and return its stderr. `during` runs while make runs. The build must
/// exit with 0 in at most 120 s.
fn make(cache: &CppSandbox, root: &Path, during: impl FnOnce(&mut std::process::Child)) -> String {
    let mut c = cache.command("make", root);
    let mut child = c
        .arg("-j4")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A reader thread, so that a full pipe cannot block make.
    let mut pipe = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = pipe.read_to_string(&mut text);
        text
    });
    during(&mut child);
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("make takes more than 120 s");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let stderr = reader.join().unwrap();
    assert!(status.success(), "make failed: {stderr}");
    stderr
}

#[test]
fn a_server_killed_during_a_parallel_build_does_not_stop_it() {
    let cache = CppSandbox::new();
    let root = cache.path("proj");
    let marker = cache.path("compiles");
    let slow = slow_compiler(&cache.path("slow"), &marker, 2);
    parallel_project(&root, &slow);
    let socket = cache.store().join("daemon.sock");
    let stderr = make(&cache, &root, |child| {
        // The first put shows a server that uses the store. Then wait for a compile that starts
        // after it, and kill the server while that compile runs.
        poll(Duration::from_secs(60), "no put", || {
            assert!(child.try_wait().unwrap().is_none(), "make ended first");
            cache.stats()["puts"].as_u64().is_some_and(|n| n >= 1)
        });
        let before = lines(&marker);
        poll(Duration::from_secs(30), "no new compile", || {
            lines(&marker) > before
        });
        let pid = pid_on(&socket).expect("the server has the store socket");
        let killed = Command::new("kill").args(["-9", &pid.to_string()]).status();
        assert!(killed.unwrap().success());
    });
    // The client of the compile that the server ran lost its server and compiled locally.
    assert!(stderr.contains("compiling locally"), "{stderr}");
    objects_are_right(&cache, &root);

    // The next server uses the store again.
    let hits = cache.wait_at_least("puts", 1)["hits"].as_u64().unwrap();
    let clean = cache.command("make", &root).arg("clean").status();
    assert!(clean.unwrap().success());
    make(&cache, &root, |_| {});
    cache.wait_at_least("hits", hits + 1);
    objects_are_right(&cache, &root);
}

/// A project at `root` with an empty `.git` and `src/<name>`, which holds `body`.
fn one_file(root: &Path, name: &str, body: &str) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src").join(name), body).unwrap();
}

const A: &str = "int a(int x) { return x + 1; }\n";

/// `sccache cc -g -c src/a.c -o a.o` in a new project, then the object must equal the reference.
/// Returns the stderr of the compile.
fn compile_a(cache: &CppSandbox) -> String {
    let root = cache.path("proj");
    one_file(&root, "a.c", A);
    let out = cache.cc(&root, "cc", &["-g", "-c", "src/a.c", "-o", "a.o"]);
    let wanted = reference(cache, &root, &["-g"], "src/a.c", "ref.o");
    assert!(std::fs::read(root.join("a.o")).unwrap() == wanted);
    String::from_utf8(out.stderr).unwrap()
}

/// `--show-stats` gives no store and the `reason`.
fn has_no_store(cache: &CppSandbox, reason: &str) {
    let shown = cache.show_stats();
    assert!(shown.contains("slicecache: none, because"), "{shown}");
    assert!(shown.contains(reason), "{shown}");
}

#[test]
fn a_store_that_slicecache_daemon_has_does_not_stop_a_compile() {
    let cache = CppSandbox::new();
    // After the sandbox, so that it ends first and teardown gets the lock.
    let _daemon = cache.sandbox.store("store").start();
    compile_a(&cache);
    has_no_store(&cache, "another slicecache daemon");
}

#[test]
fn a_store_folder_that_others_can_open_does_not_stop_a_compile() {
    let cache = CppSandbox::new();
    std::fs::create_dir(cache.store()).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(cache.store(), mode).unwrap();
    compile_a(&cache);
    has_no_store(&cache, "chmod 700");
}

#[test]
fn a_compile_runs_locally_when_no_server_can_start() {
    let mut cache = CppSandbox::new();
    // sccache makes a socket in the temp folder to wait for its server.
    cache.env("TMPDIR", "/no/such/folder");
    let stderr = compile_a(&cache);
    assert!(stderr.contains("compiling locally"), "{stderr}");
}

#[test]
fn with_the_path_swap_and_no_server_a_program_finds_its_data() {
    let mut cache = CppSandbox::new();
    cache
        .env("SLICECACHE_CPP_PATH_SWAP", "all")
        .env("TMPDIR", "/no/such/folder");
    let root = cache.path("proj");
    one_file(
        &root,
        "p.c",
        "#include <stdio.h>\nint main(void) { puts(DATA_DIR); return 0; }\n",
    );
    std::fs::create_dir_all(root.join("data")).unwrap();
    let data = format!("{}/data", root.display());
    let define = format!("-DDATA_DIR=\"{data}\"");
    // An absolute source, as CMake gives it: with a relative one and no PWD, the hook sees only
    // the real spelling of the root (/private/tmp on macOS), and does not swap the define.
    let source = format!("{}/src/p.c", root.display());
    let out = cache.cc(&root, "cc", &["-g", &define, "-c", &source, "-o", "p.o"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("compiling locally"), "{stderr}");
    let link = cache.command("cc", &root).args(["p.o", "-o", "p"]).status();
    assert!(link.unwrap().success());
    let printed = cache
        .command(root.join("p"), Path::new("/"))
        .output()
        .unwrap();
    assert!(printed.status.success());
    let printed = String::from_utf8(printed.stdout).unwrap();
    let printed = printed.trim_end();
    // The swap fired: the program has the padded spelling of the root, not the define.
    assert_ne!(printed, data, "no path swap");
    let folder = std::fs::canonicalize(printed).unwrap();
    assert_eq!(folder, std::fs::canonicalize(root.join("data")).unwrap());
}

#[test]
fn a_full_store_does_not_stop_a_compile_and_stores_nothing() {
    let mut cache = CppSandbox::new();
    cache.env("SLICECACHE_MAX_STORE_BYTES", "1");
    compile_a(&cache);
    let stats = cache.wait_at_least("refused", 1);
    assert_eq!(stats["entries"], 0, "{stats}");
    // The same compile again is no hit.
    std::fs::remove_file(cache.path("proj/a.o")).unwrap();
    let root = cache.path("proj");
    cache.cc(&root, "cc", &["-g", "-c", "src/a.c", "-o", "a.o"]);
    let stats = cache.wait_at_least("refused", 2);
    assert_eq!((&stats["hits"], &stats["entries"]), (&0.into(), &0.into()));
    let wanted = std::fs::read(root.join("ref.o")).unwrap();
    assert!(std::fs::read(root.join("a.o")).unwrap() == wanted);
}
