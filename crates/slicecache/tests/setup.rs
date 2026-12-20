//! `slicecache setup` with a real cargo, in a home folder of its own.

mod common;

use common::{GROUP_KEY, Sandbox};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

struct Machine(Sandbox);

/// The server ends with the test.
impl Drop for Machine {
    fn drop(&mut self) {
        let _ = self
            .command(&self.program("sccache"))
            .arg("--stop-server")
            .output();
    }
}

impl Machine {
    fn new() -> Machine {
        let sandbox = Sandbox::new();
        std::fs::create_dir_all(sandbox.path("home")).unwrap();
        Machine(sandbox)
    }

    fn program(&self, name: &str) -> PathBuf {
        self.0.path("home/.local/share/slicecache/bin").join(name)
    }

    fn command(&self, program: &std::path::Path) -> Command {
        let rustup = || PathBuf::from(std::env::var_os("HOME").unwrap()).join(".rustup");
        let mut c = Command::new(program);
        c.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.0.path("home"))
            .env("SCCACHE_IDLE_TIMEOUT", "60") // a failed test leaves no server
            .env(
                "RUSTUP_HOME",
                std::env::var_os("RUSTUP_HOME").map_or_else(rustup, PathBuf::from),
            );
        if let Some(toolchain) = std::env::var_os("RUSTUP_TOOLCHAIN") {
            c.env("RUSTUP_TOOLCHAIN", toolchain);
        }
        c
    }

    fn setup(&self, flags: &[&str], input: &str) -> Output {
        let mut c = self.command(env!("CARGO_BIN_EXE_slicecache").as_ref());
        c.arg("setup").args(flags);
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().unwrap();
        // It fails when the program does not read its input.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        child.wait_with_output().unwrap()
    }

    fn good_setup(&self, flags: &[&str], input: &str) -> String {
        let out = self.setup(flags, input);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.path("home").join(file)).unwrap()
    }

    /// A clean build of a project that has no settings for a cache.
    fn build(&self, project: &str) {
        let folder = self.0.path(project);
        std::fs::create_dir_all(folder.join("src")).unwrap();
        let manifest =
            format!("[package]\nname = \"{project}\"\nedition = \"2024\"\n[workspace]\n");
        std::fs::write(folder.join("Cargo.toml"), manifest).unwrap();
        std::fs::write(folder.join("src/lib.rs"), "pub fn f() {}").unwrap();
        let _ = std::fs::remove_dir_all(folder.join("target"));
        let mut c = self.command(env!("CARGO").as_ref());
        let out = c.current_dir(&folder).arg("build").output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }

    /// Wait for the number, because puts go on after a build.
    fn wait_for(&self, name: &str, wanted: u64) {
        let mut stats = serde_json::Value::Null;
        for _ in 0..200 {
            let mut c = self.command(&self.program("slicecache"));
            let out = c.args(["stats", "--json"]).output().unwrap();
            stats = serde_json::from_slice(&out.stdout).unwrap_or_default();
            if stats[name] == wanted {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{name} is not {wanted}: {stats}");
    }
}

#[test]
fn one_command_gives_all_projects_one_cache_and_one_command_stops_it() {
    let machine = Machine::new();
    machine.good_setup(&[], "");
    let on = machine.read(".cargo/config.toml");
    machine.build("one");
    machine.build("two");
    machine.wait_for("puts", 2);
    machine.build("one");
    machine.build("two");
    machine.wait_for("hits", 2);

    machine.good_setup(&[], "");
    assert_eq!(machine.read(".cargo/config.toml"), on);

    machine.good_setup(&["--off"], "");
    assert!(!machine.read(".cargo/config.toml").contains("sccache"));
    machine.build("one"); // it works without the cache
    let stats = machine
        .command(&machine.program("slicecache"))
        .arg("stats")
        .output();
    assert!(!stats.unwrap().status.success(), "no server runs");
}

#[test]
fn share_makes_one_private_key_and_join_takes_it() {
    let first = Machine::new();
    let config = ".config/slicecache/config.toml";
    let path = first.0.path("home").join(config);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "mdns = false").unwrap();
    let said = first.good_setup(&["--share"], "");
    let text = first.read(config);
    let key = text.split('"').nth(1).unwrap();
    assert_eq!(text, format!("group_key = \"{key}\"\nmdns = false"));
    assert!(said.contains(key));
    let mode = |path: PathBuf| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(path), 0o600);
    assert!(first.good_setup(&["--share"], "").contains(key));
    assert_eq!(first.read(config), text);

    let second = Machine::new();
    second.good_setup(&["--join"], &format!(" {key}\n"));
    assert_eq!(second.read(config), format!("group_key = \"{key}\"\n"));
    assert_eq!(mode(second.0.path("home").join(config)), 0o600);
    assert!(!second.setup(&["--join"], GROUP_KEY).status.success());
    assert_eq!(second.read(config), format!("group_key = \"{key}\"\n"));
}

#[test]
fn a_refusal_changes_nothing() {
    let machine = Machine::new();
    let cargo = machine.0.path("home/.cargo");
    std::fs::create_dir_all(&cargo).unwrap();
    let other = "[build]\nrustc-wrapper = \"other\"\n";
    std::fs::write(cargo.join("config.toml"), other).unwrap();
    assert!(!machine.setup(&[], "").status.success());
    assert_eq!(machine.read(".cargo/config.toml"), other);
    std::fs::remove_file(cargo.join("config.toml")).unwrap();
    assert!(!machine.setup(&["--join"], "no key\n").status.success());
    assert!(!cargo.join("config.toml").exists());
    std::fs::write(cargo.join("config"), "").unwrap();
    assert!(!machine.setup(&[], "").status.success());
    assert!(!machine.program("sccache").exists());
}
