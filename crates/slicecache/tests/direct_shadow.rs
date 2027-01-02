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

use common::cpp::{
    copy_tree, direct_hits, direct_sandbox, hit_twice, is_a_right_miss, plain_object, project,
    shadow_case, stat, write,
};
use std::path::Path;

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

/// `-Iinc1 -Iinc2`, `lib/a.h` and `lib/val.h` only in `inc2`, and no `inc1/lib` folder; a new
/// `inc1/lib/val.h`. A lookup checks the folder `inc1/lib` once for both names: with it, each
/// name is checked again.
#[test]
fn a_new_header_in_a_new_subfolder_of_an_earlier_dir_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("subfolder");
    let source = "#include \"lib/a.h\"\n#include \"lib/val.h\"\nint v(void) { return A + VAL; }\n";
    project(
        &root,
        &[
            ("inc2/lib/a.h", "#define A 1\n"),
            ("inc2/lib/val.h", "#define VAL 11\n"),
            ("src/s.c", source),
        ],
    );
    std::fs::create_dir_all(root.join("inc1")).unwrap();
    let args = ["-Iinc1", "-Iinc2", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        write(&root, "inc1/lib/val.h", "#define VAL 99999\n")
    });
}

/// As above, but `inc1/lib` is a file when the entry is written; then it becomes a folder with
/// `val.h` in it.
#[test]
fn a_file_in_an_earlier_dir_that_becomes_a_folder_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("file-to-folder");
    let source = "#include \"lib/val.h\"\nint v(void) { return VAL; }\n";
    project(
        &root,
        &[
            ("inc1/lib", "not a folder\n"),
            ("inc2/lib/val.h", "#define VAL 11\n"),
            ("src/s.c", source),
        ],
    );
    let args = ["-Iinc1", "-Iinc2", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, "cc", &args, || {
        std::fs::remove_file(root.join("inc1/lib")).unwrap();
        write(&root, "inc1/lib/val.h", "#define VAL 99999\n")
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

/// The deferred item of plan 13-08: as above, but both includes of `val.h` have a name that a
/// macro makes (`#include VAL_H`), so no scan of the text knows their name. The second one,
/// in `src/s.c`, is skipped by the guard. A new `src/val.h` comes first for it.
#[test]
fn a_new_header_beside_a_second_includer_of_a_computed_include_is_a_miss() {
    let cache = direct_sandbox();
    let root = cache.path("computed");
    let source = "#include \"a.h\"\n#include VAL_H\nint v(void) { return VAL + A; }\n";
    let header = "#pragma once\n#define VAL_H \"val.h\"\n#include VAL_H\n#define A 1\n";
    project(
        &root,
        &[
            ("inc/a.h", header),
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

/// A line of a raw string that looks like an include line of `-dI` is not one. Direct mode takes
/// the lines of `-dI` out of the preprocessed text, so such a line must still go into the key:
/// with `"aa.h"` changed to `"bb.h"`, the compile must not get the object of the old text.
#[test]
fn a_raw_string_line_like_an_include_stays_in_the_key() {
    let cache = direct_sandbox();
    let root = cache.path("raw");
    let source = |name: &str| {
        format!(
            "static const char *k = R\"(\n#include \"{name}\"\n)\";\nconst char *f() {{ return k; }}\n"
        )
    };
    project(&root, &[("src/s.cpp", source("aa.h").as_str())]);
    let args = ["-c", "src/s.cpp", "-o", "s.o"];
    let puts = stat(&cache, "puts");
    cache.cc(&root, "c++", &args);
    cache.wait_at_least("puts", puts + 1);
    write(&root, "src/s.cpp", &source("bb.h"));
    cache.cc(&root, "c++", &args);
    let object = std::fs::read(root.join("s.o")).unwrap();
    assert!(
        object == plain_object(&cache, &root, &root, "c++", &args),
        "the object of the old raw string came back"
    );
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

/// WR-04: a folder of the compiler's search list that did not exist at the `-E -v` run (GCC
/// and Clang leave it out of the list, as `/usr/local/include/x86_64-linux-gnu` on Debian).
/// The test compiler puts the folder `later` first in the list of every run, as a built-in
/// folder that the compile flags do not name. A header made there later is a miss.
#[test]
fn a_new_header_in_a_builtin_folder_that_was_missing_is_a_miss() {
    use std::os::unix::fs::PermissionsExt;
    let cache = direct_sandbox();
    let root = cache.path("missing");
    let source = "#include <val.h>\nint v(void) { return VAL; }\n";
    project(
        &root,
        &[("inc/val.h", "#define VAL 11\n"), ("src/s.c", source)],
    );
    let later = cache.path("later");
    let bin = cache.path("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let compiler = bin.join("cc");
    let script = format!("#!/bin/sh\nexec cc -I'{}' \"$@\"\n", later.display());
    std::fs::write(&compiler, script).unwrap();
    std::fs::set_permissions(&compiler, PermissionsExt::from_mode(0o755)).unwrap();
    common::cpp::warm_up(&compiler);
    let args = ["-Iinc", "-c", "src/s.c", "-o", "s.o"];
    shadow_case(&cache, &root, compiler.to_str().unwrap(), &args, || {
        write(&later, "val.h", "#define VAL 99999\n")
    });
}
