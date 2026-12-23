//! The program `sccache`: all of sccache, with slicecache as the storage of its server.
//!
//! The server also listens on the socket of slicecache, so `slicecache stats`, `put` and `get`
//! work while it runs.
//!
//! No fault here may stop a build, and the program never talks to the server of another sccache.

use crate::config;
use crate::cpp_paths::{CppPaths, RealFs, SwapOption};
use crate::daemon;
use crate::http::HttpFrontend;
use crate::late_cache::LateCache;
use anyhow::Result;
use sccache::cache::Storage;
use sccache::config::Config as Settings;
use slicecache_api::{Cache, Frontend};
use slicecache_core::SystemClock;
use slicecache_crsh::{CacheBackend, Server, StopMode};
use slicecache_sccache::SccacheStorage;
use slicecache_store_slicefs::{StoreFolder, private_dir};
use std::fs::Permissions;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::runtime::Handle;

/// Settings of sccache that are on here, unless the user gives them another value.
const SWITCHED_ON: [&str; 2] = [
    "SCCACHE_IGNORE_SERVER_IO_ERROR", // compile when there is no server
    "SCCACHE_CACHE_LINKED",           // cache test programs and other programs
];

pub fn sccache_main() {
    // Before the environment changes: a basedir of the user switches the C/C++ rule off, and
    // sccache removes PWD from the environment of a compile.
    let user_basedirs = std::env::var_os("SCCACHE_BASEDIRS").is_some();
    let socket = server_socket();
    let hook = CppPaths::new(
        RealFs,
        user_basedirs,
        std::env::var_os("PWD"),
        path_swap(&socket),
    );
    // When this fails, sccache says that it cannot use the socket, and compiles.
    let _ = socket.parent().map(private_dir);
    let shares = config::from_environment().is_ok_and(|config| config.network.is_some());
    // SAFETY: the program has only this thread yet.
    unsafe {
        // Always, because an address that the user set belongs to another sccache. So does the
        // default port.
        std::env::set_var("SCCACHE_SERVER_UDS", socket);
        for name in SWITCHED_ON {
            if std::env::var_os(name).is_none() {
                std::env::set_var(name, "1");
            }
        }
        share_between_folders();
        // The server stays also when no build runs here, because other machines need its data.
        if shares && std::env::var_os("SCCACHE_IDLE_TIMEOUT").is_none() {
            std::env::set_var("SCCACHE_IDLE_TIMEOUT", "0");
        }
    }
    sccache::main_with_hooks(
        Box::new(|settings, runtime| Ok(storage(settings, runtime))),
        Box::new(hook),
    )
}

/// A project in another folder is the same as on another machine: the folder of the compile is
/// a basedir of sccache, so it leaves the key. A variable that the crate reads (`env!`) stays in
/// the key as it is: its code then holds the value, for example the program of
/// `CARGO_BIN_EXE_<name>` that a test runs, or a folder inside a longer value. A value that is
/// the same in each folder costs no hit. `OUT_DIR` is left to sccache, which strips it: crates
/// use it to `include!` a file, and the key has the hash of that file. A crate whose outputs keep
/// the `OUT_DIR` gets a key per folder in our sccache. Values that the user set
/// win.
///
/// # Safety
/// Only while the program has one thread.
unsafe fn share_between_folders() {
    const BASEDIRS: &str = "SCCACHE_BASEDIRS";
    const VERBATIM: &str = "SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS";
    let Ok(cwd) = std::env::current_dir() else {
        return;
    };
    if std::env::var_os(BASEDIRS).is_none() {
        // SAFETY: the caller has only this thread.
        unsafe { std::env::set_var(BASEDIRS, cwd) };
    }
    if std::env::var_os(VERBATIM).is_none() {
        let names = std::env::vars_os()
            .filter_map(|(name, _)| name.into_string().ok())
            .filter(|name| !name.contains(',') && name != "OUT_DIR")
            .collect::<Vec<_>>();
        // SAFETY: the caller has only this thread.
        unsafe { std::env::set_var(VERBATIM, names.join(",")) };
    }
}

/// Option P of C/C++ compiles, from the settings. The check links of the fork go into a folder
/// beside the server socket: short, and only for this user. This program runs one compile, so
/// its process id and the time name the link of this compile.
fn path_swap(socket: &Path) -> SwapOption {
    let macros = config::from_environment().map_or_else(|_| Vec::new(), |c| c.cpp_path_swap);
    let link_dir = socket.parent().map(|p| p.join("swap")).unwrap_or_default();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    SwapOption {
        macros,
        link_dir,
        id: u64::from(std::process::id()) << 32 | u64::from(nanos),
    }
}

/// Each store has its own server. The socket is not in the store folder, because that can be
/// unusable, and its path can be too long for a socket.
fn server_socket() -> PathBuf {
    let hash = match config::from_environment() {
        Ok(config) => config::store_hash(&config.store),
        // A server that has no cache and can say why.
        Err(e) => {
            let mut hasher = DefaultHasher::new();
            format!("{e:#}").hash(&mut hasher);
            hasher.finish()
        }
    };
    config::sockets_folder().join(format!("{hash:016x}.sock"))
}

fn storage(settings: &Settings, runtime: &Handle) -> Arc<dyn Storage> {
    let _inside = runtime.enter();
    daemon::raise_open_files();
    let cache = Arc::new(LateCache::start(open));
    let state = cache.clone();
    let store = config::from_environment().map(|config| config.store.display().to_string());
    let store = store.unwrap_or_default(); // it opens only with right settings
    let location = move || match state.fault() {
        None => format!("slicecache: {store}"),
        Some(why) => format!("slicecache: none, because {why}"),
    };
    Arc::new(SccacheStorage::new(
        cache,
        Box::new(location),
        settings.basedirs.clone(),
        settings.fallback_cache.rw_mode.into(),
    ))
}

fn open() -> Result<Arc<dyn Cache>> {
    let config = config::from_environment()?;
    let folder = StoreFolder::open(&config.store)?;
    let engine = daemon::engine(&folder, &config, Arc::new(SystemClock::default()))?;
    // Storage calls can run until the process ends, so only its end may give the lock back.
    std::mem::forget(folder);
    // Before the socket of `slicecache stats`: when that answers, ccache helpers find this one.
    serve_crsh(engine.clone(), &config);
    match HttpFrontend::bind(&config.socket) {
        Ok(frontend) => {
            let cache = engine.clone();
            tokio::spawn(async move {
                let never = Box::pin(std::future::pending());
                if let Err(e) = frontend.serve(cache, never).await {
                    tracing::warn!("the socket of slicecache does not work any more: {e}");
                }
            });
        }
        Err(e) => tracing::warn!("`slicecache stats` does not work with this server: {e}"),
    }
    Ok(engine)
}

/// Serve the frames of ccache storage helpers on the CRSH socket of the store. A fault leaves
/// the server without it: ccache then gets errors, and compiles.
fn serve_crsh(cache: Arc<dyn Cache>, config: &config::Config) {
    let path = config::crsh_socket(&config.store);
    // This process owns the store, so a socket file there is from a dead owner.
    let _ = std::fs::remove_file(&path);
    let listener = std::os::unix::net::UnixListener::bind(&path).and_then(|listener| {
        std::fs::set_permissions(&path, Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        tokio::net::UnixListener::from_std(listener)
    });
    let listener = match listener {
        Ok(listener) => listener,
        Err(e) => return tracing::warn!("ccache cannot use this server: {e}"),
    };
    let backend = Arc::new(CacheBackend::new(cache));
    let server = Server::new(backend, config.max_entry_bytes, StopMode::CloseConnection);
    tokio::spawn(async move {
        if let Err(e) = server
            .serve(listener, Box::pin(std::future::pending()))
            .await
        {
            tracing::warn!("the ccache socket does not work any more: {e}");
        }
    });
}
