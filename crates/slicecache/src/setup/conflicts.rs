//! Settings of the user that get in the way of the compiler launcher: another launcher, a
//! compiler cache in `CC` or `CXX` or on `PATH`, and the variables of ccache.
//!
//! The functions are pure: the environment and the program lookup come in as arguments.

use std::collections::BTreeMap;
use std::fmt;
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
        let _ = path;
        PathPrograms {
            folders: Vec::new(),
        }
    }
}

impl Programs for PathPrograms {
    fn find(&self, name: &str) -> Option<PathBuf> {
        let _ = (name, &self.folders);
        None
    }

    fn real(&self, path: &Path) -> PathBuf {
        path.to_owned()
    }
}

/// Programs that cache compiles. Our own `sccache` is one too: in `CC` it runs two times.
pub const COMPILER_CACHES: [&str; 5] = ["ccache", "sccache", "distcc", "icecc", "buildcache"];

/// The compilers that a folder of ccache links, for example `/usr/lib/ccache`.
const COMPILERS: [&str; 6] = ["cc", "c++", "gcc", "g++", "clang", "clang++"];

/// The `CCACHE_` variables that slicecache writes itself.
pub const CCACHE_OURS: [&str; 0] = [];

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
        let _ = (f, COMPILERS);
        Ok(())
    }
}

/// The conflicts in this environment. `ours` is the path of our `sccache`.
pub fn conflicts(
    vars: &BTreeMap<String, String>,
    programs: &impl Programs,
    ours: &str,
) -> Vec<Conflict> {
    let _ = (vars, programs.find(ours), CCACHE_OURS);
    Vec::new()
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
        );
        assert_eq!(found, [launcher("CMAKE_C_COMPILER_LAUNCHER", "ccache")]);
        for value in [OURS, ""] {
            let pairs = [
                ("CMAKE_C_COMPILER_LAUNCHER", value),
                ("CMAKE_CXX_COMPILER_LAUNCHER", value),
            ];
            assert_eq!(conflicts(&vars(&pairs), &plain(), OURS), []);
        }
    }

    #[test]
    fn a_compiler_cache_in_cc_or_cxx_is_a_conflict() {
        for cc in ["clang", "/usr/bin/gcc-14"] {
            let found = conflicts(&vars(&[("CC", cc), ("CXX", cc)]), &plain(), OURS);
            assert_eq!(found, [], "{cc}");
        }
        let mut programs = plain();
        programs
            .real
            .insert("/usr/lib/ccache/g++".into(), "/usr/bin/ccache".into());
        let pairs = [("CC", "ccache clang"), ("CXX", "/usr/lib/ccache/g++")];
        let found = conflicts(&vars(&pairs), &programs, OURS);
        assert_eq!(found, [cache("CC", "ccache"), cache("CXX", "ccache")]);
        let found = conflicts(&vars(&[("CC", OURS)]), &plain(), OURS);
        assert_eq!(found, [cache("CC", "sccache")]);
        let programs = Fake::default().with("cc", "/x/cc", "/opt/bin/distcc");
        let found = conflicts(&vars(&[("CC", " cc -O2")]), &programs, OURS);
        assert_eq!(found[0], cache("CC", "distcc"));
    }

    #[test]
    fn a_folder_of_compiler_caches_on_path_is_one_conflict() {
        let programs = Fake::default()
            .with("cc", "/usr/lib/ccache/cc", "/usr/bin/ccache")
            .with("c++", "/usr/lib/ccache/c++", "/usr/bin/ccache")
            .with("gcc", "/usr/bin/gcc", "/usr/bin/gcc-14");
        let found = conflicts(&vars(&[]), &programs, OURS);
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
            let found = conflicts(&vars(&[]), &programs, OURS);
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
        let found = conflicts(&vars(&pairs), &plain(), OURS);
        let names = vec!["CCACHE_DIR".to_owned(), "CCACHE_MAXSIZE".to_owned()];
        assert_eq!(found, [Conflict::Ccache(names)]);
        assert_eq!(conflicts(&vars(&[("HOME", "/h")]), &plain(), OURS), []);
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
