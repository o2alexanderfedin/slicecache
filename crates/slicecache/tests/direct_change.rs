//! A source that changes while its compile runs (review CR-01). The direct key reads the source
//! before the preprocessor, and the compile reads it again after the preprocessor. When the
//! source changes in between, and later goes back to its old text, a direct entry or a result
//! of that compile must never give the object of the other text. As ccache does, the compile
//! checks its inputs again and does not store what it made from a changed input.
//!
//! An editing compiler changes the source at a known run of the compile, so no time window has
//! to fit.

mod common;

use common::cpp::{
    CppSandbox, EditAt, direct_hits, direct_sandbox, editing_compiler, poll, reference_object, stat,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

const SOURCE: &str = "src/v.c";
const ARGS: [&str; 5] = ["-Iinc", "-c", SOURCE, "-o", "v.o"];
/// The text of the source before and after the compile.
const TEXT_A: &str = "#include \"v.h\"\nint v(void) { return V_VALUE; }\n";
/// The text that the editing compiler writes during the compile.
const TEXT_B: &str = "#include \"v.h\"\nint v(void) { return V_VALUE + 1; }\n";

/// A project with `.git`, `src/v.c` (text A) and the header `inc/v.h` that it includes.
fn tree(cache: &CppSandbox) -> PathBuf {
    let root = cache.path("change");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("inc")).unwrap();
    std::fs::write(root.join("inc/v.h"), "#define V_VALUE 5\n").unwrap();
    std::fs::write(root.join(SOURCE), TEXT_A).unwrap();
    root
}

/// The count of the direct-mode rule `too_new` in `slicecache stats`.
fn too_new(cache: &CppSandbox) -> u64 {
    cache.stats()["direct_not_allowed"]["too_new"]
        .as_u64()
        .unwrap_or(0)
}

/// Compile with a source that becomes text B at the run `at`, wait until the server is done
/// with that compile (its direct entry is stored, or the entry was refused), put text A back,
/// and compile again. The second compile must give the object of text A and no direct hit.
fn edit_and_revert(at: EditAt) {
    let cache = direct_sandbox();
    let root = tree(&cache);
    let replacement = cache.path("text_b.c");
    std::fs::write(&replacement, TEXT_B).unwrap();
    let marker = cache.path("edit");
    std::fs::write(&marker, "").unwrap();
    let compiler = editing_compiler(&cache.path("bin"), "cc", &marker, SOURCE, at, &replacement);
    let compiler = compiler.to_str().unwrap();

    cache.cc(&root, compiler, &ARGS);
    assert!(!marker.exists(), "the compiler did not edit the source");
    assert_eq!(std::fs::read_to_string(root.join(SOURCE)).unwrap(), TEXT_B);
    // The direct entry of the first compile is written after its result, off the path of the
    // compile; a refused entry is counted before the compile answers.
    poll(
        Duration::from_secs(10),
        "neither a direct entry nor a too_new refusal",
        || stat(&cache, "direct_puts") >= 1 || too_new(&cache) >= 1,
    );
    assert_eq!(
        (stat(&cache, "direct_puts"), too_new(&cache)),
        (0, 1),
        "the entry of the first compile must be refused (direct_puts, too_new)"
    );

    std::fs::write(root.join(SOURCE), TEXT_A).unwrap();
    std::fs::remove_file(root.join("v.o")).unwrap();
    cache.cc(&root, compiler, &ARGS);
    object_is_text_a(&cache, &root);
    assert_eq!(
        direct_hits(&cache),
        0,
        "the entry of a compile whose source changed was used"
    );

    // The second compile stored a right entry: the third is a direct hit with the right object.
    cache.wait_for("direct_puts", 1);
    std::fs::remove_file(root.join("v.o")).unwrap();
    cache.cc(&root, compiler, &ARGS);
    assert_eq!(direct_hits(&cache), 1);
    object_is_text_a(&cache, &root);
}

/// The object of the compile is the object of a plain compile of text A.
fn object_is_text_a(cache: &CppSandbox, root: &Path) {
    let got = std::fs::read(root.join("v.o")).unwrap();
    let wanted = reference_object(cache, root, "cc", &ARGS[..3], "ref.o");
    assert!(got == wanted, "the object is not the object of text A");
}

/// CR-01, the review's case: the source changes after the direct key read it and before the
/// preprocessor runs. The entry would map the key of text A to the result of text B.
#[test]
fn a_source_changed_before_the_preprocessor_gives_no_wrong_object() {
    edit_and_revert(EditAt::Preprocessor);
}

/// CR-01, the compile step: the source changes after the preprocessor ran and before the
/// compiler reads it. The result key is that of text A, but the object is that of text B.
#[test]
fn a_source_changed_before_the_compile_gives_no_wrong_object() {
    edit_and_revert(EditAt::Compile);
}
