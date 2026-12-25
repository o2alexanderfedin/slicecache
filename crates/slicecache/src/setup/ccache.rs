//! The ccache group of the environment file that `slicecache setup --ccache` writes: ccache
//! 4.13 or later then uses the store through the helper `ccache-storage-slicecache`, with its
//! own compression off and no local copy.
//!
//! The functions are pure: they read no environment and touch no file.

use super::launcher::{one_line, quote};
use anyhow::Result;

/// The variables of the group. The conflict check of setup does not warn about them.
pub const VARIABLES: [&str; 3] = [
    "CCACHE_REMOTE_STORAGE",
    "CCACHE_REMOTE_ONLY",
    "CCACHE_NOCOMPRESS",
];

/// The first line of the group.
pub const GROUP: &str = "# slicecache: ccache storage helper";

/// The program that ccache starts. It lies next to `sccache`.
pub const HELPER: &str = "ccache-storage-slicecache";

/// The first ccache with storage helpers.
pub const MIN_VERSION: (u32, u32, u32) = (4, 13, 0);

/// The version in the first line of `ccache --version`: `ccache version X.Y[.Z]`. Each part is
/// its leading digits, so `4.13-dev` is 4.13.0 and `4.14.0~rc1` is 4.14.0.
pub fn version(text: &str) -> Option<(u32, u32, u32)> {
    let first = text.lines().next()?;
    let mut parts = first.strip_prefix("ccache version ")?.trim().split('.');
    let mut part = || {
        let part = parts.next()?;
        let end = part
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(part.len());
        part[..end].parse::<u32>().ok()
    };
    let (major, minor) = (part()?, part()?);
    Some((major, minor, part().unwrap_or(0)))
}

pub fn new_enough(version: (u32, u32, u32)) -> bool {
    version >= MIN_VERSION
}

/// Each byte that is not a letter, a digit, `-`, `.`, `_`, `~` or `/` as `%XX`. ccache splits
/// its URL at spaces, and decodes the values.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(char::from(byte));
            }
            _ => out += &format!("%{byte:02X}"),
        }
    }
    out
}

/// The URL for ccache: the helper by its absolute path, so that `PATH` does not matter, and
/// the config file and the store, so that each store has its own helper.
pub fn remote_storage(helper: &str, config: &str, store: &str) -> String {
    format!(
        "slicecache://local helper={} @config={} @store={}",
        percent_encode(helper),
        percent_encode(config),
        percent_encode(store)
    )
}

/// The group: all three variables, only when the helper is there. ccache fails a build when
/// the helper of its URL is missing, and `CCACHE_REMOTE_ONLY` with no URL caches nothing.
pub fn group(helper: &str, url: &str) -> Result<String> {
    one_line(helper)?;
    one_line(url)?;
    Ok(format!(
        "{GROUP}\nif [ -x {} ]; then\n  export {}={}\n  export {}=1\n  export {}=1\nfi\n",
        quote(helper),
        VARIABLES[0],
        quote(url),
        VARIABLES[1],
        VARIABLES[2]
    ))
}

/// The URL of the group in an env text.
pub fn url_in(text: &str) -> Option<String> {
    let prefix = format!("export {}=", VARIABLES[0]);
    let mut in_group = false;
    for line in text.lines() {
        if line.starts_with("# slicecache: ") {
            in_group = line == GROUP;
        } else if in_group && let Some(value) = line.trim_start().strip_prefix(&prefix) {
            let value = value.strip_prefix('\'')?.strip_suffix('\'')?;
            return Some(value.replace("'\\''", "'"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Command;

    #[test]
    fn the_version_comes_from_the_first_line() {
        assert_eq!(
            version("ccache version 4.14.3\nFeatures: x\n"),
            Some((4, 14, 3))
        );
        assert_eq!(version("ccache version 4.13\n"), Some((4, 13, 0)));
        assert_eq!(version("ccache version 4.13-dev\n"), Some((4, 13, 0)));
        assert_eq!(version("ccache version 4.14.0~rc1\n"), Some((4, 14, 0)));
        assert_eq!(version("ccache version 4.15.1+git\n"), Some((4, 15, 1)));
        for text in [
            "",
            "ccache 4.14\n",
            "version 4.14.3",
            "ccache version x.y\n",
            "ccache version 4\n",
            "ccache version 4.x\n",
        ] {
            assert_eq!(version(text), None, "{text}");
        }
        assert!(new_enough((4, 13, 0)));
        assert!(new_enough((4, 14, 3)));
        assert!(new_enough((5, 0, 0)));
        assert!(!new_enough((4, 12, 9)));
        assert!(!new_enough((3, 99, 0)));
    }

    #[test]
    fn paths_are_percent_encoded() {
        assert_eq!(percent_encode("/h/a b/it's|%x"), "/h/a%20b/it%27s%7C%25x");
        assert_eq!(percent_encode("/A-z.0_9~/é"), "/A-z.0_9~/%C3%A9");
    }

    #[test]
    fn the_url_has_the_helper_form_and_no_idle_timeout() {
        let url = remote_storage("/h/a b/helper", "/h/c.toml", "/h/s");
        assert_eq!(
            url,
            "slicecache://local helper=/h/a%20b/helper @config=/h/c.toml @store=/h/s"
        );
        assert!(!url.contains("idle-timeout"));
    }

    /// Source the group with `sh` and print the three variables.
    fn sourced(group: &str) -> String {
        let script = format!(
            "{group}printf '%s|%s|%s' \"${{CCACHE_REMOTE_STORAGE-unset}}\" \
             \"${{CCACHE_REMOTE_ONLY-unset}}\" \"${{CCACHE_NOCOMPRESS-unset}}\""
        );
        let out = Command::new("sh").arg("-c").arg(script).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    #[test]
    fn the_group_sets_all_three_only_when_the_helper_is_there() {
        let folder = tempfile::tempdir().unwrap();
        let helper = folder
            .path()
            .join("it's a $(x) dir/ccache-storage-slicecache");
        let helper = helper.to_str().unwrap();
        let url = remote_storage(helper, "/h/config.toml", "/h/store");
        let text = group(helper, &url).unwrap();
        assert!(text.starts_with(GROUP), "{text}");
        assert_eq!(
            sourced(&text),
            "unset|unset|unset",
            "no helper: nothing is set"
        );
        std::fs::create_dir_all(Path::new(helper).parent().unwrap()).unwrap();
        std::fs::write(helper, "").unwrap();
        std::fs::set_permissions(helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(sourced(&text), format!("{url}|1|1"));
        assert_eq!(url_in(&text), Some(url));
    }

    #[test]
    fn a_text_with_no_group_has_no_url() {
        assert_eq!(url_in(""), None);
        assert_eq!(
            url_in("# slicecache: C/C++ compiler launcher for CMake\n"),
            None
        );
    }

    #[test]
    fn a_path_with_a_line_break_is_refused() {
        assert!(group("/a\nb/helper", "slicecache://local").is_err());
        assert!(group("/a/helper", "slicecache://local\n").is_err());
    }
}
