//! Real ccache (4.13 or later) with slicecache as its remote storage, through the storage
//! helper `ccache-storage-slicecache` and the store owner. Each test has its own sandbox: its own
//! store, config, ccache folder and helper.

mod common;

use common::cpp::{CppSandbox, wait_for_file, warm_up};
use std::path::Path;
use std::time::Duration;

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
    let started = cache.sccache(&["--start-server"]);
    assert!(started.status.success(), "{started:?}");
    let socket = cache.crsh_socket();
    // The server opens the store first; a loaded machine can take seconds.
    let bound = wait_for_file(&socket, Duration::from_secs(30));
    assert!(bound, "the server does not serve {}", socket.display());
}

#[test]
fn a_second_compile_gets_a_remote_hit_through_the_helper() {
    let mut cache = CppSandbox::new().with_ccache();
    if !cache.ccache_ready() {
        return;
    }
    cache.use_ccache_helper(Path::new(HELPER));
    warm_up(Path::new(HELPER));
    start_owner(&cache);
    let src = cache.path("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.c"), "int a(void) { return 1; }\n").unwrap();

    compile(&cache, &src, "a.c");
    compile(&cache, &src, "a.c");

    let ccache = cache.ccache_stats();
    let counter = |name: &str| ccache.get(name).copied().unwrap_or(0);
    assert!(counter("remote_storage_read_hit") >= 1, "{ccache:?}");
    assert_eq!(counter("remote_storage_error"), 0, "{ccache:?}");
    let store = cache.store_stats();
    assert_eq!(store["puts"], 2, "a result and a manifest: {store}");
    assert!(store["hits"].as_u64().unwrap_or(0) >= 1, "{store}");
}
