//! The environment file for CMake that `slicecache setup` writes, the line that sources it, and
//! the shell profiles that get this line (for zsh `~/.zshenv`, and `$ZDOTDIR/.zshenv` when
//! ZDOTDIR is set: zsh reads `.zshenv` also when it is not interactive).
//!
//! The functions are pure: they read no environment and touch no file.

use super::{MARK, without_our_lines_in_bytes};
use anyhow::{Result, bail};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Line 1 of the file. Setup changes or removes only a file that starts with it.
pub const MARKER: &str = "# Written by slicecache setup. slicecache setup --off removes this file.";

/// Each group of lines starts with a line that starts with this text. The group ends before
/// the next such line, or at the end of the file.
const GROUP_START: &str = "# slicecache: ";

/// The group of the C/C++ compiler launcher.
const LAUNCHER_GROUP: &str = "# slicecache: C/C++ compiler launcher for CMake";

/// Ok for an empty text, or for a text that setup wrote.
pub fn check_ours(text: &str) -> Result<()> {
    if text.is_empty() || text.split('\n').next() == Some(MARKER) {
        Ok(())
    } else {
        bail!("it was not written by slicecache setup; remove it first")
    }
}

/// The text as one word for `sh`: in single quotes, and each `'` as `'\''`.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The new text of the file: the old text with the launcher group for this `sccache`.
pub fn env_text(sccache: &str, old: &str) -> Result<String> {
    one_line(sccache)?;
    let value = quote(sccache);
    let group = format!(
        "{LAUNCHER_GROUP}\nexport CMAKE_C_COMPILER_LAUNCHER={value}\n\
         export CMAKE_CXX_COMPILER_LAUNCHER={value}\n"
    );
    with_group(old, LAUNCHER_GROUP, &group)
}

/// The text with `group`, whose first line is `header`, in the place of the group with that
/// header, or at the end. The other groups stay as they are.
pub fn with_group(old: &str, header: &str, group: &str) -> Result<String> {
    check_ours(old)?;
    if old.is_empty() {
        return Ok(format!("{MARKER}\n{group}"));
    }
    let mut text = String::new();
    let mut found = false;
    let mut in_group = false;
    for line in old.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if bare.starts_with(GROUP_START) {
            in_group = bare == header;
            if in_group && !found {
                text += group;
                found = true;
            }
        }
        if !in_group {
            text += line;
        }
    }
    if !found {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text += group;
    }
    Ok(text)
}

/// The text with no group whose first line is `header`. The other groups stay as they are.
pub fn without_group(old: &str, header: &str) -> Result<String> {
    check_ours(old)?;
    let mut text = String::new();
    let mut in_group = false;
    for line in old.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if bare.starts_with(GROUP_START) {
            in_group = bare == header;
        }
        if !in_group {
            text += line;
        }
    }
    Ok(text)
}

/// The line that sources the file. It does nothing, and exits 0, when the file is not there:
/// as the last line of a profile, it gives the status of `. <profile>` in a `set -e` script.
pub fn source_line(env_file: &str) -> Result<String> {
    one_line(env_file)?;
    let file = quote(env_file);
    Ok(format!("if [ -f {file} ]; then . {file}; fi"))
}

/// The profile files that the shell of the user runs, from `SHELL`. Empty for a shell that
/// setup does not know.
pub fn profile_files(
    vars: &BTreeMap<String, String>,
    home: &Path,
    exists: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let shell = vars.get("SHELL").map(Path::new);
    match shell
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
    {
        // Not .zshrc: zsh reads it only when it is interactive, so a script, an IDE or an
        // agent shell would not get the launcher. Always ~/.zshenv: a new zsh reads it, also
        // when it sets ZDOTDIR there (the XDG layout), and then never reads $ZDOTDIR/.zshenv.
        // Also $ZDOTDIR/.zshenv: a zsh that gets ZDOTDIR from its parent reads only that one.
        // A shell that reads both sources the env file two times, which does no harm.
        Some("zsh") => zsh_files(vars, home, &[".zshenv"]),
        Some("bash") => {
            // Login bash reads the first of these that exists.
            let login = [".bash_profile", ".bash_login"].map(|name| home.join(name));
            let login = login.into_iter().find(|file| exists(file));
            vec![
                home.join(".bashrc"),
                login.unwrap_or_else(|| home.join(".profile")),
            ]
        }
        Some("sh" | "dash" | "ksh") => vec![home.join(".profile")],
        _ => Vec::new(),
    }
}

/// Profile files of the shell of the user where an older setup put the line: `.zshrc` for zsh,
/// in the home folder and in ZDOTDIR. Setup removes the line from them, because the line is
/// now in `.zshenv`.
pub fn old_profile_files(vars: &BTreeMap<String, String>, home: &Path) -> Vec<PathBuf> {
    let shell = vars.get("SHELL").map(Path::new);
    match shell
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
    {
        Some("zsh") => zsh_files(vars, home, &[".zshrc"]),
        _ => Vec::new(),
    }
}

/// All profile files that can have the line, also of a shell that the user used before, and
/// `.zshrc`, where an older setup put it.
pub fn all_profile_files(vars: &BTreeMap<String, String>, home: &Path) -> Vec<PathBuf> {
    let mut files = zsh_files(vars, home, &[".zshenv", ".zshrc"]);
    let bash = [".bashrc", ".bash_profile", ".bash_login", ".profile"];
    files.extend(bash.map(|name| home.join(name)));
    files
}

/// The files `names` of zsh in the home folder and in `ZDOTDIR`, with no duplicates.
fn zsh_files(vars: &BTreeMap<String, String>, home: &Path, names: &[&str]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for name in names {
        for folder in [home.to_owned(), zdotdir(vars, home)] {
            let file = folder.join(name);
            if !files.contains(&file) {
                files.push(file);
            }
        }
    }
    files
}

/// The folder of the files of zsh: `ZDOTDIR` when it is absolute, else the home folder.
fn zdotdir(vars: &BTreeMap<String, String>, home: &Path) -> PathBuf {
    let folder = vars.get("ZDOTDIR").map(PathBuf::from);
    folder
        .filter(|folder| folder.is_absolute())
        .unwrap_or_else(|| home.to_owned())
}

/// The profile text with one marked line that runs `line`. The text need not be UTF-8.
pub fn with_profile_line(text: &[u8], line: &str) -> Vec<u8> {
    let marked = format!("{line} {MARK}");
    let mut lines = text.split(|&b| b == b'\n');
    if lines.any(|old| old.strip_suffix(b"\r").unwrap_or(old) == marked.as_bytes()) {
        return text.to_owned();
    }
    let mut text = without_our_lines_in_bytes(text);
    if !text.is_empty() && !text.ends_with(b"\n") {
        text.push(b'\n');
    }
    text.extend_from_slice(marked.as_bytes());
    text.push(b'\n');
    text
}

pub fn one_line(path: &str) -> Result<()> {
    if path.contains(['\n', '\r']) {
        bail!("the path {path:?} has a line break");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const NEW: &str = "# Written by slicecache setup. slicecache setup --off removes this file.\n\
        # slicecache: C/C++ compiler launcher for CMake\n\
        export CMAKE_C_COMPILER_LAUNCHER='/p/sccache'\n\
        export CMAKE_CXX_COMPILER_LAUNCHER='/p/sccache'\n";

    #[test]
    fn a_new_file_has_the_marker_and_the_two_variables() {
        assert_eq!(env_text("/p/sccache", "").unwrap(), NEW);
        assert_eq!(env_text("/p/sccache", NEW).unwrap(), NEW);
    }

    #[test]
    fn another_path_changes_only_the_launcher_group() {
        let ccache = "# slicecache: ccache\nexport CCACHE_X=1\n";
        let launcher = |path: &str| env_text(path, "").unwrap()[MARKER.len() + 1..].to_owned();
        for (old, new) in [
            (
                format!("{NEW}{ccache}"),
                format!("{MARKER}\n{}{ccache}", launcher("/q/sccache")),
            ),
            (
                format!("{MARKER}\n{ccache}{}", launcher("/p/sccache")),
                format!("{MARKER}\n{ccache}{}", launcher("/q/sccache")),
            ),
            (
                format!("{MARKER}\n{}", ccache.trim_end()),
                format!("{MARKER}\n{ccache}{}", launcher("/q/sccache")),
            ),
        ] {
            assert_eq!(env_text("/q/sccache", &old).unwrap(), new, "{old}");
            assert_eq!(env_text("/q/sccache", &new).unwrap(), new);
        }
    }

    #[test]
    fn a_group_keeps_the_other_groups_and_is_written_one_time() {
        let other = "# slicecache: other\nexport B=2\n";
        let mine = "# slicecache: mine\nexport A=1\n";
        let text = with_group(&format!("{MARKER}\n{other}"), "# slicecache: mine", mine).unwrap();
        assert_eq!(text, format!("{MARKER}\n{other}{mine}"));
        assert_eq!(with_group(&text, "# slicecache: mine", mine).unwrap(), text);
        let changed = "# slicecache: mine\nexport A=3\n";
        let text = with_group(&text, "# slicecache: mine", changed).unwrap();
        assert_eq!(text, format!("{MARKER}\n{other}{changed}"));
        // The launcher group keeps a ccache group, and the other way round.
        let launcher = env_text("/p/sccache", &text).unwrap();
        assert!(
            launcher.contains(changed) && launcher.contains(other),
            "{launcher}"
        );
        let again = with_group(&launcher, "# slicecache: mine", changed).unwrap();
        assert_eq!(again, launcher);
        assert!(with_group("export X=1\n", "# slicecache: mine", mine).is_err());
        let gone = without_group(&launcher, "# slicecache: mine").unwrap();
        assert_eq!(
            gone,
            env_text("/p/sccache", &format!("{MARKER}\n{other}")).unwrap()
        );
        assert_eq!(without_group(&gone, "# slicecache: mine").unwrap(), gone);
        assert_eq!(without_group("", "# slicecache: mine").unwrap(), "");
        assert!(without_group("export X=1\n", "# slicecache: mine").is_err());
        assert_eq!(
            with_group("", "# slicecache: mine", mine).unwrap(),
            format!("{MARKER}\n{mine}")
        );
    }

    #[test]
    fn a_file_of_another_program_is_refused() {
        assert!(check_ours("").is_ok());
        assert!(check_ours(NEW).is_ok());
        for text in [
            "export A=1\n",
            "\n",
            "# slicecache: x\n",
            &format!("\n{NEW}"),
        ] {
            assert!(check_ours(text).is_err(), "{text}");
            assert!(env_text("/p/sccache", text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_path_with_a_line_break_is_refused() {
        for path in ["/a\nb/sccache", "/a\rb/sccache"] {
            assert!(env_text(path, "").is_err());
            assert!(source_line(path).is_err());
        }
    }

    #[test]
    fn a_quoted_path_comes_back_from_sh_byte_for_byte() {
        let path = "/h/a b/it's $(x) `y` \\z";
        assert_eq!(quote("/h/a b/it's"), r"'/h/a b/it'\''s'");
        let text = env_text(path, "").unwrap();
        let script = format!("{text}printf %s \"$CMAKE_CXX_COMPILER_LAUNCHER\"");
        let out = Command::new("sh").arg("-c").arg(script).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, path.as_bytes());
    }

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        let pairs = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string()));
        pairs.collect()
    }

    #[test]
    fn each_shell_has_its_profile_files() {
        let home = Path::new("/h");
        let files = |pairs: &[(&str, &str)], existing: &[&str]| -> Vec<PathBuf> {
            let exists = |path: &Path| existing.iter().any(|file| path == Path::new(file));
            profile_files(&vars(pairs), home, exists)
        };
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();
        // .zshenv, because zsh reads .zshrc only when it is interactive.
        assert_eq!(files(&[("SHELL", "/bin/zsh")], &[]), paths(&["/h/.zshenv"]));
        // A new zsh reads ~/.zshenv, also when that file sets ZDOTDIR. A zsh that gets ZDOTDIR
        // from its parent reads only $ZDOTDIR/.zshenv.
        let zdot = [("SHELL", "/bin/zsh"), ("ZDOTDIR", "/z")];
        assert_eq!(files(&zdot, &[]), paths(&["/h/.zshenv", "/z/.zshenv"]));
        for zdot in ["", "rel", "/h", "/h/"] {
            let pairs = [("SHELL", "/bin/zsh"), ("ZDOTDIR", zdot)];
            assert_eq!(files(&pairs, &[]), paths(&["/h/.zshenv"]));
        }
        // Login bash reads the first of .bash_profile, .bash_login and .profile.
        let bash = [("SHELL", "/usr/local/bin/bash")];
        let both = ["/h/.bash_profile", "/h/.bash_login"];
        let wanted = paths(&["/h/.bashrc", "/h/.bash_profile"]);
        assert_eq!(files(&bash, &both), wanted);
        let wanted = paths(&["/h/.bashrc", "/h/.bash_login"]);
        assert_eq!(files(&bash, &["/h/.bash_login"]), wanted);
        assert_eq!(files(&bash, &[]), paths(&["/h/.bashrc", "/h/.profile"]));
        for shell in ["/bin/sh", "/bin/dash", "/bin/ksh"] {
            assert_eq!(files(&[("SHELL", shell)], &[]), paths(&["/h/.profile"]));
        }
        assert!(files(&[], &[]).is_empty());
        for shell in ["/usr/bin/fish", "/bin/tcsh"] {
            assert!(files(&[("SHELL", shell)], &both).is_empty());
        }
    }

    #[test]
    fn off_looks_at_the_files_of_all_shells() {
        let home = Path::new("/h");
        let all = [
            "/h/.zshenv",
            "/h/.zshrc",
            "/h/.bashrc",
            "/h/.bash_profile",
            "/h/.bash_login",
            "/h/.profile",
        ];
        let all: Vec<PathBuf> = all.iter().map(PathBuf::from).collect();
        assert_eq!(all_profile_files(&vars(&[]), home), all);
        for zdot in ["/h", "/h/", "", "rel"] {
            let found = all_profile_files(&vars(&[("ZDOTDIR", zdot)]), home);
            assert_eq!(found, all, "{zdot}");
        }
        let found = all_profile_files(&vars(&[("ZDOTDIR", "/z")]), home);
        let mut wanted = all.clone();
        wanted.insert(1, PathBuf::from("/z/.zshenv"));
        wanted.insert(3, PathBuf::from("/z/.zshrc"));
        assert_eq!(found, wanted);
    }

    #[test]
    fn zsh_loses_the_line_of_an_older_setup_in_zshrc() {
        let home = Path::new("/h");
        let old = |pairs: &[(&str, &str)]| old_profile_files(&vars(pairs), home);
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(old(&[("SHELL", "/bin/zsh")]), paths(&["/h/.zshrc"]));
        let zdot = [("SHELL", "/bin/zsh"), ("ZDOTDIR", "/z")];
        assert_eq!(old(&zdot), paths(&["/h/.zshrc", "/z/.zshrc"]));
        assert!(old(&[("SHELL", "/bin/bash")]).is_empty());
    }

    #[test]
    fn a_profile_gets_one_marked_line() {
        let add = |text: &[u8]| with_profile_line(text, "L");
        let user = b"alias ll='ls -l'\n";
        let on = add(user);
        assert_eq!(on, b"alias ll='ls -l'\nL # slicecache setup\n");
        assert_eq!(add(&on), on);
        assert_eq!(without_our_lines_in_bytes(&on), user);
        assert_eq!(
            add(b"alias ll='ls -l'"),
            b"alias ll='ls -l'\nL # slicecache setup\n"
        );
        assert_eq!(add(b""), b"L # slicecache setup\n");
        let old = b"a\nOLD # slicecache setup\nb\n";
        assert_eq!(add(old), b"a\nb\nL # slicecache setup\n");
        // A profile that is not UTF-8 keeps its bytes.
        let latin = b"# caf\xe9\n";
        assert_eq!(add(latin), b"# caf\xe9\nL # slicecache setup\n");
        assert_eq!(without_our_lines_in_bytes(&add(latin)), latin);
    }

    #[test]
    fn the_source_line_is_guarded() {
        assert_eq!(
            source_line("/h/.local/share/slicecache/env.sh").unwrap(),
            "if [ -f '/h/.local/share/slicecache/env.sh' ]; then \
             . '/h/.local/share/slicecache/env.sh'; fi"
        );
    }

    #[test]
    fn the_source_line_of_a_missing_file_exits_0() {
        // A script that sources the profile under `set -e` must not stop there. The line is
        // the last one of the profile, so it gives the status of `. profile`, as of `eval`.
        let line = source_line("/nowhere/slicecache/env.sh").unwrap();
        let script = "set -e; eval \"$1\"; printf ok";
        let mut sh = Command::new("sh");
        let out = sh.args(["-c", script, "sh", &line]).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"ok");
    }
}
