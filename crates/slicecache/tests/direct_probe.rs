//! `__has_include` and `__has_include_next` probes in direct mode (D-17, D-08): a probe leaves
//! no line marker, and a negative probe is in no output, so the entry records each literal probe
//! with its answer and a hit checks it again, in system headers too.
//!
//! Each "no wrong hit" test: (1) the second compile is a direct hit (the positive control);
//! (2) the test makes or removes the probed header; (3) it compiles again: the direct-hit count
//! did not grow, `direct_misses_changed` grew, and the object equals a plain compile.
//!
//! An alias of the name (`#define HAS __has_include`, the googletest shape) is read like the
//! name: each `HAS(<name>)` or `HAS("name")` on an `#if` or `#elif` line of any file of the
//! compile is a recorded probe, also when the alias is defined in another file.
//!
//! A probe whose name the scan cannot read (a use of an alias that is not such a call, a name
//! made by token pasting, a quoted probe in a macro body) means no direct mode for the compile:
//! those cases use `never_direct_after` of `common::cpp`.
//!
//! The direct mode is on (see [`direct_sandbox`]) and the verify mode is off.

mod common;

use common::cpp::{
    copy_tree, direct_hits, direct_sandbox, hit_twice, is_a_right_miss, never_direct_after,
    plain_object, positive_control, project, refused, shadow_case, source, stat, tree,
    verify_sandbox, write,
};
use std::path::Path;

/// `inc/a.h` probes `"opt.h"` and uses it when it is there; `src/a.c` includes `a.h`.
const QUOTED_PROBE: &str =
    "#if __has_include(\"opt.h\")\n#include \"opt.h\"\n#else\n#define V 1\n#endif\n";
const A_SOURCE: &str = "#include \"a.h\"\nint a(void) { return V; }\n";

/// A negative probe of `"opt.h"` with `-Iinc -Iextra`; after a hit, a new `extra/opt.h`.
#[test]
fn a_probed_header_that_appears_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("appears");
    project(&root, &[("inc/a.h", QUOTED_PROBE), ("src/a.c", A_SOURCE)]);
    std::fs::create_dir_all(root.join("extra")).unwrap();
    let args = ["-Iinc", "-Iextra", "-c", "src/a.c", "-o", "a.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "extra/opt.h", "#define V 2\n")
    });
}

/// A positive probe of `<opt.h>` that does not include it; after a hit, `inc/opt.h` goes.
#[test]
fn a_probed_header_that_goes_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("goes");
    let header =
        "#if __has_include(<opt.h>)\n#define HAVE_OPT 1\n#else\n#define HAVE_OPT 0\n#endif\n";
    let source = "#include \"a.h\"\nint a(void) { return HAVE_OPT + 5; }\n";
    project(
        &root,
        &[
            ("inc/a.h", header),
            ("inc/opt.h", "int opt;\n"),
            ("src/a.c", source),
        ],
    );
    let args = ["-Iinc", "-c", "src/a.c", "-o", "a.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        std::fs::remove_file(root.join("inc/opt.h")).unwrap()
    });
}

/// D-17, no exemption: a header of an `-isystem` folder probes `<extra.h>`; after a hit, a new
/// `inc/extra.h` (`-Iinc` comes before `-isystem`).
#[test]
fn a_probe_in_a_system_header_is_rechecked() {
    let cache = direct_sandbox();
    let root = cache.path("system");
    let header =
        "#if __has_include(<extra.h>)\n#include <extra.h>\n#else\n#define EXTRA 1\n#endif\n";
    let source = "#include <s.h>\nint a(void) { return EXTRA; }\n";
    project(&root, &[("sys/s.h", header), ("src/a.c", source)]);
    std::fs::create_dir_all(root.join("inc")).unwrap();
    let args = ["-Iinc", "-isystem", "sys", "-c", "src/a.c", "-o", "a.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "inc/extra.h", "#define EXTRA 2\n")
    });
}

/// `__has_include_next` starts after the folder of the probing file: `-Ia -Ib -Ic`, `a/w.h`
/// probes the next `<w.h>`; after a hit, a new `c/w.h`.
#[test]
fn has_include_next_is_rechecked() {
    let cache = direct_sandbox();
    let root = cache.path("next");
    let header = "#if __has_include_next(<w.h>)\n#include_next <w.h>\n#else\n#define W 1\n#endif\n";
    let source = "#include <w.h>\nint a(void) { return W; }\n";
    project(&root, &[("a/w.h", header), ("src/a.c", source)]);
    for folder in ["b", "c"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    let args = ["-Ia", "-Ib", "-Ic", "-c", "src/a.c", "-o", "a.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "c/w.h", "#define W 2\n")
    });
}

/// Folder one has a negative probe of `"opt.h"` and builds; folder two is a copy: a direct hit;
/// folder three is a copy plus `extra/opt.h`: no direct hit, and its own object.
#[test]
fn a_probe_entry_is_shared_and_rechecked_in_another_folder() {
    let cache = direct_sandbox();
    let (one, two, three) = (
        cache.path("share/one"),
        cache.path("share/two"),
        cache.path("share/three"),
    );
    project(&one, &[("inc/a.h", QUOTED_PROBE), ("src/a.c", A_SOURCE)]);
    std::fs::create_dir_all(one.join("extra")).unwrap();
    let args = ["-Iinc", "-Iextra", "-c", "src/a.c", "-o", "a.o"];
    hit_twice(&cache, &one, "cc", &args);

    copy_tree(&one, &two);
    let hits = direct_hits(&cache);
    cache.cc(&two, "cc", &args);
    assert_eq!(
        direct_hits(&cache),
        hits + 1,
        "folder two gets a direct hit"
    );
    let got = std::fs::read(two.join("a.o")).unwrap();
    assert!(got == plain_object(&cache, &two, &two, "cc", &args));

    copy_tree(&one, &three);
    write(&three, "extra/opt.h", "#define V 3\n");
    is_a_right_miss(&cache, &three, &three, "cc", &args);
}

/// Control: an abseil-like C++ header (`#if defined(__has_include)` and then
/// `#if __has_include(<version>)` / `#include <version>`) stays a direct hit.
#[test]
fn an_abseil_like_probe_stays_a_hit() {
    let cache = direct_sandbox();
    let root = cache.path("abseil");
    let header = "#if defined(__has_include)\n#if __has_include(<version>)\n#include <version>\n\
                  #endif\n#endif\n#define CONFIG 1\n";
    let source = "#include \"config.h\"\nint a() { return CONFIG; }\n";
    project(&root, &[("inc/config.h", header), ("src/a.cpp", source)]);
    hit_twice(
        &cache,
        &root,
        "c++",
        &["-Iinc", "-c", "src/a.cpp", "-o", "a.o"],
    );
}

/// The stop condition: C `<stdint.h>` and `<stdio.h>`, C++ `<vector>` and `<cstdint>` stay
/// direct hits with the probe check on (their headers have literal probes).
#[test]
fn system_headers_still_hit_with_the_probe_check() {
    let cache = direct_sandbox();
    let root = cache.path("controls");
    let files = [
        (
            "src/i.c",
            "#include <stdint.h>\nint i(void) { return INT8_MAX; }\n",
        ),
        (
            "src/o.c",
            "#include <stdio.h>\nint o(void) { return EOF; }\n",
        ),
        (
            "src/v.cpp",
            "#include <vector>\nint v() { return (int)std::vector<int>(3).size(); }\n",
        ),
        (
            "src/c.cpp",
            "#include <cstdint>\nint c() { return INT8_MAX; }\n",
        ),
    ];
    project(&root, &files);
    for (compiler, input, out) in [
        ("cc", "src/i.c", "i.o"),
        ("cc", "src/o.c", "o.o"),
        ("c++", "src/v.cpp", "v.o"),
        ("c++", "src/c.cpp", "c.o"),
    ] {
        hit_twice(&cache, &root, compiler, &["-Iinc", "-c", input, "-o", out]);
    }
    assert_eq!(cache.stats()["direct_misses_not_allowed"], 0);
}

/// A probe that the scan cannot record, in `inc/probe.h` (a header of `src/p.c`), is never a
/// direct hit: `inc/opt.h` appears between the two compiles, and the object is the one of a
/// plain compile. `extra_args` go before the other arguments.
fn probe_is_never_direct(name: &str, header: &str, extra_args: &[&str]) {
    probe_is_never_direct_after(name, header, extra_args, "inc/opt.h");
}

/// [`probe_is_never_direct`], with the file `appears` made between the two compiles.
fn probe_is_never_direct_after(name: &str, header: &str, extra_args: &[&str], appears: &str) {
    probe_is_never_direct_with(name, header, extra_args, appears, |_| {});
}

/// [`probe_is_never_direct_after`], with `setup` run on the root before the compiles (more
/// headers).
fn probe_is_never_direct_with(
    name: &str,
    header: &str,
    extra_args: &[&str],
    appears: &str,
    setup: impl FnOnce(&Path),
) {
    let cache = direct_sandbox();
    let root = cache.path(name);
    tree(&root);
    setup(&root);
    positive_control(&cache, &root);
    write(&root, "inc/probe.h", header);
    source(
        &root,
        "src/p.c",
        "#include \"probe.h\"\nint p(void) { return OPT + CFG; }\n",
    );
    let mut args = extra_args.to_vec();
    args.extend(["-Iinc", "-c", "src/p.c", "-o", "p.o"]);
    let change = || write(&root, appears, "");
    never_direct_after(&cache, &root, "cc", &args, "probe", change);
    let got = std::fs::read(root.join("p.o")).unwrap();
    let wanted = plain_object(&cache, &root, &root, "cc", &args);
    assert!(
        got == wanted,
        "{args:?}: the object differs from a plain compile"
    );
}

const OPT_BRANCHES: &str = "#define OPT 7\n#else\n#define OPT 0\n#endif\n";

/// `#define HAS __has_include` and then `#if HAS(<opt.h>)` (the deferred item of plan 13-07):
/// the alias is read like the name. A negative probe; after a hit, a new `extra/opt.h`
/// (`-Iinc -Iextra`) makes a miss with the object of a plain compile (ccache 4.14.3 gives the
/// stale object here).
#[test]
fn an_aliased_probe_of_a_header_that_appears_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("alias_appears");
    let header = "#define HAS __has_include\n#if HAS(<opt.h>)\n#include <opt.h>\n#else\n\
                  #define V 1\n#endif\n";
    project(&root, &[("inc/a.h", header), ("src/a.c", A_SOURCE)]);
    std::fs::create_dir_all(root.join("extra")).unwrap();
    let args = ["-Iinc", "-Iextra", "-c", "src/a.c", "-o", "a.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "extra/opt.h", "#define V 2\n")
    });
}

/// An aliased positive probe of `<opt.h>` that does not include it; after a hit, `inc/opt.h`
/// goes.
#[test]
fn an_aliased_probe_of_a_header_that_goes_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("alias_goes");
    let header = "#define HAS __has_include\n#if HAS(<opt.h>)\n#define HAVE_OPT 1\n#else\n\
                  #define HAVE_OPT 0\n#endif\n";
    let source = "#include \"a.h\"\nint a(void) { return HAVE_OPT + 5; }\n";
    project(
        &root,
        &[
            ("inc/a.h", header),
            ("inc/opt.h", "int opt;\n"),
            ("src/a.c", source),
        ],
    );
    let args = ["-Iinc", "-c", "src/a.c", "-o", "a.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        std::fs::remove_file(root.join("inc/opt.h")).unwrap()
    });
}

/// The alias is in one header and the probe in another (`alias.h` and `a.h`): the compile
/// knows the aliases of all its files. After a hit, a new `extra/opt.h`: a right miss.
#[test]
fn an_alias_from_another_header_is_rechecked() {
    let cache = direct_sandbox();
    let root = cache.path("alias_other");
    let header = "#include \"alias.h\"\n#if HAS(<opt.h>)\n#include <opt.h>\n#else\n\
                  #define V 1\n#endif\n";
    project(
        &root,
        &[
            ("inc/alias.h", "#define HAS __has_include\n"),
            ("inc/a.h", header),
            ("src/a.c", A_SOURCE),
        ],
    );
    std::fs::create_dir_all(root.join("extra")).unwrap();
    let args = ["-Iinc", "-Iextra", "-c", "src/a.c", "-o", "a.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "extra/opt.h", "#define V 2\n")
    });
}

/// The source probes a quoted name through the alias of a header: the quoted probe searches the
/// folder of the source first. After a hit, a new `src/opt.h`: a right miss.
#[test]
fn an_alias_used_in_the_source_is_rechecked() {
    let cache = direct_sandbox();
    let root = cache.path("alias_source");
    let source = "#include \"alias.h\"\n#if HAS(\"opt.h\")\n#include \"opt.h\"\n#else\n\
                  #define V 1\n#endif\nint a(void) { return V; }\n";
    project(
        &root,
        &[
            ("inc/alias.h", "#define HAS __has_include\n"),
            ("src/a.c", source),
        ],
    );
    let args = ["-Iinc", "-c", "src/a.c", "-o", "a.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "src/opt.h", "#define V 2\n")
    });
}

/// An angle probe through the alias in a macro body, where the alias comes from a header that
/// is included after the macro (`#define HAS_OPT HAS(<opt.h>)`, then `#include "alias.h"`, then
/// `#if HAS_OPT`): recorded like the probe of a macro body. After a hit, a new `extra/opt.h`.
#[test]
fn an_alias_in_a_macro_body_is_rechecked() {
    let cache = direct_sandbox();
    let root = cache.path("alias_body");
    let header = "#define HAS_OPT HAS(<opt.h>)\n#include \"alias.h\"\n#if HAS_OPT\n\
                  #include <opt.h>\n#else\n#define V 1\n#endif\n";
    project(
        &root,
        &[
            ("inc/alias.h", "#define HAS __has_include\n"),
            ("inc/a.h", header),
            ("src/a.c", A_SOURCE),
        ],
    );
    std::fs::create_dir_all(root.join("extra")).unwrap();
    let args = ["-Iinc", "-Iextra", "-c", "src/a.c", "-o", "a.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "extra/opt.h", "#define V 2\n")
    });
}

/// The shape of googletest's `gtest-port.h` (abseil, 262 of 439 compiles): the alias under
/// `#ifdef __has_include`, a function-like macro of the same name in the `#else` branch, and the
/// probes on lines joined by a backslash.
const GTEST_LIKE: &str = "#define GT_LANG __cplusplus\n#ifdef __has_include\n\
    #define GT_HAS_INCLUDE __has_include\n#else\n#define GT_HAS_INCLUDE(...) 0\n#endif\n\
    #if GT_LANG >= 202002L || \\\n    GT_HAS_INCLUDE(<version>)\n#include <version>\n#else\n\
    #include <ciso646>\n#endif\n\
    #if defined(__cpp_lib_span) || (GT_HAS_INCLUDE(<span>) && \\\n    GT_LANG >= 202002L)\n\
    #define GT_HAS_SPAN 1\n#endif\n#define PORT 1\n";
const GTEST_SOURCE: &str = "#include \"port.h\"\nint t() { return PORT; }\n";

/// The googletest shape stays direct: a direct entry, a direct hit, no refusal.
#[test]
fn the_googletest_alias_shape_is_a_direct_hit() {
    let cache = direct_sandbox();
    let root = cache.path("gtest");
    project(
        &root,
        &[("inc/port.h", GTEST_LIKE), ("src/t.cpp", GTEST_SOURCE)],
    );
    let args = ["-std=c++17", "-Iinc", "-c", "src/t.cpp", "-o", "t.o"];
    hit_twice(&cache, &root, "c++", &args);
    assert_eq!(refused(&cache, "probe"), 0, "{}", cache.stats());
    assert_eq!(stat(&cache, "direct_misses_not_allowed"), 0);
    let got = std::fs::read(root.join("t.o")).unwrap();
    assert!(got == plain_object(&cache, &root, &root, "c++", &args));
}

/// The compile of `root/src/t.cpp` as CMake writes it: absolute paths.
fn gtest_args(root: &Path) -> Vec<String> {
    let path = |name: &str| root.join(name).to_str().unwrap().to_owned();
    vec![
        "-std=c++17".to_owned(),
        format!("-I{}", path("inc")),
        "-c".to_owned(),
        path("src/t.cpp"),
        "-o".to_owned(),
        "t.o".to_owned(),
    ]
}

/// Verify mode, the googletest shape: the entry of folder one is checked in a copy at a path
/// of the same length and in a copy at a longer path. Each check agrees with the preprocessor,
/// and each object is the one of a plain compile.
#[test]
fn an_aliased_probe_passes_verify_in_two_folders() {
    let cache = verify_sandbox();
    let [one, control, second] = ["g/one", "g/two", "g/second-copy"].map(|n| cache.path(n));
    project(
        &one,
        &[("inc/port.h", GTEST_LIKE), ("src/t.cpp", GTEST_SOURCE)],
    );
    copy_tree(&one, &control);
    copy_tree(&one, &second);
    let compile = |root: &Path| {
        let args = gtest_args(root);
        cache.cc(root, "c++", &args);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let got = std::fs::read(root.join("t.o")).unwrap();
        let wanted = plain_object(&cache, root, root, "c++", &args);
        assert!(
            got == wanted,
            "{root:?}: the object differs from a plain compile"
        );
    };
    compile(&one);
    cache.wait_for("direct_puts", 1);
    compile(&control);
    let stats = cache.wait_for("verify_checks", 1);
    assert_eq!(stats["verify_mismatches"], 0, "the control folder: {stats}");
    compile(&second);
    let stats = cache.wait_for("verify_checks", 2);
    assert_eq!(stats["verify_mismatches"], 0, "the second folder: {stats}");
    assert_eq!(stats["verify_failed"], 0, "{stats}");
    assert_eq!(refused(&cache, "probe"), 0, "{stats}");
}

/// An alias of an alias: `#define HAS2 HAS` and then `#if HAS2(<opt.h>)`.
#[test]
fn an_alias_of_an_alias_is_never_direct() {
    let header =
        format!("#define HAS __has_include\n#define HAS2 HAS\n#if HAS2(<opt.h>)\n{OPT_BRANCHES}");
    probe_is_never_direct("alias_chain", &header, &[]);
}

/// The alias with a name that a macro makes: `#if HAS(OPT_HDR)`, `#define OPT_HDR <opt.h>`.
#[test]
fn an_alias_with_a_macro_argument_is_never_direct() {
    let header = format!(
        "#define HAS __has_include\n#define OPT_HDR <opt.h>\n#if HAS(OPT_HDR)\n{OPT_BRANCHES}"
    );
    probe_is_never_direct("alias_macro_name", &header, &[]);
}

/// The alias in the body of a function-like macro: `#define HAS_H(h) HAS(h)`.
#[test]
fn an_alias_in_a_function_like_macro_is_never_direct() {
    let header = format!(
        "#define HAS __has_include\n#define HAS_H(h) HAS(h)\n#if HAS_H(<opt.h>)\n{OPT_BRANCHES}"
    );
    probe_is_never_direct("alias_function", &header, &[]);
}

/// The alias of another header, used with a name that a macro makes.
#[test]
fn an_alias_from_another_header_with_a_macro_argument_is_never_direct() {
    let header =
        format!("#include \"alias.h\"\n#define OPT_HDR <opt.h>\n#if HAS(OPT_HDR)\n{OPT_BRANCHES}");
    probe_is_never_direct_with("alias_other_macro", &header, &[], "inc/opt.h", |root| {
        write(root, "inc/alias.h", "#define HAS __has_include\n")
    });
}

/// An alias name made by token pasting: `#if CAT(HAS_, INC)(<opt.h>)` with
/// `#define HAS_INC __has_include`.
#[test]
fn an_alias_name_made_by_pasting_is_never_direct() {
    let header = format!(
        "#define HAS_INC __has_include\n#define CAT(a, b) a##b\n#if CAT(HAS_, INC)(<opt.h>)\n\
         {OPT_BRANCHES}"
    );
    probe_is_never_direct("alias_pasted", &header, &[]);
}

/// An alias of the alias in an argument: `-DHAS2=HAS` and then `#if HAS2(<opt.h>)`.
#[test]
fn an_alias_in_an_argument_is_never_direct() {
    let header = format!("#define HAS __has_include\n#if HAS2(<opt.h>)\n{OPT_BRANCHES}");
    probe_is_never_direct("alias_argument", &header, &["-DHAS2=HAS"]);
}

/// The deferred item of plan 13-07: a probe name made by token pasting,
/// `#if P(__has_, include)(<opt.h>)`.
#[test]
fn a_probe_name_made_by_pasting_is_never_direct() {
    let header = format!("#define P(a, b) a##b\n#if P(__has_, include)(<opt.h>)\n{OPT_BRANCHES}");
    probe_is_never_direct("pasted", &header, &[]);
}

/// A quoted probe in a macro body is answered in the folder of the file that uses the macro,
/// not of the file that defines it, so it is not recorded:
/// `#define HAS_OPT __has_include("opt.h")` and then `#if HAS_OPT`.
#[test]
fn a_quoted_probe_in_a_macro_body_is_never_direct() {
    let header = format!("#define HAS_OPT __has_include(\"opt.h\")\n#if HAS_OPT\n{OPT_BRANCHES}");
    probe_is_never_direct("body", &header, &[]);
}

/// The name of an angle probe in a macro body is expanded where the macro is used: with
/// `#define OPT_NAME opt` before the use, `__has_include(<OPT_NAME.h>)` asks for `opt.h`. A
/// name with a macro of the compile in it is not recorded.
#[test]
fn a_macro_in_the_name_of_a_probe_in_a_macro_body_is_never_direct() {
    let header = format!(
        "#define HAS_OPT __has_include(<OPT_NAME.h>)\n#define OPT_NAME opt\n#if HAS_OPT\n\
         {OPT_BRANCHES}"
    );
    probe_is_never_direct("defined", &header, &[]);
}

/// As above, with the macro of the name from `-DOPT_NAME=opt`.
#[test]
fn a_define_argument_in_the_name_of_a_probe_in_a_macro_body_is_never_direct() {
    let header =
        format!("#define HAS_OPT __has_include(<OPT_NAME.h>)\n#if HAS_OPT\n{OPT_BRANCHES}");
    probe_is_never_direct("argument_name", &header, &["-DOPT_NAME=opt"]);
}

/// As above, with a macro that the compiler defines: `<__STDC__.h>` asks for `1.h`.
#[test]
fn a_predefined_macro_in_the_name_of_a_probe_in_a_macro_body_is_never_direct() {
    let header =
        format!("#define HAS_OPT __has_include(<__STDC__.h>)\n#if HAS_OPT\n{OPT_BRANCHES}");
    probe_is_never_direct_after("predefined", &header, &[], "inc/1.h");
}

/// libstdc++ `c++config.h` has `#define _GLIBCXX_USE_TBB_PAR_BACKEND __has_include(<tbb/tbb.h>)`.
/// An angle probe in a macro body whose name has no macro in it is recorded like a probe on an
/// `#if` line: a direct hit, and a miss when the file appears.
#[test]
fn a_tbb_like_probe_in_a_macro_body_is_direct_and_rechecked() {
    let cache = direct_sandbox();
    let root = cache.path("tbb");
    let header = format!(
        "#ifndef USE_SUB\n#define USE_SUB __has_include(<sub/opt.h>)\n#endif\n\
         #if USE_SUB\n{OPT_BRANCHES}"
    );
    let source = "#include \"probe.h\"\nint p(void) { return OPT; }\n";
    project(
        &root,
        &[("inc/probe.h", header.as_str()), ("src/p.c", source)],
    );
    let args = ["-Iinc", "-c", "src/p.c", "-o", "p.o"];
    hit_twice(&cache, &root, "cc", &args);
    write(&root, "inc/sub/opt.h", "");
    is_a_right_miss(&cache, &root, &root, "cc", &args);
}

/// On an `#if` line the preprocessor expands the macros in the arguments of a macro call
/// before it answers a probe there: `ID(__has_include(<opt.h>))` with `#define opt other` asks
/// for `other.h`. A probe in a call is read like one in a macro body, so a name with a macro of
/// the compile in it is not recorded (it would record `opt.h` and miss a new `other.h`).
#[test]
fn a_probe_in_a_macro_argument_with_a_macro_in_its_name_is_never_direct() {
    let header = format!(
        "#define ID(x) x\n#define opt other\n#if ID(__has_include(<opt.h>))\n{OPT_BRANCHES}"
    );
    probe_is_never_direct_after("call_macro", &header, &[], "inc/other.h");
}

/// As above, through the googletest alias: `ID(HAS(<opt.h>))`.
#[test]
fn an_aliased_probe_in_a_macro_argument_with_a_macro_in_its_name_is_never_direct() {
    let header = format!(
        "#define ID(x) x\n#define HAS __has_include\n#define opt other\n\
         #if ID(HAS(<opt.h>))\n{OPT_BRANCHES}"
    );
    probe_is_never_direct_after("call_alias_macro", &header, &[], "inc/other.h");
}

/// A macro can open the call: `#define OPEN ID(` and then `#if OPEN __has_include(<opt.h>))`.
/// The `)` that closes no `(` of the line shows it; such a probe is not literal.
#[test]
fn a_probe_in_a_call_that_a_macro_opens_is_never_direct() {
    let header = format!(
        "#define ID(x) x\n#define OPEN ID(\n#define opt other\n\
         #if OPEN __has_include(<opt.h>))\n{OPT_BRANCHES}"
    );
    probe_is_never_direct_after("call_open", &header, &[], "inc/other.h");
}

/// A probe in a call whose name has no macro of the compile is recorded: a direct hit, and a
/// miss when the file appears.
#[test]
fn a_probe_in_a_macro_argument_is_direct_and_rechecked() {
    let cache = direct_sandbox();
    let root = cache.path("call");
    let header = format!("#define ID(x) x\n#if ID(__has_include(<sub/opt.h>))\n{OPT_BRANCHES}");
    let source = "#include \"probe.h\"\nint p(void) { return OPT; }\n";
    project(
        &root,
        &[("inc/probe.h", header.as_str()), ("src/p.c", source)],
    );
    let args = ["-Iinc", "-c", "src/p.c", "-o", "p.o"];
    hit_twice(&cache, &root, "cc", &args);
    write(&root, "inc/sub/opt.h", "");
    is_a_right_miss(&cache, &root, &root, "cc", &args);
}

/// The first part of a pasted probe name in an argument: `-DPFX=__has_`, and a header that
/// pastes `PFX` and `include`.
#[test]
fn a_probe_name_part_in_an_argument_is_never_direct() {
    let header = format!(
        "#define CAT_I(a, b) a##b\n#define CAT(a, b) CAT_I(a, b)\n\
         #if CAT(PFX, include)(<opt.h>)\n{OPT_BRANCHES}"
    );
    probe_is_never_direct("argument", &header, &["-DPFX=__has_"]);
}
