//! Verify mode of C/C++ direct mode (D-02, D-03, D-04): with `SLICECACHE_VERIFY_DIRECT=true`,
//! each direct entry that a compile finds is checked against the preprocessor. The compile
//! uses the key of the preprocessor output; an entry with another result is removed and
//! counted.
//!
//! Each source includes a header: the fork writes no direct entry for a file with no include.

mod common;

use common::cpp::{
    CppSandbox, counting_compiler, direct_hits, marking_compiler, poll, preprocessor_runs,
    reference_object, sccache_count, stat, text_count, verify_sandbox,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

const SOURCE: &str = "src/v.c";
const ARGS: [&str; 5] = ["-Iinc", "-c", SOURCE, "-o", "v.o"];

/// A project with `.git`, `src/v.c` and the header `inc/v.h` that it includes.
fn verify_tree(root: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("inc")).unwrap();
    std::fs::write(root.join("inc/v.h"), "#define V_VALUE 5\n").unwrap();
    let text = "#include \"v.h\"\nint v(void) { return V_VALUE; }\n";
    std::fs::write(root.join(SOURCE), text).unwrap();
}

/// The tree of a test: its root.
fn tree(cache: &CppSandbox) -> PathBuf {
    let root = cache.path("verify");
    verify_tree(&root);
    root
}

/// The object of the compile is the object of a plain compile.
fn object_is_right(cache: &CppSandbox, root: &Path, what: &str) {
    let got = std::fs::read(root.join("v.o")).unwrap();
    let wanted = reference_object(cache, root, "cc", &ARGS[..3], "ref.o");
    assert!(
        got == wanted,
        "{what}: the object differs from a plain compile"
    );
}

/// D-02: each found entry is checked: the preprocessor runs for each compile, and both stats
/// count the checks. A check is not a direct hit.
#[test]
fn verify_mode_counts_each_hit() {
    let cache = verify_sandbox();
    let root = tree(&cache);
    let log = cache.path("cc.log");
    let compiler = counting_compiler(&cache.path("bin"), "cc", &log);
    let compiler = compiler.to_str().unwrap();
    cache.cc(&root, compiler, &ARGS);
    cache.wait_for("direct_puts", 1);

    cache.cc(&root, compiler, &ARGS);
    cache.cc(&root, compiler, &ARGS);
    let stats = cache.wait_for("verify_checks", 2);
    assert_eq!(stats["verify_mismatches"], 0, "{stats}");
    assert_eq!(
        stats["direct_hits"], 0,
        "a check is not a direct hit: {stats}"
    );
    assert_eq!(
        stats["direct_puts"], 1,
        "a right entry is not written again: {stats}"
    );
    assert_eq!(
        preprocessor_runs(&log, SOURCE),
        3,
        "each compile preprocesses"
    );
    assert_eq!(sccache_count(&cache, "direct_verify_checks"), 2);
    assert_eq!(sccache_count(&cache, "direct_verify_mismatches"), 0);
    assert_eq!(direct_hits(&cache), 0);
    object_is_right(&cache, &root, "a verified compile");

    assert_eq!(text_count(&cache, "direct verify checks"), Some(2));
    assert_eq!(text_count(&cache, "direct verify mismatches"), Some(0));
}

/// D-03: a direct entry whose result is not the result of the preprocessor output (here the
/// marking compiler adds a line to the output, and no header changed) is a mismatch: the build
/// uses the preprocessed key and is right, the entry is removed and counted, and the new entry
/// is found and verified by the next compile. The server logs the mismatch with the source,
/// both keys and the likely reason.
#[test]
fn verify_mode_catches_a_wrong_entry() {
    let mut cache = verify_sandbox();
    let log = cache.path("sccache.log");
    cache
        .env("SCCACHE_LOG", "warn")
        .env("SCCACHE_ERROR_LOG", &log);
    let root = tree(&cache);
    let marker = cache.path("marker");
    let compiler = marking_compiler(&cache.path("bin"), "cc", &marker, SOURCE);
    let compiler = compiler.to_str().unwrap();
    cache.cc(&root, compiler, &ARGS);
    cache.wait_for("direct_puts", 1);
    // The store counts the gets of direct entries too.
    let (hits, misses) = (stat(&cache, "hits"), stat(&cache, "misses"));

    std::fs::write(&marker, "").unwrap();
    cache.cc(&root, compiler, &ARGS);
    let stats = cache.wait_for("verify_mismatches", 1);
    assert_eq!(stats["verify_checks"], 1, "{stats}");
    // The direct entry is found, and the result of the preprocessed key is not there.
    assert_eq!(stats["hits"], hits + 1, "{stats}");
    assert_eq!(
        stats["misses"],
        misses + 1,
        "the preprocessed key is new: {stats}"
    );
    assert_eq!(sccache_count(&cache, "direct_verify_mismatches"), 1);
    object_is_right(&cache, &root, "the compile of the mismatch");
    // The marker changed the preprocessed text and no header: an input that the entry does
    // not model.
    let warning = || {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let line = text
            .lines()
            .find(|line| line.contains("Direct mode verify"));
        line.map(str::to_owned)
    };
    poll(
        Duration::from_secs(10),
        "no verify warning in the log",
        || warning().is_some(),
    );
    let warning = warning().unwrap();
    for part in [
        SOURCE,
        "the entry gives the result",
        "the preprocessor gives",
    ] {
        assert!(warning.contains(part), "{part:?} is not in {warning:?}");
    }
    assert!(warning.contains("no input difference found"), "{warning}");

    // The new entry of the preprocessed key, written after the removal.
    cache.wait_for("direct_puts", 2);
    cache.cc(&root, compiler, &ARGS);
    let stats = cache.wait_for("verify_checks", 2);
    assert_eq!(
        stats["verify_mismatches"], 1,
        "the new entry is right: {stats}"
    );
    // The new direct entry and the result of its key are found.
    assert_eq!(stats["hits"], hits + 3, "{stats}");
    assert_eq!(stats["misses"], misses + 1, "{stats}");
    assert_eq!(sccache_count(&cache, "direct_verify_checks"), 2);
    object_is_right(&cache, &root, "the compile after the mismatch");
    assert_eq!(text_count(&cache, "direct verify mismatches"), Some(1));
}

/// Plan check W3: verify mode without direct mode does nothing: no direct entry, no direct
/// hit and no check.
#[test]
fn verify_without_direct_mode_does_nothing() {
    let mut cache = CppSandbox::new();
    cache.env("SLICECACHE_VERIFY_DIRECT", "true");
    let root = tree(&cache);
    cache.cc(&root, "cc", &ARGS);
    cache.wait_for("puts", 1);
    cache.cc(&root, "cc", &ARGS);
    let stats = cache.wait_for("hits", 1);
    assert_eq!(stats["direct_puts"], 0, "{stats}");
    assert_eq!(stats["direct_hits"], 0, "{stats}");
    assert_eq!(stats["verify_checks"], 0, "{stats}");
    assert_eq!(direct_hits(&cache), 0);
    assert_eq!(sccache_count(&cache, "direct_verify_checks"), 0);
}
