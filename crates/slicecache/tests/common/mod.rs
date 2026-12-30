//! Runs the built `slicecache` binary in a temp folder of its own.

#![allow(dead_code)] // each test target uses a part of this file

pub mod cpp;

use std::ffi::OsString;
use std::fs::{File, TryLockError};
use std::io::{BufRead, BufReader, ErrorKind};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tempfile::TempDir;

pub fn xorshift(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(len);
    out
}

pub const GROUP_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

/// A port that is free for TCP and UDP. No two calls get the same one, because tests run at the
/// same time. It is below the ports that the system gives to others (32768 and up on Linux).
/// Test processes that start together have near process IDs, so the IDs are spread: with
/// `id + n`, the second port of one process is the first of the next. No other test process
/// that runs at the same time gets the port either ([`claim`]).
pub fn free_port() -> u16 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    for _ in 0..1_000 {
        let spread = std::process::id().wrapping_mul(1009);
        let offset = spread.wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed));
        let port = 20_000 + (offset % 12_000) as u16;
        if claim(port) && unused(port) {
            return port;
        }
    }
    panic!("no free port in 1000 tries");
}

/// Keep `port` for this process until it ends ([`lock_port`]). False when another process has
/// it. Between the probe of a port and the bind of its daemon nothing holds the port, so without
/// the lock two test processes at the same time (two cargo runs, or the tests of two worktrees)
/// could give it to two daemons; the second one then has no network.
fn claim(port: u16) -> bool {
    static CLAIMED: Mutex<Vec<File>> = Mutex::new(Vec::new());
    let Some(lock) = lock_port(port) else {
        return false;
    };
    CLAIMED.lock().unwrap().push(lock);
    true
}

/// The lock of `port` for the test processes of this user, or `None` when another process has
/// it. Give it back with [`give_back`].
pub fn lock_port(port: u16) -> Option<File> {
    let user = rustix::process::getuid().as_raw();
    let dir = PathBuf::from(format!("/tmp/slicecache-test-ports-{user}"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(port.to_string());
    let file = File::options().create(true).append(true).open(&path);
    let file = file.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match file.try_lock() {
        Ok(()) => Some(file),
        Err(TryLockError::WouldBlock) => None,
        Err(TryLockError::Error(e)) => panic!("lock {}: {e}", path.display()),
    }
}

/// True when nothing answers on `port` of 127.0.0.1, for TCP and for UDP.
///
/// It binds no socket to `port`. Other test threads start processes at the same time, and a
/// new process gets a copy of each socket of this one: until its exec, and for its whole life
/// when the socket has no close-on-exec flag yet (on macOS that flag comes in a second call
/// after the socket). A copy of a probe that was bound to the port held the port, and the
/// daemon that got it ran with no network. The sockets here are on ports that the system
/// gives, so a copy of one holds none of the ports of the tests.
pub fn unused(port: u16) -> bool {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let wait = Duration::from_secs(1);
    let refused = |e: std::io::Error| e.kind() == ErrorKind::ConnectionRefused;
    // With no TCP listener on the port, the system refuses the connect.
    if !TcpStream::connect_timeout(&address, wait).is_err_and(refused) {
        return false;
    }
    // With no UDP socket on the port, the system answers the datagram with "port unreachable",
    // and the next receive on the connected socket gets the refusal.
    let Ok(socket) = UdpSocket::bind(("127.0.0.1", 0)) else {
        return false;
    };
    let sent = socket
        .connect(address)
        .and_then(|()| socket.set_read_timeout(Some(wait)));
    if sent.and_then(|()| socket.send(&[0])).is_err() {
        return false;
    }
    socket.recv(&mut [0]).is_err_and(refused)
}

/// Wait until no process has the lock of the file `path`, then give the lock back at once
/// (see [`give_back`]).
pub fn wait_for_unlock(path: &Path) -> std::io::Result<()> {
    let file = File::open(path)?;
    file.lock()?;
    give_back(file)
}

/// Give back the lock of `file`, and close it.
///
/// The lock belongs to the open file, not to this handle. When another test thread starts a
/// process while the lock is held, that process can have a copy of the open file until its
/// exec. A close would then leave the lock to that copy, and the next lock of the file would
/// fail for a short time. An unlock gives it back for all copies.
pub fn give_back(file: File) -> std::io::Result<()> {
    file.unlock()
}

/// A temp folder that holds all that a test makes: stores, sockets, files and HOME.
pub struct Sandbox(TempDir);

impl Sandbox {
    pub fn new() -> Self {
        // Below /tmp, because the path of a socket has a limit of 103 bytes.
        let dir = tempfile::Builder::new().prefix("slc-").tempdir_in("/tmp");
        Sandbox(dir.unwrap())
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    /// No flags, so each setting has its default.
    pub fn client(&self) -> Client {
        Client {
            sandbox: self.0.path().to_path_buf(),
            flags: Vec::new(),
            // The default mode of durability is lazy. Most tests want each put synced before its
            // answer. A test that wants lazy puts sets lazy itself: a later entry wins.
            env: vec![("SLICECACHE_DURABILITY", Some("immediate".into()))],
        }
    }

    /// The flags `--store <name>`, with the default socket in that store folder.
    pub fn store(&self, name: &str) -> Client {
        self.client().flag("--store", self.path(name))
    }
}

/// The global flags and the environment of one daemon. It starts the daemon and talks to it.
#[derive(Clone)]
pub struct Client {
    sandbox: PathBuf,
    flags: Vec<OsString>,
    /// Changes to the environment of the sandbox. `None` removes a variable.
    env: Vec<(&'static str, Option<OsString>)>,
}

impl Client {
    pub fn flag(mut self, name: &str, value: impl Into<OsString>) -> Self {
        self.flags.extend([name.into(), value.into()]);
        self
    }

    pub fn socket(self, path: &Path) -> Self {
        self.flag("--socket", path)
    }

    pub fn env(mut self, name: &'static str, value: impl Into<OsString>) -> Self {
        self.env.push((name, Some(value.into())));
        self
    }

    pub fn without_env(mut self, name: &'static str) -> Self {
        self.env.push((name, None));
        self
    }

    /// The binary with these flags. The environment holds only folders of the sandbox, so
    /// a test cannot reach the real cache folder of the user.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_slicecache"));
        c.env_clear()
            .env("HOME", self.sandbox.join("home"))
            .env("XDG_CACHE_HOME", self.sandbox.join("home/cache"))
            .env("XDG_CONFIG_HOME", self.sandbox.join("home/config"))
            .args(&self.flags)
            .args(args);
        for (name, value) in &self.env {
            match value {
                Some(value) => c.env(name, value),
                None => c.env_remove(name),
            };
        }
        c
    }

    /// Start a daemon and wait until it is ready. `Err` when it stops before that.
    pub fn try_start(&self) -> Result<Daemon, Output> {
        // A file and not a pipe, so that a daemon never waits for a reader of its log. It stays
        // in the sandbox, so that a failed test can show it ([`Self::logs`]).
        let mut log = tempfile::Builder::new();
        let log = log
            .prefix("daemon-")
            .suffix(".log")
            .tempfile_in(&self.sandbox);
        let (_, log) = log.unwrap().keep().unwrap();
        let mut daemon = self.command(&["daemon"]);
        daemon.stderr(File::create(&log).unwrap());
        self.start_command(daemon).map_err(|(status, line)| Output {
            status,
            stdout: line.into_bytes(),
            stderr: std::fs::read(&log).unwrap(),
        })
    }

    /// The logs of all daemons of the sandbox, for the message of a failed test.
    pub fn logs(&self) -> String {
        let mut logs: Vec<_> = std::fs::read_dir(&self.sandbox)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("daemon-")
            })
            .collect();
        logs.sort();
        let text = |path: &PathBuf| std::fs::read_to_string(path).unwrap_or_default();
        let logs = logs
            .iter()
            .map(|path| format!("{}:\n{}", path.display(), text(path)));
        logs.collect::<Vec<_>>().join("\n")
    }

    /// Start a daemon from a command that the test changed. `Err` has the exit status and
    /// the first line of stdout.
    pub fn start_command(&self, mut daemon: Command) -> Result<Daemon, (ExitStatus, String)> {
        let mut child = daemon
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        if let Some(socket) = line.strip_prefix("ready ") {
            return Ok(Daemon {
                socket: socket.trim_end().into(),
                client: self.clone(),
                child,
                _stdout: stdout,
            });
        }
        Err((child.wait().unwrap(), line))
    }

    pub fn start(&self) -> Daemon {
        self.try_start().unwrap_or_else(|out| panic!("{out:?}"))
    }

    /// Start a daemon that must refuse. Returns what it says.
    pub fn refusal(&self) -> String {
        let out = self.try_start().err().expect("the daemon must refuse");
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(2), "{stderr}");
        stderr
    }

    /// Run `slicecache put`. `Ok` is an acknowledged put.
    pub fn try_put(&self, key: &str, bytes: &[u8]) -> Result<(), Output> {
        let file = tempfile::NamedTempFile::new_in(&self.sandbox).unwrap();
        std::fs::write(file.path(), bytes).unwrap();
        let mut c = self.command(&["put", "--namespace", "test", key]);
        let out = c.arg(file.path()).output().unwrap();
        if out.status.success() {
            Ok(())
        } else {
            Err(out)
        }
    }

    pub fn put(&self, key: &str, bytes: &[u8]) {
        self.try_put(key, bytes)
            .unwrap_or_else(|out| panic!("put {key}: {out:?}"));
    }

    /// Run `slicecache get --output`. `None` is a miss that left no file behind.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let dir = tempfile::tempdir_in(&self.sandbox).unwrap();
        let file = dir.path().join("out");
        let mut c = self.command(&["get", "--namespace", "test", key, "--output"]);
        let out = c.arg(&file).output().unwrap();
        let files = std::fs::read_dir(dir.path()).unwrap().count();
        match out.status.code() {
            Some(0) => {
                assert_eq!(files, 1, "a get writes one file");
                Some(std::fs::read(&file).unwrap())
            }
            Some(1) => {
                assert_eq!(files, 0, "a miss writes no file");
                assert_eq!(out.stderr, b"miss\n");
                None
            }
            _ => panic!("get {key}: {out:?}"),
        }
    }
}

/// A running daemon. Drop kills it, so no test leaves a process behind.
pub struct Daemon {
    pub socket: PathBuf,
    pub client: Client,
    child: Child,
    _stdout: BufReader<ChildStdout>,
}

impl Daemon {
    pub fn put(&self, key: &str, bytes: &[u8]) {
        self.client.put(key, bytes);
    }

    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.client.get(key)
    }

    /// The reader of a piped stderr.
    pub fn stderr(&mut self) -> ChildStderr {
        self.child.stderr.take().unwrap()
    }

    /// SIGKILL, and wait until the process is gone.
    pub fn kill9(self) {
        drop(self);
    }

    /// SIGTERM, and wait until the process ends.
    pub fn terminate(mut self) -> ExitStatus {
        let pid = self.child.id().to_string();
        let sent = Command::new("kill").args(["-TERM", &pid]).status();
        assert!(sent.unwrap().success());
        self.child.wait().unwrap()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        // Both fail only when the process has ended already.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn packs(sandbox: &Sandbox) -> Vec<PathBuf> {
    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    files(&sandbox.path("store/chunks/pack"), &mut out);
    assert!(!out.is_empty(), "the store has packs");
    out
}
