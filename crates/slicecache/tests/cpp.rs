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
