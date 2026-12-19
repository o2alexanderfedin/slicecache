//! The program `sccache`: all of sccache, with slicecache as the storage of its server.
//!
//! The server also listens on the socket of slicecache, so `slicecache stats`, `put` and `get`
//! work while it runs. No fault here may stop a build: without its store the server runs with
//! [`NoCache`], and sccache compiles.

use crate::config::{self, Config};
use crate::daemon;
use crate::http::HttpFrontend;
use anyhow::Result;
use sccache::cache::Storage;
use slicecache_api::{Cache, Error, Frontend};
use slicecache_core::SystemClock;
use slicecache_sccache::{NoCache, SccacheStorage};
use slicecache_store_slicefs::{StoreFolder, private_dir};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

/// An old server that ends keeps the store for up to 10 s while its last requests run. The client
/// that starts a server waits for 10 s, so this must be shorter.
const STORE_WAIT: Duration = Duration::from_secs(5);

const ADDRESS: [&str; 2] = ["SCCACHE_SERVER_UDS", "SCCACHE_SERVER_PORT"];

pub fn sccache_main() {
    use_own_socket();
    sccache::main_with_storage(Box::new(|settings, runtime| {
        Ok(storage(runtime, settings.basedirs.clone()))
    }))
}

/// Use a socket in the store folder, unless the user chose an address. The default port of
/// sccache can belong to a server of another sccache, which would use its own cache.
fn use_own_socket() {
    if ADDRESS.iter().any(|name| std::env::var_os(name).is_some()) {
        return;
    }
    // The server reports a wrong setting. A folder that cannot be made cannot have a socket.
    let Ok(config) = config::from_environment() else {
        return;
    };
    if private_dir(&config.store).is_ok() {
        let socket = StoreFolder::sccache_socket(&config.store);
        // SAFETY: the program has only this thread yet.
        unsafe { std::env::set_var(ADDRESS[0], socket) };
    }
}

fn storage(runtime: &Handle, basedirs: Vec<Vec<u8>>) -> Arc<dyn Storage> {
    let (cache, location) = match start(runtime) {
        Ok((cache, config)) => (cache, config.store.display().to_string()),
        Err(e) => {
            tracing::error!("slicecache did not start, so nothing is cached: {e:#}");
            (Arc::new(NoCache) as _, format!("none, because {e:#}"))
        }
    };
    let location = format!("slicecache: {location}");
    Arc::new(SccacheStorage::new(cache, location, basedirs))
}

fn start(runtime: &Handle) -> Result<(Arc<dyn Cache>, Config)> {
    let _inside = runtime.enter();
    let config = config::from_environment()?;
    daemon::raise_open_files();
    HttpFrontend::check_path(&config.socket)?;
    let folder = open_when_free(&config.store)?;
    let engine = daemon::engine(&folder, &config, Arc::new(SystemClock::default()))?;
    // Storage calls can run until the process ends, so only its end may give the lock back.
    std::mem::forget(folder);
    match HttpFrontend::bind(&config.socket) {
        Ok(frontend) => {
            let cache = engine.clone();
            runtime.spawn(async move {
                if let Err(e) = frontend
                    .serve(cache, Box::pin(std::future::pending()))
                    .await
                {
                    tracing::warn!("the socket of slicecache does not work any more: {e}");
                }
            });
        }
        Err(e) => tracing::warn!("`slicecache stats` does not work with this server: {e}"),
    }
    Ok((engine, config))
}

/// Open the store folder. A server without the store has no cache until it ends, so this waits
/// a short time for another process that has the store.
fn open_when_free(path: &Path) -> slicecache_api::Result<StoreFolder> {
    let start = Instant::now();
    loop {
        match StoreFolder::open(path) {
            Err(Error::Unavailable(_)) if start.elapsed() < STORE_WAIT => {
                std::thread::sleep(Duration::from_millis(50));
            }
            opened => return opened,
        }
    }
}
