//! End-to-end tests through the built `slicecache-measure` binary.

use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn xorshift(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(len);
    out
}

fn hexkey(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

const KIB: usize = 1024;

/// Build the synthetic sccache-layout cache. Returns the length of the duplicated entry.
fn build_cache(root: &Path) -> usize {
    put(root, "CACHEDIR.TAG", b"Signature: 8a477f597d28d172789f06886806bc55\n");
    let mut a = vec![b'P', b'K', 3, 4];
    a.extend(xorshift(1, 300 * KIB));
    put(root, &format!("a/b/{}", hexkey(1)), &a);
    put(root, &format!("a/c/{}", hexkey(2)), &a);
    let mut c = a[..200 * KIB].to_vec();
    c.extend(xorshift(2, 100 * KIB));
    put(root, &format!("c/d/{}", hexkey(3)), &c);
    let mut e = vec![b'P', b'K', 3, 4];
    e.extend(b"the quick brown fox jumps over the lazy dog\n".repeat(300 * KIB / 44 + 1)[..300 * KIB].iter());
    put(root, &format!("e/f/{}", hexkey(4)), &e);
    let mut pre = vec![2u8, 1, 0];
    pre.extend(xorshift(3, 2 * KIB - 3));
    put(root, &format!("preprocessor/1/2/3/{}", hexkey(5)), &pre);
    a.len()
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_slicecache-measure"))
}

fn u(v: &Value, path: &[&str]) -> u64 {
    let mut cur = v;
    for k in path {
        cur = &cur[*k];
    }
    cur.as_u64().unwrap_or_else(|| panic!("no u64 at {path:?}"))
}

#[test]
fn raw_ingest_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let dup_len = build_cache(&cache);
    let store = tmp.path().join("store");
    let json = tmp.path().join("out.json");

    let out = bin()
        .args(["ingest", "--cache"])
        .arg(&cache)
        .arg("--store")
        .arg(&store)
        .arg("--json")
        .arg(&json)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ingest failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let v: Value = serde_json::from_slice(&std::fs::read(&json).unwrap()).unwrap();
    assert_eq!(u(&v, &["files", "counted"]), 5);
    assert_eq!(u(&v, &["files", "skipped"]), 1);
    assert_eq!(u(&v, &["files", "zip"]), 4);
    assert_eq!(u(&v, &["files", "passthrough"]), 1);
    assert_eq!(u(&v, &["whole_entry_dups", "count"]), 1);
    assert_eq!(u(&v, &["whole_entry_dups", "bytes"]), dup_len as u64);
    assert_eq!(u(&v, &["logical_bytes"]), u(&v, &["orig_bytes"]));
    assert!(
        u(&v, &["chunks", "unique_bytes"])
            < u(&v, &["logical_bytes"]) - u(&v, &["whole_entry_dups", "bytes"])
    );
    assert!(u(&v, &["compression", "zstd_objects"]) >= 1);
    assert_eq!(v["identities_ok"], Value::Bool(true));
    assert_eq!(
        u(&v, &["stored_payload_bytes"]) + u(&v, &["index_bytes"]),
        u(&v, &["store_apparent_bytes"])
    );
    assert!(u(&v, &["store_allocated_bytes"]) > 0);
    assert_eq!(v["mode"], "raw");
    assert_eq!(v["profile"], "4/8/32");
    assert_eq!(u(&v, &["zstd_level"]), 1);
    assert_eq!(u(&v, &["schema"]), 1);

    let packs = std::fs::read_dir(store.join("pack"))
        .unwrap()
        .flat_map(|d| std::fs::read_dir(d.unwrap().path()).unwrap())
        .count();
    assert!(packs >= 1, "no pack files in the store");
}
