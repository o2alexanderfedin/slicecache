//! The rules of direct mode through the linked `sccache`: the counts of direct outcomes in
//! `slicecache stats`, and the compiles that must never be a direct hit (PCH and module flags,
//! a flag that is not on the allow list, a PCH next to an `-include` file, a time macro in a
//! `-D` value).
//!
//! A "never direct" test first makes a direct hit with a sibling source that has no trigger
//! (the positive control). Then it compiles the trigger case twice and checks that the
//! direct-hit count did not grow and that the count of the refusing rule
//! (`direct_not_allowed.<rule>`) grew by 2. Each source includes a header, because the fork
//! writes no direct entry for a file with no include. Verify mode stays off.

mod common;

use common::cpp::{CppSandbox, direct_hits, direct_sandbox, poll, reference_object};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A project at `root` with `.git`, the header `inc/cfg.h` (with a guard, so that a PCH of it
/// and an `#include` of it can meet) and `src/ok.c`, the source of the positive control.
fn tree(root: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("inc")).unwrap();
    let header = "#ifndef CFG_H\n#define CFG_H\n#define CFG 3\n#endif\n";
    std::fs::write(root.join("inc/cfg.h"), header).unwrap();
    source(root, "src/ok.c", "int ok(void) { return CFG; }\n");
}

/// Write `name` in `root`: an `#include "cfg.h"` line and then `body`.
fn source(root: &Path, name: &str, body: &str) {
    std::fs::write(root.join(name), format!("#include \"cfg.h\"\n{body}")).unwrap();
}

/// The count of the rule `rule` in `direct_not_allowed`; 0 when the rule has none yet.
fn refused(cache: &CppSandbox, rule: &str) -> u64 {
    cache.stats()["direct_not_allowed"][rule]
        .as_u64()
        .unwrap_or(0)
}

/// Compile `src/ok.c` twice; the second compile must be a direct hit. This shows that a later
/// miss comes from the trigger, not from a direct mode that is off.
fn positive_control(cache: &CppSandbox, root: &Path) {
    let args = ["-Iinc", "-c", "src/ok.c", "-o", "ok.o"];
    let hits = direct_hits(cache);
    cache.cc(root, "cc", &args);
    cache.wait_at_least("direct_puts", 1);
    cache.cc(root, "cc", &args);
    assert_eq!(
        direct_hits(cache),
        hits + 1,
        "the second compile of ok.c is a direct hit"
    );
}

/// Compile `args` with `compiler` in `root` twice: no new direct hit, and the count of `rule`
/// grows by 2 (one refusal per compile).
///
/// Between the two, the test waits until the first trigger compile stored its result or found
/// it (either sends its direct entry to the writer), then compiles a new sibling source with no
/// trigger and waits for its direct entry. One writer stores the direct entries in order, so a
/// direct entry of the first trigger compile (a fault of the rule) would be stored by then, and
/// the second trigger compile would find it.
fn never_direct(cache: &CppSandbox, root: &Path, compiler: &str, args: &[&str], rule: &str) {
    let (hits, before) = (direct_hits(cache), refused(cache, rule));
    let results = |stats: &Value| {
        ["puts", "hits"]
            .map(|n| stats[n].as_u64().unwrap())
            .iter()
            .sum::<u64>()
    };
    let stats = cache.stats();
    let (puts, results_before) = (stats["direct_puts"].as_u64(), results(&stats));
    cache.cc(root, compiler, args);
    // Only against a test that never ends.
    poll(
        Duration::from_secs(600),
        "the result of the trigger",
        || results(&cache.stats()) > results_before,
    );

    let count = std::fs::read_dir(root.join("src")).unwrap().count();
    let sibling = format!("src/sibling{count}.c");
    source(
        root,
        &sibling,
        &format!("int sibling{count}(void) {{ return CFG; }}\n"),
    );
    let object = format!("sibling{count}.o");
    cache.cc(root, "cc", &["-Iinc", "-c", &sibling, "-o", &object]);
    cache.wait_at_least("direct_puts", puts.unwrap() + 1);

    cache.cc(root, compiler, args);
    assert_eq!(
        direct_hits(cache),
        hits,
        "{args:?} must never be a direct hit"
    );
    assert_eq!(
        refused(cache, rule),
        before + 2,
        "{args:?}: each compile counts under the rule {rule}: {}",
        cache.stats()
    );
    let label = format!("direct not allowed: {rule}");
    assert_eq!(text_count(cache, &label), Some(refused(cache, rule)));
}

/// The number on the line `label` of `slicecache stats`.
fn text_count(cache: &CppSandbox, label: &str) -> Option<u64> {
    let out = cache.sandbox.store("store").command(&["stats"]).output();
    let out = out.unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let line = text.lines().map(str::trim).find(|l| l.starts_with(label));
    line.and_then(|l| l[label.len()..].trim().parse().ok())
}

/// A PCH of `inc/cfg.h` at `inc/cfg.h.pch`, made with a plain compile (not through the cache).
fn make_pch(cache: &CppSandbox, root: &Path) {
    let mut c = cache.command("cc", root);
    let out = c.args(["-x", "c-header", "inc/cfg.h", "-o", "inc/cfg.h.pch"]);
    let out = out.output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// D-04: a first compile has no entry, the second is a direct hit, and a compile after an edit
/// of the header finds an entry whose header changed. `slicecache stats` prints each count.
#[test]
fn the_stats_count_each_direct_outcome() {
    let cache = direct_sandbox();
    let root = cache.path("counts");
    tree(&root);
    let args = ["-Iinc", "-c", "src/ok.c", "-o", "ok.o"];

    cache.cc(&root, "cc", &args);
    cache.wait_for("direct_misses_no_entry", 1);
    cache.wait_for("direct_puts", 1);
    cache.cc(&root, "cc", &args);
    cache.wait_for("direct_hits", 1);
    let header = "#ifndef CFG_H\n#define CFG_H\n#define CFG 4\n#endif\n";
    std::fs::write(root.join("inc/cfg.h"), header).unwrap();
    cache.cc(&root, "cc", &args);
    let stats = cache.wait_for("direct_misses_changed", 1);
    for (name, wanted) in [
        ("direct_hits", 1),
        ("direct_misses_no_entry", 1),
        ("direct_misses_changed", 1),
        ("direct_misses_not_allowed", 0),
        ("direct_misses_fault", 0),
    ] {
        assert_eq!(stats[name], wanted, "{name}: {stats}");
    }
    assert!(stats["direct_not_allowed"].is_object(), "{stats}");

    for (label, name) in [
        ("direct hits", "direct_hits"),
        ("direct misses, no entry", "direct_misses_no_entry"),
        ("direct misses, changed", "direct_misses_changed"),
        ("direct misses, not allowed", "direct_misses_not_allowed"),
        ("direct misses, fault", "direct_misses_fault"),
    ] {
        let number = text_count(&cache, label);
        assert_eq!(number, cache.stats()[name].as_u64(), "{label}");
    }
}

/// D-07: PCH and module flags never give a direct hit. A module build is not cached at all
/// (sccache refuses `-fmodules`), so it has no direct outcome; the other three are refused by
/// the rule `flag`.
#[test]
fn pch_and_module_flags_are_never_direct() {
    let cache = direct_sandbox();
    let root = cache.path("pch");
    tree(&root);
    positive_control(&cache, &root);
    make_pch(&cache, &root);
    source(&root, "src/p.c", "int p(void) { return CFG; }\n");

    let xclang = [
        "-Xclang",
        "-include-pch",
        "-Xclang",
        "inc/cfg.h.pch",
        "-Iinc",
        "-c",
        "src/p.c",
        "-o",
        "p.o",
    ];
    never_direct(&cache, &root, "cc", &xclang, "flag");
    let plain = [
        "-include-pch",
        "inc/cfg.h.pch",
        "-Iinc",
        "-c",
        "src/p.c",
        "-o",
        "p.o",
    ];
    never_direct(&cache, &root, "cc", &plain, "flag");

    source(&root, "src/t.cpp", "int t() { return CFG; }\n");
    let templates = [
        "-fpch-instantiate-templates",
        "-Iinc",
        "-c",
        "src/t.cpp",
        "-o",
        "t.o",
    ];
    never_direct(&cache, &root, "c++", &templates, "flag");

    // The module cache of clang stays in the sandbox.
    let modules = format!("-fmodules-cache-path={}", cache.path("modules").display());
    let args = ["-fmodules", &modules, "-Iinc", "-c", "src/p.c", "-o", "m.o"];
    let (hits, stats) = (direct_hits(&cache), cache.stats());
    for _ in 0..2 {
        cache.cc(&root, "cc", &args);
    }
    assert_eq!(
        direct_hits(&cache),
        hits,
        "-fmodules must never be a direct hit"
    );
    let after = cache.stats();
    for name in [
        "direct_hits",
        "direct_misses_no_entry",
        "direct_misses_changed",
        "direct_misses_not_allowed",
    ] {
        assert_eq!(
            after[name], stats[name],
            "{name}: a module build is not cached"
        );
    }
}

/// D-07 with the flags that CMake writes for `target_precompile_headers` (research E6): the
/// PCH build has `-Xclang -emit-pch` and `-x c-header`, and its users have
/// `-Xclang -include-pch`. No compile of them is a direct hit, and an edit of the PCH header
/// that changes only a `#define` changes the program.
#[test]
fn a_cmake_pch_build_gets_no_direct_hit() {
    let cache = direct_sandbox();
    if !cache.require_tool("cmake") || !cache.require_tool("ninja") {
        return;
    }
    let root = cache.path("cmake");
    tree(&root);
    let lists = "cmake_minimum_required(VERSION 3.16)\nproject(p C)\n\
                 add_executable(app src/main.c)\n\
                 target_include_directories(app PRIVATE inc)\n\
                 target_precompile_headers(app PRIVATE inc/cfg.h)\n\
                 add_executable(plain src/plain.c)\n\
                 target_include_directories(plain PRIVATE inc)\n";
    std::fs::write(root.join("CMakeLists.txt"), lists).unwrap();
    let main = "#include <stdio.h>\n#include \"cfg.h\"\n\
                int main(void) { printf(\"%d\\n\", CFG); return 0; }\n";
    std::fs::write(root.join("src/main.c"), main).unwrap();
    source(&root, "src/plain.c", "int main(void) { return CFG - 3; }\n");

    let run = |program: &str, args: &[&str]| {
        let out = cache.command(program, &root).args(args).output().unwrap();
        assert!(out.status.success(), "{program} {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let launcher = format!(
        "-DCMAKE_C_COMPILER_LAUNCHER={}",
        env!("CARGO_BIN_EXE_sccache")
    );
    cache.start_server();
    run(
        "cmake",
        &["-S", ".", "-B", "build", "-G", "Ninja", &launcher],
    );
    run("cmake", &["--build", "build"]);
    cache.wait_at_least("direct_puts", 1);
    run("ninja", &["-C", "build", "-t", "clean"]);
    run("cmake", &["--build", "build"]);
    // Only plain.c, the positive control, is a direct hit.
    assert_eq!(direct_hits(&cache), 1, "{}", cache.show_stats());
    assert!(refused(&cache, "flag") >= 4, "{}", cache.stats());
    assert_eq!(run("build/app", &[]), "3\n");

    let header = "#ifndef CFG_H\n#define CFG_H\n#define CFG 4\n#endif\n";
    std::fs::write(root.join("inc/cfg.h"), header).unwrap();
    run("cmake", &["--build", "build"]);
    assert_eq!(run("build/app", &[]), "4\n", "the edit of the PCH header");
}

/// PITFALLS 6: GCC and Clang may read `inc/cfg.h.pch` in place of `-include inc/cfg.h`, and no
/// line marker names it.
#[test]
fn implicit_pch_beside_an_include_is_never_direct() {
    let cache = direct_sandbox();
    let root = cache.path("implicit");
    tree(&root);
    positive_control(&cache, &root);
    make_pch(&cache, &root);
    source(&root, "src/q.c", "int q(void) { return CFG; }\n");
    let args = [
        "-include",
        "inc/cfg.h",
        "-Iinc",
        "-c",
        "src/q.c",
        "-o",
        "q.o",
    ];
    never_direct(&cache, &root, "cc", &args, "pch");
}

/// D-18: a time macro in a `-D` value. The scan of the source cannot see it, and a direct hit
/// would give the time of the first compile.
#[test]
fn a_time_macro_in_a_define_is_never_direct() {
    let cache = direct_sandbox();
    let root = cache.path("time");
    tree(&root);
    positive_control(&cache, &root);
    source(&root, "src/s.c", "const char *s(void) { return STAMP; }\n");
    let args = ["-DSTAMP=__TIME__", "-Iinc", "-c", "src/s.c", "-o", "s.o"];
    never_direct(&cache, &root, "cc", &args, "time_macro");
}

/// D-07: a flag that is not on the allow list goes to the normal path. The object is the one
/// of a plain compile.
#[test]
fn an_unknown_flag_is_never_direct() {
    let cache = direct_sandbox();
    let root = cache.path("unknown");
    tree(&root);
    positive_control(&cache, &root);
    source(&root, "src/u.c", "int u(void) { return CFG; }\n");
    let args = ["-ansi", "-Iinc", "-c", "src/u.c", "-o", "u.o"];
    never_direct(&cache, &root, "cc", &args, "flag");
    let got = std::fs::read(root.join("u.o")).unwrap();
    let wanted = reference_object(&cache, &root, "cc", &args[..4], "ref.o");
    assert!(got == wanted, "the object differs from a plain compile");
}

/// The positive control of the allow list: the flags of a typical CMake build keep direct mode,
/// for C and for C++.
#[test]
fn typical_build_flags_stay_direct() {
    let cache = direct_sandbox();
    let root = cache.path("typical");
    tree(&root);
    std::fs::create_dir_all(root.join("sys")).unwrap();
    std::fs::write(root.join("sys/s.h"), "#define SYS 2\n").unwrap();
    let body = "#include <s.h>\nint x(void) { return CFG + SYS; }\n";
    source(&root, "src/x.c", body);
    source(&root, "src/y.cpp", body);
    let inc = format!("-I{}", root.join("inc").display());
    let sys: PathBuf = root.join("sys");
    let sys = sys.to_str().unwrap();
    let flags = |std: &'static str, object: &'static str, depfile: &'static str| {
        vec![
            "-O2",
            "-g",
            "-Wall",
            "-Wextra",
            std,
            "-fPIC",
            "-DNDEBUG",
            &inc,
            "-isystem",
            sys,
            "-MD",
            "-MT",
            object,
            "-MF",
            depfile,
            "-fcolor-diagnostics",
        ]
    };
    let mut c = flags("-std=c11", "x.o", "x.d");
    c.extend(["-o", "x.o", "-c", "src/x.c"]);
    let mut cxx = flags("-std=c++17", "y.o", "y.d");
    cxx.extend(["-o", "y.o", "-c", "src/y.cpp"]);
    for (puts, (compiler, args)) in [("cc", &c), ("c++", &cxx)].into_iter().enumerate() {
        let hits = direct_hits(&cache);
        cache.cc(&root, compiler, args);
        cache.wait_for("direct_puts", puts as u64 + 1);
        cache.cc(&root, compiler, args);
        assert_eq!(
            direct_hits(&cache),
            hits + 1,
            "{compiler}: the second compile is a direct hit: {}",
            cache.stats()
        );
    }
    let stats: Value = cache.stats();
    assert_eq!(stats["direct_misses_not_allowed"], 0, "{stats}");
}
