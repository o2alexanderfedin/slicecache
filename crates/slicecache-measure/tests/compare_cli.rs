//! End-to-end test of `slicecache-measure compare` through the built binary.

use serde_json::Value;
use slicecache_measure::entry::encode_entry;
use std::path::Path;
use std::process::Command;

const MODE: u32 = 0o100_640;

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn key(n: u8) -> String {
    let h = format!("{n:02x}").repeat(32);
    format!("{}/{}/{h}", &h[..1], &h[1..2])
}

#[test]
fn compare_end_to_end() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for root in [a.path(), b.path()] {
        put(
            root,
            "CACHEDIR.TAG",
            b"Signature: 8a477f597d28d172789f06886806bc55\n",
        );
    }

    let same = encode_entry(&[("x.rlib", MODE, b"rlib bytes"), ("stderr", MODE, b"")], 3).unwrap();
    put(a.path(), &key(1), &same);
    put(b.path(), &key(1), &same);

    let (x, y): (&[u8], &[u8]) = (b"first member", b"second member");
    put(
        a.path(),
        &key(2),
        &encode_entry(&[("m1", MODE, x), ("m2", MODE, y)], 3).unwrap(),
    );
    put(
        b.path(),
        &key(2),
        &encode_entry(&[("m2", MODE, y), ("m1", MODE, x)], 3).unwrap(),
    );

    put(
        a.path(),
        &key(3),
        &encode_entry(&[("keep", MODE, b"same"), ("changed", MODE, b"before")], 3).unwrap(),
    );
    put(
        b.path(),
        &key(3),
        &encode_entry(&[("keep", MODE, b"same"), ("changed", MODE, b"after")], 3).unwrap(),
    );

    put(a.path(), &key(4), &same);
    put(b.path(), &key(5), &same);

    put(a.path(), "preprocessor/1/2/3/pre", b"\x02\x01\x00 one");
    put(b.path(), "preprocessor/1/2/3/pre", b"\x02\x01\x00 two");

    let json_path = out.path().join("compare.json");
    let status = Command::new(env!("CARGO_BIN_EXE_slicecache-measure"))
        .args(["compare", "--a"])
        .arg(a.path())
        .arg("--b")
        .arg(b.path())
        .arg("--json")
        .arg(&json_path)
        .status()
        .unwrap();
    assert!(status.success());

    let v: Value = serde_json::from_slice(&std::fs::read(&json_path).unwrap()).unwrap();
    assert_eq!(v["schema"], 1);
    assert_eq!(v["keys"]["a"], 5);
    assert_eq!(v["keys"]["b"], 5);
    assert_eq!(v["keys"]["common"], 4);
    assert_eq!(v["keys"]["only_a"], 1);
    assert_eq!(v["keys"]["only_b"], 1);
    assert_eq!(v["only_a_keys"][0], key(4));
    assert_eq!(v["only_b_keys"][0], key(5));
    assert_eq!(v["identical"], 1);
    assert_eq!(v["differ"], 3);
    assert_eq!(v["verdicts"]["order_only"], 1);
    assert_eq!(v["verdicts"]["member_bytes_differ"], 1);
    assert_eq!(v["verdicts"]["non_zip_differ"], 1);
    assert_eq!(v["summary_verdict"], "keys_differ");

    let entries = v["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    let changed = entries
        .iter()
        .find(|e| e["verdict"] == "member_bytes_differ")
        .unwrap();
    assert_eq!(changed["key"], key(3));
    assert_eq!(changed["differing_members"][0]["name"], "changed");
    assert_eq!(changed["differing_members"][0]["decoded_equal"], false);
    assert_eq!(changed["differing_members"].as_array().unwrap().len(), 1);
}
