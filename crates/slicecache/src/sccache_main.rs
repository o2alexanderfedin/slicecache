//! The program `sccache`: all of sccache, with slicecache as the storage of its server.
//!
//! The server also listens on the socket of slicecache, so `slicecache stats`, `put` and `get`
//! work while it runs.
//!
//! No fault here may stop a build, and the program never talks to the server of another sccache.

use crate::compiler_version::ProbedCompilers;
use crate::config;
use crate::cpp_paths::{CppPaths, FileRoots, RealFs};
use crate::daemon;
use crate::http::{HttpFrontend, PrivateSocket};
use crate::keep_alive::{KeepAlive, Pulse};
use crate::late_cache::{Counted, EarlyMisses, LateCache, Records};
use anyhow::Result;
use rustix::process::Pid;
use sccache::cache::Storage;
use sccache::config::Config as Settings;
use sccache::server::Activity;
use sccache::{FileDigests, MAX_FILE_DIGESTS, MAX_SEARCH_LISTS, SearchListMemo, SystemFileClock};
use slicecache_api::{Cache, Frontend, PeerCounters, Timings};
use slicecache_core::SystemClock;
use slicecache_crsh::CacheBackend;
use slicecache_sccache::{DirectCounters, DirectMemos, DirectMode, SccacheStorage};
use slicecache_store_slicefs::{StoreFolder, private_dir};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

/// Settings of sccache that are on here, unless the user gives them another value.
const SWITCHED_ON: [&str; 2] = [
    "SCCACHE_IGNORE_SERVER_IO_ERROR", // compile when there is no server
    "SCCACHE_CACHE_LINKED",           // cache test programs and other programs
];

/// The socket of the server that a run of this program with `--stop-server` stops. A run of
/// `--stop-server` gives it to a second run of itself: for a server of an older release, and
/// for the server of the store, so that the first run can wait for its end.
const OLD_SERVER: &str = "SLICECACHE_OLD_SERVER_SOCKET";

/// The longest time that `--stop-server` waits for the end of the server. The wait ends when
/// the server process ends, so this limit is only for a server that hangs. An end of 5 min 35 s
/// was seen on a loaded machine.
const END_LIMIT: Duration = Duration::from_secs(1800);

pub fn sccache_main() {
    // Before the environment changes: a basedir of the user switches the C/C++ rule off, and
    // sccache removes PWD from the environment of a compile.
    let user_basedirs = std::env::var_os("SCCACHE_BASEDIRS").is_some();
    // The answers of the compiler probes, one file per compiler.
    let answers = config::state_folder().ok().map(|f| f.join("compilers"));
    let compilers = Box::new(ProbedCompilers::new(answers));
    // A config file that cannot be read gives no roots and no sharing: the build goes on.
    let config = config::from_environment().ok();
    let roots = config.as_ref().map(|config| FileRoots {
        project_root: config.project_root.clone(),
        extra_roots: config.extra_roots.clone(),
    });
    let hook = CppPaths::new(RealFs, compilers, user_basedirs, std::env::var_os("PWD"))
        .with_file_roots(roots.unwrap_or_default());
    let old_server = std::env::var_os(OLD_SERVER).map(PathBuf::from);
    if old_server.is_none() && std::env::args_os().skip(1).eq(["--stop-server"]) {
        stop_old_server();
        stop_and_wait_for_the_end();
    }
    let socket = usable(old_server.unwrap_or_else(server_socket));
    let shares = config.is_some_and(|config| config.network.is_some());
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
        Box::new(|settings, runtime, activity| Ok(storage(settings, runtime, activity))),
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

/// Each store has its own server. The socket is not in the store folder, because that can be
/// unusable, and its path can be too long for a socket.
fn server_socket() -> PathBuf {
    match config::from_environment() {
        Ok(config) => config::sccache_socket(&config.store),
        // A server that has no cache and can say why.
        Err(e) => {
            let stem = config::socket_stem(format!("{e:#}").as_bytes());
            config::sockets_folder().join(format!("{stem}.sock"))
        }
    }
}

/// A socket path on which nobody can listen or connect: a connect fails at once with an error
/// after which sccache starts no server, and compiles without the cache.
const NO_SOCKET: &str = "/dev/null/slicecache.sock";

/// `socket`, when this user owns its folder and other users cannot open it. Else another user
/// could listen there and send back wrong objects, so the compile runs without the cache and
/// says why, and a server does not listen.
fn usable(socket: PathBuf) -> PathBuf {
    let Some(folder) = socket.parent() else {
        return socket;
    };
    match own_private_dir(folder) {
        Ok(()) => socket,
        Err(why) => {
            eprintln!("slicecache: sccache compiles without the cache: {why}");
            PathBuf::from(NO_SOCKET)
        }
    }
}

/// Make `folder` if it is not there, then refuse it when it is not a folder that this user
/// owns (a symbolic link is refused too), or when other users can open it.
fn own_private_dir(folder: &Path) -> Result<(), String> {
    let made = private_dir(folder);
    let meta = std::fs::symlink_metadata(folder)
        .map_err(|e| format!("the folder {}: {e}", folder.display()))?;
    if !config::own_real_folder(&meta) {
        return Err(format!(
            "the socket folder {} is not a folder of this user; that user or root must remove it",
            folder.display()
        ));
    }
    made.map_err(|e| e.to_string())
}

/// Up to 0.4.0 the socket had another name. A server of such a release still keeps the lock of
/// the store after an update, and then the new server has no cache. `slicecache setup` stops
/// the server with the new program, so this stops the old one too. Best effort.
fn stop_old_server() {
    let Ok(config) = config::from_environment() else {
        return;
    };
    let old = config::old_sccache_socket(&config.store);
    let runs = std::os::unix::net::UnixStream::connect(&old).is_ok();
    if !runs || old == config::sccache_socket(&config.store) {
        return;
    }
    if let Ok(program) = std::env::current_exe() {
        let _ = std::process::Command::new(program)
            .arg("--stop-server")
            .env(OLD_SERVER, &old)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// Stop the server of the store, and return only when it has ended or has given back the store,
/// at most [`END_LIMIT`]. At its end the server syncs the lazy puts that wait, and it keeps the
/// lock of the store until then. On a busy disk this took minutes, and a server that a build
/// started in that time had no store: all compiles of the build were misses, and none was
/// stored. A second run of this program sends the stop, so sccache gives its output and its
/// exit code as before. The wait comes also when that run fails. Returns without a stop when no
/// server runs: then sccache says so.
fn stop_and_wait_for_the_end() {
    let Ok(config) = config::from_environment() else {
        return;
    };
    let socket = config::sccache_socket(&config.store);
    // Never connect to a socket in a folder that another user can use (see `usable`).
    let private = socket.parent().is_some_and(|f| own_private_dir(f).is_ok());
    let Some(pid) = private.then(|| listener(&socket)).flatten() else {
        return;
    };
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let stop = std::process::Command::new(program)
        .arg("--stop-server")
        .env(OLD_SERVER, &socket)
        .status();
    let Ok(status) = stop else {
        return;
    };
    // Also after a failed run: the server can have the stop and go on to its end when its
    // reply cannot be read, for example the reply of a server of another release.
    wait_for_the_end(pid, &config.store);
    std::process::exit(status.code().unwrap_or(1));
}

/// The process that listens on `socket`. The kernel gives the peer of a connection.
fn listener(socket: &Path) -> Option<Pid> {
    // One thread: the caller has only one thread yet.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .ok()?;
    let pid = runtime.block_on(async {
        let stream = tokio::net::UnixStream::connect(socket).await.ok()?;
        stream.peer_cred().ok()?.pid()
    })?;
    Pid::from_raw(pid)
}

/// Wait until the process `pid` has ended or no process has the store, at most [`END_LIMIT`].
/// A server that never had the store ends soon, also when another daemon has the store.
fn wait_for_the_end(pid: Pid, store: &Path) {
    let start = Instant::now();
    let mut told = false;
    while rustix::process::test_kill_process(pid).is_ok() && StoreFolder::in_use(store) {
        let waited = start.elapsed();
        if waited >= END_LIMIT {
            eprintln!(
                "slicecache: the server did not end in {} s; the next server opens the store \
                 when it is free",
                END_LIMIT.as_secs()
            );
            return;
        }
        if !told && waited >= Duration::from_secs(1) {
            eprintln!(
                "slicecache: the server writes its last puts to the store; waiting for its end"
            );
            told = true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn storage(settings: &Settings, runtime: &Handle, activity: Activity) -> Arc<dyn Storage> {
    let _inside = runtime.enter();
    daemon::raise_open_files();
    let config = config::from_environment().ok(); // it opens only with right settings
    // One writer and one clock for the records of the late cache and of the engine: a get
    // before the open has a record too, and all records have the same zero.
    let clock = Arc::new(SystemClock::default());
    let timings = config.as_ref().and_then(|config| config.timings.as_deref());
    let timings = timings.and_then(daemon::timings);
    let records = timings.clone().map(|timings| Records {
        timings,
        clock: clock.clone(),
    });
    // The requests of ccache and of `slicecache` keep the server alive, as compiles do.
    let pulse: Pulse = Arc::new(move || activity.report());
    // Off when the settings cannot be read: then the cache does not open either.
    let on = config.as_ref().is_some_and(|config| config.direct_mode);
    // Verify mode checks direct hits, so it does nothing without direct mode.
    let direct = DirectMode {
        on,
        verify: on && config.as_ref().is_some_and(|config| config.verify_direct),
    };
    let counters = DirectCounters::default();
    // One handle of the peer counts for the server: the engine adds to it.
    let peer_counters = PeerCounters::default();
    // One memo of file digests for the server, only in memory. Its clock is the wall clock
    // (`SystemFileClock`), because it is compared with the mtime and ctime of files, which are
    // wall times. The slicecache `Clock` is a time since the server started (an `Instant`, which
    // may not advance while the machine sleeps), so it cannot be compared with file times.
    let file_digests = Arc::new(FileDigests::new(
        MAX_FILE_DIGESTS,
        Arc::new(SystemFileClock),
    ));
    // One memo of the compilers' `-E -v` runs (their built-in include folders) for the server,
    // only in memory and bounded.
    let search_lists = Arc::new(SearchListMemo::new(MAX_SEARCH_LISTS));
    let (counted, peers_counted) = (counters.clone(), peer_counters.clone());
    let opens = move |early: &EarlyMisses| {
        let (clock, timings, counted) = (clock.clone(), timings.clone(), counted.clone());
        open(
            early,
            &pulse,
            clock,
            timings,
            counted,
            peers_counted.clone(),
        )
    };
    let cache = Arc::new(LateCache::start(opens, records));
    let state = cache.clone();
    let store = config.map(|config| config.store.display().to_string());
    let store = store.unwrap_or_default();
    let location = move || match state.fault() {
        None => format!("slicecache: {store}"),
        Some(why) => format!("slicecache: none, because {why}"),
    };
    Arc::new(SccacheStorage::new(
        cache,
        Box::new(location),
        settings.basedirs.clone(),
        settings.fallback_cache.rw_mode.into(),
        direct,
        counters,
        DirectMemos {
            file_digests,
            search_lists,
        },
        peer_counters,
    ))
}

fn open(
    early_misses: &EarlyMisses,
    pulse: &Pulse,
    clock: Arc<SystemClock>,
    timings: Option<Arc<dyn Timings>>,
    direct: DirectCounters,
    peer_counters: PeerCounters,
) -> Result<Counted> {
    let config = config::from_environment()?;
    let folder = StoreFolder::open(&config.store)?;
    let engine = daemon::engine(&folder, &config, clock, timings, peer_counters)?;
    // `slicecache stats` asks this cache, so the direct counts of the storage go into it.
    let counted = early_misses.add_to(engine, direct);
    let engine = counted.cache();
    // Storage calls can run until the process ends, so only its end may give the lock back.
    std::mem::forget(folder);
    // Before the socket of `slicecache stats`: when that answers, ccache helpers find this one.
    serve_crsh(engine.clone(), &config, pulse.clone());
    match HttpFrontend::bind(&config.socket) {
        Ok(frontend) => {
            let cache: Arc<dyn Cache> = Arc::new(KeepAlive::new(engine.clone(), pulse.clone()));
            tokio::spawn(async move {
                let never = Box::pin(std::future::pending());
                if let Err(e) = frontend.serve(cache, never).await {
                    tracing::warn!("the socket of slicecache does not work any more: {e}");
                }
            });
        }
        Err(e) => tracing::warn!("`slicecache stats` does not work with this server: {e}"),
    }
    Ok(counted)
}

/// Serve the frames of ccache storage helpers on the CRSH socket of the store. A fault leaves
/// the server without it: ccache then gets errors, and compiles.
fn serve_crsh(cache: Arc<dyn Cache>, config: &config::Config, pulse: Pulse) {
    let socket = match PrivateSocket::bind(&config::crsh_socket(&config.store)) {
        Ok(socket) => socket,
        Err(e) => return tracing::warn!("ccache cannot use this server: {e}"),
    };
    let served = daemon::serve_crsh(
        socket,
        Arc::new(KeepAlive::new(CacheBackend::new(cache), pulse)),
        config.max_entry_bytes,
        Box::pin(std::future::pending()),
    );
    tokio::spawn(async move {
        if let Err(e) = served.await {
            tracing::warn!("the ccache socket does not work any more: {e}");
        }
    });
}
