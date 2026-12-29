//! Paths of C and C++ compiles: a compile in another clone of the project gets the same key, and
//! its object holds paths relative to the project root.
//!
//! For a C-family compile, the root of the project is a basedir of sccache, so it leaves the key,
//! and the compiler gets `-ffile-prefix-map=<root>=.` for both spellings of the root (as written,
//! and with no symbolic link), so `__FILE__` and the debug info say `./src/...`. Basedir and map
//! always go together: a basedir without a map gives another clone an object with the paths of
//! the first clone.
//!
//! The rule, in this order:
//! 1. The user set `SCCACHE_BASEDIRS` (also to the empty value): no change. This is the off
//!    switch.
//! 2. A rustc line (the program is rustc, or `--crate-name`): no change (D-09, D-10).
//! 3. Not one C-family `-c` compile, or a prefix map of the user on the line: no basedir.
//!    A compiler that is not GCC or Clang by its name (`nvcc`, `tcc`, ...), or one that is too
//!    old for `-ffile-prefix-map` (GCC before 8, Clang before 10, Apple clang before 13, see
//!    [`crate::compiler_version`]): no map, and a key per folder as in 6.
//! 4. The root: `SLICECACHE_PROJECT_ROOT` (else the key `project_root` of the config file) when
//!    it holds the source, else the nearest `.git` above the source, else the cwd when it holds
//!    the source. A root of `/` is no root.
//! 5. A root: two maps and two basedirs for it, and also for the cwd when the cwd is outside it.
//!    "Outside" is decided on the real folders, because the compiler records the real cwd: a
//!    build folder that is a link out of the root is outside it. Each folder of
//!    `SLICECACHE_EXTRA_ROOTS` (`:` between them; else the key `extra_roots`) gets two maps and
//!    two basedirs too, unless the root holds it; an entry that is not absolute, is `/`, cannot
//!    be resolved or holds `:` or `=` is skipped. When step 4 finds no root, an extra root that
//!    holds the source is the root.
//! 6. No root: no basedir, no map, and the folders go into `SCCACHE_C_CUSTOM_CACHE_BUSTER`, so
//!    another folder misses.
//!
//! "No basedir" is `SCCACHE_BASEDIRS` set to the empty value, never removed: an absent variable
//! gives the basedirs of the server. No fault here may stop a build: when a path cannot be read,
//! the compile gets no basedir and no map.

use crate::compiler_version::PrefixMapSupport;
use sccache::CompileHook;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

const BASEDIRS: &str = "SCCACHE_BASEDIRS";
const BUSTER: &str = "SCCACHE_C_CUSTOM_CACHE_BUSTER";
/// The root of the project, for a tree with no `.git`.
const PROJECT_ROOT: &str = "SLICECACHE_PROJECT_ROOT";
/// More folders that get the maps and basedirs of the root, separated by `:`: a dependency
/// outside the project (googletest in another folder) that is at another path on each machine.
const EXTRA_ROOTS: &str = "SLICECACHE_EXTRA_ROOTS";

/// What the rule needs to know of the file system.
pub trait FsProbe: Send + Sync {
    fn exists(&self, path: &Path) -> bool;
    /// The path with no symbolic link, or `None` when it cannot be found.
    fn canonicalize(&self, path: &Path) -> Option<PathBuf>;
    /// True when the two paths name the same folder.
    fn same_folder(&self, a: &Path, b: &Path) -> bool;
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

    fn same_folder(&self, a: &Path, b: &Path) -> bool {
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
            _ => false,
        }
    }
}

/// Flags of C compilers that take the next argument as their value.
const TAKES_VALUE: &[&str] = &[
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
    "-arch",
    "-target",
    "-Xclang",
    "-Xpreprocessor",
    "-Xassembler",
    "-Xlinker",
    "-F",
    "-L",
    "-iframework",
    "-include-pch",
    "--param",
    "-iprefix",
    "-iwithprefix",
    "-iwithprefixbefore",
    "-iwithsysroot",
    "-ivfsoverlay",
    "-isystem-after",
    "-cxx-isystem",
    "-MJ",
    "--sysroot",
    "-index-store-path",
    "--serialize-diagnostics",
    "-dumpdir",
    "-dumpbase",
    "-aux-info",
];

/// Extensions of C-family sources, as GCC knows them. Case matters: `.C` and `.CPP` are C++,
/// `.M` is Objective-C++ and `.S` is preprocessed assembly.
const C_FAMILY: [&str; 13] = [
    "c", "cc", "cp", "cpp", "cxx", "c++", "C", "CPP", "m", "mm", "M", "S", "sx",
];

/// Languages of `-x` that the rule accepts, for an input with any extension.
const C_LANGUAGES: [&str; 5] = [
    "c",
    "c++",
    "objective-c",
    "objective-c++",
    "assembler-with-cpp",
];

/// Path maps of the user. A line with one keeps its paths as the user wants them.
const USER_MAPS: [&str; 5] = [
    "-ffile-prefix-map",
    "-fdebug-prefix-map",
    "-fmacro-prefix-map",
    "-fprofile-prefix-map",
    "-fcoverage-prefix-map",
];

/// The file name of the compiler, or `""`.
fn exe_name(exe: &OsStr) -> &str {
    let name = Path::new(exe).file_name().and_then(OsStr::to_str);
    name.unwrap_or_default()
}

/// Names of GCC and Clang. Only these can get `-ffile-prefix-map`, and only when they are new
/// enough (see [`crate::compiler_version`]).
const MAP_COMPILERS: [&str; 6] = ["cc", "c++", "gcc", "g++", "clang", "clang++"];

/// True when the compiler is GCC or Clang by its name: one of [`MAP_COMPILERS`], also after a
/// target (`x86_64-linux-gnu-gcc`) and with a version (`gcc-14`, `clang++-18`). The hook runs
/// before sccache knows the kind of the compiler, so the name decides.
fn takes_prefix_map(exe: &OsStr) -> bool {
    let name = exe_name(exe);
    let name = match name.rsplit_once('-') {
        Some((head, version))
            if !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit() || b == b'.') =>
        {
            head
        }
        _ => name,
    };
    MAP_COMPILERS.iter().any(|compiler| {
        name.strip_suffix(compiler)
            .is_some_and(|target| target.is_empty() || target.ends_with('-'))
    })
}

/// A rustc line: the program is rustc (also with its arguments in an `@file`, which cargo uses
/// for a long line), or the line has `--crate-name`.
fn is_rustc(exe: &OsStr, cmdline: &[OsString]) -> bool {
    let name = exe_name(exe);
    name.starts_with("rustc")
        || name.starts_with("clippy-driver")
        || cmdline.iter().any(|arg| {
            arg == "--crate-name" || arg.as_encoded_bytes().starts_with(b"--crate-name=")
        })
}

fn has_user_map(cmdline: &[OsString]) -> bool {
    cmdline.iter().any(|arg| {
        let bytes = arg.as_encoded_bytes();
        USER_MAPS
            .iter()
            .any(|map| bytes.starts_with(map.as_bytes()))
    })
}

/// The one C-family input of a compile line, or none when the line is not such a compile: it
/// needs `-c`, no `-E`, no response file, no `--` (the maps that the hook appends would come
/// after it and be input files), and one input. The `-x` language in force at the input
/// decides; with none (or `-x none`) the extension does.
fn c_family_input(cmdline: &[OsString]) -> Option<&OsStr> {
    let mut compile = false;
    // `None`: by extension; else whether the language of `-x` is accepted.
    let mut language: Option<bool> = None;
    let mut inputs = Vec::new();
    let mut all = cmdline.iter();
    while let Some(arg) = all.next() {
        let bytes = arg.as_encoded_bytes();
        if bytes.starts_with(b"@") || arg == "-E" || arg == "--" {
            return None;
        }
        if arg == "-c" {
            compile = true;
        } else if arg == "-x" || bytes.starts_with(b"-x") {
            let value = if arg == "-x" {
                all.next()?.to_str()?
            } else {
                arg.to_str()?.strip_prefix("-x")?
            };
            language = (value != "none").then(|| C_LANGUAGES.contains(&value));
        } else if TAKES_VALUE.iter().any(|f| arg == *f) {
            all.next();
        } else if !bytes.starts_with(b"-") {
            inputs.push((arg.as_os_str(), language));
        }
    }
    let [(input, language)] = inputs[..] else {
        if compile && inputs.len() > 1 {
            // Maybe the value of an option that is not in TAKES_VALUE.
            tracing::debug!("no shared key: this compile seems to have inputs {inputs:?}");
        }
        return None;
    };
    let accepted = match language {
        Some(accepted) => accepted,
        None => {
            let extension = Path::new(input).extension().and_then(OsStr::to_str);
            extension.is_some_and(|e| C_FAMILY.contains(&e))
        }
    };
    (compile && accepted).then_some(input)
}

/// `path` with `.` and `..` removed, without a look at the file system.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn is_slash(path: &Path) -> bool {
    path == Path::new("/")
}

/// The change to one compile.
#[derive(Debug, Default, PartialEq)]
struct Change {
    /// Arguments to append.
    flags: Vec<String>,
    /// The new value of `SCCACHE_BASEDIRS`.
    basedirs: Option<String>,
    /// The new value of `SCCACHE_C_CUSTOM_CACHE_BUSTER`.
    buster: Option<OsString>,
}

impl Change {
    /// No basedir and no map.
    fn no_basedir() -> Change {
        Change {
            basedirs: Some(String::new()),
            ..Change::default()
        }
    }
}

/// The two roots of the config file (keys `project_root` and `extra_roots`). For each, the
/// variable in the environment of the compile wins when it is set, also to the empty value.
#[derive(Clone, Debug, Default)]
pub struct FileRoots {
    pub project_root: Option<PathBuf>,
    pub extra_roots: Vec<PathBuf>,
}

/// The C/C++ path rule as the hook of the linked sccache.
pub struct CppPaths<P: FsProbe> {
    probe: P,
    /// The roots of the config file.
    file: FileRoots,
    /// Whether a compiler takes `-ffile-prefix-map`; asked last, only for GCC or Clang by name.
    compilers: Box<dyn PrefixMapSupport>,
    /// The user set `SCCACHE_BASEDIRS` before slicecache changed the environment.
    user_basedirs: bool,
    /// `PWD` of the process, which sccache removes from the environment of the compile.
    pwd: Option<OsString>,
}

impl<P: FsProbe> CppPaths<P> {
    pub fn new(
        probe: P,
        compilers: Box<dyn PrefixMapSupport>,
        user_basedirs: bool,
        pwd: Option<OsString>,
    ) -> Self {
        CppPaths {
            probe,
            file: FileRoots::default(),
            compilers,
            user_basedirs,
            pwd,
        }
    }

    /// The hook with the roots of the config file.
    pub fn with_file_roots(self, file: FileRoots) -> Self {
        CppPaths { file, ..self }
    }

    /// The cwd as the shell spells it: `PWD` when it names the same folder, else `cwd`.
    fn logical_cwd(&self, cwd: &Path) -> PathBuf {
        match self.pwd.as_deref().map(Path::new) {
            Some(pwd) if pwd.is_absolute() && self.probe.same_folder(pwd, cwd) => lexical(pwd),
            _ => lexical(cwd),
        }
    }

    /// True when the real folder of the compile is in the real root. The compiler records this
    /// folder, not the spelling of `PWD`, because sccache removes `PWD` from the environment of
    /// the compile. `physical` is the cwd from the system, which has no symbolic link.
    fn cwd_in_root(&self, root: &Path, physical: &Path) -> bool {
        let real_cwd = self
            .probe
            .canonicalize(physical)
            .unwrap_or_else(|| physical.to_path_buf());
        self.probe
            .canonicalize(root)
            .is_some_and(|real_root| real_cwd.starts_with(real_root))
    }

    /// True when `folder` holds `path`, as written or with no symbolic links.
    fn holds(&self, folder: &Path, path: &Path) -> bool {
        if path.starts_with(folder) {
            return true;
        }
        let real = |p: &Path| self.probe.canonicalize(p);
        matches!((real(folder), real(path)), (Some(f), Some(p)) if p.starts_with(&f))
    }

    /// The nearest folder above `source` that holds a `.git` entry. A `.git` file (a worktree or
    /// a submodule) counts, so a submodule is its own root.
    fn git_root(&self, source: &Path) -> Option<PathBuf> {
        source
            .ancestors()
            .skip(1)
            .find(|folder| self.probe.exists(&folder.join(".git")))
            .map(Path::to_path_buf)
    }

    /// The root of the project of `source`, or `None`.
    fn root(
        &self,
        source: &Path,
        cwd: &Path,
        env_vars: &[(OsString, OsString)],
        extras: &[PathBuf],
    ) -> Option<PathBuf> {
        let wanted = match env_vars.iter().find(|(k, _)| k == PROJECT_ROOT) {
            Some((_, value)) => Some(lexical(Path::new(value))),
            None => self.file.project_root.as_deref().map(lexical),
        };
        if let Some(root) = wanted
            && root.is_absolute()
            && !is_slash(&root)
            && self.holds(&root, source)
        {
            return Some(root);
        }
        if let Some(root) = self.git_root(source) {
            return (!is_slash(&root)).then_some(root);
        }
        if !is_slash(cwd) && self.holds(cwd, source) {
            return Some(cwd.to_path_buf());
        }
        extras
            .iter()
            .find(|extra| self.holds(extra, source))
            .cloned()
    }

    /// The folders of `SLICECACHE_EXTRA_ROOTS`, else of the config file, that can be a basedir
    /// and a map, each once.
    fn extra_roots(&self, env_vars: &[(OsString, OsString)]) -> Vec<PathBuf> {
        let parts: Vec<PathBuf> = match env_vars.iter().find(|(k, _)| k == EXTRA_ROOTS) {
            Some((_, value)) => std::env::split_paths(value).collect(),
            None => self.file.extra_roots.clone(),
        };
        let mut out: Vec<PathBuf> = Vec::new();
        for part in parts {
            let folder = lexical(&part);
            if folder.is_absolute() && self.spellings(&folder).is_some() && !out.contains(&folder) {
                out.push(folder);
            }
        }
        out
    }

    /// The two spellings of `folder`: as found, then with no symbolic link. `None` when a
    /// spelling cannot be a basedir and a map: it is not UTF-8, it holds the `:` that separates
    /// basedirs or the `=` where the compiler splits a map, it is `/` (a map `/=.` changes each
    /// absolute path), or the folder cannot be resolved.
    fn spellings(&self, folder: &Path) -> Option<[String; 2]> {
        let real = self.probe.canonicalize(folder)?;
        let usable = |path: &Path| {
            if is_slash(path) {
                return None;
            }
            let text = path.to_str().filter(|text| !text.contains([':', '=']))?;
            Some(text.to_owned())
        };
        Some([usable(folder)?, usable(&real)?])
    }

    fn decide(
        &self,
        exe: &OsStr,
        cmdline: &[OsString],
        env_vars: &[(OsString, OsString)],
        cwd: &Path,
    ) -> Change {
        if self.user_basedirs || is_rustc(exe, cmdline) {
            return Change::default();
        }
        let Some(input) = c_family_input(cmdline) else {
            return Change::no_basedir();
        };
        if has_user_map(cmdline) {
            return Change::no_basedir();
        }
        let physical = cwd;
        let cwd = self.logical_cwd(physical);
        let source = lexical(&cwd.join(input));
        if !takes_prefix_map(exe) {
            return self.per_folder(&source, &cwd, env_vars);
        }
        let extras = self.extra_roots(env_vars);
        let shared = self
            .root(&source, &cwd, env_vars, &extras)
            .and_then(|root| {
                let mut folders = vec![root.clone()];
                let others = extras.iter().filter(|extra| !self.holds(&root, extra));
                folders.extend(others.cloned());
                // The spellings of the cwd are the logical one and the real one, so both get a map.
                if !self.cwd_in_root(&root, physical) {
                    folders.push(cwd.clone());
                }
                let spellings = folders
                    .iter()
                    .map(|folder| self.spellings(folder))
                    .collect::<Option<Vec<_>>>()?;
                let mut spellings = spellings.concat();
                // Both compilers compare a map by text, not by path component. GCC takes the last
                // map that matches and Clang the longest, so the longer spelling comes later. Equal
                // spellings stay: the number of maps is part of the key. A folder whose name only
                // starts with a mapped name (`proj-src` beside `proj`) still gets `.-src/...` in
                // its paths, but such a path is no basedir, so the key holds it.
                spellings.sort_by_key(String::len);
                Some(spellings)
            });
        // The probe of the version comes last, so other compiles do not pay for it.
        let shared = shared.filter(|_| self.compilers.takes_prefix_map(exe, env_vars, physical));
        match shared {
            Some(spellings) => Change {
                flags: spellings
                    .iter()
                    .map(|folder| format!("-ffile-prefix-map={folder}=."))
                    .collect(),
                basedirs: Some(spellings.join(":")),
                buster: None,
            },
            None => self.per_folder(&source, &cwd, env_vars),
        }
    }

    /// No root: the key holds the real cwd and the real folder of the source, after a value
    /// that the user set.
    fn per_folder(&self, source: &Path, cwd: &Path, env_vars: &[(OsString, OsString)]) -> Change {
        let real = |p: &Path| {
            self.probe
                .canonicalize(p)
                .unwrap_or_else(|| p.to_path_buf())
        };
        let folder = source.parent().unwrap_or(source);
        let mut buster = env_vars
            .iter()
            .find(|(k, _)| k == BUSTER)
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        for part in [real(cwd), real(folder)] {
            buster.push(":");
            buster.push(part);
        }
        Change {
            buster: Some(buster),
            ..Change::no_basedir()
        }
    }
}

impl<P: FsProbe> CompileHook for CppPaths<P> {
    fn before_compile(
        &self,
        exe: &OsStr,
        cmdline: &mut Vec<OsString>,
        env_vars: &mut Vec<(OsString, OsString)>,
        cwd: &Path,
    ) {
        let change = self.decide(exe, cmdline, env_vars, cwd);
        cmdline.extend(change.flags.into_iter().map(OsString::from));
        if let Some(basedirs) = change.basedirs {
            set_var(env_vars, BASEDIRS, basedirs.into());
        }
        if let Some(buster) = change.buster {
            set_var(env_vars, BUSTER, buster);
        }
    }
}

/// Set `name` in `env_vars`: replace the value that is there, or add the variable.
fn set_var(env_vars: &mut Vec<(OsString, OsString)>, name: &str, value: OsString) {
    match env_vars.iter_mut().find(|(k, _)| k == name) {
        Some((_, v)) => *v = value,
        None => env_vars.push((name.into(), value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    /// A file system in memory: paths that exist, the real path of some, and pairs of paths that
    /// name the same folder.
    #[derive(Default)]
    struct FakeFs {
        existing: HashSet<PathBuf>,
        real: HashMap<PathBuf, PathBuf>,
        same: HashSet<(PathBuf, PathBuf)>,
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

        fn same(mut self, a: &str, b: &str) -> Self {
            self.same.insert((a.into(), b.into()));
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

        fn same_folder(&self, a: &Path, b: &Path) -> bool {
            self.same.contains(&(a.into(), b.into()))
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
        assert_eq!(input("-c a.CPP").as_deref(), Some("a.CPP"));
        assert_eq!(input("-c a.M").as_deref(), Some("a.M"));
        for extension in C_FAMILY {
            let file = format!("a.{extension}");
            assert_eq!(input(&format!("-c {file}")), Some(file));
        }
    }

    #[test]
    fn other_lines_have_no_input() {
        assert_eq!(input("a.o b.o -o app"), None); // a link
        assert_eq!(input("-c a.c b.c"), None);
        assert_eq!(input("-c k.cu -o k.o"), None);
        assert_eq!(input("-c a.s"), None);
        assert_eq!(input("-c a.txt"), None);
        assert_eq!(input("@args.rsp"), None);
        assert_eq!(input("-c @args.rsp a.c"), None);
        assert_eq!(input("-E a.c"), None);
        assert_eq!(input("-c -E a.c"), None);
        assert_eq!(input("-c -o a.c"), None); // the value of -o is no input
        // After `--`, an appended map would be an input file.
        assert_eq!(input("-c -o x.o -- src/b.c"), None);
    }

    #[test]
    fn the_value_of_an_option_is_no_input() {
        let options = [
            "-iframework /F",
            "-include-pch /p.pch",
            "--param max-inline-insns-single=100",
            "-iprefix /p/",
            "-iwithprefix inc",
            "-iwithprefixbefore inc",
            "-iwithsysroot /inc",
            "-ivfsoverlay /v.yaml",
            "-isystem-after /inc",
            "-cxx-isystem /inc",
            "-MJ a.json",
            "--sysroot /sdk",
            "-index-store-path /idx",
            "--serialize-diagnostics a.dia",
            "-dumpdir out/",
            "-dumpbase a",
            "-aux-info a.aux",
        ];
        for option in options {
            let text = format!("-c {option} a.c");
            assert_eq!(input(&text).as_deref(), Some("a.c"), "{option}");
        }
    }

    #[test]
    fn x_gives_the_language() {
        for language in C_LANGUAGES {
            let text = format!("-c -x {language} a.txt");
            assert_eq!(input(&text).as_deref(), Some("a.txt"), "{language}");
        }
        assert_eq!(input("-c -xc a.txt").as_deref(), Some("a.txt"));
        assert_eq!(input("-c -x c-header a.h"), None);
        assert_eq!(input("-c -x cuda k.cu"), None);
        assert_eq!(input("-c -x cuda a.c"), None);
        assert_eq!(input("-c -x none a.txt"), None);
        assert_eq!(input("-c -x cuda -x none a.c").as_deref(), Some("a.c"));
    }

    const ROOT_FS: [(&str, &str); 3] = [
        ("/tmp/p", "/private/tmp/p"),
        ("/tmp/p/build", "/private/tmp/p/build"),
        ("/tmp/p/src/a.c", "/private/tmp/p/src/a.c"),
    ];

    fn root_fs() -> FakeFs {
        let fs = FakeFs::default().with("/tmp/p/.git");
        ROOT_FS.iter().fold(fs, |fs, (a, b)| fs.real(a, b))
    }

    /// Each compiler that is GCC or Clang by name takes the map.
    struct AllNew;

    impl PrefixMapSupport for AllNew {
        fn takes_prefix_map(&self, _: &OsStr, _: &[(OsString, OsString)], _: &Path) -> bool {
            true
        }
    }

    fn new_hook(fs: FakeFs, user_basedirs: bool, pwd: Option<OsString>) -> CppPaths<FakeFs> {
        CppPaths::new(fs, Box::new(AllNew), user_basedirs, pwd)
    }

    fn hook(fs: FakeFs) -> CppPaths<FakeFs> {
        new_hook(fs, false, None)
    }

    /// The hook on `text` in `cwd`, with `SCCACHE_BASEDIRS` set to the cwd, as
    /// `share_between_folders` sets it, and `env`.
    fn compile(
        hook: &CppPaths<FakeFs>,
        text: &str,
        cwd: &str,
        env: &[(&str, &str)],
    ) -> (Vec<OsString>, Vec<(OsString, OsString)>) {
        compile_with(hook, "cc", text, cwd, env)
    }

    /// [`compile`] with the compiler `exe`.
    fn compile_with(
        hook: &CppPaths<FakeFs>,
        exe: &str,
        text: &str,
        cwd: &str,
        env: &[(&str, &str)],
    ) -> (Vec<OsString>, Vec<(OsString, OsString)>) {
        let mut cmdline = line(text);
        let mut env_vars = vec![(OsString::from(BASEDIRS), OsString::from(cwd))];
        env_vars.extend(env.iter().map(|(k, v)| (k.into(), v.into())));
        hook.before_compile(exe.as_ref(), &mut cmdline, &mut env_vars, Path::new(cwd));
        (cmdline, env_vars)
    }

    fn var(env_vars: &[(OsString, OsString)], name: &str) -> Option<String> {
        let found = env_vars.iter().find(|(k, _)| k == name);
        found.map(|(_, v)| v.to_str().unwrap().to_owned())
    }

    fn maps(folders: &[&str]) -> Vec<OsString> {
        let flags = folders.iter().map(|f| format!("-ffile-prefix-map={f}=."));
        flags.map(OsString::from).collect()
    }

    #[test]
    fn a_root_gets_two_maps_and_two_basedirs_logical_first() {
        let (cmdline, env_vars) = compile(&hook(root_fs()), "-c src/a.c -o a.o", "/tmp/p", &[]);
        assert_eq!(cmdline[4..], maps(&["/tmp/p", "/private/tmp/p"]));
        let basedirs = var(&env_vars, BASEDIRS);
        assert_eq!(basedirs.as_deref(), Some("/tmp/p:/private/tmp/p"));
        assert_eq!(var(&env_vars, BUSTER), None);
    }

    /// A dependency outside the project (googletest at `/deps/gt`) gets the maps and basedirs
    /// of the root through `SLICECACHE_EXTRA_ROOTS`. A bad entry is skipped, and an entry
    /// that the root holds adds nothing.
    #[test]
    fn extra_roots_get_maps_and_basedirs_and_bad_ones_are_skipped() {
        let fs = root_fs()
            .real("/deps/gt", "/private/deps/gt")
            .real("/tmp/p/third", "/private/tmp/p/third")
            .real("/a=b", "/a=b");
        let value = "/deps/gt:relative:/:/missing:/a=b:/tmp/p/third:/deps/gt";
        let env = [(EXTRA_ROOTS, value)];
        let (cmdline, env_vars) = compile(&hook(fs), "-c src/a.c", "/tmp/p", &env);
        let folders = ["/tmp/p", "/deps/gt", "/private/tmp/p", "/private/deps/gt"];
        assert_eq!(cmdline[2..], maps(&folders));
        assert_eq!(var(&env_vars, BASEDIRS), Some(folders.join(":")));
    }

    /// A source in an extra root with no `.git` (googletest's own sources) has that folder as
    /// its root, so another path of it is shared too.
    #[test]
    fn a_source_in_an_extra_root_is_shared() {
        let fs = FakeFs::default()
            .real("/deps/gt", "/deps/gt")
            .real("/deps/gt/src/all.cc", "/deps/gt/src/all.cc")
            .real("/b", "/b");
        let env = [(EXTRA_ROOTS, "/deps/gt")];
        let (cmdline, env_vars) = compile(&hook(fs), "-c /deps/gt/src/all.cc", "/b", &env);
        let folders = ["/b", "/b", "/deps/gt", "/deps/gt"];
        assert_eq!(cmdline[2..], maps(&folders));
        assert_eq!(var(&env_vars, BASEDIRS), Some(folders.join(":")));
        assert_eq!(var(&env_vars, BUSTER), None);
    }

    /// `extra_roots` of the config file works as the variable, with the same skips. A set
    /// variable wins, and an empty one switches the list of the file off.
    #[test]
    fn extra_roots_of_the_file_are_used_and_the_variable_wins() {
        let fs = || {
            root_fs()
                .real("/deps/gt", "/private/deps/gt")
                .real("/deps/other", "/deps/other")
        };
        let file = FileRoots {
            project_root: None,
            extra_roots: vec!["/deps/gt".into(), "/missing".into(), "/".into()],
        };
        let hook = || hook(fs()).with_file_roots(file.clone());
        let (cmdline, env_vars) = compile(&hook(), "-c src/a.c", "/tmp/p", &[]);
        let folders = ["/tmp/p", "/deps/gt", "/private/tmp/p", "/private/deps/gt"];
        assert_eq!(cmdline[2..], maps(&folders));
        assert_eq!(var(&env_vars, BASEDIRS), Some(folders.join(":")));

        let env = [(EXTRA_ROOTS, "/deps/other")];
        let (cmdline, _) = compile(&hook(), "-c src/a.c", "/tmp/p", &env);
        let folders = ["/tmp/p", "/deps/other", "/deps/other", "/private/tmp/p"];
        assert_eq!(cmdline[2..], maps(&folders));

        let env = [(EXTRA_ROOTS, "")];
        let (cmdline, _) = compile(&hook(), "-c src/a.c", "/tmp/p", &env);
        assert_eq!(cmdline[2..], maps(&["/tmp/p", "/private/tmp/p"]));
    }

    /// `project_root` of the config file is the root of a source in it, also above a `.git`. A
    /// set variable wins, and an empty one switches the value of the file off.
    #[test]
    fn the_project_root_of_the_file_is_used_and_the_variable_wins() {
        let fs = || {
            FakeFs::default()
                .with("/w/proj/.git")
                .real("/w", "/w")
                .real("/w/proj", "/w/proj")
                .real("/w/build", "/w/build")
        };
        let file = FileRoots {
            project_root: Some("/w".into()),
            extra_roots: Vec::new(),
        };
        let hook = || hook(fs()).with_file_roots(file.clone());
        let line = "-c /w/proj/src/a.c";
        let (cmdline, _) = compile(&hook(), line, "/w/build", &[]);
        assert_eq!(cmdline[2..], maps(&["/w", "/w"]));

        let env = [(PROJECT_ROOT, "/w/proj")];
        let (cmdline, _) = compile(&hook(), line, "/w/build", &env);
        let folders = ["/w/proj", "/w/proj", "/w/build", "/w/build"];
        assert_eq!(cmdline[2..], maps(&folders));

        let env = [(PROJECT_ROOT, "")];
        let (cmdline, _) = compile(&hook(), line, "/w/build", &env);
        assert_eq!(cmdline[2..], maps(&folders));
    }

    #[test]
    fn a_user_basedir_switches_the_rule_off() {
        // `share_between_folders` keeps the value of the user, here `/tmp/p`.
        let hook = new_hook(root_fs(), true, None);
        let (cmdline, env_vars) = compile(&hook, "-c src/a.c", "/tmp/p", &[]);
        assert_eq!(cmdline, line("-c src/a.c"));
        assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some("/tmp/p"));
        assert_eq!(var(&env_vars, BUSTER), None);
    }

    #[test]
    fn rustc_lines_do_not_change() {
        for text in ["--crate-name x src/lib.rs -c x", "--crate-name=x -c a.c"] {
            let (cmdline, env_vars) = compile(&hook(root_fs()), text, "/tmp/p", &[]);
            assert_eq!(cmdline, line(text));
            assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some("/tmp/p"));
        }
    }

    #[test]
    fn rustc_with_an_argument_file_does_not_change() {
        // Cargo puts the arguments in a file when the line is too long.
        for exe in [
            "rustc",
            "/h/.rustup/toolchains/x/bin/rustc",
            "clippy-driver",
        ] {
            let text = "@/tmp/args";
            let (cmdline, env_vars) = compile_with(&hook(root_fs()), exe, text, "/tmp/p", &[]);
            assert_eq!(cmdline, line(text));
            assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some("/tmp/p"), "{exe}");
        }
    }

    #[test]
    fn gcc_and_clang_get_maps_also_with_a_target_or_a_version() {
        let compilers = [
            "cc",
            "c++",
            "/usr/bin/gcc",
            "g++-14",
            "gcc-14.2",
            "clang",
            "clang++-18",
            "/opt/llvm/bin/clang++",
            "x86_64-linux-gnu-gcc",
            "aarch64-linux-gnu-g++-12",
        ];
        for exe in compilers {
            let (cmdline, _) = compile_with(&hook(root_fs()), exe, "-c src/a.c", "/tmp/p", &[]);
            assert_eq!(cmdline[2..], maps(&["/tmp/p", "/private/tmp/p"]), "{exe}");
        }
    }

    #[test]
    fn another_compiler_gets_no_map_and_a_key_per_folder() {
        let compilers = [
            "nvcc",
            "/opt/nvhpc/bin/nvc++",
            "tcc",
            "icc",
            "clang-cl",
            "gcc-ar",
        ];
        for exe in compilers {
            let text = "-c src/a.c";
            let (cmdline, env_vars) = compile_with(&hook(root_fs()), exe, text, "/tmp/p", &[]);
            assert_eq!(cmdline, line(text), "{exe}");
            assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some(""), "{exe}");
            assert!(var(&env_vars, BUSTER).is_some(), "{exe}");
        }
    }

    #[test]
    fn other_lines_get_no_basedir_and_no_map() {
        let texts = [
            "a.o -o app",
            "-E src/a.c",
            "@args.rsp",
            "-c src/a.c src/b.c",
            "-c k.cu",
            "-c -x c-header src/a.h",
            "-c -x cuda src/a.c",
            "-c src/a.txt",
        ];
        for text in texts {
            let (cmdline, env_vars) = compile(&hook(root_fs()), text, "/tmp/p", &[]);
            assert_eq!(cmdline, line(text));
            assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some(""), "{text}");
        }
    }

    #[test]
    fn a_map_of_the_user_gets_no_basedir_and_no_map() {
        let texts = [
            "-c src/a.c -ffile-prefix-map=/tmp/p=.",
            "-c src/a.c -fdebug-prefix-map=/a=b",
            "-c src/a.c -fmacro-prefix-map=/a=b",
            "-c src/a.c -fprofile-prefix-map=/a=b",
            "-c src/a.c -fcoverage-prefix-map=/a=b",
            "-c src/a.c -Xclang -fdebug-prefix-map=/a=b",
        ];
        for text in texts {
            let (cmdline, env_vars) = compile(&hook(root_fs()), text, "/tmp/p", &[]);
            assert_eq!(cmdline, line(text));
            assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some(""), "{text}");
        }
    }

    #[test]
    fn an_absent_basedir_variable_is_added_not_left_out() {
        let mut cmdline = line("-c a.c");
        let mut env_vars = vec![];
        let fs = FakeFs::default();
        let cwd = Path::new("/");
        hook(fs).before_compile("cc".as_ref(), &mut cmdline, &mut env_vars, cwd);
        assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some(""));
    }

    #[test]
    fn pwd_gives_the_logical_cwd_when_it_names_the_same_folder() {
        let fs = FakeFs::default()
            .with("/l/p/.git")
            .real("/l/p", "/r/p")
            .same("/l/p", "/r/p");
        let hook = new_hook(fs, false, Some("/l/p".into()));
        let (cmdline, _) = compile(&hook, "-c src/a.c", "/r/p", &[]);
        assert_eq!(cmdline[2..], maps(&["/l/p", "/r/p"]));
    }

    #[test]
    fn pwd_of_another_folder_or_relative_is_not_used() {
        let fs = || FakeFs::default().with("/r/p/.git").real("/r/p", "/r/p");
        for pwd in ["/other", "l/p"] {
            let hook = new_hook(fs(), false, Some(pwd.into()));
            let (cmdline, _) = compile(&hook, "-c src/a.c", "/r/p", &[]);
            assert_eq!(cmdline[2..], maps(&["/r/p", "/r/p"]), "{pwd}");
        }
    }

    #[test]
    fn a_relative_source_is_joined_to_the_cwd_without_dots() {
        let fs = root_fs();
        let (cmdline, env_vars) = compile(&hook(fs), "-c ../src/./a.c", "/tmp/p/build", &[]);
        assert_eq!(cmdline[2..], maps(&["/tmp/p", "/private/tmp/p"]));
        let basedirs = var(&env_vars, BASEDIRS);
        assert_eq!(basedirs.as_deref(), Some("/tmp/p:/private/tmp/p"));
    }

    #[test]
    fn the_nearest_git_entry_gives_the_root_and_a_submodule_is_its_own() {
        let fs = FakeFs::default()
            .with("/a/.git")
            .with("/a/sub/.git")
            .real("/a", "/a")
            .real("/a/sub", "/a/sub");
        let hook = hook(fs);
        let (cmdline, _) = compile(&hook, "-c /a/sub/src/x.c", "/a/sub", &[]);
        assert_eq!(cmdline[2..], maps(&["/a/sub", "/a/sub"]));
        let (cmdline, _) = compile(&hook, "-c /a/src/x.c", "/a", &[]);
        assert_eq!(cmdline[2..], maps(&["/a", "/a"]));
    }

    #[test]
    fn the_override_is_the_root_when_it_holds_the_source() {
        let fs = FakeFs::default()
            .real("/w/proj", "/w/proj")
            .real("/w/build", "/w/build");
        let env = [(PROJECT_ROOT, "/w/proj/./")];
        let (cmdline, env_vars) = compile(&hook(fs), "-c /w/proj/src/a.c", "/w/build", &env);
        assert_eq!(
            cmdline[2..],
            maps(&["/w/proj", "/w/proj", "/w/build", "/w/build"])
        );
        let basedirs = var(&env_vars, BASEDIRS);
        assert_eq!(
            basedirs.as_deref(),
            Some("/w/proj:/w/proj:/w/build:/w/build")
        );
    }

    #[test]
    fn the_override_also_holds_a_source_through_a_link() {
        let fs = FakeFs::default()
            .real("/w/proj", "/r/proj")
            .real("/l/src/a.c", "/r/proj/src/a.c")
            .real("/l", "/r/proj");
        let env = [(PROJECT_ROOT, "/w/proj")];
        let (cmdline, _) = compile(&hook(fs), "-c /l/src/a.c", "/l", &env);
        assert_eq!(cmdline[2..4], maps(&["/w/proj", "/r/proj"]));
    }

    #[test]
    fn an_override_that_is_relative_slash_or_elsewhere_is_ignored() {
        for root in ["w/proj", "/", "/other"] {
            let fs = FakeFs::default()
                .with("/w/proj/.git")
                .real("/w/proj", "/w/proj");
            let env = [(PROJECT_ROOT, root)];
            let (cmdline, _) = compile(&hook(fs), "-c src/a.c", "/w/proj", &env);
            assert_eq!(cmdline[2..], maps(&["/w/proj", "/w/proj"]), "{root}");
        }
    }

    #[test]
    fn the_cwd_is_the_root_when_it_holds_the_source_and_there_is_no_git() {
        // The line of cc-rs for a crate in the registry of Cargo.
        let text = "-O0 -ffunction-sections -fPIC -g -m64 -I include -Wall \
                    -o /out/x-foo.o -c /reg/foo-1.0/src/foo.c";
        let fs = FakeFs::default().real("/reg/foo-1.0", "/reg/foo-1.0");
        let (cmdline, env_vars) = compile(&hook(fs), text, "/reg/foo-1.0", &[]);
        assert_eq!(
            cmdline[line(text).len()..],
            maps(&["/reg/foo-1.0", "/reg/foo-1.0"])
        );
        let basedirs = var(&env_vars, BASEDIRS);
        assert_eq!(basedirs.as_deref(), Some("/reg/foo-1.0:/reg/foo-1.0"));
    }

    #[test]
    fn a_root_of_slash_is_no_root() {
        type Env = &'static [(&'static str, &'static str)];
        let cases: [(FakeFs, &str, Env); 3] = [
            (FakeFs::default().with("/.git"), "/w", &[]),
            (FakeFs::default(), "/", &[]),
            (FakeFs::default(), "/x", &[(PROJECT_ROOT, "/")]),
        ];
        for (fs, cwd, env) in cases {
            let (cmdline, env_vars) = compile(&hook(fs), "-c /w/a.c", cwd, env);
            assert_eq!(cmdline, line("-c /w/a.c"), "{cwd}");
            assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some(""));
            assert!(var(&env_vars, BUSTER).is_some());
        }
    }

    #[test]
    fn a_cwd_of_slash_gives_a_key_per_folder() {
        // A map `/=.` would change each absolute path in the object.
        let fs = FakeFs::default()
            .with("/w/proj/.git")
            .real("/w/proj", "/w/proj")
            .real("/", "/");
        let text = "-c w/proj/src/a.c";
        let (cmdline, env_vars) = compile(&hook(fs), text, "/", &[]);
        assert_eq!(cmdline, line(text));
        assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some(""));
        assert!(var(&env_vars, BUSTER).is_some());
    }

    #[test]
    fn a_cwd_outside_the_root_also_gets_maps_and_basedirs() {
        let fs = FakeFs::default()
            .with("/w/proj/.git")
            .real("/w/proj", "/r/proj")
            .real("/w/build", "/r/build");
        let (cmdline, env_vars) = compile(&hook(fs), "-c /w/proj/src/a.c", "/w/build", &[]);
        assert_eq!(
            cmdline[2..],
            maps(&["/w/proj", "/r/proj", "/w/build", "/r/build"])
        );
        let basedirs = var(&env_vars, BASEDIRS);
        assert_eq!(
            basedirs.as_deref(),
            Some("/w/proj:/r/proj:/w/build:/r/build")
        );
    }

    #[test]
    fn a_build_folder_that_links_out_of_the_root_gets_maps_and_basedirs() {
        // `PWD` names the link `/p/build`, but the compiler sees the real folder `/scratch`.
        let fs = FakeFs::default()
            .with("/p/.git")
            .real("/p", "/p")
            .real("/p/build", "/scratch")
            .real("/scratch", "/scratch")
            .same("/p/build", "/scratch");
        let hook = new_hook(fs, false, Some("/p/build".into()));
        let (cmdline, env_vars) = compile(&hook, "-c /p/src/a.c", "/scratch", &[]);
        assert_eq!(cmdline[2..], maps(&["/p", "/p", "/p/build", "/scratch"]));
        let basedirs = var(&env_vars, BASEDIRS);
        assert_eq!(basedirs.as_deref(), Some("/p:/p:/p/build:/scratch"));
    }

    #[test]
    fn a_nested_folder_comes_after_the_one_that_holds_it() {
        // The cwd holds the root: the root comes last.
        let fs = FakeFs::default()
            .with("/w/proj/.git")
            .real("/w/proj", "/w/proj")
            .real("/w", "/w");
        let (cmdline, _) = compile(&hook(fs), "-c proj/src/a.c", "/w", &[]);
        assert_eq!(cmdline[2..], maps(&["/w", "/w", "/w/proj", "/w/proj"]));
    }

    #[test]
    fn a_shorter_spelling_comes_first_also_when_it_is_only_a_text_prefix() {
        // GCC takes the last map that matches by text, so `/w/proj=.` after `/w/proj-src=.`
        // would make `/w/proj-src/a.c` into `.-src/a.c`.
        let fs = FakeFs::default()
            .with("/w/proj-src/.git")
            .real("/w/proj-src", "/w/proj-src")
            .real("/w/proj", "/w/proj");
        let (cmdline, env_vars) = compile(&hook(fs), "-c /w/proj-src/a.c", "/w/proj", &[]);
        let wanted = ["/w/proj", "/w/proj", "/w/proj-src", "/w/proj-src"];
        assert_eq!(cmdline[2..], maps(&wanted));
        assert_eq!(var(&env_vars, BASEDIRS), Some(wanted.join(":")));
        // A link spelling that is a text prefix of the real one.
        let fs = FakeFs::default()
            .with("/w/p.link/.git")
            .real("/w/p.link", "/w/p")
            .same("/w/p.link", "/w/p");
        let hook = new_hook(fs, false, Some("/w/p.link".into()));
        let (cmdline, _) = compile(&hook, "-c src/a.c", "/w/p", &[]);
        assert_eq!(cmdline[2..], maps(&["/w/p", "/w/p.link"]));
    }

    #[test]
    fn equal_spellings_still_give_two_maps() {
        let fs = FakeFs::default().with("/h/p/.git").real("/h/p", "/h/p");
        let (cmdline, _) = compile(&hook(fs), "-c src/a.c", "/h/p", &[]);
        assert_eq!(cmdline[2..], maps(&["/h/p", "/h/p"]));
    }

    #[test]
    fn no_root_keeps_the_key_per_folder() {
        let fs = FakeFs::default()
            .real("/w/build", "/r/build")
            .real("/w/proj/src", "/r/proj/src");
        let (cmdline, env_vars) = compile(&hook(fs), "-c /w/proj/src/a.c", "/w/build", &[]);
        assert_eq!(cmdline, line("-c /w/proj/src/a.c"));
        assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some(""));
        let buster = var(&env_vars, BUSTER);
        assert_eq!(buster.as_deref(), Some(":/r/build:/r/proj/src"));
    }

    #[test]
    fn the_buster_of_the_user_stays_first() {
        let fs = FakeFs::default();
        let env = [(BUSTER, "mine")];
        let (_, env_vars) = compile(&hook(fs), "-c /w/proj/src/a.c", "/w/build", &env);
        let buster = var(&env_vars, BUSTER);
        // Folders that cannot be resolved keep their logical spelling.
        assert_eq!(buster.as_deref(), Some("mine:/w/build:/w/proj/src"));
    }

    #[test]
    fn a_root_that_cannot_be_a_basedir_is_no_root() {
        let cases = [
            FakeFs::default().with("/p/.git"), // no real path
            FakeFs::default()
                .with("/a:b/p/.git")
                .real("/a:b/p", "/a:b/p"), // a `:`
            FakeFs::default().with("/p/.git").real("/p", "/x:y/p"), // a `:` in the real path
            FakeFs::default()
                .with("/a=b/p/.git")
                .real("/a=b/p", "/a=b/p"), // an `=`, where the compiler splits the map
            FakeFs::default().with("/p/.git").real("/p", "/x=y/p"), // an `=` in the real path
        ];
        for fs in cases {
            let cwd = fs
                .existing
                .iter()
                .next()
                .unwrap()
                .parent()
                .unwrap()
                .to_owned();
            let cwd = cwd.to_str().unwrap();
            let (cmdline, env_vars) = compile(&hook(fs), "-c src/a.c", cwd, &[]);
            assert_eq!(cmdline, line("-c src/a.c"), "{cwd}");
            assert_eq!(var(&env_vars, BASEDIRS).as_deref(), Some(""));
            assert!(var(&env_vars, BUSTER).is_some());
        }
    }

    /// A project with a `.git` and a fake compiler `gcc` in `bin`. Each run of the compiler
    /// adds a line to `runs`. It prints `version` for `--version`, and fails on
    /// `-ffile-prefix-map` when the version is older than 8, as GCC 7 does.
    struct FakeGcc {
        dir: tempfile::TempDir,
    }

    impl FakeGcc {
        fn new(version: &str) -> FakeGcc {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            std::fs::create_dir_all(root.join("p/.git")).unwrap();
            std::fs::create_dir_all(root.join("bin")).unwrap();
            let major = version.split('.').next().unwrap();
            let fail = if major.parse::<u32>().unwrap() < 8 {
                "echo \"gcc: error: unrecognized command line option '$a'\" >&2; exit 1"
            } else {
                ":"
            };
            let script = format!(
                "#!/bin/sh\necho run >> '{runs}'\n\
                 if [ \"$1\" = --version ]; then\n\
                 printf 'gcc (GCC) {version}\\nCopyright (C) 2020 Free Software Foundation, Inc.\\n'\n\
                 exit 0\nfi\n\
                 if [ \"$1\" = -dumpversion ]; then echo {major}; exit 0; fi\n\
                 for a in \"$@\"; do case \"$a\" in -ffile-prefix-map=*) {fail} ;; esac; done\n\
                 exit 0\n",
                runs = root.join("runs").display(),
            );
            let gcc = root.join("bin/gcc");
            crate::compiler_version::tests::write_program(&gcc, &script);
            // Else the probe can see the first exec of the new file as a slow compiler. The
            // count of runs starts after it.
            crate::compiler_version::tests::first_run(&gcc, "--version");
            std::fs::remove_file(root.join("runs")).unwrap();
            FakeGcc { dir }
        }

        fn root(&self) -> PathBuf {
            self.dir.path().canonicalize().unwrap()
        }

        fn runs(&self) -> usize {
            let runs = std::fs::read_to_string(self.root().join("runs")).unwrap_or_default();
            runs.lines().count()
        }

        /// The hook on `gcc -c src/a.c` in the project, with `bin` first in `PATH`. The cache
        /// of the probes is in the temp folder.
        fn compile(&self) -> Vec<OsString> {
            let root = self.root();
            let hook = CppPaths::new(
                RealFs,
                Box::new(crate::compiler_version::ProbedCompilers::new(Some(
                    root.join("state/compilers"),
                ))),
                false,
                None,
            );
            let mut cmdline = line("-c src/a.c -o a.o");
            let path = format!("{}:/usr/bin:/bin", root.join("bin").display());
            let mut env_vars = vec![(OsString::from("PATH"), OsString::from(path))];
            hook.before_compile("gcc".as_ref(), &mut cmdline, &mut env_vars, &root.join("p"));
            cmdline
        }

        /// Run the fake compiler with `cmdline`; true when it succeeds.
        fn runs_ok(&self, cmdline: &[OsString]) -> bool {
            let status = std::process::Command::new(self.root().join("bin/gcc"))
                .args(cmdline)
                .stderr(std::process::Stdio::null())
                .status();
            status.unwrap().success()
        }
    }

    fn has_map(cmdline: &[OsString]) -> bool {
        let map = |arg: &OsString| arg.as_encoded_bytes().starts_with(b"-ffile-prefix-map");
        cmdline.iter().any(map)
    }

    #[test]
    fn a_gcc_older_than_8_gets_no_map_and_its_compile_works() {
        let gcc = FakeGcc::new("7.5.0");
        let cmdline = gcc.compile();
        assert!(!has_map(&cmdline), "{cmdline:?}");
        assert!(gcc.runs_ok(&cmdline));
        // The fake fails on the map, as GCC 7 does.
        let mut with_map = cmdline.clone();
        with_map.push("-ffile-prefix-map=/a=.".into());
        assert!(!gcc.runs_ok(&with_map));
    }

    #[test]
    fn a_new_gcc_gets_the_map_and_is_probed_one_time() {
        let gcc = FakeGcc::new("13.3.0");
        let first = gcc.compile();
        assert!(has_map(&first), "{first:?}");
        assert!(gcc.runs_ok(&first));
        // Another compile, as in another client process: the answer comes from the cache.
        let second = gcc.compile();
        assert_eq!(first, second);
        assert_eq!(gcc.runs(), 3, "two runs of the probe and one compile");
    }
}
