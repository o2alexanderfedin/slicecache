//! C and C++ compiles through the linked `sccache`, in a sandbox that no other cache can see.

use super::Sandbox;
use serde_json::Value;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The sandbox of one C/C++ test. Each child process starts from an empty environment and gets
/// only paths in the sandbox, so it cannot reach the sccache, the config or the caches of the
/// user. Drop stops the server of the sandbox store.
pub struct CppSandbox {
    pub sandbox: Sandbox,
    /// Variables that the test adds to each child, after the sandbox variables.
    extra: Vec<(OsString, OsString)>,
}

impl CppSandbox {
    pub fn new() -> CppSandbox {
        let sandbox = Sandbox::new();
        std::fs::create_dir_all(sandbox.path("home")).unwrap();
        // An empty file: a missing file gives a run with no cache.
        std::fs::write(sandbox.path("config.toml"), "").unwrap();
        CppSandbox {
            sandbox,
            extra: Vec::new(),
        }
    }

    /// A path in the sandbox.
    pub fn path(&self, name: &str) -> PathBuf {
        self.sandbox.path(name)
    }

    /// The folder of the store of this sandbox.
    pub fn store(&self) -> PathBuf {
        self.path("store")
    }

    /// Add a variable to each child that starts after this call.
    pub fn env(&mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> &mut Self {
        self.extra.push((name.into(), value.into()));
        self
    }

    /// `program` in `cwd` with only the variables of the sandbox.
    pub fn command(&self, program: impl AsRef<OsStr>, cwd: &Path) -> Command {
        let home = self.path("home");
        let mut c = Command::new(program);
        c.current_dir(cwd)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", &home)
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("SLICECACHE_STORE", self.store())
            .env("SLICECACHE_CONFIG", self.path("config.toml"))
            // It must stay empty: the own cache of sccache is off.
            .env("SCCACHE_DIR", self.path("sccache-dir"));
        c.envs(self.extra.iter().map(|(name, value)| (name, value)));
        c
    }

    /// Run the linked `sccache` with `args` in the sandbox.
    pub fn sccache(&self, args: &[&str]) -> Output {
        let mut c = self.command(env!("CARGO_BIN_EXE_sccache"), &self.path(""));
        c.args(args).output().unwrap()
    }

    /// Compile through the linked `sccache`: `sccache <compiler> <args>` in `cwd`. The compile
    /// must pass.
    pub fn cc<S: AsRef<OsStr>>(&self, cwd: &Path, compiler: &str, args: &[S]) -> Output {
        let mut c = self.command(env!("CARGO_BIN_EXE_sccache"), cwd);
        let out = c.arg(compiler).args(args).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{compiler} failed: {stderr}");
        out
    }

    /// Wait until the stat `name` of the store is `wanted`, because the server ends puts after
    /// the compile. Then the stats of sccache must name the sandbox store.
    pub fn wait_for(&self, name: &str, wanted: u64) -> Value {
        for _ in 0..200 {
            let mut c = self.sandbox.store("store").command(&["stats", "--json"]);
            // There is no answer while the server starts.
            let stats: Value =
                serde_json::from_slice(&c.output().unwrap().stdout).unwrap_or_default();
            if stats[name] == wanted {
                let shown = self.show_stats();
                let store = format!("slicecache: {}", self.store().display());
                assert!(shown.contains(&store), "{shown}");
                return stats;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{name} is not {wanted}: {}", self.show_stats());
    }

    /// What `sccache --show-stats` writes.
    pub fn show_stats(&self) -> String {
        String::from_utf8(self.sccache(&["--show-stats"]).stdout).unwrap()
    }
}

/// The server ends with the test. Else it could write into the sandbox while that is removed.
impl Drop for CppSandbox {
    fn drop(&mut self) {
        let _ = self.sccache(&["--stop-server"]);
        if std::thread::panicking() {
            return; // the server can be one of other settings, and would hold the lock
        }
        if let Ok(lock) = File::open(self.path("store/daemon.lock")) {
            let _ = lock.lock(); // the server has it to its end
        }
    }
}

/// True when `bytes` hold `text`.
pub fn holds(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|w| w == text.as_bytes())
}

/// Copy the files and folders below `from` to `to`.
pub fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}
