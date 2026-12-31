//! Real cargo builds through the program `sccache`.

mod common;

use common::{GROUP_KEY, Sandbox, free_port};
use serde_json::Value;
use std::fs::File;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// A cargo project with two libraries and a program, and the cache that builds it.
struct Project {
    sandbox: Sandbox,
    /// Settings of sccache and slicecache for each build.
    env: Vec<(&'static str, String)>,
    /// The folder of the project in the sandbox.
    folder: String,
    /// The first cargo run found a server: see [`Project::serve`].
    served: AtomicBool,
    /// What the last build wrote, for the message of a failed count: a compile that did not
    /// reach the server says so there ("compiling locally instead").
    last_build: std::sync::Mutex<String>,
}

/// The server ends with the test. Else it could write into the sandbox while that is removed.
impl Drop for Project {
    fn drop(&mut self) {
        let _ = self.sccache("--stop-server");
        if std::thread::panicking() {
            return; // the server can be one of other settings, and would hold the lock
        }
        let lock = self.sandbox.path("store/daemon.lock");
        if lock.exists() {
            common::wait_for_unlock(&lock).unwrap(); // the server has it to its end
        }
    }
}

impl Project {
    fn new() -> Project {
        let sandbox = Sandbox::new();
        let file = |name: &str, text: &str| {
            let path = sandbox.path("src").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let package = |name: &str| format!("[package]\nname = \"{name}\"\nedition = \"2024\"\n");
        file(
            "Cargo.toml",
            &(package("app") + "[dependencies]\none = { path = \"one\" }\n[workspace]\n"),
        );
        file("src/main.rs", "fn main() { print!(\"{}\", one::text()) }");
        let two = "[dependencies]\ntwo = { path = \"../two\" }\n";
        file("one/Cargo.toml", &(package("one") + two));
        file(
            "one/src/lib.rs",
            "pub fn text() -> String { two::text().repeat(2) }",
        );
        file("two/Cargo.toml", &package("two"));
        file(
            "two/src/lib.rs",
            "pub fn text() -> String { \"ab\".into() }",
        );
        std::fs::create_dir_all(sandbox.path("home")).unwrap();
        // Tests change the first entry and remove the last one.
        let env = vec![
            ("SLICECACHE_STORE", text(&sandbox.path("store"))),
            // The default mode of durability is lazy. The tests use immediate; a test that
            // wants lazy puts sets lazy itself: a later entry wins.
            ("SLICECACHE_DURABILITY", "immediate".into()),
            // Each start of a server and each warning, for the message of a failed count. It
            // switches the client-side mode of sccache off.
            ("SCCACHE_LOG", "warn,slicecache=info".into()),
            ("SCCACHE_ERROR_LOG", text(&sandbox.path(SERVER_LOG))),
            ("SCCACHE_LOG_MILLIS", "1".into()),
            // Only libraries, so the counts are the same on each system.
            ("SCCACHE_CACHE_LINKED", "0".into()),
        ];
        let folder = "src".into();
        Project {
            sandbox,
            env,
            folder,
            served: AtomicBool::new(false),
            last_build: std::sync::Mutex::default(),
        }
    }

    fn dir(&self) -> PathBuf {
        self.sandbox.path(&self.folder)
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.dir().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Copy the files of the project, not its target folder, to `folder`, and build there.
    fn copy_to(&mut self, folder: &str) {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let to = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy(&entry.path(), &to);
                } else {
                    std::fs::copy(entry.path(), to).unwrap();
                }
            }
        }
        for entry in std::fs::read_dir(self.dir()).unwrap() {
            let entry = entry.unwrap();
            let to = self.sandbox.path(folder).join(entry.file_name());
            if entry.file_name() == "target" {
                continue;
            } else if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &to);
            } else {
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::copy(entry.path(), to).unwrap();
            }
        }
        self.folder = folder.into();
    }

    fn command(&self, program: &str) -> Command {
        if program == env!("CARGO") {
            self.serve();
        }
        let mut c = Command::new(program);
        c.current_dir(self.dir())
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.sandbox.path("home"))
            .env("RUSTUP_HOME", rustup_home())
            // It must stay empty: the own cache of sccache is off.
            .env("SCCACHE_DIR", self.sandbox.path("sccache-dir"))
            .env("CARGO_INCREMENTAL", "0")
            .env("RUSTC_WRAPPER", env!("CARGO_BIN_EXE_sccache"));
        if let Some(toolchain) = std::env::var_os("RUSTUP_TOOLCHAIN") {
            c.env("RUSTUP_TOOLCHAIN", toolchain);
        }
        c.envs(self.env.iter().map(|(name, value)| (name, value)));
        c
    }

    fn sccache(&self, flag: &str) -> Output {
        let out = self
            .command(env!("CARGO_BIN_EXE_sccache"))
            .arg(flag)
            .output();
        out.unwrap()
    }

    /// A request to the sccache server each second, until the drop. See [`Awake`].
    fn keep_awake(&self) -> Awake {
        let mut ping = self.command(env!("CARGO_BIN_EXE_sccache"));
        ping.arg("--show-stats")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut pings = Vec::new();
            while !stopped.load(Ordering::SeqCst) {
                pings.retain_mut(|p: &mut std::process::Child| matches!(p.try_wait(), Ok(None)));
                pings.push(ping.spawn().unwrap());
                std::thread::sleep(Duration::from_secs(1));
            }
            for mut p in pings {
                let _ = p.wait();
            }
        });
        Awake {
            stop,
            thread: Some(thread),
        }
    }

    /// Build all from nothing and run the program. The build must pass and give the right
    /// program in each test, also with a broken cache. Returns what cargo wrote.
    fn clean_build(&self) -> String {
        let target = self.dir().join("target");
        if target.exists() {
            std::fs::remove_dir_all(&target).unwrap();
        }
        let out = self.command(env!("CARGO")).arg("build").output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        *self.last_build.lock().unwrap() = stderr.to_string();
        assert!(out.status.success(), "{stderr}");
        let app = Command::new(target.join("debug/app")).output().unwrap();
        assert_eq!(app.stdout, b"abab");
        assert!(!self.sandbox.path("sccache-dir").exists());
        stderr.into_owned()
    }

    /// Wait until the server has ended the puts, which go on after a build.
    fn stats(&self, name: &str, wanted: u64) -> Value {
        self.stats_of("store", name, wanted)
    }

    fn stats_of(&self, store: &str, name: &str, wanted: u64) -> Value {
        let start = std::time::Instant::now();
        let mut last = Value::Null;
        for _ in 0..200 {
            let mut c = self.sandbox.store(store).command(&["stats", "--json"]);
            // There is no answer while the server starts.
            let stats: Value =
                serde_json::from_slice(&c.output().unwrap().stdout).unwrap_or_default();
            if stats[name] == wanted {
                return stats;
            }
            if !stats.is_null() {
                last = stats;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        // Before `--show-stats`, which starts a new server when none runs.
        let lock = File::open(self.sandbox.path(&format!("{store}/daemon.lock")));
        let held = lock.and_then(|file| match file.try_lock() {
            Ok(()) => common::give_back(file).map(|()| false),
            Err(std::fs::TryLockError::WouldBlock) => Ok(true),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        });
        let tail = |text: &str| {
            let lines: Vec<_> = text.lines().collect();
            lines[lines.len().saturating_sub(40)..].join("\n")
        };
        let log = std::fs::read_to_string(self.sandbox.path(SERVER_LOG)).unwrap_or_default();
        panic!(
            "{name} is not {wanted} after {:?}; the last stats that the store gave: {last}; \
             a server holds the store: {held:?}\n{}\nthe last build wrote:\n{}\n\
             the log of the servers:\n{}",
            start.elapsed(),
            self.show_stats(),
            tail(&self.last_build.lock().unwrap()),
            tail(&log),
        );
    }

    /// Before the first cargo run of the test: start the server, and wait until it has opened
    /// the store or says why it has none. The gets wait for the open at most 3 s in total, and
    /// a put never waits (late_cache.rs): a compile before the open can be a miss whose put is
    /// lost, so a build that starts the server itself can count less than the test wants. It does not wait for a process that has the store: some
    /// tests hold it with a daemon on purpose.
    fn serve(&self) {
        if self.served.swap(true, Ordering::SeqCst) {
            return;
        }
        let started = self.sccache("--start-server");
        let text = String::from_utf8_lossy(&started.stderr);
        if !started.status.success() && !text.contains("Timed out waiting for server startup") {
            return; // no server can start: the build shows why
        }
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(120) {
            // "slicecache: <store>" when the store is open, "slicecache: none, because <why>"
            // when it is not; no such line while no server listens.
            let shown = self.show_stats();
            if shown.contains("slicecache: ") && !shown.contains("because it starts") {
                return; // open, or the open failed, or another process has the store
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        eprintln!("the store did not open in 120 s: {}", self.show_stats());
    }

    /// Start a server, after the end of the one before it, and wait until its store is open:
    /// only then does `slicecache stats` answer. A get before that is a miss (late_cache.rs),
    /// and on a loaded machine the open took 8 s.
    fn start_server(&self) {
        self.served.store(true, Ordering::SeqCst);
        let lock = self.sandbox.path("store/daemon.lock");
        if lock.exists() {
            common::wait_for_unlock(&lock).unwrap();
        }
        let started = self.sccache("--start-server");
        let text = String::from_utf8_lossy(&started.stderr);
        // The server goes on after its client stopped waiting, and a busy machine can make
        // the start longer than that wait (10 s): then it listens a little later.
        let late = text.contains("Timed out waiting for server startup");
        assert!(started.status.success() || late, "{text}");
        self.open_stats();
    }

    /// The stats of the store when the compiles of a build of `compiles` are each a hit or a
    /// put: the puts go on after the build.
    fn counted_stats(&self, compiles: u64) -> Value {
        let count = |stats: &Value, name: &str| stats[name].as_u64().unwrap_or_default();
        let mut stats = Value::Null;
        for _ in 0..200 {
            stats = self.open_stats();
            if count(&stats, "hits") + count(&stats, "puts") == compiles {
                return stats;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("not {compiles} hits and puts: {stats}");
    }

    /// The stats of the store, after a wait until a server has it open.
    fn open_stats(&self) -> Value {
        // A loaded machine can take many seconds to open the store.
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(120) {
            let mut c = self.sandbox.store("store").command(&["stats", "--json"]);
            if let Ok(stats) = serde_json::from_slice::<Value>(&c.output().unwrap().stdout) {
                return stats;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the store did not open: {}", self.show_stats());
    }

    fn show_stats(&self) -> String {
        String::from_utf8(self.sccache("--show-stats").stdout).unwrap()
    }
}

/// Requests to the sccache server while this lives. The server ends when no request came for
/// its idle time, and a request that runs does not count (`ShutdownOrInactive` in the server of
/// the fork): at load 260, with the other tests of this file beside it, the server of a test with
/// 30 s ended before the build was over, and the poll of the puts found no server. A ping starts
/// each second without a wait for the one before it, so one slow start leaves no gap.
struct Awake {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Awake {
    /// Stop, and wait until each ping has ended, so that no request comes after the drop.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

fn rustup_home() -> PathBuf {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap()).join(".rustup");
    std::env::var_os("RUSTUP_HOME").map_or_else(home, PathBuf::from)
}

#[test]
fn a_second_clean_build_gets_the_libraries_from_slicecache() {
    let project = Project::new();
    project.clean_build();
    assert_eq!(project.stats("puts", 2)["hits"], 0);
    project.clean_build();
    let stats = project.stats("hits", 2);
    assert_eq!((&stats["puts"], &stats["errors"]), (&2.into(), &0.into()));
    assert!(project.show_stats().contains("slicecache: "));
}

/// The files below `dir`, with their bytes.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = vec![];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.extend(files(&path));
        } else {
            let bytes = std::fs::read(&path).unwrap();
            all.push((path, bytes));
        }
    }
    all
}

fn holds(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|w| w == text.as_bytes())
}

/// How rustc sees the folder: the cwd that cargo gives it has no symbolic link.
fn real(path: &Path) -> String {
    text(&std::fs::canonicalize(path).unwrap())
}

#[test]
fn a_build_in_another_folder_gets_the_libraries_from_slicecache() {
    let mut project = Project::new();
    let two = "pub fn text() -> String { let unused = 1; \"ab\".into() }";
    project.write("two/src/lib.rs", two);
    project.clean_build();
    assert_eq!(project.stats("puts", 2)["hits"], 0);
    project.copy_to("other-folder-b");
    let second = format!("{}/", real(&project.dir()));
    let out = project.clean_build();
    let stats = project.stats("hits", 2);
    let counts = (&stats["misses"], &stats["puts"], &stats["errors"]);
    assert_eq!(counts, (&2.into(), &2.into(), &0.into()));
    // The warning comes from the cache and names the file in the project.
    assert!(out.contains("two/src/lib.rs"), "{out}");
    // The dep-info names the files of this folder, so cargo sees changes here.
    let made = files(&project.dir().join("target"));
    let dep_info = |(path, bytes): &&(PathBuf, Vec<u8>)| {
        path.extension().is_some_and(|e| e == "d") && holds(bytes, &second)
    };
    assert!(made.iter().any(|f| dep_info(&f)));
    let again = project
        .command(env!("CARGO"))
        .arg("build")
        .output()
        .unwrap();
    let again = String::from_utf8_lossy(&again.stderr);
    assert!(!again.contains("Compiling"), "{again}");
}

impl Project {
    /// Add a library that `app` uses, and print `text` in `app`.
    fn add_library(&self, name: &str, cargo: &str, lib: &str, text: &str) {
        let package = format!("[package]\nname = \"{name}\"\nedition = \"2024\"\n");
        self.write(&format!("{name}/Cargo.toml"), &(package + cargo));
        self.write(&format!("{name}/src/lib.rs"), lib);
        let manifest = self.dir().join("Cargo.toml");
        let dependency = format!("[dependencies]\n{name} = {{ path = \"{name}\" }}\n");
        let all = std::fs::read_to_string(&manifest).unwrap();
        std::fs::write(&manifest, all.replace("[dependencies]\n", &dependency)).unwrap();
        let main =
            format!("fn main() {{ println!(\"{{}}\", one::text()); println!(\"{{}}\", {text}) }}");
        self.write("src/main.rs", &main);
    }

    /// Build with a clean target folder, and return what the program prints.
    fn clean_run(&self) -> String {
        let _ = std::fs::remove_dir_all(self.dir().join("target"));
        let out = self.command(env!("CARGO")).arg("build").output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let app = Command::new(self.dir().join("target/debug/app"))
            .output()
            .unwrap();
        String::from_utf8(app.stdout).unwrap()
    }
}

/// A folder inside a longer value, from a build script, also stays in the key.
#[test]
fn a_crate_that_reads_its_folder_inside_a_value_compiles_again_in_another_folder() {
    let mut project = Project::new();
    let lib = "pub fn dir() -> &'static str { env!(\"WHERE\") }";
    project.add_library("three", "", lib, "three::dir()");
    let build = "fn main() { let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap(); \
                 println!(\"cargo:rustc-env=WHERE=dir={dir}\") }";
    project.write("three/build.rs", build);
    let printed = |project: &Project| format!("abab\ndir={}/three\n", real(&project.dir()));
    assert_eq!(project.clean_run(), printed(&project));
    project.copy_to("other-folder-b");
    assert_eq!(project.clean_run(), printed(&project));
}

#[test]
fn a_crate_that_reads_its_folder_compiles_again_in_another_folder() {
    let mut project = Project::new();
    let lib = "pub fn dir() -> &'static str { env!(\"CARGO_MANIFEST_DIR\") }";
    project.add_library("three", "", lib, "three::dir()");
    let printed = |project: &Project| format!("abab\n{}/three\n", real(&project.dir()));
    assert_eq!(project.clean_run(), printed(&project));
    assert_eq!(project.stats("puts", 3)["hits"], 0);
    project.copy_to("other-folder-b");
    assert_eq!(project.clean_run(), printed(&project));
    let stats = project.stats("puts", 4);
    assert_eq!((&stats["hits"], &stats["misses"]), (&2.into(), &4.into()));
    // Also when the basedirs of sccache name both folders.
    let root = real(&project.sandbox.path(""));
    let folders = ["folder-c", "folder-dd"].map(|f| format!("{root}/{f}"));
    project.env.push(("SCCACHE_BASEDIRS", folders.join(":")));
    for (folder, hits, misses) in [("folder-c", 4, 5), ("folder-dd", 6, 6)] {
        project.copy_to(folder);
        assert_eq!(project.clean_run(), printed(&project));
        let stats = project.stats("puts", misses);
        assert_eq!(
            (&stats["hits"], &stats["misses"]),
            (&hits.into(), &misses.into())
        );
    }
}

/// A crate that keeps its `OUT_DIR` to read a file there at run time holds that folder. In
/// another folder it compiles again and reads its own file, and each folder then hits its own
/// entry. A crate that only includes code from its `OUT_DIR` is still shared.
#[test]
fn a_crate_that_reads_its_out_dir_at_run_time_is_its_own_in_each_folder() {
    let mut project = Project::new();
    let build = "fn main() { let out = std::env::var(\"OUT_DIR\").unwrap(); \
                 let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap(); \
                 std::fs::write(format!(\"{out}/data.txt\"), dir).unwrap(); \
                 std::fs::write(format!(\"{out}/n.rs\"), \"7\").unwrap() }";
    let lib = "pub fn dir() -> String { \
               std::fs::read_to_string(concat!(env!(\"OUT_DIR\"), \"/data.txt\")).unwrap() }";
    project.add_library("three", "", lib, "three::dir()");
    project.write("three/build.rs", build);
    let lib = "pub fn n() -> u32 { include!(concat!(env!(\"OUT_DIR\"), \"/n.rs\")) }";
    project.add_library(
        "five",
        "",
        lib,
        "format!(\"{}\\n{}\", three::dir(), five::n())",
    );
    project.write("five/build.rs", build);
    let printed = |project: &Project| format!("abab\n{}/three\n7\n", real(&project.dir()));
    assert_eq!(project.clean_run(), printed(&project));
    project.stats("puts", 4);
    project.copy_to("other-folder-b");
    assert_eq!(project.clean_run(), printed(&project));
    // All four entries are found; the one of `three` holds the other folder, so `three`
    // compiles again under the key of this folder.
    let stats = project.stats("puts", 5);
    assert_eq!((&stats["hits"], &stats["misses"]), (&4.into(), &5.into()));
    // Now the entry of this folder is found through the first one.
    assert_eq!(project.clean_run(), printed(&project));
    let stats = project.stats("hits", 9);
    assert_eq!((&stats["misses"], &stats["puts"]), (&5.into(), &5.into()));
    // Cargo sees nothing to do, and the dep-info still names the real files of `OUT_DIR`.
    let out = project
        .command(env!("CARGO"))
        .arg("build")
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&out.stderr).contains("Compiling"));
    fn dep_infos(dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dep_infos(&path, found);
            } else if path.extension().is_some_and(|e| e == "d") {
                found.push(std::fs::read_to_string(path).unwrap());
            }
        }
    }
    let mut found = vec![];
    dep_infos(&project.dir().join("target"), &mut found);
    let five = found
        .iter()
        .find(|d| d.contains("n.rs"))
        .expect("the dep-info of five");
    assert!(
        five.contains(&format!("{}/target/", real(&project.dir()))),
        "{five}"
    );
    assert!(!five.contains("OUT_DIR/n.rs"), "{five}");
}

/// A proc macro that includes a file from its `OUT_DIR`, as `rustversion` does. sccache does not
/// cache it, but its metadata must not hold the target folder: else each crate that uses it
/// compiles again in another folder.
#[test]
fn a_crate_that_uses_a_proc_macro_with_an_out_dir_is_shared() {
    let mut project = Project::new();
    project.write(
        "pm/Cargo.toml",
        "[package]\nname = \"pm\"\nedition = \"2024\"\n[lib]\nproc-macro = true\n",
    );
    project.write(
        "pm/build.rs",
        "fn main() { let out = std::env::var(\"OUT_DIR\").unwrap(); \
         std::fs::write(format!(\"{out}/n.rs\"), \"7\").unwrap() }",
    );
    project.write(
        "pm/src/lib.rs",
        "use proc_macro::TokenStream;
        #[proc_macro] pub fn n(_: TokenStream) -> TokenStream {
            include!(concat!(env!(\"OUT_DIR\"), \"/n.rs\")).to_string().parse().unwrap()
        }",
    );
    let cargo = "[dependencies]\npm = { path = \"../pm\" }\n";
    let lib = "pub fn n() -> u32 { pm::n!() }";
    project.add_library("five", cargo, lib, "five::n()");
    assert_eq!(project.clean_run(), "abab\n7\n");
    project.stats("puts", 3);
    project.copy_to("other-folder-b");
    assert_eq!(project.clean_run(), "abab\n7\n");
    let stats = project.stats("hits", 3);
    assert_eq!((&stats["misses"], &stats["puts"]), (&3.into(), &3.into()));
}

/// The pipe of the jobserver that `CARGO_MAKEFLAGS` names in this process, as `<dev>:<ino>` of
/// its read end, or `none`. Code for a build script and a proc macro: cargo gives its jobserver
/// to a build script, and a proc macro runs in the rustc that compiles the crate that uses it.
#[cfg(unix)]
const JOBSERVER_OF_CARGO: &str = r#"
fn jobserver_of_cargo() -> String {
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::io::FromRawFd;
    let Ok(flags) = std::env::var("CARGO_MAKEFLAGS") else {
        return "none".into();
    };
    let value = ["--jobserver-auth=", "--jobserver-fds="]
        .iter()
        .find_map(|name| flags.rsplit_once(name).map(|(_, value)| value))
        .and_then(|value| value.split(' ').next());
    let read = value
        .and_then(|value| value.split_once(','))
        .and_then(|(read, _)| read.parse::<i32>().ok())
        .filter(|read| *read >= 0);
    let Some(read) = read else {
        return "none".into();
    };
    // The descriptor is not ours: it stays open.
    let file = std::mem::ManuallyDrop::new(unsafe { std::fs::File::from_raw_fd(read) });
    match file.metadata() {
        Ok(data) => format!("{}:{}", data.dev(), data.ino()),
        Err(_) => "none".into(),
    }
}
"#;

/// The rustc that the sccache server runs for a crate has the jobserver of cargo, the same pipe
/// that a build script of that build gets. So it uses the free jobs of the build, as with no cache.
#[cfg(unix)]
#[test]
fn a_rustc_of_the_server_uses_the_jobserver_of_cargo() {
    let project = Project::new();
    project.write(
        "pm/Cargo.toml",
        "[package]\nname = \"pm\"\nedition = \"2024\"\n[lib]\nproc-macro = true\n",
    );
    project.write(
        "pm/src/lib.rs",
        &format!(
            "use proc_macro::TokenStream;
            #[proc_macro] pub fn seen(_: TokenStream) -> TokenStream {{
                format!(\"{{:?}}\", jobserver_of_cargo()).parse().unwrap()
            }}
            {JOBSERVER_OF_CARGO}"
        ),
    );
    let cargo = "[dependencies]\npm = { path = \"../pm\" }\n";
    let lib = "pub fn both() -> String { \
               format!(\"{} {}\", env!(\"JOBSERVER_OF_CARGO\"), pm::seen!()) }";
    project.add_library("six", cargo, lib, "six::both()");
    project.write(
        "six/build.rs",
        &format!(
            "fn main() {{ println!(\"cargo:rustc-env=JOBSERVER_OF_CARGO={{}}\", \
             jobserver_of_cargo()) }}
            {JOBSERVER_OF_CARGO}"
        ),
    );
    let printed = project.clean_run();
    let line = printed.lines().nth(1).unwrap_or_default();
    let (build_script, rustc) = line.split_once(' ').unwrap_or((line, ""));
    assert_ne!(
        build_script, "none",
        "cargo gave the build script no jobserver"
    );
    assert_eq!(
        rustc, build_script,
        "the rustc of the server has an other jobserver than cargo"
    );
    // The server compiled `six`, `one` and `two`; the client compiled the proc macro.
    let stats = project.stats("puts", 3);
    assert_eq!(stats["misses"], 3);
}

#[test]
fn a_build_gets_the_libraries_from_the_server_of_another_machine() {
    let mut project = Project::new();
    let ports = [free_port(), free_port()];
    let peers = ports.map(|port| format!("127.0.0.1:{port}")).join(",");
    project.env.extend([
        ("SLICECACHE_GROUP_KEY", GROUP_KEY.into()),
        ("SLICECACHE_MDNS", "false".into()),
        ("SLICECACHE_PEERS", peers),
        ("SLICECACHE_PEER_PORT", ports[0].to_string()),
        // With a key, a server has no idle timeout, and a failed test would leave one for ever.
        ("SCCACHE_IDLE_TIMEOUT", "60".into()),
    ]);
    project.clean_build();
    project.stats("puts", 2);

    // The same folder on another machine, which has its own store and server.
    let first = project.env.clone();
    project.env.extend([
        ("SLICECACHE_STORE", text(&project.sandbox.path("other"))),
        ("SLICECACHE_PEER_PORT", ports[1].to_string()),
    ]);
    project.sccache("--start-server");
    let stats = project.stats_of("other", "peers", 1);
    assert_eq!(stats["entries"], 0);
    project.clean_build();
    let stats = project.stats_of("other", "hits", 2);
    assert_eq!((&stats["misses"], &stats["puts"]), (&0.into(), &0.into()));
    assert!(stats["bytes_served_peers"].as_u64().unwrap() > 0);
    project.sccache("--stop-server");
    project.env = first;
}

/// A server that stops (`--stop-server`) tells the server of the other machine first. That one
/// then has no peer at once: it does not wait for the QUIC idle time (10 s) to see the end, and
/// asks the stopped server nothing.
#[test]
fn a_server_that_stops_is_no_peer_of_the_other_server_at_once() {
    let (mut project, first) = two_peer_servers(60);
    project.stats("peers", 1);
    let other = std::mem::replace(&mut project.env, first);
    assert!(project.sccache("--stop-server").status.success());
    let start = std::time::Instant::now();
    project.stats_of("other", "peers", 0);
    let took = start.elapsed();
    project.env = other;
    assert!(project.sccache("--stop-server").status.success());
    assert!(took < Duration::from_secs(2), "{took:?}");
}

/// The end of a server that has had no request for its idle time tells the other server too.
#[test]
fn a_server_that_ends_when_idle_is_no_peer_of_the_other_server_at_once() {
    // The idle time starts at the start of the server. It must leave time to see the two servers
    // connected: on a busy machine the first stats come some seconds after the start.
    const IDLE: Duration = Duration::from_secs(6);
    let (project, _) = two_peer_servers(IDLE.as_secs());
    // Only the other server is asked from now on, so the first one gets no request.
    let start = std::time::Instant::now();
    project.stats_of("other", "peers", 0);
    let took = start.elapsed();
    assert!(project.sccache("--stop-server").status.success());
    assert!(took < IDLE + Duration::from_secs(2), "{took:?}");
}

/// Two servers that are peers: the first one with `idle_secs` as its idle time, and the one of
/// the store "other", which `project` uses. The other one starts first, so the idle time of the
/// first one is not spent while the other starts. Returns the environment of the first one too.
fn two_peer_servers(idle_secs: u64) -> (Project, Vec<(&'static str, String)>) {
    let mut project = Project::new();
    let ports = [free_port(), free_port()];
    let peers = ports.map(|port| format!("127.0.0.1:{port}")).join(",");
    project.env.extend([
        ("SLICECACHE_GROUP_KEY", GROUP_KEY.into()),
        ("SLICECACHE_MDNS", "false".into()),
        ("SLICECACHE_PEERS", peers),
    ]);
    let mut first = project.env.clone();
    first.extend([
        ("SLICECACHE_PEER_PORT", ports[0].to_string()),
        ("SCCACHE_IDLE_TIMEOUT", idle_secs.to_string()),
    ]);
    project.env.extend([
        ("SLICECACHE_STORE", text(&project.sandbox.path("other"))),
        ("SLICECACHE_PEER_PORT", ports[1].to_string()),
        ("SCCACHE_IDLE_TIMEOUT", "60".into()),
    ]);
    project.sccache("--start-server");
    let other = std::mem::replace(&mut project.env, first);
    project.sccache("--start-server");
    let first = std::mem::replace(&mut project.env, other);
    project.stats_of("other", "peers", 1);
    (project, first)
}

#[test]
fn entries_survive_the_end_of_the_server() {
    let project = Project::new();
    project.clean_build();
    project.stats("puts", 2);
    assert!(project.sccache("--stop-server").status.success());
    project.start_server();
    project.clean_build();
    assert_eq!(project.stats("hits", 2)["puts"], 0);
}

/// A project whose puts are lazy, and whose sync interval and limit never start a batch in a
/// test: only the drain at the end of the server can commit them. The warnings of the server go
/// to [`SERVER_LOG`] in the sandbox, as in each project.
fn lazy_project() -> Project {
    let mut project = Project::new();
    project.env.extend([
        ("SLICECACHE_DURABILITY", "lazy".into()),
        ("SLICECACHE_SYNC_INTERVAL_MS", "3600000".into()),
        ("SLICECACHE_SYNC_MAX_PENDING", "100000".into()),
    ]);
    project
}

/// The log of the sccache servers of a [`Project`].
const SERVER_LOG: &str = "server.log";

/// The words of the server log when the end of the server dropped puts (`end_the_process` in
/// sccache_main.rs).
const DROPPED: &str = "pending puts were not synced";

/// Build, and check that the two puts are acknowledged and none is committed yet. The server
/// opens the store first: a put before the open is lost (late_cache.rs).
fn lazy_build(project: &Project) {
    project.start_server();
    project.clean_build();
    let stats = project.stats("puts", 2);
    assert_eq!(stats["entries"], 0, "{stats}");
    assert_eq!(stats["pending_puts"], 2, "{stats}");
}

/// After the end of the server: no put waits in the log, and a new server has all of them. The
/// end has a time limit, and a loaded machine can make its sync slower: then the server says
/// that it dropped puts, and each one must be a miss that the next start counts as lost. The
/// new server opens the store before the build: a get before the open is a miss.
fn lazy_puts_are_hits(project: &Project) {
    let server_log = std::fs::read_to_string(project.sandbox.path(SERVER_LOG));
    if server_log.unwrap_or_default().contains(DROPPED) {
        eprintln!("the end of the server dropped puts; each one must be counted as lost");
        project.start_server();
        project.clean_build();
        let stats = project.counted_stats(2);
        let (hits, lost) = (stats["hits"].as_u64(), stats["lost_puts"].as_u64());
        assert_eq!(hits.unwrap() + lost.unwrap(), 2, "{stats}");
        return;
    }
    let log = std::fs::read(project.sandbox.path("store/pending.log")).unwrap();
    assert!(log.is_empty(), "{}", String::from_utf8_lossy(&log));
    project.start_server();
    project.clean_build();
    let stats = project.stats("hits", 2);
    assert_eq!(stats["puts"], 0, "{stats}");
    assert_eq!(stats["lost_puts"], 0, "{stats}");
    assert_eq!(stats["entries"], 2, "{stats}");
}

/// The sccache server never stops its engine: it drops it and calls `exit`. The drop commits
/// the puts. `--stop-server` returns after that end, so a server that the next build starts at
/// once has the store. But it waits at most 4.5 s (`END_LIMIT` in sccache_main.rs) and then
/// says so: on a loaded machine the end can take longer, and the next server then takes the
/// store when it is free.
#[test]
fn lazy_puts_survive_the_end_of_the_server() {
    let project = lazy_project();
    lazy_build(&project);
    let stopped = project.sccache("--stop-server");
    let stderr = String::from_utf8_lossy(&stopped.stderr);
    assert!(stopped.status.success(), "{stderr}");
    let lock = project.sandbox.path("store/daemon.lock");
    if stderr.contains("did not end") {
        eprintln!("the stop gave up its wait: {stderr}");
        common::wait_for_unlock(&lock).unwrap();
    } else {
        let lock = File::open(lock).unwrap();
        let free = lock.try_lock();
        free.unwrap_or_else(|e| panic!("the stopped server has the store: {e:?}: {stderr}"));
        common::give_back(lock).unwrap();
    }
    lazy_puts_are_hits(&project);
}

/// The end of the server has a time limit (`END_OF_SERVER` in sccache_main.rs), also when a
/// step of it hangs: on a busy disk its last sync took minutes, and a server that the next
/// build started had no store for that time. Here the last write of the pending log waits for a
/// reader of a named pipe, so without the limit the server would never end.
#[test]
fn the_end_of_the_server_has_a_time_limit() {
    let project = lazy_project();
    lazy_build(&project);
    let pipe = Pipe::new(project.sandbox.path("store/pending.log.new"));
    let start = std::time::Instant::now();
    let stopped = project.sccache("--stop-server");
    let took = start.elapsed();
    let lock = File::open(project.sandbox.path("store/daemon.lock")).unwrap();
    let free = lock.try_lock();
    drop(pipe); // before a failed assert: a server that still waits ends now
    free.expect("the stopped server gave back the store");
    common::give_back(lock).unwrap();
    let stderr = String::from_utf8_lossy(&stopped.stderr);
    assert!(stopped.status.success(), "{stderr}");
    assert!(!stderr.contains("did not end"), "{took:?}: {stderr}");
    // Each put is a hit, or a miss that the next start counts as lost. A get before the open
    // of the store is a miss, so the server opens it first.
    project.start_server();
    project.clean_build();
    let stats = project.counted_stats(2);
    let (hits, lost) = (stats["hits"].as_u64(), stats["lost_puts"].as_u64());
    assert_eq!(hits.unwrap() + lost.unwrap(), 2, "{stats}");
}

/// A named pipe. A process that opens it to write waits until another one opens it to read.
struct Pipe(PathBuf);

impl Pipe {
    fn new(path: PathBuf) -> Pipe {
        let made = Command::new("mkfifo").arg(&path).status().unwrap();
        assert!(made.success(), "mkfifo {}", path.display());
        Pipe(path)
    }
}

/// An open to read, which ends the wait of each writer, then the removal.
impl Drop for Pipe {
    fn drop(&mut self) {
        use rustix::fs::{Mode, OFlags};
        let _reader = rustix::fs::open(&self.0, OFlags::RDONLY | OFlags::NONBLOCK, Mode::empty());
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn lazy_puts_survive_the_idle_end_of_the_server() {
    let mut project = lazy_project();
    project.env.push(("SCCACHE_IDLE_TIMEOUT", "10".into()));
    // The server must not end before the build and the poll of its puts are over: an end in
    // the build would split its puts between two servers, and an end before the poll leaves
    // no server to ask.
    let awake = project.keep_awake();
    lazy_build(&project);
    // No request to the server from here: each one starts its idle time again.
    drop(awake);
    common::wait_for_unlock(&project.sandbox.path("store/daemon.lock")).unwrap();
    // The next server must not end by itself before its stats are read.
    project.env.pop();
    lazy_puts_are_hits(&project);
}

#[test]
fn a_store_that_cannot_open_does_not_stop_a_build() {
    let project = Project::new();
    let store = project.sandbox.path("store");
    std::fs::create_dir(&store).unwrap();
    std::fs::set_permissions(&store, PermissionsExt::from_mode(0o700)).unwrap();
    std::fs::write(store.join("of another program"), "").unwrap();
    project.clean_build();
    let stats = project.show_stats();
    assert!(stats.contains("slicecache: none, because"), "{stats}");
}

/// A server that starts while a daemon has the store takes the store when the daemon ends. A put
/// of the build can come before that open, and is then not stored: on a loaded machine the end
/// of the daemon took 6.8 s (past the 5 s in which the server tries the store at once), the open
/// after it 5.9 s, and a put of the build came during that open. So the test counts what the
/// server stores in two builds: each library one time, in the first build or in the second.
#[test]
fn a_server_waits_for_the_store_of_one_that_ends() {
    let project = Project::new();
    let daemon = project.sandbox.store("store").start();
    let end = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(1));
        daemon.terminate()
    });
    project.clean_build();
    end.join().unwrap();
    // The store gives its stats only when the server has it open.
    project.open_stats();
    project.clean_build();
    project.stats("puts", 2);
}

#[test]
fn a_killed_server_does_not_stop_a_build() {
    let project = Project::new();
    project.clean_build();
    project.stats("puts", 2);
    let socket = project.sandbox.path("store/daemon.sock");
    let pid = common::cpp::pid_on(&socket).expect("the server has the store socket");
    let killed = Command::new("kill").args(["-9", &pid.to_string()]).status();
    assert!(killed.unwrap().success());
    // The next build meets the dead server, starts a new one, and must pass. Its gets can come
    // before the store is open (see `start_server`), so the hits are counted in the build after.
    project.clean_build();
    let hits = project.open_stats()["hits"].as_u64().unwrap();
    project.clean_build();
    project.stats("hits", hits + 2);
}

/// Build with a store or settings that cannot work. `--show-stats` must give the reason.
fn builds_without_a_cache(project: &Project, reason: &str) {
    let built = project.clean_build();
    let stats = project.show_stats();
    let wanted = "slicecache: none, because";
    let found = stats.contains(wanted) && stats.contains(reason);
    assert!(found, "{stats}\nthe build wrote:\n{built}");
}

#[test]
fn wrong_settings_do_not_stop_a_build() {
    let mut project = Project::new();
    project
        .env
        .push(("SLICECACHE_MAX_ENTRY_BYTES", "1G".into()));
    builds_without_a_cache(&project, "1G");
    let _ = project.sccache("--stop-server");
    project.env.pop();
    project.env[0].1 = "relative".into();
    builds_without_a_cache(&project, "absolute");
}

#[test]
fn a_store_that_others_can_open_is_not_used_until_its_mode_is_right() {
    let project = Project::new();
    let store = project.sandbox.path("store");
    std::fs::create_dir(&store).unwrap();
    std::fs::set_permissions(&store, PermissionsExt::from_mode(0o755)).unwrap();
    builds_without_a_cache(&project, "chmod 700");
    std::fs::set_permissions(&store, PermissionsExt::from_mode(0o700)).unwrap();
    for _ in 0..40 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if store.join("daemon.sock").exists() {
            break;
        }
    }
    project.clean_build();
    project.stats("puts", 2);
}

#[test]
fn a_store_path_that_is_too_long_for_a_socket_works() {
    let mut project = Project::new();
    project.env[0].1 = text(&project.sandbox.path(&"long".repeat(40)));
    project.clean_build();
    project.clean_build();
    let stats = project.show_stats();
    let hits = stats.lines().find(|l| l.starts_with("Cache hits  "));
    assert!(hits.unwrap().ends_with(" 2"), "{stats}");
}

#[test]
fn a_damaged_index_does_not_stop_a_build() {
    let project = Project::new();
    project.clean_build();
    project.stats("puts", 2);
    assert!(project.sccache("--stop-server").status.success());
    let lock = File::open(project.sandbox.path("store/daemon.lock")).unwrap();
    lock.lock().unwrap();
    let index = project.sandbox.path("store/index.redb");
    let mut bytes = std::fs::read(&index).unwrap();
    bytes[4096..].fill(0xA5); // the header stays
    std::fs::write(&index, bytes).unwrap();
    common::give_back(lock).unwrap();
    project.clean_build();
}

/// A server whose config does not work has no store, so its socket cannot depend on one. Two
/// folders with the same error, but with other settings (here other stores and homes), must
/// not share it: before, the stop in one folder ended the server of the other, whose
/// `--show-stats` then found no server ('Compile requests 0', 'Local disk'). Two test runs at
/// the same time did so in `builds_without_a_cache`.
#[test]
fn a_server_without_a_config_is_not_shared_with_other_settings() {
    let (mut first, mut second) = (Project::new(), Project::new());
    for project in [&mut first, &mut second] {
        project
            .env
            .push(("SLICECACHE_CONFIG", "/no/such/file".into()));
    }
    let started = first.sccache("--start-server");
    assert!(started.status.success(), "{started:?}");
    let reason = "slicecache: none, because the config file /no/such/file";
    assert!(
        first.show_stats().contains(reason),
        "{}",
        first.show_stats()
    );
    let _ = second.sccache("--stop-server");
    let stats = first.show_stats();
    assert!(
        stats.contains(reason),
        "the server of the first folder ended:\n{stats}"
    );
}

#[test]
fn the_server_of_another_sccache_is_never_used() {
    let mut project = Project::new();
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    other.set_nonblocking(true).unwrap();
    let port = other.local_addr().unwrap().port().to_string();
    project.env.push(("SCCACHE_SERVER_PORT", port));
    project.clean_build();
    project.stats("puts", 2);
    project
        .env
        .push(("SLICECACHE_CONFIG", "/no/such/file".into()));
    builds_without_a_cache(&project, "/no/such/file");
    let _ = project.sccache("--stop-server");
    let error = other.accept().unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
    project.env.pop();
}

#[test]
fn a_build_compiles_when_no_server_can_start() {
    let mut project = Project::new();
    // sccache makes a socket in the temp folder to wait for its server.
    project.env.push(("TMPDIR", "/no/such/folder".into()));
    let mut rustc = project.command(env!("CARGO_BIN_EXE_sccache"));
    rustc.args([
        "rustc",
        "--crate-type=lib",
        "--crate-name=two",
        "--emit=metadata",
    ]);
    rustc.args(["--out-dir", "."]).arg("two/src/lib.rs");
    let out = rustc.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("compiling locally"), "{stderr}");
}

#[test]
fn the_read_only_mode_of_sccache_stores_nothing() {
    let mut project = Project::new();
    project
        .env
        .push(("SCCACHE_LOCAL_RW_MODE", "READ_ONLY".into()));
    project.clean_build();
    assert_eq!(project.stats("misses", 2)["entries"], 0);
}

#[test]
fn a_store_that_another_daemon_has_does_not_stop_a_build() {
    let project = Project::new();
    let _daemon = project.sandbox.store("store").start();
    project.clean_build();
    let stats = project.show_stats();
    assert!(stats.contains("slicecache: none, because"), "{stats}");
}

/// Another process has the store for longer than a server waits at its start: in practice an
/// old server that still ends. The new server compiles without the cache meanwhile, and takes
/// the store soon after it is free, not only at its next start.
#[test]
fn a_server_takes_the_store_soon_after_it_is_free() {
    let project = Project::new();
    let daemon = project.sandbox.store("store").start();
    project.clean_build();
    let stats = project.show_stats();
    assert!(stats.contains("slicecache: none, because"), "{stats}");
    assert!(daemon.terminate().success());
    let free = std::time::Instant::now();
    while project.show_stats().contains("slicecache: none, because") {
        let waited = free.elapsed();
        assert!(
            waited < Duration::from_secs(3),
            "no store {waited:?} after it was free"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    project.clean_build();
    project.stats("puts", 2);
}

#[test]
fn damaged_data_does_not_stop_a_build() {
    let project = Project::new();
    project.clean_build();
    project.stats("puts", 2);
    assert!(project.sccache("--stop-server").status.success());
    for pack in common::packs(&project.sandbox) {
        let len = std::fs::metadata(&pack).unwrap().len();
        std::fs::write(&pack, vec![0; len as usize]).unwrap();
    }
    project.clean_build();
}

#[test]
fn the_client_side_mode_of_sccache_works_and_its_entries_stay_apart() {
    let mut project = Project::new();
    // sccache switches the client-side mode off while SCCACHE_LOG is set (config.rs).
    project.env.retain(|(name, _)| *name != "SCCACHE_LOG");
    project.start_server(); // a put before the open of the store is lost
    project.clean_build();
    project.stats("puts", 2);
    project.env.push(("SCCACHE_CLIENT_SIDE", "1".into()));
    project.clean_build();
    assert_eq!(project.stats("puts", 4)["hits"], 0);
    project.clean_build();
    project.stats("hits", 2);
    project.env.pop();
    project.clean_build();
    project.stats("hits", 4);
}

/// `cargo test` with a clean target folder: the program, a unit test in `two`, and an integration
/// test in `app` that uses `two` only through `one`.
#[cfg(target_os = "macos")]
mod linked {
    use super::*;

    impl Project {
        fn with_tests() -> Project {
            let mut project = Project::new();
            project.env.pop(); // the default is to cache programs
            project.write(
                "tests/it.rs",
                "#[test] fn it() { assert_eq!(one::text(), \"abab\") }",
            );
            project
        }

        /// Returns if the tests passed, and what cargo wrote.
        fn clean_test(&self) -> (bool, String) {
            let _ = std::fs::remove_dir_all(self.dir().join("target"));
            self.test()
        }

        fn test(&self) -> (bool, String) {
            let mut c = self.command(env!("CARGO"));
            let out = c.args(["test", "--workspace"]).env("RUST_BACKTRACE", "1");
            let out = out.output().unwrap();
            *self.last_build.lock().unwrap() = String::from_utf8_lossy(&out.stderr).into();
            let all = [out.stdout, out.stderr].concat();
            (out.status.success(), String::from_utf8(all).unwrap())
        }

        fn passes(&self) {
            let (passed, text) = self.clean_test();
            assert!(passed && text.contains("test it ... ok"), "{text}");
        }

        /// The test `it` links `libnumber.a` and prints what its function returns.
        fn link_number(&self) {
            let text = "#[link(name = \"number\")] unsafe extern \"C\" { fn number() -> u32; }
                 #[test] fn it() { println!(\"number {}\", unsafe { number() }); assert_eq!(one::text(), \"abab\") }";
            self.write("tests/it.rs", text);
        }

        /// What the test `it` prints, after a build with a clean target folder.
        fn number(&self) -> String {
            let _ = std::fs::remove_dir_all(self.dir().join("target"));
            let mut c = self.command(env!("CARGO"));
            let out = c
                .args(["test", "--test", "it", "--", "--nocapture"])
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            let after = text.split("number ").nth(1).expect(&text).to_owned();
            after.lines().next().unwrap().to_owned()
        }
    }

    /// Make `folder/libnumber.a`, whose function returns `number`.
    fn library(folder: &Path, number: u32) {
        std::fs::create_dir_all(folder).unwrap();
        let script = format!(
            "echo 'int number(void) {{ return {number}; }}' | cc -x c -c - -o n.o && \
             rm -f libnumber.a && ar rc libnumber.a n.o && rm n.o"
        );
        let mut shell = Command::new("sh");
        let made = shell.args(["-c", &script]).current_dir(folder);
        assert!(made.status().unwrap().success());
    }

    /// Two libraries, the program, the integration test, and the unit tests of three packages.
    const ALL: u64 = 7;

    #[test]
    fn test_programs_come_from_slicecache_and_run() {
        let project = Project::with_tests();
        project.passes();
        assert_eq!(project.stats("puts", ALL)["hits"], 0);
        project.passes();
        let stats = project.stats("hits", ALL);
        assert_eq!((&stats["puts"], &stats["errors"]), (&ALL.into(), &0.into()));
    }

    /// Folder A is gone when the build in folder B runs, so B can only use its own files.
    #[test]
    fn test_programs_come_from_slicecache_in_another_folder() {
        let mut project = Project::with_tests();
        project.passes();
        project.stats("puts", ALL);
        let moved = project.sandbox.path("folder-b-longer");
        std::fs::rename(project.dir(), &moved).unwrap();
        project.folder = "folder-b-longer".into();
        project.passes();
        let stats = project.stats("hits", ALL);
        let counts = (&stats["misses"], &stats["puts"], &stats["errors"]);
        assert_eq!(counts, (&ALL.into(), &ALL.into(), &0.into()));
    }

    #[test]
    fn a_change_deep_in_the_dependencies_reaches_the_test_program() {
        let project = Project::with_tests();
        project.passes();
        project.stats("puts", ALL);
        project.write(
            "two/src/lib.rs",
            "pub fn text() -> String { \"xy\".into() }",
        );
        let (passed, text) = project.clean_test();
        assert!(!passed && text.contains("xyxy"), "{text}");
        project.write(
            "two/src/lib.rs",
            "pub fn text() -> String { \"ab\".into() }",
        );
        project.passes();
    }

    /// Only the linker knows this library, so nothing but its report can show the change.
    #[test]
    fn a_change_of_a_native_library_reaches_the_test_program() {
        let project = Project::with_tests();
        let native = project.sandbox.path("native");
        std::fs::create_dir(&native).unwrap();
        let (first, second) = (native.join("first"), native.join("second"));
        std::fs::create_dir(&first).unwrap();
        library(&second, 1);
        let build = format!(
            "fn main() {{ for d in [{first:?}, {second:?}] {{ println!(\"cargo:rustc-link-search=native={{d}}\") }} println!(\"cargo:rustc-link-arg=-Wl,-rpath,/usr/local/lib\") }}"
        );
        project.write("build.rs", &build);
        project.link_number();
        let number = || project.number();
        assert_eq!(number(), "1");
        // Two libraries, the build script, the program and the test.
        project.stats("puts", 5);
        assert_eq!(number(), "1");
        project.stats("hits", 5);
        library(&second, 2); // the file that the linker read changes
        assert_eq!(number(), "2");
        library(&first, 3); // a file appears where the linker looks first
        assert_eq!(number(), "3");
    }

    #[test]
    fn a_failure_in_a_cached_test_program_names_its_line() {
        let project = Project::with_tests();
        let text = "#[test] fn it() {\n    inner()\n}\n#[inline(never)]\nfn inner() {\n    Option::<u8>::None.unwrap();\n}";
        project.write("tests/it.rs", text);
        for hits in [0, ALL] {
            let (passed, text) = project.clean_test();
            assert!(!passed, "{text}");
            project.stats("hits", hits);
            project.stats("puts", ALL);
            // Line 2 is only in the debug info, which is in files next to the program.
            assert!(text.contains("tests/it.rs:2:"), "{hits} hits: {text}");
        }
    }

    /// The worktree flow: B is a copy of A, and A stays.
    #[test]
    fn another_folder_never_runs_the_code_of_the_first() {
        let mut project = Project::with_tests();
        project.passes();
        project.stats("puts", ALL);
        project.copy_to("other-folder-b");
        project.passes();
        project.stats("hits", ALL);
        project.write(
            "two/src/lib.rs",
            "pub fn text() -> String { \"xy\".into() }",
        );
        // Not a clean build: cargo sees the change through the dep-info, which names B's files.
        let (passed, text) = project.test();
        assert!(!passed && text.contains("xyxy"), "{text}");
        project.folder = "src".into();
        project.passes();
    }

    /// A program that reads a file in its `OUT_DIR` at run time, and a library that keeps its
    /// `OUT_DIR` only in an inlined function, in the metadata: in another folder both compile
    /// again and read the files of that folder; a third build there hits.
    #[test]
    fn a_program_that_reads_its_out_dir_at_run_time_is_its_own_in_each_folder() {
        let mut project = Project::new();
        project.env.pop(); // the default is to cache programs
        let build = "fn main() { let out = std::env::var(\"OUT_DIR\").unwrap(); \
                     let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap(); \
                     std::fs::write(format!(\"{out}/data.txt\"), dir).unwrap() }";
        let lib = "#[inline] pub fn out() -> &'static str { env!(\"OUT_DIR\") }";
        project.add_library("three", "", lib, "0");
        project.write("three/build.rs", build);
        project.write("build.rs", build);
        let main = "fn read(dir: &str) -> String { std::fs::read_to_string(format!(\"{dir}/data.txt\")).unwrap() } \
                    fn main() { println!(\"{}\", read(env!(\"OUT_DIR\"))); println!(\"{}\", read(three::out())) }";
        project.write("src/main.rs", main);
        let printed = |project: &Project| {
            let dir = real(&project.dir());
            format!("{dir}\n{dir}/three\n")
        };
        assert_eq!(project.clean_run(), printed(&project));
        // Four crates and two build scripts.
        project.stats("puts", 6);
        project.copy_to("other-folder-b");
        assert_eq!(project.clean_run(), printed(&project));
        // `three` and the program compile again; the others hit.
        std::thread::sleep(std::time::Duration::from_secs(2));
        let second = project.stats("puts", 8);
        assert_eq!(second["misses"], 8);
        assert_eq!(project.clean_run(), printed(&project));
        std::thread::sleep(std::time::Duration::from_secs(2));
        let third = project.stats("puts", 8);
        assert_eq!(third["misses"], 8);
    }

    /// The build script names the folder of the native library only when it runs, so it is the
    /// same program in both folders, and the test has the same key in both.
    #[test]
    fn a_native_library_in_another_folder_is_its_own() {
        let mut project = Project::with_tests();
        let log = project.sandbox.path("sccache.log");
        project.env.push(("SCCACHE_LOG", "debug".into()));
        project.env.push(("SCCACHE_ERROR_LOG", text(&log)));
        let build = "fn main() { let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap(); \
                     println!(\"cargo:rustc-link-search=native={dir}/native\") }";
        project.write("build.rs", build);
        project.link_number();
        library(&project.dir().join("native"), 1);
        assert_eq!(project.number(), "1");
        // Two libraries, the build script, the program and the test.
        project.stats("puts", 5);
        project.copy_to("other-folder-b");
        library(&project.dir().join("native"), 2);
        assert_eq!(project.number(), "2");
        // The test was a hit by its key, and its record, checked with B's files, refused it.
        let changed = format!(
            "{}/native/libnumber.a changed since the link",
            real(&project.dir())
        );
        // The store gave all 5 entries; the server took 4 as hits.
        project.stats("hits", 5);
        let log = std::fs::read_to_string(&log).unwrap();
        assert!(log.contains(&changed), "{changed} is not in the log");
    }

    /// With both folders in `SCCACHE_BASEDIRS`, the record of B checks the files of B, not those
    /// of the first folder in the list.
    #[test]
    fn a_native_library_is_its_own_with_two_folders_in_the_basedirs() {
        native_library_with_basedirs(|root, a| format!("{root}/{a}:{root}/other-folder-b"));
    }

    /// Also when a folder that holds both comes first in the list: the record names the longest
    /// basedir that holds the folder of the build, as the key strips the longest.
    #[test]
    fn a_native_library_is_its_own_with_their_parent_first_in_the_basedirs() {
        native_library_with_basedirs(|root, a| format!("{root}:{root}/{a}:{root}/other-folder-b"));
    }

    /// A library that the build script copies into `OUT_DIR`, as the `cc` crate does. When the
    /// target folder moves out of the project, the record checks the copy in the new target
    /// folder, not the old copy that is still in the project.
    #[test]
    fn a_native_library_in_a_moved_target_folder_is_checked_there() {
        let mut project = Project::with_tests();
        let build = "fn main() { let out = std::env::var(\"OUT_DIR\").unwrap(); \
                     std::fs::copy(\"native/libnumber.a\", format!(\"{out}/libnumber.a\")).unwrap(); \
                     println!(\"cargo:rerun-if-changed=native/libnumber.a\"); \
                     println!(\"cargo:rustc-link-search=native={out}\") }";
        project.write("build.rs", build);
        let main = "#[link(name = \"number\")] unsafe extern \"C\" { fn number() -> u32; } \
                    fn main() { println!(\"number {}\", unsafe { number() }) }";
        project.write("src/main.rs", main);
        let run = |project: &Project, target: &Path| {
            let out = project
                .command(env!("CARGO"))
                .arg("build")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let app = Command::new(target.join("debug/app")).output().unwrap();
            String::from_utf8(app.stdout).unwrap()
        };
        library(&project.dir().join("native"), 1);
        let _ = std::fs::remove_dir_all(project.dir().join("target"));
        assert_eq!(run(&project, &project.dir().join("target")), "number 1\n");
        // The target folder of the first build stays.
        library(&project.dir().join("native"), 2);
        let elsewhere = project.sandbox.path("elsewhere");
        project.env.push(("CARGO_TARGET_DIR", text(&elsewhere)));
        assert_eq!(run(&project, &elsewhere), "number 2\n");
    }

    /// A build script that finds a library next to the project, through `..`, as many `-sys`
    /// crates do. Folder B has another parent, so another library: B must not take A's program.
    #[test]
    fn a_native_library_next_to_the_project_is_its_own_in_another_parent_folder() {
        let mut project = Project::with_tests();
        let build = "fn main() { let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap(); \
                     println!(\"cargo:rustc-link-search=native={dir}/../libs\") }";
        project.write("build.rs", build);
        let main = "#[link(name = \"number\")] unsafe extern \"C\" { fn number() -> u32; } \
                    fn main() { println!(\"number {}\", unsafe { number() }) }";
        project.write("src/main.rs", main);
        let run = |project: &Project| {
            let _ = std::fs::remove_dir_all(project.dir().join("target"));
            let out = project
                .command(env!("CARGO"))
                .arg("build")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let app = Command::new(project.dir().join("target/debug/app"))
                .output()
                .unwrap();
            String::from_utf8(app.stdout).unwrap()
        };
        library(&project.dir().join("../libs"), 1);
        assert_eq!(run(&project), "number 1\n");
        project.copy_to("other-parent/folder-b");
        library(&project.dir().join("../libs"), 2);
        assert_eq!(run(&project), "number 2\n");
    }

    /// `target` is a symlink to another disk, and the build script reaches the profile folder
    /// with `OUT_DIR/../../..`. The linker follows the symlink before it goes up, so the key
    /// must keep a path with `..` as it is.
    #[test]
    fn a_native_library_through_a_symlinked_target_folder_is_its_own() {
        let mut project = Project::with_tests();
        let build = "fn main() { let out = std::env::var(\"OUT_DIR\").unwrap(); \
                     let up = format!(\"{out}/../../..\"); \
                     std::fs::copy(\"native/libnumber.a\", format!(\"{up}/libnumber.a\")).unwrap(); \
                     println!(\"cargo:rerun-if-changed=native/libnumber.a\"); \
                     println!(\"cargo:rustc-link-search=native={up}\") }";
        project.write("build.rs", build);
        let main = "#[link(name = \"number\")] unsafe extern \"C\" { fn number() -> u32; } \
                    fn main() { println!(\"number {}\", unsafe { number() }) }";
        project.write("src/main.rs", main);
        let run = |project: &Project, outside: &str| {
            let target = project.sandbox.path(outside);
            let _ = std::fs::remove_dir_all(&target);
            let _ = std::fs::remove_file(project.dir().join("target"));
            std::fs::create_dir_all(&target).unwrap();
            std::os::unix::fs::symlink(&target, project.dir().join("target")).unwrap();
            let out = project
                .command(env!("CARGO"))
                .arg("build")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let app = Command::new(target.join("debug/app")).output().unwrap();
            String::from_utf8(app.stdout).unwrap()
        };
        library(&project.dir().join("native"), 1);
        assert_eq!(run(&project, "target-a"), "number 1\n");
        project.copy_to("other-folder-b");
        library(&project.dir().join("native"), 2);
        assert_eq!(run(&project, "target-b"), "number 2\n");
    }

    fn native_library_with_basedirs(basedirs: impl Fn(&str, &str) -> String) {
        let mut project = Project::with_tests();
        let root = real(&project.sandbox.path(""));
        let root = root.trim_end_matches('/');
        project
            .env
            .push(("SCCACHE_BASEDIRS", basedirs(root, &project.folder)));
        let build = "fn main() { let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap(); \
                     println!(\"cargo:rustc-link-search=native={dir}/native\") }";
        project.write("build.rs", build);
        project.link_number();
        library(&project.dir().join("native"), 1);
        assert_eq!(project.number(), "1");
        project.stats("puts", 5);
        project.copy_to("other-folder-b");
        library(&project.dir().join("native"), 2);
        assert_eq!(project.number(), "2");
    }
}
