//! `__has_include` and `__has_include_next` probes in direct mode (D-17, D-08): a probe leaves
//! no line marker, and a negative probe is in no output, so the entry records each literal probe
//! with its answer and a hit checks it again, in system headers too.
//!
//! Each "no wrong hit" test: (1) the second compile is a direct hit (the positive control);
//! (2) the test makes or removes the probed header; (3) it compiles again: the direct-hit count
//! did not grow, `direct_misses_changed` grew, and the object equals a plain compile.
//!
//! A probe whose name the scan cannot read (an alias of `__has_include`, a name made by token
//! pasting, a probe in a macro body) means no direct mode for the compile: those cases use
//! `never_direct_after` of `common::cpp`.
//!
//! The direct mode is on (see [`direct_sandbox`]) and the verify mode is off.

mod common;

use common::cpp::{
    copy_tree, direct_hits, direct_sandbox, hit_twice, is_a_right_miss, never_direct_after,
    plain_object, positive_control, project, shadow_case, source, tree, write,
};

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
    let cache = direct_sandbox();
    let root = cache.path(name);
    tree(&root);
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

/// The deferred item of plan 13-07: `#define HAS __has_include` and then `#if HAS(<opt.h>)`.
#[test]
fn a_probe_through_a_macro_alias_is_never_direct() {
    let header = format!("#define HAS __has_include\n#if HAS(<opt.h>)\n{OPT_BRANCHES}");
    probe_is_never_direct("alias", &header, &[]);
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
