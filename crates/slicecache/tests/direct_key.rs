//! What the direct key holds: a change of an input that the source text and the arguments do not
//! show (a variable of the environment, the working folder) is a direct miss, and the object is
//! the one of a compile without the cache.
//!
//! Each test first makes a direct hit (the positive control), then changes the input, compiles
//! again and checks that the direct-hit count did not grow and that the object is right. The
//! direct mode is on (see [`direct_sandbox`]) and the verify mode is off. Each source includes
//! a header, because the fork writes no direct entry for a file with no include.

mod common;

use common::cpp::{CppSandbox, direct_hits, direct_sandbox, prefix_maps, reference_object};
use std::path::Path;

/// A project at `root` with `.git`, `src/k.c` that includes `inc/k.h` and returns `body`.
fn tree(root: &Path, body: &str) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("inc")).unwrap();
    std::fs::write(root.join("inc/k.h"), "#define K 5\n").unwrap();
    let text = format!("#include \"k.h\"\nint k(void) {{ return {body}; }}\n");
    std::fs::write(root.join("src/k.c"), text).unwrap();
}

const ARGS: [&str; 5] = ["-Iinc", "-c", "src/k.c", "-o", "k.o"];

/// Compile [`ARGS`] in `root` twice; the second compile must be a direct hit. This shows that a
/// miss later in the test comes from the changed input and not from a direct mode that is off.
fn positive_control(cache: &CppSandbox, root: &Path) {
    cache.cc(root, "cc", &ARGS);
    cache.wait_for("direct_puts", 1);
    cache.cc(root, "cc", &ARGS);
    assert_eq!(direct_hits(cache), 1, "the second compile is a direct hit");
}

/// After a change of the variable `name` to `value`: no direct hit, and the object equals a
/// plain compile with `value`.
fn changed_variable_is_a_direct_miss(cache: &mut CppSandbox, root: &Path, name: &str, value: &str) {
    cache.env(name, value);
    cache.cc(root, "cc", &ARGS);
    assert_eq!(
        direct_hits(cache),
        1,
        "{name}={value} must not be a direct hit"
    );
    let got = std::fs::read(root.join("k.o")).unwrap();
    let wanted = reference_object(cache, root, "cc", &ARGS[..3], "ref.o");
    assert!(
        got == wanted,
        "the object with {name}={value} differs from a plain compile"
    );
}

/// `MACOSX_DEPLOYMENT_TARGET` changes the object but not the preprocessed text (research
/// experiment E4), so only the key can tell the two compiles apart.
#[cfg(target_os = "macos")]
#[test]
fn a_deployment_target_change_is_a_direct_miss() {
    let mut cache = direct_sandbox();
    cache.env("MACOSX_DEPLOYMENT_TARGET", "11.0");
    let root = cache.path("target");
    tree(&root, "K");
    positive_control(&cache, &root);
    changed_variable_is_a_direct_miss(&mut cache, &root, "MACOSX_DEPLOYMENT_TARGET", "14.0");
}

/// `CCC_OVERRIDE_OPTIONS` adds arguments in Clang, here a macro that the source returns.
#[test]
fn a_compiler_override_change_is_a_direct_miss() {
    let mut cache = direct_sandbox();
    let version = cache
        .command("cc", &cache.path(""))
        .arg("--version")
        .output();
    let version = String::from_utf8_lossy(&version.unwrap().stdout).into_owned();
    if !version.contains("clang") {
        eprintln!("skipped: cc is not Clang, and only Clang reads CCC_OVERRIDE_OPTIONS");
        return;
    }
    cache.env("CCC_OVERRIDE_OPTIONS", "+-DOVR=1");
    let root = cache.path("override");
    tree(&root, "K + OVR");
    positive_control(&cache, &root);
    changed_variable_is_a_direct_miss(&mut cache, &root, "CCC_OVERRIDE_OPTIONS", "+-DOVR=2");
}

/// One tree, two working folders `a` and `b`, the same source and the same arguments: `-I.`
/// finds `a/inc.h` from `a` and `b/inc.h` from `b`. Compile `source` (as `spell` writes it for a
/// tree root) twice in `a` (the second is a direct hit), then in `b`: `b` must not get the object
/// of `a`. With `outside`, `a` and `b` are build folders next to the tree, not in it.
fn two_cwds(cache: &CppSandbox, outside: bool, spell: impl Fn(&Path) -> String) {
    let root = cache.path("cwds");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("common")).unwrap();
    let (a, b) = if outside {
        (cache.path("build-a"), cache.path("build-b"))
    } else {
        (root.join("a"), root.join("b"))
    };
    for (folder, value) in [(&a, 1), (&b, 2)] {
        std::fs::create_dir_all(folder).unwrap();
        let header = format!("#define INC_VALUE {value}\n");
        std::fs::write(folder.join("inc.h"), header).unwrap();
    }
    let text = "#include \"inc.h\"\nint x(void) { return INC_VALUE; }\n";
    std::fs::write(root.join("common/x.c"), text).unwrap();
    let source = spell(&root);
    let args = ["-I.", "-c", &source, "-o", "x.o"];

    cache.cc(&a, "cc", &args);
    cache.wait_for("direct_puts", 1);
    cache.cc(&a, "cc", &args);
    assert_eq!(
        direct_hits(cache),
        1,
        "the second compile in a is a direct hit"
    );

    cache.cc(&b, "cc", &args);
    assert_eq!(
        direct_hits(cache),
        1,
        "a compile in b must not be a direct hit"
    );
    let got = std::fs::read(b.join("x.o")).unwrap();
    // A plain compile in b, with the path maps of the project root (not of b).
    let mut plain = cache.command("cc", &b);
    plain
        .args(&args[..3])
        .args(prefix_maps(&root))
        .args(["-o", "ref.o"]);
    let done = plain.output().unwrap();
    let stderr = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{stderr}");
    let wanted = std::fs::read(b.join("ref.o")).unwrap();
    assert!(
        got == wanted,
        "the object in b differs from a plain compile in b"
    );
}

/// D-21, with an absolute source path: it is the same text in both folders, so only the
/// working folder tells the two compiles apart.
#[test]
fn relative_include_from_two_cwds_is_not_a_wrong_hit() {
    let cache = direct_sandbox();
    two_cwds(&cache, false, |root| {
        root.join("common/x.c").to_str().unwrap().to_owned()
    });
}

/// D-21 with two build folders next to the tree. Each is a basedir of its own compile (the
/// working folder outside the project root), so the basedirs take it out of the key.
#[test]
fn two_build_folders_outside_the_tree_are_not_a_wrong_hit() {
    let cache = direct_sandbox();
    two_cwds(&cache, true, |root| {
        root.join("common/x.c").to_str().unwrap().to_owned()
    });
}

/// D-21 as a build folder writes it: the source is above the working folder
/// (`../common/x.c`). The fork must find the files that such a path names, so that the
/// first folder gets a direct entry at all.
#[test]
fn a_source_above_the_working_folder_from_two_cwds() {
    let cache = direct_sandbox();
    two_cwds(&cache, false, |_| "../common/x.c".to_owned());
}
