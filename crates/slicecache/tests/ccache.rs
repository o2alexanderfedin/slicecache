//! Real ccache (4.13 or later) with slicecache as its remote storage, through the storage
//! helper `ccache-storage-slicecache` and the store owner. Each test has its own sandbox: its own
//! store, config, ccache folder and helper.

mod common;

use async_trait::async_trait;
use bytes::Bytes;
use common::cpp::{CppSandbox, GET_DEADLINE, get_wait, wait_for_file, warm_up};
use slicecache_crsh::{Backend, Fault, Server, StopMode};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::Arc;
use std::time::{Duration, Instant};

const HELPER: &str = env!("CARGO_BIN_EXE_ccache-storage-slicecache");

/// Compile `file` in `src` with `ccache cc`, after the object of an earlier compile is removed.
/// The compile must pass and make the object.
fn compile(cache: &CppSandbox, src: &Path, file: &str) {
    let object = src.join(file).with_extension("o");
    let _ = std::fs::remove_file(&object);
    let object_arg = object.to_str().unwrap();
    let out = cache.ccache(src, &["cc", "-c", file, "-o", object_arg]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ccache cc failed: {stderr}");
    assert!(object.exists(), "no object: {stderr}");
}

/// Start the sccache server of the sandbox store, and wait until it serves ccache frames.
fn start_owner(cache: &CppSandbox) {
    cache.start_server();
    let socket = cache.crsh_socket();
    // The server opens the store first; a loaded machine can take seconds.
    let bound = wait_for_file(&socket, Duration::from_secs(30));
    assert!(bound, "the server does not serve {}", socket.display());
}

#[test]
fn a_second_compile_gets_a_remote_hit_through_the_helper() {
    // The ccache log names the fault of a storage error.
    let Some(cache) = sandbox(Path::new(HELPER)) else {
        return;
    };
    warm_up(Path::new(HELPER));
    start_owner(&cache);
    let src = cache.path("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.c"), "int a(void) { return 1; }\n").unwrap();

    compile(&cache, &src, "a.c");
    compile(&cache, &src, "a.c");

    let ccache = cache.ccache_stats();
    let counter = |name: &str| ccache.get(name).copied().unwrap_or(0);
    let failed = counter("remote_storage_read_hit") == 0 || counter("remote_storage_error") > 0;
    if failed {
        let log = ccache_log(&cache);
        let storage = log
            .lines()
            .filter(|l| l.contains("storage") || l.contains("emote"));
        let storage = storage.collect::<Vec<_>>().join("\n");
        panic!(
            "{ccache:?}\nccache:\n{storage}\nhelper:\n{}",
            helper_log(&cache)
        );
    }
    let store = cache.store_stats();
    assert_eq!(store["puts"], 2, "a result and a manifest: {store}");
    assert!(store["hits"].as_u64().unwrap_or(0) >= 1, "{store}");
}

/// A sandbox for ccache through `helper`, with a ccache log. `None` when the test skips (no
/// ccache 4.13 or later).
fn sandbox(helper: &Path) -> Option<CppSandbox> {
    let mut cache = CppSandbox::new().with_ccache();
    if !cache.ccache_ready() {
        return None;
    }
    let log = cache.path("ccache.log");
    cache.env("CCACHE_LOGFILE", log);
    cache.use_ccache_helper(helper);
    Some(cache)
}

/// Write `text` into `src/<name>` of the sandbox. Returns the folder.
fn source(cache: &CppSandbox, name: &str, text: &str) -> PathBuf {
    let src = cache.path("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join(name), text).unwrap();
    src
}

/// `ccache cc -c <file>` in `src`, after the object of an earlier compile is removed.
fn try_compile(cache: &CppSandbox, src: &Path, file: &str) -> Output {
    let object = src.join(file).with_extension("o");
    let _ = std::fs::remove_file(&object);
    cache.ccache(src, &["cc", "-c", file, "-o", object.to_str().unwrap()])
}

fn counter(cache: &CppSandbox, name: &str) -> u64 {
    cache.ccache_stats().get(name).copied().unwrap_or(0)
}

/// The log of the helper in the sandbox (empty when there is none).
fn helper_log(cache: &CppSandbox) -> String {
    let log = cache.path("home/.local/state/slicecache/ccache-storage-slicecache.log");
    std::fs::read_to_string(log).unwrap_or_default()
}

/// The text of the ccache log, for a failed assertion.
fn ccache_log(cache: &CppSandbox) -> String {
    std::fs::read_to_string(cache.path("ccache.log")).unwrap_or_default()
}

#[test]
fn a_missing_helper_path_is_a_build_error() {
    let Some(cache) = sandbox(&PathBuf::from("/no/such/folder/ccache-storage-slicecache")) else {
        return;
    };
    let src = source(&cache, "a.c", "int a(void) { return 1; }\n");
    let out = try_compile(&cache, &src, "a.c");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(!src.join("a.o").exists());
    assert!(stderr.contains("slicecache"), "{stderr}");
}

#[test]
fn a_helper_that_exits_at_start_costs_one_wait() {
    let script = |cache: &CppSandbox| {
        let path = cache.path("exit3");
        std::fs::write(&path, "#!/bin/sh\nexit 3\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    // The path of the script is known only after the sandbox exists.
    let Some(mut cache) = sandbox(Path::new(HELPER)) else {
        return;
    };
    let exit3 = script(&cache);
    cache.use_ccache_helper(&exit3);
    let src = source(&cache, "a.c", "int a(void) { return 1; }\n");
    let out = try_compile(&cache, &src, "a.c");
    assert!(out.status.success(), "{out:?}");
    assert!(src.join("a.o").exists());
    assert_eq!(
        counter(&cache, "remote_storage_timeout"),
        1,
        "{}",
        ccache_log(&cache)
    );
}

#[test]
fn an_owner_that_cannot_start_is_a_fast_error() {
    let folder = tempfile::Builder::new()
        .prefix("slc-")
        .tempdir_in("/tmp")
        .unwrap();
    let alone = folder.path().join("ccache-storage-slicecache");
    std::fs::copy(HELPER, &alone).unwrap();
    warm_up(&alone);
    let Some(cache) = sandbox(&alone) else {
        return;
    };
    let src = source(&cache, "a.c", "int a(void) { return 1; }\n");
    let out = try_compile(&cache, &src, "a.c");
    assert!(out.status.success(), "{out:?}");
    assert!(src.join("a.o").exists());
    let log = ccache_log(&cache);
    assert!(counter(&cache, "remote_storage_error") >= 1, "{log}");
    assert_eq!(counter(&cache, "remote_storage_timeout"), 0, "{log}");
    // The error comes from the start, not from a deadline of the helper.
    let failed = "] Remote storage get failed: cannot start the store owner";
    assert!(log.contains(failed), "{log}");
    // By the clock of ccache, and only the get: a busy machine makes the whole compile slow (at
    // load 100 it took 13 s, of which ccache needed 2.5 s to find the type of the compiler).
    let get = get_wait(&log);
    assert!(get < GET_DEADLINE, "{get:?}\n{log}");
}

/// A store owner that never answers a get.
struct SlowOwner;

#[async_trait]
impl Backend for SlowOwner {
    async fn get(&self, _: &[u8]) -> Result<Option<Bytes>, Fault> {
        std::future::pending().await
    }

    async fn put(&self, _: &[u8], _: Bytes, _: bool) -> Result<bool, Fault> {
        Ok(true)
    }

    async fn remove(&self, _: &[u8]) -> Result<bool, Fault> {
        Ok(false)
    }
}

#[test]
fn a_slow_owner_gives_up_before_ccache() {
    let Some(cache) = sandbox(Path::new(HELPER)) else {
        return;
    };
    warm_up(Path::new(HELPER));
    let socket = cache.crsh_socket();
    let folder = socket.parent().unwrap();
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
        .unwrap();
    let _ = std::fs::remove_file(&socket);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let listener = runtime.block_on(async { tokio::net::UnixListener::bind(&socket) });
    let server = Server::new(Arc::new(SlowOwner), 1 << 20, StopMode::CloseConnection);
    runtime.spawn(server.serve(listener.unwrap(), Box::pin(std::future::pending())));

    let src = source(&cache, "a.c", "int a(void) { return 1; }\n");
    let out = try_compile(&cache, &src, "a.c");
    assert!(out.status.success(), "{out:?}");
    assert!(src.join("a.o").exists());
    let log = ccache_log(&cache);
    assert!(counter(&cache, "remote_storage_error") >= 1, "{log}");
    assert_eq!(counter(&cache, "remote_storage_timeout"), 0, "{log}");
    drop(runtime);
    let _ = std::fs::remove_file(&socket);
}

#[test]
fn a_manifest_put_replaces_the_old_one() {
    let Some(cache) = sandbox(Path::new(HELPER)) else {
        return;
    };
    warm_up(Path::new(HELPER));
    start_owner(&cache);
    let src = source(
        &cache,
        "m.c",
        "#include \"h.h\"\nint m(void) { return H; }\n",
    );
    let compile_with = |h: u32| {
        std::fs::write(src.join("h.h"), format!("#define H {h}\n")).unwrap();
        compile(&cache, &src, "m.c");
    };
    compile_with(1);
    compile_with(2);
    let (hits, misses) = (
        counter(&cache, "remote_storage_read_hit"),
        counter(&cache, "cache_miss"),
    );
    compile_with(1);
    assert!(
        counter(&cache, "remote_storage_read_hit") > hits,
        "{}",
        ccache_log(&cache)
    );
    assert_eq!(counter(&cache, "cache_miss"), misses);
    // A hit in direct mode for H 2 needs the manifest that the second compile wrote.
    let direct = counter(&cache, "direct_cache_hit");
    compile_with(2);
    assert!(
        counter(&cache, "direct_cache_hit") > direct,
        "{}",
        ccache_log(&cache)
    );
}

#[test]
fn twelve_parallel_compiles_share_one_helper() {
    let Some(cache) = sandbox(Path::new(HELPER)) else {
        return;
    };
    warm_up(Path::new(HELPER));
    start_owner(&cache);
    let src = cache.path("src");
    std::fs::create_dir_all(&src).unwrap();
    let children: Vec<_> = (0..12)
        .map(|i| {
            let file = format!("f{i}.c");
            std::fs::write(
                src.join(&file),
                format!("int f{i}(void) {{ return {i}; }}\n"),
            )
            .unwrap();
            let object = format!("f{i}.o");
            let mut c = cache.command("ccache", &src);
            c.args(["cc", "-c", &file, "-o", &object]).spawn().unwrap()
        })
        .collect();
    for child in children {
        assert!(child.wait_with_output().unwrap().status.success());
    }
    for i in 0..12 {
        assert!(src.join(format!("f{i}.o")).exists(), "f{i}.o");
    }
    let log = helper_log(&cache);
    let starts = log
        .lines()
        .filter(|line| line.contains(": start: "))
        .count();
    assert_eq!(starts, 1, "{log}");
}

#[test]
fn the_first_compile_after_a_cold_start_starts_the_owner() {
    let Some(cache) = sandbox(Path::new(HELPER)) else {
        return;
    };
    warm_up(Path::new(HELPER));
    warm_up(&Path::new(HELPER).with_file_name("sccache"));
    let src = source(&cache, "a.c", "int a(void) { return 3; }\n");
    // A cold start can take longer than the get deadline: then this one is a miss with an
    // error, and the compile still passes.
    compile(&cache, &src, "a.c");
    let start = Instant::now();
    while cache.store_stats().is_null() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the helper started no server"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    // The fault memory of a slow start ends after 2 s.
    std::thread::sleep(Duration::from_secs(3));
    compile(&cache, &src, "a.c");
    let hits = counter(&cache, "remote_storage_read_hit");
    compile(&cache, &src, "a.c");
    assert!(
        counter(&cache, "remote_storage_read_hit") > hits,
        "{}",
        ccache_log(&cache)
    );
}

#[test]
fn stop_storage_helpers_ends_our_helper() {
    let Some(cache) = sandbox(Path::new(HELPER)) else {
        return;
    };
    warm_up(Path::new(HELPER));
    start_owner(&cache);
    let src = source(&cache, "a.c", "int a(void) { return 4; }\n");
    compile(&cache, &src, "a.c");
    let stopped = cache.ccache(&cache.path(""), &["--stop-storage-helpers"]);
    assert!(stopped.status.success(), "{stopped:?}");
    let start = Instant::now();
    while !helper_log(&cache).contains(": exit: stop") {
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "{}",
            helper_log(&cache)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The rule of docs/cpp.md for hits from another folder: `base_dir` set to the project folder
/// and `-ffile-prefix-map=<project folder>=.`, with `hash_dir` on. The second folder gets a
/// remote hit, and its object is the object of a compile with no cache: it holds no path of the
/// first folder.
#[test]
fn base_dir_and_the_prefix_map_share_across_folders_with_the_right_object() {
    let Some(cache) = sandbox(Path::new(HELPER)) else {
        return;
    };
    warm_up(Path::new(HELPER));
    start_owner(&cache);
    let text =
        "#include \"m.h\"\nconst char *f(void) { return __FILE__; }\nint g(void) { return M; }\n";
    // No symbolic link in the paths (/tmp is one on macOS), so cwd and the flags agree.
    let sandbox = cache.path("").canonicalize().unwrap();
    let roots = [sandbox.join("a"), sandbox.join("b")];
    for root in &roots {
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/m.c"), text).unwrap();
        std::fs::write(root.join("src/m.h"), "#define M 4\n").unwrap();
    }
    // As CMake writes it: absolute paths, and the build in a folder of the project.
    let compile_in = |root: &Path, object: &str, remote: bool| {
        let build = root.join("build");
        std::fs::create_dir_all(&build).unwrap();
        let mut c = cache.command("ccache", &build);
        c.env("CCACHE_BASEDIR", root);
        if !remote {
            c.env_remove("CCACHE_REMOTE_STORAGE")
                .env_remove("CCACHE_REMOTE_ONLY")
                .env("CCACHE_DIR", root.join("cold-ccache"));
        }
        let map = format!("-ffile-prefix-map={}=.", root.display());
        let include = format!("-I{}", root.join("src").display());
        let source = root.join("src/m.c");
        let out = c
            .args(["cc", "-g", &map, &include, "-c"])
            .arg(&source)
            .arg("-o")
            .arg(build.join(object))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        std::fs::read(build.join(object)).unwrap()
    };
    compile_in(&roots[0], "m.o", true);
    let hits = counter(&cache, "remote_storage_read_hit");
    let shared = compile_in(&roots[1], "m.o", true);
    assert!(
        counter(&cache, "remote_storage_read_hit") > hits,
        "no hit in the second folder: {}",
        ccache_log(&cache)
    );
    let cold = compile_in(&roots[1], "cold.o", false);
    assert!(shared == cold, "the object from the cache is not that of b");
    let first = roots[0].to_str().unwrap().as_bytes();
    let has_first = shared.windows(first.len()).any(|window| window == first);
    assert!(!has_first, "the object of b holds the folder of a");
}

/// A user who shares only through the environment: the server that the helper starts gets the
/// group key, so it is a peer (it makes its peer key), and it does not look in the local
/// network (`SLICECACHE_MDNS=false`).
#[test]
fn the_server_that_the_helper_starts_gets_the_sharing_settings() {
    let Some(mut cache) = sandbox(Path::new(HELPER)) else {
        return;
    };
    cache
        .env("SLICECACHE_GROUP_KEY", common::GROUP_KEY)
        .env("SLICECACHE_MDNS", "false")
        .env("SLICECACHE_PEER_PORT", "0");
    warm_up(Path::new(HELPER));
    warm_up(&Path::new(HELPER).with_file_name("sccache"));
    let src = source(&cache, "a.c", "int a(void) { return 5; }\n");
    compile(&cache, &src, "a.c");
    let start = Instant::now();
    while cache.store_stats().is_null() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the helper started no server: {}",
            helper_log(&cache)
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    let key = cache.store().join("peer.key");
    assert!(
        wait_for_file(&key, Duration::from_secs(30)),
        "the server is no peer: {}",
        helper_log(&cache)
    );
}
