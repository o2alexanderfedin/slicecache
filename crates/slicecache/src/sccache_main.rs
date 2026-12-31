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
use crate::late_cache::{Busy, Counted, EarlyMisses, LateCache, Records};
use anyhow::Result;
use rustix::process::Pid;
use sccache::cache::Storage;
use sccache::config::Config as Settings;
use sccache::server::Activity;
use sccache::{FileDigests, MAX_FILE_DIGESTS, MAX_SEARCH_LISTS, SearchListMemo, SystemFileClock};
use slicecache_api::{Cache, Frontend, PeerCounters, Timings};
use slicecache_core::{PendingPuts, SystemClock};
use slicecache_crsh::CacheBackend;
use slicecache_net_libp2p::Node;
use slicecache_sccache::{DirectCounters, DirectMemos, DirectMode, SccacheStorage};
use slicecache_store_slicefs::{StoreFolder, private_dir};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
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

/// The longest time from the end of the server (its stop, or its idle end) to the end of its
/// process. In this time the server syncs the lazy puts that wait, and ends as usual. When that
/// is slower (on a busy disk it took minutes), the process ends at this time all the same, as
/// a SIGKILL would end it. The puts that are not synced then can be lost: each lost one is only
/// a miss, and the next start counts it in `lost_puts` (their records stay in the pending log).
/// A put whose batch is in a sync of the kernel at that time can still become durable, because
/// the kernel ends that sync. The store stays correct: an index entry is written only after the
/// sync of its data, so no entry points to data that is not on the disk.
const END_OF_SERVER: Duration = Duration::from_secs(2);

/// The longest time that `--stop-server` takes, from the start of the program: the stop must
/// take 5 s at most, and the start of the program and its exit take a little time too. The
/// server ends about [`END_OF_SERVER`] after its stop, but a process whose disk does not answer
/// can live longer: a thread in a sync ends only when the sync returns. When the wait gives up,
/// the next server takes the store as soon as it is free (late_cache.rs).
const END_LIMIT: Duration = Duration::from_millis(4500);

/// After this time the wait for the end of the server says that it waits.
const TELL_AFTER: Duration = Duration::from_secs(1);

/// The line of `--stop-server` while it waits. `slicecache setup` shows it too.
const WAITING: &str = "slicecache: waiting for the old cache server to end";

pub fn sccache_main() {
    let start = Instant::now(); // the time limit of `--stop-server` counts from here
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
        stop_and_wait_for_the_end(start);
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
        Err(e) => no_config_socket(&format!("{e:#}")),
    }
}

/// The variables, other than those of slicecache, that the config comes from: the folders of
/// the config file and of the store.
const CONFIG_FOLDERS: [&str; 3] = ["HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"];

/// The socket of a server whose config does not work: it has no cache and says why. It has no
/// store to name it, so its name comes from the error and from each variable that the config
/// comes from. Two environments with the same error but other settings then do not share one
/// server, and a stop in one does not end the server of the other: before, two test runs at the
/// same time did so.
fn no_config_socket(error: &str) -> PathBuf {
    let mut vars: Vec<_> = std::env::vars_os()
        .filter(|(name, _)| {
            let name = name.to_string_lossy();
            let ours = name.starts_with("SLICECACHE_") && name != OLD_SERVER;
            ours || CONFIG_FOLDERS.contains(&&*name)
        })
        .collect();
    vars.sort();
    let mut bytes = error.as_bytes().to_vec();
    for (name, value) in vars {
        bytes.push(0);
        bytes.extend(name.as_encoded_bytes());
        bytes.push(b'=');
        bytes.extend(value.as_encoded_bytes());
    }
    let stem = config::socket_stem(&bytes);
    config::sockets_folder().join(config::sccache_socket_name(&stem))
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

/// A run of this program that sends a stop to the server `pid`.
struct StopRun {
    pid: Pid,
    run: std::process::Child,
}

/// Start a run of `program` that sends a stop to the server that listens on `socket`, if one
/// does there and the socket folder is private: never connect to a socket in a folder that
/// another user can use (see `usable`). With `quiet`, the run gives no output. It does not
/// wait for the run.
fn start_stop(program: &Path, socket: &Path, quiet: bool) -> Option<StopRun> {
    let private = socket.parent().is_some_and(|f| own_private_dir(f).is_ok());
    let pid = private.then(|| listener(socket)).flatten()?;
    let mut stop = std::process::Command::new(program);
    stop.arg("--stop-server")
        .env(OLD_SERVER, socket)
        // A server that starts the stop has these: the run would start a server.
        .env_remove("SCCACHE_START_SERVER")
        .env_remove("SCCACHE_STARTUP_NOTIFY");
    if quiet {
        use std::process::Stdio;
        stop.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    }
    let run = stop.spawn().ok()?;
    Some(StopRun { pid, run })
}

/// Servers of older releases listen on other names: up to 0.4.0 the socket had another hash,
/// and up to generation 2 of the requests it had no generation (see
/// `config::previous_sccache_socket`). A new client never connects to them. Such a server still
/// keeps the lock of the store after an update, and then the new server has no cache. This
/// starts a quiet stop run for each one that listens, and does not wait for the runs.
fn start_old_stops(store: &Path, program: &Path) -> Vec<StopRun> {
    let current = config::sccache_socket(store);
    let old = [
        config::old_sccache_socket(store),
        config::previous_sccache_socket(store),
    ];
    old.into_iter()
        .filter(|socket| *socket != current)
        .filter_map(|socket| start_stop(program, &socket, true))
        .collect()
}

/// An update that only replaces the program leaves the server of the older release running:
/// it keeps the store, a new client never connects to it, and with a group key it never ends.
/// So the server stops such servers when it starts, as `--stop-server` does (see
/// [`start_old_stops`]), within the same time limit, on a thread of its own: the start of the
/// server and the compiles do not wait. The store opens as soon as it is free (late_cache.rs).
/// Only the server that got the address makes its storage, so only one server sends the stops.
fn stop_old_servers_at_the_start(store: PathBuf) {
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let stops = std::thread::Builder::new()
        .name("stop of old servers".into())
        .spawn(move || {
            let start = Instant::now();
            let mut runs = start_old_stops(&store, &program);
            if !runs.is_empty() {
                tracing::info!("stopping {} server(s) of an older release", runs.len());
                wait_for_the_runs(&mut runs, start);
            }
        });
    if let Err(e) = stops {
        tracing::warn!("the servers of older releases are not stopped: {e}");
    }
}

/// The exit codes of the stop runs `runs`, in their order. Each run waits for the reply of its
/// server, which a busy server can give late, so all runs share the time limit of the stop: at
/// [`END_LIMIT`] after `start` each run that still runs is killed, and its code is 1. The runs
/// run at the same time, so one slow server does not take the time of the others.
fn wait_for_the_runs(runs: &mut [StopRun], start: Instant) -> Vec<i32> {
    let mut codes = vec![None; runs.len()];
    while codes.iter().any(Option::is_none) {
        let late = start.elapsed() >= END_LIMIT;
        for (stop, code) in runs.iter_mut().zip(&mut codes) {
            if code.is_some() {
                continue;
            }
            match stop.run.try_wait() {
                Ok(Some(status)) => *code = Some(status.code().unwrap_or(1)),
                Ok(None) if !late => {}
                _ => {
                    let _ = stop.run.kill();
                    let _ = stop.run.wait();
                    *code = Some(1);
                }
            }
        }
        if codes.iter().any(Option::is_none) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    codes.into_iter().map(|code| code.unwrap_or(1)).collect()
}

/// Stop the servers of the store: the server on the current socket and the servers of older
/// releases (see [`start_old_stops`]). All stop runs start first and share one time limit; then
/// this returns only when each of these servers has ended or the store is free, at most
/// [`END_LIMIT`] after the start of this run. At its end a server syncs the lazy puts that wait,
/// for at most [`END_OF_SERVER`], and it keeps the lock of the store until its process has
/// ended. A server that a build starts before that has no store for this time: its compiles are
/// misses, and are not stored. A second run of this program sends the stop to the current
/// server, so sccache gives its output and its exit code as before. The wait comes also when a
/// run fails. When no server runs on the current socket, this returns after the wait, and
/// sccache then says that no server runs.
fn stop_and_wait_for_the_end(start: Instant) {
    let Ok(config) = config::from_environment() else {
        return;
    };
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let mut runs = start_old_stops(&config.store, &program);
    let socket = config::sccache_socket(&config.store);
    let current = start_stop(&program, &socket, false);
    let has_current = current.is_some();
    runs.extend(current);
    let codes = wait_for_the_runs(&mut runs, start);
    // Also after a failed run: the server can have the stop and go on to its end when its
    // reply cannot be read, for example the reply of a server of another release.
    let pids: Vec<Pid> = runs.iter().map(|stop| stop.pid).collect();
    wait_for_the_end(&pids, &config.store, start);
    if has_current {
        std::process::exit(codes.last().copied().unwrap_or(1));
    }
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

/// Wait until each process of `pids` has ended or no process has the store, until [`END_LIMIT`]
/// after `start`. A server that never had the store ends soon, also when another daemon has
/// the store.
fn wait_for_the_end(pids: &[Pid], store: &Path, start: Instant) {
    let mut told = false;
    while pids
        .iter()
        .any(|pid| rustix::process::test_kill_process(*pid).is_ok())
        && StoreFolder::in_use(store)
    {
        let waited = start.elapsed();
        if waited >= END_LIMIT {
            eprintln!(
                "slicecache: the old cache server did not end in {} s; the next server takes \
                 the store when it is free",
                END_LIMIT.as_secs_f32()
            );
            return;
        }
        if !told && waited >= TELL_AFTER {
            eprintln!("{WAITING}");
            told = true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn storage(settings: &Settings, runtime: &Handle, activity: Activity) -> Arc<dyn Storage> {
    let _inside = runtime.enter();
    daemon::raise_open_files();
    let config = config::from_environment().ok(); // it opens only with right settings
    if let Some(config) = &config {
        stop_old_servers_at_the_start(config.store.clone());
    }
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
    // The lazy puts of the engine when it is open: the end of the server tells how many it drops.
    let pending = Arc::new(OnceLock::new());
    // The node of the network when the engine has one: the end of the server stops it.
    let network = Arc::new(OnceLock::new());
    let (opened, opened_network) = (pending.clone(), network.clone());
    let opens = move |early: &EarlyMisses| {
        let (clock, timings, counted) = (clock.clone(), timings.clone(), counted.clone());
        let peers_counted = peers_counted.clone();
        open(
            early,
            &pulse,
            clock,
            timings,
            counted,
            peers_counted,
            Opened {
                pending: &opened,
                network: &opened_network,
            },
        )
    };
    // The server drops its storage when it ends (see `SccacheStorage::at_end`), before its
    // runtime. The time limit of the end starts first, so the stop of the network is in it.
    let at_end = move || {
        end_within(END_OF_SERVER, pending, end_the_process);
        if let Some(node) = network.get() {
            stop_network_now(node.clone());
        }
    };
    let cache = Arc::new(LateCache::start(opens, records));
    let state = cache.clone();
    let store = config.map(|config| config.store.display().to_string());
    let store = store.unwrap_or_default();
    let location = move || match state.fault() {
        None => format!("slicecache: {store}"),
        Some(why) => format!("slicecache: none, because {why}"),
    };
    let storage = SccacheStorage::new(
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
    );
    Arc::new(storage.at_end(at_end))
}

/// What the end of the server needs of the open engine.
struct Opened<'a> {
    /// The lazy puts of the engine.
    pending: &'a OnceLock<PendingPuts>,
    /// The node of the network, when the engine has one.
    network: &'a OnceLock<Arc<Node>>,
}

/// Open the store. A store folder that cannot be opened or locked now is [`Busy`]: for example
/// an old server still ends and has it. `opened` gets what the end of the server needs.
fn open(
    early_misses: &EarlyMisses,
    pulse: &Pulse,
    clock: Arc<SystemClock>,
    timings: Option<Arc<dyn Timings>>,
    direct: DirectCounters,
    peer_counters: PeerCounters,
    opened: Opened,
) -> Result<Counted> {
    let config = config::from_environment()?;
    let folder = StoreFolder::open(&config.store).map_err(|e| match e {
        e @ slicecache_api::Error::Unavailable(_) => anyhow::Error::new(Busy(e)),
        e => e.into(),
    })?;
    let (engine, node) = daemon::engine(&folder, &config, clock, timings, peer_counters)?;
    let _ = opened.pending.set(engine.pending_puts());
    if let Some(node) = node {
        let _ = opened.network.set(node);
    }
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

/// Begin the end of the process: `limit` after this call, `end` gets the number of lazy puts
/// that still wait for their sync, unless the process has ended before. Another thread waits,
/// so the end of the server goes on meanwhile.
fn end_within(
    limit: Duration,
    pending: Arc<OnceLock<PendingPuts>>,
    end: impl FnOnce(usize) + Send + 'static,
) {
    let waits = std::thread::Builder::new()
        .name("end of server".into())
        .spawn(move || {
            std::thread::sleep(limit);
            end(pending.get().map_or(0, PendingPuts::len));
        });
    if let Err(e) = waits {
        tracing::warn!("the end of the server has no time limit: {e}");
    }
}

/// Stop the network at the end of the server, as [`daemon::stop_network`] does, from sync code:
/// the drop of the storage, which runs on a worker thread of the runtime or on the thread of the
/// server. The runtime is still whole then (see `SccacheStorage::at_end`). A thread of its own
/// sends the order and waits for its end, while this thread waits for at most
/// [`daemon::NETWORK_STOP_WAIT`]. From a worker thread, the wake of the node task could go into
/// the local slot of this worker, which no other worker takes, and this worker runs no task
/// while it waits here.
fn stop_network_now(node: Arc<Node>) {
    let (done, stopped) = std::sync::mpsc::channel();
    let helper = std::thread::Builder::new()
        .name("stop of the network".into())
        .spawn(move || {
            if node.stop().blocking_recv().is_err() {
                // The runtime has dropped the node task: no peer was told.
                tracing::warn!("the network ended before the peers were told that it stops");
            }
            let _ = done.send(());
        });
    if let Err(e) = helper {
        return tracing::warn!("the peers are not told that this server stops: {e}");
    }
    if stopped.recv_timeout(daemon::NETWORK_STOP_WAIT).is_err() {
        let wait = daemon::NETWORK_STOP_WAIT;
        tracing::warn!("the network did not stop in {wait:?}");
    }
}

/// End the process now, as a SIGKILL would: the threads that sync or write the index stop. See
/// [`END_OF_SERVER`].
fn end_the_process(pending: usize) {
    if pending > 0 {
        tracing::warn!(
            "{pending} pending puts were not synced {END_OF_SERVER:?} after the end of the \
             server; the process ends now, so they can be lost: each lost put is a miss, and \
             the next start counts it in lost_puts"
        );
    } else {
        tracing::info!("the end of the server took more than {END_OF_SERVER:?}; it ends now");
    }
    std::process::exit(0);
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

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{StreamExt, stream};
    use slicecache_api::{EntryKey, Namespace};
    use slicecache_core::{
        AskAllPeers, Chunkers, Durability, Engine, FixedChunker, Limits, MemIndex, MemPendingLog,
        MemStore, MemTransport, Parts, VirtualClock,
    };
    use std::collections::HashMap;

    /// A lazy engine on `store` whose batch starts at 2 pending puts.
    fn lazy_engine(store: &MemStore) -> Arc<Engine> {
        let transport = Arc::new(MemTransport::default());
        let parts = Parts {
            store: Arc::new(store.clone()),
            index: Arc::new(MemIndex::default()),
            chunkers: Chunkers {
                default: Arc::new(FixedChunker(8192)),
                by_namespace: HashMap::new(),
            },
            peers: Arc::new(AskAllPeers(transport.clone())),
            transport,
            clock: VirtualClock::new(),
            eviction: None,
            timings: None,
            pending_log: Arc::new(MemPendingLog::default()),
            peer_counters: PeerCounters::default(),
        };
        let limits = Limits {
            max_entry_bytes: u64::MAX,
            commit_wait: Duration::ZERO,
            durability: Durability::Lazy {
                interval: Duration::from_secs(3600),
                max_pending: 2,
            },
        };
        Engine::start(parts, limits)
    }

    /// The end of a server whose sync hangs (a disk that does not answer): the end comes at its
    /// time all the same, and tells how many puts were not synced. Before the bound, the end
    /// of the server waited for the sync, and the next server had no store for minutes.
    #[test]
    fn the_end_of_the_server_does_not_wait_for_a_sync_that_hangs() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let store = MemStore::default();
        let engine = runtime.block_on(async { lazy_engine(&store) });
        store.hold_syncs();
        runtime.block_on(async {
            for n in 0..3u8 {
                let key = EntryKey::new(Namespace::parse("test").unwrap(), vec![n]).unwrap();
                let body = stream::iter([Ok(bytes::Bytes::from(vec![n; 100]))]).boxed();
                engine.put(&key, None, body).await.unwrap();
            }
            store.sync_started(1).await; // the batch of the count limit waits in its sync
        });
        let pending = Arc::new(OnceLock::new());
        let _ = pending.set(engine.pending_puts());
        // The drop commits the pending puts after that batch, so it waits too.
        let dropped = std::thread::spawn(move || drop(engine));
        let (sender, ended) = std::sync::mpsc::channel();
        let start = Instant::now();
        let limit = Duration::from_millis(200);
        end_within(limit, pending, move |n| sender.send(n).unwrap());
        let not_synced = ended.recv_timeout(Duration::from_secs(10));
        let took = start.elapsed();
        store.release_syncs();
        dropped.join().unwrap();
        assert_eq!(not_synced, Ok(3));
        assert!(took >= limit && took < Duration::from_secs(2), "{took:?}");
    }
}
