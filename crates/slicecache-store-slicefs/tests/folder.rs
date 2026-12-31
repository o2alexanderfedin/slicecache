//! The rules for a new folder, a foreign folder and a folder of another version.

mod common;

use common::Sandbox;
use slicecache_store_slicefs::StoreFolder;
use std::collections::BTreeMap;
use std::fs::DirBuilder;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;

/// A private folder with one file.
fn folder_with(path: &Path, name: &str, text: &str) {
    DirBuilder::new().mode(0o700).create(path).unwrap();
    std::fs::write(path.join(name), text).unwrap();
}

/// The mode and the content of the folder and of each file in it.
fn snapshot(folder: &Path) -> BTreeMap<String, (u32, Vec<u8>)> {
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode();
    let mut all = BTreeMap::from([(".".to_string(), (mode(folder), Vec::new()))]);
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        all.insert(name, (mode(&path), std::fs::read(&path).unwrap()));
    }
    all
}

/// Open a folder that must be refused and not changed. Returns the text of the refusal.
fn refusal(folder: &Path) -> String {
    let before = snapshot(folder);
    let refused = StoreFolder::open(folder).err();
    let text = refused.expect("the folder must be refused").to_string();
    assert_eq!(snapshot(folder), before);
    assert!(text.contains(folder.to_str().unwrap()), "{text}");
    assert!(text.contains("was not changed"), "{text}");
    text
}

#[test]
fn a_new_folder_gets_a_header() {
    let sandbox = Sandbox::new();
    for _ in 0..2 {
        let folder = StoreFolder::open(&sandbox.store()).unwrap();
        let header = folder.header();
        assert_eq!(header.format, 1);
        assert_eq!(header.hash, "blake3-256");
        assert_eq!(header.zstd_level, 1);
        let text = std::fs::read_to_string(sandbox.store().join("store.json")).unwrap();
        assert_eq!(
            text,
            "{\"format\":1,\"hash\":\"blake3-256\",\"zstd_level\":1}\n"
        );
    }
}

#[test]
fn a_folder_is_in_use_while_it_is_open() {
    let sandbox = Sandbox::new();
    assert!(!StoreFolder::in_use(&sandbox.store()), "no folder yet");
    let folder = StoreFolder::open(&sandbox.store()).unwrap();
    assert!(StoreFolder::in_use(&sandbox.store()));
    assert!(
        StoreFolder::in_use(&sandbox.store()),
        "the check keeps no lock"
    );
    drop(folder);
    assert!(!StoreFolder::in_use(&sandbox.store()));
    // The check gave the lock back.
    drop(StoreFolder::open(&sandbox.store()).unwrap());
}

#[test]
fn another_format_is_refused_and_the_folder_is_not_changed() {
    // The second one has a field that this build does not know.
    for rest in [
        r#""hash":"blake3-256","zstd_level":1"#,
        r#""hash":"x","more":[]"#,
    ] {
        let sandbox = Sandbox::new();
        let header = format!("{{\"format\":2,{rest}}}");
        folder_with(&sandbox.store(), "store.json", &header);
        let text = refusal(&sandbox.store());
        assert!(text.contains("format 2"), "{text}");
        assert!(text.contains("format 1"), "{text}");
    }
}

#[test]
fn an_unknown_hash_is_refused() {
    let sandbox = Sandbox::new();
    let header = r#"{"format":1,"hash":"md5","zstd_level":1}"#;
    folder_with(&sandbox.store(), "store.json", header);
    assert!(refusal(&sandbox.store()).contains("md5"));
}

#[test]
fn a_header_that_does_not_parse_is_refused_and_not_changed() {
    for header in [
        "",
        "not json",
        r#"{"hash":"blake3-256","zstd_level":1}"#,
        r#"{"format":1,"hash":"blake3-256"}"#,
        r#"{"format":1,"hash":"blake3-256","zstd_level":1,"more":1}"#,
        r#"{"format":1,"hash":"blake3-256","zstd_level":0}"#,
        r#"{"format":1,"hash":"blake3-256","zstd_level":23}"#,
    ] {
        let sandbox = Sandbox::new();
        folder_with(&sandbox.store(), "store.json", header);
        refusal(&sandbox.store());
    }
}

#[test]
fn a_foreign_folder_is_refused_and_not_changed() {
    let sandbox = Sandbox::new();
    folder_with(&sandbox.store(), "notes.txt", "my notes");
    refusal(&sandbox.store());
}

#[test]
fn a_folder_left_by_a_crash_before_the_header_is_new() {
    let sandbox = Sandbox::new();
    folder_with(&sandbox.store(), "daemon.lock", "");
    std::fs::write(sandbox.store().join("store.json.tmp"), "{\"for").unwrap();
    let folder = StoreFolder::open(&sandbox.store()).unwrap();
    assert_eq!(folder.header().format, 1);
    assert!(sandbox.store().join("store.json").exists());
}
