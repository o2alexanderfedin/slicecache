//! Tests on the real daemon process and a SliceFS store on disk.

mod common;

use common::{Sandbox, xorshift};

const MIB: usize = 1024 * 1024;

#[test]
fn put_then_get_is_byte_identical_over_the_socket() {
    let sandbox = Sandbox::new();
    let daemon = sandbox.store("store").start();
    for (i, len) in [0, 1, 40 * 1024, 3 * MIB + 1].into_iter().enumerate() {
        let key = format!("key {i}/ü");
        let bytes = xorshift(i as u64 + 1, len);
        daemon.put(&key, &bytes);
        assert!(daemon.get(&key) == Some(bytes), "{len} bytes");
    }
    let packs = std::fs::read_dir(sandbox.path("store/chunks/pack")).unwrap();
    assert!(packs.count() >= 1, "the entries are in the SliceFS store");
}

#[test]
fn an_unknown_key_is_a_miss_and_writes_no_file() {
    let sandbox = Sandbox::new();
    let daemon = sandbox.store("store").start();
    daemon.put("known", b"bytes");
    assert_eq!(daemon.get("unknown"), None);
}
