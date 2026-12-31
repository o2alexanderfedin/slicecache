//! Faults of slicecache on the C/C++ launcher path: a stopped, slow or full slicecache. Each test
//! checks four things: the compile or the build exits with 0, each object is byte-equal to the
//! object of a plain compile with the same flags, a sign shows that the fault fired, and, for a
//! slow fault, the compile (or the step of it that the fault can hold) ends inside a time limit.

mod common;

use common::cpp::{
    CppSandbox, JOBS, Paused, connects, file_len, held_compiler, lines, make, pid_on, poll,
    prefix_maps, records,
};
use slicecache_core::FIND_WAIT;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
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

/// Wait until each compile in `marker` (a PID per line) has ended. A compile that a killed
/// server started goes on without it and writes its object, maybe after make ended.
fn compiles_ended(marker: &Path) {
    let text = std::fs::read_to_string(marker).unwrap();
    let pids: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    let pids = pids.join(",");
    poll(Duration::from_secs(60), "the compiles do not end", || {
        let out = Command::new("ps")
            .args(["-o", "pid=", "-p", &pids])
            .output();
        out.unwrap().stdout.iter().all(u8::is_ascii_whitespace)
    });
}

#[test]
fn a_server_killed_during_a_parallel_build_does_not_stop_it() {
    let cache = CppSandbox::new();
    let root = cache.path("proj");
    let marker = cache.path("compiles");
    // The compiles after the first batch wait while this file is there.
    let hold = cache.path("hold");
    std::fs::write(&hold, "").unwrap();
    let held = held_compiler(&cache.path("held"), &marker, JOBS, &hold);
    parallel_project(&root, &held);
    // The build compiles with the held script: its probe answer is a file of its own.
    cache.keep_probe_answer(&held.to_string_lossy());
    let socket = cache.store().join("daemon.sock");
    let stderr = make(&cache, &root, |child| {
        // The first put shows a server that uses the store. Kill it while it runs a held
        // compile, and then let the compiles go on: the next ones start a new server.
        poll(Duration::from_secs(60), "no put", || {
            assert!(child.try_wait().unwrap().is_none(), "make ended first");
            cache.stats()["puts"].as_u64().is_some_and(|n| n >= 1)
        });
        poll(Duration::from_secs(60), "no held compile", || {
            lines(&marker) > JOBS
        });
        let pid = pid_on(&socket).expect("the server has the store socket");
        let killed = Command::new("kill").args(["-9", &pid.to_string()]).status();
        assert!(killed.unwrap().success());
        std::fs::remove_file(&hold).unwrap();
    });
    // The client of the compile that the server ran lost its server and compiled locally.
    assert!(stderr.contains("compiling locally"), "{stderr}");
    compiles_ended(&marker);
    objects_are_right(&cache, &root);

    // The next server uses the store again. No compile waits for its open (late_cache.rs), so
    // the compiles of the build that end before it are misses and their puts are lost; the
    // first server stored at least one entry, which the next build must hit.
    let hits = cache.wait_at_least("hits", 0)["hits"].as_u64().unwrap();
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
    // The stop waits for the end of the server, not for the store of the daemon: that would
    // last until the limit of the wait.
    let stopped = cache.sccache(&["--stop-server"]);
    let stderr = String::from_utf8_lossy(&stopped.stderr);
    assert!(stopped.status.success(), "{stderr}");
    assert!(!stderr.contains("did not end"), "{stderr}");
}

/// A server of the store of a sandbox that the test plays: it holds the lock of the store. A stop
/// comes as two connections: the first only finds the server, and stays open; the second one
/// sends the stop, which the server closes with no reply. So each odd connection stays open, and
/// each even one is a stop. The end of the server comes `end_after` the last stop.
struct FakeServer {
    socket: std::path::PathBuf,
    done: Arc<AtomicBool>,
    /// It gives the times of the first connection and of the end, if they came.
    thread: std::thread::JoinHandle<Times>,
}

/// What a [`FakeServer`] saw.
struct Times {
    /// The first connection: the stop run asks for the process on the socket just after its
    /// start.
    first: Option<Instant>,
    /// The time at which the server gave back the store.
    released: Option<Instant>,
}

impl FakeServer {
    /// A fake server on the socket of the current release.
    fn start(cache: &CppSandbox, end_after: Duration) -> FakeServer {
        FakeServer::start_on(cache, cache.server_socket(), end_after)
    }

    /// A fake server on `socket`, for example the socket name of an older release.
    fn start_on(cache: &CppSandbox, socket: PathBuf, end_after: Duration) -> FakeServer {
        FakeServer::start_on_after(cache, socket, end_after, || {})
    }

    /// A fake server on `socket` that takes the store, then runs `before_listen`, and only then
    /// listens.
    fn start_on_after(
        cache: &CppSandbox,
        socket: PathBuf,
        end_after: Duration,
        before_listen: impl FnOnce(),
    ) -> FakeServer {
        use std::os::unix::fs::DirBuilderExt;
        for folder in [cache.store(), socket.parent().unwrap().to_owned()] {
            let mut builder = std::fs::DirBuilder::new();
            builder.recursive(true).mode(0o700).create(folder).unwrap();
        }
        let lock = std::fs::File::create(cache.store().join("daemon.lock")).unwrap();
        lock.lock().unwrap();
        before_listen();
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let done = Arc::new(AtomicBool::new(false));
        let thread = {
            let done = done.clone();
            std::thread::spawn(move || {
                let (mut connections, mut stop_at, mut lock) = (0, None, Some(lock));
                let (mut first, mut released, mut kept) = (None, None, vec![]);
                while !done.load(SeqCst) {
                    if let Ok((stream, _)) = listener.accept() {
                        connections += 1;
                        if connections == 1 {
                            first = Some(Instant::now());
                        }
                        if connections % 2 == 1 {
                            // The stop run reads the process of the server from this one. A
                            // real server keeps a connection until its request comes; after a
                            // close the kernel no longer gives the process (macOS: ENOTCONN).
                            kept.push(stream);
                        } else {
                            stop_at = Some(Instant::now());
                        }
                    }
                    if stop_at.is_some_and(|at| at.elapsed() > end_after)
                        && let Some(lock) = lock.take()
                    {
                        common::give_back(lock).unwrap();
                        released = Some(Instant::now());
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                drop(kept);
                Times { first, released }
            })
        };
        FakeServer {
            socket,
            done,
            thread,
        }
    }

    /// End the server now. It gives what it saw.
    fn end(self) -> Times {
        self.done.store(true, SeqCst);
        let times = self.thread.join().unwrap();
        std::fs::remove_file(&self.socket).unwrap();
        times
    }
}

/// The run that sends the stop can fail while the server goes on to its end, for example when
/// the reply of a server of another release cannot be read. `--stop-server` must still wait
/// until the server gives back the store.
#[test]
fn a_failed_stop_run_still_waits_for_the_end_of_the_server() {
    let cache = CppSandbox::new();
    let server = FakeServer::start(&cache, Duration::from_secs(2));
    let stopped = cache.sccache(&["--stop-server"]);
    let returned = Instant::now();
    let released = server.end().released;
    let stderr = String::from_utf8_lossy(&stopped.stderr);
    assert!(!stopped.status.success(), "{stderr}");
    let released = released.expect("the stop returned before the end of the server");
    assert!(returned >= released, "{stderr}");
    assert!(
        stderr.contains("waiting for the old cache server to end"),
        "{stderr}"
    );
}

/// A server whose end takes longer, for example because its disk does not answer: the stop
/// gives up 4.5 s after the start of the program, so the whole stop takes 5 s at most, and says
/// so. The next server takes the store when it is free.
///
/// The time counts from the first connection of the stop run, which comes after the start of
/// the program: the start of a program in this test (nice 15) took 2.1 to 2.9 s at load 25,
/// because other processes had the CPU, and from a shell 0.02 to 0.04 s. So the test has no
/// lower limit of the time: the message shows that the wait reached its limit.
#[test]
fn the_stop_waits_at_most_5_s_for_the_end_of_the_server() {
    let cache = CppSandbox::new();
    let server = FakeServer::start(&cache, Duration::from_secs(20));
    let stopped = cache.sccache(&["--stop-server"]);
    let returned = Instant::now();
    let times = server.end();
    let stderr = String::from_utf8_lossy(&stopped.stderr);
    assert!(times.released.is_none(), "the stop waited 20 s: {stderr}");
    let took = returned - times.first.expect("the stop run found the server");
    assert!(took <= Duration::from_secs(5), "{took:?}: {stderr}");
    assert!(
        stderr.contains("waiting for the old cache server to end"),
        "{stderr}"
    );
    assert!(stderr.contains("did not end in 4.5 s"), "{stderr}");
}

/// After an update, a server of the previous release can still have the store while the
/// current server runs with no store. `--stop-server` stops both and returns only when each has
/// ended or the store is free. Before, it waited only for the current server, which ends at once
/// because it never had the store, and returned while the old server still had it.
///
/// The fake old server listens only after the current server has started, so only
/// `--stop-server` stops it (a new server stops the servers of older releases when it starts).
/// It gives back the store 2 s after the stop.
#[test]
fn the_stop_waits_for_an_old_server_that_still_has_the_store() {
    let cache = CppSandbox::new();
    let previous = slicecache::previous_sccache_socket(&cache.store());
    // The current server has no store: `start_server` returns when it says why.
    let old = FakeServer::start_on_after(&cache, previous, Duration::from_secs(2), || {
        cache.start_server();
    });
    let stopped = cache.sccache(&["--stop-server"]);
    let returned = Instant::now();
    let released = old.end().released;
    let stderr = String::from_utf8_lossy(&stopped.stderr);
    assert!(stopped.status.success(), "{stderr}");
    let released = released.expect("the stop returned while the old server had the store");
    assert!(returned >= released, "{stderr}");
}

/// An update that only replaces the program leaves the server of the previous release running:
/// it has the store, a new client never connects to it, and with a group key it never ends.
/// The first server of the new release stops it, and gets the store. Before, that server had
/// no store until `slicecache setup` ran.
#[test]
fn a_new_server_stops_the_server_of_the_previous_release_and_gets_the_store() {
    let cache = CppSandbox::new();
    let previous = slicecache::previous_sccache_socket(&cache.store());
    let old = FakeServer::start_on(&cache, previous, Duration::from_millis(200));
    cache.start_server();
    // The open waits for the store; then `slicecache stats` answers.
    let stats = cache.wait_for("puts", 0);
    assert!(!stats.is_null(), "{}", cache.show_stats());
    let times = old.end();
    assert!(times.released.is_some(), "the old server got no stop");
    compile_a(&cache);
    cache.wait_for("puts", 1);
}

/// The open of the store of a sandbox waits on its pending log, a named pipe, until
/// [`HeldOpen::release`]: the server opens the pipe to write, and that waits until the test
/// opens it to read. The store must exist, and its server must not run.
struct HeldOpen {
    log: PathBuf,
    held: PathBuf,
    reader: Option<rustix::fd::OwnedFd>,
}

impl HeldOpen {
    fn new(cache: &CppSandbox) -> HeldOpen {
        let (log, held) = (
            cache.store().join("pending.log"),
            cache.store().join("held.pipe"),
        );
        std::fs::remove_file(&log).unwrap();
        let made = Command::new("mkfifo").arg(&log).status().unwrap();
        assert!(made.success(), "mkfifo {}", log.display());
        std::fs::hard_link(&log, &held).unwrap();
        HeldOpen {
            log,
            held,
            reader: None,
        }
    }

    /// The end of the wait: the path gets a usual file, and then the pipe gets a reader.
    fn release(&mut self) -> std::io::Result<()> {
        use rustix::fs::{Mode, OFlags};
        if self.reader.is_some() {
            return Ok(());
        }
        let file = self.log.with_extension("log.file");
        std::fs::write(&file, b"")?;
        std::fs::rename(&file, &self.log)?;
        let flags = OFlags::RDONLY | OFlags::NONBLOCK;
        self.reader = Some(rustix::fs::open(&self.held, flags, Mode::empty())?);
        Ok(())
    }
}

/// A test that fails before the release must not leave its server in the open.
impl Drop for HeldOpen {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

/// Start the server of `cache` with `--start-server`, which does not wait for the open of the
/// store, and wait until it listens.
fn start_before_the_open(cache: &CppSandbox) {
    let started = cache.sccache(&["--start-server"]);
    let text = String::from_utf8_lossy(&started.stderr);
    assert!(
        started.status.success() || text.contains("Timed out"),
        "{text}"
    );
    let socket = cache.server_socket();
    poll(Duration::from_secs(120), "no server listens", || {
        connects(&socket)
    });
}

/// A project at `root` with the sources `a`, `b` and `c`.
fn three_files(root: &Path) {
    one_file(root, "a.c", A);
    std::fs::write(root.join("src/b.c"), "int b(void) { return 2; }\n").unwrap();
    std::fs::write(root.join("src/c.c"), "int c(void) { return 3; }\n").unwrap();
}

/// A build that starts the server has its first gets before the open of the store: on a quiet
/// slicecache-a the open took 1.5 to 3.4 s, and such a build got 0 hits of 13 from a warm store
/// when no get waited. A get waits for the open within a budget (`GET_BUDGET`, 3 s, in
/// late_cache.rs), so an open of 1.5 s gives the build its hits.
#[test]
fn a_build_that_starts_with_the_server_gets_its_hits_from_an_open_of_1_5_s() {
    let cache = CppSandbox::new();
    let root = cache.path("proj");
    three_files(&root);
    cache.start_server();
    for name in ["a", "b", "c"] {
        timed_compile(&cache, &root, name);
    }
    cache.wait_for("puts", 3);
    let stopped = cache.sccache(&["--stop-server"]);
    assert!(stopped.status.success(), "{stopped:?}");
    common::wait_for_unlock(&cache.store().join("daemon.lock")).unwrap();
    let mut held = HeldOpen::new(&cache);
    start_before_the_open(&cache);
    let released = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        held.release().unwrap();
        held
    });
    for name in ["a", "b", "c"] {
        timed_compile(&cache, &root, name);
    }
    let _held = released.join().unwrap();
    let stats = cache.wait_for("hits", 3);
    assert_eq!(stats["misses"], 0, "{stats}");
}

/// The store can take much longer to open, for example after a kill on a busy disk (8 to 78 s
/// were measured on slicecache-a). sccache answers a compile only after its put, so the put
/// never waits for the open, and the gets of all compiles wait for it together for at most the
/// budget (`GET_BUDGET`, 3 s, in late_cache.rs). Then each compile is a miss, and its put is not
/// stored: both are counted when the store has opened.
///
/// Here the open waits until the test ends it, after the compiles. Before, each get waited 5 s
/// for the open and each put up to 60 s. The records of the gets give their waits.
#[test]
fn a_slow_open_of_the_store_costs_the_compiles_at_most_the_budget_in_total() {
    let mut cache = CppSandbox::new();
    let timings = cache.path(TIMINGS);
    cache.env("SLICECACHE_TIMINGS", &timings);
    let root = cache.path("proj");
    three_files(&root);
    cache.start_server(); // it makes the store
    let stopped = cache.sccache(&["--stop-server"]);
    assert!(stopped.status.success(), "{stopped:?}");
    common::wait_for_unlock(&cache.store().join("daemon.lock")).unwrap();
    let mut held = HeldOpen::new(&cache);
    start_before_the_open(&cache);
    let start = Instant::now();
    for name in ["a", "b", "c"] {
        timed_compile(&cache, &root, name);
    }
    let took = start.elapsed();
    held.release().unwrap();
    // The open is held for all the compiles, so a put that waited for it would hold its compile
    // until the test ends the open.
    assert!(
        took < Duration::from_secs(30),
        "the compiles took {took:?}: a put waited"
    );
    let stats = cache.wait_for("lost_puts", 3);
    assert_eq!(
        (stats["misses"].as_u64(), stats["puts"].as_u64()),
        (Some(3), Some(0)),
        "{stats}"
    );
    // The server writes the records in the background.
    poll(Duration::from_secs(60), "not 3 get records", || {
        records(&timings, "get").len() >= 3
    });
    let gets = records(&timings, "get");
    let waits: Vec<_> = gets
        .iter()
        .map(|get| Duration::from_micros(get["total_us"].as_u64().unwrap()))
        .collect();
    let total: Duration = waits.iter().sum();
    // 3 s, plus 1 s for a loaded machine.
    assert!(
        total < Duration::from_secs(4),
        "the gets waited {total:?} in total: {waits:?}; the compiles took {took:?}"
    );
    let long = waits.iter().filter(|wait| **wait > Duration::from_secs(1));
    assert!(long.count() <= 1, "more than one get waited: {waits:?}");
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

/// A socket folder that other users can open: another user could listen there and send back
/// wrong objects. So no server listens there and no compile connects there; the compile runs
/// without the cache and says why.
#[test]
fn a_socket_folder_that_others_can_open_is_not_used() {
    let mut cache = CppSandbox::new();
    // No server can start here.
    cache.first_compile_starts_the_server();
    let folder = cache.path("sockets");
    std::fs::create_dir(&folder).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o777);
    std::fs::set_permissions(&folder, mode).unwrap();
    let socket = folder.join("s.sock");
    // The socket that the program uses when this variable is set.
    cache.env("SLICECACHE_OLD_SERVER_SOCKET", &socket);
    let stderr = compile_a(&cache);
    let fix = format!("chmod 700 {}", folder.display());
    assert!(stderr.contains(&fix), "{stderr}");
    assert!(stderr.contains("without the cache"), "{stderr}");
    let started = cache.sccache(&["--start-server"]);
    assert!(!started.status.success());
    assert!(
        std::fs::read_dir(&folder).unwrap().next().is_none(),
        "a socket is in the folder"
    );
}

/// A process of another user that listens in such a folder gets no connect.
#[test]
fn a_socket_in_a_folder_that_others_can_open_gets_no_connect() {
    let mut cache = CppSandbox::new();
    // No server can start here.
    cache.first_compile_starts_the_server();
    let folder = cache.path("sockets");
    std::fs::create_dir(&folder).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o777);
    std::fs::set_permissions(&folder, mode).unwrap();
    let socket = folder.join("s.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    cache.env("SLICECACHE_OLD_SERVER_SOCKET", &socket);
    let stderr = compile_a(&cache);
    assert!(stderr.contains("without the cache"), "{stderr}");
    let accepted = listener.accept().map(|_| ()).map_err(|e| e.kind());
    assert_eq!(accepted, Err(std::io::ErrorKind::WouldBlock));
}

#[test]
fn a_compile_runs_locally_when_no_server_can_start() {
    let mut cache = CppSandbox::new();
    // No server can start here.
    cache.first_compile_starts_the_server();
    // sccache makes a socket in the temp folder to wait for its server.
    cache.env("TMPDIR", "/no/such/folder");
    let stderr = compile_a(&cache);
    assert!(stderr.contains("compiling locally"), "{stderr}");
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

/// Compile `src/<name>.c` of the project at `root` to `<name>.o` through the linked sccache, and
/// check the object against its reference. Returns how long the compile took.
fn timed_compile(cache: &CppSandbox, root: &Path, name: &str) -> Duration {
    let (source, object) = (format!("src/{name}.c"), format!("{name}.o"));
    // Not in the time: the probe answer and the start of the server before the first compile.
    cache.ready("cc", root, &[]);
    let start = Instant::now();
    cache.cc(root, "cc", &["-g", "-c", &source, "-o", &object]);
    let took = start.elapsed();
    let wanted = reference(cache, root, &["-g"], &source, &format!("ref-{name}.o"));
    assert!(
        std::fs::read(root.join(&object)).unwrap() == wanted,
        "{object}"
    );
    took
}

#[test]
fn a_store_that_is_busy_at_the_start_does_not_hold_a_compile() {
    let cache = CppSandbox::new();
    let root = cache.path("proj");
    one_file(&root, "a.c", A);
    std::fs::write(root.join("src/b.c"), "int b(void) { return 2; }\n").unwrap();
    std::fs::write(root.join("src/c.c"), "int c(void) { return 3; }\n").unwrap();
    timed_compile(&cache, &root, "a");
    cache.wait_for("puts", 1);
    let stopped = cache.sccache(&["--stop-server"]);
    assert!(stopped.status.success(), "{stopped:?}");
    // The test takes the lock when the old server gives it back, and keeps it. Declared after
    // the sandbox, so that it ends first and teardown gets the lock.
    let held = std::fs::File::open(cache.store().join("daemon.lock")).unwrap();
    held.lock().unwrap();
    // The time of a start on a busy machine is not the hold that the test measures.
    cache.start_server();
    let took = timed_compile(&cache, &root, "b");
    // The gets wait for the open at most 3 s in total (`GET_BUDGET` in late_cache.rs); 10 s
    // for a loaded machine.
    assert!(took < Duration::from_secs(10), "the compile took {took:?}");
    has_no_store(&cache, "another slicecache daemon uses the store folder");

    // When the lock is free, the server opens the store again: LATER_RETRIES (10 s) in
    // late_cache.rs, plus 15 s for a loaded machine.
    drop(held);
    let store = format!("slicecache: {}", cache.store().display());
    poll(
        Duration::from_secs(25),
        "the store is not open again",
        || cache.show_stats().contains(&store),
    );
    let puts = cache.stats()["puts"].as_u64().unwrap();
    timed_compile(&cache, &root, "c");
    cache.wait_at_least("puts", puts + 1);
}

/// The group key of the two machines of one test. Two runs of these tests at once (two copies,
/// or the tests of two worktrees) can dial the peer port of the other run. With one key for
/// all, a machine of one run then got hits from a machine of the other (seen with three copies
/// at once).
fn group_key(ports: [u16; 2]) -> String {
    let mut key = blake3::Hasher::new();
    key.update(&std::process::id().to_le_bytes());
    for port in ports {
        key.update(&port.to_le_bytes());
    }
    key.finalize().to_hex().to_string()
}

/// A sandbox of one of two machines in one group, with its peer port `ports[own]`.
fn machine(ports: [u16; 2], own: usize) -> CppSandbox {
    let mut cache = CppSandbox::new();
    let peers = ports.map(|port| format!("127.0.0.1:{port}")).join(",");
    cache
        .env("SLICECACHE_GROUP_KEY", group_key(ports))
        .env("SLICECACHE_MDNS", "false")
        .env("SLICECACHE_PEERS", peers)
        .env("SLICECACHE_PEER_PORT", ports[own].to_string())
        // With a key, a server has no idle timeout, and a failed test would leave one for ever.
        .env("SCCACHE_IDLE_TIMEOUT", "60");
    // The stage times of each request, and a server log with the time of each step of a
    // compile (the get, the compile, the cache write), for the message of a failed test.
    let (timings, log) = (cache.path(TIMINGS), cache.path(SERVER_LOG));
    cache
        .env("SLICECACHE_TIMINGS", timings)
        .env("SCCACHE_LOG", "info,sccache=debug")
        .env("SCCACHE_LOG_MILLIS", "1")
        .env("SCCACHE_ERROR_LOG", log);
    one_file(&cache.path("proj"), "a.c", A);
    std::fs::write(cache.path("proj/src/b.c"), "int b(void) { return 2; }\n").unwrap();
    cache
}

/// The file of the stage times of a [`machine`] (`SLICECACHE_TIMINGS`).
const TIMINGS: &str = "timings.jsonl";

/// The log of the sccache server of a [`machine`].
const SERVER_LOG: &str = "server.log";

/// Only the get of a compile can wait for a paused peer: for at most the find deadline of that
/// peer (`FIND_WAIT`). So the test measures the get, not the whole compile. The rest of the
/// compile is local work, and in this sandbox the put waits for its sync (immediate mode): at
/// load 99 to 130 the get took 0.28 to 0.39 s, and the sync of the put 0.8 to 3.6 s.
#[test]
fn a_paused_peer_holds_a_compile_for_a_short_time() {
    let ports = [common::free_port(), common::free_port()];
    let (one, two) = (machine(ports, 0), machine(ports, 1));
    timed_compile(&one, &one.path("proj"), "a");
    timed_compile(&one, &one.path("proj"), "b");
    one.wait_for("puts", 2);
    two.start_server();
    two.wait_for("peers", 1);
    // Without the fault, two gets a hit from one: so a miss below comes from the pause.
    timed_compile(&two, &two.path("proj"), "b");
    let stats = two.wait_for("hits", 1);
    assert!(stats["bytes_served_peers"].as_u64().unwrap() > 0, "{stats}");
    // After both sandboxes, so that it ends first: the server of one gets SIGCONT before the
    // teardown stops it. While it is paused, the test asks nothing of it (its client has no
    // deadline).
    let pid = pid_on(&one.store().join("daemon.sock")).expect("the server of one");
    let _paused = Paused::new(pid);
    // The count must not change while one is paused.
    let received = two.stats()["bytes_received"].clone();
    let (timings, log) = (two.path(TIMINGS), two.path(SERVER_LOG));
    let logged = file_len(&log);
    let took = timed_compile(&two, &two.path("proj"), "a");
    let stats = two.wait_for("misses", 1);
    let got = (&stats["hits"], &stats["bytes_received"]);
    assert_eq!(got, (&1.into(), &received), "{stats}");
    // The record of the one miss. The server writes the records in the background.
    let misses = || {
        let gets = records(&timings, "get").into_iter();
        gets.filter(|get| get["outcome"] == "miss")
            .collect::<Vec<_>>()
    };
    poll(Duration::from_secs(60), "the miss has no record", || {
        !misses().is_empty()
    });
    let [get] = &misses()[..] else {
        panic!("not one miss: {:?}", misses());
    };
    let held = Duration::from_micros(get["total_us"].as_u64().unwrap());
    let compile_log = || {
        let text = std::fs::read(&log).unwrap_or_default();
        String::from_utf8_lossy(text.get(logged..).unwrap_or_default()).into_owned()
    };
    // FIND_WAIT, plus 4 s for a loaded machine: the rest of the get is one lookup in the index.
    assert!(
        held < FIND_WAIT + Duration::from_secs(4),
        "the get took {held:?} (the whole compile {took:?}): {get}\n{}",
        compile_log()
    );
}
