//! Faults of slicecache on the ccache path: a stopped, slow or full slicecache, with real ccache
//! (4.13 or later), the storage helper `ccache-storage-slicecache` and the store owner. Each test
//! checks four things: the compile or the build exits with 0, each object is byte-equal to a
//! compile of the same line with no cache, a counter of ccache or of the store shows that the
//! fault fired, and, for a slow fault, the wait ends inside a time limit (for a put, by the
//! clock of ccache in its log, because on a busy machine the test itself sees the end late).

mod common;

use common::cpp::{
    CppSandbox, GET_DEADLINE, JOBS, Paused, connects, get_wait, held_compiler, lines, log_wait,
    make, pid_on, poll, wait_for_listener, warm_up,
};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const HELPER: &str = env!("CARGO_BIN_EXE_ccache-storage-slicecache");

/// ccache waits this long for each answer of a helper (its default `data-timeout`), and then
/// counts `remote_storage_timeout`. A time limit on a get uses the clock of ccache
/// ([`get_wait`]), not the time of the whole compile: at load 340 a compile with a 5 s wait for
/// the owner took 18.7 s.
const DATA_TIMEOUT: Duration = Duration::from_secs(10);

/// A sandbox for ccache through the helper of this build, with a ccache log. `None` when the
/// test skips (no ccache 4.13 or later). The setup of `tests/ccache.rs`, which keeps its own
/// copy private.
fn sandbox() -> Option<CppSandbox> {
    let mut cache = CppSandbox::new().with_ccache();
    if !cache.ccache_ready() {
        return None;
    }
    let log = cache.path("ccache.log");
    cache.env("CCACHE_LOGFILE", log);
    // The owner writes the stage times of each request (the helper passes it on), for a fault.
    cache.env("SLICECACHE_TIMINGS", cache.path("timings.jsonl"));
    // ccache makes the endpoint of the helper in `$XDG_RUNTIME_DIR/ccache-tmp`, else in
    // /tmp/ccache-tmp-<uid>, which all ccache runs of the user share. In the sandbox, the test
    // knows that the process on it is the helper of this test.
    let run = cache.path("run");
    std::fs::create_dir(&run).unwrap();
    cache.env("XDG_RUNTIME_DIR", run);
    cache.use_ccache_helper(Path::new(HELPER));
    // The default mode, lazy: a put does not wait for the sync of the store. In immediate mode a
    // put waits for a flush of the disk; while other processes flush the same disk, that took up
    // to 3.4 s (two flushes) in .planning/debug/timings-and-put-stall-under-load.md, and a
    // first write could pass the 8 s of the helper. No test here needs a put that is durable
    // before its ack.
    cache.env("SLICECACHE_DURABILITY", "lazy");
    // A first start of a new program file can take longer than the 10 s of ccache on macOS.
    warm_up(Path::new(HELPER));
    warm_up(&Path::new(HELPER).with_file_name("sccache"));
    Some(cache)
}

/// Start the store owner (the sccache server of the sandbox store), wait until it serves ccache
/// frames, and return its PID.
fn start_owner(cache: &CppSandbox) -> u32 {
    cache.start_server();
    // The server opens the store first, then binds the CRSH socket and then `daemon.sock`
    // (sccache_main.rs, `open`); a loaded machine can take seconds. Wait for a process on the
    // socket, not for the file: a server that ended leaves its socket files.
    let daemon = cache.store().join("daemon.sock");
    wait_for_listener(
        &daemon,
        Duration::from_secs(60),
        "the owner has no store socket",
    )
}

/// A counter of `ccache --print-stats`. It never asks the helper or the owner, so a test can
/// read it while the owner is paused.
fn stat(cache: &CppSandbox, name: &str) -> u64 {
    cache.ccache_stats().get(name).copied().unwrap_or(0)
}

/// A project in the sandbox with the C files `src/<name>.c` for each of `names`.
fn project(cache: &CppSandbox, names: &[&str]) -> PathBuf {
    let root = cache.path("proj");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("ref")).unwrap();
    for (n, name) in names.iter().enumerate() {
        let body = format!("int {name}(int x) {{ return x * {n} + {}; }}\n", n * n);
        std::fs::write(root.join(format!("src/{name}.c")), body).unwrap();
    }
    root
}

/// A compile of `src/<name>.c` in `root` to `ref/<name>.o` with no cache: through ccache with
/// `compiler`, as the test compiles it, but with no remote storage, an empty cache folder of its
/// own and no lookup (`CCACHE_RECACHE`). Through ccache, because ccache adds flags to the line of
/// a compiler that it knows; GCC writes one of them (`-fdiagnostics-urls=always`) into the debug
/// info.
fn reference(cache: &CppSandbox, root: &Path, compiler: &str, name: &str) -> Command {
    let (source, out) = (format!("src/{name}.c"), format!("ref/{name}.o"));
    let mut c = cache.command("ccache", root);
    c.env_remove("CCACHE_REMOTE_STORAGE")
        .env_remove("CCACHE_REMOTE_ONLY")
        .env_remove("CCACHE_LOGFILE")
        .env("CCACHE_DIR", cache.path("ref-ccache"))
        .env("CCACHE_RECACHE", "1");
    c.args([compiler, "-g", "-c", &source, "-o", &out]);
    c
}

/// Each object `<name>.o` of `names` in `root` is byte-equal to its compile with no cache. The
/// reference compiles run in parallel.
fn objects_are_right(cache: &CppSandbox, root: &Path, compiler: &str, names: &[String]) {
    let children: Vec<_> = names
        .iter()
        .map(|name| {
            let mut c = reference(cache, root, compiler, name);
            let child = c.stdout(Stdio::null()).stderr(Stdio::piped()).spawn();
            (name, child.unwrap())
        })
        .collect();
    for (name, child) in children {
        let done = child.wait_with_output().unwrap();
        assert!(done.status.success(), "reference of {name}: {done:?}");
        let got = std::fs::read(root.join(format!("{name}.o"))).unwrap();
        let wanted = std::fs::read(root.join(format!("ref/{name}.o"))).unwrap();
        assert!(
            got == wanted,
            "{name}.o differs from a compile without the cache"
        );
    }
}

/// The object `<name>.o` in `root` is byte-equal to its compile with no cache.
fn object_is_right(cache: &CppSandbox, root: &Path, compiler: &str, name: &str) {
    objects_are_right(cache, root, compiler, &[name.to_owned()]);
}

/// `ccache <compiler> -g -c src/<name>.c -o <name>.o` in `root`, after the object of an earlier
/// compile is removed. It must pass and give the right object. Returns how long it took.
fn compile(cache: &CppSandbox, root: &Path, compiler: &str, name: &str) -> Duration {
    let (source, object) = (format!("src/{name}.c"), format!("{name}.o"));
    let _ = std::fs::remove_file(root.join(&object));
    let start = Instant::now();
    let out = cache.ccache(root, &[compiler, "-g", "-c", &source, "-o", &object]);
    let took = start.elapsed();
    assert!(out.status.success(), "ccache {compiler} {source}: {out:?}");
    object_is_right(cache, root, compiler, name);
    took
}

/// The log of the helper in the sandbox (empty when there is none).
fn helper_log(cache: &CppSandbox) -> String {
    let log = cache.path("home/.local/state/slicecache/ccache-storage-slicecache.log");
    std::fs::read_to_string(log).unwrap_or_default()
}

/// The text of the ccache log and of the helper log, for a failed assertion.
fn logs(cache: &CppSandbox) -> String {
    let ccache = std::fs::read_to_string(cache.path("ccache.log")).unwrap_or_default();
    let timings = std::fs::read_to_string(cache.path("timings.jsonl")).unwrap_or_default();
    format!(
        "{ccache}\n--- helper log ---\n{}\n--- owner stage times ---\n{timings}",
        helper_log(cache)
    )
}

/// The number of put records in the stage times of the owner.
fn put_records(cache: &CppSandbox) -> usize {
    let timings = std::fs::read_to_string(cache.path("timings.jsonl")).unwrap_or_default();
    timings.matches(r#""op":"put""#).count()
}

/// [`logs`] for a put that should have worked: first a wait of at most 30 s for a put record
/// after the `before` ones. A put that the helper stopped waiting for still ends in the owner,
/// and its record says which stage took the time.
fn put_logs(cache: &CppSandbox, before: usize) -> String {
    let start = Instant::now();
    while put_records(cache) <= before && start.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(200));
    }
    logs(cache)
}

/// How long ccache waited for the put of the entry of `object`, by the clock of ccache: from
/// its log line that stores `object` in the entry to the line of the failed put, in the same
/// ccache process. The first line is just before the put, so the wait is not shorter than this.
/// The two texts are the same in ccache 4.13 and 4.14.4: `Storing {} entry #{} {} ({} bytes){}`
/// in `core/result.cpp` and `Remote storage put failed: {}` in `storage/remote/helper.cpp`.
fn put_wait(log: &str, object: &str) -> Duration {
    let from = format!(" from {object}");
    let stores = |l: &str| l.contains("] Storing ") && l.contains(" entry #") && l.ends_with(&from);
    log_wait(log, stores, "] Remote storage put failed")
}

/// Wait until the owner answers again, and then until the fault memory of the helper (2 s,
/// `FAULT_MEMORY` in `ccache_helper/owner.rs`) is over, plus 1 s.
fn settle(cache: &CppSandbox) {
    poll(Duration::from_secs(30), "the owner does not answer", || {
        !cache.store_stats().is_null()
    });
    std::thread::sleep(Duration::from_secs(3));
}

/// The path works again: a compile of `src/<name>.c` writes to the remote storage, and the same
/// compile again is a remote hit (with `remote_only` there is no local copy).
fn works_again(cache: &CppSandbox, root: &Path, name: &str) {
    settle(cache);
    let writes = stat(cache, "remote_storage_write");
    let puts = put_records(cache);
    compile(cache, root, "cc", name);
    assert!(
        stat(cache, "remote_storage_write") > writes,
        "{}",
        put_logs(cache, puts)
    );
    let hits = stat(cache, "remote_storage_read_hit");
    compile(cache, root, "cc", name);
    assert!(
        stat(cache, "remote_storage_read_hit") > hits,
        "{}",
        logs(cache)
    );
}

/// The sccache config of the servers that the helper starts: 1 ms of wait for the start notice,
/// so that the client of `sccache --start-server` always stops waiting first. The helper gives
/// the server no SCCACHE_CONF (start.rs drops each SCCACHE_ variable), so the server reads the
/// default path in the sandbox HOME: on macOS, and on Linux below XDG_CONFIG_HOME, which the
/// sandbox sets to `home/config`.
fn late_start_notice(cache: &CppSandbox) {
    for folder in [
        "Library/Application Support/Mozilla.sccache",
        "config/sccache",
    ] {
        let folder = cache.path("home").join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("config"), "server_startup_timeout_ms = 1\n").unwrap();
    }
}

/// The helper starts the owner with `sccache --start-server`, whose client waits
/// `server_startup_timeout_ms` (10 s) for the start notice of the server; on a busy machine the
/// start can take longer. The owner must then go on, so that the next compiles reach the store.
/// Before, it ended when it could not send its notice, and each start of the helper gave no
/// owner ('the helper started no server' under load).
#[test]
fn an_owner_whose_start_notice_is_late_serves_the_next_compiles() {
    let Some(cache) = sandbox() else {
        return;
    };
    late_start_notice(&cache);
    let root = project(&cache, &["a", "b"]);
    // It starts the owner, and can be a miss with an error.
    compile(&cache, &root, "cc", "a");
    let daemon = cache.store().join("daemon.sock");
    wait_for_listener(&daemon, Duration::from_secs(120), "no owner has the store");
    settle(&cache);
    let writes = stat(&cache, "remote_storage_write");
    compile(&cache, &root, "cc", "b");
    assert!(
        stat(&cache, "remote_storage_write") > writes,
        "{}",
        logs(&cache)
    );
}

#[test]
fn a_paused_owner_ends_a_get_before_the_data_timeout() {
    let Some(cache) = sandbox() else {
        return;
    };
    let root = project(&cache, &["a", "b", "d"]);
    let pid = start_owner(&cache);
    compile(&cache, &root, "cc", "a");
    assert!(
        stat(&cache, "remote_storage_write") >= 1,
        "{}",
        put_logs(&cache, 0)
    );
    settle(&cache);
    let (errors, timeouts) = (
        stat(&cache, "remote_storage_error"),
        stat(&cache, "remote_storage_timeout"),
    );

    // After the sandbox, so that it ends first and the teardown can stop the owner. While the
    // owner is paused, the test asks only ccache.
    let paused = Paused::new(pid);
    let took = compile(&cache, &root, "cc", "b");
    let log = logs(&cache);
    // The wait by the clock of ccache, not the whole compile: on a busy machine ccache itself
    // is slow. ccache counts a timeout after 10 s.
    let get = get_wait(&log);
    eprintln!("a get with the owner paused: ccache waited {get:?}; the compile took {took:?}");
    assert!(get >= GET_DEADLINE && get < DATA_TIMEOUT, "{get:?}\n{log}");
    assert_eq!(stat(&cache, "remote_storage_timeout"), timeouts, "{log}");
    assert!(stat(&cache, "remote_storage_error") > errors, "{log}");
    assert!(log.contains("did not answer in 5 s"), "{log}");

    drop(paused);
    works_again(&cache, &root, "d");
}

#[test]
fn a_paused_owner_ends_a_put_before_the_data_timeout() {
    let Some(cache) = sandbox() else {
        return;
    };
    let root = project(&cache, &["a", "c", "d"]);
    let marker = cache.path("compiles");
    let hold = cache.path("hold");
    std::fs::write(&hold, "").unwrap();
    let held = held_compiler(&cache.path("held"), &marker, 0, &hold);
    let pid = start_owner(&cache);
    compile(&cache, &root, "cc", "a");
    assert!(
        stat(&cache, "remote_storage_write") >= 1,
        "{}",
        put_logs(&cache, 0)
    );
    settle(&cache);
    let (errors, timeouts) = (
        stat(&cache, "remote_storage_error"),
        stat(&cache, "remote_storage_timeout"),
    );

    let _ = std::fs::remove_file(root.join("c.o"));
    let mut c = cache.command("ccache", &root);
    c.arg(&held).args(["-g", "-c", "src/c.c", "-o", "c.o"]);
    let child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = child.unwrap();
    // The held compiler writes the marker after the gets of ccache, and waits for the hold
    // before it compiles. A pause now falls on the put that comes after the compile.
    poll(Duration::from_secs(30), "no compile", || {
        lines(&marker) >= 1
    });
    let paused = Paused::new(pid);
    std::fs::remove_file(&hold).unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(60), "ccache hangs");
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    object_is_right(&cache, &root, held.to_str().unwrap(), "c");
    let log = logs(&cache);
    // The wait by the clock of ccache, not of this test: on a busy machine this test can see
    // the end of ccache a second or more late. ccache itself counts a timeout after 10 s.
    let put = put_wait(&log, "c.o");
    eprintln!("a put with the owner paused: ccache waited {put:?} for it");
    // PUT_DEADLINE (8 s) in ccache_helper/owner.rs, and less than the 10 s of ccache.
    let deadline = Duration::from_secs(8);
    assert!(put >= deadline && put < DATA_TIMEOUT, "{put:?}\n{log}");
    assert_eq!(stat(&cache, "remote_storage_timeout"), timeouts, "{log}");
    assert!(stat(&cache, "remote_storage_error") > errors, "{log}");
    // The put, not a get, waited for the owner.
    assert!(log.contains("did not answer in 8 s"), "{log}");

    drop(paused);
    works_again(&cache, &root, "d");
}

/// The number of C sources of the parallel build: 4 batches of `make -j4`.
const SOURCES: usize = 16;

/// The names `s00` to `s15` of the sources of the parallel build.
fn names() -> Vec<String> {
    (0..SOURCES).map(|n| format!("s{n:02}")).collect()
}

/// A project with `SOURCES` C files and a Makefile that compiles them with
/// `CC = ccache <compiler>` into `<name>.o` in the project folder.
fn parallel_project(cache: &CppSandbox, compiler: &Path) -> PathBuf {
    let names = names();
    let root = project(cache, &names.iter().map(String::as_str).collect::<Vec<_>>());
    let objects = names.iter().map(|n| format!("{n}.o")).collect::<Vec<_>>();
    let makefile = format!(
        "CC = ccache {}\nCFLAGS = -g\nOBJS = {}\nall: $(OBJS)\n\
         %.o: src/%.c\n\t$(CC) $(CFLAGS) -c $< -o $@\nclean:\n\trm -f $(OBJS)\n",
        compiler.display(),
        objects.join(" "),
    );
    std::fs::write(root.join("Makefile"), makefile).unwrap();
    root
}

/// A held compiler (see [`held_compiler`]) whose compiles after the first batch of `make` wait
/// while the file `<dir>/hold` is there. It returns the compiler, its marker and the hold.
fn held_build(cache: &CppSandbox) -> (PathBuf, PathBuf, PathBuf) {
    let (marker, hold) = (cache.path("compiles"), cache.path("hold"));
    std::fs::write(&hold, "").unwrap();
    let held = held_compiler(&cache.path("held"), &marker, JOBS, &hold);
    (held, marker, hold)
}

/// Wait in `make` until a compile after the first batch waits for the hold. At least one compile
/// of the first batch has ended then, after it used the helper and the owner. A fault now falls
/// inside the build, and compiles come after it.
fn wait_for_a_held_compile(child: &mut std::process::Child, marker: &Path) {
    poll(Duration::from_secs(60), "no held compile", || {
        assert!(child.try_wait().unwrap().is_none(), "make ended first");
        lines(marker) > JOBS
    });
}

fn kill(pid: u32) {
    let killed = Command::new("kill").args(["-9", &pid.to_string()]).status();
    assert!(killed.unwrap().success(), "kill -9 {pid}");
}

/// An owner that opens the store late (another process has the store lock at its start): the
/// helper waits one deadline for its CRSH socket and then remembers the late owner for 30 s
/// (LATE_OWNER_MEMORY in ccache_helper/owner.rs). When the socket comes, the next compile uses
/// it at once. Before, it got the remembered error until the end of the 30 s.
#[test]
fn an_owner_that_opens_the_store_late_serves_the_next_compile() {
    let Some(cache) = sandbox() else {
        return;
    };
    let root = project(&cache, &["a", "b", "c"]);
    start_owner(&cache);
    compile(&cache, &root, "cc", "a");
    assert!(cache.sccache(&["--stop-server"]).status.success());
    // The test takes the lock when the owner gives it back. Declared after the sandbox, so
    // that it ends first and teardown gets the lock.
    let held = std::fs::File::open(cache.store().join("daemon.lock")).unwrap();
    held.lock().unwrap();
    cache.start_server();
    compile(&cache, &root, "cc", "b");
    let late = "has not opened the store owner socket";
    assert!(helper_log(&cache).contains(late), "{}", logs(&cache));
    drop(held);
    // LATER_RETRIES (10 s) in late_cache.rs, then the open of the store.
    let socket = cache.crsh_socket();
    poll(Duration::from_secs(120), "no owner socket", || {
        connects(&socket)
    });
    let (writes, puts) = (stat(&cache, "remote_storage_write"), put_records(&cache));
    compile(&cache, &root, "cc", "c");
    assert!(
        stat(&cache, "remote_storage_write") > writes,
        "{}",
        put_logs(&cache, puts)
    );
}

#[test]
fn an_owner_killed_during_a_parallel_build_does_not_stop_it() {
    let Some(cache) = sandbox() else {
        return;
    };
    let (held, marker, hold) = held_build(&cache);
    let root = parallel_project(&cache, &held);
    std::fs::write(root.join("src/late.c"), "int late(void) { return 7; }\n").unwrap();
    let pid = start_owner(&cache);
    make(&cache, &root, |child| {
        wait_for_a_held_compile(child, &marker);
        kill(pid);
        std::fs::remove_file(&hold).unwrap();
    });
    objects_are_right(&cache, &root, held.to_str().unwrap(), &names());
    let log = logs(&cache);
    eprintln!(
        "an owner killed: {} errors, {} timeouts",
        stat(&cache, "remote_storage_error"),
        stat(&cache, "remote_storage_timeout")
    );
    // No compile waited for the 10 s of ccache.
    assert_eq!(stat(&cache, "remote_storage_timeout"), 0, "{log}");
    // The helper started a new owner for the requests after the kill.
    settle(&cache);
    let new = pid_on(&cache.store().join("daemon.sock")).expect("a new owner has the store socket");
    assert_ne!(new, pid, "{}", logs(&cache));
    works_again(&cache, &root, "late");
}

/// The endpoint and the PID of the helper of this sandbox, from the first start line of its log:
/// `<time> pid <pid>: start: endpoint <path>, store <path>`.
fn helper(cache: &CppSandbox) -> (PathBuf, u32) {
    let log = helper_log(cache);
    let line = log.lines().find(|line| line.contains(": start: endpoint "));
    let line = line.unwrap_or_else(|| panic!("no start line: {log}"));
    let pid = line.split(" pid ").nth(1).and_then(|r| r.split(':').next());
    let pid = pid.and_then(|p| p.parse().ok()).expect(line);
    let endpoint = line.split(": start: endpoint ").nth(1).unwrap();
    let endpoint = PathBuf::from(endpoint.rsplit_once(", store ").unwrap().0);
    (endpoint, pid)
}

#[test]
fn a_helper_killed_during_a_parallel_build_does_not_stop_it() {
    let Some(cache) = sandbox() else {
        return;
    };
    let (held, marker, hold) = held_build(&cache);
    let root = parallel_project(&cache, &held);
    std::fs::write(root.join("src/late.c"), "int late(void) { return 7; }\n").unwrap();
    let owner = start_owner(&cache);
    make(&cache, &root, |child| {
        wait_for_a_held_compile(child, &marker);
        // Only the helper of this test: its endpoint is in the sandbox, and the process on it
        // is the one that wrote the start line. Never a search by the program name.
        let (endpoint, logged) = helper(&cache);
        assert!(endpoint.starts_with(cache.path("")), "{endpoint:?}");
        let pid = pid_on(&endpoint).expect("the helper has its endpoint");
        assert_eq!(pid, logged, "{endpoint:?}");
        assert_ne!(pid, owner);
        kill(pid);
        std::fs::remove_file(&hold).unwrap();
    });
    objects_are_right(&cache, &root, held.to_str().unwrap(), &names());
    // Shown, not checked: a new helper that starts slowly on a loaded machine can cost a
    // timeout, and that is no fault of the build.
    eprintln!(
        "a helper killed: {} errors, {} timeouts",
        stat(&cache, "remote_storage_error"),
        stat(&cache, "remote_storage_timeout")
    );
    works_again(&cache, &root, "late");
    // ccache started a new helper after the kill.
    let log = helper_log(&cache);
    let starts = log.lines().filter(|l| l.contains(": start: ")).count();
    assert!(starts >= 2, "{log}");
}

#[test]
fn an_owner_that_cannot_open_the_store_costs_a_compile_one_wait() {
    let Some(cache) = sandbox() else {
        return;
    };
    // Others can open the store folder, so the owner refuses it.
    std::fs::create_dir(cache.store()).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(cache.store(), mode).unwrap();
    let root = project(&cache, &["a"]);
    // The helper starts the owner: it runs, but serves no ccache frames.
    let took = compile(&cache, &root, "cc", "a");
    let log = logs(&cache);
    let get = get_wait(&log);
    eprintln!("an owner with no store: ccache waited {get:?}; the compile took {took:?}");
    assert!(stat(&cache, "remote_storage_error") >= 1, "{log}");
    assert_eq!(stat(&cache, "remote_storage_timeout"), 0, "{log}");
    // One wait: the first get ends before the 10 s of ccache, and then ccache asks the helper
    // no more in this compile.
    assert!(get < DATA_TIMEOUT, "{get:?}\n{log}");
    let failed = log.matches("] Remote storage get failed").count();
    let failed = failed + log.matches("] Remote storage put failed").count();
    assert_eq!(failed, 1, "{log}");
}

#[test]
fn a_full_store_does_not_stop_a_compile_and_stores_nothing() {
    let Some(cache) = sandbox() else {
        return;
    };
    // The config file that the URL names (`@config`). A limit of 1 byte refuses each entry.
    std::fs::write(cache.path("config.toml"), "max_store_bytes = 1\n").unwrap();
    let root = project(&cache, &["a"]);
    start_owner(&cache);
    compile(&cache, &root, "cc", "a");
    let mut stats = cache.store_stats();
    poll(Duration::from_secs(10), "no refused entry", || {
        stats = cache.store_stats();
        stats["refused"].as_u64().is_some_and(|n| n >= 1)
    });
    assert_eq!(stats["entries"], 0, "{stats}");
    // A full store is no fault: ccache counts no error.
    assert_eq!(stat(&cache, "remote_storage_error"), 0, "{}", logs(&cache));
    let hits = stat(&cache, "remote_storage_read_hit");
    compile(&cache, &root, "cc", "a");
    assert_eq!(
        stat(&cache, "remote_storage_read_hit"),
        hits,
        "{}",
        logs(&cache)
    );
}

#[test]
fn a_new_shell_builds_with_plain_ccache_when_the_helper_is_gone() {
    // No ccache variables in the sandbox: the env file of setup gives them.
    let cache = CppSandbox::new().with_ccache();
    if !cache.ccache_ready() {
        return;
    }
    let mut setup = cache.command(env!("CARGO_BIN_EXE_slicecache"), &cache.path(""));
    let out = setup.args(["setup", "--ccache"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let share = cache.path("home/.local/share/slicecache");
    let env_file = share.join("env.sh");
    let env = std::fs::read_to_string(&env_file).unwrap();
    assert!(env.contains("CCACHE_REMOTE_STORAGE"), "{env}");
    std::fs::remove_file(share.join("bin/ccache-storage-slicecache")).unwrap();

    let root = project(&cache, &["a"]);
    let script = ". \"$1\"; printf '%s' \"${CCACHE_REMOTE_STORAGE-unset}\"; \
                  ccache cc -g -c src/a.c -o a.o";
    let mut sh = cache.command("sh", &root);
    let out = sh.arg("-c").arg(script).arg("sh").arg(&env_file).output();
    let out = out.unwrap();
    assert!(out.status.success(), "{out:?}");
    // The guard skipped the ccache lines, so ccache has no remote storage.
    assert_eq!(String::from_utf8_lossy(&out.stdout), "unset");
    object_is_right(&cache, &root, "cc", "a");
    assert_eq!(stat(&cache, "remote_storage_error"), 0);
}
