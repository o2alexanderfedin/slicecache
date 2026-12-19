//! Lost and damaged files below a real daemon.

mod common;

use common::{Sandbox, xorshift};
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

const MIB: usize = 1024 * 1024;

#[test]
fn a_lost_pack_is_a_miss_and_a_new_put_stores_the_entry_again() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let bytes = xorshift(1, 3 * MIB);
    let daemon = store.start();
    daemon.put("key", &bytes);
    daemon.terminate();
    for pack in packs(&sandbox) {
        std::fs::remove_file(pack).unwrap();
    }
    let daemon = store.start();
    assert_eq!(daemon.get("key"), None);
    daemon.put("key", &bytes);
    assert!(daemon.get("key") == Some(bytes));
}

#[test]
fn a_changed_byte_is_a_miss_and_never_wrong_bytes() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let other = xorshift(2, MIB);
    let daemon = store.start();
    daemon.put("key", &xorshift(1, 3 * MIB));
    daemon.put("other", &other); // in a pack of its own, because the first put has ended
    daemon.terminate();

    let size = |pack: &PathBuf| std::fs::metadata(pack).unwrap().len();
    let largest = packs(&sandbox).into_iter().max_by_key(size).unwrap();
    let file = File::options().read(true).write(true).open(largest);
    let file = file.unwrap();
    let mut byte = [0];
    file.read_exact_at(&mut byte, 1000).unwrap();
    file.write_all_at(&[byte[0] ^ 1], 1000).unwrap();

    let daemon = store.start();
    assert_eq!(daemon.get("key"), None);
    assert_eq!(daemon.get("key"), None);
    assert!(daemon.get("other") == Some(other));
}

#[test]
fn a_damaged_index_file_stops_the_daemon_and_names_the_file() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    store.start().terminate();
    let index = sandbox.path("store/index.redb");
    std::fs::write(&index, xorshift(1, 100_000)).unwrap();
    let out = store.try_start().err().expect("the daemon must refuse");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains(index.to_str().unwrap()), "{stderr}");
    assert!(stderr.contains("delete the store folder"), "{stderr}");
}

fn packs(sandbox: &Sandbox) -> Vec<PathBuf> {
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
