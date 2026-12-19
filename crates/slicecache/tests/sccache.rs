//! Real cargo builds through the program `sccache`.

mod common;

use common::Sandbox;
use serde_json::Value;
use std::fs::File;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A cargo project with two libraries and a program, and the cache that builds it.
struct Project {
    sandbox: Sandbox,
    /// Settings of sccache and slicecache for each build.
    env: Vec<(&'static str, String)>,
}

/// The server ends with the test. Else it could write into the sandbox while that is removed.
impl Drop for Project {
    fn drop(&mut self) {
        let _ = self.sccache("--stop-server");
        if std::thread::panicking() {
            return; // the server can be one of other settings, and would hold the lock
        }
        if let Ok(lock) = File::open(self.sandbox.path("store/daemon.lock")) {
            let _ = lock.lock(); // the server has it to its end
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
        let env = vec![("SLICECACHE_STORE", text(&sandbox.path("store")))];
        Project { sandbox, env }
    }

    fn command(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.current_dir(self.sandbox.path("src"))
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

    /// Build all from nothing and run the program. The build must pass and give the right
    /// program in each test, also with a broken cache.
    fn clean_build(&self) {
        let target = self.sandbox.path("src/target");
        if target.exists() {
            std::fs::remove_dir_all(&target).unwrap();
        }
        let out = self.command(env!("CARGO")).arg("build").output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        let app = Command::new(target.join("debug/app")).output().unwrap();
        assert_eq!(app.stdout, b"abab");
        assert!(!self.sandbox.path("sccache-dir").exists());
    }

    /// Wait until the server has ended the puts, which go on after a build.
    fn stats(&self, name: &str, wanted: u64) -> Value {
        for _ in 0..100 {
            let mut c = self.sandbox.store("store").command(&["stats", "--json"]);
            let stats: Value = serde_json::from_slice(&c.output().unwrap().stdout).unwrap();
            if stats[name] == wanted {
                return stats;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{name} is not {wanted}: {}", self.show_stats());
    }

    fn show_stats(&self) -> String {
        String::from_utf8(self.sccache("--show-stats").stdout).unwrap()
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

#[test]
fn entries_survive_the_end_of_the_server() {
    let project = Project::new();
    project.clean_build();
    project.stats("puts", 2);
    assert!(project.sccache("--stop-server").status.success());
    project.clean_build();
    assert_eq!(project.stats("hits", 2)["puts"], 0);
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
    project.stats("puts", 2);
}

#[test]
fn a_killed_server_does_not_stop_a_build() {
    let project = Project::new();
    project.clean_build();
    project.stats("puts", 2);
    let socket = project.sandbox.path("store/daemon.sock");
    let killed = Command::new("sh")
        .args(["-c", "kill -9 $(lsof -t \"$0\")", &text(&socket)])
        .status();
    assert!(killed.unwrap().success());
    project.clean_build();
    project.stats("hits", 2);
}

/// Build with a store or settings that cannot work. `--show-stats` must give the reason.
fn builds_without_a_cache(project: &Project, reason: &str) {
    project.clean_build();
    let stats = project.show_stats();
    let wanted = "slicecache: none, because";
    assert!(stats.contains(wanted) && stats.contains(reason), "{stats}");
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
    drop(lock);
    project.clean_build();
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
