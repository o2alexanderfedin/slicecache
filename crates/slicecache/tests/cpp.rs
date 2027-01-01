//! C and C++ compiles through the program `sccache`.

mod common;

use common::cpp::{
    CppSandbox, connects, copy_tree, holds, poll, prefix_maps, required, wait_for_listener, warm_up,
};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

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

/// A process that another test thread starts while the teardown has the lock has a copy of
/// the lock file until its exec. The lock must be free after the teardown all the same.
#[test]
fn the_lock_is_free_after_its_give_back_while_a_child_starts() {
    use std::os::unix::process::CommandExt;
    let cache = CppSandbox::new();
    let path = cache.path("daemon.lock");
    std::fs::File::create(&path).unwrap();
    let held = std::fs::File::open(&path).unwrap();
    held.lock().unwrap();
    let mut child = Command::new("/bin/sh");
    // SAFETY: the closure only sleeps, which is safe between fork and exec.
    unsafe {
        child.pre_exec(|| {
            std::thread::sleep(Duration::from_secs(2));
            Ok(())
        })
    };
    let child = std::thread::spawn(move || child.args(["-c", "exit 0"]).status().unwrap());
    std::thread::sleep(Duration::from_millis(300)); // the child sleeps before its exec
    common::give_back(held).unwrap();
    let free = std::fs::File::open(&path).unwrap().try_lock();
    assert!(child.join().unwrap().success());
    free.unwrap();
}

/// A program that cannot start is the fault of the test, so the warm-up says so at once.
#[test]
#[should_panic(expected = "does not start")]
fn the_warm_up_of_a_missing_program_fails() {
    let cache = CppSandbox::new();
    warm_up(&cache.path("no-such-program"));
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
    cache.ready("cc", cwd, env);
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

/// `project_root` of the config file, with `~/`, is the root of a tree with no `.git`, and the
/// variable wins over it: the second clone hits only when both are used.
#[test]
fn the_project_root_of_the_config_file_is_read_and_the_variable_wins() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("home/one"), cache.path("home/two"));
    out_of_tree_clone(&one, false);
    out_of_tree_clone(&two, false);
    let config = "project_root = \"~/one/proj\"\n";
    std::fs::write(cache.path("config.toml"), config).unwrap();
    build_out_of_tree(&cache, &one, &[]);
    cache.wait_for("puts", 1);
    let root = text(&two.join("proj"));
    let object = build_out_of_tree(&cache, &two, &[("SLICECACHE_PROJECT_ROOT", &root)]);
    cache.wait_for("hits", 1);
    assert!(holds(&object, "./src/w.c"));
    names_none_of(&object, &one);
}

/// A clone `<clone>/proj` (with `.git`) whose `src/u.c` includes a header of a dependency
/// outside the project, `<clone>/dep/include/dep.h`. The header names its own path.
fn clone_with_outside_dep(clone: &Path) {
    let proj = clone.join("proj");
    std::fs::create_dir_all(proj.join(".git")).unwrap();
    std::fs::create_dir_all(proj.join("src")).unwrap();
    std::fs::create_dir_all(clone.join("dep/include")).unwrap();
    let header = "static inline const char *dep(void) { return __FILE__; }\n";
    std::fs::write(clone.join("dep/include/dep.h"), header).unwrap();
    let source = "#include <dep.h>\nconst char *u(void) { return dep(); }\n";
    std::fs::write(proj.join("src/u.c"), source).unwrap();
}

/// A dependency outside the project root at another path in each clone (as googletest in
/// `GTEST_DIR`): without `SLICECACHE_EXTRA_ROOTS` the second clone misses; with it, it hits,
/// and its object names no path of the first clone.
#[test]
fn an_extra_root_shares_a_dependency_at_another_path() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("other/two"));
    clone_with_outside_dep(&one);
    clone_with_outside_dep(&two);
    let build = |clone: &Path, extra: bool| {
        let dep = text(&clone.join("dep"));
        let include = format!("-I{dep}/include");
        let args = ["-g", &include, "-c", "src/u.c", "-o", "u.o"];
        let env: &[(&str, &str)] = match extra {
            true => &[("SLICECACHE_EXTRA_ROOTS", &dep)],
            false => &[],
        };
        compile_with(&cache, &clone.join("proj"), &args, env);
        std::fs::read(clone.join("proj/u.o")).unwrap()
    };
    build(&one, false);
    cache.wait_for("puts", 1);
    build(&two, false);
    assert_eq!(
        cache.wait_for("puts", 2)["hits"],
        0,
        "no hit without the setting"
    );

    build(&one, true);
    cache.wait_for("puts", 3);
    let object = build(&two, true);
    assert_eq!(cache.wait_for("hits", 1)["puts"], 3);
    // The header path is relative to the extra root (clang writes `include/dep.h`).
    assert!(holds(&object, "include/dep.h"));
    names_none_of(&object, &one);
    names_none_of(&object, &two.join("dep"));
}

/// `extra_roots` of the config file, with `~/`, works as the variable: each machine (here each
/// clone) lists its own path of the dependency, and the second clone hits.
#[test]
fn the_extra_roots_of_the_config_file_share_a_dependency_at_another_path() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("home/one"), cache.path("home/other/two"));
    clone_with_outside_dep(&one);
    clone_with_outside_dep(&two);
    let build = |clone: &Path, dep: &str| {
        let config = format!("extra_roots = [\"~/{dep}\"]\n");
        std::fs::write(cache.path("config.toml"), config).unwrap();
        let include = format!("-I{}/include", text(&clone.join("dep")));
        let args = ["-g", &include, "-c", "src/u.c", "-o", "u.o"];
        compile_with(&cache, &clone.join("proj"), &args, &[]);
        std::fs::read(clone.join("proj/u.o")).unwrap()
    };
    build(&one, "one/dep");
    cache.wait_for("puts", 1);
    let object = build(&two, "other/two/dep");
    cache.wait_for("hits", 1);
    assert!(holds(&object, "include/dep.h"));
    names_none_of(&object, &one);
    names_none_of(&object, &two.join("dep"));
}

/// Rule K treats an extra root as the project root: a quoted `-D` path in the extra root that
/// reaches the object (`-g3` records the macro) stays per folder, and the same define unused is
/// shared. The second clone's objects name no path of the first clone.
#[test]
fn a_path_define_in_an_extra_root_that_reaches_the_object_stays_per_folder() {
    let cache = CppSandbox::new();
    let (one, two) = (cache.path("one"), cache.path("other/two"));
    for clone in [&one, &two] {
        clone_with_outside_dep(clone);
        std::fs::write(clone.join("proj/src/g3.c"), UNUSED_ROOT).unwrap();
        std::fs::write(clone.join("proj/src/control.c"), UNUSED_ROOT).unwrap();
    }
    let build = |clone: &Path| {
        let dep = text(&clone.join("dep"));
        let define = format!("-DDEP=\"{dep}/data\"");
        let env = [("SLICECACHE_EXTRA_ROOTS", dep.as_str())];
        let proj = clone.join("proj");
        let g3 = ["-g3", define.as_str(), "-c", "src/g3.c", "-o", "g3.o"];
        compile_with(&cache, &proj, &g3, &env);
        let control = [
            "-g",
            define.as_str(),
            "-c",
            "src/control.c",
            "-o",
            "control.o",
        ];
        compile_with(&cache, &proj, &control, &env);
    };
    build(&one);
    cache.wait_for("puts", 2);
    build(&two);
    // Only the control is a hit.
    assert_eq!(cache.wait_for("puts", 3)["hits"], 1);
    for name in ["g3.o", "control.o"] {
        let object = std::fs::read(two.join("proj").join(name)).unwrap();
        names_none_of(&object, &one);
    }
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
        cache.ready("cc", &build, env);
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
        cache.ready("cc", clone, env);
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

/// `SCCACHE_DIRECT=true` in the build does not turn on direct mode when slicecache has it off
/// (`SLICECACHE_DIRECT_MODE=false`, set here, because direct mode is on by default).
#[test]
fn direct_mode_stays_off() {
    let mut cache = CppSandbox::new();
    cache.env("SLICECACHE_DIRECT_MODE", "false");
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
/// several clients start a server, and one of them wins. Each entry must be stored, or counted
/// as a lost put: a put never waits for the open of the store, so a compile that ends before it
/// has its put lost (late_cache.rs). sccache counts each such put as a write
/// error, and no other write error may come.
///
/// A smoke test: on a machine with no other load it passed also before the fixes that it
/// checks. Under load (three copies of this test binary at once) it lost each put until a
/// server that loses the socket stopped opening the store. The tests that fail every time are
/// `a_server_that_loses_the_socket_never_opens_the_store` and the tests in `late_cache.rs`.
///
/// A client stops waiting for the start of its server after `server_startup_timeout_ms` (10
/// s) and then compiles without the cache, by design. A busy machine can make the start longer
/// (load 550: 12 to 19 s). So the test counts only the compiles that reached the server.
#[test]
fn a_parallel_build_from_a_cold_start_stores_or_counts_each_entry() {
    const FILES: usize = 16;
    const SLOW_START: &str = "compiling locally instead: Timed out waiting for server startup";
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
    let mut reached = 0;
    for compile in compiles {
        let out = compile.wait_with_output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        if !stderr.contains(SLOW_START) {
            assert!(!stderr.contains("compiling locally instead"), "{stderr}");
            reached += 1;
        }
    }
    let mut stats = serde_json::Value::Null;
    let count = |stats: &serde_json::Value, name: &str| stats[name].as_u64().unwrap_or_default();
    poll(
        Duration::from_secs(60),
        "not each put is stored or lost",
        || {
            stats = cache.stats();
            count(&stats, "puts") + count(&stats, "lost_puts") == reached
        },
    );
    let shown = cache.show_stats();
    let errors = shown.lines().find(|l| l.starts_with("Cache write errors"));
    let lost = count(&stats, "lost_puts");
    assert!(
        errors.unwrap().ends_with(&format!(" {lost}")),
        "{stats}\n{shown}"
    );
}

/// The client of a compile waits `server_startup_timeout_ms` (10 s) for the start notice of the
/// server that it starts, and on a busy machine the start can take longer. The server must then
/// go on, so that the next compiles reach it. With 1 ms the client always stops waiting first.
/// Before, the server ended when it could not send its notice: each compile started a server
/// that ended, compiled without the cache, and no put came ('Compile requests 0', 'puts is not
/// N' under load).
#[test]
fn a_server_whose_start_notice_is_late_serves_the_next_compiles() {
    let cache = CppSandbox::new();
    cache.first_compile_starts_the_server();
    std::fs::write(
        cache.path("sccache.conf"),
        "server_startup_timeout_ms = 1\n",
    )
    .unwrap();
    let root = cache.path("p");
    std::fs::create_dir_all(&root).unwrap();
    for name in ["a", "b"] {
        let text = format!("int {name}(void) {{ return 1; }}\n");
        std::fs::write(root.join(format!("{name}.c")), text).unwrap();
    }
    // Its client can give up before the server listens: then it compiles without the cache.
    cache.cc(&root, "cc", &["-c", "a.c", "-o", "a.o"]);
    let daemon = cache.store().join("daemon.sock");
    wait_for_listener(&daemon, Duration::from_secs(120), "no server has the store");
    cache.cc(&root, "cc", &["-c", "b.c", "-o", "b.o"]);
    cache.wait_at_least("puts", 1);
}

/// Our `sccache` under another name wraps the program of that name that comes next on PATH.
/// With no such program, it is sccache: else it would send a compile of itself to the server,
/// and each probe of the server would run it again, with no end.
#[test]
fn sccache_under_another_name_with_no_such_program_is_sccache() {
    let mut cache = CppSandbox::new();
    // If it takes itself for a compiler, it must fail and not compile locally, which would
    // start it again.
    cache.env("SCCACHE_IGNORE_SERVER_IO_ERROR", "0");
    let link = cache.path("bin/sccache1");
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_sccache"), &link).unwrap();
    warm_up(Path::new(env!("CARGO_BIN_EXE_sccache")));
    let mut child = cache
        .command(&link, &cache.path(""))
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("sccache1 --version runs after 120 s");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{stderr}");
    assert!(stdout.starts_with("sccache "), "{stdout}");
    assert!(!cache.server_socket().exists(), "a server started");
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

/// The variant number of `Request::Shutdown` of sccache in its bincode frame: the stop.
const SHUTDOWN: u32 = 3;

/// A fake server of an older release on `socket`: it takes each connection, reads the variant
/// number of its request (if one comes), and closes it. It counts the connections.
struct OldServer {
    socket: PathBuf,
    count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    requests: std::sync::Arc<std::sync::Mutex<Vec<u32>>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    accepts: Option<std::thread::JoinHandle<()>>,
}

impl OldServer {
    fn new(socket: PathBuf) -> OldServer {
        use std::sync::atomic::Ordering;
        let folder = socket.parent().unwrap();
        let _ = std::fs::DirBuilder::new().mode(0o700).create(folder); // it can exist
        let _ = std::fs::remove_file(&socket);
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let count = std::sync::Arc::<std::sync::atomic::AtomicUsize>::default();
        let requests = std::sync::Arc::<std::sync::Mutex<Vec<u32>>>::default();
        let stop = std::sync::Arc::<std::sync::atomic::AtomicBool>::default();
        let accepts = {
            let (count, stop) = (std::sync::Arc::clone(&count), stop.clone());
            let requests = requests.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            count.fetch_add(1, Ordering::SeqCst);
                            if let Some(request) = request_of(stream) {
                                requests.lock().unwrap().push(request);
                            }
                        }
                        Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
                    }
                }
            })
        };
        OldServer {
            socket,
            count,
            requests,
            stop,
            accepts: Some(accepts),
        }
    }

    /// How many connections came.
    fn connections(&self) -> usize {
        self.count.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The variant numbers of the requests that came.
    fn requests(&self) -> Vec<u32> {
        self.requests.lock().unwrap().clone()
    }
}

/// The variant number of the request on `stream`: a frame of sccache is a 4-byte length and
/// then the bincode of the request, whose first 4 bytes are the variant number. `None` when the
/// peer closes first, as a probe for the process of the server does, or sends nothing in 2 s.
fn request_of(mut stream: std::os::unix::net::UnixStream) -> Option<u32> {
    use std::io::Read;
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut head = [0; 8];
    stream.read_exact(&mut head).ok()?;
    Some(u32::from_le_bytes(head[4..].try_into().unwrap()))
}

impl Drop for OldServer {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(accepts) = self.accepts.take() {
            let _ = accepts.join();
        }
        let _ = std::fs::remove_file(&self.socket);
    }
}

/// Up to 0.4.0 the server socket had another name. A server of such a release keeps the lock
/// of the store after an update, so `sccache --stop-server` (which setup runs) stops it too.
#[test]
fn stop_server_also_stops_a_server_under_the_old_socket_name() {
    let cache = CppSandbox::new();
    let old = slicecache::old_sccache_socket(&cache.store());
    assert_ne!(old, cache.server_socket());
    let old = OldServer::new(old);
    let _ = cache.sccache(&["--stop-server"]);
    // One connection checks that it runs, the next asks it to stop.
    assert!(old.connections() >= 2, "{}", old.connections());
}

/// Before generation 2 of the requests (the client sends the jobserver of the build with a
/// compile), the socket had no generation in its name. A new client never sends a request to a
/// server of such a release: on macOS that server would keep the descriptors of each compile
/// open until it ends. A new server stops it when it starts, so that it gets the store: the
/// stop is the only request that the old server gets.
#[test]
fn a_new_client_never_uses_a_server_under_the_previous_socket_name() {
    let cache = CppSandbox::new();
    let previous = slicecache::previous_sccache_socket(&cache.store());
    assert_ne!(previous, cache.server_socket());
    let previous = OldServer::new(previous);
    let stats = cache.sccache(&["--show-stats"]);
    assert!(
        stats.status.success(),
        "{}",
        String::from_utf8_lossy(&stats.stderr)
    );
    assert_eq!(
        previous.connections(),
        0,
        "a new client used the old server"
    );
    cache.start_server();
    poll(
        Duration::from_secs(60),
        "the new server sent no stop",
        || previous.requests().contains(&SHUTDOWN),
    );
    let requests = previous.requests();
    assert!(
        requests.iter().all(|request| *request == SHUTDOWN),
        "the old server got other requests than the stop: {requests:?}"
    );
}

/// A C file that does not use the macro `ROOT`.
const UNUSED_ROOT: &str = "int u(void) { return 1; }\n";

/// `-DROOT="<root>/a"`, a path of the clone in a quoted define, as CMake writes it.
fn root_define(root: &Path) -> String {
    format!("-DROOT=\"{}/a\"", text(root))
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
    // A pragma that names the path define only through another macro.
    (
        "pragma_y.c",
        "#define Y ROOT\n#pragma message(Y)\nint py(void) { return 3; }\n",
        &[],
    ),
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
        std::fs::write(root.join("src/long_g3.c"), UNUSED_ROOT).unwrap();
        std::fs::write(root.join("src/xclang_g3.c"), UNUSED_ROOT).unwrap();
    }
    // Only clang takes `-Xclang`; `cc` is gcc on the Linux runner.
    let clang = cache
        .command("cc", &one)
        .arg("--version")
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("clang"));
    // The cases besides `REACHES_THE_OBJECT` that must miss, as their source names.
    let mut misses = vec!["wp.c", "bare_g3.c", "long_g3.c"];
    if clang {
        misses.push("xclang_g3.c");
    } else {
        eprintln!("skipped: the -Xclang case (cc is not clang)");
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
        // The long spelling of -D, which gcc and clang both take.
        let long = format!("--define-macro=ROOT={}/a", text(root));
        compile("long_g3.c", &[&long, "-g3"]);
        // The define goes to clang past the driver.
        if clang {
            let xclang = format!("-DROOT={}/a", text(root));
            compile("xclang_g3.c", &["-Xclang", &xclang, "-g3"]);
        }
    };
    // The control and each case that must miss.
    let n = (REACHES_THE_OBJECT.len() + 1 + misses.len()) as u64;
    build(&one);
    cache.wait_for("puts", n);
    build(&two);
    // Only the control is a hit.
    assert_eq!(cache.wait_for("puts", 2 * n - 1)["hits"], 1);
    let names = REACHES_THE_OBJECT.iter().map(|(name, _, _)| *name);
    for name in names.chain(misses) {
        let object = std::fs::read(two.join(name.replace(".c", ".o"))).unwrap();
        names_none_of(&object, &one);
    }
}
