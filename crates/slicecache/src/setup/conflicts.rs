//! Settings of the user that get in the way of the compiler launcher: another launcher, a
//! compiler cache in `CC` or `CXX` or on `PATH`, and the variables of ccache.
//!
//! The functions are pure: the environment and the program lookup come in as arguments.

use std::collections::BTreeMap;
use std::fmt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Finds programs. The real one looks in the folders of `PATH`.
pub trait Programs {
    /// The first program with this name.
    fn find(&self, name: &str) -> Option<PathBuf>;
    /// The file that the path is, after all links. The path itself when that fails.
    fn real(&self, path: &Path) -> PathBuf;
}

/// Looks for programs in the absolute folders of a `PATH` value.
pub struct PathPrograms {
    folders: Vec<PathBuf>,
}

impl PathPrograms {
    /// A relative folder, such as `.`, is skipped, so the current folder is never searched.
    pub fn new(path: Option<&str>) -> PathPrograms {
        let folders = path.unwrap_or_default().split(':').map(PathBuf::from);
        PathPrograms {
            folders: folders.filter(|folder| folder.is_absolute()).collect(),
        }
    }
}

impl Programs for PathPrograms {
    fn find(&self, name: &str) -> Option<PathBuf> {
        let program = |path: &PathBuf| {
            let file = std::fs::metadata(path);
            file.is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
        };
        self.folders
            .iter()
            .map(|folder| folder.join(name))
            .find(program)
    }

    fn real(&self, path: &Path) -> PathBuf {
        path.canonicalize().unwrap_or_else(|_| path.to_owned())
    }
}

/// Programs that cache compiles. Our own `sccache` is one too: in `CC` it runs two times.
pub const COMPILER_CACHES: [&str; 5] = ["ccache", "sccache", "distcc", "icecc", "buildcache"];

/// The compilers that a folder of ccache links, for example `/usr/lib/ccache`.
const COMPILERS: [&str; 6] = ["cc", "c++", "gcc", "g++", "clang", "clang++"];

/// The variables of ccache that are not a sign of two caches: the settings for hits from
/// another folder.
const NOT_TWO_CACHES: [&str; 2] = ["CCACHE_BASEDIR", "CCACHE_NOHASHDIR"];

/// The warning when `hash_dir` of ccache is off and the ccache path is on. Measured: without
/// `-ffile-prefix-map`, a hit from another folder then gives the object of that folder.
pub const HASH_DIR_OFF: &str = "the variable CCACHE_NOHASHDIR is set; a ccache hit from another \
     folder can then hold the paths of that folder; unset it, and add -ffile-prefix-map=<project \
     folder>=. to the compile flags";

/// Where ccache's `hash_dir` is false, when it is.
#[derive(Debug, PartialEq)]
pub enum HashDirOff {
    /// The variable `CCACHE_NOHASHDIR`.
    Variable,
    /// The line `hash_dir = false` in this config file of ccache.
    File(PathBuf),
}

impl fmt::Display for HashDirOff {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            HashDirOff::Variable => f.write_str(HASH_DIR_OFF),
            HashDirOff::File(file) => write!(
                f,
                "{} sets hash_dir = false; a ccache hit from another folder can then hold the \
                 paths of that folder; remove this line, and add -ffile-prefix-map=<project \
                 folder>=. to the compile flags",
                file.display().to_string().escape_debug()
            ),
        }
    }
}

/// Where `hash_dir` of ccache is false, from the variables and from `config` (the config file
/// of ccache and its text, see [`ccache_config_file`]). `CCACHE_NOHASHDIR` with each value,
/// also the empty one, is `hash_dir = false` for ccache 4.14 (it refuses the values 0, false,
/// disable and no with an error). A variable wins over the file, so with `CCACHE_HASHDIR` set
/// the file does not count.
pub fn hash_dir_off(
    vars: &BTreeMap<String, String>,
    config: Option<(&Path, &str)>,
) -> Option<HashDirOff> {
    if vars.contains_key("CCACHE_NOHASHDIR") {
        return Some(HashDirOff::Variable);
    }
    if vars.contains_key("CCACHE_HASHDIR") {
        return None;
    }
    let (file, text) = config?;
    // The last line with the key wins.
    let value = text.lines().rev().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "hash_dir").then(|| value.trim())
    });
    (value == Some("false")).then(|| HashDirOff::File(file.to_owned()))
}

/// The config file of ccache, as ccache 4.14 finds it: `CCACHE_CONFIGPATH`, else
/// `$CCACHE_DIR/ccache.conf`, else `~/.ccache/ccache.conf` when the folder `~/.ccache` is
/// there (`is_dir`), else `$XDG_CONFIG_HOME/ccache/ccache.conf`, else the default of the
/// system. ccache also reads a `cache_dir` from the system-wide file; this is not followed.
pub fn ccache_config_file(
    vars: &BTreeMap<String, String>,
    home: &Path,
    is_dir: impl Fn(&Path) -> bool,
) -> PathBuf {
    let var = |name: &str| vars.get(name).filter(|value| !value.is_empty());
    if let Some(path) = var("CCACHE_CONFIGPATH") {
        return PathBuf::from(path);
    }
    if let Some(dir) = var("CCACHE_DIR") {
        return Path::new(dir).join("ccache.conf");
    }
    let legacy = home.join(".ccache");
    if is_dir(&legacy) {
        return legacy.join("ccache.conf");
    }
    if let Some(dir) = var("XDG_CONFIG_HOME") {
        return Path::new(dir).join("ccache/ccache.conf");
    }
    if cfg!(target_os = "macos") {
        home.join("Library/Preferences/ccache/ccache.conf")
    } else {
        home.join(".config/ccache/ccache.conf")
    }
}

/// The last warning line when there is a conflict.
pub const RECONFIGURE: &str = "a build folder that exists keeps the launcher of its first configure; configure it again after you fix this";

#[derive(Debug, PartialEq)]
pub enum Conflict {
    /// A launcher variable that is not our `sccache`.
    Launcher { name: String, value: String },
    /// `CC` or `CXX` names a compiler cache.
    CompilerCache { name: String, tool: String },
    /// A compiler on `PATH` is a compiler cache. `path` and `folder` are as on `PATH`.
    OnPath {
        cc: String,
        tool: String,
        path: PathBuf,
        folder: PathBuf,
    },
    /// The `CCACHE_` variables that are set.
    Ccache(Vec<String>),
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // The texts come from the environment, and a control character must not drive the
        // terminal.
        let shown = |text: &str| text.escape_debug().to_string();
        let path = |path: &Path| shown(&path.display().to_string());
        let two = "with the launcher, each compile goes through two caches";
        match self {
            Conflict::Launcher { name, value } => write!(
                f,
                "the variable {name} is {}, and not the sccache of slicecache; the value that \
                 is set last wins",
                shown(value)
            ),
            Conflict::CompilerCache { name, tool } => write!(
                f,
                "the variable {name} names {tool}, a compiler cache too; {two}; set {name} to \
                 the compiler only"
            ),
            Conflict::OnPath {
                cc,
                tool,
                path: found,
                folder,
            } => write!(
                f,
                "{cc} in PATH is {tool} ({}); {two}; remove {} from PATH",
                path(found),
                path(folder)
            ),
            Conflict::Ccache(names) => {
                let (variables, are) = if names.len() == 1 {
                    ("variable", "is")
                } else {
                    ("variables", "are")
                };
                let names = shown(&names.join(", "));
                write!(
                    f,
                    "the {variables} {names} of ccache {are} set; if ccache also wraps your \
                     compiler, each compile goes through two caches"
                )
            }
        }
    }
}

/// The conflicts in this environment. `ours` is the path of our `sccache`, and `group_url` the
/// URL of the ccache group in the env file, when it has one.
pub fn conflicts(
    vars: &BTreeMap<String, String>,
    programs: &impl Programs,
    ours: &str,
    group_url: Option<&str>,
) -> Vec<Conflict> {
    let mut found = Vec::new();
    for name in ["CMAKE_C_COMPILER_LAUNCHER", "CMAKE_CXX_COMPILER_LAUNCHER"] {
        if let Some(value) = vars.get(name)
            && !value.is_empty()
            && value != ours
        {
            let (name, value) = (name.to_owned(), value.clone());
            found.push(Conflict::Launcher { name, value });
        }
    }
    for name in ["CC", "CXX"] {
        let word = vars
            .get(name)
            .and_then(|value| value.split_whitespace().next());
        if let Some(tool) = word.and_then(|word| cache_in(word, programs)) {
            let name = name.to_owned();
            found.push(Conflict::CompilerCache { name, tool });
        }
    }
    let mut folders = Vec::new();
    for cc in COMPILERS {
        let Some(path) = programs.find(cc) else {
            continue;
        };
        let Some(tool) = cache_name(&programs.real(&path)) else {
            continue;
        };
        let folder = path.parent().unwrap_or(Path::new("/")).to_owned();
        if !folders.contains(&folder) {
            folders.push(folder.clone());
            let cc = cc.to_owned();
            found.push(Conflict::OnPath {
                cc,
                tool,
                path,
                folder,
            });
        }
    }
    // The variables of the ccache group only with the values that the group sets: another
    // URL, or the variables of a group that is gone (open shells keep them after `--off`),
    // are warnings. docs/cpp.md asks for `CCACHE_BASEDIR`; `CCACHE_NOHASHDIR` has a warning of
    // its own (`HashDirOff`).
    let of_group = |name: &str| {
        let value = vars.get(name).map(String::as_str);
        match (name, group_url) {
            ("CCACHE_REMOTE_STORAGE", Some(url)) => value == Some(url),
            ("CCACHE_REMOTE_ONLY" | "CCACHE_NOCOMPRESS", Some(_)) => value == Some("1"),
            _ => false,
        }
    };
    let names = vars.keys().filter(|name| {
        name.starts_with("CCACHE_") && !of_group(name) && !NOT_TWO_CACHES.contains(&name.as_str())
    });
    let names: Vec<String> = names.cloned().collect(); // sorted, from the BTreeMap
    if !names.is_empty() {
        found.push(Conflict::Ccache(names));
    }
    found
}

/// The compiler cache that the first word of `CC` or `CXX` is, by its name or by its file.
fn cache_in(word: &str, programs: &impl Programs) -> Option<String> {
    cache_name(Path::new(word)).or_else(|| {
        let path = if word.contains('/') {
            Some(PathBuf::from(word))
        } else {
            programs.find(word)
        };
        cache_name(&programs.real(&path?))
    })
}

/// The name of the file, when it is a compiler cache.
fn cache_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    COMPILER_CACHES.contains(&name).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const OURS: &str = "/h/bin/sccache";

    /// Name to found path, and path to real path.
    #[derive(Default)]
    struct Fake {
        found: BTreeMap<String, PathBuf>,
        real: BTreeMap<PathBuf, PathBuf>,
    }

    impl Fake {
        fn with(mut self, name: &str, found: &str, real: &str) -> Fake {
            self.found.insert(name.to_owned(), found.into());
            self.real.insert(found.into(), real.into());
            self
        }
    }

    impl Programs for Fake {
        fn find(&self, name: &str) -> Option<PathBuf> {
            self.found.get(name).cloned()
        }

        fn real(&self, path: &Path) -> PathBuf {
            self.real
                .get(path)
                .cloned()
                .unwrap_or_else(|| path.to_owned())
        }
    }

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        let pairs = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string()));
        pairs.collect()
    }

    fn plain() -> Fake {
        Fake::default()
            .with("clang", "/usr/bin/clang", "/usr/bin/clang")
            .with("cc", "/usr/bin/cc", "/usr/bin/clang")
    }

    fn launcher(name: &str, value: &str) -> Conflict {
        let (name, value) = (name.to_owned(), value.to_owned());
        Conflict::Launcher { name, value }
    }

    fn cache(name: &str, tool: &str) -> Conflict {
        let (name, tool) = (name.to_owned(), tool.to_owned());
        Conflict::CompilerCache { name, tool }
    }

    #[test]
    fn another_launcher_is_a_conflict_and_ours_is_not() {
        let found = conflicts(
            &vars(&[("CMAKE_C_COMPILER_LAUNCHER", "ccache")]),
            &plain(),
            OURS,
            None,
        );
        assert_eq!(found, [launcher("CMAKE_C_COMPILER_LAUNCHER", "ccache")]);
        for value in [OURS, ""] {
            let pairs = [
                ("CMAKE_C_COMPILER_LAUNCHER", value),
                ("CMAKE_CXX_COMPILER_LAUNCHER", value),
            ];
            assert_eq!(conflicts(&vars(&pairs), &plain(), OURS, None), []);
        }
    }

    #[test]
    fn a_compiler_cache_in_cc_or_cxx_is_a_conflict() {
        for cc in ["clang", "/usr/bin/gcc-14"] {
            let found = conflicts(&vars(&[("CC", cc), ("CXX", cc)]), &plain(), OURS, None);
            assert_eq!(found, [], "{cc}");
        }
        let mut programs = plain();
        programs
            .real
            .insert("/usr/lib/ccache/g++".into(), "/usr/bin/ccache".into());
        let pairs = [("CC", "ccache clang"), ("CXX", "/usr/lib/ccache/g++")];
        let found = conflicts(&vars(&pairs), &programs, OURS, None);
        assert_eq!(found, [cache("CC", "ccache"), cache("CXX", "ccache")]);
        let found = conflicts(&vars(&[("CC", OURS)]), &plain(), OURS, None);
        assert_eq!(found, [cache("CC", "sccache")]);
        let programs = Fake::default().with("cc", "/x/cc", "/opt/bin/distcc");
        let found = conflicts(&vars(&[("CC", " cc -O2")]), &programs, OURS, None);
        assert_eq!(found[0], cache("CC", "distcc"));
    }

    #[test]
    fn a_folder_of_compiler_caches_on_path_is_one_conflict() {
        let programs = Fake::default()
            .with("cc", "/usr/lib/ccache/cc", "/usr/bin/ccache")
            .with("c++", "/usr/lib/ccache/c++", "/usr/bin/ccache")
            .with("gcc", "/usr/bin/gcc", "/usr/bin/gcc-14");
        let found = conflicts(&vars(&[]), &programs, OURS, None);
        assert_eq!(
            found,
            [Conflict::OnPath {
                cc: "cc".into(),
                tool: "ccache".into(),
                path: "/usr/lib/ccache/cc".into(),
                folder: "/usr/lib/ccache".into(),
            }]
        );
        for tool in ["distcc", "icecc", "buildcache"] {
            let real = format!("/opt/bin/{tool}");
            let programs = Fake::default().with("clang++", "/m/clang++", &real);
            let found = conflicts(&vars(&[]), &programs, OURS, None);
            assert_eq!(found.len(), 1, "{tool}");
            assert!(matches!(&found[0], Conflict::OnPath { tool: t, .. } if t == tool));
        }
    }

    #[test]
    fn the_variables_of_ccache_are_one_conflict() {
        let pairs = [
            ("CCACHE_MAXSIZE", "5G"),
            ("CCACHE_DIR", "/c"),
            ("HOME", "/h"),
        ];
        let found = conflicts(&vars(&pairs), &plain(), OURS, None);
        let names = vec!["CCACHE_DIR".to_owned(), "CCACHE_MAXSIZE".to_owned()];
        assert_eq!(found, [Conflict::Ccache(names)]);
        assert_eq!(
            conflicts(&vars(&[("HOME", "/h")]), &plain(), OURS, None),
            []
        );
    }

    #[test]
    fn the_variables_that_setup_writes_are_no_conflict() {
        let url = "slicecache://local helper=/h/helper";
        let pairs = [
            ("CCACHE_REMOTE_STORAGE", url),
            ("CCACHE_REMOTE_ONLY", "1"),
            ("CCACHE_NOCOMPRESS", "1"),
        ];
        assert_eq!(conflicts(&vars(&pairs), &plain(), OURS, Some(url)), []);
        let mut with_dir = pairs.to_vec();
        with_dir.push(("CCACHE_DIR", "/c"));
        let found = conflicts(&vars(&with_dir), &plain(), OURS, Some(url));
        assert_eq!(found, [Conflict::Ccache(vec!["CCACHE_DIR".to_owned()])]);
    }

    #[test]
    fn another_remote_storage_is_a_conflict() {
        let pairs = [
            ("CCACHE_REMOTE_STORAGE", "redis://cache"),
            ("CCACHE_REMOTE_ONLY", "1"),
            ("CCACHE_NOCOMPRESS", "1"),
        ];
        let found = conflicts(&vars(&pairs), &plain(), OURS, Some("slicecache://local"));
        let names = vec!["CCACHE_REMOTE_STORAGE".to_owned()];
        assert_eq!(found, [Conflict::Ccache(names)]);
        let pairs = [("CCACHE_REMOTE_ONLY", "true")];
        let found = conflicts(&vars(&pairs), &plain(), OURS, Some("slicecache://local"));
        let names = vec!["CCACHE_REMOTE_ONLY".to_owned()];
        assert_eq!(found, [Conflict::Ccache(names)]);
    }

    #[test]
    fn the_variables_of_a_group_that_is_gone_are_a_conflict() {
        // An open shell after `setup --off`, and a plain setup with no group.
        let pairs = [
            ("CCACHE_REMOTE_STORAGE", "slicecache://local"),
            ("CCACHE_REMOTE_ONLY", "1"),
            ("CCACHE_NOCOMPRESS", "1"),
        ];
        let found = conflicts(&vars(&pairs), &plain(), OURS, None);
        let names = [
            "CCACHE_NOCOMPRESS",
            "CCACHE_REMOTE_ONLY",
            "CCACHE_REMOTE_STORAGE",
        ];
        let names = names.map(str::to_owned).to_vec();
        assert_eq!(found, [Conflict::Ccache(names)]);
    }

    #[test]
    fn base_dir_is_no_conflict_and_hash_dir_has_its_own_warning() {
        let pairs = [("CCACHE_BASEDIR", "/p"), ("CCACHE_NOHASHDIR", "1")];
        assert_eq!(conflicts(&vars(&pairs), &plain(), OURS, None), []);
        assert_eq!(
            hash_dir_off(&vars(&pairs), None),
            Some(HashDirOff::Variable)
        );
        for value in ["", "true", "0"] {
            let found = hash_dir_off(&vars(&[("CCACHE_NOHASHDIR", value)]), None);
            assert_eq!(found, Some(HashDirOff::Variable), "{value}");
        }
        assert_eq!(hash_dir_off(&vars(&[("CCACHE_BASEDIR", "/p")]), None), None);
        assert_eq!(
            HASH_DIR_OFF,
            "the variable CCACHE_NOHASHDIR is set; a ccache hit from another folder can then \
             hold the paths of that folder; unset it, and add -ffile-prefix-map=<project \
             folder>=. to the compile flags"
        );
        assert_eq!(HashDirOff::Variable.to_string(), HASH_DIR_OFF);
    }

    #[test]
    fn hash_dir_false_in_the_config_file_is_off_too() {
        let file = Path::new("/c/ccache.conf");
        let off = Some(HashDirOff::File(file.to_owned()));
        let none = vars(&[]);
        for text in [
            "hash_dir = false\n",
            "max_size = 5G\n  hash_dir=false  \n",
            "hash_dir = true\nhash_dir = false\n",
        ] {
            assert_eq!(hash_dir_off(&none, Some((file, text))), off, "{text}");
        }
        for text in [
            "",
            "hash_dir = true\n",
            "hash_dir = false\nhash_dir = true\n",
            "# hash_dir = false\n",
            "base_dir = /hash_dir = false\n",
        ] {
            assert_eq!(hash_dir_off(&none, Some((file, text))), None, "{text}");
        }
        let text = Some((file, "hash_dir = false\n"));
        // A variable wins over the file.
        assert_eq!(hash_dir_off(&vars(&[("CCACHE_HASHDIR", "")]), text), None);
        let nohash = vars(&[("CCACHE_NOHASHDIR", "1")]);
        assert_eq!(hash_dir_off(&nohash, text), Some(HashDirOff::Variable));
        assert_eq!(
            HashDirOff::File(file.to_owned()).to_string(),
            "/c/ccache.conf sets hash_dir = false; a ccache hit from another folder can then \
             hold the paths of that folder; remove this line, and add \
             -ffile-prefix-map=<project folder>=. to the compile flags"
        );
    }

    #[test]
    fn the_config_file_of_ccache_is_found_as_ccache_finds_it() {
        let home = Path::new("/h");
        let no_dir = |_: &Path| false;
        let all = [
            ("CCACHE_CONFIGPATH", "/a/my.conf"),
            ("CCACHE_DIR", "/d"),
            ("XDG_CONFIG_HOME", "/x"),
        ];
        let found = |pairs: &[(&str, &str)], legacy: bool| {
            ccache_config_file(&vars(pairs), home, |path| {
                legacy && path == Path::new("/h/.ccache")
            })
        };
        assert_eq!(found(&all, true), Path::new("/a/my.conf"));
        assert_eq!(found(&all[1..], true), Path::new("/d/ccache.conf"));
        assert_eq!(found(&all[2..], true), Path::new("/h/.ccache/ccache.conf"));
        assert_eq!(found(&all[2..], false), Path::new("/x/ccache/ccache.conf"));
        let default = if cfg!(target_os = "macos") {
            "/h/Library/Preferences/ccache/ccache.conf"
        } else {
            "/h/.config/ccache/ccache.conf"
        };
        assert_eq!(
            ccache_config_file(&vars(&[]), home, no_dir),
            Path::new(default)
        );
        // An empty variable counts as not set.
        let empty = [("CCACHE_CONFIGPATH", ""), ("CCACHE_DIR", "")];
        assert_eq!(
            ccache_config_file(&vars(&empty), home, no_dir),
            Path::new(default)
        );
    }

    #[test]
    fn the_texts_are_those_of_the_context() {
        let texts = [
            (
                launcher("CMAKE_CXX_COMPILER_LAUNCHER", "ccache"),
                "the variable CMAKE_CXX_COMPILER_LAUNCHER is ccache, and not the sccache of \
                 slicecache; the value that is set last wins",
            ),
            (
                cache("CC", "ccache"),
                "the variable CC names ccache, a compiler cache too; with the launcher, each \
                 compile goes through two caches; set CC to the compiler only",
            ),
            (
                Conflict::OnPath {
                    cc: "cc".into(),
                    tool: "ccache".into(),
                    path: "/usr/lib/ccache/cc".into(),
                    folder: "/usr/lib/ccache".into(),
                },
                "cc in PATH is ccache (/usr/lib/ccache/cc); with the launcher, each compile goes \
                 through two caches; remove /usr/lib/ccache from PATH",
            ),
            (
                Conflict::Ccache(vec!["CCACHE_DIR".into()]),
                "the variable CCACHE_DIR of ccache is set; if ccache also wraps your compiler, \
                 each compile goes through two caches",
            ),
            (
                Conflict::Ccache(vec!["CCACHE_DIR".into(), "CCACHE_MAXSIZE".into()]),
                "the variables CCACHE_DIR, CCACHE_MAXSIZE of ccache are set; if ccache also \
                 wraps your compiler, each compile goes through two caches",
            ),
        ];
        for (conflict, text) in texts {
            assert_eq!(conflict.to_string(), text);
        }
    }

    #[test]
    fn a_control_character_is_shown_escaped() {
        let text = launcher("CMAKE_C_COMPILER_LAUNCHER", "a\x1b[2Jb").to_string();
        assert!(!text.contains('\x1b'), "{text:?}");
        assert!(text.contains(r"a\u{1b}[2Jb"), "{text}");
        let on_path = Conflict::OnPath {
            cc: "cc".into(),
            tool: "ccache".into(),
            path: "/m\x1b/cc".into(),
            folder: "/m\x1b".into(),
        };
        assert!(!on_path.to_string().contains('\x1b'));
    }

    #[test]
    fn the_path_walk_skips_relative_folders_and_finds_programs() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        for folder in [&a, &b] {
            std::fs::create_dir(folder).unwrap();
        }
        let path = format!("{}:rel::.:{}", a.display(), b.display());
        let programs = PathPrograms::new(Some(&path));
        assert_eq!(programs.folders, [a.clone(), b.clone()]);
        assert!(PathPrograms::new(None).folders.is_empty());

        let file = |path: &Path, mode: u32| {
            std::fs::write(path, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        file(&a.join("cc"), 0o644); // not a program
        file(&b.join("cc"), 0o755);
        std::fs::create_dir(a.join("gcc")).unwrap(); // not a file
        file(&b.join("gcc"), 0o755);
        assert_eq!(programs.find("cc"), Some(b.join("cc")));
        assert_eq!(programs.find("gcc"), Some(b.join("gcc")));
        assert_eq!(programs.find("clang"), None);

        std::os::unix::fs::symlink(b.join("cc"), a.join("c++")).unwrap();
        assert_eq!(programs.find("c++"), Some(a.join("c++")));
        let real = programs.real(&a.join("c++"));
        assert_eq!(real, b.join("cc").canonicalize().unwrap());
        let absent = Path::new("/no/such/file");
        assert_eq!(programs.real(absent), absent);
    }
}
