//! The start of the store owner: the `sccache` next to the helper, with `--start-server` and a
//! clean environment.

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        list.iter().map(|(n, v)| (n.into(), v.into())).collect()
    }

    #[test]
    fn the_start_env_keeps_the_rest_and_sets_the_store_and_config() {
        let input = pairs(&[
            ("PATH", "/bin"),
            ("HOME", "/h"),
            ("TMPDIR", "/t"),
            ("SLICECACHE_SOCKET", "/other.sock"),
            ("SLICECACHE_GROUP_KEY", "secret"),
            ("SLICECACHE_STORE", "/other/store"),
            ("SCCACHE_DIR", "/s"),
            ("SCCACHE_SERVER_UDS", "/other.uds"),
            ("SCCACHE_IDLE_TIMEOUT", "600"),
            ("CRSH_IPC_ENDPOINT", "/e"),
            ("CCACHE_DIR", "/c"),
        ]);
        let (config, store) = (Path::new("/h/config.toml"), Path::new("/h/store"));
        let mut env = start_env(input.clone(), config, true, store);
        env.sort();
        let mut wanted = pairs(&[
            ("PATH", "/bin"),
            ("HOME", "/h"),
            ("TMPDIR", "/t"),
            ("CCACHE_DIR", "/c"),
            ("SLICECACHE_STORE", "/h/store"),
            ("SLICECACHE_CONFIG", "/h/config.toml"),
            ("SCCACHE_IDLE_TIMEOUT", "0"),
        ]);
        wanted.sort();
        assert_eq!(env, wanted);
        let env = start_env(input, config, false, store);
        assert!(!env.iter().any(|(name, _)| name == "SLICECACHE_CONFIG"), "{env:?}");
    }

    #[tokio::test]
    async fn a_missing_program_is_an_error_at_once() {
        let starter = SccacheStarter::new(PathBuf::from("/no/such/sccache"), Vec::new());
        let text = starter.start().await.unwrap_err();
        assert!(text.contains("cannot run"), "{text}");
    }

    #[tokio::test]
    async fn a_program_that_fails_is_an_error_with_its_status() {
        let env = pairs(&[("PATH", "/usr/bin:/bin")]);
        let starter = SccacheStarter::new(PathBuf::from("/usr/bin/false"), env);
        let text = starter.start().await.unwrap_err();
        assert!(text.contains("exit"), "{text}");
        let starter = SccacheStarter::new(PathBuf::from("/usr/bin/true"), Vec::new());
        assert_eq!(starter.start().await, Ok(()));
    }
}
