//! Direct mode in a second folder: a copy of the project at a path of another length. With
//! direct mode on, the preprocessed text keeps its line markers and gets the include lines of
//! `-dI`, which the fork takes out of the text and keeps in the result key. What the key keeps
//! of them must not hold the folder: the result key of a compile must be the same in each copy
//! of the project (as with direct mode off), and the verify check must agree with a right entry.
//!
//! The sources are named by absolute paths, as CMake names them: a relative path puts no folder
//! in the line markers. Each test also compiles in a control folder whose path has the length
//! of the first one. Each source includes a header, because the fork writes no direct entry for
//! a file with no include.

mod common;

use common::cpp::{
    CppSandbox, copy_tree, direct_sandbox, plain_object, project, refused, sccache_count, stat,
    verify_sandbox,
};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The three copies of a test: the first, the control (a path of the same length) and the
/// second folder (a longer path).
fn folders(cache: &CppSandbox) -> [PathBuf; 3] {
    let folders = ["f/one", "f/two", "f/second-copy"].map(|name| cache.path(name));
    assert_eq!(
        folders[0].as_os_str().len(),
        folders[1].as_os_str().len(),
        "the control folder has a path of the same length"
    );
    folders
}

/// A project as the tiny project of the smoke: a source that includes a system header and a
/// header of the project.
fn project_with_system_header(root: &Path) {
    let source = "#include <string.h>\n#include \"v.h\"\n\
                  int v(void) { return (int)strlen(\"ab\") + V_VALUE; }\n";
    project(
        root,
        &[("inc/v.h", "#define V_VALUE 5\n"), ("src/v.c", source)],
    );
}

/// The compile of `root/src/v.c` as CMake writes it: absolute paths.
fn args(root: &Path) -> Vec<String> {
    let path = |name: &str| root.join(name).to_str().unwrap().to_owned();
    vec![
        format!("-I{}", path("inc")),
        "-c".to_owned(),
        path("src/v.c"),
        "-o".to_owned(),
        "v.o".to_owned(),
    ]
}

/// Compile `args` in `root` and check that the object is the one of a plain compile.
fn compile(cache: &CppSandbox, root: &Path, args: &[String]) {
    compile_with(cache, root, "cc", args);
}

/// [`compile`] with `compiler`.
fn compile_with(cache: &CppSandbox, root: &Path, compiler: &str, args: &[String]) {
    cache.cc(root, compiler, args);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let got = std::fs::read(root.join(args[args.len() - 1])).unwrap();
    let wanted = plain_object(cache, root, root, compiler, &args);
    assert!(
        got == wanted,
        "{root:?}: the object differs from a plain compile"
    );
}

/// Give `root/name` a time of change one hour from now: the fork refuses the direct entry of a
/// compile that reads it (`too_new`).
fn from_the_future(root: &Path, name: &str) {
    let file = File::options().write(true).open(root.join(name)).unwrap();
    let later = SystemTime::now() + Duration::from_secs(3600);
    file.set_modified(later).unwrap();
}

/// The cache hits of the sccache server (direct and by the preprocessed key).
fn cache_hits(cache: &CppSandbox) -> u64 {
    sccache_count(cache, "cache_hits")
}

/// Smoke-16, tiny: the entry of the first folder is checked in the control folder and in the
/// second folder. The preprocessor gives the key of the entry in both, so no mismatch, and
/// each check is a cache hit.
#[test]
fn a_verified_entry_is_right_in_a_folder_with_a_longer_path() {
    let cache = verify_sandbox();
    let [one, control, second] = folders(&cache);
    project_with_system_header(&one);
    copy_tree(&one, &control);
    copy_tree(&one, &second);

    compile(&cache, &one, &args(&one));
    cache.wait_for("direct_puts", 1);

    compile(&cache, &control, &args(&control));
    let stats = cache.wait_for("verify_checks", 1);
    assert_eq!(stats["verify_mismatches"], 0, "the control folder: {stats}");
    assert_eq!(cache_hits(&cache), 1, "the control folder is a hit");

    compile(&cache, &second, &args(&second));
    let stats = cache.wait_for("verify_checks", 2);
    assert_eq!(
        stats["verify_mismatches"], 0,
        "the second folder: the preprocessed key must not hold the folder: {stats}"
    );
    assert_eq!(cache_hits(&cache), 2, "the second folder is a hit");
}

/// A compile with no direct entry (verify off): a header with a time in the future refuses the
/// entry in each folder (`too_new`), so each folder looks up the key of its preprocessed text.
/// The second folder must find the result of the first, as with direct mode off.
#[test]
fn a_result_with_no_direct_entry_is_a_hit_in_a_folder_with_a_longer_path() {
    let cache = direct_sandbox();
    let [one, control, second] = folders(&cache);
    project_with_system_header(&one);
    copy_tree(&one, &control);
    copy_tree(&one, &second);
    for root in [&one, &control, &second] {
        from_the_future(root, "inc/v.h");
    }

    compile(&cache, &one, &args(&one));
    cache.wait_for("puts", 1);
    assert_eq!(refused(&cache, "too_new"), 1, "{}", cache.show_stats());

    compile(&cache, &control, &args(&control));
    assert_eq!(cache_hits(&cache), 1, "the control folder is a hit");

    compile(&cache, &second, &args(&second));
    assert_eq!(
        cache_hits(&cache),
        1 + 1,
        "the second folder must find the result of the first folder"
    );
    assert_eq!(stat(&cache, "direct_puts"), 0, "{}", cache.show_stats());
}

/// A unity source as CMake writes it (`CMAKE_UNITY_BUILD`): it includes the sources of the
/// project by absolute paths, so the include lines of `-dI` hold the folder. The key must not:
/// each other folder finds the result of the first. The control folder shows that the key does
/// not hold the names in the lines, and the second folder that it does not hold their length.
#[test]
fn a_unity_source_is_a_hit_in_a_folder_with_a_longer_path() {
    let cache = verify_sandbox();
    let [one, control, second] = folders(&cache);
    let unity = |root: &Path| {
        let source = |name: &str| root.join(name).to_str().unwrap().to_owned();
        let text = format!(
            "#include \"{}\"\n#include \"{}\"\n",
            source("src/a.c"),
            source("src/b.c")
        );
        std::fs::create_dir_all(root.join("build")).unwrap();
        std::fs::write(root.join("build/unity.c"), text).unwrap();
    };
    for root in [&one, &control, &second] {
        project(
            root,
            &[
                ("src/a.c", "int a(void) { return 1; }\n"),
                ("src/b.c", "int b(void) { return 2; }\n"),
            ],
        );
        unity(root);
    }
    let args = |root: &Path| {
        let path = root.join("build/unity.c").to_str().unwrap().to_owned();
        vec!["-c".to_owned(), path, "-o".to_owned(), "unity.o".to_owned()]
    };

    compile(&cache, &one, &args(&one));
    cache.wait_at_least("puts", 1);
    let hits = cache_hits(&cache);

    compile(&cache, &control, &args(&control));
    assert_eq!(
        cache_hits(&cache),
        hits + 1,
        "the control folder must find the result of the first folder"
    );

    compile(&cache, &second, &args(&second));
    assert_eq!(
        cache_hits(&cache),
        hits + 2,
        "the second folder must find the result of the first folder"
    );
    assert_eq!(
        stat(&cache, "verify_mismatches"),
        0,
        "{}",
        cache.show_stats()
    );
}

/// A line of a raw string can look like an include line of `-dI`: here it names a file in its
/// own folder, and the compiler puts the string, with the folder, into the object. The text does
/// not show that the compiler entered the file, so the line counts as text with a basedir: the
/// key keeps the folders, and the second folder gets its own object, not the one of the first.
#[test]
fn a_raw_string_line_like_an_include_line_keeps_the_folders() {
    let cache = direct_sandbox();
    let [one, _, second] = folders(&cache);
    for root in [&one, &second] {
        let header = root.join("inc/v.h");
        let source = format!(
            "#include \"v.h\"\nconst char *s = R\"(\n#include \"{}\" /* clang -E -dI */\n)\";\n\
             int v() {{ return V_VALUE; }}\n",
            header.display()
        );
        project(
            root,
            &[("inc/v.h", "#define V_VALUE 5\n"), ("src/s.cpp", &source)],
        );
    }
    let args = |root: &Path| {
        let path = |name: &str| root.join(name).to_str().unwrap().to_owned();
        vec![
            "-std=c++17".to_owned(),
            format!("-I{}", path("inc")),
            "-c".to_owned(),
            path("src/s.cpp"),
            "-o".to_owned(),
            "s.o".to_owned(),
        ]
    };

    compile_with(&cache, &one, "c++", &args(&one));
    cache.wait_at_least("puts", 1);
    // The object of the second folder must name the second folder.
    compile_with(&cache, &second, "c++", &args(&second));
    assert_eq!(cache_hits(&cache), 0, "{}", cache.show_stats());
    // Each folder refused its entry: the line counts as a basedir in the text.
    assert_eq!(
        refused(&cache, "basedir_in_text"),
        2,
        "{}",
        cache.show_stats()
    );
}

/// A forced include by absolute path (`-include <root>/inc/v.h`, as CMake writes the prefix
/// header of a precompiled header): its include line of `-dI` holds the folder, and the compiler
/// enters the file after it, so the key does not hold the folder and no entry is refused. Each
/// other folder checks the entry of the first with no mismatch, and each check is a cache hit.
#[test]
fn a_forced_include_by_absolute_path_is_a_hit_in_a_folder_with_a_longer_path() {
    let cache = verify_sandbox();
    let [one, control, second] = folders(&cache);
    project_with_system_header(&one);
    copy_tree(&one, &control);
    copy_tree(&one, &second);
    let forced = |root: &Path| {
        let header = root.join("inc/v.h").to_str().unwrap().to_owned();
        let mut forced = vec!["-include".to_owned(), header];
        forced.extend(args(root));
        forced
    };

    compile(&cache, &one, &forced(&one));
    cache.wait_for("direct_puts", 1);

    compile(&cache, &control, &forced(&control));
    let stats = cache.wait_for("verify_checks", 1);
    assert_eq!(stats["verify_mismatches"], 0, "the control folder: {stats}");
    assert_eq!(cache_hits(&cache), 1, "the control folder is a hit");

    compile(&cache, &second, &forced(&second));
    let stats = cache.wait_for("verify_checks", 2);
    assert_eq!(stats["verify_mismatches"], 0, "the second folder: {stats}");
    assert_eq!(cache_hits(&cache), 2, "the second folder is a hit");
    assert_eq!(refused(&cache, "basedir_in_text"), 0, "{stats}");
}
