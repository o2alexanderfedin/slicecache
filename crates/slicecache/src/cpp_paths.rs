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
//!    A compiler that is not GCC or Clang by its name (`nvcc`, `tcc`, ...): no map, and a key
//!    per folder as in 6, because it may not take `-ffile-prefix-map`.
//! 4. The root: `SLICECACHE_PROJECT_ROOT` when it holds the source, else the nearest `.git` above
//!    the source, else the cwd when it holds the source. A root of `/` is no root.
//! 5. A root: two maps and two basedirs for it, and also for the cwd when the cwd is outside it.
//!    "Outside" is decided on the real folders, because the compiler records the real cwd: a
//!    build folder that is a link out of the root is outside it.
//! 6. No root: no basedir, no map, and the folders go into `SCCACHE_C_CUSTOM_CACHE_BUSTER`, so
//!    another folder misses.
//!
//! "No basedir" is `SCCACHE_BASEDIRS` set to the empty value, never removed: an absent variable
//! gives the basedirs of the server. No fault here may stop a build: when a path cannot be read,
//! the compile gets no basedir and no map.
//!
//! Option P, the path swap, is opt-in (see [`SwapOption`]): a listed `-D` whose value starts
//! with the root gets the real root padded in front to [`SWAP_LENGTH`] bytes (A), the compile
//! gets `-ffile-prefix-map=<A>=.` last, and the fork gets A and a check spelling Bp in
//! `SCCACHE_C_PATH_SWAP`. The fork then makes the key without A and checks each miss with a
//! compile that uses Bp. A flag that hides the path from that check, or a value with the root
//! not at its start, leaves the compile as it is. So does an optimized compile (any `-O` other
//! than `-O0`): it can fold the bytes of the path through inlined code, which no check finds.

use sccache::CompileHook;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

const BASEDIRS: &str = "SCCACHE_BASEDIRS";
/// The swap request for the fork: A, a newline, Bp.
const SWAP_VAR: &str = "SCCACHE_C_PATH_SWAP";
/// The length of A and Bp. It goes into the key, so all folders must use the same one.
pub const SWAP_LENGTH: usize = 200;
const BUSTER: &str = "SCCACHE_C_CUSTOM_CACHE_BUSTER";
/// The root of the project, for a tree with no `.git`.
const PROJECT_ROOT: &str = "SLICECACHE_PROJECT_ROOT";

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

/// Compilers that take `-ffile-prefix-map` (GCC 8 and Clang 10 or newer).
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

/// Option P: the macros whose path values get the padded root. Empty is off.
#[derive(Debug, Clone, Default)]
pub struct SwapOption {
    /// Globs of macro names (`*`, `?`), or `all`.
    pub macros: Vec<String>,
    /// The folder of the check link that the fork makes: short and private.
    pub link_dir: PathBuf,
    /// A number of this compile, for the name of the check link.
    pub id: u64,
}

/// True when `name` matches `pattern`, where `*` is any text and `?` one byte.
fn glob(pattern: &str, name: &str) -> bool {
    fn matches(p: &[u8], n: &[u8]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some((b'*', rest)) => (0..=n.len()).any(|i| matches(rest, &n[i..])),
            Some((&c, rest)) => n
                .split_first()
                .is_some_and(|(&d, tail)| (c == b'?' || c == d) && matches(rest, tail)),
        }
    }
    matches(pattern.as_bytes(), name.as_bytes())
}

/// The bytes of the 16 hex digits of the number of a compile in the name of its check link: one
/// of two sets per digit, so that the byte differs from A there. No byte is in both sets, also
/// on a file system that ignores case.
const DIGITS: [&[u8; 16]; 2] = [b"abcdefghijklmnop", b"0123456789qrstuv"];

/// A, the real root padded in front to [`SWAP_LENGTH`] bytes, and Bp, a path in `link_dir` of
/// the same length that differs from A at every byte after the first. `None` when the root is
/// too long for this link folder, or the link folder is not a plain absolute path.
///
/// The pad of A is made against Bp: a `.` where Bp has a `/`, a `/` where Bp has a `.`, else
/// the `/.` run. The name of the link holds `id` and then `x` (or `z` where A has an `x`).
fn swap_spellings(real_root: &str, link_dir: &str, id: u64) -> Option<(String, String)> {
    let dir = link_dir.as_bytes();
    let plain = link_dir.starts_with('/')
        && !link_dir.ends_with('/')
        && !link_dir.contains("//")
        && !link_dir.contains("/./")
        && !link_dir.contains("/../");
    let pad = SWAP_LENGTH.checked_sub(real_root.len())?;
    if !plain || !real_root.starts_with('/') || pad < dir.len() + 2 {
        return None;
    }
    // The slashes and dots of Bp are all in the link folder and the `/` after it.
    let wanted = |i: usize| match dir.get(i).copied().or((i == dir.len()).then_some(b'/')) {
        Some(b'/') => Some(b'.'),
        Some(b'.') => Some(b'/'),
        _ => None,
    };
    let mut a = vec![b'/'];
    for i in 1..pad {
        let byte = match wanted(i) {
            Some(byte) => byte,
            None if a[i - 1] == b'/' && wanted(i + 1) != Some(b'.') => b'.',
            None => b'/',
        };
        a.push(byte);
    }
    a.extend_from_slice(real_root.as_bytes());
    if a[1] != b'.' || a.windows(2).any(|w| w == b"..") {
        return None;
    }
    let mut bp = dir.to_vec();
    bp.push(b'/');
    for (n, &byte) in a.iter().enumerate().skip(bp.len()) {
        let digit = n - dir.len() - 1;
        bp.push(if digit < 16 {
            let value = (id >> (4 * (15 - digit)) & 0xf) as usize;
            let first = DIGITS[0][value];
            if first == byte {
                DIGITS[1][value]
            } else {
                first
            }
        } else if byte == b'x' {
            b'z'
        } else {
            b'x'
        });
    }
    let differ = a.iter().zip(&bp).skip(1).all(|(x, y)| x != y);
    let name = bp.len() - dir.len() - 1;
    if !differ || !(16..=255).contains(&name) {
        return None;
    }
    Some((String::from_utf8(a).ok()?, String::from_utf8(bp).ok()?))
}

/// True when the last `-O` flag of `cmdline` asks for more than `-O0` (no flag is `-O0`).
fn optimized(cmdline: &[OsString]) -> bool {
    let level = cmdline.iter().rev().find_map(|arg| {
        let level = arg.to_str()?.strip_prefix("-O")?;
        let known = level.is_empty()
            || level.bytes().all(|b| b.is_ascii_digit())
            || matches!(level, "s" | "z" | "g" | "fast");
        known.then_some(level)
    });
    level.is_some_and(|level| level.is_empty() || level.bytes().any(|b| b != b'0'))
}

/// Why a flag of `cmdline` hides the path from the check compile, writes more files, or lets
/// the compiler fold the path through inlined code (an optimized compile).
fn swap_refusal(cmdline: &[OsString]) -> Option<&'static str> {
    if optimized(cmdline) {
        return Some("an optimized compile");
    }
    const LEVEL_3: [&str; 7] = [
        "-g3",
        "-ggdb3",
        "-gstabs3",
        "-gstabs+3",
        "-gxcoff3",
        "-gxcoff+3",
        "-gvms3",
    ];
    cmdline.iter().find_map(|arg| {
        let arg = arg.to_str().unwrap_or_default();
        if [
            "-flto",
            "-ffat-lto-objects",
            "-emit-llvm",
            "-fembed-bitcode",
        ]
        .iter()
        .any(|f| arg.starts_with(f))
        {
            Some("LTO or bitcode")
        } else if LEVEL_3.contains(&arg) || arg == "-fdebug-macro" {
            Some("macro debug info")
        } else if (arg == "-gz" || arg.starts_with("-gz=")) && arg != "-gz=none" {
            Some("compressed debug sections")
        } else if arg.starts_with("-gsplit-dwarf") || arg.starts_with("-save-temps") {
            Some("more output files")
        } else if arg == "-Xclang" {
            Some("-Xclang")
        } else {
            None
        }
    })
}

/// The swap of one compile.
struct Swap {
    rewrites: Vec<(usize, String)>,
    /// A.
    spelling: String,
    /// Bp.
    check: String,
}

/// The change to one compile.
#[derive(Debug, Default, PartialEq)]
struct Change {
    /// Arguments to replace: the index and the new argument.
    rewrites: Vec<(usize, String)>,
    /// Arguments to append.
    flags: Vec<String>,
    /// The value of `SCCACHE_C_PATH_SWAP`, which is removed when this is `None`.
    swap: Option<String>,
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

/// The C/C++ path rule as the hook of the linked sccache.
pub struct CppPaths<P: FsProbe> {
    probe: P,
    /// The user set `SCCACHE_BASEDIRS` before slicecache changed the environment.
    user_basedirs: bool,
    /// `PWD` of the process, which sccache removes from the environment of the compile.
    pwd: Option<OsString>,
    swap: SwapOption,
}

impl<P: FsProbe> CppPaths<P> {
    pub fn new(probe: P, user_basedirs: bool, pwd: Option<OsString>, swap: SwapOption) -> Self {
        CppPaths {
            probe,
            user_basedirs,
            pwd,
            swap,
        }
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
    ) -> Option<PathBuf> {
        let wanted = env_vars.iter().find(|(k, _)| k == PROJECT_ROOT);
        let wanted = wanted.map(|(_, v)| lexical(Path::new(v)));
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
        (!is_slash(cwd) && self.holds(cwd, source)).then(|| cwd.to_path_buf())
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
        let shared = self.root(&source, &cwd, env_vars).and_then(|root| {
            let mut folders = vec![root.clone()];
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
        match shared {
            Some(spellings) => {
                let mut change = Change {
                    flags: spellings
                        .iter()
                        .map(|folder| format!("-ffile-prefix-map={folder}=."))
                        .collect(),
                    basedirs: Some(spellings.join(":")),
                    ..Change::default()
                };
                let root = self.root(&source, &cwd, env_vars);
                if let Some(swap) = root.and_then(|root| self.swap(cmdline, &root)) {
                    change.rewrites = swap.rewrites;
                    change
                        .flags
                        .push(format!("-ffile-prefix-map={}=.", swap.spelling));
                    change.swap = Some(format!("{}\n{}", swap.spelling, swap.check));
                }
                change
            }
            None => self.per_folder(&source, &cwd, env_vars),
        }
    }

    /// Option P for a compile with the root `root`: the listed `-D` values that start with the
    /// root get A in its place. `None` when the option is off, no listed value holds the root,
    /// or a guard refuses.
    fn swap(&self, cmdline: &[OsString], root: &Path) -> Option<Swap> {
        let macros = &self.swap.macros;
        if macros.is_empty() {
            return None;
        }
        let listed = |name: &str| macros.iter().any(|m| m == "all" || glob(m, name));
        let [logical, real] = self.spellings(root)?;
        // The longer spelling first: one can hold the other (`/tmp/p` in `/private/tmp/p`).
        let mut spellings = [logical, real.clone()];
        spellings.sort_by_key(|s| std::cmp::Reverse(s.len()));
        // (index, the argument up to the value, the value) of each listed define.
        let mut defines = Vec::new();
        let mut all = cmdline.iter().enumerate();
        while let Some((index, arg)) = all.next() {
            let (index, full, text) = if arg == "-D" {
                let Some((index, next)) = all.next() else {
                    break;
                };
                let Some(next) = next.to_str() else { continue };
                (index, next, next)
            } else if let Some(full) = arg.to_str()
                && let Some(text) = full.strip_prefix("-D")
            {
                (index, full, text)
            } else {
                continue;
            };
            let Some((name, value)) = text.split_once('=') else {
                continue;
            };
            let name = name.split('(').next().unwrap_or(name);
            if listed(name) {
                let head = &full[..full.len() - value.len()];
                defines.push((index, head.to_owned(), value.to_owned()));
            }
        }
        if let Some(why) = swap_refusal(cmdline) {
            tracing::debug!("no path swap: {why}");
            return None;
        }
        let link_dir = self.swap.link_dir.to_str()?;
        let (spelling, check) = swap_spellings(&real, link_dir, self.swap.id)?;
        let mut rewrites = Vec::new();
        for (index, head, value) in defines {
            let quoted = value.len() >= 2 && value.starts_with('"') && value.ends_with('"');
            let bare = if quoted {
                &value[1..value.len() - 1]
            } else {
                &value[..]
            };
            let held = spellings.iter().any(|s| bare.contains(s.as_str()));
            if !held {
                continue;
            }
            let rest = spellings.iter().find_map(|s| {
                let rest = bare.strip_prefix(s.as_str())?;
                (rest.is_empty() || rest.starts_with('/')).then_some(rest)
            });
            // The root not at the start, or more than one time: no swap at all.
            let rest = rest.filter(|rest| !spellings.iter().any(|s| rest.contains(s.as_str())))?;
            let new = if quoted {
                format!("{head}\"{spelling}{rest}\"")
            } else {
                format!("{head}{spelling}{rest}")
            };
            rewrites.push((index, new));
        }
        (!rewrites.is_empty()).then_some(Swap {
            rewrites,
            spelling,
            check,
        })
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
        for (index, arg) in change.rewrites {
            cmdline[index] = arg.into();
        }
        cmdline.extend(change.flags.into_iter().map(OsString::from));
        // Only this hook asks the fork for a swap.
        env_vars.retain(|(k, _)| k != SWAP_VAR);
        if let Some(swap) = change.swap {
            env_vars.push((SWAP_VAR.into(), swap.into()));
        }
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

    fn hook(fs: FakeFs) -> CppPaths<FakeFs> {
        CppPaths::new(fs, false, None, SwapOption::default())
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

    #[test]
    fn a_user_basedir_switches_the_rule_off() {
        // `share_between_folders` keeps the value of the user, here `/tmp/p`.
        let hook = CppPaths::new(root_fs(), true, None, SwapOption::default());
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
        let hook = CppPaths::new(fs, false, Some("/l/p".into()), SwapOption::default());
        let (cmdline, _) = compile(&hook, "-c src/a.c", "/r/p", &[]);
        assert_eq!(cmdline[2..], maps(&["/l/p", "/r/p"]));
    }

    #[test]
    fn pwd_of_another_folder_or_relative_is_not_used() {
        let fs = || FakeFs::default().with("/r/p/.git").real("/r/p", "/r/p");
        for pwd in ["/other", "l/p"] {
            let hook = CppPaths::new(fs(), false, Some(pwd.into()), SwapOption::default());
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
        let hook = CppPaths::new(fs, false, Some("/p/build".into()), SwapOption::default());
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
        let hook = CppPaths::new(fs, false, Some("/w/p.link".into()), SwapOption::default());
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

    const LINKS: &str = "/tmp/slicecache-501/swap";

    fn swap_hook(macros: &[&str]) -> CppPaths<FakeFs> {
        let swap = SwapOption {
            macros: macros.iter().map(|m| m.to_string()).collect(),
            link_dir: LINKS.into(),
            id: 7,
        };
        CppPaths::new(root_fs(), false, None, swap)
    }

    /// A and Bp of the real root of [`root_fs`].
    fn a_and_bp() -> (String, String) {
        swap_spellings("/private/tmp/p", LINKS, 7).expect("spellings")
    }

    fn arg(text: &str) -> OsString {
        OsString::from(text)
    }

    #[test]
    fn with_no_list_the_compile_is_as_before_and_a_stale_request_goes() {
        let text = "-c src/a.c -DDATA=\"/tmp/p/data\" -o a.o";
        let stale = [(SWAP_VAR, "x\ny")];
        for hook in [hook(root_fs()), swap_hook(&[])] {
            let (cmdline, env_vars) = compile(&hook, text, "/tmp/p", &stale);
            let mut want = line(text);
            want.extend(maps(&["/tmp/p", "/private/tmp/p"]));
            assert_eq!(cmdline, want);
            assert_eq!(var(&env_vars, SWAP_VAR), None);
            let basedirs = var(&env_vars, BASEDIRS);
            assert_eq!(basedirs.as_deref(), Some("/tmp/p:/private/tmp/p"));
        }
    }

    #[test]
    fn a_listed_define_gets_the_padded_root_and_the_map_of_a_comes_last() {
        let (a, bp) = a_and_bp();
        let text = "-c src/a.c -DDATA=\"/tmp/p/data\" -DOTHER=\"/tmp/p/x\" -o a.o";
        let (cmdline, env_vars) = compile(&swap_hook(&["DATA"]), text, "/tmp/p", &[]);
        let mut want = line(text);
        want[2] = arg(&format!("-DDATA=\"{a}/data\""));
        want.extend(maps(&["/tmp/p", "/private/tmp/p"]));
        want.push(arg(&format!("-ffile-prefix-map={a}=.")));
        assert_eq!(cmdline, want);
        assert_eq!(var(&env_vars, SWAP_VAR), Some(format!("{a}\n{bp}")));
        // The basedirs do not change.
        let basedirs = var(&env_vars, BASEDIRS);
        assert_eq!(basedirs.as_deref(), Some("/tmp/p:/private/tmp/p"));
    }

    #[test]
    fn each_form_of_a_define_is_swapped() {
        let (a, _) = a_and_bp();
        let cases = [
            (
                "-c src/a.c -D DATA=\"/tmp/p/data\"",
                3,
                format!("DATA=\"{a}/data\""),
            ),
            (
                "-c src/a.c -DDATA=/private/tmp/p/data",
                2,
                format!("-DDATA={a}/data"),
            ),
            ("-c src/a.c -DDATA=\"/tmp/p\"", 2, format!("-DDATA=\"{a}\"")),
            ("-c src/a.c -DDATA=/tmp/p", 2, format!("-DDATA={a}")),
        ];
        for (text, index, swapped) in cases {
            let (cmdline, env_vars) = compile(&swap_hook(&["DATA"]), text, "/tmp/p", &[]);
            assert_eq!(cmdline[index], arg(&swapped), "{text}");
            assert!(var(&env_vars, SWAP_VAR).is_some(), "{text}");
        }
    }

    #[test]
    fn globs_choose_the_macros() {
        assert!(glob("DATA", "DATA"));
        assert!(glob("D*", "DATA"));
        assert!(glob("*_DIR", "SCRATCH_DIR"));
        assert!(glob("?ATA", "DATA"));
        assert!(glob("*", "X"));
        assert!(glob("*A*T*", "DATA"));
        assert!(!glob("D?", "DATA"));
        assert!(!glob("DATA", "DATA2"));
        assert!(!glob("*_DIR", "DIR"));
        let text = "-c src/a.c -DSCRATCH_DIR=\"/tmp/p/s\" -DDATA=\"/tmp/p/d\"";
        let (a, _) = a_and_bp();
        let (cmdline, _) = compile(&swap_hook(&["*_DIR"]), text, "/tmp/p", &[]);
        assert_eq!(cmdline[2], arg(&format!("-DSCRATCH_DIR=\"{a}/s\"")));
        assert_eq!(cmdline[3], arg("-DDATA=\"/tmp/p/d\""));
        let (cmdline, _) = compile(&swap_hook(&["all"]), text, "/tmp/p", &[]);
        assert_eq!(cmdline[3], arg(&format!("-DDATA=\"{a}/d\"")));
    }

    /// The hook with the list `DATA` leaves `text` as it is, but for the maps.
    fn no_swap(text: &str) {
        let (cmdline, env_vars) = compile(&swap_hook(&["DATA"]), text, "/tmp/p", &[]);
        let mut want = line(text);
        want.extend(maps(&["/tmp/p", "/private/tmp/p"]));
        assert_eq!(cmdline, want, "{text}");
        assert_eq!(var(&env_vars, SWAP_VAR), None, "{text}");
    }

    #[test]
    fn a_flag_that_hides_the_path_from_the_check_keeps_the_line() {
        let flags = [
            "-flto",
            "-flto=thin",
            "-ffat-lto-objects",
            "-emit-llvm",
            "-fembed-bitcode",
            "-g3",
            "-ggdb3",
            "-fdebug-macro",
            "-gz",
            "-gz=zlib",
            "-gsplit-dwarf",
            "-save-temps",
            "-Xclang -fno-pch-timestamp",
            // An optimized compile can fold the bytes through any inlined call.
            "-O",
            "-O1",
            "-O2",
            "-O3",
            "-Os",
            "-Oz",
            "-Og",
            "-Ofast",
            "-O0 -O2",
        ];
        for flag in flags {
            no_swap(&format!("-c src/a.c {flag} -DDATA=\"/tmp/p/data\""));
        }
        for flags in ["-gz=none", "-O0", "-O2 -O0"] {
            let text = format!("-c src/a.c {flags} -DDATA=\"/tmp/p/data\"");
            let (_, env_vars) = compile(&swap_hook(&["DATA"]), &text, "/tmp/p", &[]);
            assert!(var(&env_vars, SWAP_VAR).is_some(), "{flags}");
        }
    }

    #[test]
    fn a_root_not_at_the_start_or_twice_keeps_the_line() {
        no_swap("-c src/a.c -DDATA=\"x:/tmp/p/a\"");
        no_swap("-c src/a.c -DDATA=\"/tmp/p/a:/tmp/p/b\"");
        no_swap("-c src/a.c -DDATA=\"/tmp/p/a\" -DDATA2=\"x/tmp/p\" -DDATA=\"/tmp/p/a/tmp/p\"");
        // Another folder whose name starts with the root, or no path at all.
        no_swap("-c src/a.c -DDATA=\"/tmp/px/a\"");
        no_swap("-c src/a.c -DDATA=1");
        no_swap("-c src/a.c");
    }

    #[test]
    fn a_root_too_long_for_the_padded_length_gets_no_swap() {
        let long = format!("/w/{}", "n".repeat(SWAP_LENGTH - 10));
        let fs = FakeFs::default()
            .with(&format!("{long}/.git"))
            .real(&long, &long);
        let swap = SwapOption {
            macros: vec!["DATA".into()],
            link_dir: LINKS.into(),
            id: 7,
        };
        let hook = CppPaths::new(fs, false, None, swap);
        let text = format!("-c src/a.c -DDATA=\"{long}/data\"");
        let (cmdline, env_vars) = compile(&hook, &text, &long, &[]);
        assert_eq!(cmdline[2], arg(&format!("-DDATA=\"{long}/data\"")));
        assert_eq!(var(&env_vars, SWAP_VAR), None);
    }

    #[test]
    fn a_and_bp_name_the_root_and_differ_at_every_byte_after_the_first() {
        let long = format!("/Users/someone/{}", "w".repeat(120));
        let roots = [
            "/private/tmp/p",
            "/Users/someone/projects/a-much-longer-worktree-name/x",
            long.as_str(),
        ];
        let links = [LINKS, "/tmp/slicecache-1234567/swap", "/tmp/s.l/swap"];
        for root in roots {
            for link_dir in links {
                let (a, bp) = swap_spellings(root, link_dir, 7).expect("spellings");
                let case = format!("{root} in {link_dir}");
                assert_eq!(a.len(), SWAP_LENGTH, "{case}");
                assert_eq!(bp.len(), SWAP_LENGTH, "{case}");
                assert_eq!(lexical(Path::new(&a)), Path::new(root), "{case}");
                assert!(a.starts_with("/.") && !a.contains(".."), "{case}: {a}");
                assert!(a.ends_with(root), "{case}");
                let name = bp
                    .strip_prefix(&format!("{link_dir}/"))
                    .expect("in the folder");
                assert!(!name.contains(['/', '.']) && name.len() <= 255, "{case}");
                let same = (1..SWAP_LENGTH).find(|&i| a.as_bytes()[i] == bp.as_bytes()[i]);
                assert_eq!(same, None, "{case}");
                let (_, other) = swap_spellings(root, link_dir, 8).unwrap();
                assert_ne!(bp, other, "{case}: one link per compile");
            }
        }
        // A link folder that leaves no room, or that is not a plain absolute path.
        assert_eq!(
            swap_spellings(&long, &format!("/{}", "l".repeat(70)), 7),
            None
        );
        assert_eq!(swap_spellings("/p", "tmp/swap", 7), None);
        assert_eq!(swap_spellings("/p", "/tmp//swap", 7), None);
        assert_eq!(swap_spellings("/p", "/.tmp/swap", 7), None);
    }
}
