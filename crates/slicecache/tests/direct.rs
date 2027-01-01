//! Direct mode of C/C++ through the linked `sccache` and the slicecache store: a hit skips the
//! preprocessor.
//!
//! Each source that a test expects a direct entry for includes a header: the fork writes no
//! direct entry for a file with no include. Verify mode stays off here: with it on, each compile
//! runs the preprocessor.

mod common;

use common::cpp::{
    CppSandbox, counting_compiler, direct_hits, direct_sandbox, preprocessor_runs, reference_object,
};
use std::path::{Path, PathBuf};

const SOURCE: &str = "src/tracer_a.c";
const ARGS: [&str; 5] = ["-Iinc", "-c", SOURCE, "-o", "tracer_a.o"];

/// A project with `.git`, `src/tracer_a.c` and the header `inc/a.h` that it includes.
fn tracer_tree(root: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("inc")).unwrap();
    std::fs::write(root.join("inc/a.h"), "#define A_VALUE 7\n").unwrap();
    let text = "#include \"a.h\"\nint tracer_a(void) { return A_VALUE; }\n";
    std::fs::write(root.join(SOURCE), text).unwrap();
}

/// The tree and the counting compiler of a test: (root, compiler, log).
fn setup(cache: &CppSandbox) -> (PathBuf, String, PathBuf) {
    let root = cache.path("tracer");
    tracer_tree(&root);
    let log = cache.path("cc.log");
    let compiler = counting_compiler(&cache.path("bin"), "cc", &log);
    (root, compiler.to_str().unwrap().to_owned(), log)
}

#[test]
fn a_second_compile_is_a_direct_hit_with_no_preprocessor_run() {
    let cache = direct_sandbox();
    let (root, compiler, log) = setup(&cache);
    cache.cc(&root, &compiler, &ARGS);
    assert_eq!(preprocessor_runs(&log, SOURCE), 1, "compile 1 preprocesses");
    // The direct entry is written after its result, off the path of the compile.
    cache.wait_for("direct_puts", 1);
    std::fs::remove_file(root.join("tracer_a.o")).unwrap();

    cache.cc(&root, &compiler, &ARGS);
    assert_eq!(direct_hits(&cache), 1);
    assert_eq!(
        preprocessor_runs(&log, SOURCE),
        1,
        "compile 2 must not preprocess"
    );
    let got = std::fs::read(root.join("tracer_a.o")).unwrap();
    let wanted = reference_object(&cache, &root, "cc", &ARGS[..3], "ref.o");
    assert!(
        got == wanted,
        "the object of the direct hit differs from a plain compile"
    );
}

/// With no direct setting (an empty variable is not set) and no config line, the server uses
/// direct mode: the second compile is a direct hit with no preprocessor run.
#[test]
fn direct_mode_is_on_by_default() {
    let mut cache = CppSandbox::new();
    cache.env("SLICECACHE_DIRECT_MODE", "");
    let (root, compiler, log) = setup(&cache);
    cache.cc(&root, &compiler, &ARGS);
    assert_eq!(preprocessor_runs(&log, SOURCE), 1, "compile 1 preprocesses");
    // The direct entry is written after its result, off the path of the compile.
    cache.wait_at_least("direct_puts", 1);
    std::fs::remove_file(root.join("tracer_a.o")).unwrap();

    cache.cc(&root, &compiler, &ARGS);
    assert_eq!(direct_hits(&cache), 1);
    assert_eq!(
        preprocessor_runs(&log, SOURCE),
        1,
        "compile 2 must not preprocess"
    );
}

/// `SLICECACHE_DIRECT_MODE=false` turns off direct mode, which is on by default: no direct
/// entry is written and a hit runs the preprocessor. The test sets the value itself, so it does
/// not depend on the pin of `CppSandbox::command`.
#[test]
fn with_direct_mode_off_no_direct_entry_is_written() {
    let mut cache = CppSandbox::new();
    cache.env("SLICECACHE_DIRECT_MODE", "false");
    let (root, compiler, log) = setup(&cache);
    cache.cc(&root, &compiler, &ARGS);
    cache.wait_for("puts", 1);
    cache.cc(&root, &compiler, &ARGS);
    let stats = cache.wait_for("hits", 1);
    assert_eq!(stats["direct_puts"], 0, "{stats}");
    assert_eq!(direct_hits(&cache), 0);
    // A normal hit: the preprocessor runs again.
    assert_eq!(preprocessor_runs(&log, SOURCE), 2);
}
