//! The program `ccache-storage-slicecache`: the storage helper that ccache starts for the URL
//! `slicecache://local helper=<this program> @config=<file> @store=<folder>`.
//!
//! It never opens the store. It forwards each request to the process that owns the store (the
//! sccache server or `slicecache daemon`) on the CRSH socket of that store, and starts the
//! sccache server next to it when nobody answers.
//!
//! It binds its socket first, and exits only after a failed bind (1), a `stop` (0), or its idle
//! time `CRSH_IDLE_TIMEOUT` (0); never because the owner is down.

mod owner;
mod start;

use crate::config;
use async_trait::async_trait;
use bytes::Bytes;
use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use owner::{OwnerBackend, Sockets, Starter};
use rustix::fs::Mode;
use slicecache_api::Clock;
use slicecache_core::SystemClock;
use slicecache_crsh::{Backend, Ended, Fault, Info, Server, StopMode};
use start::SccacheStarter;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{DirBuilder, OpenOptions, Permissions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The largest value when the config file cannot be read: the default of the file.
const MAX_VALUE: u64 = 1 << 30;

/// The largest size of the log file before it is renamed to `.1`.
const LOG_LIMIT: u64 = 1 << 20;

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
    // A failed bind leaves the file at the endpoint: it can be the socket of a helper that
    // another ccache started at the same time. Only a socket that this helper made is removed.
    let listener = match UnixListener::bind(&endpoint) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("ccache-storage-slicecache: {}: {e}", endpoint.display());
            return ExitCode::from(1);
        }
    };
    if let Err(e) = std::fs::set_permissions(&endpoint, Permissions::from_mode(0o600)) {
        eprintln!("ccache-storage-slicecache: {}: {e}", endpoint.display());
        let _ = std::fs::remove_file(&endpoint);
        return ExitCode::from(1);
    }
    let log = Arc::new(LogFile::new(config::state_folder().ok()));
    let attributes = attributes(std::env::vars_os());
    let (store, config) = (attributes.get("store"), attributes.get("config"));
    log.line(&format!(
        "start: endpoint {}, store {}",
        endpoint.display(),
        store.map_or("none".into(), |store| store.to_string_lossy())
    ));
    let (sockets, max_value, starter): (_, _, Arc<dyn Starter>) = match (store, config) {
        (Some(store), Some(config)) => {
            let (store, config) = (PathBuf::from(store), PathBuf::from(config));
            let settings = config::helper_settings(&config, &store);
            let settings = settings.map_err(|e| format!("{e:#}"));
            let env = start::start_env(std::env::vars_os(), &config, config.exists(), &store);
            let starter: Arc<dyn Starter> = match SccacheStarter::beside_this_program(env) {
                Ok(starter) => Arc::new(starter),
                Err(e) => Arc::new(NoStart(format!("cannot find sccache: {e}"))),
            };
            let max_value = settings.as_ref().map_or(MAX_VALUE, |s| s.max_entry_bytes);
            let sockets = settings.map(|s| Sockets {
                owner: s.owner_socket,
                server: s.server_socket,
            });
            (sockets, max_value, starter)
        }
        _ => {
            let text = "the URL has no @store or @config; run `slicecache setup --ccache` again";
            let starter = Arc::new(NoStart(text.to_owned()));
            (Err(text.to_owned()), MAX_VALUE, starter)
        }
    };
    if let Err(text) = &sockets {
        log.line(text);
    }
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::default());
    let line = {
        let log = log.clone();
        Arc::new(move |text: &str| log.line(text))
    };
    let config = config.map(PathBuf::from).unwrap_or_default();
    let backend = OwnerBackend::new(sockets, config, max_value, clock.clone(), starter, line);
    let activity = Arc::new(Activity::new(clock));
    let watched = Watched {
        inner: backend,
        activity: activity.clone(),
    };
    let served = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .and_then(|runtime| {
            runtime.block_on(async {
                listener.set_nonblocking(true)?;
                let listener = tokio::net::UnixListener::from_std(listener)?;
                let server = Server::new(Arc::new(watched), max_value, StopMode::EndServing);
                let idle = match idle_timeout(std::env::var("CRSH_IDLE_TIMEOUT").ok()) {
                    Some(idle) => activity.idle_end(idle).boxed(),
                    None => std::future::pending().boxed(),
                };
                server.serve(listener, idle).await
            })
        });
    let _ = std::fs::remove_file(&endpoint);
    match served {
        Ok(ended) => {
            let why = match ended {
                Ended::Stopped => "stop",
                Ended::Shutdown => "idle",
            };
            log.line(&format!("exit: {why}"));
            ExitCode::SUCCESS
        }
        Err(e) => {
            log.line(&format!("exit: {e}"));
            ExitCode::from(1)
        }
    }
}

/// The idle time of `CRSH_IDLE_TIMEOUT` in whole seconds. 0, or a value that is not a number,
/// is no idle end.
fn idle_timeout(value: Option<String>) -> Option<Duration> {
    let seconds = value?.trim().parse::<u64>().ok()?;
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

/// The time of the last request, and the requests in progress.
struct Activity {
    clock: Arc<dyn Clock>,
    last: Mutex<Duration>,
    busy: AtomicUsize,
}

/// A request in progress. Drop records its end.
struct Busy<'a>(&'a Activity);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        *self.0.last.lock().unwrap() = self.0.clock.now();
        self.0.busy.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Activity {
    fn new(clock: Arc<dyn Clock>) -> Activity {
        let last = Mutex::new(clock.now());
        Activity {
            clock,
            last,
            busy: AtomicUsize::new(0),
        }
    }

    fn begin(&self) -> Busy<'_> {
        self.busy.fetch_add(1, Ordering::SeqCst);
        Busy(self)
    }

    /// Ends when no request came for `idle`.
    async fn idle_end(self: Arc<Self>, idle: Duration) {
        loop {
            let quiet = self.clock.now().saturating_sub(*self.last.lock().unwrap());
            if self.busy.load(Ordering::SeqCst) == 0 && quiet >= idle {
                return;
            }
            self.clock
                .sleep(idle.saturating_sub(quiet).max(MIN_CHECK))
                .await;
        }
    }
}

/// The shortest time between two idle checks.
const MIN_CHECK: Duration = Duration::from_millis(100);

/// The backend, with each request recorded for the idle end.
struct Watched {
    inner: OwnerBackend,
    activity: Arc<Activity>,
}

#[async_trait]
impl Backend for Watched {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>, Fault> {
        let _busy = self.activity.begin();
        self.inner.get(key).await
    }

    async fn put(&self, key: &[u8], value: Bytes, overwrite: bool) -> Result<bool, Fault> {
        let _busy = self.activity.begin();
        self.inner.put(key, value, overwrite).await
    }

    async fn remove(&self, key: &[u8]) -> Result<bool, Fault> {
        let _busy = self.activity.begin();
        self.inner.remove(key).await
    }

    async fn exists(&self, key: &[u8]) -> Result<bool, Fault> {
        let _busy = self.activity.begin();
        self.inner.exists(key).await
    }

    async fn info(&self) -> Info {
        let _busy = self.activity.begin();
        self.inner.info().await
    }
}

/// The log of the helper: `ccache-storage-slicecache.log` in the state folder, mode 0600.
/// ccache gives the helper no output, so the log is the only place for its faults. A fault
/// of the log itself is ignored: it must never stop the helper.
struct LogFile {
    path: Option<PathBuf>,
}

impl LogFile {
    fn new(folder: Option<PathBuf>) -> LogFile {
        LogFile {
            path: folder.map(|folder| folder.join("ccache-storage-slicecache.log")),
        }
    }

    fn line(&self, text: &str) {
        if let Some(path) = &self.path {
            let _ = write_line(path, text);
        }
    }
}

fn write_line(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_LIMIT) {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        std::fs::rename(path, old)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let text = text.replace('\n', " ");
    writeln!(file, "{seconds} pid {}: {text}", std::process::id())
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

/// A start that cannot work, with the reason.
struct NoStart(String);

impl Starter for NoStart {
    fn start(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(std::future::ready(Err(self.0.clone())))
    }
}
