//! C and C++ compiles through the program `sccache`.

mod common;

use common::cpp::{CppSandbox, copy_tree, holds, required};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

/// A C file whose function returns its own path.
const NAMES_ITS_PATH: &str = "const char *w(void) { return __FILE__; }\n";

/// A clone with an empty `.git` folder and `src/w.c`.
fn clone_with_git(root: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/w.c"), NAMES_ITS_PATH).unwrap();
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

/// Both spellings of a folder: as written, and with no symbolic link.
fn spellings(path: &Path) -> [String; 2] {
    [text(path), text(&std::fs::canonicalize(path).unwrap())]
}

#[test]
fn a_second_clone_gets_a_c_file_that_names_its_path() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("two"));
    clone_with_git(&one);
    copy_tree(&one, &two);
    let compile = |root: &Path| {
        let source = text(&root.join("src/w.c"));
        cache.cc(root, "cc", &["-g", "-c", &source, "-o", "w.o"]);
    };
    compile(&one);
    cache.wait_for("puts", 1);
    compile(&two);
    cache.wait_for("hits", 1);
    let object = std::fs::read(two.join("w.o")).unwrap();
    assert!(holds(&object, "./src/w.c"));
    for spelling in spellings(&one) {
        assert!(!holds(&object, &spelling), "w.o names {spelling}");
    }
}

/// A clone with an empty `.git` folder and a C and a C++ file.
fn clone_with_c_and_cxx(root: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("x.c"), "int x(void) { return 1; }\n").unwrap();
    std::fs::write(root.join("y.cpp"), "int y() { return 2; }\n").unwrap();
}

#[test]
fn the_same_input_twice_is_a_hit() {
    let cache = CppSandbox::new();
    let root = cache.path("p");
    clone_with_c_and_cxx(&root);
    let mut compilers = vec![("cc", "c"), ("c++", "cpp")];
    for compiler in ["clang", "gcc"] {
        if cache.require_tool(compiler) {
            compilers.push((compiler, "c"));
        }
    }
    for (n, (compiler, extension)) in compilers.iter().enumerate() {
        // Each its own source, because `cc`, `clang` and `gcc` can be one compiler.
        let source = format!("s{n}.{extension}");
        let text = format!("int s{n}(void) {{ return {n}; }}\n");
        std::fs::write(root.join(&source), text).unwrap();
        let object = format!("{n}.o");
        cache.cc(&root, compiler, &["-c", &source, "-o", &object]);
        cache.wait_for("puts", n as u64 + 1);
        cache.cc(&root, compiler, &["-c", &source, "-o", &object]);
        cache.wait_for("hits", n as u64 + 1);
    }
}

#[test]
fn a_compile_never_reaches_another_sccache() {
    let mut cache = CppSandbox::new();
    let other = cache.path("other.sock");
    cache.env("SCCACHE_SERVER_PORT", "4226");
    cache.env("SCCACHE_SERVER_UDS", &other);
    let root = cache.path("p");
    clone_with_c_and_cxx(&root);
    cache.cc(&root, "cc", &["-c", "x.c", "-o", "x.o"]);
    cache.wait_for("puts", 1);
    assert!(!other.exists());
    assert!(!cache.path("sccache-dir").exists());
}

fn connects(socket: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(socket).is_ok()
}

#[test]
fn teardown_leaves_nothing_listening() {
    let mut cache = CppSandbox::new();
    let root = cache.path("p");
    clone_with_c_and_cxx(&root);
    cache.cc(&root, "cc", &["-c", "x.c", "-o", "x.o"]);
    cache.wait_for("puts", 1);
    let sockets = [cache.server_socket(), cache.store().join("daemon.sock")];
    for socket in &sockets {
        assert!(connects(socket), "{socket:?} does not accept");
    }
    for (command, status) in cache.stop() {
        assert!(status.success(), "{command}: {status}");
    }
    for socket in &sockets {
        assert!(!connects(socket), "{socket:?} still accepts");
    }
    let lock = std::fs::File::open(cache.store().join("daemon.lock")).unwrap();
    lock.try_lock().unwrap();
}

#[test]
fn ccache_stays_in_the_sandbox() {
    let cache = CppSandbox::new();
    if !cache.require_tool("ccache") {
        return;
    }
    let help = cache
        .command("ccache", &cache.path(""))
        .arg("--help")
        .output();
    if !String::from_utf8_lossy(&help.unwrap().stdout).contains("--stop-storage-helpers") {
        assert!(
            !required("ccache"),
            "this ccache has no --stop-storage-helpers (4.13 or newer has it), and \
             SLICECACHE_TEST_REQUIRE_TOOLS requires ccache"
        );
        eprintln!("skipped: this ccache has no --stop-storage-helpers");
        return;
    }
    let mut cache = cache.with_ccache();
    let root = cache.path("p");
    clone_with_c_and_cxx(&root);
    let mut ccache = cache.command("ccache", &root);
    let out = ccache
        .args(["cc", "-c", "x.c", "-o", "x.o"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let files = std::fs::read_dir(cache.path("ccache")).unwrap().count();
    assert!(files > 0, "ccache wrote nothing in the sandbox");
    let statuses = cache.stop();
    let helpers = statuses
        .iter()
        .find(|(c, _)| c.contains("--stop-storage-helpers"));
    assert!(helpers.expect("teardown stops the helpers").1.success());
}

/// `sccache cc <args>` in `cwd`, with more variables for this compile only. It must pass.
fn compile_with(cache: &CppSandbox, cwd: &Path, args: &[&str], env: &[(&str, &str)]) {
    let mut c = cache.command(env!("CARGO_BIN_EXE_sccache"), cwd);
    c.arg("cc").args(args).envs(env.iter().copied());
    let out = c.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `sccache cc -g -c <proj>/src/w.c -o w.o` in `<clone>/build`, a build folder beside the
/// project `<clone>/proj`. Returns the object.
fn build_out_of_tree(cache: &CppSandbox, clone: &Path, env: &[(&str, &str)]) -> Vec<u8> {
    let build = clone.join("build");
    std::fs::create_dir_all(&build).unwrap();
    let source = text(&clone.join("proj/src/w.c"));
    compile_with(cache, &build, &["-g", "-c", &source, "-o", "w.o"], env);
    std::fs::read(build.join("w.o")).unwrap()
}

/// A project with `src/w.c` at `<clone>/proj`, with or without `.git`.
fn out_of_tree_clone(clone: &Path, git: bool) {
    let proj = clone.join("proj");
    std::fs::create_dir_all(proj.join("src")).unwrap();
    std::fs::write(proj.join("src/w.c"), NAMES_ITS_PATH).unwrap();
    if git {
        std::fs::create_dir_all(proj.join(".git")).unwrap();
    }
}

/// `object` holds none of the spellings of `folder`.
fn names_none_of(object: &[u8], folder: &Path) {
    for spelling in spellings(folder) {
        assert!(!holds(object, &spelling), "the object names {spelling}");
    }
}

#[test]
fn an_out_of_tree_build_beside_the_clone_is_shared() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("two"));
    out_of_tree_clone(&one, true);
    out_of_tree_clone(&two, true);
    build_out_of_tree(&cache, &one, &[]);
    cache.wait_for("puts", 1);
    let object = build_out_of_tree(&cache, &two, &[]);
    cache.wait_for("hits", 1);
    assert!(holds(&object, "./src/w.c"));
    names_none_of(&object, &one.join("proj"));
    names_none_of(&object, &one.join("build"));
    names_none_of(&object, &one);
}

#[test]
fn a_root_with_two_spellings_is_shared() {
    let cache = CppSandbox::new();
    let one_real = cache.path("real/one");
    clone_with_git(&one_real);
    std::fs::write(
        one_real.join("src/v.c"),
        "const char *v(void) { return __FILE__; }\n",
    )
    .unwrap();
    // Clone two is a copy in the real spelling of the sandbox: one spelling on each system.
    let two = std::fs::canonicalize(cache.path("")).unwrap().join("two");
    copy_tree(&one_real, &two);
    std::os::unix::fs::symlink(cache.path("real"), cache.path("link")).unwrap();
    let one = cache.path("link/one");
    let compile = |root: &Path, pwd: &[(&str, &str)]| {
        let w = text(&root.join("src/w.c"));
        compile_with(&cache, root, &["-g", "-c", &w, "-o", "w.o"], pwd);
        compile_with(&cache, root, &["-g", "-c", "src/v.c", "-o", "v.o"], pwd);
    };
    // As a shell sets it in the link spelling of the folder.
    compile(&one, &[("PWD", &text(&one))]);
    cache.wait_for("puts", 2);
    compile(&two, &[]);
    cache.wait_for("hits", 2);
    for object in ["w.o", "v.o"] {
        for clone in [&one, &two] {
            let bytes = std::fs::read(clone.join(object)).unwrap();
            names_none_of(&bytes, &one);
            names_none_of(&bytes, &one_real);
            names_none_of(&bytes, &two);
        }
    }
    let w = std::fs::read(two.join("w.o")).unwrap();
    assert!(holds(&w, "./src/w.c"));
}

/// A clone `<clone>` with `.git` and `src/w.c`, whose `build` folder is a link to `scratch`,
/// a folder outside the clone.
fn clone_with_linked_build(clone: &Path, scratch: &Path) {
    clone_with_git(clone);
    std::fs::create_dir_all(scratch).unwrap();
    std::os::unix::fs::symlink(scratch, clone.join("build")).unwrap();
}

#[test]
fn a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("two"));
    let (scratch_one, scratch_two) = (cache.path("scratch/one"), cache.path("scratch/two"));
    clone_with_linked_build(&one, &scratch_one);
    clone_with_linked_build(&two, &scratch_two);
    let compile = |clone: &Path| {
        let build = clone.join("build");
        let source = text(&clone.join("src/w.c"));
        // As a shell in the build folder sets it: the link spelling.
        let pwd = [("PWD", text(&build))];
        let pwd = pwd
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .collect::<Vec<_>>();
        compile_with(&cache, &build, &["-g", "-c", &source, "-o", "w.o"], &pwd);
        std::fs::read(build.join("w.o")).unwrap()
    };
    compile(&one);
    cache.wait_for("puts", 1);
    let object = compile(&two);
    cache.wait_for("hits", 1);
    names_none_of(&object, &scratch_one);
    names_none_of(&object, &one);
}

#[test]
fn a_tree_without_git_uses_the_override() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("two"));
    out_of_tree_clone(&one, false);
    out_of_tree_clone(&two, false);
    let root = |clone: &Path| text(&clone.join("proj"));
    build_out_of_tree(&cache, &one, &[("SLICECACHE_PROJECT_ROOT", &root(&one))]);
    cache.wait_for("puts", 1);
    let object = build_out_of_tree(&cache, &two, &[("SLICECACHE_PROJECT_ROOT", &root(&two))]);
    cache.wait_for("hits", 1);
    assert!(holds(&object, "./src/w.c"));
    names_none_of(&object, &one);
}

#[test]
fn a_tree_without_git_or_override_is_kept_per_folder() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("two"));
    out_of_tree_clone(&one, false);
    out_of_tree_clone(&two, false);
    build_out_of_tree(&cache, &one, &[]);
    cache.wait_for("puts", 1);
    let object = build_out_of_tree(&cache, &two, &[]);
    assert_eq!(cache.wait_for("puts", 2)["hits"], 0);
    assert!(holds(&object, &text(&two.join("proj/src/w.c"))));
    names_none_of(&object, &one);
    // A file with no path text, by the same relative path in each clone: the line and the
    // preprocessed text are the same, so only the cache buster keeps the keys apart.
    for clone in [&one, &two] {
        std::fs::write(
            clone.join("proj/src/plain.c"),
            "int plain(void) { return 7; }\n",
        )
        .unwrap();
        let args = ["-g", "-c", "../proj/src/plain.c", "-o", "plain.o"];
        compile_with(&cache, &clone.join("build"), &args, &[]);
    }
    assert_eq!(cache.wait_for("puts", 4)["hits"], 0);
    let plain = std::fs::read(two.join("build/plain.o")).unwrap();
    assert!(holds(&plain, &spellings(&two.join("build"))[1]));
    names_none_of(&plain, &one);
}

#[test]
fn a_user_basedir_switches_the_rule_off() {
    let mut cache = CppSandbox::new();
    cache.env("SCCACHE_BASEDIRS", "");
    let (one, two) = (cache.path("one"), cache.path("two"));
    clone_with_git(&one);
    copy_tree(&one, &two);
    let compile = |root: &Path| {
        let source = text(&root.join("src/w.c"));
        cache.cc(root, "cc", &["-g", "-c", &source, "-o", "w.o"]);
    };
    compile(&one);
    cache.wait_for("puts", 1);
    let object = std::fs::read(one.join("w.o")).unwrap();
    assert!(holds(&object, &text(&one.join("src/w.c"))));
    compile(&two);
    assert_eq!(cache.wait_for("puts", 2)["hits"], 0);
}

/// A clone with path text that the prefix map does not change: `d.c` returns `DATA_DIR` of a
/// quoted `-D`, `e.c` the text of an unquoted `-D`, `h.c` a path of its generated `config.h`.
/// `plain.c` has no path.
fn clone_with_path_text(root: &Path) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    let file = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
    file("src/d.c", "const char *d(void) { return DATA_DIR; }\n");
    file(
        "src/e.c",
        "#define TEXT2(x) #x\n#define TEXT(x) TEXT2(x)\n\
         const char *e(void) { return TEXT(DATA_DIR); }\n",
    );
    file(
        "src/h.c",
        "#include \"config.h\"\nconst char *h(void) { return DATA_FILE; }\n",
    );
    file("src/plain.c", "int plain(void) { return 7; }\n");
    // As CMake writes `${CMAKE_SOURCE_DIR}/data/x.txt` into a configured header.
    let config = format!("#define DATA_FILE \"{}/data/x.txt\"\n", text(root));
    file("src/config.h", &config);
}

#[test]
fn a_path_in_a_define_or_header_keeps_the_key_per_folder() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("two"));
    clone_with_path_text(&one);
    clone_with_path_text(&two);
    let build = |root: &Path| {
        let source = |name: &str| text(&root.join("src").join(name));
        let quoted = format!("-DDATA_DIR=\"{}/data\"", text(root));
        let (d, e) = (source("d.c"), source("e.c"));
        cache.cc(root, "cc", &["-g", &quoted, "-c", &d, "-o", "d.o"]);
        let bare = format!("-DDATA_DIR={}/data", text(root));
        cache.cc(root, "cc", &["-g", &bare, "-c", &e, "-o", "e.o"]);
        for name in ["h", "plain"] {
            let (input, object) = (source(&format!("{name}.c")), format!("{name}.o"));
            cache.cc(root, "cc", &["-g", "-c", &input, "-o", &object]);
        }
    };
    build(&one);
    cache.wait_for("puts", 4);
    build(&two);
    assert_eq!(cache.wait_for("puts", 7)["hits"], 1);
    for object in ["d.o", "e.o", "h.o"] {
        let bytes = std::fs::read(two.join(object)).unwrap();
        assert!(holds(&bytes, &text(&two)), "{object} names its own folder");
        names_none_of(&bytes, &one);
    }
}

/// A project at `root` with `.git`, `src/a.c` and `src/b.c` that include `include/h.h`. `tag`
/// makes the sources of each flow their own.
fn clone_with_header(root: &Path, tag: &str) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("include")).unwrap();
    std::fs::write(root.join("include/h.h"), "#define H 2\n").unwrap();
    for name in ["a", "b"] {
        let text = format!("#include \"h.h\"\nint {name}_{tag}(void) {{ return H; }}\n");
        std::fs::write(root.join(format!("src/{name}.c")), text).unwrap();
    }
}

/// Run `program args` in `cwd` through the sandbox. It must pass. Returns stdout.
fn run(cache: &CppSandbox, cwd: &Path, program: &str, args: &[&str]) -> String {
    let out = cache.command(program, cwd).args(args).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{program} {args:?}: {stderr}");
    String::from_utf8(out.stdout).unwrap()
}

/// Direct cache hits of the server, from `sccache --show-stats --stats-format=json`.
fn direct_cache_hits(cache: &CppSandbox) -> u64 {
    let out = cache.sccache(&["--show-stats", "--stats-format=json"]);
    let stats: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let counts = &stats["stats"]["direct_cache_hits"]["counts"];
    let counts = counts.as_object().expect("direct_cache_hits has counts");
    counts.values().map(|n| n.as_u64().unwrap()).sum()
}

/// Out of tree with ninja, as CMake makes it: `<clone>/proj` and `<clone>/build`, with
/// `deps = gcc`. Clone one, then clone two, which must get both objects from the cache.
/// `before` is the count of puts and hits before. Returns the build folder of clone two.
fn ninja_flow(cache: &CppSandbox, before: u64, env: &[(&str, &str)]) -> PathBuf {
    let (one, two) = (cache.path("ninja/one"), cache.path("ninja/two"));
    clone_with_header(&one.join("proj"), "ninja");
    copy_tree(&one.join("proj"), &two.join("proj"));
    for clone in [&one, &two] {
        let (proj, build) = (text(&clone.join("proj")), clone.join("build"));
        std::fs::create_dir_all(&build).unwrap();
        let ninja = format!(
            "rule cc\n  command = {} cc -MD -MF $out.d -I{proj}/include -g -c $in -o $out\n  \
             depfile = $out.d\n  deps = gcc\n\
             build a.o: cc {proj}/src/a.c\nbuild b.o: cc {proj}/src/b.c\n",
            env!("CARGO_BIN_EXE_sccache"),
        );
        std::fs::write(build.join("build.ninja"), ninja).unwrap();
        let mut c = cache.command("ninja", &build);
        let out = c.envs(env.iter().copied()).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        let wanted = if clone == &one { "puts" } else { "hits" };
        cache.wait_for(wanted, before + 2);
    }
    two.join("build")
}

/// In tree with make and `-MD -MF`. Clone one, then clone two, which must get both objects
/// from the cache. Returns the root of clone two.
fn make_flow(cache: &CppSandbox, before: u64, env: &[(&str, &str)]) -> PathBuf {
    let (one, two) = (cache.path("make/one"), cache.path("make/two"));
    clone_with_header(&one, "make");
    let makefile = format!(
        "CC = {} cc\nCFLAGS = -g -Iinclude\nOBJS = src/a.o src/b.o\n\
         all: $(OBJS)\n%.o: %.c\n\t$(CC) $(CFLAGS) -MD -MF $@.d -c $< -o $@\n\
         -include $(OBJS:=.d)\n",
        env!("CARGO_BIN_EXE_sccache"),
    );
    std::fs::write(one.join("Makefile"), makefile).unwrap();
    copy_tree(&one, &two);
    for clone in [&one, &two] {
        let mut c = cache.command("make", clone);
        let out = c.envs(env.iter().copied()).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let wanted = if clone == &one { "puts" } else { "hits" };
        cache.wait_for(wanted, before + 2);
    }
    two
}

/// `make -q all` in `root` exits 0: nothing to do.
fn make_has_no_work(cache: &CppSandbox, root: &Path) {
    let status = cache.command("make", root).args(["-q", "all"]).status();
    assert!(status.unwrap().success(), "make -q finds work in {root:?}");
}

#[test]
fn ninja_finds_no_work_after_a_hit_from_another_clone() {
    let cache = CppSandbox::new();
    if !cache.require_tool("ninja") {
        return;
    }
    let build = ninja_flow(&cache, 0, &[]);
    assert!(run(&cache, &build, "ninja", &["-n"]).contains("no work to do"));
    let deps = run(&cache, &build, "ninja", &["-t", "deps"]);
    let header = cache.path("ninja/two/proj/include/h.h");
    assert!(deps.contains(&text(&header)), "{deps}");
    names_none_of(deps.as_bytes(), &cache.path("ninja/one"));
}

#[test]
fn make_finds_no_work_after_a_hit_from_another_clone() {
    let cache = CppSandbox::new();
    let two = make_flow(&cache, 0, &[]);
    make_has_no_work(&cache, &two);
    for name in ["src/a.o.d", "src/b.o.d"] {
        let bytes = std::fs::read(two.join(name)).unwrap();
        names_none_of(&bytes, &cache.path("make/one"));
    }
}

#[test]
fn direct_mode_stays_off() {
    let cache = CppSandbox::new();
    let direct = [("SCCACHE_DIRECT", "true")];
    let two = make_flow(&cache, 0, &direct);
    make_has_no_work(&cache, &two);
    if cache.require_tool("ninja") {
        let build = ninja_flow(&cache, 2, &direct);
        assert!(run(&cache, &build, "ninja", &["-n"]).contains("no work to do"));
    }
    assert_eq!(direct_cache_hits(&cache), 0);
}

/// As `ninja -j` at the start of a build: many compiles at once, and no server runs yet. So
/// several clients start a server, and one of them wins. Each entry must be stored.
///
/// A smoke test: on a machine with no other load it passed also before the fixes that it
/// checks. Under load (three copies of this test binary at once) it lost each put until a
/// server that loses the socket stopped opening the store. The tests that fail every time are
/// `a_server_that_loses_the_socket_never_opens_the_store` and the tests in `late_cache.rs`.
#[test]
fn a_parallel_build_from_a_cold_start_stores_each_entry() {
    const FILES: usize = 16;
    let cache = CppSandbox::new();
    let root = cache.path("p");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let compiles: Vec<_> = (0..FILES)
        .map(|n| {
            let source = format!("s{n}.c");
            let text = format!("int s{n}(void) {{ return {n}; }}\n");
            std::fs::write(root.join(&source), text).unwrap();
            let mut c = cache.command(env!("CARGO_BIN_EXE_sccache"), &root);
            c.args(["cc", "-c", &source, "-o", &format!("{n}.o")]);
            c.spawn().unwrap()
        })
        .collect();
    for compile in compiles {
        let out = compile.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    cache.wait_for("puts", FILES as u64);
    let shown = cache.show_stats();
    let errors = shown.lines().find(|l| l.starts_with("Cache write errors"));
    assert!(errors.unwrap().ends_with(" 0"), "{shown}");
}

/// A server that cannot have the socket, because another server has it, must not open the
/// store. If it does, it keeps the store lock until its open ends, and the server that won gets
/// no cache meanwhile.
#[test]
fn a_server_that_loses_the_socket_never_opens_the_store() {
    let cache = CppSandbox::new();
    let socket = cache.server_socket();
    let folder = socket.parent().unwrap();
    let _ = std::fs::DirBuilder::new().mode(0o700).create(folder); // it can exist
    let _winner = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let mut server = cache.command(env!("CARGO_BIN_EXE_sccache"), &cache.path(""));
    server
        .env("SCCACHE_START_SERVER", "1")
        .env("SCCACHE_NO_DAEMON", "1");
    let out = server.output().unwrap();
    std::fs::remove_file(&socket).unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the server started: {stderr}");
    assert!(
        !cache.store().exists(),
        "the server opened the store: {stderr}"
    );
}

/// A C file that does not use the macro `ROOT`.
const UNUSED_ROOT: &str = "int u(void) { return 1; }\n";

/// `-DROOT="<root>/a"`, a path of the clone in a quoted define, as CMake writes it.
fn root_define(root: &Path) -> String {
    format!("-DROOT=\"{}/a\"", text(root))
}

/// The `-ffile-prefix-map` flags that slicecache adds for a clone at `root`, in its order.
fn prefix_maps(root: &Path) -> Vec<String> {
    let mut spellings = spellings(root).to_vec();
    spellings.sort_by_key(String::len);
    spellings
        .iter()
        .map(|s| format!("-ffile-prefix-map={s}=."))
        .collect()
}

#[test]
fn an_unused_path_define_is_shared_and_equals_a_build_without_the_cache() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("two"));
    for root in [&one, &two] {
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/u.c"), UNUSED_ROOT).unwrap();
    }
    let args = |root: &Path| {
        let source = text(&root.join("src/u.c"));
        vec!["-g".to_owned(), root_define(root), "-c".into(), source]
    };
    let compile = |root: &Path| {
        let mut a = args(root);
        a.extend(["-o".into(), "u.o".into()]);
        cache.cc(root, "cc", &a);
    };
    compile(&one);
    cache.wait_for("puts", 1);
    compile(&two);
    cache.wait_for("hits", 1);
    // A build without the cache in clone two, with the maps that slicecache adds.
    let mut native = args(&two);
    native.extend(prefix_maps(&two));
    native.extend(["-o".into(), "native.o".into()]);
    let out = cache.command("cc", &two).args(&native).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let hit = std::fs::read(two.join("u.o")).unwrap();
    assert!(hit == std::fs::read(two.join("native.o")).unwrap());
    names_none_of(&hit, &one);
}

/// The cases of a path define that reaches the object, as (source name, text, flags). Each must
/// miss in a second clone.
const REACHES_THE_OBJECT: &[(&str, &str, &[&str])] = &[
    ("string.c", "const char *s(void) { return ROOT; }\n", &[]),
    (
        "pragma.c",
        "#pragma message(ROOT)\nint p(void) { return 2; }\n",
        &[],
    ),
    (
        "include_flag.c",
        "const char *i(void) { return \"-I\" ROOT; }\n",
        &[],
    ),
    (
        "wide.c",
        "const __WCHAR_TYPE__ *w(void) { return L\"\" ROOT; }\n",
        &[],
    ),
    (
        "size.c",
        "unsigned long n(void) { return sizeof(ROOT); }\n",
        &[],
    ),
    ("g3.c", UNUSED_ROOT, &["-g3"]),
    // gcc and clang both take this spelling of a recorded command line.
    ("record.c", UNUSED_ROOT, &["-frecord-gcc-switches"]),
];

#[test]
fn a_path_define_that_reaches_the_object_stays_per_folder() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("two"));
    for root in [&one, &two] {
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        for (name, source, _) in REACHES_THE_OBJECT {
            std::fs::write(root.join("src").join(name), source).unwrap();
        }
        // The control: the same macro, unused, with no flag that records it.
        std::fs::write(root.join("src/control.c"), UNUSED_ROOT).unwrap();
        std::fs::write(root.join("src/wp.c"), UNUSED_ROOT).unwrap();
        std::fs::write(root.join("src/bare_g3.c"), UNUSED_ROOT).unwrap();
    }
    let build = |root: &Path| {
        let source = |name: &str| text(&root.join("src").join(name));
        let define = root_define(root);
        let compile = |name: &str, flags: &[&str]| {
            let mut a: Vec<String> = flags.iter().map(|f| f.to_string()).collect();
            let object = name.replace(".c", ".o");
            a.extend(["-g".into(), "-c".into(), source(name), "-o".into(), object]);
            cache.cc(root, "cc", &a);
        };
        for (name, _, flags) in REACHES_THE_OBJECT {
            let mut f = vec![define.as_str()];
            f.extend_from_slice(flags);
            compile(name, &f);
        }
        compile("control.c", &[&define]);
        // The define goes to the preprocessor through -Wp.
        let wp = format!("-Wp,-DROOT=\"{}/a\"", text(root));
        compile("wp.c", &[&wp, "-g3"]);
        // An unquoted path define, which the old rule already took out of the key.
        let bare = format!("-DROOT={}/a", text(root));
        compile("bare_g3.c", &[&bare, "-g3"]);
    };
    let n = REACHES_THE_OBJECT.len() as u64 + 3;
    build(&one);
    cache.wait_for("puts", n);
    build(&two);
    // Only the control is a hit.
    assert_eq!(cache.wait_for("puts", 2 * n - 1)["hits"], 1);
    for (name, _, _) in REACHES_THE_OBJECT {
        let object = std::fs::read(two.join(name.replace(".c", ".o"))).unwrap();
        names_none_of(&object, &one);
    }
}

/// The variable of option P, the path swap.
const SWAP: &str = "SLICECACHE_CPP_PATH_SWAP";

/// A C++ program that uses `DATA_DIR` at run time: it opens a data file through a concatenated
/// literal and through `std::filesystem::path`, and prints the file, whether it is there and
/// `sizeof(DATA_DIR)`. (A `static_assert` on the literal is a constant use, which guard (a) of
/// plan 08.1-03 refuses, so it is not here.)
const USES_THE_PATH: &str = r#"#include <cstdio>
#include <filesystem>
int main() {
    std::FILE *f = std::fopen(DATA_DIR "/data.txt", "r");
    char line[64] = {0};
    if (f) {
        std::fgets(line, sizeof line, f);
        std::fclose(f);
    }
    std::filesystem::path folder(DATA_DIR);
    bool there = std::filesystem::exists(folder / "data.txt");
    std::printf("%s|%d|%zu\n", line, there ? 1 : 0, sizeof(DATA_DIR));
    return f ? 0 : 1;
}
"#;

/// The path is in a wide string, as UTF-16 or UTF-32 in the object.
const WIDE_PATH: &str = r#"#include <cstdio>
#include <cstdlib>
int main() {
    char path[512] = {0};
    std::wcstombs(path, L"" DATA_DIR L"/data.txt", sizeof path);
    std::FILE *f = std::fopen(path, "r");
    char line[64] = {0};
    if (f) {
        std::fgets(line, sizeof line, f);
        std::fclose(f);
    }
    std::printf("%s|%d\n", line, f ? 1 : 0);
    return f ? 0 : 1;
}
"#;

/// A hash of the path that the compiler folds: no copy of the path holds it.
const HASHED_PATH: &str = r#"#include <cstdio>
constexpr unsigned hash(const char *s, unsigned v = 2166136261u) {
    return *s ? hash(s + 1, (v ^ static_cast<unsigned char>(*s)) * 16777619u) : v;
}
int main() {
    constexpr unsigned folded = hash(DATA_DIR);
    const char *volatile path = DATA_DIR;
    std::FILE *f = std::fopen(DATA_DIR "/data.txt", "r");
    char line[64] = {0};
    if (f) {
        std::fgets(line, sizeof line, f);
        std::fclose(f);
    }
    std::printf("%s|%d\n", line, folded == hash(path) ? 1 : 0);
    return f ? 0 : 1;
}
"#;

/// A clone at `root` with `.git`, `src/<name>` for each program and `data/data.txt`, which holds
/// `tag`.
fn swap_clone(root: &Path, tag: &str) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::write(root.join("data/data.txt"), tag).unwrap();
    for (name, text) in [
        ("uses.cpp", USES_THE_PATH),
        ("wide.cpp", WIDE_PATH),
        ("hashed.cpp", HASHED_PATH),
    ] {
        std::fs::write(root.join("src").join(name), text).unwrap();
    }
}

/// `sccache c++ -std=c++17 -g -DDATA_DIR="<root>/data" <flags> -c src/<name> -o <name>.o` in
/// `root`, with the option on when `on`. Returns the object.
fn swap_compile(cache: &CppSandbox, root: &Path, name: &str, flags: &[&str], on: bool) -> Vec<u8> {
    let define = format!("-DDATA_DIR=\"{}/data\"", text(root));
    let source = text(&root.join("src").join(name));
    let object = format!("{name}.o");
    let mut args = vec!["-std=c++17", "-g", &define];
    args.extend_from_slice(flags);
    args.extend(["-c", &source, "-o", &object]);
    let mut c = cache.command(env!("CARGO_BIN_EXE_sccache"), root);
    c.arg("c++").args(&args);
    if on {
        c.env(SWAP, "DATA_*");
    }
    let out = c.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "c++ {args:?}: {stderr}");
    std::fs::read(root.join(&object)).unwrap()
}

/// Link `<name>.o` in `root` without the cache and run the program in `/`. Returns stdout.
fn link_and_run(cache: &CppSandbox, root: &Path, name: &str, flags: &[&str]) -> String {
    let program = text(&root.join(format!("{name}.bin")));
    let object = format!("{name}.o");
    let mut link = vec![];
    link.extend_from_slice(flags);
    link.extend([object.as_str(), "-o", program.as_str()]);
    run(cache, root, "c++", &link);
    run(cache, Path::new("/"), &program, &[])
}

/// The compile hits and misses of the server, from `sccache --show-stats --stats-format=json`.
fn compile_stats(cache: &CppSandbox) -> (u64, u64) {
    let out = cache.sccache(&["--show-stats", "--stats-format=json"]);
    let stats: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let sum = |name: &str| -> u64 {
        let counts = &stats["stats"][name]["counts"];
        let counts = counts
            .as_object()
            .map(|c| c.values().map(|n| n.as_u64().unwrap()).sum());
        counts.unwrap_or(0)
    };
    (sum("cache_hits"), sum("cache_misses"))
}

#[test]
fn a_path_swap_shares_a_used_path_and_the_program_runs_right_after_clone_one_goes() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("clone-two-is-longer"));
    swap_clone(&one, "one");
    swap_clone(&two, "two");
    swap_compile(&cache, &one, "uses.cpp", &[], true);
    cache.wait_for("puts", 1);
    let object = swap_compile(&cache, &two, "uses.cpp", &[], true);
    assert_eq!(compile_stats(&cache), (1, 1), "a hit in clone two");
    names_none_of(&object, &one);
    std::fs::remove_dir_all(&one).unwrap();
    let out = link_and_run(&cache, &two, "uses.cpp", &[]);
    let (data, rest) = out.split_once('|').unwrap();
    assert_eq!(data, "two");
    // The padded path has its fixed length in each folder.
    assert_eq!(rest, "1|206\n");
}

#[test]
fn with_the_option_off_a_used_path_misses_in_clone_two() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("clone-two-is-longer"));
    swap_clone(&one, "one");
    swap_clone(&two, "two");
    swap_compile(&cache, &one, "uses.cpp", &[], false);
    cache.wait_for("puts", 1);
    swap_compile(&cache, &two, "uses.cpp", &[], false);
    cache.wait_for("puts", 2);
    assert_eq!(compile_stats(&cache), (0, 2));
    let size = text(&two).len() + "/data".len() + 1;
    let out = link_and_run(&cache, &two, "uses.cpp", &[]);
    assert_eq!(out, format!("two|1|{size}\n"));
}

#[test]
fn each_fallback_misses_in_clone_two_hits_in_its_own_clone_and_runs_right() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("clone-two-is-longer"));
    swap_clone(&one, "one");
    swap_clone(&two, "two");
    // (case, source, flags of compile and link, what the program prints after the tag)
    let cases: [(&str, &str, &[&str], &str); 4] = [
        ("lto", "uses.cpp", &["-flto"], "|1|"),
        ("g3", "uses.cpp", &["-g3"], "|1|"),
        ("wide string", "wide.cpp", &[], "|1\n"),
        ("folded hash", "hashed.cpp", &[], "|1\n"),
    ];
    let (mut puts, mut hits, mut misses) = (0, 0, 0);
    for (case, name, flags, printed) in cases {
        swap_compile(&cache, &one, name, flags, true);
        puts += 1;
        misses += 1;
        cache.wait_for("puts", puts);
        swap_compile(&cache, &one, name, flags, true);
        hits += 1;
        assert_eq!(
            compile_stats(&cache),
            (hits, misses),
            "{case}: a hit in its own clone"
        );
        let object = swap_compile(&cache, &two, name, flags, true);
        puts += 1;
        misses += 1;
        cache.wait_for("puts", puts);
        assert_eq!(
            compile_stats(&cache),
            (hits, misses),
            "{case}: a miss in clone two"
        );
        names_none_of(&object, &one);
        let out = link_and_run(&cache, &two, name, flags);
        assert!(out.starts_with(&format!("two{printed}")), "{case}: {out}");
    }
}

/// The risk that plan 08.1-03 closes (D-P8 of plan 08.1-02): a byte of the path that the
/// compiler folds into a constant, and that has the same value in A and in the check spelling
/// Bp. Clone two must not get the answer of clone one.
#[test]
fn a_folded_byte_that_both_spellings_agree_on_misses_in_clone_two() {
    const FOLDED_BYTE: &str = r#"#include <cstdio>
constexpr int answer = DATA_DIR[sizeof(DATA_DIR) - 2] == 'w' ? 7 : 3;
int main() {
    std::printf("%d\n", answer);
    return 0;
}
"#;
    let cache = CppSandbox::new();
    // The last byte of the root of clone two is `w`; no check spelling has a `w`.
    let (one, two) = (cache.path("risk-one"), cache.path("risk-clone-two-w"));
    for root in [&one, &two] {
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/fold.cpp"), FOLDED_BYTE).unwrap();
    }
    let compile = |root: &Path| {
        let define = format!("-DDATA_DIR=\"{}\"", text(root));
        let source = text(&root.join("src/fold.cpp"));
        let args = ["-std=c++17", &define, "-c", &source, "-o", "fold.cpp.o"];
        let mut c = cache.command(env!("CARGO_BIN_EXE_sccache"), root);
        let out = c
            .arg("c++")
            .args(args)
            .env(SWAP, "DATA_DIR")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    compile(&one);
    cache.wait_for("puts", 1);
    compile(&two);
    cache.wait_for("puts", 2);
    assert_eq!(compile_stats(&cache), (0, 2), "a miss in clone two");
    assert_eq!(link_and_run(&cache, &two, "fold.cpp", &[]), "7\n");
}

/// One case of the adversarial suite: a program that prints 7 when the last byte of the root
/// in `DATA_DIR` is `w` (in the C++ cases through a fold that A and Bp agree on), else 3.
struct Adversary {
    name: &'static str,
    /// The source, after `#include` lines that each case adds itself.
    source: &'static str,
    flags: &'static [&'static str],
    /// `c` for C, else C++.
    c: bool,
}

const LAST: &str = "DATA_DIR[sizeof(DATA_DIR) - 2]";

/// The cases. `@` is [`LAST`].
const ADVERSARIES: &[Adversary] = &[
    Adversary {
        name: "constexpr variable",
        source: "constexpr int answer = @ == 'w' ? 7 : 3;\nint main() { std::printf(\"%d\\n\", answer); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "template argument",
        source: "template <char C> int pick() { return C == 'w' ? 7 : 3; }\nint main() { std::printf(\"%d\\n\", pick<@>()); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "switch on a byte",
        source: "int pick() { switch (@) { case 'w': return 7; default: return 3; } }\nint main() { std::printf(\"%d\\n\", pick()); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "array size",
        source: "int main() { char buf[@ == 'w' ? 7 : 3]; std::printf(\"%d\\n\", (int)sizeof buf); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "string_view find",
        source: "int main() { bool w = std::string_view(DATA_DIR).find('w', sizeof(DATA_DIR) - 2) != std::string_view::npos; if (w) std::printf(\"7\\n\"); else std::printf(\"3\\n\"); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "string_view find in a condition",
        source: "int main() { if (std::string_view(DATA_DIR).find('w', sizeof(DATA_DIR) - 2) != std::string_view::npos) std::printf(\"7\\n\"); else std::printf(\"3\\n\"); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "strlen branch",
        source: "int main() { std::printf(\"%d\\n\", std::strlen(DATA_DIR) > 1 && DATA_DIR[std::strlen(DATA_DIR) - 1] == 'w' ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "constexpr function in a condition",
        source: "constexpr char last(const char *p) { while (p[1]) ++p; return *p; }\nint main() { std::printf(\"%d\\n\", last(DATA_DIR) == 'w' ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "byte in an initializer, -O0",
        source: "int main() { int x = @ == 'w' ? 7 : 3; std::printf(\"%d\\n\", x); }\n",
        flags: &["-O0"],
        c: false,
    },
    Adversary {
        name: "byte in an initializer, -O2",
        source: "int main() { int x = @ == 'w' ? 7 : 3; std::printf(\"%d\\n\", x); }\n",
        flags: &["-O2"],
        c: false,
    },
    Adversary {
        name: "const array copy",
        source: "static const char d[] = DATA_DIR;\nint main() { std::printf(\"%d\\n\", d[sizeof d - 2] == 'w' ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "const array copy, -O2",
        source: "static const char d[] = DATA_DIR;\nint main() { std::printf(\"%d\\n\", d[sizeof d - 2] == 'w' ? 7 : 3); }\n",
        flags: &["-O2"],
        c: false,
    },
    Adversary {
        name: "const pointer",
        source: "int main() { const char *const p = DATA_DIR; std::printf(\"%d\\n\", p[sizeof(DATA_DIR) - 2] == 'w' ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "lambda in a condition",
        source: "int main() { auto f = [](const char *p) { while (p[1]) ++p; return *p == 'w'; }; std::printf(\"%d\\n\", f(DATA_DIR) ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "builtin memcmp",
        source: "int main() { std::printf(\"%d\\n\", std::memcmp(DATA_DIR + sizeof(DATA_DIR) - 2, \"w\", 1) == 0 ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "multi-byte compare",
        source: "int main() { std::printf(\"%d\\n\", std::strncmp(DATA_DIR + sizeof(DATA_DIR) - 3, \"-w\", 2) == 0 ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "one bit of a byte",
        source: "int main() { std::printf(\"%d\\n\", (@ & 1) ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "inline helper, -O2",
        source: "static inline bool endsw(const char *p) { return p[std::strlen(p) - 1] == 'w'; }\nint main() { std::printf(\"%d\\n\", endsw(DATA_DIR) ? 7 : 3); }\n",
        flags: &["-O2"],
        c: false,
    },
    Adversary {
        name: "alias of a constexpr class, static",
        source: "struct Last { constexpr Last(const char *p) : w(false) { while (p[1]) ++p; w = *p == 'w'; } bool w; };\nusing L2 = Last;\nstatic L2 v = DATA_DIR;\nint main() { std::printf(\"%d\\n\", v.w ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "aggregate whose member reads the path, static",
        source: "struct W { const char *p; bool w = p[std::char_traits<char>::length(p) - 1] == 'w'; };\nstatic W v = {DATA_DIR};\nint main() { std::printf(\"%d\\n\", v.w ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "aggregate whose member reads the path, local",
        source: "struct W { const char *p; bool w = p[std::char_traits<char>::length(p) - 1] == 'w'; };\nint main() { W v = {DATA_DIR}; std::printf(\"%d\\n\", v.w ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "aggregate temporary given to a function",
        source: "struct W { const char *p; bool w = p[std::char_traits<char>::length(p) - 1] == 'w'; };\nstatic int show(W v) { return v.w ? 7 : 3; }\nint main() { std::printf(\"%d\\n\", show({DATA_DIR})); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "inherited constexpr constructor, static",
        source: "struct Last { constexpr Last(const char *p) : w(false) { while (p[1]) ++p; w = *p == 'w'; } bool w; };\nstruct D : Last { using Last::Last; D(int); };\nstatic D v = DATA_DIR;\nint main() { std::printf(\"%d\\n\", v.w ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "always_inline helper, -O0",
        source: "__attribute__((always_inline)) inline bool endsw(const char *p) { return p[std::strlen(p) - 1] == 'w'; }\nint main() { std::printf(\"%d\\n\", endsw(DATA_DIR) ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "always_inline helper with a const parameter, -O0",
        source: "__attribute__((always_inline)) inline bool endsw(const char *const p) { return p[__builtin_strlen(p) - 1] == 'w'; }\nint main() { std::printf(\"%d\\n\", endsw(DATA_DIR) ? 7 : 3); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "implicit conversion to a constexpr class",
        source: "struct Last { constexpr Last(const char *p) : w(false) { while (p[1]) ++p; w = *p == 'w'; } bool w; };\nstatic int show(Last l) { return l.w ? 7 : 3; }\nint main() { std::printf(\"%d\\n\", show(DATA_DIR)); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "implicit conversion to a constexpr class, static",
        source: "struct Last { constexpr Last(const char *p) : w(false) { while (p[1]) ++p; w = *p == 'w'; } bool w; };\nstatic int show(Last l) { return l.w ? 7 : 3; }\nstatic int r = show(DATA_DIR);\nint main() { std::printf(\"%d\\n\", r); }\n",
        flags: &[],
        c: false,
    },
    Adversary {
        name: "C const array copy",
        source: "static const char d[] = DATA_DIR;\nint main(void) { printf(\"%d\\n\", d[sizeof d - 2] == 'w' ? 7 : 3); return 0; }\n",
        flags: &[],
        c: true,
    },
    Adversary {
        name: "C subscript",
        source: "int main(void) { int x = @ == 'w' ? 7 : 3; printf(\"%d\\n\", x); return 0; }\n",
        flags: &[],
        c: true,
    },
];

/// A use of the path that cannot fold: the suite expects it to hit in clone two.
const CONTROL: Adversary = Adversary {
    name: "control: the path as a whole string",
    source: "int main() { const char *p = DATA_DIR; std::printf(\"%d\\n\", p != nullptr ? 7 : 3); }\n",
    flags: &[],
    c: false,
};

/// The variable that makes the suite write its results to a file and not assert, for a run on
/// an older binary.
const SUITE_REPORT: &str = "SLICECACHE_TEST_SWAP_SUITE_REPORT";

/// The adversarial suite of plan 08.1-03, through the real binary. Each case compiles in clone
/// one (the root ends in `f`) and then in clone two (the root ends in `-w`). A case is
/// false-safe when clone two hits and its program prints another result than a build without
/// the cache in clone two. Each compiler on `PATH` (`c++`, and `clang++` and `g++` when they
/// are another compiler) runs each case.
#[test]
fn the_adversarial_suite_has_no_false_safe_hit() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("adv-one-f"), cache.path("adv-clone-two-w"));
    let report = std::env::var_os(SUITE_REPORT);
    let mut compilers = vec![("c++".to_owned(), "cc".to_owned())];
    let version = |compiler: &str| run(&cache, &cache.path(""), compiler, &["--version"]);
    let first = version("c++");
    for (cxx, cc) in [("clang++", "clang"), ("g++", "gcc")] {
        if cache.require_tool(cxx) && cache.require_tool(cc) && version(cxx) != first {
            compilers.push((cxx.to_owned(), cc.to_owned()));
        }
    }
    let (mut puts, mut lines, mut false_safe) = (0, Vec::new(), Vec::new());
    let cases = ADVERSARIES.iter().chain(std::iter::once(&CONTROL));
    for (n, case) in cases.enumerate() {
        for (cxx, cc) in &compilers {
            let (compiler, ext, std, includes) = if case.c {
                (cc.as_str(), "c", "-std=c11", "#include <stdio.h>\n")
            } else {
                (
                    cxx.as_str(),
                    "cpp",
                    "-std=c++20",
                    "#include <cstdio>\n#include <cstring>\n#include <string_view>\n",
                )
            };
            let name = format!("adv{n}-{}.{ext}", compiler.replace('+', "x"));
            let source = format!("{includes}{}", case.source.replace('@', LAST));
            for root in [&one, &two] {
                std::fs::create_dir_all(root.join(".git")).unwrap();
                std::fs::create_dir_all(root.join("src")).unwrap();
                std::fs::write(root.join("src").join(&name), &source).unwrap();
            }
            let compile = |root: &Path| {
                let define = format!("-DDATA_DIR=\"{}\"", text(root));
                let src = text(&root.join("src").join(&name));
                let object = format!("{name}.o");
                let mut args = vec![std, define.as_str()];
                args.extend_from_slice(case.flags);
                args.extend(["-c", src.as_str(), "-o", object.as_str()]);
                let mut c = cache.command(env!("CARGO_BIN_EXE_sccache"), root);
                let out = c.arg(compiler).args(&args).env(SWAP, "DATA_DIR").output();
                let out = out.unwrap();
                let stderr = String::from_utf8_lossy(&out.stderr);
                assert!(out.status.success(), "{}: {stderr}", case.name);
            };
            compile(&one);
            puts += 1;
            cache.wait_for("puts", puts);
            let (hits, _) = compile_stats(&cache);
            compile(&two);
            let hit = compile_stats(&cache).0 > hits;
            if !hit {
                puts += 1;
                cache.wait_for("puts", puts);
            }
            let program = text(&two.join(format!("{name}.bin")));
            let object = format!("{name}.o");
            let mut link: Vec<&str> = case.flags.to_vec();
            link.extend([object.as_str(), "-o", program.as_str()]);
            run(&cache, &two, compiler, &link);
            let cached = run(&cache, Path::new("/"), &program, &[]);
            let define = format!("-DDATA_DIR=\"{}\"", text(&two));
            let native = text(&two.join(format!("{name}.native")));
            let src = text(&two.join("src").join(&name));
            let mut args = vec![std, define.as_str()];
            args.extend_from_slice(case.flags);
            args.extend([src.as_str(), "-o", native.as_str()]);
            run(&cache, &two, compiler, &args);
            let native = run(&cache, Path::new("/"), &native, &[]);
            let wrong = hit && cached != native;
            lines.push(format!(
                "{}\t{compiler}\t{}\tcached {}\tnative {}{}",
                case.name,
                if hit { "hit" } else { "miss" },
                cached.trim(),
                native.trim(),
                if wrong { "\tFALSE-SAFE" } else { "" }
            ));
            if wrong {
                false_safe.push(format!("{} ({compiler})", case.name));
            }
            if std::ptr::eq(case, &CONTROL) && report.is_none() {
                assert!(hit, "the control must still hit ({compiler})");
            }
        }
    }
    let summary = format!(
        "{}\nfalse-safe: {} of {} runs\n",
        lines.join("\n"),
        false_safe.len(),
        lines.len()
    );
    match report {
        Some(file) => std::fs::write(file, summary).unwrap(),
        None => assert!(false_safe.is_empty(), "{summary}"),
    }
}
