//! The ccache group of the environment file that `slicecache setup --ccache` writes: ccache
//! 4.13 or later then uses the store through the helper `ccache-storage-slicecache`, with its
//! own compression off and no local copy.
//!
//! The functions are pure: they read no environment and touch no file.

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    #[test]
    fn the_version_comes_from_the_first_line() {
        assert_eq!(
            version("ccache version 4.14.3\nFeatures: x\n"),
            Some((4, 14, 3))
        );
        assert_eq!(version("ccache version 4.13\n"), Some((4, 13, 0)));
        for text in [
            "",
            "ccache 4.14\n",
            "version 4.14.3",
            "ccache version x.y\n",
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
