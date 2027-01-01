//! C and C++ compiles through the linked `sccache`, in a sandbox that no other cache can see.

use super::Sandbox;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The CI variable: a comma list of tools that must be on `PATH`. A test that needs one of them
/// fails when it is missing, and does not skip. Only for the tests, so `--help` does not show it.
pub const REQUIRE_TOOLS: &str = "SLICECACHE_TEST_REQUIRE_TOOLS";

/// The sandbox of one C/C++ test. Each child process starts from an empty environment and gets
/// only paths in the sandbox, so it cannot reach the sccache, the config or the caches of the
/// user. Drop stops what the test started (see [`CppSandbox::stop`]).
pub struct CppSandbox {
    pub sandbox: Sandbox,
    /// Variables that the test adds to each child, after the sandbox variables.
    extra: Vec<(OsString, OsString)>,
    /// The test uses ccache, so teardown stops its storage helpers.
    ccache: bool,
    /// Teardown ran.
    stopped: bool,
    /// The first compile found its server, or the test lets it start one (see [`Self::serve`]).
    served: AtomicBool,
    /// The compilers that have a kept probe answer (see [`Self::keep_probe_answer`]).
    probed: Mutex<BTreeSet<String>>,
}

impl CppSandbox {
    pub fn new() -> CppSandbox {
        let sandbox = Sandbox::new();
        std::fs::create_dir_all(sandbox.path("home")).unwrap();
        // An empty file: a missing file gives a run with no cache.
        std::fs::write(sandbox.path("config.toml"), "").unwrap();
        std::fs::write(sandbox.path("sccache.conf"), "").unwrap();
        std::fs::create_dir_all(sandbox.path("tmp")).unwrap();
        CppSandbox {
            sandbox,
            extra: Vec::new(),
            ccache: false,
            stopped: false,
            served: AtomicBool::new(false),
            probed: Mutex::default(),
        }
    }

    /// Also the variables of ccache, with its cache and config in the sandbox. Teardown then
    /// also stops the storage helpers of ccache.
    pub fn with_ccache(mut self) -> Self {
        std::fs::write(self.path("ccache.conf"), "").unwrap();
        let (dir, conf) = (self.path("ccache"), self.path("ccache.conf"));
        self.env("CCACHE_DIR", dir).env("CCACHE_CONFIGPATH", conf);
        self.ccache = true;
        self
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
            .env("SCCACHE_DIR", self.path("sccache-dir"))
            .env("SCCACHE_CONF", self.path("sccache.conf"))
            // Short, because the sandbox is below /tmp.
            .env("TMPDIR", self.path("tmp"))
            // The default mode of durability is lazy. The tests use immediate, so that a put is
            // in the index when it is acknowledged; a test that wants lazy puts sets lazy
            // itself with `env`, which comes later and wins.
            .env("SLICECACHE_DURABILITY", "immediate")
            // Direct mode is on by default. The tests count preprocessor runs, misses and hits
            // with direct mode off; a test that wants direct mode sets it with `env`
            // (`direct_sandbox`), which comes later and wins. The test
            // `direct_mode_is_on_by_default` checks the real default with an empty value.
            .env("SLICECACHE_DIRECT_MODE", "false");
        c.envs(self.extra.iter().map(|(name, value)| (name, value)));
        c
    }

    /// Run the linked `sccache` with `args` in the sandbox.
    pub fn sccache(&self, args: &[&str]) -> Output {
        let mut c = self.command(env!("CARGO_BIN_EXE_sccache"), &self.path(""));
        c.args(args).output().unwrap()
    }

    /// Before the first compile of the test: start the server in `cwd` with the variables `env`
    /// of that compile, and wait until it listens (see [`Self::start_server_in`]). A server that
    /// does not start is left to the compile, which shows why. A test in which no server can
    /// listen on [`Self::server_socket`] calls [`Self::first_compile_starts_the_server`]:
    /// "Timed out" can also come from a start that fails after the client stopped waiting.
    pub fn serve(&self, cwd: &Path, env: &[(&str, &str)]) {
        if self.served.swap(true, Ordering::Relaxed) || connects(&self.server_socket()) {
            return;
        }
        if let Err(text) = self.start(cwd, env, Duration::from_secs(120)) {
            eprintln!("no server before the first compile: {text}");
        }
    }

    /// Start the server of the sandbox and wait until it listens. See [`Self::start_server_in`].
    pub fn start_server(&self) {
        self.start_server_in(&self.path(""), &[]);
    }

    /// Start the server in `cwd` with the variables `env` added, and wait until it listens. A
    /// test that counts what its first compiles store starts the server first.
    ///
    /// The client of a compile waits `server_startup_timeout_ms` (10 s) for the server that it
    /// starts. Then it compiles without the cache, by design, and that compile stores nothing.
    /// On a busy machine a start took longer: 12 to 19 s at load 550. The server goes on after
    /// its client stopped waiting, so `--start-server` can say "Timed out" for a server that
    /// listens a little later.
    pub fn start_server_in(&self, cwd: &Path, env: &[(&str, &str)]) {
        self.served.store(true, Ordering::Relaxed);
        // Only against a test that never ends.
        if let Err(text) = self.start(cwd, env, Duration::from_secs(600)) {
            panic!("the server did not start: {text}");
        }
    }

    /// `--start-server`, then a wait of at most `wait` until the server listens and has opened
    /// the store, or says why it has none.
    fn start(&self, cwd: &Path, env: &[(&str, &str)], wait: Duration) -> Result<(), String> {
        let mut c = self.command(env!("CARGO_BIN_EXE_sccache"), cwd);
        let started = c.arg("--start-server").envs(env.iter().copied()).output();
        let started = started.unwrap();
        let text = String::from_utf8_lossy(&started.stderr);
        let late = text.contains("Timed out waiting for server startup");
        if !started.status.success() && !late {
            return Err(text.into_owned());
        }
        let (socket, start) = (self.server_socket(), Instant::now());
        while !connects(&socket) {
            if start.elapsed() > wait {
                let socket = socket.display();
                return Err(format!(
                    "{text}no server listens on {socket} after {wait:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        // The gets wait for the open of the store at most 3 s in total, and a put never waits
        // (late_cache.rs): a compile before the open can be a miss whose put is lost. The tests
        // count what their compiles store.
        while self.stats().is_null() {
            let shown = self.show_stats();
            if shown.contains("slicecache: none, because") && !shown.contains("because it starts") {
                break; // the open failed, or another process has the store
            }
            if start.elapsed() > wait {
                return Err(format!(
                    "{text}the store did not open after {wait:?}: {shown}"
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    /// The first compile starts the server, as in a build with no server: [`Self::serve`] does
    /// nothing. Its compiles can end before the server has opened the store: then each one is a
    /// miss, and its put is lost.
    pub fn first_compile_starts_the_server(&self) {
        self.served.store(true, Ordering::Relaxed);
    }

    /// Before a compile with `compiler` in `cwd` with the variables `env`: the probe of the
    /// compiler has a kept answer, and the first compile finds the server. See
    /// [`Self::keep_probe_answer`] and [`Self::serve`].
    pub fn ready(&self, compiler: &str, cwd: &Path, env: &[(&str, &str)]) {
        self.keep_probe_answer(compiler);
        self.serve(cwd, env);
    }

    /// Compile until the probe of `compiler` has a kept answer, once per compiler and sandbox.
    ///
    /// The client of a compile asks the compiler (`--version`) if it takes `-ffile-prefix-map`,
    /// and keeps the answer under the HOME of the sandbox (compiler_version.rs). A probe that
    /// takes more than 10 s gives no map, by design, and is not kept: on a busy machine (load
    /// 500 to 800) `cc --version` took 10 to 26 s. The object then holds the folder of the
    /// compile and differs from a compile with the map. A user machine keeps the first answer
    /// that comes; the test does so before it compiles what it checks. These compiles run
    /// without a server (a socket folder that others can open), so they store nothing. With a
    /// basedir of the user, the rule is off and there is no probe.
    pub fn keep_probe_answer(&self, compiler: &str) {
        let mut probed = self.probed.lock().unwrap();
        let rule_off = self
            .extra
            .iter()
            .any(|(name, _)| name == "SCCACHE_BASEDIRS");
        if rule_off || probed.contains(compiler) {
            return;
        }
        // A compiler can be a path: the folder gets a number.
        let dir = self.path(&format!("probe-{}", probed.len()));
        let sockets = dir.join("sockets");
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(&sockets).unwrap();
        std::fs::set_permissions(&sockets, PermissionsExt::from_mode(0o777)).unwrap();
        let source = if compiler.contains("++") {
            "p.cpp"
        } else {
            "p.c"
        };
        std::fs::write(dir.join(source), "int p(void) { return 0; }\n").unwrap();
        // One file per compiler.
        let answers = self.path("home/.local/state/slicecache/compilers");
        let kept = || std::fs::read_dir(&answers).map_or(0, |files| files.count());
        let before = kept();
        // Only against a test that never ends.
        let what = format!("the probe of {compiler} keeps no answer");
        poll(Duration::from_secs(600), &what, || {
            let mut c = self.command(env!("CARGO_BIN_EXE_sccache"), &dir);
            c.env("SLICECACHE_OLD_SERVER_SOCKET", sockets.join("s.sock"));
            let out = c.args([compiler, "-g", "-c", source, "-o", "p.o"]);
            let out = out.output().unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{compiler} failed: {stderr}");
            kept() > before
        });
        probed.insert(compiler.to_owned());
    }

    /// Compile through the linked `sccache`: `sccache <compiler> <args>` in `cwd`. The compile
    /// must pass. See [`Self::ready`].
    pub fn cc<S: AsRef<OsStr>>(&self, cwd: &Path, compiler: &str, args: &[S]) -> Output {
        self.ready(compiler, cwd, &[]);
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
            let stats = self.stats();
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

    /// Wait until the stat `name` of the store is `min` or more. Then the stats of sccache must
    /// name the sandbox store.
    pub fn wait_at_least(&self, name: &str, min: u64) -> Value {
        for _ in 0..200 {
            let stats = self.stats();
            if stats[name].as_u64().is_some_and(|n| n >= min) {
                let shown = self.show_stats();
                let store = format!("slicecache: {}", self.store().display());
                assert!(shown.contains(&store), "{shown}");
                return stats;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{name} is not {min} or more: {}", self.show_stats());
    }

    /// What `slicecache stats --json` gives for the store, or `Null` while the server starts.
    pub fn stats(&self) -> Value {
        let mut c = self.sandbox.store("store").command(&["stats", "--json"]);
        serde_json::from_slice(&c.output().unwrap().stdout).unwrap_or_default()
    }

    /// What `sccache --show-stats` writes.
    pub fn show_stats(&self) -> String {
        String::from_utf8(self.sccache(&["--show-stats"]).stdout).unwrap()
    }

    /// The socket of the sccache server of this store.
    pub fn server_socket(&self) -> PathBuf {
        slicecache::sccache_socket(&self.store())
    }

    /// The CRSH socket of the store owner of this sandbox (see [`crsh_socket`]).
    pub fn crsh_socket(&self) -> PathBuf {
        crsh_socket(&self.store())
    }

    /// True when ccache 4.13 or later is on `PATH`. When it is not, a test that needs it skips
    /// (it prints why), unless the CI variable [`REQUIRE_TOOLS`] names ccache: then it fails.
    pub fn ccache_ready(&self) -> bool {
        if !self.require_tool("ccache") {
            return false;
        }
        let out = self
            .command("ccache", &self.path(""))
            .arg("--version")
            .output();
        let text = out.map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
        let text = text.unwrap_or_default();
        if ccache_new_enough(&text) {
            return true;
        }
        let first = text.lines().next().unwrap_or("no version");
        if required("ccache") {
            panic!("ccache is older than 4.13 ({first}), and {REQUIRE_TOOLS} requires it");
        }
        eprintln!("skipped: ccache is older than 4.13 ({first})");
        false
    }

    /// Point ccache at the store of this sandbox through the helper program `helper`, with the
    /// three variables that `slicecache setup --ccache` writes. Returns the URL.
    pub fn use_ccache_helper(&mut self, helper: &Path) -> String {
        let url = ccache_url(helper, &self.path("config.toml"), &self.store());
        self.env("CCACHE_REMOTE_STORAGE", &url)
            .env("CCACHE_REMOTE_ONLY", "1")
            .env("CCACHE_NOCOMPRESS", "1");
        url
    }

    /// Run `ccache <args>` in `cwd` with the variables of the sandbox.
    pub fn ccache<S: AsRef<OsStr>>(&self, cwd: &Path, args: &[S]) -> Output {
        self.command("ccache", cwd).args(args).output().unwrap()
    }

    /// The counters of `ccache --print-stats` of the sandbox.
    pub fn ccache_stats(&self) -> BTreeMap<String, u64> {
        let out = self.ccache(&self.path(""), &["--print-stats"]);
        ccache_stats(&String::from_utf8_lossy(&out.stdout))
    }

    /// `slicecache stats --json` of the sandbox store. `Null` when no owner answers.
    pub fn store_stats(&self) -> Value {
        let mut c = self.sandbox.store("store").command(&["stats", "--json"]);
        serde_json::from_slice(&c.output().unwrap().stdout).unwrap_or_default()
    }

    /// True when the program `name` is on `PATH`. When it is not, a test that needs it skips,
    /// unless the CI variable [`REQUIRE_TOOLS`] names it: then it fails.
    pub fn require_tool(&self, name: &str) -> bool {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let found = std::env::split_paths(&path).any(|folder| {
            let metadata = std::fs::metadata(folder.join(name));
            metadata.is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        });
        if !found && required(name) {
            panic!("{name} is not on PATH, and {REQUIRE_TOOLS} requires it");
        }
        if !found {
            eprintln!("skipped: {name} is not on PATH");
        }
        found
    }

    /// Stop what the test started, one time: the storage helpers of ccache (when the test uses
    /// ccache), then the sccache server, then wait until the server gives the store lock back.
    /// Returns each command that ran, with its exit status.
    pub fn stop(&mut self) -> Vec<(String, ExitStatus)> {
        if std::mem::replace(&mut self.stopped, true) {
            return Vec::new();
        }
        let mut statuses = Vec::new();
        if self.ccache {
            let mut c = self.command("ccache", &self.path(""));
            if let Ok(status) = c.arg("--stop-storage-helpers").status() {
                statuses.push(("ccache --stop-storage-helpers".to_owned(), status));
            }
        }
        let stopped = self.sccache(&["--stop-server"]);
        statuses.push(("sccache --stop-server".to_owned(), stopped.status));
        // When the thread panics, the server can be one of other settings, and would hold the
        // lock.
        let lock = self.path("store/daemon.lock");
        if !std::thread::panicking() && lock.exists() {
            super::wait_for_unlock(&lock).unwrap(); // the server has it to its end
        }
        statuses
    }
}

/// The server ends with the test. Else it could write into the sandbox while that is removed.
impl Drop for CppSandbox {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The `-ffile-prefix-map` flags that slicecache adds for a project at `root`, in its order: one
/// for each spelling of the root (as written, and with no symbolic link), the shorter first.
pub fn prefix_maps(root: &Path) -> Vec<String> {
    let written = root.to_str().unwrap().to_owned();
    let real = std::fs::canonicalize(root).unwrap();
    let mut spellings = [written, real.to_str().unwrap().to_owned()];
    spellings.sort_by_key(String::len);
    spellings
        .iter()
        .map(|s| format!("-ffile-prefix-map={s}=."))
        .collect()
}

/// The PID of the process that listens on `socket`, or `None` when no process does: no socket
/// file, or a file that a process left when it ended. The kernel tells it: a connect to the
/// socket, then the credentials of the peer. The socket must be in a sandbox below `/tmp/slc-`,
/// so that a test never signals a process of the user.
///
/// Not `lsof`: it reads all processes, so on a busy machine one call took 25 s at load 250 and
/// 80 to 112 s at load 550, and some calls then failed (exit 1, no PID, 'status error on' a name
/// of garbage bytes) while the listener ran.
pub fn pid_on(socket: &Path) -> Option<u32> {
    assert!(
        socket.starts_with("/tmp") && text(socket).contains("/slc-"),
        "{socket:?}"
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .unwrap();
    let pid = runtime.block_on(async {
        let stream = tokio::net::UnixStream::connect(socket).await.ok()?;
        stream.peer_cred().ok()?.pid()
    })?;
    let pid = u32::try_from(pid).unwrap();
    assert_ne!(pid, std::process::id(), "the test itself has {socket:?}");
    Some(pid)
}

/// True when a process listens on `socket`.
pub fn connects(socket: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(socket).is_ok()
}

/// Wait until a process listens on `socket`, at most `limit`, and return its PID (see
/// [`pid_on`]). Panics with `what` at the limit.
pub fn wait_for_listener(socket: &Path, limit: Duration, what: &str) -> u32 {
    let mut pid = None;
    poll(limit, what, || {
        pid = pid_on(socket);
        pid.is_some()
    });
    pid.unwrap()
}

/// Write a held compiler, the sh script `cc`, into `dir` and return its path. For a compile of a
/// C file in `src` (`-c` and an argument `src/*.c`), it adds its PID as a line to `marker`. When
/// that line comes after the first `free` lines, it then waits while the file `hold` is there.
/// Then it runs the `cc` of `PATH`. Other runs, for example the `-c -` of sccache that asks for
/// the version of the assembler, or a compile of [`CppSandbox::keep_probe_answer`], run that
/// `cc` at once and add no line. So a test holds a compile
/// in a known state, adds a fault, and then removes `hold`: no time window has to fit. Its name
/// is `cc`, because slicecache adds its path maps only for a compiler with the name of GCC or
/// Clang. `dir` must not be on `PATH`.
///
/// It returns after a first run of the new file (see [`warm_up`]), with no `-c`, so with no
/// marker line: on a busy Mac the first exec of a new file took more than 60 s, longer than
/// the time limits of the tests that use the compiler.
pub fn held_compiler(dir: &Path, marker: &Path, free: usize, hold: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("cc");
    let (marker, hold) = (marker.display(), hold.display());
    let script = format!(
        "#!/bin/sh\nc=\nsource=\nfor a in \"$@\"; do\n  case \"$a\" in\n    \
         -c) c=1 ;;\n    src/*.c) source=1 ;;\n  esac\ndone\n\
         if [ -n \"$c\" ] && [ -n \"$source\" ]; then\n  \
         echo \"$$\" >> '{marker}'\n  \
         if [ \"$(grep -c '' '{marker}')\" -gt {free} ]; then\n    \
         while [ -e '{hold}' ]; do sleep 0.05; done\n  fi\nfi\nexec cc \"$@\"\n"
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    warm_up(&path);
    path
}

/// The lines of the marker file of the held compiler.
pub fn lines(marker: &Path) -> usize {
    std::fs::read_to_string(marker).map_or(0, |t| t.lines().count())
}

/// Poll `done` every 50 ms for at most `limit`. Panics with `what` at the limit.
pub fn poll(limit: Duration, what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "{what} after {limit:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The jobs of [`make`]: a parallel build runs in batches of this many compiles.
pub const JOBS: usize = 4;

/// Run `make -j4` ([`JOBS`]) in `root` and return its stderr. `during` runs while make runs. The build must
/// exit with 0 in at most 120 s.
pub fn make(cache: &CppSandbox, root: &Path, during: impl FnOnce(&mut Child)) -> String {
    // With ccache, the storage helper starts the server, and ccache compiles.
    if !cache.ccache {
        cache.ready("cc", root, &[]);
    }
    let mut c = cache.command("make", root);
    let mut child = c
        .arg(format!("-j{JOBS}"))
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

/// A process that `kill -STOP` paused. Drop sends `kill -CONT`. Declare it after the sandboxes
/// of the test, so that it drops first and the teardown can stop the server.
pub struct Paused(u32);

impl Paused {
    pub fn new(pid: u32) -> Paused {
        let status = Command::new("kill")
            .args(["-STOP", &pid.to_string()])
            .status();
        assert!(status.unwrap().success(), "kill -STOP {pid}");
        Paused(pid)
    }
}

impl Drop for Paused {
    fn drop(&mut self) {
        let _ = Command::new("kill")
            .args(["-CONT", &self.0.to_string()])
            .status();
    }
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

/// The socket on which the owner of `store` serves ccache frames.
pub fn crsh_socket(store: &Path) -> PathBuf {
    slicecache::crsh_socket(store)
}

/// The helper form of the ccache URL. The sandbox paths have no space, so they need no
/// percent-encoding.
pub fn ccache_url(helper: &Path, config: &Path, store: &Path) -> String {
    format!(
        "slicecache://local helper={} @config={} @store={}",
        helper.display(),
        config.display(),
        store.display()
    )
}

/// True when the first line of `ccache --version` names 4.13 or later.
pub fn ccache_new_enough(version_text: &str) -> bool {
    let first = version_text.lines().next().unwrap_or_default();
    let Some(version) = first.strip_prefix("ccache version ") else {
        return false;
    };
    let mut parts = version.trim().split('.').map(|part| part.parse::<u32>());
    match (parts.next(), parts.next()) {
        (Some(Ok(major)), Some(Ok(minor))) => (major, minor) >= (4, 13),
        _ => false,
    }
}

/// The `name<TAB>value` lines of `ccache --print-stats`.
pub fn ccache_stats(print_stats: &str) -> BTreeMap<String, u64> {
    let pairs = print_stats.lines().filter_map(|line| {
        let (name, value) = line.split_once('\t')?;
        Some((name.to_owned(), value.trim().parse().ok()?))
    });
    pairs.collect()
}

/// Run a program once with no variables, so that the next start is fast. macOS checks a new
/// program file at its first start, and on a loaded machine that took 20 s: longer than the
/// 10 s that ccache waits for a helper. The program may fail.
///
/// On Linux, a start can also fail with "Text file busy" just after a test copies or writes
/// the program. Tests run in threads of one process: when another test starts a process while
/// this file is open for writing, the new process keeps a copy of that file handle until its
/// exec. So try again while the file is busy, and panic if it stays busy. Any other start
/// error (no such file, no right to run it) panics at once. After a return, the program starts.
pub fn warm_up(program: &Path) {
    let limit = Instant::now() + Duration::from_secs(10);
    loop {
        match Command::new(program).env_clear().output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                assert!(
                    Instant::now() < limit,
                    "{} stays busy: {e}",
                    program.display()
                );
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => panic!("{} does not start: {e}", program.display()),
            Ok(_) => return,
        }
    }
}

/// Wait until `path` exists, at most `limit`. True when it does.
pub fn wait_for_file(path: &Path, limit: Duration) -> bool {
    let step = Duration::from_millis(20);
    for _ in 0..limit.as_millis() / step.as_millis() {
        if path.exists() {
            return true;
        }
        std::thread::sleep(step);
    }
    path.exists()
}

/// True when the CI variable [`REQUIRE_TOOLS`] names the program `name`.
pub fn required(name: &str) -> bool {
    let required = std::env::var(REQUIRE_TOOLS).unwrap_or_default();
    required.split(',').any(|tool| tool.trim() == name)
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

/// The stage records of `op` in `timings`, the file of `SLICECACHE_TIMINGS`. The file may not
/// exist yet, and its last line may be one that is still written: it is left out.
pub fn records(timings: &Path, op: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(timings).unwrap_or_default();
    let lines = text
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok());
    lines.filter(|record| record["op"] == op).collect()
}

/// The length of the file at `path`, 0 when there is none.
pub fn file_len(path: &Path) -> usize {
    std::fs::metadata(path).map_or(0, |meta| meta.len() as usize)
}

/// GET_DEADLINE in ccache_helper/owner.rs: the helper answers a get with an error when the
/// owner does not answer in this time.
pub const GET_DEADLINE: Duration = Duration::from_secs(5);

/// The time of a ccache log line `[<date>T<hh:mm:ss.micros> <pid>] <text>`, in seconds of the
/// day, and its pid.
pub fn log_time(line: &str) -> Option<(f64, &str)> {
    let (time, rest) = line.strip_prefix('[')?.split_once('T')?.1.split_once(' ')?;
    let pid = rest.split_once(']')?.0;
    let parts: Vec<f64> = time
        .split(':')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    match parts[..] {
        [h, m, s] => Some((h * 3600.0 + m * 60.0 + s, pid)),
        _ => None,
    }
}

/// How long ccache waited for its last failed get, by the clock of ccache: from the line before
/// it in the same ccache process to the line of the failed get. ccache sends the get after that
/// line (after the start of the helper, when this compile starts it) and logs nothing while it
/// waits, so the wait is not shorter than this. The text is the same in ccache 4.13 and 4.14.4:
/// `Remote storage get failed: {}` in `storage/remote/helper.cpp`. A busy machine makes the
/// whole compile slow (at load 230 ccache took 20 s to find the type of the compiler), but not
/// this wait.
pub fn get_wait(log: &str) -> Duration {
    let end = "] Remote storage get failed";
    let last = log.lines().rev().find(|l| l.contains(end));
    let pid = last.and_then(log_time).map(|(_, pid)| pid.to_owned());
    let pid = pid.unwrap_or_else(|| panic!("no '{end}' in the log:\n{log}"));
    let before = |l: &str| !l.contains(end) && log_time(l).is_some_and(|(_, p)| p == pid);
    log_wait(log, before, end)
}

/// The time by the clock of ccache from the last line before the last `end` line that `begins`
/// matches, to that `end` line. Both lines must come from the same ccache process.
pub fn log_wait(log: &str, begins: impl Fn(&str) -> bool, end: &str) -> Duration {
    let lines: Vec<&str> = log.lines().collect();
    let last = lines.iter().rposition(|l| l.contains(end));
    let last = last.unwrap_or_else(|| panic!("no '{end}' in the log:\n{log}"));
    let (until, pid) = log_time(lines[last]).expect(lines[last]);
    let first = lines[..last].iter().rev().find(|l| begins(l));
    let first = first.unwrap_or_else(|| panic!("no start before '{}':\n{log}", lines[last]));
    let (since, same) = log_time(first).expect(first);
    assert_eq!(pid, same, "{first}\n{}", lines[last]);
    // Over midnight, the second time is the smaller one.
    let seconds = (until - since).rem_euclid(86_400.0);
    Duration::from_secs_f64(seconds)
}

/// A [`CppSandbox`] with direct mode on (`SLICECACHE_DIRECT_MODE=true`) for its server.
pub fn direct_sandbox() -> CppSandbox {
    let mut cache = CppSandbox::new();
    cache.env("SLICECACHE_DIRECT_MODE", "true");
    cache
}

/// Write a counting compiler, the sh script `dir/<real>`, and return its path. For a run with
/// the argument `-E` (a preprocessor run), it adds its arguments as one line to `log`. Then it
/// runs `real` of `PATH`. It has the name of the real compiler, because slicecache adds its path
/// maps only for a compiler with the name of GCC or Clang. `dir` must not be on `PATH`.
pub fn counting_compiler(dir: &Path, real: &str, log: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(real);
    let log = log.display();
    let script = format!(
        "#!/bin/sh\nfor a in \"$@\"; do\n  if [ \"$a\" = \"-E\" ]; then\n    \
         echo \"$*\" >> '{log}'\n    break\n  fi\ndone\nexec {real} \"$@\"\n"
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    warm_up(&path);
    path
}

/// The preprocessor runs in the log of a [`counting_compiler`] for `source`. The runs of the
/// compiler detection and of the include-folder probes name other files, so they do not count.
pub fn preprocessor_runs(log: &Path, source: &str) -> usize {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let tail = format!("/{source}");
    let names = |line: &&str| {
        let mut words = line.split(' ');
        words.any(|word| word == source || word.ends_with(&tail))
    };
    text.lines()
        .filter(|line| line.contains("-E"))
        .filter(names)
        .count()
}

/// The direct-mode hits of the sccache server of `cache`: the sum of `direct_cache_hits` of
/// `sccache --show-stats --stats-format=json`.
pub fn direct_hits(cache: &CppSandbox) -> u64 {
    sccache_count(cache, "direct_cache_hits")
}

/// The sum over the languages of the count `name` of
/// `sccache --show-stats --stats-format=json` of the server of `cache`.
pub fn sccache_count(cache: &CppSandbox, name: &str) -> u64 {
    let out = cache.sccache(&["--show-stats", "--stats-format=json"]);
    let stats: Value = serde_json::from_slice(&out.stdout).unwrap();
    let counts = &stats["stats"][name]["counts"];
    let counts = counts
        .as_object()
        .unwrap_or_else(|| panic!("{name} has counts: {stats}"));
    counts.values().map(|n| n.as_u64().unwrap()).sum()
}

/// A [`CppSandbox`] with direct mode and verify mode on (`SLICECACHE_DIRECT_MODE=true`,
/// `SLICECACHE_VERIFY_DIRECT=true`) for its server.
pub fn verify_sandbox() -> CppSandbox {
    let mut cache = direct_sandbox();
    cache.env("SLICECACHE_VERIFY_DIRECT", "true");
    cache
}

/// Write a marking compiler, the sh script `dir/<real>`, and return its path. While the file
/// `marker` exists, a preprocessor run (`-E`) of `source` gives the output of `real` and then
/// the line `int slicecache_verify_marker;`: the key of the output changes, but the headers do
/// not. Every other run is a run of `real` of `PATH`: the compile, the compiler detection and
/// the `-E -v` probe of the include folders. It has the name of the real compiler, as
/// [`counting_compiler`]. `dir` must not be on `PATH`.
pub fn marking_compiler(dir: &Path, real: &str, marker: &Path, source: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(real);
    let marker = marker.display();
    let script = format!(
        "#!/bin/sh\ne=\ns=\nfor a in \"$@\"; do\n  case \"$a\" in\n    \
         -E) e=1 ;;\n    {source}|*/{source}) s=1 ;;\n  esac\ndone\n\
         if [ -n \"$e\" ] && [ -n \"$s\" ] && [ -e '{marker}' ]; then\n  \
         {real} \"$@\" || exit $?\n  echo 'int slicecache_verify_marker;'\n  exit 0\nfi\n\
         exec {real} \"$@\"\n"
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    warm_up(&path);
    path
}

/// The run of an [`editing_compiler`] that edits the source.
#[derive(Clone, Copy, Debug)]
pub enum EditAt {
    /// The preprocessor run (`-E`) of the source: after sccache made the direct key.
    Preprocessor,
    /// The compile (`-c` with no `-E`) of the source: after the preprocessor ran.
    Compile,
}

/// Write an editing compiler, the sh script `dir/<real>`, and return its path. While the file
/// `marker` exists, the run `at` of `source` removes `marker`, writes the text of `replacement`
/// into the source and then runs `real` of `PATH`, which reads the new text. So the source
/// changes in a known place of one compile, with no time window. Every other run is a run of
/// `real`. It has the name of the real compiler, as [`counting_compiler`]. `dir` must not be on
/// `PATH`.
pub fn editing_compiler(
    dir: &Path,
    real: &str,
    marker: &Path,
    source: &str,
    at: EditAt,
    replacement: &Path,
) -> PathBuf {
    let action = format!("cat '{}' > \"$s\"", replacement.display());
    hook_compiler(dir, real, marker, source, at, &action)
}

/// Write a hook compiler, the sh script `dir/<file name of real>`, and return its path. While
/// the file `marker` exists, the run `at` of `source` removes `marker` and then runs the sh
/// code `action` (`$s` is the source argument), for example `kill -9 $$` or `exit 1`; then it
/// runs `real`: a compiler of `PATH`, or the path of another test compiler. Every other run is
/// a run of `real`. It has the name of the real compiler, as [`counting_compiler`]. `dir` must
/// not be on `PATH`.
pub fn hook_compiler(
    dir: &Path,
    real: &str,
    marker: &Path,
    source: &str,
    at: EditAt,
    action: &str,
) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(Path::new(real).file_name().unwrap());
    let marker = marker.display();
    let run = match at {
        EditAt::Preprocessor => "[ -n \"$e\" ]",
        EditAt::Compile => "[ -z \"$e\" ] && [ -n \"$c\" ]",
    };
    let script = format!(
        "#!/bin/sh\ne=\nc=\ns=\nfor a in \"$@\"; do\n  case \"$a\" in\n    \
         -E) e=1 ;;\n    -c) c=1 ;;\n    {source}|*/{source}) s=\"$a\" ;;\n  esac\ndone\n\
         if [ -n \"$s\" ] && [ -e '{marker}' ] && {run}; then\n  \
         rm -f '{marker}'\n  {action}\nfi\nexec {real} \"$@\"\n"
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    warm_up(&path);
    path
}

/// The direct-mode counts of `slicecache stats` and of `sccache --show-stats` agree (review
/// WR-02): both read the counters of the storage. A direct miss of sccache is any of the four
/// `direct misses` of slicecache.
pub fn assert_direct_stats_agree(cache: &CppSandbox) {
    let stats = cache.stats();
    let n = |name: &str| stats[name].as_u64().unwrap_or(0);
    let misses = n("direct_misses_no_entry")
        + n("direct_misses_changed")
        + n("direct_misses_not_allowed")
        + n("direct_misses_fault");
    let pairs = [
        ("direct_cache_hits", n("direct_hits")),
        ("direct_cache_misses", misses),
        ("direct_verify_checks", n("verify_checks")),
        ("direct_verify_mismatches", n("verify_mismatches")),
        ("direct_verify_failed", n("verify_failed")),
    ];
    for (name, slicecache) in pairs {
        assert_eq!(
            sccache_count(cache, name),
            slicecache,
            "{name} of sccache --show-stats differs from slicecache stats: {stats}"
        );
    }
}

/// The object of a plain compile (no cache) in `cwd` with `compiler`, `args`, the path maps of
/// slicecache for the project root `cwd`, and `-o <out>`.
pub fn reference_object(
    cache: &CppSandbox,
    cwd: &Path,
    compiler: &str,
    args: &[&str],
    out: &str,
) -> Vec<u8> {
    let mut c = cache.command(compiler, cwd);
    c.args(args).args(prefix_maps(cwd)).args(["-o", out]);
    let done = c.output().unwrap();
    let stderr = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{compiler} {args:?}: {stderr}");
    std::fs::read(cwd.join(out)).unwrap()
}

/// A project at `root` with `.git`, the header `inc/cfg.h` (with a guard, so that a PCH of it
/// and an `#include` of it can meet) and `src/ok.c`, the source of the positive control.
pub fn tree(root: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("inc")).unwrap();
    let header = "#ifndef CFG_H\n#define CFG_H\n#define CFG 3\n#endif\n";
    std::fs::write(root.join("inc/cfg.h"), header).unwrap();
    source(root, "src/ok.c", "int ok(void) { return CFG; }\n");
}

/// Write `name` in `root`: an `#include "cfg.h"` line and then `body`.
pub fn source(root: &Path, name: &str, body: &str) {
    std::fs::write(root.join(name), format!("#include \"cfg.h\"\n{body}")).unwrap();
}

/// True when `compiler` (as the sandbox runs it) is Clang. Some flags exist only in Clang
/// (`-Xclang`, `-include-pch`, `-fcolor-diagnostics`) and others only in GCC
/// (`-fpch-preprocess`), so a test of such a flag picks the form of the compiler.
pub fn is_clang(cache: &CppSandbox, compiler: &str) -> bool {
    let out = cache
        .command(compiler, Path::new("/"))
        .arg("--version")
        .output();
    let out = out.unwrap();
    assert!(out.status.success(), "{compiler} --version: {out:?}");
    String::from_utf8_lossy(&out.stdout).contains("clang")
}

/// The first of `stds` (for example `-std=c23`, then `-std=c2x`) with which a plain compile of
/// `#embed` works, or `None` when the compiler has no `#embed` (GCC before 15).
pub fn embed_std(cache: &CppSandbox, dir: &Path, stds: &[&'static str]) -> Option<&'static str> {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("one.bin"), "A").unwrap();
    let body = "const unsigned char e[] = {\n#embed \"one.bin\"\n};\n";
    std::fs::write(dir.join("embed.c"), body).unwrap();
    stds.iter().copied().find(|std| {
        let mut c = cache.command("cc", dir);
        let out = c.args([std, "-c", "embed.c", "-o", "embed.o"]).output();
        out.unwrap().status.success()
    })
}

/// The count of the rule `rule` in `direct_not_allowed`; 0 when the rule has none yet.
pub fn refused(cache: &CppSandbox, rule: &str) -> u64 {
    cache.stats()["direct_not_allowed"][rule]
        .as_u64()
        .unwrap_or(0)
}

/// Compile `src/ok.c` twice; the second compile must be a direct hit. This shows that a later
/// miss comes from the trigger, not from a direct mode that is off.
pub fn positive_control(cache: &CppSandbox, root: &Path) {
    let args = ["-Iinc", "-c", "src/ok.c", "-o", "ok.o"];
    let hits = direct_hits(cache);
    cache.cc(root, "cc", &args);
    cache.wait_at_least("direct_puts", 1);
    cache.cc(root, "cc", &args);
    assert_eq!(
        direct_hits(cache),
        hits + 1,
        "the second compile of ok.c is a direct hit"
    );
}

/// Compile `args` with `compiler` in `root` twice (see `tests/direct_rules.rs`): no new direct hit, and the count of `rule`
/// grows by 2 (one refusal per compile).
///
/// Between the two, the test waits until the first trigger compile stored its result or found
/// it (either sends its direct entry to the writer), then compiles a new sibling source with no
/// trigger and waits for its direct entry. One writer stores the direct entries in order, so a
/// direct entry of the first trigger compile (a fault of the rule) would be stored by then, and
/// the second trigger compile would find it.
pub fn never_direct(cache: &CppSandbox, root: &Path, compiler: &str, args: &[&str], rule: &str) {
    never_direct_after(cache, root, compiler, args, rule, || {});
}

/// [`never_direct`], with `change` run between the two trigger compiles (after the wait), so
/// that the second compile has another input (a data file, a new header).
pub fn never_direct_after(
    cache: &CppSandbox,
    root: &Path,
    compiler: &str,
    args: &[&str],
    rule: &str,
    change: impl FnOnce(),
) {
    let (hits, before) = (direct_hits(cache), refused(cache, rule));
    let results = |stats: &Value| {
        ["puts", "hits"]
            .map(|n| stats[n].as_u64().unwrap())
            .iter()
            .sum::<u64>()
    };
    let stats = cache.stats();
    let (puts, results_before) = (stats["direct_puts"].as_u64(), results(&stats));
    cache.cc(root, compiler, args);
    // Only against a test that never ends.
    poll(
        Duration::from_secs(600),
        "the result of the trigger",
        || results(&cache.stats()) > results_before,
    );

    let count = std::fs::read_dir(root.join("src")).unwrap().count();
    let sibling = format!("src/sibling{count}.c");
    source(
        root,
        &sibling,
        &format!("int sibling{count}(void) {{ return CFG; }}\n"),
    );
    let object = format!("sibling{count}.o");
    cache.cc(root, "cc", &["-Iinc", "-c", &sibling, "-o", &object]);
    cache.wait_at_least("direct_puts", puts.unwrap() + 1);

    change();
    cache.cc(root, compiler, args);
    assert_eq!(
        direct_hits(cache),
        hits,
        "{args:?} must never be a direct hit"
    );
    assert_eq!(
        refused(cache, rule),
        before + 2,
        "{args:?}: each compile counts under the rule {rule}: {}",
        cache.stats()
    );
    let label = format!("direct not allowed: {rule}");
    assert_eq!(text_count(cache, &label), Some(refused(cache, rule)));
}

/// The number on the line `label` of `slicecache stats`.
pub fn text_count(cache: &CppSandbox, label: &str) -> Option<u64> {
    let out = cache.sandbox.store("store").command(&["stats"]).output();
    let out = out.unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let line = text.lines().map(str::trim).find(|l| l.starts_with(label));
    line.and_then(|l| l[label.len()..].trim().parse().ok())
}

/// The stat `name` of the store, 0 before the server has one.
pub fn stat(cache: &CppSandbox, name: &str) -> u64 {
    cache.stats()[name].as_u64().unwrap_or(0)
}

/// Write `text` to `root/name`, with its folders.
pub fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A project at `root` with `.git` and the given files.
pub fn project(root: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (name, text) in files {
        write(root, name, text);
    }
}

/// Compile `args` with `compiler` in `cwd` twice; the second compile must be a direct hit.
pub fn hit_twice(cache: &CppSandbox, cwd: &Path, compiler: &str, args: &[&str]) {
    let (hits, puts) = (direct_hits(cache), stat(cache, "direct_puts"));
    cache.cc(cwd, compiler, args);
    cache.wait_at_least("direct_puts", puts + 1);
    cache.cc(cwd, compiler, args);
    assert_eq!(
        direct_hits(cache),
        hits + 1,
        "{args:?}: the second compile is a direct hit"
    );
}

/// The object of a plain compile in `cwd` (no cache) of `args` without its `-o <out>`, with the
/// path maps of slicecache for the project `root`.
pub fn plain_object(
    cache: &CppSandbox,
    cwd: &Path,
    root: &Path,
    compiler: &str,
    args: &[&str],
) -> Vec<u8> {
    let mut c = cache.command(compiler, cwd);
    c.args(&args[..args.len() - 2])
        .args(prefix_maps(root))
        .args(["-o", "ref.o"]);
    let done = c.output().unwrap();
    let stderr = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{compiler} {args:?}: {stderr}");
    std::fs::read(cwd.join("ref.o")).unwrap()
}

/// The compile of `args` (which end with `-o <out>`) in `cwd` is not a direct hit, it counts as a
/// changed miss, and its object equals a plain compile.
pub fn is_a_right_miss(cache: &CppSandbox, cwd: &Path, root: &Path, compiler: &str, args: &[&str]) {
    let (hits, changed) = (direct_hits(cache), stat(cache, "direct_misses_changed"));
    cache.cc(cwd, compiler, args);
    assert_eq!(
        direct_hits(cache),
        hits,
        "{args:?}: a shadowed header must not give a direct hit"
    );
    cache.wait_at_least("direct_misses_changed", changed + 1);
    let got = std::fs::read(cwd.join(args[args.len() - 1])).unwrap();
    let wanted = plain_object(cache, cwd, root, compiler, args);
    assert!(
        got == wanted,
        "{args:?}: the object differs from a plain compile"
    );
}

/// A direct hit in `root`, then `shadow` makes a new header, then a right miss.
pub fn shadow_case(
    cache: &CppSandbox,
    root: &Path,
    compiler: &str,
    args: &[&str],
    shadow: impl FnOnce(),
) {
    hit_twice(cache, root, compiler, args);
    shadow();
    is_a_right_miss(cache, root, root, compiler, args);
}
