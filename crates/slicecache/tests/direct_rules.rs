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

use common::cpp::{
    CppSandbox, direct_hits, direct_sandbox, is_clang, never_direct, poll, positive_control,
    reference_object, refused, source, stat, text_count, tree, verify_sandbox,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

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
/// (sccache refuses `-fmodules` and `-fmodules-ts`), so it has no direct outcome; the other
/// flags are refused by the rule `flag`. The PCH flags of Clang (`-Xclang -include-pch`,
/// `-include-pch`, `-fpch-instantiate-templates`, `-fmodules`) do not exist in GCC, so with GCC
/// the test uses the flags of GCC (`-fpch-preprocess`, `-fpch-deps`, `-fmodules-ts`).
#[test]
fn pch_and_module_flags_are_never_direct() {
    let cache = direct_sandbox();
    let root = cache.path("pch");
    tree(&root);
    positive_control(&cache, &root);
    source(&root, "src/p.c", "int p(void) { return CFG; }\n");
    source(&root, "src/t.cpp", "int t() { return CFG; }\n");
    if !is_clang(&cache, "cc") || !is_clang(&cache, "c++") {
        let preprocess = ["-fpch-preprocess", "-Iinc", "-c", "src/p.c", "-o", "p.o"];
        never_direct(&cache, &root, "cc", &preprocess, "flag");
        let deps = ["-fpch-deps", "-Iinc", "-c", "src/t.cpp", "-o", "t.o"];
        never_direct(&cache, &root, "c++", &deps, "flag");
        not_cached(
            &cache,
            &root,
            "c++",
            &["-fmodules-ts", "-Iinc", "-c", "src/t.cpp", "-o", "m.o"],
        );
        return;
    }
    make_pch(&cache, &root);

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
    not_cached(&cache, &root, "cc", &args);
}

/// Compile `args` twice: no direct hit, and no direct outcome at all, because sccache does not
/// cache the compile.
fn not_cached(cache: &CppSandbox, root: &Path, compiler: &str, args: &[&str]) {
    let (hits, stats) = (direct_hits(cache), cache.stats());
    for _ in 0..2 {
        cache.cc(root, compiler, args);
    }
    assert_eq!(
        direct_hits(cache),
        hits,
        "{args:?} must never be a direct hit"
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
    // Only plain.c, the positive control, is a direct hit. With Clang, CMake builds the PCH with
    // `-Xclang -emit-pch` and uses it with `-Xclang -include-pch` (rule `flag`); with GCC, it
    // builds it with `-x c-header` (rule `flag`) and uses it through `-include cmake_pch.h`, next
    // to `cmake_pch.h.gch` (rule `pch`). Each of the two builds refuses the PCH build and its user.
    assert_eq!(direct_hits(&cache), 1, "{}", cache.show_stats());
    let refusals = refused(&cache, "flag") + refused(&cache, "pch");
    assert!(refusals >= 4, "{}", cache.stats());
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

/// The source of the `-dynamic` tests: it includes `cfg.h` and a system header, as the SQLite
/// sources do.
const DYNAMIC_SOURCE: &str =
    "#include <string.h>\nint d(void) { return CFG + (int)strlen(\"ab\"); }\n";

/// A compile line of the SQLite build on macOS (Phase 16 gap 2), with `-I` of the tree `root`:
/// `-dynamic` first, no `-o` (the object is `d.o` in the current folder), `-I.` and an absolute
/// `-I`. With `dynamic` false, the same line without `-dynamic`.
fn sqlite_line(root: &Path, dynamic: bool) -> Vec<String> {
    let inc = format!("-I{}", root.join("inc").display());
    let line = ["-O2", "-g", "-DNDEBUG", "-I.", &inc, "-c", "src/d.c"];
    let flag = dynamic.then_some("-dynamic");
    flag.into_iter().chain(line).map(str::to_owned).collect()
}

/// Wait until the compiles have stored or found `more` results more than `before` (the sum of
/// `puts` and `hits`), so that a refusal is counted by then.
fn wait_for_results(cache: &CppSandbox, before: u64, more: u64) {
    let results = || stat(cache, "puts") + stat(cache, "hits");
    poll(Duration::from_secs(600), "the result", || {
        results() >= before + more
    });
}

/// Phase 16 gap 2: the SQLite makefile on macOS puts `-dynamic` (a link flag of the Darwin
/// driver) in each compile. Clang passes no form of it to the compiler (cc1), so the files that
/// the preprocessor reads and the text that it writes do not change, and the flag is in the
/// direct key. So the compile keeps direct mode: an entry, a direct hit, and the object of a
/// plain compile. The same line without `-dynamic` has another direct key: no direct hit.
#[test]
fn the_dynamic_flag_of_sqlite_stays_direct() {
    let cache = direct_sandbox();
    if !is_clang(&cache, "cc") {
        eprintln!("cc is not Clang: -dynamic is a flag of the Darwin driver, nothing to check");
        return;
    }
    let root = cache.path("dynamic");
    tree(&root);
    source(&root, "src/d.c", DYNAMIC_SOURCE);
    let args = sqlite_line(&root, true);

    let before = stat(&cache, "puts") + stat(&cache, "hits");
    cache.cc(&root, "cc", &args);
    wait_for_results(&cache, before, 1);
    assert_eq!(
        refused(&cache, "flag"),
        0,
        "-dynamic must keep direct mode: {}",
        cache.stats()
    );
    cache.wait_for("direct_puts", 1);
    cache.cc(&root, "cc", &args);
    assert_eq!(direct_hits(&cache), 1, "{}", cache.stats());
    let got = std::fs::read(root.join("d.o")).unwrap();
    let line: Vec<&str> = args.iter().map(String::as_str).collect();
    let wanted = reference_object(&cache, &root, "cc", &line, "ref.o");
    assert!(got == wanted, "the object differs from a plain compile");

    // The key holds the flag: the same line without it finds no entry.
    let misses = stat(&cache, "direct_misses_no_entry");
    cache.cc(&root, "cc", &sqlite_line(&root, false));
    cache.wait_for("direct_misses_no_entry", misses + 1);
    assert_eq!(direct_hits(&cache), 1, "{}", cache.stats());
    let stats = cache.stats();
    assert_eq!(stats["direct_misses_not_allowed"], 0, "{stats}");
}

/// Verify mode checks the entry of a `-dynamic` compile against the preprocessor: each check
/// agrees, and the object is the one of a plain compile.
#[test]
fn a_dynamic_compile_passes_verify() {
    let cache = verify_sandbox();
    if !is_clang(&cache, "cc") {
        eprintln!("cc is not Clang: -dynamic is a flag of the Darwin driver, nothing to check");
        return;
    }
    let root = cache.path("dynamic");
    tree(&root);
    source(&root, "src/d.c", DYNAMIC_SOURCE);
    let args = sqlite_line(&root, true);

    let before = stat(&cache, "puts") + stat(&cache, "hits");
    cache.cc(&root, "cc", &args);
    wait_for_results(&cache, before, 1);
    assert_eq!(
        refused(&cache, "flag"),
        0,
        "-dynamic must keep direct mode: {}",
        cache.stats()
    );
    cache.wait_for("direct_puts", 1);
    cache.cc(&root, "cc", &args);
    cache.cc(&root, "cc", &args);
    let stats = cache.wait_for("verify_checks", 2);
    assert_eq!(stats["verify_mismatches"], 0, "{stats}");
    assert_eq!(stats["verify_failed"], 0, "{stats}");
    let got = std::fs::read(root.join("d.o")).unwrap();
    let line: Vec<&str> = args.iter().map(String::as_str).collect();
    let wanted = reference_object(&cache, &root, "cc", &line, "ref.o");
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
    // The color flag that CMake writes: `-fcolor-diagnostics` for Clang, and
    // `-fdiagnostics-color=always` for GCC, which does not know the first one.
    let color = |compiler: &str| {
        if is_clang(&cache, compiler) {
            "-fcolor-diagnostics"
        } else {
            "-fdiagnostics-color=always"
        }
    };
    let flags = |std: &'static str, object: &'static str, depfile: &'static str, color| {
        vec![
            "-O2", "-g", "-Wall", "-Wextra", std, "-fPIC", "-DNDEBUG", &inc, "-isystem", sys,
            "-MD", "-MT", object, "-MF", depfile, color,
        ]
    };
    let mut c = flags("-std=c11", "x.o", "x.d", color("cc"));
    c.extend(["-o", "x.o", "-c", "src/x.c"]);
    let mut cxx = flags("-std=c++17", "y.o", "y.d", color("c++"));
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

/// WR-05: with `DEPENDENCIES_OUTPUT` (or `SUNPRO_DEPENDENCIES`) set, the preprocessor writes
/// a dependency file. A direct hit would skip the preprocessor and so the file, so such a
/// compile does not use direct mode, and each compile writes the file. GCC reads these
/// variables; Apple Clang does not, so there the test has nothing to check.
#[test]
fn a_dependency_file_of_the_environment_is_written_by_each_compile() {
    let cache = direct_sandbox();
    let root = cache.path("depenv");
    tree(&root);
    let probe = root.join("probe.d");
    let mut plain = cache.command("cc", &root);
    let plain = plain.env("DEPENDENCIES_OUTPUT", &probe);
    let out = plain
        .args(["-Iinc", "-E", "src/ok.c", "-o", "ok.i"])
        .output();
    assert!(out.unwrap().status.success());
    if !probe.exists() {
        eprintln!("cc does not read DEPENDENCIES_OUTPUT: nothing to check");
        return;
    }
    positive_control(&cache, &root);
    let args = ["-Iinc", "-c", "src/ok.c", "-o", "env.o"];
    for name in ["DEPENDENCIES_OUTPUT", "SUNPRO_DEPENDENCIES"] {
        let dep = root.join(format!("{name}.d"));
        let value = match name {
            "SUNPRO_DEPENDENCIES" => format!("{} env.o", dep.display()),
            _ => dep.display().to_string(),
        };
        for compile in ["first", "second"] {
            let results = || {
                let stats = cache.stats();
                ["puts", "hits"]
                    .map(|n| stats[n].as_u64().unwrap())
                    .iter()
                    .sum::<u64>()
            };
            let before = results();
            let _ = std::fs::remove_file(&dep);
            let mut c = cache.command(env!("CARGO_BIN_EXE_sccache"), &root);
            let out = c.env(name, &value).arg("cc").args(args).output().unwrap();
            assert!(out.status.success(), "{out:?}");
            assert!(
                dep.exists(),
                "{name}: the {compile} compile wrote no {dep:?}"
            );
            // The compile stored its result or found it: its direct entry is in the writer.
            poll(Duration::from_secs(600), "the result", || {
                results() > before
            });
        }
    }
    assert_eq!(refused(&cache, "dependency_env"), 4, "{}", cache.stats());
    assert_eq!(
        direct_hits(&cache),
        1,
        "only the positive control is a direct hit"
    );
}
