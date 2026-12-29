//! A new header that shadows an old one in the search path must not give a direct hit (D-06,
//! sccache #3110 and #2863): after a direct hit, a new file of the same name in an earlier folder
//! of the search path makes the next compile a miss, and its object is the one of a compile
//! without the cache.
//!
//! Each "no wrong hit" test: (1) the second compile is a direct hit (the positive control);
//! (2) the test makes the shadowing header; (3) it compiles again: the direct-hit count did not
//! grow, `direct_misses_changed` grew, and the object equals a plain compile. The guards show
//! that system headers, `#include_next` and folder sharing keep their direct hits.
//!
//! The direct mode is on (see [`direct_sandbox`]) and the verify mode is off. Each source
//! includes a header, because the fork writes no direct entry for a file with no include.

mod common;

use common::cpp::{CppSandbox, copy_tree, direct_hits, direct_sandbox, prefix_maps};
use std::path::Path;

/// The stat `name` of the store, 0 before the server has one.
fn stat(cache: &CppSandbox, name: &str) -> u64 {
    cache.stats()[name].as_u64().unwrap_or(0)
}

/// Write `text` to `root/name`, with its folders.
fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A project at `root` with `.git` and the given files.
fn project(root: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (name, text) in files {
        write(root, name, text);
    }
}

/// Compile `args` with `compiler` in `cwd` twice; the second compile must be a direct hit.
fn hit_twice(cache: &CppSandbox, cwd: &Path, compiler: &str, args: &[&str]) {
    let (hits, puts) = (direct_hits(cache), stat(cache, "direct_puts"));
    cache.cc(cwd, compiler, args);
    cache.wait_at_least("direct_puts", puts + 1);
    cache.cc(cwd, compiler, args);
    assert_eq!(
        direct_hits(cache),
        hits + 1,
        "{args:?}: the second compile is a direct hit"
    );
}

/// The object of a plain compile in `cwd` (no cache) of `args` without its `-o <out>`, with the
/// path maps of slicecache for the project `root`.
fn plain_object(
    cache: &CppSandbox,
    cwd: &Path,
    root: &Path,
    compiler: &str,
    args: &[&str],
) -> Vec<u8> {
    let mut c = cache.command(compiler, cwd);
    c.args(&args[..args.len() - 2])
        .args(prefix_maps(root))
        .args(["-o", "ref.o"]);
    let done = c.output().unwrap();
    let stderr = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{compiler} {args:?}: {stderr}");
    std::fs::read(cwd.join("ref.o")).unwrap()
}

/// The compile of `args` (which end with `-o <out>`) in `cwd` is not a direct hit, it counts as a
/// changed miss, and its object equals a plain compile.
fn is_a_right_miss(cache: &CppSandbox, cwd: &Path, root: &Path, compiler: &str, args: &[&str]) {
    let (hits, changed) = (direct_hits(cache), stat(cache, "direct_misses_changed"));
    cache.cc(cwd, compiler, args);
    assert_eq!(
        direct_hits(cache),
        hits,
        "{args:?}: a shadowed header must not give a direct hit"
    );
    cache.wait_at_least("direct_misses_changed", changed + 1);
    let got = std::fs::read(cwd.join(args[args.len() - 1])).unwrap();
    let wanted = plain_object(cache, cwd, root, compiler, args);
    assert!(
        got == wanted,
        "{args:?}: the object differs from a plain compile"
    );
}

/// A direct hit in `root`, then `shadow` makes a new header, then a right miss.
fn shadow_case(
    cache: &CppSandbox,
    root: &Path,
    compiler: &str,
    args: &[&str],
    shadow: impl FnOnce(),
) {
    hit_twice(cache, root, compiler, args);
    shadow();
    is_a_right_miss(cache, root, root, compiler, args);
}

const VAL_SOURCE: &str = "#include \"val.h\"\nint v(void) { return VAL; }\n";

/// sccache #3110: `-Iinc1 -Iinc2`, `val.h` only in `inc2`; a new `inc1/val.h`.
#[test]
fn a_new_header_in_an_earlier_dir_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("earlier");
    project(
        &root,
        &[("inc2/val.h", "#define VAL 11\n"), ("src/s.c", VAL_SOURCE)],
    );
    std::fs::create_dir_all(root.join("inc1")).unwrap();
    let args = ["-Iinc1", "-Iinc2", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "inc1/val.h", "#define VAL 99999\n")
    });
}

/// `#include "val.h"` found through `-Iinc`; a new `val.h` beside the source.
#[test]
fn a_new_header_beside_the_source_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("beside");
    project(
        &root,
        &[("inc/val.h", "#define VAL 11\n"), ("src/s.c", VAL_SOURCE)],
    );
    let args = ["-Iinc", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "src/val.h", "#define VAL 22\n")
    });
}

/// The CMake layout: absolute paths, and the source folder is also a later `-I` folder.
/// `#include <val.h>` is found in `src`; a new `inc1/val.h` comes first.
#[test]
fn a_shadow_before_the_source_folder_dir_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("cmake");
    let source = "#include <val.h>\nint v(void) { return VAL; }\n";
    project(
        &root,
        &[("src/val.h", "#define VAL 11\n"), ("src/s.c", source)],
    );
    std::fs::create_dir_all(root.join("inc1")).unwrap();
    let text = |name: &str| root.join(name).to_str().unwrap().to_owned();
    let (inc1, src, input) = (
        format!("-I{}", text("inc1")),
        format!("-I{}", text("src")),
        text("src/s.c"),
    );
    let args = [
        inc1.as_str(),
        src.as_str(),
        "-c",
        input.as_str(),
        "-o",
        "s.o",
    ];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "inc1/val.h", "#define VAL 33\n")
    });
}

/// Nested `-I` folders: `-Iinc -Iinc/sub`, `#include "x.h"` found in `inc/sub`; a new `inc/x.h`.
#[test]
fn a_shadow_in_a_parent_include_dir_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("nested");
    let source = "#include \"x.h\"\nint v(void) { return X; }\n";
    project(
        &root,
        &[("inc/sub/x.h", "#define X 11\n"), ("src/s.c", source)],
    );
    let args = ["-Iinc", "-Iinc/sub", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "inc/x.h", "#define X 44\n")
    });
}

/// `-Imissing -Iinc`: the compiler leaves `missing` out of its search list while it does not
/// exist. A new `missing/val.h` comes first.
#[test]
fn a_new_header_in_a_missing_include_dir_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("missing");
    project(
        &root,
        &[("inc/val.h", "#define VAL 11\n"), ("src/s.c", VAL_SOURCE)],
    );
    let args = ["-Imissing", "-Iinc", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "missing/val.h", "#define VAL 55\n")
    });
}

/// `-isystem sys1 -isystem sys2`, `sys.h` only in `sys2`; a new `sys1/sys.h`.
#[test]
fn a_new_system_header_in_an_earlier_isystem_dir_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("isystem");
    let source = "#include <sys.h>\nint v(void) { return SYS; }\n";
    project(
        &root,
        &[("sys2/sys.h", "#define SYS 11\n"), ("src/s.c", source)],
    );
    std::fs::create_dir_all(root.join("sys1")).unwrap();
    let args = [
        "-isystem", "sys1", "-isystem", "sys2", "-c", "src/s.c", "-o", "s.o",
    ];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "sys1/sys.h", "#define SYS 66\n")
    });
}

/// D-22: a user folder comes before the folder of a system header. `#include <stdio.h>` with
/// `-Iinc`; a new `inc/stdio.h` includes the real one and defines `SHADOWED`. Only the sandbox
/// is written.
#[test]
fn a_user_header_that_shadows_a_system_header_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("system");
    let source = "#include <stdio.h>\n#ifndef SHADOWED\n#define SHADOWED 0\n#endif\n\
                  int v(void) { return SHADOWED; }\n";
    project(&root, &[("src/s.c", source)]);
    std::fs::create_dir_all(root.join("inc")).unwrap();
    let args = ["-Iinc", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        let header = "#include_next <stdio.h>\n#define SHADOWED 1\n";
        write(&root, "inc/stdio.h", header)
    });
}

/// A forced include (`-include cfg.h`) is searched in the working folder first: a new `./cfg.h`
/// after a direct hit with `cfg.h` only in `inc`.
#[test]
fn a_new_forced_include_in_the_working_folder_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("forced");
    let source = "int v(void) { return CFG; }\n";
    project(
        &root,
        &[("inc/cfg.h", "#define CFG 11\n"), ("src/s.c", source)],
    );
    let args = ["-include", "cfg.h", "-Iinc", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "cfg.h", "#define CFG 77\n")
    });
}

/// A guarded header read a second time leaves no line marker. `src/s.c` includes `a.h` (in
/// `inc`), which includes `"val.h"` (found beside it), then includes `"val.h"` itself (found
/// through `-Iinc`, but the guard stops the read). A new `src/val.h` comes first for the second
/// include.
#[test]
fn a_new_header_beside_a_second_includer_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("second");
    let source = "#include \"a.h\"\n#include \"val.h\"\nint v(void) { return VAL + A; }\n";
    project(
        &root,
        &[
            ("inc/a.h", "#pragma once\n#include \"val.h\"\n#define A 1\n"),
            ("inc/val.h", "#pragma once\n#define VAL 11\n"),
            ("src/s.c", source),
        ],
    );
    let args = ["-Iinc", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(
            &root,
            "src/val.h",
            "#pragma once\n#undef VAL\n#define VAL 99\n",
        )
    });
}

/// `#include "../inc/g.h"` and then `#include <g.h>` (through `-I<abs>/inc`, after `-Iinc0`)
/// name one file. Unguarded, the second read has a line marker with the first spelling
/// (`src/../inc/g.h`); guarded, it has none. A new `inc0/g.h` comes first for the second include.
#[test]
fn a_shadow_of_a_second_spelling_is_a_miss() {
    for guard in ["", "#pragma once\n"] {
        // A server per case: the entry that the miss of one case writes later must not count
        // as the entry of the next case.
        let cache = direct_sandbox();
        let root = cache.path("spelling");
        let source = "#include \"../inc/g.h\"\n#include <g.h>\nint v(void) { return G; }\n";
        let header = format!("{guard}#define G 11\n");
        project(&root, &[("inc/g.h", header.as_str()), ("src/s.c", source)]);
        std::fs::create_dir_all(root.join("inc0")).unwrap();
        let inc = format!("-I{}", root.join("inc").display());
        let args = ["-Iinc0", inc.as_str(), "-c", "src/s.c", "-o", "s.o"];
        shadow_case(&cache, &root, "cc", &args, || {
            write(&root, "inc0/g.h", "#undef G\n#define G 22\n")
        });
    }
}

/// sccache #2863 form: folder one builds; folder two is a copy plus an extra `inc1/val.h`.
/// Folder two must not get the object of folder one.
#[test]
fn another_folder_with_a_shadowing_header_misses() {
    let cache = direct_sandbox();
    let (one, two) = (cache.path("fold/one"), cache.path("fold/two"));
    project(
        &one,
        &[("inc2/val.h", "#define VAL 11\n"), ("src/s.c", VAL_SOURCE)],
    );
    std::fs::create_dir_all(one.join("inc1")).unwrap();
    let args = ["-Iinc1", "-Iinc2", "-c", "src/s.c", "-o", "s.o"];
    hit_twice(&cache, &one, "cc", &args);
    copy_tree(&one, &two);
    write(&two, "inc1/val.h", "#define VAL 88\n");
    is_a_right_miss(&cache, &two, &two, "cc", &args);
}

/// The deferred item of plan 13-04: two clones, each `<clone>/proj` (with `.git`), the build
/// folder `<clone>/build` and `<clone>/inc/h.h` outside the project, with another value in each.
/// `cc -I../inc -c <clone>/proj/src/x.c` in `<clone>/build`: the compile in clone two must not
/// get the object of clone one.
#[test]
fn a_relative_include_outside_the_project_is_not_shared_between_clones() {
    let cache = direct_sandbox();
    let source = "#include \"h.h\"\nint x(void) { return H; }\n";
    let clones = [cache.path("clones/c1"), cache.path("clones/c2")];
    for (clone, value) in clones.iter().zip([1, 2]) {
        project(&clone.join("proj"), &[("src/x.c", source)]);
        write(clone, "inc/h.h", &format!("#define H {value}\n"));
        std::fs::create_dir_all(clone.join("build")).unwrap();
    }
    let input = |clone: &Path| clone.join("proj/src/x.c").to_str().unwrap().to_owned();
    let (one, two) = (&clones[0], &clones[1]);
    let input_one = input(one);
    let args = ["-I../inc", "-c", input_one.as_str(), "-o", "x.o"];
    hit_twice(&cache, &one.join("build"), "cc", &args);

    let input_two = input(two);
    let args = ["-I../inc", "-c", input_two.as_str(), "-o", "x.o"];
    let (build, hits) = (two.join("build"), direct_hits(&cache));
    cache.cc(&build, "cc", &args);
    assert_eq!(
        direct_hits(&cache),
        hits,
        "clone two must not get a direct hit"
    );
    let got = std::fs::read(build.join("x.o")).unwrap();
    let wanted = plain_object(&cache, &build, &two.join("proj"), "cc", &args);
    assert!(got == wanted, "clone two got another object than its own");
}

/// `<cstdint>` reaches `stdint.h` through `#include_next` in libc++. The second compile is a
/// direct hit (no false miss).
#[test]
fn include_next_still_hits() {
    let cache = direct_sandbox();
    let root = cache.path("next");
    let source = "#include <cstdint>\nint v() { return INT8_MAX; }\n";
    project(&root, &[("src/s.cpp", source)]);
    let args = ["-c", "src/s.cpp", "-o", "s.o"];
    hit_twice(&cache, &root, "c++", &args);
}

/// The stop condition of the plan: C `<stdint.h>`, C `<stdio.h>` and C++ `<vector>` stay
/// direct hits with the shadow check on.
#[test]
fn system_headers_still_hit_with_the_shadow_check() {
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
    ];
    project(&root, &files);
    for (compiler, input, out) in [
        ("cc", "src/i.c", "i.o"),
        ("cc", "src/o.c", "o.o"),
        ("c++", "src/v.cpp", "v.o"),
    ] {
        hit_twice(&cache, &root, compiler, &["-Iinc", "-c", input, "-o", out]);
    }
}

/// The in-tree flow of plan 13-02 in two folders: folder two (a copy) still gets direct hits.
#[test]
fn direct_hits_in_another_folder_still_work() {
    let cache = direct_sandbox();
    let (one, two) = (cache.path("share/one"), cache.path("share/two"));
    project(
        &one,
        &[("inc2/val.h", "#define VAL 11\n"), ("src/s.c", VAL_SOURCE)],
    );
    std::fs::create_dir_all(one.join("inc1")).unwrap();
    let args = ["-Iinc1", "-Iinc2", "-c", "src/s.c", "-o", "s.o"];
    hit_twice(&cache, &one, "cc", &args);
    copy_tree(&one, &two);
    let hits = direct_hits(&cache);
    cache.cc(&two, "cc", &args);
    assert_eq!(
        direct_hits(&cache),
        hits + 1,
        "folder two gets a direct hit"
    );
    let got = std::fs::read(two.join("s.o")).unwrap();
    assert!(got == plain_object(&cache, &two, &two, "cc", &args));
}
