//! End-to-end test of `slicecache-measure baseline` through the built binary.

use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn baseline(state: &Path, dir: &Path) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_slicecache-measure"))
        .arg("baseline")
        .arg("--state")
        .arg(state)
        .arg(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn zstd1(bytes: &[u8]) -> u64 {
    zstd::bulk::compress(bytes, 1).unwrap().len() as u64
}

/// Bytes that compress, and differ by the seed.
fn object(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| (i % 61) as u8 ^ seed.wrapping_mul(7))
        .collect()
}

#[test]
fn whole_file_duplicates_count_once_over_runs() {
    let work = tempfile::tempdir().unwrap();
    let state = work.path().join("state.json");
    let first = work.path().join("first");
    let second = work.path().join("second");
    let same = object(1, 5000);
    let before = object(2, 7000);
    let after = object(3, 7001);
    put(&first, "CMakeFiles/a.dir/same.c.o", &same);
    put(&first, "CMakeFiles/b.dir/changed.cpp.o", &before);
    put(&first, "notes.txt", b"not an object file");
    put(&second, "CMakeFiles/a.dir/same.c.o", &same);
    put(&second, "CMakeFiles/b.dir/changed.cpp.o", &after);
    put(&second, "libx.a", &object(4, 3000));

    // A missing state file starts empty.
    assert!(!state.exists());
    let r1 = baseline(&state, &first);
    assert_eq!(r1["files"], 2);
    assert_eq!(r1["distinct"], 2);
    assert_eq!(r1["run_new"], 2);

    let r2 = baseline(&state, &second);
    let sizes = (same.len() + before.len() + after.len()) as u64;
    let packed = zstd1(&same) + zstd1(&before) + zstd1(&after);
    assert_eq!(r2["files"], 4);
    assert_eq!(r2["distinct"], 3);
    assert_eq!(r2["raw_bytes"], sizes);
    assert_eq!(r2["zstd_bytes"], packed);
    assert_eq!(r2["run_files"], 2);
    assert_eq!(r2["run_new"], 1);
    assert_eq!(r2["run_zstd_bytes"], zstd1(&after));
    assert!(packed < sizes, "the test objects must compress");

    // The same folder again adds no content.
    let r3 = baseline(&state, &second);
    assert_eq!(r3["distinct"], 3);
    assert_eq!(r3["raw_bytes"], sizes);
    assert_eq!(r3["zstd_bytes"], packed);
    assert_eq!(r3["run_new"], 0);
    assert_eq!(r3["run_zstd_bytes"], 0);
}

#[test]
fn a_state_file_in_the_build_folder_is_refused() {
    let work = tempfile::tempdir().unwrap();
    put(work.path(), "x.o", b"object");
    let out = Command::new(env!("CARGO_BIN_EXE_slicecache-measure"))
        .arg("baseline")
        .arg("--state")
        .arg(work.path().join("state.json"))
        .arg(work.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!work.path().join("state.json").exists());
}
