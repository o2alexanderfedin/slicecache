//! The `.d` file after a direct hit: it names the headers of this folder and the target of this
//! compile, also when the direct entry was made in another folder, and a direct hit that cannot
//! write it is a miss, never a failed build.
//!
//! The direct mode is on (see [`direct_sandbox`]) and the verify mode is off. Each source
//! includes a header, because the fork writes no direct entry for a file with no include. The
//! folder-two tests use a layout with no extra root and no generated header: such a header pins
//! the result to its folder (a deferred item of phase 13), and the guard test shows that this
//! case stays right.

mod common;

use common::cpp::{
    CppSandbox, copy_tree, direct_hits, direct_sandbox, holds, reference_object, sccache_count,
};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

/// Both spellings of a folder: as written, and with no symbolic link.
fn spellings(path: &Path) -> [String; 2] {
    [text(path), text(&std::fs::canonicalize(path).unwrap())]
}

/// `bytes` hold none of the spellings of `folder`.
fn names_none_of(bytes: &[u8], folder: &Path) {
    for spelling in spellings(folder) {
        assert!(!holds(bytes, &spelling), "it names {spelling}");
    }
}

/// `bytes` hold one of the spellings of `path`.
fn names(bytes: &[u8], path: &Path) -> bool {
    spellings(path).iter().any(|s| holds(bytes, s))
}

/// Run `program args` in `cwd` through the sandbox. It must pass. Returns stdout.
fn run(cache: &CppSandbox, cwd: &Path, program: &str, args: &[&str]) -> String {
    let out = cache.command(program, cwd).args(args).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{program} {args:?}: {stderr}");
    String::from_utf8(out.stdout).unwrap()
}

/// The text before the first `": "` of the `.d` file at `path`: its first target.
fn target(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let text = String::from_utf8(bytes).unwrap();
    let end = text
        .find(": ")
        .unwrap_or_else(|| panic!("no target in {text}"));
    text[..end].to_owned()
}

/// A project at `root`, with `.git` when `git`, whose `src/a.c` and `src/b.c` include
/// `inc/h.h` and `inc/g.h`. The headers hold no path text.
fn tree_with_headers(root: &Path, git: bool) {
    if git {
        std::fs::create_dir_all(root.join(".git")).unwrap();
    }
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("inc")).unwrap();
    std::fs::write(root.join("inc/h.h"), "#include \"g.h\"\n#define H 2\n").unwrap();
    std::fs::write(root.join("inc/g.h"), "#define G 3\n").unwrap();
    for name in ["a", "b"] {
        let text = format!("#include \"h.h\"\nint {name}(void) {{ return H + G; }}\n");
        std::fs::write(root.join(format!("src/{name}.c")), text).unwrap();
    }
}

/// The sources of [`tree_with_headers`], and their objects and `.d` files.
const OBJECTS: [&str; 2] = ["src/a.o", "src/b.o"];

/// A Makefile in tree with `-MD -MF`. The include folder is absolute, as CMake writes it, so
/// a `.d` names the headers of its folder.
fn makefile(root: &Path) {
    let makefile = format!(
        "CC = {} cc\nCFLAGS = -g -I$(CURDIR)/inc\nOBJS = {}\n\
         all: $(OBJS)\n%.o: %.c\n\t$(CC) $(CFLAGS) -MD -MF $@.d -c $< -o $@\n\
         -include $(OBJS:=.d)\n",
        env!("CARGO_BIN_EXE_sccache"),
        OBJECTS.join(" "),
    );
    std::fs::write(root.join("Makefile"), makefile).unwrap();
}

/// `make` in `root` with the variables `env`. It must pass.
fn make(cache: &CppSandbox, root: &Path, env: &[(&str, &str)]) {
    cache.ready("cc", root, env);
    let mut c = cache.command("make", root);
    let out = c.envs(env.iter().copied()).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "make in {root:?}: {stderr}");
}

/// True when `make -q all` in `root` finds nothing to do.
fn make_has_no_work(cache: &CppSandbox, root: &Path) -> bool {
    let status = cache.command("make", root).args(["-q", "all"]).status();
    status.unwrap().success()
}

/// Make the header `name` of `root` newer than each object, as an edit does, with no wait.
fn touch_header(root: &Path, name: &str) {
    let newest = OBJECTS
        .iter()
        .map(|o| std::fs::metadata(root.join(o)).unwrap().modified().unwrap())
        .max()
        .unwrap();
    let header = File::options().write(true).open(root.join(name)).unwrap();
    header
        .set_modified(newest + Duration::from_secs(10))
        .unwrap();
}

/// In tree with make: folder one, then folder two (a copy at another path), each with its own
/// `env`. Folder one stores a direct entry per source, and folder two must get both objects
/// from direct hits. Returns folder two.
fn make_in_two_folders(
    cache: &CppSandbox,
    git: bool,
    env: impl Fn(&Path) -> Vec<(String, String)>,
) -> PathBuf {
    let (one, two) = (cache.path("make/one"), cache.path("make/two"));
    tree_with_headers(&one, git);
    makefile(&one);
    copy_tree(&one, &two);
    let pairs = |root: &Path| env(root);
    let run_make = |root: &Path| {
        let env = pairs(root);
        let env: Vec<(&str, &str)> = env.iter().map(|(n, v)| (&**n, &**v)).collect();
        make(cache, root, &env);
    };
    run_make(&one);
    cache.wait_for("direct_puts", 2);
    let before = direct_hits(cache);
    run_make(&two);
    assert_eq!(
        direct_hits(cache),
        before + 2,
        "folder two gets direct hits"
    );
    two
}

/// Each `.d` of folder two names its headers and none of folder one.
fn depfiles_name_folder_two(cache: &CppSandbox, two: &Path) {
    for object in OBJECTS {
        let bytes = std::fs::read(two.join(format!("{object}.d"))).unwrap();
        names_none_of(&bytes, &cache.path("make/one"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(names(&bytes, &two.join("inc/h.h")), "{text}");
        assert!(names(&bytes, &two.join("inc/g.h")), "{text}");
        assert_eq!(target(&two.join(format!("{object}.d"))), object);
    }
}

#[test]
fn make_finds_no_work_after_a_direct_hit_in_another_folder() {
    let cache = direct_sandbox();
    if !cache.require_tool("make") {
        return;
    }
    let two = make_in_two_folders(&cache, true, |_| Vec::new());
    depfiles_name_folder_two(&cache, &two);
    assert!(make_has_no_work(&cache, &two), "make -q finds work");
    // A header that only the `.d` names: make must see its edit.
    touch_header(&two, "inc/g.h");
    assert!(
        !make_has_no_work(&cache, &two),
        "make -q finds no work after an edit of a header"
    );
}

#[test]
fn a_project_root_without_git_shares_direct_entries() {
    let cache = direct_sandbox();
    if !cache.require_tool("make") {
        return;
    }
    let root = |folder: &Path| vec![("SLICECACHE_PROJECT_ROOT".to_owned(), text(folder))];
    let two = make_in_two_folders(&cache, false, root);
    depfiles_name_folder_two(&cache, &two);
    assert!(make_has_no_work(&cache, &two), "make -q finds work");
}

#[test]
fn ninja_finds_no_work_after_a_direct_hit_in_another_folder() {
    let cache = direct_sandbox();
    if !cache.require_tool("ninja") {
        return;
    }
    // Out of tree as CMake makes it: `<clone>/proj` and `<clone>/build`, `deps = gcc`.
    let (one, two) = (cache.path("ninja/one"), cache.path("ninja/two"));
    tree_with_headers(&one.join("proj"), true);
    copy_tree(&one.join("proj"), &two.join("proj"));
    let mut before = 0;
    for clone in [&one, &two] {
        let (proj, build) = (text(&clone.join("proj")), clone.join("build"));
        std::fs::create_dir_all(&build).unwrap();
        let ninja = format!(
            "rule cc\n  command = {} cc -MD -MF $out.d -I{proj}/inc -g -c $in -o $out\n  \
             depfile = $out.d\n  deps = gcc\n\
             build a.o: cc {proj}/src/a.c\nbuild b.o: cc {proj}/src/b.c\n",
            env!("CARGO_BIN_EXE_sccache"),
        );
        std::fs::write(build.join("build.ninja"), ninja).unwrap();
        cache.ready("cc", &build, &[]);
        run(&cache, &build, "ninja", &[]);
        if clone == &one {
            cache.wait_for("direct_puts", 2);
            before = direct_hits(&cache);
        }
    }
    assert_eq!(
        direct_hits(&cache),
        before + 2,
        "folder two gets direct hits"
    );
    let build = two.join("build");
    let dry = run(&cache, &build, "ninja", &["-n"]);
    assert!(dry.contains("no work to do"), "{dry}");
    let deps = run(&cache, &build, "ninja", &["-t", "deps"]);
    for header in ["inc/h.h", "inc/g.h"] {
        assert!(
            names(deps.as_bytes(), &two.join("proj").join(header)),
            "{deps}"
        );
    }
    names_none_of(deps.as_bytes(), &one);
}

/// A project `<clone>/proj` (with `.git`) whose `src/u.c` includes `dep.h` of a dependency at
/// `<clone>/dep/include`, outside the project. `value` is the value that the header defines.
fn clone_with_outside_dep(clone: &Path, value: u32) {
    let proj = clone.join("proj");
    std::fs::create_dir_all(proj.join(".git")).unwrap();
    std::fs::create_dir_all(proj.join("src")).unwrap();
    std::fs::create_dir_all(clone.join("dep/include")).unwrap();
    let header = format!("#define DEP {value}\n");
    std::fs::write(clone.join("dep/include/dep.h"), header).unwrap();
    let source = "#include <dep.h>\nint u(void) { return DEP; }\n";
    std::fs::write(proj.join("src/u.c"), source).unwrap();
}

/// Guard: a header under an extra root pins the direct entry to its folder. Folder two, whose
/// copy of the header differs, must get its own object, never the one of folder one. A direct
/// hit there is not asked for (a deferred item of phase 13).
#[test]
fn a_header_under_an_extra_root_stays_right_in_another_folder() {
    let cache = direct_sandbox();
    let (one, two) = (cache.path("one"), cache.path("two"));
    clone_with_outside_dep(&one, 1);
    clone_with_outside_dep(&two, 2);
    let compile = |clone: &Path| {
        let dep = text(&clone.join("dep"));
        let include = format!("-I{dep}/include");
        let args = [include.as_str(), "-c", "src/u.c", "-o", "u.o"];
        let proj = clone.join("proj");
        cache.ready("cc", &proj, &[]);
        let mut c = cache.command(env!("CARGO_BIN_EXE_sccache"), &proj);
        c.arg("cc").args(args).env("SLICECACHE_EXTRA_ROOTS", &dep);
        let out = c.output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        let object = std::fs::read(proj.join("u.o")).unwrap();
        let wanted = reference_object(&cache, &proj, "cc", &args[..3], "ref.o");
        assert!(object == wanted, "the object of {clone:?} is not its own");
    };
    compile(&one);
    cache.wait_for("direct_puts", 1);
    compile(&one);
    compile(&two);
    compile(&two);
}

/// An in-tree project at `root` with `.git` and the header `inc/t.h`, and a source
/// `src/<name>.c` for each of `names` that includes it.
fn tree_with_sources(root: &Path, names: &[&str]) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("inc")).unwrap();
    std::fs::write(root.join("inc/t.h"), "#define T 5\n").unwrap();
    for name in names {
        let text = format!("#include \"t.h\"\nint {name}(void) {{ return T; }}\n");
        std::fs::write(root.join(format!("src/{name}.c")), text).unwrap();
    }
}

/// Guard: after a direct hit, the `.d` is not newer than the object, so a build tool that
/// sees the object also sees its `.d`.
#[test]
fn the_depfile_is_written_before_the_object() {
    let cache = direct_sandbox();
    let root = cache.path("order");
    tree_with_sources(&root, &["o"]);
    let args = ["-Iinc", "-MD", "-MF", "o.d", "-c", "src/o.c", "-o", "o.o"];
    cache.cc(&root, "cc", &args);
    cache.wait_for("direct_puts", 1);
    std::fs::remove_file(root.join("o.o")).unwrap();
    std::fs::remove_file(root.join("o.d")).unwrap();
    let before = direct_hits(&cache);
    cache.cc(&root, "cc", &args);
    assert_eq!(direct_hits(&cache), before + 1, "a direct hit");
    let mtime = |name: &str| {
        std::fs::metadata(root.join(name))
            .unwrap()
            .modified()
            .unwrap()
    };
    assert!(
        mtime("o.d") <= mtime("o.o"),
        "the .d is newer than the object"
    );
}

/// Each pair of compiles uses the same flag names and other values, so the second one is a
/// direct hit (also when the names of the dependency flags are in the direct key). The `.d` of
/// the second one names its own target: the `-o` path, the `-MT` value as written, or the
/// `-MQ` value quoted for make.
#[test]
fn the_depfile_names_this_target_after_a_direct_hit() {
    let cache = direct_sandbox();
    let root = cache.path("target");
    tree_with_sources(&root, &["x", "y", "z"]);
    let pairs: [([&str; 8], [&str; 8], &str, &str); 3] = [
        (
            ["-MD", "-MF", "a.d", "-o", "a.o", "-c", "src/x.c", "-Iinc"],
            ["-MD", "-MF", "b.d", "-o", "b.o", "-c", "src/x.c", "-Iinc"],
            "b.d",
            "b.o",
        ),
        (
            [
                "-MD", "-MF", "c.d", "-MT", "first.o", "-c", "src/y.c", "-Iinc",
            ],
            [
                "-MD", "-MF", "d.d", "-MT", "custom.o", "-c", "src/y.c", "-Iinc",
            ],
            "d.d",
            "custom.o",
        ),
        (
            [
                "-MD", "-MF", "e.d", "-MQ", "first.o", "-c", "src/z.c", "-Iinc",
            ],
            [
                "-MD", "-MF", "f.d", "-MQ", "q$x.o", "-c", "src/z.c", "-Iinc",
            ],
            "f.d",
            "q$$x.o",
        ),
    ];
    for (n, (first, second, depfile, wanted)) in pairs.iter().enumerate() {
        cache.cc(&root, "cc", first);
        cache.wait_for("direct_puts", n as u64 + 1);
        let before = direct_hits(&cache);
        cache.cc(&root, "cc", second);
        assert_eq!(
            direct_hits(&cache),
            before + 1,
            "{second:?} is a direct hit"
        );
        assert_eq!(target(&root.join(depfile)), *wanted, "{second:?}");
    }
}

/// `-MMD -MP` with no `-MF`: the compiler writes `<object>.d`, and a direct hit must too.
#[test]
fn an_implicit_depfile_is_written_on_a_direct_hit() {
    let cache = direct_sandbox();
    let root = cache.path("implicit");
    tree_with_sources(&root, &["w"]);
    let args = ["-Iinc", "-MMD", "-MP", "-c", "src/w.c", "-o", "w.o"];
    cache.cc(&root, "cc", &args);
    assert_eq!(target(&root.join("w.d")), "w.o");
    cache.wait_for("direct_puts", 1);
    std::fs::remove_file(root.join("w.d")).unwrap();
    let before = direct_hits(&cache);
    cache.cc(&root, "cc", &args);
    assert_eq!(direct_hits(&cache), before + 1, "a direct hit");
    assert_eq!(target(&root.join("w.d")), "w.o");
}

/// A result stored by a compile with no dependency flags has no `.d`. A compile that wants
/// one has other dependency flags, so another direct key (plan 13-04), but the same normal
/// key: the preprocessor writes its `.d`, the normal hit gives the object, and its direct entry
/// names that result. The next such compile reaches the result through that direct entry:
/// that is a cache miss and a compile, never a failed build, and the compile after it gets a
/// `.d` from the cache. Both find their direct entry, so both count as direct hits (the
/// preprocessor did not run; see the table of the counts in docs/cpp.md).
#[test]
fn a_result_without_a_depfile_is_a_miss_not_a_failed_build() {
    let cache = direct_sandbox();
    let root = cache.path("nodep");
    tree_with_sources(&root, &["m"]);
    cache.cc(&root, "cc", &["-Iinc", "-c", "src/m.c", "-o", "m.o"]);
    cache.wait_for("direct_puts", 1);
    let with_depfile = ["-Iinc", "-c", "src/m.c", "-o", "m.o", "-MD", "-MF", "m.d"];
    // `cc` asserts that each compile exits with 0.
    cache.cc(&root, "cc", &with_depfile);
    assert_eq!(target(&root.join("m.d")), "m.o");
    cache.wait_for("direct_puts", 2);

    std::fs::remove_file(root.join("m.d")).unwrap();
    let puts = cache.stats()["puts"].as_u64().unwrap();
    let before = direct_hits(&cache);
    let misses = sccache_count(&cache, "cache_misses");
    cache.cc(&root, "cc", &with_depfile);
    assert_eq!(
        direct_hits(&cache),
        before + 1,
        "the direct entry was found"
    );
    assert_eq!(
        sccache_count(&cache, "cache_misses"),
        misses + 1,
        "a result without a .d is a cache miss"
    );
    assert_eq!(target(&root.join("m.d")), "m.o");
    // The compile stores its result, now with the `.d`.
    cache.wait_at_least("puts", puts + 1);

    std::fs::remove_file(root.join("m.d")).unwrap();
    cache.cc(&root, "cc", &with_depfile);
    assert_eq!(direct_hits(&cache), before + 2, "a direct hit");
    assert_eq!(
        sccache_count(&cache, "cache_misses"),
        misses + 1,
        "and a cache hit"
    );
    assert_eq!(target(&root.join("m.d")), "m.o");
}
