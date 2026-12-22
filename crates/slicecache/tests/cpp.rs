//! C and C++ compiles through the program `sccache`.

mod common;

use common::cpp::{CppSandbox, copy_tree, holds};
use std::path::Path;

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
