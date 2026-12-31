//! The one composition root: it makes each part and injects it. The daemon and the sccache server
//! use the same [`engine`].

use crate::config::{self, Config, Network};
use crate::http::{HttpFrontend, PrivateSocket};
use crate::pending_log::FilePendingLog;
use crate::timings::JsonlTimings;
use anyhow::{Context, Result};
use async_trait::async_trait;
use bytes::Bytes;
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Either, select};
use rustix::process::{Resource, getrlimit, setrlimit};
use slicecache_api::{
    ChunkId, Clock, Discovery, EntryKey, Frontend, Offer, PeerCounters, PeerId, PeerLookup,
    PeerService, Timings, Transport,
};
use slicecache_core::{
    AskAllPeers, Chunkers, Engine, Limits, LruLimit, MemTransport, Parts, SystemClock,
};
use slicecache_crsh::{Backend, CacheBackend, Server, StopMode};
use slicecache_index_redb::RedbIndex;
use slicecache_net_libp2p::{FixedList, Mdns, Node, identity};
use slicecache_sccache::DIRECT_NAMESPACE;
use slicecache_store_slicefs::{FastCdcChunker, SliceStore, StoreFolder};
use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;
use tokio::signal::unix::{SignalKind, signal};

/// Storage calls that run at the same time.
const BLOCKING_THREADS: usize = 32;

/// A sync takes about 100 ms, so this adds at most a tenth to a put.
const COMMIT_WAIT: Duration = Duration::from_millis(10);

/// The time that open requests have to end after a signal. A client that stalls must not hold
/// up the stop.
const STOP_WAIT: Duration = Duration::from_secs(5);

/// The time that the end of a daemon or of an sccache server gives the network to tell the peers
/// that this machine stops, and to close the connections ([`Node::stop`]). It takes about a
/// millisecond on a LAN, and a peer that does not answer costs 200 ms.
pub const NETWORK_STOP_WAIT: Duration = Duration::from_millis(500);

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

/// An open of the store that takes longer says so in the log, with the time of each part.
const SLOW_OPEN: std::time::Duration = std::time::Duration::from_secs(1);

/// Make the engine on an open store folder, and the node of the network when the settings have
/// one and it starts. Call it inside a tokio runtime. `timings` takes the stage record of each
/// request (see [`timings`]). The engine counts peer faults in `peer_counters`. At the end, stop
/// the node before the engine ([`stop_network`]).
pub fn engine(
    folder: &StoreFolder,
    config: &Config,
    clock: Arc<SystemClock>,
    timings: Option<Arc<dyn Timings>>,
    peer_counters: PeerCounters,
) -> Result<(Arc<Engine>, Option<Arc<Node>>)> {
    let started = std::time::Instant::now();
    let store = SliceStore::open(folder, clock.clone())
        .with_context(|| format!("open the store {}", folder.chunks_dir().display()))?;
    let store_took = started.elapsed();
    let index = RedbIndex::open(&folder.index_path()).with_context(|| {
        let path = folder.index_path();
        format!(
            "open the index {}; a cache can be built again, so you can delete the store folder",
            path.display()
        )
    })?;
    let index_took = started.elapsed() - store_took;
    let pending_log = FilePendingLog::open(&folder.pending_log_path()).with_context(|| {
        let path = folder.pending_log_path();
        format!("open the pending log {}", path.display())
    })?;
    let took = started.elapsed();
    let repaired = if index.repaired() {
        ", repaired because it was not closed cleanly"
    } else {
        ""
    };
    let parts = format!("chunks {store_took:?}, index {index_took:?}{repaired}");
    if index.repaired() || took > SLOW_OPEN {
        tracing::info!("the store opened in {took:?} ({parts})");
    } else {
        tracing::debug!("the store opened in {took:?} ({parts})");
    }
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
    let local = Arc::new(LocalDirect::new(Arc::new(AskAllPeers(transport.clone()))));
    let parts = Parts {
        store: Arc::new(store),
        index: Arc::new(index),
        chunkers: Chunkers {
            default: Arc::new(FastCdcChunker::default()),
            by_namespace: HashMap::new(),
        },
        peers: local.clone(),
        transport,
        clock,
        eviction: Some(Arc::new(LruLimit {
            size: config.size_limit,
            free_bytes: FREE_BYTES,
            floor_bytes: FLOOR_BYTES,
        })),
        timings,
        pending_log: Arc::new(pending_log),
        peer_counters,
    };
    let limits = Limits {
        max_entry_bytes: config.max_entry_bytes,
        commit_wait: COMMIT_WAIT,
        durability: config.durability,
    };
    let engine = Engine::start(parts, limits);
    let service: Arc<dyn PeerService> = engine.clone();
    local.serve(Arc::downgrade(&service));
    if let (Some(node), Some(network)) = (&node, network) {
        // The node keeps only a Weak. The engine owns `local` as its peers part, so the Weak
        // lives as long as the engine.
        let service: Arc<dyn PeerService> = local;
        node.serve(Arc::downgrade(&service));
        node.discover(discoveries(node, network));
    }
    Ok((engine, node))
}

/// Tell the peers that this machine stops, and close the connections, for at most
/// [`NETWORK_STOP_WAIT`]. Without it a peer does not see the end of this process before the
/// QUIC idle time, and asks it until then. See [`Node::stop`].
pub async fn stop_network(node: &Node, clock: &dyn Clock) {
    let stopped = node.stop();
    if let Either::Right(_) = select(stopped, clock.sleep(NETWORK_STOP_WAIT)).await {
        tracing::warn!("the network did not stop in {NETWORK_STOP_WAIT:?}");
    }
}

/// Keeps the entries of [`DIRECT_NAMESPACE`] on this machine (D-23): a local miss of one asks
/// no peer, and no peer is offered one. A direct entry names local header paths. All other
/// namespaces go to the inner parts.
///
/// It is the [`PeerLookup`] of the engine and the [`PeerService`] that the node gives to its
/// peers. The node keeps only a Weak of its service, so the service must be owned by something
/// that lives as long as the engine: the engine owns its peers part, which is this value. This
/// value keeps only a Weak of the engine, so there is no cycle.
struct LocalDirect {
    lookup: Arc<dyn PeerLookup>,
    /// Set once after the engine starts. Before that, and after the engine is gone, peers get
    /// a miss.
    service: OnceLock<Weak<dyn PeerService>>,
}

impl LocalDirect {
    fn new(lookup: Arc<dyn PeerLookup>) -> Self {
        LocalDirect {
            lookup,
            service: OnceLock::new(),
        }
    }

    /// Give the peers what `service` has, except the direct entries.
    fn serve(&self, service: Weak<dyn PeerService>) {
        if self.service.set(service).is_err() {
            tracing::warn!("the peer service of the engine was set twice; the first one stays");
        }
    }

    fn service(&self) -> Option<Arc<dyn PeerService>> {
        self.service.get().and_then(Weak::upgrade)
    }
}

fn is_direct(key: &EntryKey) -> bool {
    key.namespace().as_str() == DIRECT_NAMESPACE
}

#[async_trait]
impl PeerLookup for LocalDirect {
    async fn candidates(&self, key: &EntryKey) -> Vec<PeerId> {
        if is_direct(key) {
            return Vec::new();
        }
        self.lookup.candidates(key).await
    }
}

#[async_trait]
impl PeerService for LocalDirect {
    async fn offer(&self, key: &EntryKey) -> slicecache_api::Result<Option<Offer>> {
        match self.service() {
            Some(service) if !is_direct(key) => service.offer(key).await,
            _ => Ok(None),
        }
    }

    async fn chunks(
        &self,
        ids: &[ChunkId],
        max_bytes: usize,
    ) -> slicecache_api::Result<Vec<Bytes>> {
        match self.service() {
            Some(service) => service.chunks(ids, max_bytes).await,
            None => Ok(Vec::new()),
        }
    }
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
    // One handle for the process; only the engine reads it here.
    let peer_counters = PeerCounters::default();
    let (engine, node) = engine(folder, config, clock.clone(), timings, peer_counters)?;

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
        Arc::new(CacheBackend::new(engine.clone())),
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
    // First, so that the peers stop asking this machine at once.
    if let Some(node) = &node {
        stop_network(node, &*clock).await;
    }
    // It removes the socket when it ends.
    ccache.abort();
    let _ = ccache.await;
    engine.stop().await;
    Ok(served?)
}

/// Serve the frames of ccache storage helpers on `socket` with `backend` until `shutdown`
/// ends. A `stop` of a client closes only its connection: this process serves other tools too.
/// Drop of `socket` at the end removes the socket file.
pub async fn serve_crsh(
    socket: PrivateSocket,
    backend: Arc<dyn Backend>,
    max_entry_bytes: u64,
    shutdown: BoxFuture<'static, ()>,
) -> std::io::Result<()> {
    let server = Server::new(backend, max_entry_bytes, StopMode::CloseConnection);
    server.serve(socket.tokio_listener()?, shutdown).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use slicecache_api::Namespace;

    /// Gives one peer for every key.
    struct OnePeer;

    #[async_trait]
    impl PeerLookup for OnePeer {
        async fn candidates(&self, _: &EntryKey) -> Vec<PeerId> {
            vec![PeerId("a".into())]
        }
    }

    /// Offers every key, and has every chunk.
    struct OffersAll;

    #[async_trait]
    impl PeerService for OffersAll {
        async fn offer(&self, _: &EntryKey) -> slicecache_api::Result<Option<Offer>> {
            let chunks = vec![ChunkId([7; 33])];
            Ok(Some(Offer { len: 5, chunks }))
        }

        async fn chunks(&self, ids: &[ChunkId], _: usize) -> slicecache_api::Result<Vec<Bytes>> {
            Ok(ids.iter().map(|_| Bytes::from_static(b"bytes")).collect())
        }
    }

    fn key(ns: &str) -> EntryKey {
        EntryKey::new(Namespace::parse(ns).unwrap(), b"key".to_vec()).unwrap()
    }

    fn local(service: &Arc<dyn PeerService>) -> LocalDirect {
        let local = LocalDirect::new(Arc::new(OnePeer));
        local.serve(Arc::downgrade(service));
        local
    }

    /// Fails when `candidates` loses its namespace check: then a direct miss asks the peer.
    #[tokio::test]
    async fn the_direct_namespace_has_no_peer_candidates() {
        let service: Arc<dyn PeerService> = Arc::new(OffersAll);
        let local = local(&service);
        assert!(local.candidates(&key(DIRECT_NAMESPACE)).await.is_empty());
        let plain = local.candidates(&key("sccache-plain")).await;
        assert_eq!(plain, vec![PeerId("a".into())]);
    }

    /// Fails when `offer` loses its namespace check, or when it stops asking the engine for
    /// other namespaces.
    #[tokio::test]
    async fn the_direct_namespace_is_never_offered() {
        let service: Arc<dyn PeerService> = Arc::new(OffersAll);
        let local = local(&service);
        assert!(local.offer(&key(DIRECT_NAMESPACE)).await.unwrap().is_none());
        let offer = local.offer(&key("sccache")).await.unwrap().unwrap();
        assert_eq!((offer.len, offer.chunks), (5, vec![ChunkId([7; 33])]));
        let chunks = local.chunks(&[ChunkId([7; 33])], 1 << 20).await.unwrap();
        assert_eq!(chunks, vec![Bytes::from_static(b"bytes")]);
    }

    /// Fails when a get of a direct key asks a peer. [`engine`] makes its transport from the
    /// network config (libp2p) and its store from a folder, so this test makes the same peers
    /// part, [`LocalDirect`] around [`AskAllPeers`], with in-memory parts and a peer that
    /// offers every key.
    #[tokio::test]
    async fn a_direct_miss_sends_no_find_to_a_peer() {
        use slicecache_api::Cache;
        use slicecache_core::{
            Durability, FixedChunker, MemIndex, MemPendingLog, MemStore, VirtualClock,
        };
        let transport = Arc::new(MemTransport::default());
        transport.connect(PeerId("a".into()), Arc::new(OffersAll));
        let peers = LocalDirect::new(Arc::new(AskAllPeers(transport.clone())));
        let parts = Parts {
            store: Arc::new(MemStore::default()),
            index: Arc::new(MemIndex::default()),
            chunkers: Chunkers {
                default: Arc::new(FixedChunker(8192)),
                by_namespace: HashMap::new(),
            },
            peers: Arc::new(peers),
            transport: transport.clone(),
            clock: VirtualClock::new(),
            eviction: None,
            timings: None,
            pending_log: Arc::new(MemPendingLog::default()),
            peer_counters: PeerCounters::default(),
        };
        let limits = Limits {
            max_entry_bytes: u64::MAX,
            commit_wait: Duration::ZERO,
            durability: Durability::Immediate,
        };
        let engine = Engine::start(parts, limits);
        assert!(engine.get(&key(DIRECT_NAMESPACE)).await.is_none());
        assert_eq!(transport.finds(), 0, "a direct miss asked a peer");
        // A key of another namespace asks the peer. Its chunk is wrong, so it is a miss too.
        assert!(engine.get(&key("sccache")).await.is_none());
        assert_eq!(transport.finds(), 1);
    }

    /// Fails when the wrapper keeps the engine alive or panics on a Weak that does not
    /// upgrade: a peer must get a miss, never an error or a panic.
    #[tokio::test]
    async fn a_dropped_engine_offers_nothing() {
        let service: Arc<dyn PeerService> = Arc::new(OffersAll);
        let local = local(&service);
        drop(service);
        assert!(local.offer(&key("sccache")).await.unwrap().is_none());
        let chunks = local.chunks(&[ChunkId([7; 33])], 1 << 20).await.unwrap();
        assert!(chunks.is_empty());

        let unset = LocalDirect::new(Arc::new(OnePeer));
        assert!(unset.offer(&key("sccache")).await.unwrap().is_none());
        assert!(
            unset
                .chunks(&[ChunkId([7; 33])], 1)
                .await
                .unwrap()
                .is_empty()
        );
    }
}
