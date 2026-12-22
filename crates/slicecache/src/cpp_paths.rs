//! Paths of C and C++ compiles: a compile in another clone of the project gets the same key, and
//! its object holds paths relative to the project root.
//!
//! For a C-family compile, the root of the project is a basedir of sccache, so it leaves the key,
//! and the compiler gets `-ffile-prefix-map=<root>=.` for both spellings of the root (as written,
//! and with no symbolic link), so `__FILE__` and the debug info say `./src/...`. Basedir and map
//! always go together: a basedir without a map gives another clone an object with the paths of
//! the first clone.
//!
//! No fault here may stop a build: when a path cannot be read, the compile stays as it is.

use sccache::CompileHook;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

const BASEDIRS: &str = "SCCACHE_BASEDIRS";

/// What the rule needs to know of the file system.
pub trait FsProbe: Send + Sync {
    fn exists(&self, path: &Path) -> bool;
    /// The path with no symbolic link, or `None` when it cannot be found.
    fn canonicalize(&self, path: &Path) -> Option<PathBuf>;
}

/// The file system of the machine.
pub struct RealFs;

impl FsProbe for RealFs {
    fn exists(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok()
    }

    fn canonicalize(&self, path: &Path) -> Option<PathBuf> {
        std::fs::canonicalize(path).ok()
    }
}

/// Flags of C compilers that take the next argument as their value.
const TAKES_VALUE: [&str; 22] = [
    "-o",
    "-MF",
    "-MT",
    "-MQ",
    "-I",
    "-D",
    "-U",
    "-include",
    "-imacros",
    "-isystem",
    "-iquote",
    "-idirafter",
    "-isysroot",
    "-x",
    "-arch",
    "-target",
    "-Xclang",
    "-Xpreprocessor",
    "-Xassembler",
    "-Xlinker",
    "-F",
    "-L",
];

/// Extensions of C-family sources. Case matters: `.C` is C++ and `.S` is preprocessed assembly.
const C_FAMILY: [&str; 11] = [
    "c", "cc", "cp", "cpp", "cxx", "c++", "C", "m", "mm", "S", "sx",
];

/// The one C-family input of a compile line, or none when the line is not such a compile.
fn c_family_input(cmdline: &[OsString]) -> Option<&OsStr> {
    let mut compile = false;
    let mut inputs = Vec::new();
    let mut all = cmdline.iter();
    while let Some(arg) = all.next() {
        let bytes = arg.as_encoded_bytes();
        if arg == "--crate-name" || bytes.starts_with(b"--crate-name=") || bytes.starts_with(b"@") {
            return None;
        }
        if arg == "-c" {
            compile = true;
        } else if TAKES_VALUE.iter().any(|f| arg == *f) {
            all.next();
        } else if !bytes.starts_with(b"-") {
            inputs.push(arg.as_os_str());
        }
    }
    let [input] = inputs[..] else {
        return None;
    };
    let extension = Path::new(input).extension()?.to_str()?;
    (compile && C_FAMILY.contains(&extension)).then_some(input)
}

/// The nearest folder above `source` that holds a `.git` entry. A `.git` file (a worktree or a
/// submodule) counts, so a submodule is its own root.
fn find_root(source: &Path, probe: &dyn FsProbe) -> Option<PathBuf> {
    source
        .ancestors()
        .skip(1)
        .find(|folder| probe.exists(&folder.join(".git")))
        .map(Path::to_path_buf)
}

/// The two spellings of `folder`: as found, then with no symbolic link. `None` when a spelling
/// cannot be a basedir: it is not UTF-8, it holds the `:` that separates basedirs, or the folder
/// cannot be resolved.
fn spellings(folder: &Path, probe: &dyn FsProbe) -> Option<[String; 2]> {
    let real = probe.canonicalize(folder)?;
    let usable = |path: &Path| {
        let text = path.to_str().filter(|text| !text.contains(':'))?;
        Some(text.to_owned())
    };
    Some([usable(folder)?, usable(&real)?])
}

/// The C/C++ path rule as the hook of the linked sccache.
pub struct CppPaths<P: FsProbe> {
    probe: P,
}

impl<P: FsProbe> CppPaths<P> {
    pub fn new(probe: P) -> Self {
        CppPaths { probe }
    }
}

impl<P: FsProbe> CompileHook for CppPaths<P> {
    fn before_compile(
        &self,
        _exe: &OsStr,
        cmdline: &mut Vec<OsString>,
        env_vars: &mut Vec<(OsString, OsString)>,
        cwd: &Path,
    ) {
        let Some(input) = c_family_input(cmdline) else {
            return;
        };
        let source = cwd.join(input);
        let Some(root) = find_root(&source, &self.probe) else {
            return;
        };
        let Some(spellings) = spellings(&root, &self.probe) else {
            return;
        };
        cmdline.extend(
            spellings
                .iter()
                .map(|folder| format!("-ffile-prefix-map={folder}=.").into()),
        );
        set_var(env_vars, BASEDIRS, spellings.join(":"));
    }
}

/// Set `name` in `env_vars`: replace the value that is there, or add the variable.
fn set_var(env_vars: &mut Vec<(OsString, OsString)>, name: &str, value: String) {
    match env_vars.iter_mut().find(|(k, _)| k == name) {
        Some((_, v)) => *v = value.into(),
        None => env_vars.push((name.into(), value.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    /// A file system in memory: paths that exist, and the real path of some.
    #[derive(Default)]
    struct FakeFs {
        existing: HashSet<PathBuf>,
        real: HashMap<PathBuf, PathBuf>,
    }

    impl FakeFs {
        fn with(mut self, path: &str) -> Self {
            self.existing.insert(path.into());
            self
        }

        fn real(mut self, path: &str, real: &str) -> Self {
            self.real.insert(path.into(), real.into());
            self
        }
    }

    impl FsProbe for FakeFs {
        fn exists(&self, path: &Path) -> bool {
            self.existing.contains(path)
        }

        fn canonicalize(&self, path: &Path) -> Option<PathBuf> {
            self.real.get(path).cloned()
        }
    }

    fn line(text: &str) -> Vec<OsString> {
        text.split(' ').map(OsString::from).collect()
    }

    fn input(text: &str) -> Option<String> {
        let cmdline = line(text);
        c_family_input(&cmdline).map(|i| i.to_str().unwrap().to_owned())
    }

    #[test]
    fn a_compile_line_has_its_one_c_family_input() {
        assert_eq!(input("-c src/a.c -o a.o").as_deref(), Some("src/a.c"));
        assert_eq!(input("-o a.c.o -c b.cpp").as_deref(), Some("b.cpp"));
        assert_eq!(input("-c a.C").as_deref(), Some("a.C"));
        assert_eq!(input("-c a.S").as_deref(), Some("a.S"));
    }

    #[test]
    fn other_lines_have_no_input() {
        assert_eq!(input("a.o b.o -o app"), None); // a link
        assert_eq!(input("--crate-name x src/lib.rs -c x"), None);
        assert_eq!(input("--crate-name=x -c a.c"), None);
        assert_eq!(input("-c a.c b.c"), None);
        assert_eq!(input("-c k.cu -o k.o"), None);
        assert_eq!(input("-c a.s"), None);
        assert_eq!(input("@args.rsp"), None);
        assert_eq!(input("-c @args.rsp a.c"), None);
        assert_eq!(input("-c -o a.c"), None); // the value of -o is no input
    }

    #[test]
    fn the_nearest_git_entry_gives_the_root() {
        let fs = FakeFs::default().with("/a/.git").with("/a/sub/.git");
        let root = |source: &str| find_root(Path::new(source), &fs);
        assert_eq!(root("/a/sub/src/x.c"), Some("/a/sub".into()));
        assert_eq!(root("/a/src/x.c"), Some("/a".into()));
        assert_eq!(root("/b/x.c"), None);
    }

    fn compile(fs: FakeFs, text: &str, cwd: &str) -> (Vec<OsString>, Vec<(OsString, OsString)>) {
        let mut cmdline = line(text);
        let mut env_vars = vec![(OsString::from(BASEDIRS), OsString::from(cwd))];
        let hook = CppPaths::new(fs);
        hook.before_compile("cc".as_ref(), &mut cmdline, &mut env_vars, Path::new(cwd));
        (cmdline, env_vars)
    }

    #[test]
    fn a_root_gets_two_maps_and_two_basedirs_logical_first() {
        let fs = FakeFs::default()
            .with("/tmp/p/.git")
            .real("/tmp/p", "/private/tmp/p");
        let (cmdline, env_vars) = compile(fs, "-c src/a.c -o a.o", "/tmp/p");
        assert_eq!(
            cmdline[4..],
            line("-ffile-prefix-map=/tmp/p=. -ffile-prefix-map=/private/tmp/p=.")
        );
        assert_eq!(
            env_vars,
            [(BASEDIRS.into(), "/tmp/p:/private/tmp/p".into())]
        );
    }

    #[test]
    fn equal_spellings_still_give_two_maps() {
        let fs = FakeFs::default().with("/h/p/.git").real("/h/p", "/h/p");
        let (cmdline, _) = compile(fs, "-c /h/p/src/a.c", "/h/p/build");
        assert_eq!(
            cmdline[2..],
            line("-ffile-prefix-map=/h/p=. -ffile-prefix-map=/h/p=.")
        );
    }

    #[test]
    fn a_root_that_cannot_be_resolved_changes_nothing() {
        let fs = FakeFs::default().with("/p/.git");
        let (cmdline, env_vars) = compile(fs, "-c src/a.c", "/p");
        assert_eq!(cmdline, line("-c src/a.c"));
        assert_eq!(env_vars, [(BASEDIRS.into(), "/p".into())]);
    }
}
