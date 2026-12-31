//! slicecache as the storage layer inside the sccache server.
//!
//! Direct mode (sccache calls it "preprocessor cache mode") keeps a second kind of entry: a
//! direct entry, keyed by the source and its flags, names the result entry of the compile and
//! the headers that it read. A hit of it skips the preprocessor. Its rules:
//!
//! - A direct entry is stored only after the result entry that it names is stored, or found by
//!   a get. Before that it waits in a pending map. So a direct hit never names a result that is
//!   not there. A result that the store refuses (full) drops its direct entries.
//! - `put_preprocessor_cache_entry` does no store I/O: sccache awaits it before the compile
//!   starts. One writer task stores the direct entries, in order, so a compile never waits for
//!   it. With the lazy durability of the store, its put does not wait for a sync either.
//! - A fault is a miss: an error of the direct get goes to sccache, which goes on to the
//!   preprocessor; an error of the writer is a log line, never a build fault.
//! - Limits, so that direct entries cannot make the server use memory without end: at most
//!   `PENDING_BOUND` entries wait (the oldest goes, because its result most likely never
//!   comes: the compile failed); a full writer queue drops a new entry instead of holding the
//!   compile; and a direct entry over `MAX_DIRECT_ENTRY` bytes is not read (a miss).
//!
//! Each dropped entry is counted in [`DirectCounters::dropped`]. A dropped entry costs only a
//! direct miss later.

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::{StreamExt, TryStreamExt, stream};
use sccache::cache::{
    Cache as Lookup, CacheMode, CacheRead, CacheStorage, CacheWrite, DirectOutcome, DirectStats,
    PeerStats, PreprocessorCacheStorage,
};
use sccache::config::PreprocessorCacheModeConfig;
use sccache::lru_disk_cache::ReadSeek;
use sccache::{FileDigests, PreprocessorCacheEntry, SearchListMemo};
use slicecache_api::{Cache, EntryKey, Error, Namespace, PeerCounters, Result};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// Entries as this storage asks for them: a zip of files that are not compressed.
const PLAIN: &str = "sccache-plain";
/// Entries that sccache gives as finished bytes, with zstd inside, as its client-side mode does.
///
/// sccache would take the bytes of the other form for a compiled file. So each form has its own
/// namespace, and a mix-up can only be a miss.
const ZSTD: &str = "sccache-zstd";
/// The direct entries of C and C++ (see the module doc).
pub const DIRECT_NAMESPACE: &str = "sccache-direct";

/// The size of the pieces of a put. The engine copies each piece, so it must not get all bytes
/// in one.
const PIECE: usize = 256 * 1024;

/// The direct entries that can wait for their result. Over this, the oldest goes.
const PENDING_BOUND: usize = 1024;

/// A direct entry longer than this is not read: a miss.
const MAX_DIRECT_ENTRY: u64 = 16 << 20;

/// The direct entries that the writer can have in its queue. When it has so many, a new one is
/// dropped: a compile must never wait for the writer. A removal is never dropped (review
/// WR-06): it is rare, and it goes into the same queue, so that it keeps its order.
const WRITER_QUEUE: usize = 1024;

/// What a removed direct entry is: the store has no delete, so verify mode puts this in its
/// place, and a get of it is no entry. A stored entry starts with the format version of the
/// fork, which is never 0, so no entry is this.
const TOMBSTONE: &[u8] = &[0];

pub type Location = Box<dyn Fn() -> String + Send + Sync>;

/// The settings of direct mode.
#[derive(Clone, Copy, Debug, Default)]
pub struct DirectMode {
    /// A C/C++ hit can skip the preprocessor.
    pub on: bool,
    /// Verify mode: each found direct entry is checked against the preprocessor, which then
    /// always runs. Only with `on`.
    pub verify: bool,
}

/// The in-memory memos of direct mode. The composition root makes them, one each per server,
/// and nothing persists them.
pub struct DirectMemos {
    /// The digests of the files that direct mode hashes.
    pub file_digests: Arc<FileDigests>,
    /// The search lists of the compilers' `-E -v` runs (their built-in include folders).
    pub search_lists: Arc<SearchListMemo>,
}

/// What the storage did with direct entries since the start, and what direct mode did for the
/// compiles. The composition root adds them to the stats of the cache.
///
/// Each compile with direct mode on has one lookup outcome: a hit, or a miss with no entry, a
/// changed include, a refusal by a rule before the lookup ("not allowed"), or a fault. A
/// refusal also adds 1 to the count of its rule. A rule can also refuse the entry of a compile
/// after the preprocessor ran: that compile has its lookup outcome already, so the refusal adds
/// only to the count of its rule. With verify mode on, a found entry is a verify check (and
/// maybe a verify mismatch or a failed check), not a hit.
///
/// These counters are the one place where direct mode is counted: `slicecache stats` reads
/// them, and the sccache server reads them through `direct_stats` for `--show-stats` (review
/// WR-02).
#[derive(Clone, Debug, Default)]
pub struct DirectCounters(Arc<Counts>);

#[derive(Debug, Default)]
struct Counts {
    puts: AtomicU64,
    dropped: AtomicU64,
    hits: AtomicU64,
    misses_no_entry: AtomicU64,
    misses_changed: AtomicU64,
    misses_not_allowed: AtomicU64,
    misses_fault: AtomicU64,
    verify_checks: AtomicU64,
    verify_mismatches: AtomicU64,
    verify_failed: AtomicU64,
    remove_failed: AtomicU64,
    /// The refusals per rule.
    not_allowed: Mutex<BTreeMap<&'static str, u64>>,
}

impl DirectCounters {
    /// Direct entries that the store took.
    pub fn puts(&self) -> u64 {
        self.0.puts.load(Relaxed)
    }

    /// Direct entries that were never stored: their result was refused, the writer queue was
    /// full, the entry was longer than a get reads, or it did not have exactly one result.
    pub fn dropped(&self) -> u64 {
        self.0.dropped.load(Relaxed)
    }

    /// Compiles whose direct entry gave the result.
    pub fn hits(&self) -> u64 {
        self.0.hits.load(Relaxed)
    }

    /// Compiles that found no direct entry, or one that cannot be read.
    pub fn misses_no_entry(&self) -> u64 {
        self.0.misses_no_entry.load(Relaxed)
    }

    /// Compiles whose direct entry names an include that changed.
    pub fn misses_changed(&self) -> u64 {
        self.0.misses_changed.load(Relaxed)
    }

    /// Compiles that a rule kept from direct mode before the lookup.
    pub fn misses_not_allowed(&self) -> u64 {
        self.0.misses_not_allowed.load(Relaxed)
    }

    /// Compiles whose direct get had a fault.
    pub fn misses_fault(&self) -> u64 {
        self.0.misses_fault.load(Relaxed)
    }

    /// Compiles whose found direct entry verify mode checked against the preprocessor.
    pub fn verify_checks(&self) -> u64 {
        self.0.verify_checks.load(Relaxed)
    }

    /// Checks of verify mode whose entry gave another result than the preprocessor, with no
    /// input changed during the compile: a real key difference.
    pub fn verify_mismatches(&self) -> u64 {
        self.0.verify_mismatches.load(Relaxed)
    }

    /// Checks of verify mode that gave no answer: the preprocessor failed (an exit code, a
    /// signal, or it did not start), or an input changed during the compile.
    pub fn verify_failed(&self) -> u64 {
        self.0.verify_failed.load(Relaxed)
    }

    /// Removals of a wrong direct entry (verify mode) that the store did not take. Until a new
    /// entry of the key is written, the server answers a get of the key with no entry.
    pub fn remove_failed(&self) -> u64 {
        self.0.remove_failed.load(Relaxed)
    }

    /// The counts as `sccache --show-stats` shows them: a direct miss is any of the four
    /// misses, and a verify check is each found entry with verify mode on.
    pub fn direct_stats(&self) -> DirectStats {
        DirectStats {
            hits: self.hits(),
            misses: self.misses_no_entry()
                + self.misses_changed()
                + self.misses_not_allowed()
                + self.misses_fault(),
            verify_checks: self.verify_checks(),
            verify_mismatches: self.verify_mismatches(),
            verify_failed: self.verify_failed(),
        }
    }

    /// The refusals per rule, before the lookup and after the preprocessor.
    pub fn not_allowed(&self) -> BTreeMap<String, u64> {
        let rules = self.0.not_allowed.lock().unwrap_or_else(|e| e.into_inner());
        rules
            .iter()
            .map(|(rule, n)| ((*rule).to_owned(), *n))
            .collect()
    }

    /// Count what direct mode did for one compile (see the type doc).
    pub fn record(&self, outcome: DirectOutcome) {
        let counter = match outcome {
            DirectOutcome::Hit => &self.0.hits,
            DirectOutcome::NoEntry => &self.0.misses_no_entry,
            DirectOutcome::Changed => &self.0.misses_changed,
            DirectOutcome::Fault => &self.0.misses_fault,
            DirectOutcome::NotAllowed(rule) => {
                self.refused(rule);
                &self.0.misses_not_allowed
            }
            DirectOutcome::EntryRefused(rule) => return self.refused(rule),
            DirectOutcome::VerifyOk => &self.0.verify_checks,
            DirectOutcome::VerifyMismatch => {
                self.0.verify_mismatches.fetch_add(1, Relaxed);
                &self.0.verify_checks
            }
            DirectOutcome::VerifyFailed => {
                self.0.verify_failed.fetch_add(1, Relaxed);
                &self.0.verify_checks
            }
        };
        counter.fetch_add(1, Relaxed);
    }

    fn refused(&self, rule: &'static str) {
        let mut rules = self.0.not_allowed.lock().unwrap_or_else(|e| e.into_inner());
        *rules.entry(rule).or_default() += 1;
    }

    fn put(&self) {
        self.0.puts.fetch_add(1, Relaxed);
    }

    fn drop_some(&self, n: usize) {
        self.0.dropped.fetch_add(n as u64, Relaxed);
    }

    fn remove_lost(&self) {
        self.0.remove_failed.fetch_add(1, Relaxed);
    }
}

/// What the writer stores, in the order of the queue.
enum Write {
    /// A direct entry.
    Entry(String, Bytes),
    /// The removal of the direct entry of a key: a [`TOMBSTONE`] in its place.
    Removal(String),
}

/// The direct keys whose entry verify mode removed, while the store can still have the old
/// entry: its tombstone is in the queue, or the store did not take it. A get of such a key is
/// no entry. The writer and the storage share it.
#[derive(Clone, Default)]
struct Removed(Arc<Mutex<HashMap<String, Removal>>>);

#[derive(Default)]
struct Removal {
    /// Tombstones of the key in the queue.
    queued: usize,
    /// The last tombstone of the key that the writer ended was not stored.
    failed: bool,
}

impl Removed {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Removal>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn holds(&self, key: &str) -> bool {
        self.lock().contains_key(key)
    }

    fn queued(&self, key: &str) {
        self.lock().entry(key.to_owned()).or_default().queued += 1;
    }

    /// The writer ended a tombstone of `key`; `stored` says if the store took it.
    fn ended(&self, key: &str, stored: bool) {
        let mut removed = self.lock();
        if let Some(removal) = removed.get_mut(key) {
            removal.queued = removal.queued.saturating_sub(1);
            removal.failed = !stored;
            if removal.queued == 0 && stored {
                removed.remove(key);
            }
        }
    }

    /// The store took a new entry of `key`: an old entry is gone, unless a tombstone of the
    /// key is still in the queue.
    fn replaced(&self, key: &str) {
        let mut removed = self.lock();
        if removed.get(key).is_some_and(|removal| removal.queued == 0) {
            removed.remove(key);
        }
    }
}

/// A direct entry that waits for its result.
struct Pending {
    result_key: String,
    direct_key: String,
    bytes: Bytes,
}

pub struct SccacheStorage {
    cache: Arc<dyn Cache>,
    /// What `sccache --show-stats` says about the cache.
    location: Location,
    /// The folders that sccache cuts from paths, so that two worktrees can share entries.
    basedirs: Vec<Vec<u8>>,
    mode: CacheMode,
    direct: DirectMode,
    counters: DirectCounters,
    /// The direct entries that wait for their result, oldest first.
    pending: Mutex<VecDeque<Pending>>,
    /// To the writer task of the direct entries.
    writer: mpsc::UnboundedSender<Write>,
    /// The direct entries in the queue of the writer (not the removals).
    queued: Arc<AtomicUsize>,
    /// The keys whose entry was removed, while the store can still have it.
    removed: Removed,
    /// The memos of direct mode that the fork gets.
    memos: DirectMemos,
    /// The peer counts of the engine: `slicecache stats` reads the same handle.
    peers: PeerCounters,
    /// Runs at the drop. See [`at_end`](Self::at_end).
    at_end: Option<Box<dyn FnOnce() + Send + Sync>>,
}

/// The last user has gone: `at_end` runs.
impl Drop for SccacheStorage {
    fn drop(&mut self) {
        if let Some(at_end) = self.at_end.take() {
            at_end();
        }
    }
}

impl SccacheStorage {
    /// It starts the writer task of the direct entries, so call it inside a tokio runtime.
    // The composition root gives each part by name; a struct of them would only move the list.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cache: Arc<dyn Cache>,
        location: Location,
        basedirs: Vec<Vec<u8>>,
        mode: CacheMode,
        direct: DirectMode,
        counters: DirectCounters,
        memos: DirectMemos,
        peers: PeerCounters,
    ) -> Self {
        let (writer, queue) = mpsc::unbounded_channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let removed = Removed::default();
        tokio::spawn(write_direct_entries(Writer {
            cache: cache.clone(),
            queue,
            queued: queued.clone(),
            removed: removed.clone(),
            counters: counters.clone(),
        }));
        SccacheStorage {
            cache,
            location,
            basedirs,
            mode,
            direct,
            counters,
            pending: Mutex::default(),
            writer,
            queued,
            removed,
            memos,
            peers,
            at_end: None,
        }
    }

    /// Run `at_end` when this storage drops. The sccache server drops it when it ends: in the
    /// drop of its last service, which drops the storage before the count that the server waits
    /// for. So the server does not drop its runtime until `at_end` returns, and the tasks of the
    /// runtime still run meanwhile. The cache inside drops later: the writer task of the direct
    /// entries keeps it, and can end after the server has begun to drop its runtime. When the
    /// server ends after its 10 s wait for its clients instead, a client still has the storage,
    /// and `at_end` runs only with the runtime's drop.
    pub fn at_end(mut self, at_end: impl FnOnce() + Send + Sync + 'static) -> Self {
        self.at_end = Some(Box::new(at_end));
        self
    }

    /// All bytes of an entry. They are read before sccache writes its first output file, because
    /// a fault after that could not become a miss.
    async fn load(&self, form: &str, key: &str) -> anyhow::Result<Option<Bytes>> {
        self.load_at_most(form, key, u64::MAX).await
    }

    /// As [`Self::load`], but an entry longer than `limit` is not read: a miss.
    async fn load_at_most(
        &self,
        form: &str,
        key: &str,
        limit: u64,
    ) -> anyhow::Result<Option<Bytes>> {
        let Some(hit) = self.cache.get(&entry_key(form, key)?).await else {
            return Ok(None);
        };
        if hit.len > limit {
            tracing::debug!("the entry {key} of {form} is longer than {limit} bytes: a miss");
            return Ok(None);
        }
        let mut bytes = BytesMut::with_capacity(usize::try_from(hit.len)?);
        let mut body = hit.body;
        while let Some(piece) = body.try_next().await? {
            bytes.extend_from_slice(&piece);
        }
        Ok(Some(bytes.freeze()))
    }

    async fn save(&self, form: &str, key: &str, bytes: Bytes) -> anyhow::Result<Saved> {
        match put(self.cache.as_ref(), form, key, bytes).await {
            Ok(()) => Ok(Saved::Stored),
            // A full cache is no fault. An error would be one in the statistics of sccache.
            Err(Error::Full) => Ok(Saved::Refused),
            Err(e) => Err(e.into()),
        }
    }

    /// The pending direct entries of the result `key`, which is stored now: to the writer.
    fn flush(&self, key: &str) {
        for entry in self.take_pending(key) {
            if self.queued.fetch_add(1, Relaxed) >= WRITER_QUEUE {
                self.queued.fetch_sub(1, Relaxed);
                tracing::debug!("a direct entry is dropped: the writer has too many");
                self.counters.drop_some(1);
                continue;
            }
            if self
                .writer
                .send(Write::Entry(entry.direct_key, entry.bytes))
                .is_err()
            {
                self.queued.fetch_sub(1, Relaxed);
                self.counters.drop_some(1);
            }
        }
    }

    /// The store refused the result `key`, so its pending direct entries go.
    fn drop_pending(&self, key: &str) {
        let dropped = self.take_pending(key).len();
        self.counters.drop_some(dropped);
    }

    fn take_pending(&self, key: &str) -> Vec<Pending> {
        self.take_pending_where(|p| p.result_key == key)
    }

    fn take_pending_where(&self, taken: impl Fn(&Pending) -> bool) -> Vec<Pending> {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if pending.is_empty() {
            return Vec::new();
        }
        let (taken, kept): (VecDeque<_>, VecDeque<_>) = pending.drain(..).partition(taken);
        *pending = kept;
        taken.into()
    }
}

/// What the store did with a put.
enum Saved {
    Stored,
    /// The store is full.
    Refused,
}

async fn put(cache: &dyn Cache, form: &str, key: &str, mut bytes: Bytes) -> Result<()> {
    let len = Some(bytes.len() as u64);
    let pieces = std::iter::from_fn(move || {
        let piece = bytes.split_to(bytes.len().min(PIECE));
        (!piece.is_empty()).then_some(Ok(piece))
    });
    let body = stream::iter(pieces).boxed();
    cache.put(&entry_key(form, key)?, len, body).await
}

/// The writer task and what it shares with the storage.
struct Writer {
    cache: Arc<dyn Cache>,
    queue: mpsc::UnboundedReceiver<Write>,
    queued: Arc<AtomicUsize>,
    removed: Removed,
    counters: DirectCounters,
}

/// The writer task: it stores the direct entries and the removals one at a time, in the order
/// of the queue, until the storage is dropped.
async fn write_direct_entries(mut w: Writer) {
    while let Some(write) = w.queue.recv().await {
        match write {
            Write::Entry(key, bytes) => {
                w.queued.fetch_sub(1, Relaxed);
                match put(w.cache.as_ref(), DIRECT_NAMESPACE, &key, bytes).await {
                    Ok(()) => {
                        w.removed.replaced(&key);
                        w.counters.put();
                    }
                    Err(e) => {
                        tracing::warn!("a direct entry was not stored: {e}");
                        w.counters.drop_some(1);
                    }
                }
            }
            Write::Removal(key) => {
                let tombstone = Bytes::from_static(TOMBSTONE);
                let stored = put(w.cache.as_ref(), DIRECT_NAMESPACE, &key, tombstone).await;
                if let Err(e) = &stored {
                    tracing::warn!("a wrong direct entry was not removed: {key}: {e}");
                    w.counters.remove_lost();
                }
                w.removed.ended(&key, stored.is_ok());
            }
        }
    }
}

fn entry_key(form: &str, key: &str) -> Result<EntryKey> {
    EntryKey::new(Namespace::parse(form)?, key.as_bytes().to_vec())
}

#[async_trait]
impl CacheStorage for SccacheStorage {
    async fn get(&self, key: &str) -> anyhow::Result<Lookup> {
        Ok(match self.load(PLAIN, key).await? {
            Some(bytes) => {
                // A direct miss and then a hit of the preprocessed key never calls put.
                self.flush(key);
                Lookup::Hit(CacheRead::from_plain(Cursor::new(bytes))?)
            }
            None => Lookup::Miss,
        })
    }

    async fn check(&self) -> anyhow::Result<CacheMode> {
        Ok(self.mode)
    }

    fn plain_entries(&self) -> bool {
        true
    }

    async fn put(&self, key: &str, entry: CacheWrite) -> anyhow::Result<Duration> {
        match self.save(PLAIN, key, entry.finish()?.into()).await? {
            Saved::Stored => self.flush(key),
            Saved::Refused => self.drop_pending(key),
        }
        Ok(Duration::ZERO) // sccache measures the time itself
    }

    // The client-side mode of sccache uses these two. slicecache does not use that mode, so they
    // do not flush direct entries: direct mode works with the server-side storage only.
    async fn get_raw(&self, key: &str) -> anyhow::Result<Option<Bytes>> {
        self.load(ZSTD, key).await
    }

    async fn put_raw(&self, key: &str, data: Bytes) -> anyhow::Result<Duration> {
        self.save(ZSTD, key, data).await?;
        Ok(Duration::ZERO)
    }

    fn location(&self) -> String {
        (self.location)()
    }

    fn cache_type_name(&self) -> &'static str {
        "slicecache"
    }

    async fn current_size(&self) -> anyhow::Result<Option<u64>> {
        // sccache shows no statistics at all when this is an error.
        Ok(self.cache.stats().await.ok().map(|stats| stats.disk_bytes))
    }

    async fn max_size(&self) -> anyhow::Result<Option<u64>> {
        Ok(None)
    }

    fn basedirs(&self) -> &[Vec<u8>] {
        &self.basedirs
    }

    /// The counts of the handle that the engine adds to, so `sccache --show-stats` and
    /// `slicecache stats` show the same peer faults.
    fn peer_stats(&self) -> Option<PeerStats> {
        let peers = &self.peers;
        Some(PeerStats {
            timeouts: peers.timeouts(),
            faults: peers.faults(),
            skipped: peers.skipped(),
            switches: peers.switches(),
        })
    }
}

#[async_trait]
impl PreprocessorCacheStorage for SccacheStorage {
    fn preprocessor_cache_mode_config(&self) -> PreprocessorCacheModeConfig {
        if self.direct.on {
            PreprocessorCacheModeConfig {
                verify: self.direct.verify,
                ..PreprocessorCacheModeConfig::activated()
            }
        } else {
            PreprocessorCacheModeConfig::default()
        }
    }

    fn file_digests(&self) -> Option<&FileDigests> {
        Some(&self.memos.file_digests)
    }

    fn search_lists(&self) -> Option<&SearchListMemo> {
        Some(&self.memos.search_lists)
    }

    fn record_direct(&self, outcome: DirectOutcome) {
        self.counters.record(outcome);
    }

    fn direct_stats(&self) -> Option<DirectStats> {
        Some(self.counters.direct_stats())
    }

    /// An error here (the body cannot be read) goes to sccache, which makes it a miss.
    async fn get_preprocessor_cache_entry(
        &self,
        key: &str,
    ) -> anyhow::Result<Option<Box<dyn ReadSeek>>> {
        if self.removed.holds(key) {
            return Ok(None);
        }
        let bytes = self
            .load_at_most(DIRECT_NAMESPACE, key, MAX_DIRECT_ENTRY)
            .await?;
        let bytes = bytes.filter(|bytes| bytes != TOMBSTONE);
        Ok(bytes.map(|bytes| Box::new(Cursor::new(bytes)) as Box<dyn ReadSeek>))
    }

    /// Verify mode found that the entry of `key` gives a wrong result. A tombstone goes to the
    /// writer, so a new entry of the key that the compile puts later is written after it. A
    /// pending entry of the key goes too: its result would bring the wrong entry back. Until
    /// the store took the tombstone, or a new entry of the key, a get of the key is no entry.
    fn remove_preprocessor_cache_entry(&self, key: &str) {
        let dropped = self.take_pending_where(|p| p.direct_key == key).len();
        self.counters.drop_some(dropped);
        self.removed.queued(key);
        if self.writer.send(Write::Removal(key.to_owned())).is_err() {
            tracing::warn!("a wrong direct entry is not removed: {key}: the writer stopped");
            self.counters.remove_lost();
        }
    }

    /// An input of the compile changed while it ran, so its result is not stored (review
    /// CR-01): its pending entry goes. A stored entry of the key stays, because it can be right.
    fn withdraw_preprocessor_cache_entry(&self, key: &str, result_key: &str) {
        let withdrawn =
            self.take_pending_where(|p| p.direct_key == key && p.result_key == result_key);
        self.counters.drop_some(withdrawn.len());
    }

    /// No store I/O: the entry waits in the pending map until its result is stored. The fork
    /// makes each entry with one result (review IN-04); an entry with none or with more would
    /// be written when its first result is stored, maybe before the others, so it is dropped.
    /// So is an entry that a get would not read (review IN-03).
    async fn put_preprocessor_cache_entry(
        &self,
        key: &str,
        entry: PreprocessorCacheEntry,
    ) -> anyhow::Result<()> {
        let mut result_keys = entry.result_keys();
        let (Some(result_key), None) = (result_keys.next(), result_keys.next()) else {
            tracing::debug!("a direct entry without exactly one result is not written: {key}");
            self.counters.drop_some(1);
            return Ok(());
        };
        let mut bytes = Vec::new();
        if let Err(e) = entry.serialize_to(&mut bytes) {
            tracing::debug!("a direct entry cannot be written: {e}");
            return Ok(());
        }
        if bytes.len() as u64 > MAX_DIRECT_ENTRY {
            tracing::debug!(
                "a direct entry of {} bytes is not written: {key}",
                bytes.len()
            );
            self.counters.drop_some(1);
            return Ok(());
        }
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if pending.len() >= PENDING_BOUND {
            // Its result never came, for example because the compile failed.
            pending.pop_front();
            self.counters.drop_some(1);
        }
        pending.push_back(Pending {
            result_key: result_key.to_owned(),
            direct_key: key.to_owned(),
            bytes: Bytes::from(bytes),
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sccache::FileClock;
    use std::collections::HashMap;
    use std::sync::atomic::AtomicBool;
    use tokio::sync::{Semaphore, watch};

    /// One put that the fake took: (namespace, key, bytes).
    type Put = (String, String, Bytes);

    /// A cache in memory, with hooks for faults.
    struct Fake {
        entries: Mutex<HashMap<EntryKey, Bytes>>,
        /// Each put that the fake took, in order. A test waits on it.
        puts: watch::Sender<Vec<Put>>,
        /// Each get and put that reached the fake.
        calls: AtomicU64,
        /// A put of a result entry gets `Error::Full`.
        refuse_results: AtomicBool,
        /// The body of a get fails after the length.
        broken_bodies: AtomicBool,
        /// A put of a direct entry or a tombstone fails.
        failed_direct: AtomicBool,
        /// A put of a direct entry waits for a permit.
        gate: Semaphore,
    }

    impl Fake {
        fn new(gate_permits: usize) -> Arc<Fake> {
            Arc::new(Fake {
                entries: Mutex::default(),
                puts: watch::Sender::new(Vec::new()),
                calls: AtomicU64::new(0),
                refuse_results: AtomicBool::new(false),
                broken_bodies: AtomicBool::new(false),
                failed_direct: AtomicBool::new(false),
                gate: Semaphore::new(gate_permits),
            })
        }

        /// No gate: each direct put goes through.
        fn open() -> Arc<Fake> {
            Fake::new(Semaphore::MAX_PERMITS)
        }

        /// Wait until the fake took `n` puts, and return them.
        async fn wait_puts(&self, n: usize) -> Vec<Put> {
            let mut puts = self.puts.subscribe();
            let puts = puts.wait_for(|puts| puts.len() >= n).await.unwrap();
            puts.clone()
        }

        fn direct_puts(&self) -> Vec<Put> {
            let puts = self.puts.borrow();
            let direct = puts.iter().filter(|(ns, _, _)| ns == DIRECT_NAMESPACE);
            direct.cloned().collect()
        }

        fn insert(&self, form: &str, key: &str, bytes: Bytes) {
            let key = entry_key(form, key).unwrap();
            self.entries.lock().unwrap().insert(key, bytes);
        }
    }

    #[async_trait]
    impl Cache for Fake {
        async fn get(&self, key: &EntryKey) -> Option<slicecache_api::Hit> {
            self.calls.fetch_add(1, Relaxed);
            let bytes = self.entries.lock().unwrap().get(key).cloned()?;
            let len = bytes.len() as u64;
            let body: Vec<std::io::Result<Bytes>> = if self.broken_bodies.load(Relaxed) {
                vec![Err(std::io::Error::other("the disk cannot read it"))]
            } else {
                vec![Ok(bytes)]
            };
            let body = stream::iter(body).boxed();
            Some(slicecache_api::Hit { len, body })
        }

        async fn put(
            &self,
            key: &EntryKey,
            _len: Option<u64>,
            body: slicecache_api::BodyStream,
        ) -> Result<()> {
            self.calls.fetch_add(1, Relaxed);
            let ns = key.namespace().as_str().to_owned();
            if ns == PLAIN && self.refuse_results.load(Relaxed) {
                return Err(Error::Full);
            }
            if ns == DIRECT_NAMESPACE {
                self.gate.acquire().await.unwrap().forget();
                if self.failed_direct.load(Relaxed) {
                    return Err(Error::Unavailable("the disk is gone".to_owned()));
                }
            }
            let pieces: Vec<Bytes> = body.try_collect().await.unwrap();
            let bytes = Bytes::from(pieces.concat());
            self.entries
                .lock()
                .unwrap()
                .insert(key.clone(), bytes.clone());
            let name = String::from_utf8(key.key().to_vec()).unwrap();
            self.puts.send_modify(|puts| puts.push((ns, name, bytes)));
            Ok(())
        }

        async fn stats(&self) -> Result<slicecache_api::Stats> {
            Ok(slicecache_api::Stats::default())
        }
    }

    fn storage(fake: &Arc<Fake>) -> (SccacheStorage, DirectCounters) {
        storage_with(
            fake,
            Arc::new(FileDigests::new(10, Arc::new(StoppedClock))),
            Arc::new(SearchListMemo::new(10)),
        )
    }

    /// As [`storage`], with the digest memo `file_digests` and the search-list memo
    /// `search_lists`.
    fn storage_with(
        fake: &Arc<Fake>,
        file_digests: Arc<FileDigests>,
        search_lists: Arc<SearchListMemo>,
    ) -> (SccacheStorage, DirectCounters) {
        let counters = DirectCounters::default();
        let storage = SccacheStorage::new(
            fake.clone(),
            Box::new(String::new),
            Vec::new(),
            CacheMode::ReadWrite,
            DirectMode {
                on: true,
                verify: false,
            },
            counters.clone(),
            DirectMemos {
                file_digests,
                search_lists,
            },
            PeerCounters::default(),
        );
        (storage, counters)
    }

    /// A file clock that stays at the epoch: no file is old enough to be remembered.
    struct StoppedClock;

    impl FileClock for StoppedClock {
        fn now(&self) -> std::time::SystemTime {
            std::time::SystemTime::UNIX_EPOCH
        }
    }

    /// The memo that the composition root makes is the one the fork gets.
    #[tokio::test]
    async fn the_storage_gives_the_injected_digest_memo() {
        let fake = Fake::open();
        let digests = Arc::new(FileDigests::new(10, Arc::new(StoppedClock)));
        let lists = Arc::new(SearchListMemo::new(10));
        let (storage, _) = storage_with(&fake, digests.clone(), lists);
        let given = storage.file_digests().expect("the storage gives its memo");
        assert!(std::ptr::eq(given, Arc::as_ptr(&digests)));
    }

    /// The search-list memo that the composition root makes is the one the fork gets.
    #[tokio::test]
    async fn the_storage_gives_the_injected_search_list_memo() {
        let fake = Fake::open();
        let digests = Arc::new(FileDigests::new(10, Arc::new(StoppedClock)));
        let lists = Arc::new(SearchListMemo::new(10));
        let (storage, _) = storage_with(&fake, digests, lists.clone());
        let given = storage.search_lists().expect("the storage gives its memo");
        assert!(std::ptr::eq(given, Arc::as_ptr(&lists)));
    }

    /// A direct entry that names the result `result_key`.
    fn direct_entry(result_key: &str) -> PreprocessorCacheEntry {
        let mut entry = PreprocessorCacheEntry::new();
        let files: [(String, std::path::PathBuf); 0] = [];
        entry.add_result(result_key, files, &[], &[], None);
        entry
    }

    fn bytes_of(entry: &PreprocessorCacheEntry) -> Bytes {
        let mut bytes = Vec::new();
        entry.serialize_to(&mut bytes).unwrap();
        Bytes::from(bytes)
    }

    /// A result entry as sccache stores it.
    fn result() -> CacheWrite {
        CacheWrite::new().plain(true)
    }

    /// Wait until the writer counted `n` direct puts. The writer counts after the put of the fake
    /// returns, so the fake can show a put a moment before the count.
    async fn wait_counted(counters: &DirectCounters, n: u64) {
        while counters.puts() < n {
            tokio::task::yield_now().await;
        }
    }

    /// Guard: Task 1 made this pass. A direct hit must never name a result that is not there.
    #[tokio::test]
    async fn a_direct_entry_waits_for_its_result() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        let entry = direct_entry("r1");
        let bytes = bytes_of(&entry);
        storage
            .put_preprocessor_cache_entry("d1", entry)
            .await
            .unwrap();
        assert!(
            fake.puts.borrow().is_empty(),
            "the direct entry went before its result"
        );

        storage.put("r1", result()).await.unwrap();
        let puts = fake.wait_puts(2).await;
        assert_eq!(puts[0].0, PLAIN);
        assert_eq!(
            puts[1],
            (DIRECT_NAMESPACE.to_owned(), "d1".to_owned(), bytes)
        );
        wait_counted(&counters, 1).await;
    }

    /// Guard: Task 1 made this pass. A refused result must not leave a direct entry that names
    /// it.
    #[tokio::test]
    async fn a_refused_result_drops_its_direct_entry() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        storage
            .put_preprocessor_cache_entry("d1", direct_entry("r1"))
            .await
            .unwrap();
        fake.refuse_results.store(true, Relaxed);
        storage.put("r1", result()).await.unwrap();
        assert_eq!(counters.dropped(), 1);

        // The writer stores in order: a later direct entry that comes through shows that the
        // dropped one never reached the writer.
        fake.refuse_results.store(false, Relaxed);
        storage
            .put_preprocessor_cache_entry("d2", direct_entry("r2"))
            .await
            .unwrap();
        storage.put("r2", result()).await.unwrap();
        fake.wait_puts(2).await;
        wait_counted(&counters, 1).await;
        let names: Vec<String> = fake.direct_puts().into_iter().map(|p| p.1).collect();
        assert_eq!(names, ["d2"]);
    }

    /// Guard: Task 1 made this pass. A direct miss and then a hit of the preprocessed key never
    /// calls put, so the get stores the direct entry.
    #[tokio::test]
    async fn a_get_hit_of_the_result_flushes_its_direct_entry() {
        let fake = Fake::open();
        let finished = Bytes::from(result().finish().unwrap());
        fake.insert(PLAIN, "r1", finished);
        let (storage, counters) = storage(&fake);
        storage
            .put_preprocessor_cache_entry("d1", direct_entry("r1"))
            .await
            .unwrap();
        assert!(matches!(storage.get("r1").await.unwrap(), Lookup::Hit(_)));
        let puts = fake.wait_puts(1).await;
        assert_eq!(
            (puts[0].0.as_str(), puts[0].1.as_str()),
            (DIRECT_NAMESPACE, "d1")
        );
        wait_counted(&counters, 1).await;
    }

    /// Guard: Task 1 made this pass. The compile must never wait for the store of a direct entry.
    #[tokio::test]
    async fn the_put_of_a_result_does_not_wait_for_the_direct_put() {
        let fake = Fake::new(0); // the gate holds each direct put
        let (storage, counters) = storage(&fake);
        storage
            .put_preprocessor_cache_entry("d1", direct_entry("r1"))
            .await
            .unwrap();
        // This returns while the gate holds the direct put.
        storage.put("r1", result()).await.unwrap();
        assert_eq!(counters.puts(), 0);
        assert!(fake.direct_puts().is_empty());

        fake.gate.add_permits(1);
        fake.wait_puts(2).await;
        wait_counted(&counters, 1).await;
        assert_eq!(counters.puts(), 1);
    }

    /// Guard: Task 1 made this pass. One writer keeps the order, so the newer entry of a key is
    /// the one that stays.
    #[tokio::test]
    async fn direct_puts_keep_their_order() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        let (a, b) = (direct_entry("ra"), direct_entry("rb"));
        let b_bytes = bytes_of(&b);
        storage.put_preprocessor_cache_entry("d", a).await.unwrap();
        storage.put_preprocessor_cache_entry("d", b).await.unwrap();
        storage.put("ra", result()).await.unwrap();
        storage.put("rb", result()).await.unwrap();
        fake.wait_puts(4).await;
        wait_counted(&counters, 2).await;
        let last = fake.direct_puts().pop().unwrap();
        assert_eq!(last.2, b_bytes);
        let stored = fake.entries.lock().unwrap();
        let stored = stored.get(&entry_key(DIRECT_NAMESPACE, "d").unwrap());
        assert_eq!(stored, Some(&b_bytes));
    }

    /// Entries whose result never comes (a failed compile) must not grow the map without end.
    #[tokio::test]
    async fn the_pending_map_is_bounded() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        for n in 0..=PENDING_BOUND {
            let entry = direct_entry(&format!("r{n}"));
            storage
                .put_preprocessor_cache_entry(&format!("d{n}"), entry)
                .await
                .unwrap();
        }
        assert_eq!(counters.dropped(), 1, "the oldest entry goes");
        assert_eq!(
            fake.calls.load(Relaxed),
            0,
            "a pending entry makes no store call"
        );

        // The oldest is gone: its result flushes nothing. The next one is still there.
        storage.put("r0", result()).await.unwrap();
        storage.put("r1", result()).await.unwrap();
        fake.wait_puts(3).await;
        wait_counted(&counters, 1).await;
        let names: Vec<String> = fake.direct_puts().into_iter().map(|p| p.1).collect();
        assert_eq!(names, ["d1"]);
    }

    /// A fault is a miss in sccache, so the get gives it as an error. An entry over the length
    /// limit is not read at all.
    #[tokio::test]
    async fn a_body_fault_of_the_direct_get_is_an_error_and_a_long_entry_is_a_miss() {
        let fake = Fake::open();
        let (storage, _) = storage(&fake);
        fake.insert(DIRECT_NAMESPACE, "d1", Bytes::from_static(b"entry"));
        fake.broken_bodies.store(true, Relaxed);
        assert!(storage.get_preprocessor_cache_entry("d1").await.is_err());

        fake.broken_bodies.store(false, Relaxed);
        let long = usize::try_from(MAX_DIRECT_ENTRY).unwrap() + 1;
        fake.insert(DIRECT_NAMESPACE, "d2", Bytes::from(vec![0; long]));
        let got = storage.get_preprocessor_cache_entry("d2").await.unwrap();
        assert!(got.is_none(), "a long entry must be a miss");
        let at_limit = usize::try_from(MAX_DIRECT_ENTRY).unwrap();
        fake.insert(DIRECT_NAMESPACE, "d3", Bytes::from(vec![0; at_limit]));
        assert!(
            storage
                .get_preprocessor_cache_entry("d3")
                .await
                .unwrap()
                .is_some()
        );
    }

    /// Store a direct entry `d9` through the writer and wait for it: the writer keeps the
    /// order, so what was queued before it is stored too.
    async fn after_the_writer(fake: &Fake, storage: &SccacheStorage) {
        storage
            .put_preprocessor_cache_entry("d9", direct_entry("r9"))
            .await
            .unwrap();
        storage.put("r9", result()).await.unwrap();
        let mut puts = fake.puts.subscribe();
        let done = |puts: &Vec<Put>| puts.iter().any(|put| put.1 == "d9");
        puts.wait_for(done).await.unwrap();
    }

    /// D-03: verify mode removes a wrong direct entry. The store has no delete, so a tombstone
    /// takes its place, and a get of it is no entry. The tombstone is not a direct put.
    #[tokio::test]
    async fn a_removed_direct_entry_reads_as_no_entry() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        fake.insert(DIRECT_NAMESPACE, "d1", bytes_of(&direct_entry("r1")));
        let got = storage.get_preprocessor_cache_entry("d1").await.unwrap();
        assert!(got.is_some(), "the positive control");

        storage.remove_preprocessor_cache_entry("d1");
        after_the_writer(&fake, &storage).await;
        let got = storage.get_preprocessor_cache_entry("d1").await.unwrap();
        assert!(got.is_none(), "a removed entry must read as no entry");
        wait_counted(&counters, 1).await;
        assert_eq!(counters.puts(), 1, "only d9 is a direct put");
        assert_eq!(counters.dropped(), 0);
    }

    /// D-03, research pitfall 4: the new entry that the compile puts after the remove is the
    /// last one written, so it stays and a get finds it.
    #[tokio::test]
    async fn the_remove_comes_before_the_new_entry() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        let new = direct_entry("r2");
        let new_bytes = bytes_of(&new);
        storage.remove_preprocessor_cache_entry("d");
        storage
            .put_preprocessor_cache_entry("d", new)
            .await
            .unwrap();
        storage.put("r2", result()).await.unwrap();
        let mut puts = fake.puts.subscribe();
        let stored = |puts: &Vec<Put>| puts.iter().any(|put| put.2 == new_bytes);
        let puts = puts.wait_for(stored).await.unwrap().clone();
        let direct: Vec<_> = puts
            .iter()
            .filter(|put| put.0 == DIRECT_NAMESPACE)
            .collect();
        assert_eq!(
            direct.len(),
            2,
            "the tombstone and the new entry: {direct:?}"
        );
        assert_eq!(
            direct[1].2, new_bytes,
            "the new entry is the last one written"
        );
        let got = storage.get_preprocessor_cache_entry("d").await.unwrap();
        assert!(got.is_some(), "the new entry is found");
        wait_counted(&counters, 1).await;
        assert_eq!(counters.puts(), 1);
    }

    /// A pending entry of the removed key, put before the remove, would bring the wrong entry
    /// back once its result is stored, so the remove drops it.
    #[tokio::test]
    async fn a_remove_drops_a_pending_entry_of_its_key() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        storage
            .put_preprocessor_cache_entry("d1", direct_entry("r1"))
            .await
            .unwrap();
        storage.remove_preprocessor_cache_entry("d1");
        storage.put("r1", result()).await.unwrap();
        after_the_writer(&fake, &storage).await;
        let got = storage.get_preprocessor_cache_entry("d1").await.unwrap();
        assert!(got.is_none(), "the old pending entry must not come back");
        assert_eq!(counters.dropped(), 1);
    }

    /// CR-01: the entry of a compile whose input changed while it ran never reaches the store,
    /// also when its result is stored later by another compile. A stored entry of the key and a
    /// pending entry of the key for another result stay.
    #[tokio::test]
    async fn a_withdrawn_entry_is_never_written() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        let old = direct_entry("r0");
        fake.insert(DIRECT_NAMESPACE, "d1", bytes_of(&old));
        storage
            .put_preprocessor_cache_entry("d1", direct_entry("r1"))
            .await
            .unwrap();
        storage
            .put_preprocessor_cache_entry("d1", direct_entry("r2"))
            .await
            .unwrap();
        storage.withdraw_preprocessor_cache_entry("d1", "r1");
        assert_eq!(counters.dropped(), 1);

        storage.put("r1", result()).await.unwrap();
        let got = storage.get_preprocessor_cache_entry("d1").await.unwrap();
        assert!(got.is_some(), "the stored entry of the key stays");
        storage.put("r2", result()).await.unwrap();
        after_the_writer(&fake, &storage).await;
        let direct: Vec<Bytes> = fake.direct_puts().into_iter().map(|p| p.2).collect();
        assert_eq!(
            direct,
            [bytes_of(&direct_entry("r2")), bytes_of(&direct_entry("r9"))],
            "only the entry for r2 and the d9 of the helper are written"
        );
    }

    /// WR-06: a removal is never lost to a full writer queue. While its tombstone waits, a get
    /// of the key is no entry; then the store holds the tombstone.
    #[tokio::test]
    async fn a_full_queue_keeps_the_removal() {
        let fake = Fake::new(0); // the gate holds each direct put
        let (storage, counters) = storage(&fake);
        fake.insert(DIRECT_NAMESPACE, "old", bytes_of(&direct_entry("r0")));
        let got = storage.get_preprocessor_cache_entry("old").await.unwrap();
        assert!(got.is_some(), "the positive control");
        // The writer holds one entry at the gate, and the queue gets WRITER_QUEUE more.
        for n in 0..=WRITER_QUEUE {
            let entry = direct_entry(&format!("r{n}"));
            storage
                .put_preprocessor_cache_entry(&format!("d{n}"), entry)
                .await
                .unwrap();
            storage.put(&format!("r{n}"), result()).await.unwrap();
        }
        storage
            .put_preprocessor_cache_entry("over", direct_entry("rover"))
            .await
            .unwrap();
        storage.put("rover", result()).await.unwrap();
        assert!(counters.dropped() >= 1, "the queue is full");

        storage.remove_preprocessor_cache_entry("old");
        let got = storage.get_preprocessor_cache_entry("old").await.unwrap();
        assert!(
            got.is_none(),
            "a removed entry is no entry while its tombstone waits"
        );

        fake.gate.add_permits(Semaphore::MAX_PERMITS / 2);
        let tombstone = (
            DIRECT_NAMESPACE.to_owned(),
            "old".to_owned(),
            Bytes::from_static(TOMBSTONE),
        );
        let mut puts = fake.puts.subscribe();
        puts.wait_for(|puts| puts.contains(&tombstone))
            .await
            .unwrap();
        let got = storage.get_preprocessor_cache_entry("old").await.unwrap();
        assert!(got.is_none());
        assert_eq!(counters.remove_failed(), 0);
    }

    /// WR-06: a tombstone that the store does not take is counted, and the server keeps the
    /// key as removed until a new entry of the key is stored.
    #[tokio::test]
    async fn a_failed_removal_is_counted_and_the_entry_stays_hidden() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        fake.insert(DIRECT_NAMESPACE, "d1", bytes_of(&direct_entry("r1")));
        fake.failed_direct.store(true, Relaxed);
        storage.remove_preprocessor_cache_entry("d1");
        // The writer keeps the order: once the entry after the tombstone failed too, the
        // tombstone was tried.
        storage
            .put_preprocessor_cache_entry("d2", direct_entry("r5"))
            .await
            .unwrap();
        storage.put("r5", result()).await.unwrap();
        while counters.dropped() < 1 {
            tokio::task::yield_now().await;
        }
        assert_eq!(counters.remove_failed(), 1, "the lost removal is counted");
        let got = storage.get_preprocessor_cache_entry("d1").await.unwrap();
        assert!(
            got.is_none(),
            "the wrong entry is still in the store, but hidden"
        );

        fake.failed_direct.store(false, Relaxed);
        let new = direct_entry("r2");
        let new_bytes = bytes_of(&new);
        storage
            .put_preprocessor_cache_entry("d1", new)
            .await
            .unwrap();
        storage.put("r2", result()).await.unwrap();
        wait_counted(&counters, 1).await;
        let got = storage.get_preprocessor_cache_entry("d1").await.unwrap();
        use std::io::Read as _;
        let mut found = Vec::new();
        got.expect("the new entry is found")
            .read_to_end(&mut found)
            .unwrap();
        assert_eq!(found, new_bytes);
        assert_eq!(counters.remove_failed(), 1);
    }

    /// IN-03: an entry over the length that a get reads is never written: it would only cost
    /// the writer and the store.
    #[tokio::test]
    async fn an_entry_too_long_to_read_is_not_written() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        let dir = tempfile::TempDir::new().unwrap();
        let header = dir.path().join("h.h");
        std::fs::write(&header, "int h;\n").unwrap();
        let digest = "x".repeat(usize::try_from(MAX_DIRECT_ENTRY).unwrap());
        let mut long = PreprocessorCacheEntry::new();
        long.add_result("r1", [(digest, header)], &[], &[], None);
        storage
            .put_preprocessor_cache_entry("d1", long)
            .await
            .unwrap();
        storage.put("r1", result()).await.unwrap();
        assert_eq!(counters.dropped(), 1);
        after_the_writer(&fake, &storage).await;
        let names: Vec<String> = fake.direct_puts().into_iter().map(|p| p.1).collect();
        assert_eq!(names, ["d9"], "only the entry of the helper is written");
    }

    /// IN-04: the fork makes each entry with one result. An entry with none or with more would
    /// be written when its first result is stored, maybe before the others, so it is not
    /// written, and it counts as dropped.
    #[tokio::test]
    async fn an_entry_without_exactly_one_result_is_not_written() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        let mut two = direct_entry("r1");
        let files: [(String, std::path::PathBuf); 0] = [];
        two.add_result("r2", files, &[], &[], None);
        assert_eq!(two.result_keys().count(), 2);
        storage
            .put_preprocessor_cache_entry("d1", two)
            .await
            .unwrap();
        let none = PreprocessorCacheEntry::new();
        storage
            .put_preprocessor_cache_entry("d2", none)
            .await
            .unwrap();
        assert_eq!(counters.dropped(), 2);
        storage.put("r1", result()).await.unwrap();
        after_the_writer(&fake, &storage).await;
        let names: Vec<String> = fake.direct_puts().into_iter().map(|p| p.1).collect();
        assert_eq!(names, ["d9"], "only the entry of the helper is written");
    }

    /// The fork gets verify mode only with direct mode on.
    #[tokio::test]
    async fn the_config_carries_verify() {
        let fake = Fake::open();
        let config = |on, verify| {
            let storage = SccacheStorage::new(
                fake.clone(),
                Box::new(String::new),
                Vec::new(),
                CacheMode::ReadWrite,
                DirectMode { on, verify },
                DirectCounters::default(),
                DirectMemos {
                    file_digests: Arc::new(FileDigests::new(10, Arc::new(StoppedClock))),
                    search_lists: Arc::new(SearchListMemo::new(10)),
                },
                PeerCounters::default(),
            );
            storage.preprocessor_cache_mode_config()
        };
        let on = config(true, true);
        assert!(on.use_preprocessor_cache_mode && on.verify);
        assert!(!config(true, false).verify);
        let off = config(false, true);
        assert!(!off.use_preprocessor_cache_mode && !off.verify);
    }

    /// The storage reads the peer counts from the handle that the engine adds to (a clone).
    #[tokio::test]
    async fn peer_stats_read_the_shared_counters() {
        let fake = Fake::open();
        let peers = PeerCounters::default();
        let storage = SccacheStorage::new(
            fake.clone(),
            Box::new(String::new),
            Vec::new(),
            CacheMode::ReadWrite,
            DirectMode {
                on: false,
                verify: false,
            },
            DirectCounters::default(),
            DirectMemos {
                file_digests: Arc::new(FileDigests::new(10, Arc::new(StoppedClock))),
                search_lists: Arc::new(SearchListMemo::new(10)),
            },
            peers.clone(),
        );
        let engine = peers.clone();
        engine.add_timeout();
        engine.add_timeout();
        engine.add_skipped();
        assert_eq!(
            CacheStorage::peer_stats(&storage),
            Some(PeerStats {
                timeouts: 2,
                faults: 0,
                skipped: 1,
                switches: 0,
            })
        );
    }

    /// Verify mode: each check adds 1 to the checks, and a mismatch adds 1 to the mismatches
    /// too. Neither is a direct hit.
    #[tokio::test]
    async fn record_direct_counts_verify_checks_and_mismatches() {
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        for outcome in [
            DirectOutcome::VerifyOk,
            DirectOutcome::VerifyOk,
            DirectOutcome::VerifyMismatch,
            DirectOutcome::VerifyFailed,
        ] {
            storage.record_direct(outcome);
        }
        let got = [
            counters.verify_checks(),
            counters.verify_mismatches(),
            counters.verify_failed(),
            counters.hits(),
        ];
        assert_eq!(got, [4, 1, 1, 0]);
    }

    /// WR-02: sccache reads the counts of the storage, so both stats count in one place. Each
    /// compile counts once: a hit, a miss (any of the four), or a verify check.
    #[tokio::test]
    async fn the_storage_gives_sccache_its_direct_counts() {
        use sccache::direct_rules::{FLAG, TOO_NEW};
        let fake = Fake::open();
        let (storage, _) = storage(&fake);
        for outcome in [
            DirectOutcome::Hit,
            DirectOutcome::NoEntry,
            DirectOutcome::Changed,
            DirectOutcome::Fault,
            DirectOutcome::NotAllowed(FLAG),
            DirectOutcome::EntryRefused(TOO_NEW),
            DirectOutcome::VerifyOk,
            DirectOutcome::VerifyMismatch,
            DirectOutcome::VerifyFailed,
        ] {
            storage.record_direct(outcome);
        }
        let expected = DirectStats {
            hits: 1,
            misses: 4,
            verify_checks: 3,
            verify_mismatches: 1,
            verify_failed: 1,
        };
        assert_eq!(storage.direct_stats(), Some(expected));
    }

    /// Each outcome that the fork gives to `record_direct` adds 1 to its counter. A refusal
    /// before the lookup is a miss and a count of its rule; a refusal after the preprocessor is
    /// only a count of its rule.
    #[tokio::test]
    async fn record_direct_counts_each_outcome() {
        use sccache::direct_rules::{FLAG, PCH, TOO_NEW};
        let fake = Fake::open();
        let (storage, counters) = storage(&fake);
        for outcome in [
            DirectOutcome::Hit,
            DirectOutcome::Hit,
            DirectOutcome::NoEntry,
            DirectOutcome::Changed,
            DirectOutcome::Fault,
            DirectOutcome::NotAllowed(FLAG),
            DirectOutcome::NotAllowed(FLAG),
            DirectOutcome::NotAllowed(PCH),
            DirectOutcome::EntryRefused(TOO_NEW),
        ] {
            storage.record_direct(outcome);
        }
        let got = [
            counters.hits(),
            counters.misses_no_entry(),
            counters.misses_changed(),
            counters.misses_fault(),
            counters.misses_not_allowed(),
        ];
        assert_eq!(got, [2, 1, 1, 1, 3]);
        let rules = [("flag", 2), ("pch", 1), ("too_new", 1)];
        let rules = rules.map(|(rule, n)| (rule.to_owned(), n));
        assert_eq!(counters.not_allowed(), BTreeMap::from(rules));
    }
}
