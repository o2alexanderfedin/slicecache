//! The program `ccache-storage-slicecache`: the storage helper that ccache starts for the URL
//! `slicecache://local helper=<this program> @config=<file> @store=<folder>`.
//!
//! It never opens the store. It forwards each request to the process that owns the store (the
//! sccache server or `slicecache daemon`) on the CRSH socket of that store.

mod owner;
mod start;

use crate::config;
use futures_util::future::BoxFuture;
use owner::{OwnerBackend, Starter};
use rustix::fs::Mode;
use slicecache_core::SystemClock;
use slicecache_crsh::{Server, StopMode};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

/// The largest value, as the default of the config file.
const MAX_VALUE: u64 = 1 << 30;

/// The program `ccache-storage-slicecache`.
pub fn main() -> ExitCode {
    let Some(endpoint) = std::env::var_os("CRSH_IPC_ENDPOINT") else {
        eprintln!(
            "ccache-storage-slicecache: ccache starts this program; CRSH_IPC_ENDPOINT is not set"
        );
        return ExitCode::from(2);
    };
    let endpoint = PathBuf::from(endpoint);
    // Bind first, before all else: ccache waits for the socket (10 s when it never comes).
    // No other user may connect.
    rustix::process::umask(Mode::from_raw_mode(0o077));
    remove_stale(&endpoint);
    let listener = match UnixListener::bind(&endpoint) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("ccache-storage-slicecache: {}: {e}", endpoint.display());
            return ExitCode::from(1);
        }
    };
    let attributes = attributes(std::env::vars_os());
    let store = attributes.get("store").map(PathBuf::from);
    let owner = store.map(|store| config::crsh_socket(&store));
    let owner =
        owner.ok_or("the URL has no @store; run `slicecache setup --ccache` again".to_owned());
    let config = attributes
        .get("config")
        .map(PathBuf::from)
        .unwrap_or_default();
    let backend = OwnerBackend::new(
        owner,
        config,
        MAX_VALUE,
        Arc::new(SystemClock::default()),
        Arc::new(NoStart),
        Arc::new(|_: &str| ()),
    );
    let served = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .and_then(|runtime| {
            runtime.block_on(async {
                listener.set_nonblocking(true)?;
                let listener = tokio::net::UnixListener::from_std(listener)?;
                let server = Server::new(Arc::new(backend), MAX_VALUE, StopMode::EndServing);
                server
                    .serve(listener, Box::pin(std::future::pending()))
                    .await
            })
        });
    let _ = std::fs::remove_file(&endpoint);
    match served {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ccache-storage-slicecache: {e}");
            ExitCode::from(1)
        }
    }
}

/// The attributes of the URL (`@name=value`), from the variables that ccache sets. ccache
/// gives the names without `@`, and the values percent-decoded.
fn attributes(vars: impl Iterator<Item = (OsString, OsString)>) -> HashMap<String, OsString> {
    let vars: HashMap<OsString, OsString> = vars.collect();
    let get = |name: String| vars.get(&OsString::from(name)).cloned();
    let count = get("CRSH_NUM_ATTR".to_owned()).and_then(|n| n.to_str()?.parse::<usize>().ok());
    (0..count.unwrap_or(0))
        .filter_map(|i| {
            let name = get(format!("CRSH_ATTR_KEY_{i}"))?.into_string().ok()?;
            Some((name, get(format!("CRSH_ATTR_VALUE_{i}"))?))
        })
        .collect()
}

/// Remove the socket file of a helper that died. Any other file stays, and the bind fails.
fn remove_stale(path: &Path) {
    let is_socket = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket());
    let refused =
        || UnixStream::connect(path).is_err_and(|e| e.kind() == ErrorKind::ConnectionRefused);
    if is_socket && refused() {
        let _ = std::fs::remove_file(path);
    }
}

/// No start yet.
struct NoStart;

impl Starter for NoStart {
    fn start(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(std::future::ready(Err("no store owner runs".to_owned())))
    }
}
