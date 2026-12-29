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

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::{StreamExt, TryStreamExt, stream};
use sccache::PreprocessorCacheEntry;
use sccache::cache::{
    Cache as Lookup, CacheMode, CacheRead, CacheStorage, CacheWrite, PreprocessorCacheStorage,
};
use sccache::config::PreprocessorCacheModeConfig;
use sccache::lru_disk_cache::ReadSeek;
use slicecache_api::{Cache, EntryKey, Error, Namespace, Result};
use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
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

/// The direct entries that the writer can have in its queue. When it is full, a new one is
/// dropped: a compile must never wait for the writer.
const WRITER_QUEUE: usize = 1024;

pub type Location = Box<dyn Fn() -> String + Send + Sync>;

/// The settings of direct mode.
#[derive(Clone, Copy, Debug, Default)]
pub struct DirectMode {
    /// A C/C++ hit can skip the preprocessor.
    pub on: bool,
}

/// What the storage did with direct entries since the start. The composition root adds them to
/// the stats of the cache.
#[derive(Clone, Debug, Default)]
pub struct DirectCounters(Arc<Counts>);

#[derive(Debug, Default)]
struct Counts {
    puts: AtomicU64,
    dropped: AtomicU64,
}

impl DirectCounters {
    /// Direct entries that the store took.
    pub fn puts(&self) -> u64 {
        self.0.puts.load(Relaxed)
    }

    /// Direct entries that were never stored: their result was refused, or the writer queue
    /// was full.
    pub fn dropped(&self) -> u64 {
        self.0.dropped.load(Relaxed)
    }

    fn put(&self) {
        self.0.puts.fetch_add(1, Relaxed);
    }

    fn drop_some(&self, n: usize) {
        self.0.dropped.fetch_add(n as u64, Relaxed);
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
    writer: mpsc::Sender<(String, Bytes)>,
}

impl SccacheStorage {
    /// It starts the writer task of the direct entries, so call it inside a tokio runtime.
    pub fn new(
        cache: Arc<dyn Cache>,
        location: Location,
        basedirs: Vec<Vec<u8>>,
        mode: CacheMode,
        direct: DirectMode,
        counters: DirectCounters,
    ) -> Self {
        let (writer, queue) = mpsc::channel(WRITER_QUEUE);
        tokio::spawn(write_direct_entries(cache.clone(), queue, counters.clone()));
        SccacheStorage {
            cache,
            location,
            basedirs,
            mode,
            direct,
            counters,
            pending: Mutex::default(),
            writer,
        }
    }

    /// All bytes of an entry. They are read before sccache writes its first output file, because
    /// a fault after that could not become a miss.
    async fn load(&self, form: &str, key: &str) -> anyhow::Result<Option<Bytes>> {
        let Some(hit) = self.cache.get(&entry_key(form, key)?).await else {
            return Ok(None);
        };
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
            let sent = self.writer.try_send((entry.direct_key, entry.bytes));
            if let Err(e) = sent {
                tracing::debug!("a direct entry is dropped: {e}");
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
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if pending.is_empty() {
            return Vec::new();
        }
        let (taken, kept): (VecDeque<_>, VecDeque<_>) =
            pending.drain(..).partition(|p| p.result_key == key);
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

/// The writer task: it stores the direct entries one at a time, in the order of the queue, until
/// the storage is dropped.
async fn write_direct_entries(
    cache: Arc<dyn Cache>,
    mut queue: mpsc::Receiver<(String, Bytes)>,
    counters: DirectCounters,
) {
    while let Some((key, bytes)) = queue.recv().await {
        match put(cache.as_ref(), DIRECT_NAMESPACE, &key, bytes).await {
            Ok(()) => counters.put(),
            Err(e) => {
                tracing::warn!("a direct entry was not stored: {e}");
                counters.drop_some(1);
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
}

#[async_trait]
impl PreprocessorCacheStorage for SccacheStorage {
    fn preprocessor_cache_mode_config(&self) -> PreprocessorCacheModeConfig {
        if self.direct.on {
            PreprocessorCacheModeConfig::activated()
        } else {
            PreprocessorCacheModeConfig::default()
        }
    }

    /// An error here (the body cannot be read) goes to sccache, which makes it a miss.
    async fn get_preprocessor_cache_entry(
        &self,
        key: &str,
    ) -> anyhow::Result<Option<Box<dyn ReadSeek>>> {
        let bytes = self.load(DIRECT_NAMESPACE, key).await?;
        Ok(bytes.map(|bytes| Box::new(Cursor::new(bytes)) as Box<dyn ReadSeek>))
    }

    /// No store I/O: the entry waits in the pending map until its result is stored.
    async fn put_preprocessor_cache_entry(
        &self,
        key: &str,
        entry: PreprocessorCacheEntry,
    ) -> anyhow::Result<()> {
        let mut bytes = Vec::new();
        if let Err(e) = entry.serialize_to(&mut bytes) {
            tracing::debug!("a direct entry cannot be written: {e}");
            return Ok(());
        }
        let bytes = Bytes::from(bytes);
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        for result_key in entry.result_keys() {
            pending.push_back(Pending {
                result_key: result_key.to_owned(),
                direct_key: key.to_owned(),
                bytes: bytes.clone(),
            });
        }
        Ok(())
    }
}
