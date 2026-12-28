//! The one composition root: it makes each part and injects it. The daemon and the sccache server
//! use the same [`engine`].

use crate::config::{self, Config, Network};
use crate::http::{HttpFrontend, PrivateSocket};
use crate::pending_log::FilePendingLog;
use crate::timings::JsonlTimings;
use anyhow::{Context, Result};
use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use rustix::process::{Resource, getrlimit, setrlimit};
use slicecache_api::{Cache, Clock, Discovery, Frontend, PeerService, Timings, Transport};
use slicecache_core::{
    AskAllPeers, Chunkers, Engine, Limits, LruLimit, MemTransport, Parts, SystemClock,
};
use slicecache_crsh::{CacheBackend, Server, StopMode};
use slicecache_index_redb::RedbIndex;
use slicecache_net_libp2p::{FixedList, Mdns, Node, identity};
use slicecache_store_slicefs::{FastCdcChunker, SliceStore, StoreFolder};
use std::collections::HashMap;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;
use tokio::signal::unix::{SignalKind, signal};

/// Storage calls that run at the same time.
const BLOCKING_THREADS: usize = 32;

/// A sync takes about 100 ms, so this adds at most a tenth to a put.
const COMMIT_WAIT: Duration = Duration::from_millis(10);

/// The time that open requests have to end after a signal. A client that stalls must not hold
/// up the stop.
const STOP_WAIT: Duration = Duration::from_secs(5);

/// The cache gets smaller when the disk has less free space than this, or than a tenth of its
/// size. A collection also needs some of it for copies.
const FREE_BYTES: u64 = 10 << 30;

/// A full disk does not make the cache smaller than this.
const FLOOR_BYTES: u64 = 1 << 30;

/// Each client needs an open file. macOS gives a process only 256 unless it asks for more.
const OPEN_FILES: u64 = 10_240;

/// Serve the store folder of `config` on its socket until SIGTERM or SIGINT.
///
/// The folder is locked before all else and unlocked last, so a second daemon stops before it
/// touches the socket or the store.
pub fn run(config: &Config) -> Result<()> {
    // Stdout has the ready line only. A thread of its own writes the log, and drops lines when
    // it is too slow. So a stderr that is closed or that nobody reads cannot hurt the cache.
    let (log, _log_thread) = tracing_appender::non_blocking(std::io::stderr());
    tracing_subscriber::fmt()
        .with_writer(log)
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .init();
    raise_open_files();
    HttpFrontend::check_path(&config.socket)?;
    let folder = StoreFolder::open(&config.store)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .max_blocking_threads(BLOCKING_THREADS)
        .build()?;
    let served = runtime.block_on(serve(&folder, config));
    // This ends the requests that are still open and waits for the storage calls that run.
    // After it nothing uses the store, so another daemon may have the folder.
    drop(runtime);
    drop(folder);
    served
}

/// Raise the soft limit of open files up to [`OPEN_FILES`], as far as the hard limit allows.
pub fn raise_open_files() {
    let mut limit = getrlimit(Resource::Nofile);
    let wanted = limit
        .maximum
        .map_or(OPEN_FILES, |hard| hard.min(OPEN_FILES));
    if limit.current.is_none_or(|soft| soft >= wanted) {
        return;
    }
    limit.current = Some(wanted);
    if let Err(e) = setrlimit(Resource::Nofile, limit) {
        tracing::warn!("the limit of open files stays low: {e}");
    }
}

/// Make the engine on an open store folder. Call it inside a tokio runtime. `timings` takes
/// the stage record of each request (see [`timings`]).
pub fn engine(
    folder: &StoreFolder,
    config: &Config,
    clock: Arc<SystemClock>,
    timings: Option<Arc<dyn Timings>>,
) -> Result<Arc<Engine>> {
    let store = SliceStore::open(folder, clock.clone())
        .with_context(|| format!("open the store {}", folder.chunks_dir().display()))?;
    let index = RedbIndex::open(&folder.index_path()).with_context(|| {
        let path = folder.index_path();
        format!(
            "open the index {}; a cache can be built again, so you can delete the store folder",
            path.display()
        )
    })?;
    let pending_log = FilePendingLog::open(&folder.pending_log_path()).with_context(|| {
        let path = folder.pending_log_path();
        format!("open the pending log {}", path.display())
    })?;
    let network = config.network.as_ref();
    let node = network.and_then(|network| match node(folder, network, clock.clone()) {
        Ok(node) => Some(Arc::new(node)),
        Err(e) => {
            tracing::warn!("this machine shares nothing with others: {e:#}");
            None
        }
    });
    let transport: Arc<dyn Transport> = match &node {
        Some(node) => node.clone(),
        None => Arc::new(MemTransport::default()), // it has no peers
    };
    let parts = Parts {
        store: Arc::new(store),
        index: Arc::new(index),
        chunkers: Chunkers {
            default: Arc::new(FastCdcChunker::default()),
            by_namespace: HashMap::new(),
        },
        peers: Arc::new(AskAllPeers(transport.clone())),
        transport,
        clock,
        eviction: Some(Arc::new(LruLimit {
            size: config.size_limit,
            free_bytes: FREE_BYTES,
            floor_bytes: FLOOR_BYTES,
        })),
        timings,
        pending_log: Arc::new(pending_log),
    };
    let limits = Limits {
        max_entry_bytes: config.max_entry_bytes,
        commit_wait: COMMIT_WAIT,
        durability: config.durability,
    };
    let engine = Engine::start(parts, limits);
    if let (Some(node), Some(network)) = (node, network) {
        let service: Arc<dyn PeerService> = engine.clone();
        node.serve(Arc::downgrade(&service));
        node.discover(discoveries(&node, network));
    }
    Ok(engine)
}

/// The writer of the stage times to `path`. A fault here never stops the cache. Make one per
/// process and file, and give it to each part that writes records.
pub fn timings(path: &std::path::Path) -> Option<Arc<dyn Timings>> {
    match JsonlTimings::open(path) {
        Ok(timings) => Some(timings),
        Err(e) => {
            tracing::warn!("no stage times are written to {}: {e}", path.display());
            None
        }
    }
}

fn node(folder: &StoreFolder, network: &Network, clock: Arc<SystemClock>) -> Result<Node> {
    let identity = identity(&folder.peer_key_path())
        .with_context(|| format!("the file {}", folder.peer_key_path().display()))?;
    let node = Node::start(identity, network.group_key.clone(), network.port, clock)?;
    tracing::info!("this machine is the peer {}", node.id());
    Ok(node)
}

fn discoveries(node: &Node, network: &Network) -> Vec<Arc<dyn Discovery>> {
    let mut discoveries: Vec<Arc<dyn Discovery>> = Vec::new();
    if !network.peers.is_empty() {
        discoveries.push(Arc::new(FixedList(network.peers.clone())));
    }
    if network.mdns {
        match Mdns::start(node.id(), node.addresses()) {
            Ok(mdns) => discoveries.push(Arc::new(mdns)),
            Err(e) => tracing::warn!("no search in the local network: {e}"),
        }
    }
    discoveries
}

async fn serve(folder: &StoreFolder, config: &Config) -> Result<()> {
    let clock = Arc::new(SystemClock::default());
    let timings = config.timings.as_deref().and_then(timings);
    let engine = engine(folder, config, clock.clone(), timings)?;

    let frontend = HttpFrontend::bind(&config.socket)?;
    let crsh_path = config::crsh_socket(&config.store);
    let crsh = PrivateSocket::bind(&crsh_path)
        .with_context(|| format!("the socket for ccache {}", crsh_path.display()))?;
    // Before the ready line, so that a signal right after it ends the daemon in order.
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    let shutdown = async move {
        tokio::select! {
            _ = term.recv() => (),
            _ = int.recv() => (),
        }
    }
    .shared();
    let signaled = shutdown.clone();
    let too_late = async {
        signaled.await;
        clock.sleep(STOP_WAIT).await;
    };

    let mut stdout = std::io::stdout();
    writeln!(stdout, "ready {}", config.socket.display())?;
    stdout.flush()?;
    let ccache = serve_crsh(
        crsh,
        engine.clone(),
        config.max_entry_bytes,
        shutdown.clone().boxed(),
    );
    let ccache = tokio::spawn(async move {
        if let Err(e) = ccache.await {
            tracing::warn!("the ccache socket does not work any more: {e}");
        }
    });
    let served = tokio::select! {
        served = frontend.serve(engine.clone(), shutdown.boxed()) => served,
        () = too_late => {
            tracing::warn!("the daemon stops while requests are still open");
            Ok(())
        }
    };
    // It removes the socket when it ends.
    ccache.abort();
    let _ = ccache.await;
    engine.stop().await;
    Ok(served?)
}

/// Serve the frames of ccache storage helpers on `socket` until `shutdown` ends. A `stop` of a
/// client closes only its connection: this process serves other tools too. Drop of `socket`
/// at the end removes the socket file.
pub async fn serve_crsh(
    socket: PrivateSocket,
    cache: Arc<dyn Cache>,
    max_entry_bytes: u64,
    shutdown: BoxFuture<'static, ()>,
) -> std::io::Result<()> {
    let backend = Arc::new(CacheBackend::new(cache));
    let server = Server::new(backend, max_entry_bytes, StopMode::CloseConnection);
    server.serve(socket.tokio_listener()?, shutdown).await?;
    Ok(())
}
