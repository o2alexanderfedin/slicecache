//! The helper `ccache-storage-slicecache` as a process, with no ccache: a test client speaks
//! the protocol of ccache to it. Each test runs in a sandbox with its own store, and stops the
//! helper and the server it started.

mod common;

use bytes::Bytes;
use common::cpp::{CppSandbox, connects, wait_for_file, warm_up};
use futures_util::FutureExt;
use slicecache_crsh::{Backend, Client, ClientError, Fault, Key, Server, StopMode};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HELPER: &str = env!("CARGO_BIN_EXE_ccache-storage-slicecache");

/// The time that ccache waits for an answer. The machines of the tests can be slow, so the
/// tests check this limit and not the deadlines of the helper.
const CCACHE_WAIT: Duration = Duration::from_secs(10);

/// A helper process, and a runtime for the test client. Drop kills the process.
struct Helper {
    child: Child,
    endpoint: PathBuf,
    runtime: tokio::runtime::Runtime,
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Helper {
    /// Start `program` as ccache starts it, with the attributes of the sandbox.
    fn spawn(cache: &CppSandbox, program: &Path, endpoint: &Path, idle: &str) -> Helper {
        warm_up(program);
        let mut c = cache.command(program, &cache.path(""));
        c.env("CRSH_IPC_ENDPOINT", endpoint)
            .env("CRSH_IDLE_TIMEOUT", idle)
            .env("CRSH_URL", "slicecache://local")
            .env("CRSH_NUM_ATTR", "2")
            .env("CRSH_ATTR_KEY_0", "config")
            .env("CRSH_ATTR_VALUE_0", cache.path("config.toml"))
            .env("CRSH_ATTR_KEY_1", "store")
            .env("CRSH_ATTR_VALUE_1", cache.store())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = c.spawn().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        Helper {
            child,
            endpoint: endpoint.to_owned(),
            runtime,
        }
    }

    /// Start the helper of the build and wait for its socket.
    fn start(cache: &CppSandbox, idle: &str) -> Helper {
        Helper::start_program(cache, Path::new(HELPER), idle)
    }

    fn start_program(cache: &CppSandbox, program: &Path, idle: &str) -> Helper {
        let helper = Helper::spawn(cache, program, &cache.path("h.sock"), idle);
        let bound = wait_for_file(&helper.endpoint, Duration::from_secs(30));
        assert!(bound, "no socket at {}", helper.endpoint.display());
        helper
    }

    /// The exit status, when the process ends within `limit`.
    fn exit_within(&mut self, limit: Duration) -> Option<ExitStatus> {
        let start = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status);
            }
            if start.elapsed() > limit {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A client. The socket file can be there before the helper listens (a stale file), so
    /// it tries for a while.
    fn client(&self) -> Client {
        let start = Instant::now();
        loop {
            match self.block(Client::connect(&self.endpoint, 1 << 30)) {
                Ok(client) => return client,
                Err(e) if start.elapsed() > Duration::from_secs(30) => panic!("{e}"),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    fn block<F: Future>(&self, future: F) -> F::Output {
        self.runtime.block_on(future)
    }

    /// The answer to a get, and the time it took.
    fn timed_get(
        &self,
        client: &mut Client,
        key: &Key,
    ) -> (Result<Option<Bytes>, ClientError>, Duration) {
        let start = Instant::now();
        let answer = self.block(client.get(key));
        (answer, start.elapsed())
    }
}

fn key(text: &str) -> Key {
    Key::new(text.as_bytes()).unwrap()
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// True when `slicecache stats` of the sandbox answers, that is, a server of the store runs.
fn server_runs(cache: &CppSandbox) -> bool {
    let program = Path::new(HELPER).with_file_name("slicecache");
    let mut c = cache.command(program, &cache.path(""));
    c.args(["stats", "--json"])
        .output()
        .unwrap()
        .status
        .success()
}

#[test]
fn the_helper_binds_first_and_greets() {
    let cache = CppSandbox::new();
    let helper = Helper::start(&cache, "0");
    // The helper sets the mode just after the bind, so the socket file can exist a moment
    // before it has the mode.
    let start = Instant::now();
    while mode(&helper.endpoint) != 0o600 && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(mode(&helper.endpoint), 0o600);
    assert_eq!(helper.client().capabilities(), [0, 1, 2]);
}

#[test]
fn a_get_with_no_owner_starts_the_server_and_then_round_trips() {
    let mut cache = CppSandbox::new();
    // The helper gives it to the server: the stage times of each request, for a fault.
    cache.env("SLICECACHE_TIMINGS", cache.path("timings.jsonl"));
    warm_up(&Path::new(HELPER).with_file_name("sccache"));
    let helper = Helper::start(&cache, "0");
    let mut client = helper.client();
    let (answer, took) = helper.timed_get(&mut client, &key("first"));
    assert!(took < CCACHE_WAIT, "{took:?}");
    // A cold start can take longer than the get deadline: then the answer is err.
    assert!(
        matches!(answer, Ok(None) | Err(ClientError::Refused(_))),
        "{answer:?}"
    );
    let start = Instant::now();
    while !server_runs(&cache) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the helper started no server"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    // The fault memory of a slow start ends after 2 s.
    std::thread::sleep(Duration::from_secs(3));
    let mut client = helper.client();
    let value = Bytes::from_static(b"the value of the entry");
    let start = Instant::now();
    let stored = helper.block(client.put(&key("k"), value.clone(), true));
    let read = |name: &str| std::fs::read_to_string(cache.path(name)).unwrap_or_default();
    let stored = stored.unwrap_or_else(|e| {
        let took = start.elapsed();
        // A put that the helper stopped waiting for still ends in the owner, with its record.
        let wait = Instant::now();
        while !read("timings.jsonl").contains(r#""op":"put""#)
            && wait.elapsed() < Duration::from_secs(30)
        {
            std::thread::sleep(Duration::from_millis(200));
        }
        panic!(
            "{e:?} after {took:?}; owner listens: {}\nhelper log:\n{}\nserver timings:\n{}",
            connects(&cache.crsh_socket()),
            read("home/.local/state/slicecache/ccache-storage-slicecache.log"),
            read("timings.jsonl")
        )
    });
    assert!(stored);
    assert_eq!(helper.block(client.get(&key("k"))).unwrap(), Some(value));
}

#[test]
fn stop_ends_the_helper() {
    let cache = CppSandbox::new();
    cache.start_server();
    // The server opens the store after its start, and then binds the socket for ccache.
    let socket = cache.crsh_socket();
    assert!(
        wait_for_file(&socket, Duration::from_secs(30)),
        "{}",
        socket.display()
    );
    let mut helper = Helper::start(&cache, "0");
    let mut client = helper.client();
    assert_eq!(helper.block(client.get(&key("k"))).unwrap(), None);
    helper.block(client.stop()).unwrap();
    let status = helper.exit_within(Duration::from_secs(10));
    assert_eq!(status.map(|s| s.code()), Some(Some(0)));
    assert!(!helper.endpoint.exists());
    assert!(server_runs(&cache), "stop is not sent to the server");
}

#[test]
fn the_helper_ends_after_its_idle_time() {
    let cache = CppSandbox::new();
    let mut helper = Helper::start(&cache, "1");
    let status = helper.exit_within(Duration::from_secs(15));
    assert_eq!(status.map(|s| s.code()), Some(Some(0)));
    assert!(!helper.endpoint.exists());
    drop(helper);

    let mut helper = Helper::start(&cache, "0");
    assert_eq!(
        helper.exit_within(Duration::from_secs(3)),
        None,
        "0 is no idle end"
    );
}

#[test]
fn a_stale_socket_file_is_replaced() {
    let cache = CppSandbox::new();
    let endpoint = cache.path("h.sock");
    drop(std::os::unix::net::UnixListener::bind(&endpoint).unwrap());
    assert!(endpoint.exists());
    let helper = Helper::start(&cache, "0");
    assert_eq!(helper.client().capabilities(), [0, 1, 2]);
}

#[test]
fn a_failed_bind_exits_1() {
    let cache = CppSandbox::new();
    let endpoint = cache.path("no/such/folder/h.sock");
    let mut helper = Helper::spawn(&cache, Path::new(HELPER), &endpoint, "0");
    let status = helper.exit_within(Duration::from_secs(30));
    assert_eq!(status.map(|s| s.code()), Some(Some(1)));
}

/// A file that is not a socket stays at the endpoint, and the bind fails.
#[test]
fn a_failed_bind_keeps_a_file_that_is_not_a_socket() {
    let cache = CppSandbox::new();
    let endpoint = cache.path("h.sock");
    std::fs::write(&endpoint, b"not a socket").unwrap();
    let mut helper = Helper::spawn(&cache, Path::new(HELPER), &endpoint, "0");
    let status = helper.exit_within(Duration::from_secs(30));
    assert_eq!(status.map(|s| s.code()), Some(Some(1)));
    assert_eq!(std::fs::read(&endpoint).unwrap(), b"not a socket");
}

/// Two ccache processes can start two helpers at the same time. The second one cannot bind,
/// and it must not remove the socket of the first one, which still serves.
#[test]
fn a_failed_bind_keeps_the_socket_of_a_helper_that_runs() {
    let cache = CppSandbox::new();
    let endpoint = cache.path("h.sock");
    let _running = std::os::unix::net::UnixListener::bind(&endpoint).unwrap();
    let mut helper = Helper::spawn(&cache, Path::new(HELPER), &endpoint, "0");
    let status = helper.exit_within(Duration::from_secs(30));
    assert_eq!(status.map(|s| s.code()), Some(Some(1)));
    assert!(std::os::unix::net::UnixStream::connect(&endpoint).is_ok());
}

/// A program that is open for writing cannot start on Linux ("Text file busy"). Here this
/// test holds the file open for a short time, as a process that another test starts can do.
/// After `warm_up`, the program starts.
#[cfg(target_os = "linux")]
#[test]
fn warm_up_waits_while_a_new_program_is_busy() {
    let cache = CppSandbox::new();
    let program = cache.path("busy-true");
    std::fs::copy("/bin/true", &program).unwrap();
    let writer = std::fs::OpenOptions::new()
        .write(true)
        .open(&program)
        .unwrap();
    let busy = std::process::Command::new(&program).status().unwrap_err();
    assert_eq!(busy.kind(), std::io::ErrorKind::ExecutableFileBusy);
    let holder = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(writer);
    });
    warm_up(&program);
    let status = std::process::Command::new(&program).status().unwrap();
    assert!(status.success());
    holder.join().unwrap();
}

#[test]
fn a_helper_with_no_sccache_beside_it_answers_err_at_once() {
    let cache = CppSandbox::new();
    let alone = cache.path("alone");
    std::fs::create_dir_all(&alone).unwrap();
    let program = alone.join("ccache-storage-slicecache");
    std::fs::copy(HELPER, &program).unwrap();
    let mut helper = Helper::start_program(&cache, &program, "0");
    let mut client = helper.client();
    for name in ["a", "b"] {
        let (answer, took) = helper.timed_get(&mut client, &key(name));
        assert!(took < Duration::from_secs(5), "{took:?}");
        let Err(ClientError::Refused(text)) = answer else {
            panic!("{answer:?}")
        };
        assert!(text.contains("cannot start the store owner"), "{text}");
    }
    let log = cache.path("home/.local/state/slicecache/ccache-storage-slicecache.log");
    let text = std::fs::read_to_string(&log).unwrap();
    let faults = text.lines().filter(|line| line.contains("cannot start"));
    assert_eq!(faults.count(), 1, "{text}");
    assert_eq!(mode(&log), 0o600);
    assert_eq!(helper.exit_within(Duration::ZERO), None, "the helper stays");
}

/// A store owner that has no entries.
struct EmptyOwner;

#[async_trait::async_trait]
impl Backend for EmptyOwner {
    async fn get(&self, _: &[u8]) -> Result<Option<Bytes>, Fault> {
        Ok(None)
    }

    async fn put(&self, _: &[u8], _: Bytes, _: bool) -> Result<bool, Fault> {
        Ok(true)
    }

    async fn remove(&self, _: &[u8]) -> Result<bool, Fault> {
        Ok(false)
    }
}

/// A server that runs but has not yet bound its owner socket (it still opens the store): the
/// helper starts no `sccache --start-server`, and waits for the owner socket, with no err.
#[test]
fn a_server_that_binds_late_is_waited_for_and_not_started_again() {
    let cache = CppSandbox::new();
    let folder = cache.path("late");
    std::fs::create_dir_all(&folder).unwrap();
    let program = folder.join("ccache-storage-slicecache");
    std::fs::copy(HELPER, &program).unwrap();
    // The fake sccache marks each start and fails as the real one does when a server runs.
    let sccache = folder.join("sccache");
    std::fs::write(&sccache, "#!/bin/sh\n: > \"$0.ran\"\nexit 2\n").unwrap();
    std::fs::set_permissions(&sccache, std::fs::Permissions::from_mode(0o755)).unwrap();
    warm_up(&sccache);
    let ran = folder.join("sccache.ran");
    std::fs::remove_file(&ran).unwrap();
    let server = cache.server_socket();
    // Private, as the server makes it: a server refuses a folder that others can open.
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(server.parent().unwrap())
        .unwrap();
    let _ = std::fs::remove_file(&server);
    let _running = std::os::unix::net::UnixListener::bind(&server).unwrap();
    let owner = cache.crsh_socket();
    let helper = Helper::start_program(&cache, &program, "0");
    let mut client = helper.client();
    // The owner socket comes one second after the get.
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let late = {
        let owner = owner.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(async {
                let listener = tokio::net::UnixListener::bind(&owner).unwrap();
                let server = Server::new(Arc::new(EmptyOwner), 1 << 20, StopMode::CloseConnection);
                let stopped = async move {
                    let _ = stopped.await;
                };
                server.serve(listener, stopped.boxed()).await
            })
        })
    };
    let (answer, took) = helper.timed_get(&mut client, &key("k"));
    let _ = stop.send(());
    drop(client);
    drop(helper);
    let served = late.join();
    let _ = std::fs::remove_file(&server);
    let _ = std::fs::remove_file(&owner);
    assert!(served.expect("the fake owner thread panicked").is_ok());
    assert!(matches!(answer, Ok(None)), "{answer:?}");
    assert!(took < CCACHE_WAIT, "{took:?}");
    assert!(!ran.exists(), "a start while a server runs");
}

#[test]
fn info_names_the_owner_state_and_the_config() {
    let cache = CppSandbox::new();
    let helper = Helper::start(&cache, "0");
    let info = helper.block(helper.client().info()).unwrap();
    assert!(info.identity.starts_with("slicecache "), "{info:?}");
    let config = format!("config: {}", cache.path("config.toml").display());
    assert!(info.diagnostics.contains(&config), "{info:?}");
    let owner = info
        .diagnostics
        .iter()
        .find(|line| line.starts_with("owner: "));
    assert!(owner.is_some(), "{info:?}");
}

/// The idle time of the sccache server in the tests below. It is longer than the time from the
/// start of the server to the bind of its sockets on a busy machine (the tests above allow
/// 30 s for that), so the server cannot end before the first request.
const SERVER_IDLE: Duration = Duration::from_secs(30);

/// The sccache server of the sandbox store as a child of the test, with the idle time
/// [`SERVER_IDLE`]. Drop kills it.
struct Owner {
    child: Child,
    log: PathBuf,
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Owner {
    /// Start the server and wait until it serves ccache frames.
    fn start(cache: &CppSandbox) -> Owner {
        let sccache = Path::new(HELPER).with_file_name("sccache");
        warm_up(&sccache);
        warm_up(&sccache.with_file_name("slicecache"));
        let log = cache.path("server.log");
        let mut c = cache.command(&sccache, &cache.path(""));
        c.env("SCCACHE_START_SERVER", "1")
            .env("SCCACHE_NO_DAEMON", "1")
            .env("SCCACHE_LOG", "info")
            .env("SCCACHE_IDLE_TIMEOUT", SERVER_IDLE.as_secs().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap());
        let owner = Owner {
            child: c.spawn().unwrap(),
            log,
        };
        // Not the socket file: it comes at the bind, a moment before the listen, and a connect
        // between the two is refused.
        let socket = cache.crsh_socket();
        let start = Instant::now();
        while !connects(&socket) {
            let waited = start.elapsed();
            let limit = Duration::from_secs(30);
            assert!(
                waited < limit,
                "nobody listens on {}: {}",
                socket.display(),
                owner.log()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        owner
    }

    fn log(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }

    /// The server still runs `since.elapsed()` after the first request.
    fn assert_runs(&mut self, since: Instant) {
        if let Some(status) = self.child.try_wait().unwrap() {
            panic!(
                "the server ended ({status}) {:?} after the first request, with requests all \
                 that time: {}",
                since.elapsed(),
                self.log()
            );
        }
    }

    /// With no request after the one that the test sent at `last`, the server ends after its
    /// idle time, and not before it.
    ///
    /// The idle time starts again when the server gets a request, which is after `last`. It is
    /// not counted from the end of the request: on a busy machine a `slicecache stats` took up
    /// to 7 s, and the server ended 17.5 s after the end of the last one (idle time 30 s).
    fn ends_after_its_idle_time(&mut self, last: Instant) {
        let limit = SERVER_IDLE + Duration::from_secs(60);
        while self.child.try_wait().unwrap().is_none() {
            assert!(
                last.elapsed() < limit,
                "the server runs {limit:?} after the last request: {}",
                self.log()
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        let ended = last.elapsed();
        assert!(
            ended >= SERVER_IDLE,
            "the server ended {ended:?} after the start of the last request: {}",
            self.log()
        );
    }
}

/// Requests for longer than the idle time: if they do not start the idle time again, the
/// server ends within this time. Returns when the test sent the last request.
fn requests_until_after_the_idle_time(
    owner: &mut Owner,
    mut request: impl FnMut(&Owner),
) -> Instant {
    let first = Instant::now();
    let mut sent = first;
    while first.elapsed() < SERVER_IDLE * 3 / 2 {
        sent = Instant::now();
        request(owner);
        owner.assert_runs(first);
        std::thread::sleep(Duration::from_millis(500));
    }
    sent
}

/// ccache uses the server only through the helper, which sends CRSH frames. Each frame (get,
/// put, exists, remove) starts the idle time of the server again, as a compile does. So a
/// server that a cargo build started does not end in a ccache-only build.
#[test]
fn ccache_frames_keep_the_sccache_server_alive() {
    let cache = CppSandbox::new();
    let mut owner = Owner::start(&cache);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let socket = cache.crsh_socket();
    let mut client = runtime
        .block_on(Client::connect(&socket, 1 << 30))
        .unwrap_or_else(|e| panic!("{e}: {}", owner.log()));
    let (k, value) = (key("k"), Bytes::from_static(b"the value of the entry"));
    let mut n = 0u32;
    let last = requests_until_after_the_idle_time(&mut owner, |owner| {
        fn answered<T>(owner: &Owner, n: u32, answer: Result<T, ClientError>) -> T {
            answer.unwrap_or_else(|e| panic!("request {n}: {e}: {}", owner.log()))
        }
        match n % 4 {
            0 => {
                let put = runtime.block_on(client.put(&k, value.clone(), true));
                assert!(answered(owner, n, put));
            }
            1 => {
                let got = runtime.block_on(client.get(&k));
                assert_eq!(answered(owner, n, got), Some(value.clone()));
            }
            2 => assert!(answered(owner, n, runtime.block_on(client.exists(&k)))),
            // The cache cannot remove one key: noop.
            _ => assert!(!answered(owner, n, runtime.block_on(client.remove(&k)))),
        }
        n += 1;
    });
    owner.ends_after_its_idle_time(last);
}

/// `slicecache stats` on the socket of slicecache starts the idle time of the server again.
#[test]
fn stats_calls_keep_the_sccache_server_alive() {
    let cache = CppSandbox::new();
    let mut owner = Owner::start(&cache);
    let stats = || {
        let program = Path::new(HELPER).with_file_name("slicecache");
        let mut c = cache.command(program, &cache.path(""));
        c.args(["stats", "--json"]).output().unwrap()
    };
    // The socket of slicecache is bound just after the one of ccache.
    let start = Instant::now();
    while !stats().status.success() {
        assert!(start.elapsed() < Duration::from_secs(30), "{}", owner.log());
        std::thread::sleep(Duration::from_millis(50));
    }
    let last = requests_until_after_the_idle_time(&mut owner, |owner| {
        let out = stats();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}: {}", owner.log());
    });
    owner.ends_after_its_idle_time(last);
}
