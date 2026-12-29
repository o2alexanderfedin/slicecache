//! The text rules of direct mode through the linked `sccache`: a file that the preprocessor
//! reads, but that its output does not name, must never give a direct hit. The rules scan the
//! text of the source and of each include (system headers too): a time macro (`__TIME__`,
//! `__DATE__`, `__TIMESTAMP__`), `#embed` and `__has_embed`, a `__has_include` whose name a
//! macro makes; and the preprocessed text for `.incbin`.
//!
//! Each "never direct" case uses `never_direct` of `common::cpp`: a positive control first,
//! then the trigger compiled twice with no new direct hit and the count of its rule grown by
//! 2. Where the case has an input (a data file, a header that a probe looks for), the input
//! changes between the two compiles, and the object must be the one of a plain compile.

mod common;

use common::cpp::{
    CppSandbox, direct_hits, direct_sandbox, embed_std, never_direct, never_direct_after,
    positive_control, reference_object, source, tree,
};
use std::path::Path;

/// The object `out` in `root` is the object of a plain compile of `args` (with no `-o`).
fn same_as_plain(cache: &CppSandbox, root: &Path, compiler: &str, args: &[&str], out: &str) {
    let got = std::fs::read(root.join(out)).unwrap();
    let wanted = reference_object(cache, root, compiler, args, "ref.o");
    assert!(
        got == wanted,
        "{args:?}: the object differs from a plain compile"
    );
}

/// D-09, D-18: each time macro, in the source and in an include, means no direct mode. A hit
/// would give the date or the time of the first compile.
#[test]
fn time_macros_are_never_direct_hits() {
    let cache = direct_sandbox();
    let root = cache.path("time");
    tree(&root);
    positive_control(&cache, &root);
    for (i, name) in ["__TIME__", "__DATE__", "__TIMESTAMP__"].iter().enumerate() {
        let src = format!("src/t{i}.c");
        let body = format!("const char *t{i}(void) {{ return {name}; }}\n");
        source(&root, &src, &body);
        let object = format!("t{i}.o");
        let args = ["-Iinc", "-c", &src, "-o", &object];
        never_direct(&cache, &root, "cc", &args, "time_macro");

        let header = format!("inc/stamp{i}.h");
        std::fs::write(root.join(&header), format!("#define STAMP{i} {name}\n")).unwrap();
        let src = format!("src/h{i}.c");
        let body =
            format!("#include \"stamp{i}.h\"\nconst char *h{i}(void) {{ return STAMP{i}; }}\n");
        source(&root, &src, &body);
        let object = format!("h{i}.o");
        let args = ["-Iinc", "-c", &src, "-o", &object];
        never_direct(&cache, &root, "cc", &args, "time_macro");
    }
}

/// D-08, D-17: `#embed` in the source and in an include, and `__has_embed` in an include. The
/// preprocessed text has the data as numbers and no line marker of the data file, so after a
/// change of the data a direct hit would give the old object. The language level is the first
/// one with `#embed` (`-std=c23`, or `-std=c2x` of older compilers); a compiler with no
/// `#embed` (GCC before 15) cannot read such a file, so it has nothing to cache: the test skips.
#[test]
fn embed_is_never_a_direct_hit() {
    let cache = direct_sandbox();
    let root = cache.path("embed");
    let Some(std) = embed_std(
        &cache,
        &cache.path("embed-check"),
        &["-std=c23", "-std=c2x"],
    ) else {
        eprintln!("skipped: cc has no #embed");
        return;
    };
    tree(&root);
    positive_control(&cache, &root);

    std::fs::write(root.join("src/data.bin"), "ABCD").unwrap();
    let body = "const unsigned char e[] = {\n#embed \"data.bin\"\n};\n\
                int e0(void) { return e[0] + CFG; }\n";
    source(&root, "src/e.c", body);
    let args = [std, "-Iinc", "-c", "src/e.c", "-o", "e.o"];
    let change = || std::fs::write(root.join("src/data.bin"), "WXYZ").unwrap();
    never_direct_after(&cache, &root, "cc", &args, "embed", change);
    same_as_plain(&cache, &root, "cc", &args[..4], "e.o");

    std::fs::write(root.join("inc/hdata.bin"), "ABCD").unwrap();
    let header = "static const unsigned char h[] = {\n#embed \"hdata.bin\"\n};\n";
    std::fs::write(root.join("inc/emb.h"), header).unwrap();
    let body = "#include \"emb.h\"\nint h0(void) { return h[0] + CFG; }\n";
    source(&root, "src/h.c", body);
    let args = [std, "-Iinc", "-c", "src/h.c", "-o", "h.o"];
    let change = || std::fs::write(root.join("inc/hdata.bin"), "WXYZ").unwrap();
    never_direct_after(&cache, &root, "cc", &args, "embed", change);
    same_as_plain(&cache, &root, "cc", &args[..4], "h.o");

    // `__has_embed` gives 2 (empty) or 1 (found), so an empty data file changes the object.
    std::fs::write(root.join("inc/pdata.bin"), "ABCD").unwrap();
    let header =
        "#if __has_embed(\"pdata.bin\") == 2\n#define EMPTY 1\n#else\n#define EMPTY 0\n#endif\n";
    std::fs::write(root.join("inc/hasemb.h"), header).unwrap();
    let body = "#include \"hasemb.h\"\nint p(void) { return EMPTY + CFG; }\n";
    source(&root, "src/p.c", body);
    let args = [std, "-Iinc", "-c", "src/p.c", "-o", "p.o"];
    let change = || std::fs::write(root.join("inc/pdata.bin"), "").unwrap();
    never_direct_after(&cache, &root, "cc", &args, "embed", change);
    same_as_plain(&cache, &root, "cc", &args[..4], "p.o");
}

/// A guard: LLVM headers write about `#embed` in comments. Only a directive counts, so such a
/// header keeps direct mode (a scan of the whole text would fail this test).
#[test]
fn a_comment_about_embed_keeps_direct_mode() {
    let cache = direct_sandbox();
    let root = cache.path("comment");
    tree(&root);
    let header = "/// Stores data related to a single #embed directive.\n#define DOC 1\n";
    std::fs::write(root.join("inc/doc.h"), header).unwrap();
    source(
        &root,
        "src/doc.c",
        "#include \"doc.h\"\nint doc(void) { return DOC + CFG; }\n",
    );
    let args = ["-Iinc", "-c", "src/doc.c", "-o", "doc.o"];
    let hits = direct_hits(&cache);
    cache.cc(&root, "cc", &args);
    cache.wait_at_least("direct_puts", 1);
    cache.cc(&root, "cc", &args);
    assert_eq!(
        direct_hits(&cache),
        hits + 1,
        "the second compile is a direct hit: {}",
        cache.stats()
    );
}

/// D-17: `.incbin` with a tab after it in inline `asm`, and `.incbin` with a macro operand in an
/// assembler file. The assembler reads the file, and no line marker names it. The normal path
/// caches such a compile too (a deferred bug), so only the counts are checked here.
#[test]
fn incbin_is_never_a_direct_hit() {
    let cache = direct_sandbox();
    let root = cache.path("incbin");
    tree(&root);
    positive_control(&cache, &root);
    std::fs::write(root.join("blob.bin"), "ABCD").unwrap();

    let body = "__asm__(\".data\\n.incbin\t\\\"blob.bin\\\"\\n.text\\n\");\n\
                int ib(void) { return CFG; }\n";
    source(&root, "src/ib.c", body);
    let args = ["-Iinc", "-c", "src/ib.c", "-o", "ib.o"];
    never_direct(&cache, &root, "cc", &args, "incbin");

    source(&root, "src/b.S", ".data\n.incbin BLOB\n");
    let args = ["-DBLOB=\"blob.bin\"", "-Iinc", "-c", "src/b.S", "-o", "b.o"];
    never_direct(&cache, &root, "cc", &args, "incbin");
}

/// D-17: a `__has_include` whose name a macro makes cannot be recorded, so no direct mode. The
/// header it probes for appears between the two compiles, which changes the object.
#[test]
fn a_non_literal_has_include_is_never_direct() {
    let cache = direct_sandbox();
    let root = cache.path("probe");
    tree(&root);
    positive_control(&cache, &root);
    let header = "#define HDR <opt.h>\n#if __has_include(HDR)\n#define OPT 7\n#else\n\
                  #define OPT 0\n#endif\n";
    std::fs::write(root.join("inc/probe.h"), header).unwrap();
    source(
        &root,
        "src/np.c",
        "#include \"probe.h\"\nint np(void) { return OPT + CFG; }\n",
    );
    let args = ["-Iinc", "-c", "src/np.c", "-o", "np.o"];
    let change = || std::fs::write(root.join("inc/opt.h"), "").unwrap();
    never_direct_after(&cache, &root, "cc", &args, "probe", change);
    same_as_plain(&cache, &root, "cc", &args[..3], "np.o");
}

/// The positive control of the text rules: C files with `<stdint.h>` and `<stdio.h>`, and C++
/// files with `<vector>` and `<cstdint>`, stay direct hits. Their headers have literal probes,
/// `#define __has_include(x) 0` and comments that name `__has_include`.
#[test]
fn system_headers_stay_direct() {
    let cache = direct_sandbox();
    let root = cache.path("system");
    tree(&root);
    for (i, (compiler, header, body)) in [
        ("cc", "stdint.h", "int64_t s(void) { return CFG; }\n"),
        (
            "cc",
            "stdio.h",
            "int s(void) { return printf(\"%d\", CFG); }\n",
        ),
        (
            "c++",
            "vector",
            "int s() { std::vector<int> v(CFG); return (int)v.size(); }\n",
        ),
        ("c++", "cstdint", "std::int64_t s() { return CFG; }\n"),
    ]
    .into_iter()
    .enumerate()
    {
        let extension = if compiler == "cc" { "c" } else { "cpp" };
        let src = format!("src/s{i}.{extension}");
        source(&root, &src, &format!("#include <{header}>\n{body}"));
        let object = format!("s{i}.o");
        let args = ["-Iinc", "-c", &src, "-o", &object];
        let (hits, puts) = (direct_hits(&cache), cache.stats()["direct_puts"].as_u64());
        cache.cc(&root, compiler, &args);
        cache.wait_at_least("direct_puts", puts.unwrap_or(0) + 1);
        cache.cc(&root, compiler, &args);
        assert_eq!(
            direct_hits(&cache),
            hits + 1,
            "<{header}> must stay a direct hit: {}",
            cache.stats()
        );
    }
    assert_eq!(cache.stats()["direct_misses_not_allowed"], 0);
}
