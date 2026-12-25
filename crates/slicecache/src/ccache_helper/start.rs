//! The start of the store owner: the `sccache` next to the helper, with `--start-server` and a
//! clean environment.

use super::owner::Starter;
use crate::config;
use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// The variables of the ccache environment that the server does not get, except the settings
/// of [`config::SERVER_SETTINGS`]. A SCCACHE_SERVER_UDS or SLICECACHE_SOCKET of one project must
/// not point the server of all projects elsewhere.
const DROPPED: [&str; 3] = ["SLICECACHE_", "SCCACHE_", "CRSH_"];

/// The environment of the server that the helper starts: `vars` without the names of
/// [`DROPPED`] (the sharing settings stay), plus the store and the config of the URL, and no
/// idle end. The config is named only when the file exists, because the server refuses a named
/// file that is absent; with no name it reads the same default path and uses the defaults.
pub fn start_env(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
    config: &Path,
    config_exists: bool,
    store: &Path,
) -> Vec<(OsString, OsString)> {
    let kept = |name: &OsString| {
        let name = name.to_string_lossy();
        config::SERVER_SETTINGS.contains(&name.as_ref())
            || !DROPPED.iter().any(|prefix| name.starts_with(prefix))
    };
    let mut env: Vec<_> = vars.into_iter().filter(|(name, _)| kept(name)).collect();
    env.push(("SLICECACHE_STORE".into(), store.into()));
    if config_exists {
        env.push(("SLICECACHE_CONFIG".into(), config.into()));
    }
    // The helper starts the server for ccache alone; nothing else would start it again.
    env.push(("SCCACHE_IDLE_TIMEOUT".into(), "0".into()));
    env
}

/// Runs `<program> --start-server` with only the given variables.
pub struct SccacheStarter {
    program: PathBuf,
    env: Vec<(OsString, OsString)>,
}

impl SccacheStarter {
    pub fn new(program: PathBuf, env: Vec<(OsString, OsString)>) -> SccacheStarter {
        SccacheStarter { program, env }
    }

    /// The `sccache` in the folder of this program, after all links; never one from PATH.
    pub fn beside_this_program(env: Vec<(OsString, OsString)>) -> std::io::Result<SccacheStarter> {
        let exe = std::env::current_exe()?.canonicalize()?;
        Ok(SccacheStarter::new(exe.with_file_name("sccache"), env))
    }
}

impl Starter for SccacheStarter {
    fn start(&self) -> BoxFuture<'static, Result<(), String>> {
        let mut c = tokio::process::Command::new(&self.program);
        c.arg("--start-server")
            .env_clear()
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // In a task of its own: when the request that waits is dropped, the start goes on and
        // the child is waited for, so no zombie stays.
        let task = tokio::spawn(async move {
            let status = c.status().await;
            let status = status.map_err(|e| format!("cannot run sccache: {e}"))?;
            match status.success() {
                true => Ok(()),
                false => Err(format!("sccache --start-server: {status}")),
            }
        });
        task.map(|done| done.unwrap_or_else(|e| Err(e.to_string())))
            .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        list.iter().map(|(n, v)| (n.into(), v.into())).collect()
    }

    #[test]
    fn the_start_env_keeps_the_shared_settings_and_sets_the_store_and_config() {
        let input = pairs(&[
            ("PATH", "/bin"),
            ("HOME", "/h"),
            ("TMPDIR", "/t"),
            ("SLICECACHE_SOCKET", "/other.sock"),
            ("SLICECACHE_GROUP_KEY", "secret"),
            ("SLICECACHE_PEERS", "h:1"),
            ("SLICECACHE_PEER_PORT", "7"),
            ("SLICECACHE_MDNS", "false"),
            ("SLICECACHE_MAX_STORE_BYTES", "9"),
            ("SLICECACHE_MAX_ENTRY_BYTES", "5"),
            ("SLICECACHE_PROJECT_ROOT", "/p"),
            ("SLICECACHE_EXTRA_ROOTS", "/d"),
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
            ("SLICECACHE_GROUP_KEY", "secret"),
            ("SLICECACHE_PEERS", "h:1"),
            ("SLICECACHE_PEER_PORT", "7"),
            ("SLICECACHE_MDNS", "false"),
            ("SLICECACHE_MAX_STORE_BYTES", "9"),
            ("SLICECACHE_STORE", "/h/store"),
            ("SLICECACHE_CONFIG", "/h/config.toml"),
            ("SCCACHE_IDLE_TIMEOUT", "0"),
        ]);
        wanted.sort();
        assert_eq!(env, wanted);
        let env = start_env(input, config, false, store);
        assert!(
            !env.iter().any(|(name, _)| name == "SLICECACHE_CONFIG"),
            "{env:?}"
        );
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
