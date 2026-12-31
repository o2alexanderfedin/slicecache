//! The traits and plain types that the parts of slicecache share.
//!
//! This crate names no SliceFS type, so that the core and the front ends do not depend on
//! the store that a build uses.

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The store does not have the data.
    #[error("the data is not in the store")]
    Missing,
    /// The data is there, but it is not what was stored.
    #[error("damaged data: {0}")]
    Damaged(String),
    #[error("the entry is too large: the limit is {limit} bytes")]
    TooLarge { limit: u64 },
    /// The cache has no room for the entry, and what it holds is in use. This is no fault.
    #[error("the cache is full")]
    Full,
    /// The caller gave a value that is not allowed.
    #[error("{0}")]
    BadInput(String),
    /// The body of a put did not arrive to its end.
    #[error("the body is incomplete: {0}")]
    Incomplete(String),
    /// A fault that says nothing about the data, for example an I/O error.
    #[error("{0}")]
    Unavailable(String),
}

/// The id of the top manifest node of a blob. Only the store knows what the bytes mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Root(pub [u8; 33]);

/// The name of a chunk: the tag of a hash function and the hash of the bytes. It is the same in
/// all stores with this hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChunkId(pub [u8; 33]);

/// The kind of entry, for example `sccache`. It chooses the [`Chunker`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Namespace(String);

impl Namespace {
    /// 1 to 32 characters of a-z, 0-9, '-' and '_'.
    pub fn parse(text: &str) -> Result<Self> {
        let allowed = |b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_');
        if !(1..=32).contains(&text.len()) || !text.bytes().all(allowed) {
            return Err(Error::BadInput(format!(
                "the namespace {text:?} is not 1 to 32 characters of a-z, 0-9, '-' and '_'"
            )));
        }
        Ok(Namespace(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The name of an entry: a namespace and the opaque key of the tool.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryKey {
    ns: Namespace,
    key: Vec<u8>,
}

impl EntryKey {
    /// `key` is 1 to 1024 bytes of any value.
    pub fn new(ns: Namespace, key: Vec<u8>) -> Result<Self> {
        if !(1..=1024).contains(&key.len()) {
            return Err(Error::BadInput(format!(
                "a key has 1 to 1024 bytes, this one has {}",
                key.len()
            )));
        }
        Ok(EntryKey { ns, key })
    }

    pub fn namespace(&self) -> &Namespace {
        &self.ns
    }

    pub fn key(&self) -> &[u8] {
        &self.key
    }
}

/// What the index holds for a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub root: Root,
    pub len: u64,
}

/// A finished blob. It may not be durable yet: see [`ChunkStore::sync`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blob {
    pub root: Root,
    pub len: u64,
    /// The opening of the store that took the blob.
    pub epoch: u64,
}

/// Decides where a blob is cut.
pub trait Chunker: Send + Sync {
    /// The length of the longest chunk.
    fn max_len(&self) -> usize;

    /// The length of the first chunk of `window`, at least 1. The window holds
    /// [`max_len`](Self::max_len) bytes, or fewer when the data ends there. It is not empty.
    fn first_len(&self, window: &[u8]) -> usize;
}

/// Content-addressed storage of blobs. All calls block.
pub trait ChunkStore: Send + Sync {
    /// Start a blob that `chunker` cuts.
    fn begin(&self, chunker: Arc<dyn Chunker>) -> Result<Box<dyn BlobWriter>>;

    /// Make blobs durable and return an epoch.
    ///
    /// Each blob of that epoch whose `finish` returned before this call began is durable,
    /// and [`open`](Self::open) finds it from then on. A blob of another epoch is not
    /// covered. When the store was opened again while the call ran, the call gives
    /// [`Error::Unavailable`].
    fn sync(&self) -> Result<u64>;

    /// The epoch of the handle that writes now. A blob of another epoch is not covered by any
    /// later [`sync`](Self::sync). It does not open the store again.
    fn epoch(&self) -> u64;

    fn open(&self, root: &Root) -> Result<Box<dyn BlobReader>>;

    /// The chunks of a blob, in the order of its bytes. A chunk can be there many times.
    fn chunks(&self, root: &Root) -> Result<Vec<ChunkId>>;

    /// One chunk of any blob. The bytes passed the hash check.
    fn read_chunk(&self, id: &ChunkId) -> Result<Bytes>;

    /// The disk space that the store uses now.
    fn disk_bytes(&self) -> Result<u64>;

    /// The space of the disk that has the store.
    fn volume(&self) -> Result<Volume>;

    /// Start to free disk space. This begins a new epoch, so a put that is open now fails at
    /// its [`sync`](Self::sync).
    ///
    /// No index write of an earlier epoch may come after the caller reads the list of live
    /// roots: the collection does not know such a blob and deletes it.
    fn begin_collect(&self) -> Result<Box<dyn Collection>>;

    /// How often the store needs [`maintain`](Self::maintain). `None` means never.
    fn maintain_every(&self) -> Option<Duration> {
        None
    }

    /// Work that keeps the open store usable, for example the renewal of a lease.
    fn maintain(&self) -> Result<()> {
        Ok(())
    }
}

/// The space of a disk, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    /// What a program of this user can still write.
    pub free: u64,
    pub total: u64,
}

/// A collection that has begun.
pub trait Collection: Send {
    /// Free the space of each blob that is not in `live`. The blobs of the epoch that began
    /// with this collection, and of later ones, stay. Reads and puts go on meanwhile.
    ///
    /// It returns the roots of `live` that cannot be read as a whole. Their data is not kept.
    /// When `stop` is set it ends early with an error, and no blob of `live` is hurt.
    ///
    /// The collection can need disk space for copies before it frees any. It tries to use no
    /// more than `room` bytes at a time.
    fn run(self: Box<Self>, live: &[Root], room: u64, stop: &Arc<AtomicBool>) -> Result<Vec<Root>>;
}

/// Takes the bytes of one blob. Drop it before `finish` to give up the blob.
pub trait BlobWriter: Send {
    fn write(&mut self, data: &[u8]) -> Result<()>;

    /// Append a chunk of another store, cut as it is there. When `bytes` are not the chunk `id`,
    /// this is [`Error::Damaged`], and nothing of them is stored.
    fn push_chunk(&mut self, id: &ChunkId, bytes: &[u8]) -> Result<()>;

    /// The length of the chunk `id` when this store has a good copy of it. It reads the chunk
    /// through the opening of this writer, and the read checks the hash. `None` when the chunk
    /// is missing or damaged here: then fetch it and use [`push_chunk`](Self::push_chunk).
    fn local_len(&mut self, id: &ChunkId) -> Result<Option<u64>>;

    /// Append the chunk `id` of `len` bytes that [`local_len`](Self::local_len) found, or that
    /// this writer took before. It is not hashed or written again. The bytes written before it
    /// are cut first, as for [`push_chunk`](Self::push_chunk). When the store lost the chunk
    /// since then (a collection), this is [`Error::Unavailable`], nothing is appended, and the
    /// writer must be dropped.
    fn push_known(&mut self, id: &ChunkId, len: u64) -> Result<()>;

    fn finish(self: Box<Self>) -> Result<Blob>;
}

/// Reads one blob.
#[allow(clippy::len_without_is_empty)] // a blob is no collection
pub trait BlobReader: Send {
    fn len(&self) -> u64;

    /// Up to `max` bytes from `offset`, fewer only at the end of the blob. Each byte that
    /// it returns passed the hash check.
    fn read_at(&mut self, offset: u64, max: usize) -> Result<Bytes>;
}

/// The index: which blob belongs to a key. All calls block.
pub trait ActionCache: Send + Sync {
    fn get(&self, key: &EntryKey) -> Result<Option<Entry>>;

    /// Store all entries in one durable commit. The last one wins for equal keys. This is a
    /// use of each entry.
    fn put_many(&self, entries: &[(EntryKey, Entry)]) -> Result<()>;

    /// Remove the entry of `key` only when it is still equal to `entry`. True when it was
    /// removed.
    fn remove_if(&self, key: &EntryKey, entry: &Entry) -> Result<bool>;

    /// The same for many entries in one durable commit.
    fn remove_many(&self, entries: &[(EntryKey, Entry)]) -> Result<()>;

    /// Note that these entries were used, the last one most recently. A key with no entry is
    /// ignored.
    fn touch(&self, keys: &[EntryKey]) -> Result<()>;

    /// All entries, the least recently used first.
    fn by_last_use(&self) -> Result<Vec<(EntryKey, Entry)>>;

    fn totals(&self) -> Result<Totals>;

    /// Note in one durable commit that a collection of the store begins (`true`) or came to its
    /// end (`false`). The note stays across a restart.
    fn note_collection(&self, begins: bool) -> Result<()>;

    /// True when the last note is that a collection began. Then it did not come to its end, and
    /// the entries that it removed can still have their data on the disk. False with no note.
    fn collection_did_not_end(&self) -> Result<bool>;
}

/// What an index holds now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Totals {
    pub entries: u64,
    /// The sum of the lengths of all entries.
    pub entry_bytes: u64,
    /// The disk space of the index itself.
    pub disk_bytes: u64,
}

/// Decides how large the cache may be and how much of it must go.
pub trait EvictionPolicy: Send + Sync {
    /// The most disk space for the cache. It uses `used` now.
    fn limit(&self, used: u64, volume: &Volume) -> u64;

    /// The same limit when the disk does not have to keep free space. It counts when the free
    /// space of the disk cannot be trusted.
    fn size_limit(&self, used: u64, volume: &Volume) -> u64;

    /// The same limit when only the free space of the disk counts, and not the size. The copies
    /// of a collection of a cache that is well over its size limit can use the space up to it.
    /// By default the limit itself, so such copies get no more space.
    fn disk_limit(&self, used: u64, volume: &Volume) -> u64 {
        self.limit(used, volume)
    }

    /// How many entries must go, so that the cache is well below `limit`. `lens` has the length of each entry, the least recently used
    /// first, and they go in this order. Entries share chunks, so nobody knows how much disk
    /// space one of them frees.
    fn evict(&self, lens: &[u64], used: u64, limit: u64) -> usize;
}

/// The only source of time.
pub trait Clock: Send + Sync {
    /// The time since the clock was made. It only goes up.
    fn now(&self) -> Duration;

    /// The deadline is `now() + d` at the call, not at the first poll.
    fn sleep(&self, d: Duration) -> BoxFuture<'static, ()>;

    /// The same for a blocking thread.
    fn sleep_blocking(&self, d: Duration);
}

/// The kind of request in a [`StageRecord`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Get,
    Put,
}

/// How a request ended, in a [`StageRecord`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A get found the entry in the local store.
    Hit,
    /// A get copied the entry from a peer.
    Peer,
    /// A get found the entry nowhere.
    Miss,
    /// A fault stopped the request.
    Error,
    /// A put stored the entry.
    Stored,
    /// A put was not stored, because the cache was full.
    Refused,
}

/// The time of each stage of one request. A stage that did not run is zero.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stages {
    /// Find the key in the index.
    pub lookup: Duration,
    /// Open the blob and read all of it one time.
    pub read: Duration,
    /// Receive or send the body.
    pub body: Duration,
    /// Ask peers and copy the entry from them.
    pub peer: Duration,
    /// Write the chunks to the store.
    pub write: Duration,
    /// Make the entry durable.
    pub sync: Duration,
}

/// The stage times of one request. It holds no bytes of the entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageRecord {
    pub op: Op,
    pub outcome: Outcome,
    pub key: EntryKey,
    /// The length of the entry. 0 for a miss.
    pub bytes: u64,
    /// The time of the [`Clock`] at the start of the request.
    pub at: Duration,
    pub stages: Stages,
    /// From the start to the end of the request.
    pub total: Duration,
}

/// Takes the stage times of each request, for measurement. A call must not wait.
pub trait Timings: Send + Sync {
    fn record(&self, record: StageRecord);
}

/// The lazy client puts that wait for their sync. After a crash, the next start compares the
/// records with the index and counts the puts that were lost.
///
/// The log is for that count only, and it is never synced. After a power loss it can miss
/// records, so the count is then a lower bound.
pub trait PendingLog: Send + Sync {
    /// Add one record. A put calls it after its slot is in the pending map and before its ack.
    fn append(&self, key: &EntryKey, root: &Root) -> Result<()>;

    /// Replace all records with the snapshot that `pending` gives. `pending` runs while the
    /// log holds its own lock. A put adds its slot before its record, so a rewrite at the same
    /// time has the slot in its snapshot, or the record comes after the rewrite and is kept.
    fn rewrite(&self, pending: &dyn Fn() -> Vec<(EntryKey, Root)>) -> Result<()>;

    /// The last record of each key.
    fn read(&self) -> Result<Vec<(EntryKey, Root)>>;
}

/// The name of a peer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PeerId(pub String);

/// Tells which peers to ask for an entry. The answer is a hint and never data.
#[async_trait]
pub trait PeerLookup: Send + Sync {
    async fn candidates(&self, key: &EntryKey) -> Vec<PeerId>;
}

/// A machine that may be a peer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Target {
    /// `None` when only its addresses are known.
    pub peer: Option<PeerId>,
    /// In the form of the transport, the best one first.
    pub addresses: Vec<String>,
}

/// Finds machines that may be peers. The transport finds out if they are.
#[async_trait]
pub trait Discovery: Send + Sync {
    /// The machines that are known now.
    async fn targets(&self) -> Vec<Target>;
}

/// An entry that a peer has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub len: u64,
    /// See [`ChunkStore::chunks`].
    pub chunks: Vec<ChunkId>,
}

/// Talks to the peers. A call can take for ever, so the caller has the deadline.
#[async_trait]
pub trait Transport: Send + Sync {
    /// The peers with an open connection now. Each one has shown that it is in our group. The
    /// stats count them as connected.
    fn connected(&self) -> Vec<PeerId>;

    /// The peers that a get can ask: the connected ones, and the members whose connection
    /// closed, which the transport dials again on the next ask. The default is
    /// [`connected`](Self::connected).
    fn askable(&self) -> Vec<PeerId> {
        self.connected()
    }

    /// `None` when the peer does not have the entry.
    async fn find(&self, peer: &PeerId, key: &EntryKey) -> Result<Option<Offer>>;

    /// The first chunks of `ids`, at least one. Nobody has checked the bytes yet.
    async fn fetch(&self, peer: &PeerId, ids: &[ChunkId]) -> Result<Vec<Bytes>>;

    /// What went over the network since the start.
    fn traffic(&self) -> Traffic;
}

/// Bytes of messages, as they were sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub received: u64,
    pub sent: u64,
}

/// What a machine gives to its peers.
#[async_trait]
pub trait PeerService: Send + Sync {
    async fn offer(&self, key: &EntryKey) -> Result<Option<Offer>>;

    /// The first chunks of `ids`: at least one, and no more after `max_bytes` are reached.
    async fn chunks(&self, ids: &[ChunkId], max_bytes: usize) -> Result<Vec<Bytes>>;
}

/// The body of an entry in pieces of any size.
pub type BodyStream = BoxStream<'static, std::io::Result<Bytes>>;

/// An entry that was found.
pub struct Hit {
    pub len: u64,
    /// An error in the body means that the rest cannot be read. The body never has wrong
    /// bytes.
    pub body: BodyStream,
}

/// What the cache did since the daemon started, and what the store holds now. The names of
/// the fields are the keys of the JSON form.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    /// Since the start: gets that gave an entry.
    pub hits: u64,
    /// Since the start: gets with no answer, also because of a fault.
    pub misses: u64,
    /// Since the start: puts that were acknowledged.
    pub puts: u64,
    /// Since the start: puts that a fault stopped, gets that a fault made a miss, failed
    /// maintenance runs, failed reads and writes of the pending log, and failed background
    /// commits of copies from peers.
    pub errors: u64,
    /// Since the start: entries that were removed to keep the size limit.
    pub evicted: u64,
    /// Since the start: puts that were not stored because the cache was full.
    pub refused: u64,
    /// Since the start: body bytes from the local store that went to the front end.
    pub bytes_served_local: u64,
    /// Since the start: body bytes that went to the front end and came from a peer.
    pub bytes_served_peers: u64,
    /// Since the start: what came over the network. Chunks that were here already did not.
    pub bytes_received: u64,
    /// Since the start: what peers got from here over the network.
    pub bytes_sent: u64,
    /// Since the start: chunks of peers that were not what they should be.
    pub bad_chunks: u64,
    /// Now: the peers with an open connection. A member whose connection closed is not counted,
    /// though the next ask dials it again.
    pub peers: u64,
    /// The time since the start.
    pub uptime_seconds: u64,
    /// Now: the number of entries.
    pub entries: u64,
    /// Now: the sum of the lengths of all entries.
    pub entry_bytes: u64,
    /// Now: the disk space of the chunks and the index.
    pub disk_bytes: u64,
    /// Since the start: keys whose newest acknowledged lazy put was lost: found in the pending
    /// log at the start, or dropped by a store reopen or a failed last sync. Two lost puts of
    /// one key in the same batch, or in the log of one run, count one time.
    #[serde(default)]
    pub lost_puts: u64,
    /// Now: acknowledged puts that wait for their sync.
    #[serde(default)]
    pub pending_puts: u64,
    /// Since the start: C/C++ direct entries that the store took (sccache server only).
    #[serde(default)]
    pub direct_puts: u64,
    /// Since the start: C/C++ direct entries that were never stored, because their result was
    /// not stored, the writer had too many, the entry was longer than a get reads, or it did
    /// not have exactly one result (sccache server only).
    #[serde(default)]
    pub direct_dropped: u64,
    /// Since the start: removals of a wrong direct entry (verify mode) that the store did not
    /// take (sccache server only). The server answers a get of such a key with no entry until
    /// a new entry of the key is stored; after a restart the wrong entry can be found again.
    #[serde(default)]
    pub direct_remove_failed: u64,
    /// Since the start: C/C++ compiles whose direct entry gave the result (sccache server
    /// only). Each compile with direct mode on counts in one of `direct_hits` and the four
    /// `direct_misses_*`; with verify mode on, a found entry counts in `verify_checks` instead
    /// of `direct_hits`.
    #[serde(default)]
    pub direct_hits: u64,
    /// Since the start: C/C++ compiles that found no direct entry, or one that cannot be read.
    #[serde(default)]
    pub direct_misses_no_entry: u64,
    /// Since the start: C/C++ compiles whose direct entry names an include that changed.
    #[serde(default)]
    pub direct_misses_changed: u64,
    /// Since the start: C/C++ compiles that a rule kept from direct mode before the lookup
    /// (a flag, a time macro, ...); see `direct_not_allowed`.
    #[serde(default)]
    pub direct_misses_not_allowed: u64,
    /// Since the start: C/C++ compiles whose direct get had a fault (a miss, never a failed
    /// build).
    #[serde(default)]
    pub direct_misses_fault: u64,
    /// Since the start: the refusals of direct mode per rule, before the lookup and after the
    /// preprocessor (when a rule kept a compile from writing its direct entry).
    #[serde(default)]
    pub direct_not_allowed: BTreeMap<String, u64>,
    /// Since the start: C/C++ compiles whose found direct entry verify mode checked against
    /// the preprocessor (sccache server only). Such a compile is not a direct hit.
    #[serde(default)]
    pub verify_checks: u64,
    /// Since the start: the verify checks whose direct entry gave another result than the
    /// preprocessor, with no input changed during the compile (a real key difference); each
    /// such entry was removed, and the compile used the preprocessor's.
    #[serde(default)]
    pub verify_mismatches: u64,
    /// Since the start: the verify checks that gave no answer: the preprocessor failed (an
    /// exit code, a signal, or it did not start), or an input changed during the compile.
    #[serde(default)]
    pub verify_failed: u64,
    /// Since the start: asks of a peer (a find, or a batch of chunks) with no answer within the
    /// deadline of that peer.
    #[serde(default)]
    pub peer_timeouts: u64,
    /// Since the start: other faults of peers: an error answer, wrong chunks, a wrong number of
    /// chunks, or a copy that its get dropped while it waited for chunks of the peer. A get
    /// that ends while its copy does local work is no fault. An entry that the peer has just
    /// removed is no fault.
    #[serde(default)]
    pub peer_faults: u64,
    /// Since the start: peers that a get did not ask, because they failed too often.
    #[serde(default)]
    pub peers_skipped: u64,
    /// Since the start: copies that went on with another peer after a peer fault.
    #[serde(default)]
    pub peer_switches: u64,
}

/// The counts of peer faults: see the `peer_*` fields of [`Stats`]. A clone counts in the same
/// place.
///
/// The composition root makes one handle for each process and gives it to the engine, which
/// adds to it. `slicecache stats` reads it through the stats of the engine, and the sccache
/// server reads it through its storage. It is here, not in the core, because the sccache front
/// end knows only this crate.
#[derive(Clone, Debug, Default)]
pub struct PeerCounters(Arc<PeerCounts>);

#[derive(Debug, Default)]
struct PeerCounts {
    timeouts: AtomicU64,
    faults: AtomicU64,
    skipped: AtomicU64,
    switches: AtomicU64,
}

impl PeerCounters {
    /// A peer did not answer within its deadline.
    pub fn add_timeout(&self) {
        self.0.timeouts.fetch_add(1, Relaxed);
    }

    /// A peer had another fault: see [`Stats::peer_faults`].
    pub fn add_fault(&self) {
        self.0.faults.fetch_add(1, Relaxed);
    }

    /// A get did not ask a peer, because it failed too often.
    pub fn add_skipped(&self) {
        self.0.skipped.fetch_add(1, Relaxed);
    }

    /// A copy went on with another peer after a peer fault.
    pub fn add_switch(&self) {
        self.0.switches.fetch_add(1, Relaxed);
    }

    pub fn timeouts(&self) -> u64 {
        self.0.timeouts.load(Relaxed)
    }

    pub fn faults(&self) -> u64 {
        self.0.faults.load(Relaxed)
    }

    pub fn skipped(&self) -> u64 {
        self.0.skipped.load(Relaxed)
    }

    pub fn switches(&self) -> u64 {
        self.0.switches.load(Relaxed)
    }
}

/// The cache as a front end sees it.
#[async_trait]
pub trait Cache: Send + Sync {
    /// `None` is a miss. There is no error, because each fault is a miss for the tool.
    async fn get(&self, key: &EntryKey) -> Option<Hit>;

    /// Store an entry. `Ok` means that a get of the key finds the entry now. With durability
    /// immediate the entry is also durable. With lazy it is durable after the sync of its batch
    /// or after a graceful stop (see docs/durability.md). `len` is the length of the body if
    /// the caller knows it: then a full cache refuses the entry before it writes a part of it.
    async fn put(&self, key: &EntryKey, len: Option<u64>, body: BodyStream) -> Result<()>;

    async fn stats(&self) -> Result<Stats>;
}

/// A protocol that tools use to reach the cache.
#[async_trait]
pub trait Frontend: Send + Sync {
    /// Serve `cache` until `shutdown` ends.
    async fn serve(&self, cache: Arc<dyn Cache>, shutdown: BoxFuture<'static, ()>) -> Result<()>;
}
