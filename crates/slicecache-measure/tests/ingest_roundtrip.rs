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
    put(
        root,
        "CACHEDIR.TAG",
        b"Signature: 8a477f597d28d172789f06886806bc55\n",
    );
    let mut a = vec![b'P', b'K', 3, 4];
    a.extend(xorshift(1, 300 * KIB));
    put(root, &format!("a/b/{}", hexkey(1)), &a);
    put(root, &format!("a/c/{}", hexkey(2)), &a);
    let mut c = a[..200 * KIB].to_vec();
    c.extend(xorshift(2, 100 * KIB));
    put(root, &format!("c/d/{}", hexkey(3)), &c);
    let mut e = vec![b'P', b'K', 3, 4];
    e.extend(
        b"the quick brown fox jumps over the lazy dog\n".repeat(300 * KIB / 44 + 1)[..300 * KIB]
            .iter(),
    );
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

fn run_ingest(cache: &Path, store: &Path, json: &Path) -> std::process::Output {
    bin()
        .args(["ingest", "--cache"])
        .arg(cache)
        .arg("--store")
        .arg(store)
        .arg("--json")
        .arg(json)
        .output()
        .unwrap()
}

#[test]
fn put_body_reads_back_byte_for_byte() {
    use chunk_store::file::FileReader;
    use slicecache_measure::store::{close_store, open_new_store, put_body};

    // 1 MiB: random, a repeated text run, zeros, and more random.
    let mut body = xorshift(7, 400 * KIB);
    body.extend(b"abcdefgh".repeat(100 * KIB / 8));
    body.extend(vec![0u8; 100 * KIB]);
    body.extend(xorshift(8, 1024 * KIB - body.len()));
    assert_eq!(body.len(), 1024 * KIB);

    let tmp = tempfile::tempdir().unwrap();
    let store = open_new_store(&tmp.path().join("s"), "4/8/32".parse().unwrap(), 1).unwrap();
    let mut refs = 0;
    let root = put_body(&store, &body, |_, _| refs += 1).unwrap();
    assert!(refs > 1);
    let mut reader = FileReader::open(&store, root).unwrap();
    assert_eq!(reader.len(), body.len() as u64);
    let back = reader.read(&store, 0, body.len()).unwrap();
    assert!(back == body, "read-back differs from the body");
    close_store(store).unwrap();
}

/// (rel, len, mtime) of every file and directory under `root`, sorted.
fn listing(root: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    fn rec(dir: &Path, prefix: &str, out: &mut Vec<(String, u64, std::time::SystemTime)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let m = e.metadata().unwrap();
            let rel = format!("{prefix}/{}", e.file_name().to_string_lossy());
            out.push((rel.clone(), m.len(), m.modified().unwrap()));
            if m.is_dir() {
                rec(&e.path(), &rel, out);
            }
        }
    }
    let m = std::fs::metadata(root).unwrap();
    let mut out = vec![(String::new(), m.len(), m.modified().unwrap())];
    rec(root, "", &mut out);
    out.sort();
    out
}

fn set_mode(root: &Path, files: u32, dirs: u32) {
    use std::os::unix::fs::PermissionsExt;
    fn rec(dir: &Path, files: u32, dirs: u32) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                rec(&p, files, dirs);
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(dirs)).unwrap();
            } else {
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(files)).unwrap();
            }
        }
    }
    rec(root, files, dirs);
    std::fs::set_permissions(root, std::fs::Permissions::from_mode(dirs)).unwrap();
}

#[test]
fn read_only_cache_is_ingested_and_left_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    build_cache(&cache);
    set_mode(&cache, 0o444, 0o555);
    let before = listing(&cache);

    let out = run_ingest(
        &cache,
        &tmp.path().join("store"),
        &tmp.path().join("out.json"),
    );
    let after = listing(&cache);
    set_mode(&cache, 0o644, 0o755); // so the TempDir can be removed
    assert!(
        out.status.success(),
        "ingest failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(before, after, "the cache listing changed");
}

#[test]
fn incompressible_cache_gets_no_compression_saving() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    for i in 0..3u8 {
        let mut b = vec![b'P', b'K', 3, 4];
        b.extend(xorshift(u64::from(i) + 20, 200 * KIB));
        put(&cache, &format!("a/b/{}", hexkey(i)), &b);
    }
    let json = tmp.path().join("out.json");
    let out = run_ingest(&cache, &tmp.path().join("store"), &json);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&std::fs::read(&json).unwrap()).unwrap();
    let saving = u(&v, &["compression", "saving_bytes"]);
    let raw = u(&v, &["compression", "raw_bytes"]);
    assert!(saving * 100 <= raw, "saving {saving} of raw {raw}");
}

#[test]
fn non_empty_store_is_refused_and_no_json_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    build_cache(&cache);
    let store = tmp.path().join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("old"), b"x").unwrap();
    let json = tmp.path().join("out.json");

    let out = run_ingest(&cache, &store, &json);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("not empty"), "stderr: {err}");
    assert!(!json.exists(), "JSON must not be written");
}

#[test]
fn store_inside_the_cache_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    build_cache(&cache);
    let before = listing(&cache);
    let json = tmp.path().join("out.json");

    let out = run_ingest(&cache, &cache.join("store"), &json);
    assert!(!out.status.success());
    assert!(!json.exists());
    assert_eq!(before, listing(&cache), "the cache listing changed");
}

/// Mixed text and pseudo-random bytes: compressible, but not all of it.
fn mixed(seed: u64, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut i = 0u64;
    while out.len() < len {
        out.extend(b"fn main() { println!(\"hello sccache\"); }\n".repeat(40));
        out.extend(xorshift(seed * 1000 + i, 2 * KIB));
        i += 1;
    }
    out.truncate(len);
    out
}

const RLIB_LEN: usize = 200 * KIB;

/// Build an sccache-like cache with `encode_entry` at `level`. Returns the plain rlib length.
fn build_sccache_cache(root: &Path, level: i32) -> usize {
    use slicecache_measure::entry::encode_entry;
    put(
        root,
        "CACHEDIR.TAG",
        b"Signature: 8a477f597d28d172789f06886806bc55\n",
    );
    let rlib = mixed(1, RLIB_LEN);
    let rmeta1 = mixed(2, 50 * KIB);
    let rmeta2 = mixed(3, 50 * KIB);
    let e1 = encode_entry(
        &[
            ("libfoo-1.rlib", 0o100_640, &rlib),
            ("libfoo-1.rmeta", 0o100_640, &rmeta1),
            ("stderr", 0o100_644, b""),
        ],
        level,
    )
    .unwrap();
    let e2 = encode_entry(
        &[
            ("libfoo-1.rlib", 0o100_640, &rlib),
            ("libfoo-1.rmeta", 0o100_640, &rmeta2),
            ("stderr", 0o100_644, b""),
        ],
        level,
    )
    .unwrap();
    assert!(e1.starts_with(b"PK\x03\x04"));
    put(root, &format!("a/b/{}", hexkey(1)), &e1);
    put(root, &format!("a/c/{}", hexkey(2)), &e2);
    put(root, &format!("c/d/{}", hexkey(3)), &e1[..100]);
    let mut pre = vec![2u8, 1, 0];
    pre.extend(xorshift(3, 2 * KIB - 3));
    put(root, &format!("preprocessor/1/2/3/{}", hexkey(5)), &pre);
    RLIB_LEN
}

fn run_ingest_with(cache: &Path, store: &Path, json: &Path, extra: &[&str]) -> Value {
    let out = bin()
        .args(["ingest", "--cache"])
        .arg(cache)
        .arg("--store")
        .arg(store)
        .arg("--json")
        .arg(json)
        .args(extra)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ingest {extra:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&std::fs::read(json).unwrap()).unwrap()
}

#[test]
fn decoded_ingest_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let rlib_len = build_sccache_cache(&cache, 3);
    let v = run_ingest_with(
        &cache,
        &tmp.path().join("store"),
        &tmp.path().join("out.json"),
        &["--mode", "decoded"],
    );

    assert_eq!(v["mode"], "decoded");
    assert_eq!(u(&v, &["files", "counted"]), 4);
    assert_eq!(u(&v, &["files", "decode_failed"]), 1);
    assert_eq!(u(&v, &["files", "passthrough"]), 1);
    assert!(u(&v, &["logical_bytes"]) > u(&v, &["orig_bytes"]));
    assert_eq!(v["identities_ok"], Value::Bool(true));
    assert!(
        u(&v, &["chunks", "unique_bytes"])
            < u(&v, &["logical_bytes"]) - u(&v, &["whole_entry_dups", "bytes"])
    );
    assert_eq!(u(&v, &["members_by_kind", "rlib", "members"]), 2);
    assert_eq!(
        u(&v, &["members_by_kind", "rlib", "decoded_bytes"]),
        2 * rlib_len as u64
    );
    assert_eq!(u(&v, &["members_by_kind", "rmeta", "members"]), 2);
    assert_eq!(u(&v, &["members_by_kind", "stderr", "members"]), 2);
    assert_eq!(u(&v, &["decode_limits", "max_members"]), 4096);
    let apparent = v["store_apparent_bytes"].as_f64().unwrap();
    let orig = v["orig_bytes"].as_f64().unwrap();
    let ratio = v["ratios"]["apparent_over_orig"].as_f64().unwrap();
    assert!((ratio - apparent / orig).abs() < 1e-12);
}

#[test]
fn custom_profiles_hold_identities() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    build_sccache_cache(&cache, 3);
    for (profile, bytes) in [
        ("2/4/16", (2048u64, 4096u64, 16384u64)),
        ("16/64/256", (16384, 65536, 262_144)),
    ] {
        for mode in ["raw", "decoded"] {
            let dir = tmp
                .path()
                .join(format!("run-{}-{mode}", profile.replace('/', "_")));
            let v = run_ingest_with(
                &cache,
                &dir.join("store"),
                &dir.join("out.json"),
                &["--mode", mode, "--profile", profile],
            );
            assert_eq!(v["identities_ok"], Value::Bool(true), "{profile} {mode}");
            assert_eq!(v["profile"], profile);
            assert_eq!(v["mode"], mode);
            assert_eq!(u(&v, &["profile_bytes", "min"]), bytes.0);
            assert_eq!(u(&v, &["profile_bytes", "avg"]), bytes.1);
            assert_eq!(u(&v, &["profile_bytes", "max"]), bytes.2);
        }
    }
}

#[test]
fn zstd_level_recorded() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    build_sccache_cache(&cache, 3);
    for mode in ["raw", "decoded"] {
        let dir = tmp.path().join(mode);
        let v = run_ingest_with(
            &cache,
            &dir.join("store"),
            &dir.join("out.json"),
            &["--mode", mode, "--zstd-level", "3"],
        );
        assert_eq!(u(&v, &["zstd_level"]), 3);
        assert_eq!(v["identities_ok"], Value::Bool(true));
    }
}

#[test]
fn read_back_decoded_body() {
    use chunk_store::file::FileReader;
    use slicecache_measure::entry::{Limits, decode_entry, encode_entry};
    use slicecache_measure::store::{close_store, open_new_store, put_body};

    let rlib = mixed(9, 300 * KIB);
    let entry = encode_entry(
        &[
            ("libbar.rlib", 0o100_640, &rlib),
            ("stderr", 0o100_644, b""),
        ],
        3,
    )
    .unwrap();
    let body = decode_entry(&entry, &Limits::default()).unwrap().body;
    let tmp = tempfile::tempdir().unwrap();
    let store = open_new_store(&tmp.path().join("s"), "16/64/256".parse().unwrap(), 1).unwrap();
    let root = put_body(&store, &body, |_, _| {}).unwrap();
    let mut reader = FileReader::open(&store, root).unwrap();
    assert_eq!(reader.len(), body.len() as u64);
    let back = reader.read(&store, 0, body.len()).unwrap();
    assert!(back == body, "read-back differs from the decoded body");
    close_store(store).unwrap();
}

#[test]
fn canonical_duplicates_ignore_member_order() {
    use slicecache_measure::entry::encode_entry;
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let rlib = mixed(4, 80 * KIB);
    let meta = mixed(5, 20 * KIB);
    let e1 = encode_entry(
        &[("l.rlib", 0o100_640, &rlib), ("l.rmeta", 0o100_640, &meta)],
        3,
    )
    .unwrap();
    let e2 = encode_entry(
        &[("l.rmeta", 0o100_640, &meta), ("l.rlib", 0o100_640, &rlib)],
        3,
    )
    .unwrap();
    assert_ne!(e1, e2);
    put(&cache, &format!("a/b/{}", hexkey(1)), &e1);
    put(&cache, &format!("a/c/{}", hexkey(2)), &e2);
    let v = run_ingest_with(
        &cache,
        &tmp.path().join("store"),
        &tmp.path().join("out.json"),
        &[],
    );
    assert_eq!(u(&v, &["whole_entry_dups", "count"]), 0);
    assert_eq!(u(&v, &["whole_entry_dups_canonical", "count"]), 1);
    assert_eq!(
        u(&v, &["whole_entry_dups_canonical", "bytes"]),
        e1.len().min(e2.len()) as u64
    );
    assert!(
        v["members_by_kind"].is_null(),
        "raw mode has no per-kind totals"
    );
}

#[test]
fn reencode_check_counts_members() {
    let tmp = tempfile::tempdir().unwrap();
    for (level, all_identical) in [(3, true), (19, false)] {
        let cache = tmp.path().join(format!("cache{level}"));
        build_sccache_cache(&cache, level);
        let dir = tmp.path().join(format!("run{level}"));
        let v = run_ingest_with(
            &cache,
            &dir.join("store"),
            &dir.join("out.json"),
            &["--mode", "decoded", "--check-reencode"],
        );
        assert_eq!(u(&v, &["reencode", "level"]), 3);
        let checked = u(&v, &["reencode", "checked_members"]);
        let same = u(&v, &["reencode", "identical_members"]);
        assert!(checked > 0);
        if all_identical {
            assert_eq!(same, checked, "level 3 must re-encode byte-exact");
        } else {
            assert!(
                same < checked,
                "level 19 frames must differ: {same}/{checked}"
            );
        }
    }
    let cache = tmp.path().join("cache3");
    let dir = tmp.path().join("off");
    let v = run_ingest_with(
        &cache,
        &dir.join("store"),
        &dir.join("out.json"),
        &["--mode", "decoded"],
    );
    assert!(v["reencode"].is_null());
}
