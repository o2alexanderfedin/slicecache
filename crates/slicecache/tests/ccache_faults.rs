//! Faults of slicecache on the ccache path: a stopped, slow or full slicecache, with real ccache
//! (4.13 or later), the storage helper `ccache-storage-slicecache` and the store owner. Each test
//! checks four things: the compile or the build exits with 0, each object is byte-equal to the
//! object of a plain compile of the same line, a counter of ccache or of the store shows that the
//! fault fired, and, for a slow fault, the compile ends inside a time limit.

mod common;

use common::cpp::{CppSandbox, Paused, pid_on, slow_compiler, wait_for_file, warm_up};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

const HELPER: &str = env!("CARGO_BIN_EXE_ccache-storage-slicecache");

/// ccache waits this long for each answer of a helper (its default `data-timeout`), and then
/// counts `remote_storage_timeout`.
const DATA_TIMEOUT: Duration = Duration::from_secs(10);

/// More time for a time limit on a loaded machine: in the runs of this test the load average was
/// about 30, and a compile with a 5 s wait for the owner took up to 12.4 s. The 10 s of ccache
/// itself is checked exactly by its counter `remote_storage_timeout`, which must stay 0.
const LOADED: Duration = Duration::from_secs(5);

/// The sleep of the slow compiler, in seconds.
const SLOW: u32 = 2;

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
    // The endpoint of the helper goes into the sandbox, not into /tmp/ccache-tmp-<uid>.
    let temp = cache.path("ccache-tmp");
    cache.env("CCACHE_TEMPDIR", temp);
    cache.use_ccache_helper(Path::new(HELPER));
    // A first start of a new program file can take longer than the 10 s of ccache on macOS.
    warm_up(Path::new(HELPER));
    warm_up(&Path::new(HELPER).with_file_name("sccache"));
    Some(cache)
}

/// Start the store owner (the sccache server of the sandbox store), wait until it serves ccache
/// frames, and return its PID.
fn start_owner(cache: &CppSandbox) -> u32 {
    let started = cache.sccache(&["--start-server"]);
    assert!(started.status.success(), "{started:?}");
    let socket = cache.crsh_socket();
    // The server opens the store first; a loaded machine can take seconds.
    let bound = wait_for_file(&socket, Duration::from_secs(30));
    assert!(bound, "the server does not serve {}", socket.display());
    owner_pid(cache)
}

/// The PID of the store owner: the process on `<store>/daemon.sock`.
fn owner_pid(cache: &CppSandbox) -> u32 {
    pid_on(&cache.store().join("daemon.sock")).expect("the owner has the store socket")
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

/// The object of a plain compile of `src/<name>.c` in `root`, with no cache.
fn reference(cache: &CppSandbox, root: &Path, name: &str) -> Vec<u8> {
    let (source, out) = (format!("src/{name}.c"), format!("ref/{name}.o"));
    let mut c = cache.command("cc", root);
    let done = c.args(["-g", "-c", &source, "-o", &out]).output().unwrap();
    assert!(done.status.success(), "cc {source}: {done:?}");
    std::fs::read(root.join(out)).unwrap()
}

/// The object `<name>.o` in `root` is byte-equal to a plain compile of `src/<name>.c`.
fn object_is_right(cache: &CppSandbox, root: &Path, name: &str) {
    let got = std::fs::read(root.join(format!("{name}.o"))).unwrap();
    let wanted = reference(cache, root, name);
    assert!(
        got == wanted,
        "{name}.o differs from a compile without the cache"
    );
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
    object_is_right(cache, root, name);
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
    format!("{ccache}\n--- helper log ---\n{}", helper_log(cache))
}

/// Poll `done` every 50 ms for at most `limit`. Panics with `what` at the limit.
fn poll(limit: Duration, what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "{what} after {limit:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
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
    compile(cache, root, "cc", name);
    assert!(
        stat(cache, "remote_storage_write") > writes,
        "{}",
        logs(cache)
    );
    let hits = stat(cache, "remote_storage_read_hit");
    compile(cache, root, "cc", name);
    assert!(
        stat(cache, "remote_storage_read_hit") > hits,
        "{}",
        logs(cache)
    );
}

/// The lines of the marker file of the slow compiler.
fn lines(marker: &Path) -> usize {
    std::fs::read_to_string(marker).map_or(0, |t| t.lines().count())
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
        logs(&cache)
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
    eprintln!("a get with the owner paused: the compile took {took:?}");
    assert!(took < DATA_TIMEOUT + LOADED, "the compile took {took:?}");
    let log = logs(&cache);
    assert_eq!(stat(&cache, "remote_storage_timeout"), timeouts, "{log}");
    assert!(stat(&cache, "remote_storage_error") > errors, "{log}");
    // GET_DEADLINE in ccache_helper/owner.rs.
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
    let slow = slow_compiler(&cache.path("slow"), &marker, SLOW);
    let pid = start_owner(&cache);
    compile(&cache, &root, "cc", "a");
    assert!(
        stat(&cache, "remote_storage_write") >= 1,
        "{}",
        logs(&cache)
    );
    settle(&cache);
    let (errors, timeouts) = (
        stat(&cache, "remote_storage_error"),
        stat(&cache, "remote_storage_timeout"),
    );

    let _ = std::fs::remove_file(root.join("c.o"));
    let mut c = cache.command("ccache", &root);
    c.arg(&slow).args(["-g", "-c", "src/c.c", "-o", "c.o"]);
    let child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = child.unwrap();
    // The slow compiler writes the marker after the gets of ccache, and sleeps before it
    // compiles. A pause now falls on the put that comes after the compile.
    poll(Duration::from_secs(30), "no compile", || {
        lines(&marker) >= 1
    });
    let paused = Paused::new(pid);
    let start = Instant::now();
    // ccache writes the object when the compiler ends; the put comes after that.
    let mut compiled = None;
    while child.try_wait().unwrap().is_none() {
        if compiled.is_none() && root.join("c.o").exists() {
            compiled = Some(Instant::now());
        }
        assert!(start.elapsed() < Duration::from_secs(60), "ccache hangs");
        std::thread::sleep(Duration::from_millis(20));
    }
    let end = Instant::now();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let (took, put) = (end - start, end - compiled.unwrap_or(start));
    eprintln!("a put with the owner paused: {took:?} after the pause, {put:?} after the compile");
    // The put part ends before the 10 s of ccache. The whole compile: the sleep of the slow
    // compiler, plus those 10 s.
    assert!(put < DATA_TIMEOUT + LOADED, "the put took {put:?}");
    let limit = Duration::from_secs(SLOW.into()) + DATA_TIMEOUT + LOADED;
    assert!(took < limit, "the compile took {took:?}");
    object_is_right(&cache, &root, "c");
    let log = logs(&cache);
    assert_eq!(stat(&cache, "remote_storage_timeout"), timeouts, "{log}");
    assert!(stat(&cache, "remote_storage_error") > errors, "{log}");
    // PUT_DEADLINE in ccache_helper/owner.rs: the put, not a get, waited for the owner.
    assert!(log.contains("did not answer in 8 s"), "{log}");

    drop(paused);
    works_again(&cache, &root, "d");
}
