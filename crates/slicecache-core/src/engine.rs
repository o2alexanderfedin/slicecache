use crate::commit::GroupCommit;
use crate::evict::{Evictor, Uses};
use crate::fetch::Resting;
use crate::room::{Held, Room};
use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::{StreamExt, TryStreamExt, stream};
use slicecache_api::{
    ActionCache, Blob, BlobReader, BodyStream, Cache, ChunkStore, Chunker, Clock, Entry, EntryKey,
    Error, EvictionPolicy, Hit, Namespace, PeerLookup, Result, Stats, Transport,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;

/// A put hands its bytes to the store each time it holds this many.
const PIECE: usize = 256 * 1024;

/// A get holds at most this many bytes of the entry at a time.
const WINDOW: usize = 1024 * 1024;

/// The chunker of each namespace.
pub struct Chunkers {
    pub default: Arc<dyn Chunker>,
    pub by_namespace: HashMap<String, Arc<dyn Chunker>>,
}

impl Chunkers {
    pub(crate) fn for_namespace(&self, ns: &Namespace) -> Arc<dyn Chunker> {
        let chunker = self.by_namespace.get(ns.as_str()).unwrap_or(&self.default);
        Arc::clone(chunker)
    }
}

/// The parts that the composition root injects.
pub struct Parts {
    pub store: Arc<dyn ChunkStore>,
    pub index: Arc<dyn ActionCache>,
    pub chunkers: Chunkers,
    /// Which peers to ask after a local miss.
    pub peers: Arc<dyn PeerLookup>,
    /// How to ask them.
    pub transport: Arc<dyn Transport>,
    pub clock: Arc<dyn Clock>,
    /// `None`: the cache only grows.
    pub eviction: Option<Arc<dyn EvictionPolicy>>,
}

pub struct Limits {
    /// A put with more bytes is refused.
    pub max_entry_bytes: u64,
    /// How long a put waits for other puts that can share its sync.
    pub commit_wait: Duration,
}

/// The cache over the injected parts.
pub struct Engine {
    pub(crate) parts: Parts,
    pub(crate) limits: Limits,
    commit: GroupCommit,
    /// The loops that run until the stop.
    loops: Mutex<Vec<JoinHandle<()>>>,
    /// `None` when nothing is ever evicted.
    pub(crate) uses: Option<Arc<Uses>>,
    /// `None` when the cache has no limit.
    pub(crate) room: Option<Arc<Room>>,
    pub(crate) resting: Resting,
    pub(crate) counters: Arc<Counters>,
    /// The time of the clock at the start.
    started: Duration,
}

/// See [`Stats`].
#[derive(Default)]
pub(crate) struct Counters {
    hits: AtomicU64,
    misses: AtomicU64,
    puts: AtomicU64,
    pub(crate) errors: AtomicU64,
    pub(crate) evicted: AtomicU64,
    pub(crate) refused: AtomicU64,
    bytes_served_local: AtomicU64,
    bytes_served_peers: AtomicU64,
    pub(crate) bad_chunks: AtomicU64,
}

impl Engine {
    /// Call it inside a tokio runtime, and [`stop`](Self::stop) at the end.
    pub fn start(parts: Parts, limits: Limits) -> Arc<Engine> {
        let commit = GroupCommit::start(
            parts.store.clone(),
            parts.index.clone(),
            parts.clock.clone(),
            limits.commit_wait,
        );
        let counters = Arc::new(Counters::default());
        let mut loops = Vec::new();
        if let Some(every) = parts.store.maintain_every() {
            let (store, clock) = (parts.store.clone(), parts.clock.clone());
            loops.push(tokio::spawn(maintain(
                store,
                clock,
                every,
                counters.clone(),
            )));
        }
        let (uses, room) = match parts.eviction.clone() {
            None => (None, None),
            Some(policy) => {
                let uses = Arc::new(Uses::default());
                let room = Room::new(parts.store.clone(), parts.index.clone(), policy.clone());
                let evictor = Evictor {
                    policy,
                    store: parts.store.clone(),
                    index: parts.index.clone(),
                    clock: parts.clock.clone(),
                    room: room.clone(),
                    collected: Arc::default(),
                    writes: commit.index_writes(),
                    uses: uses.clone(),
                    stopping: Arc::new(AtomicBool::new(false)),
                    counters: counters.clone(),
                };
                loops.push(tokio::spawn(evictor.run()));
                (Some(uses), Some(room))
            }
        };
        Arc::new(Engine {
            started: parts.clock.now(),
            parts,
            limits,
            commit,
            loops: Mutex::new(loops),
            uses,
            room,
            resting: Resting::default(),
            counters,
        })
    }

    /// End the loops and wait until the queued puts are answered. Each later put is an error.
    /// A collection that runs ends soon after.
    pub async fn stop(&self) {
        let loops = std::mem::take(&mut *self.loops.lock().unwrap());
        for task in loops {
            task.abort();
            let _ = task.await; // it says only that the task was aborted
        }
        self.commit.stop().await;
    }

    /// Read an entry of the store. `Ok(None)` when the index does not have the key. `is_copy`:
    /// this get has just copied it from a peer.
    pub(crate) async fn find(&self, key: &EntryKey, is_copy: bool) -> Result<Option<Hit>> {
        let (store, index) = (self.parts.store.clone(), self.parts.index.clone());
        let writes = self.commit.index_writes();
        let (key, uses) = (key.clone(), self.uses.clone());
        let now = self.parts.clock.now();
        let found = blocking(move || {
            let before = writes.ended();
            let Some(entry) = index.get(&key)? else {
                return Ok(None);
            };
            if let Some(uses) = uses {
                uses.hit(&key, now);
            }
            let checked = open_checked(&*store, &entry);
            if let Err(Error::Missing | Error::Damaged(_)) = checked {
                // Only this entry: a put may have stored a new one meanwhile.
                writes.remove(&*index, &key, &entry, before)?;
            }
            checked.map(Some)
        });
        let Some((reader, first)) = found.await? else {
            return Ok(None);
        };
        let len = reader.len();
        let counters = self.counters.clone();
        let count = move |piece: &Bytes| {
            let served = match is_copy {
                true => &counters.bytes_served_peers,
                false => &counters.bytes_served_local,
            };
            add(served, piece.len() as u64);
        };
        Ok(Some(Hit {
            len,
            body: body(reader, first).inspect_ok(count).boxed(),
        }))
    }

    async fn store(&self, key: &EntryKey, len: Option<u64>, mut body: BodyStream) -> Result<()> {
        let store = self.parts.store.clone();
        let chunker = self.parts.chunkers.for_namespace(key.namespace());
        let mut space = self.room.as_ref().map(Room::for_put);
        let begin = blocking(move || {
            reach(&mut space, len.unwrap_or(0))?;
            Ok((store.begin(chunker)?, space))
        });
        let (mut writer, mut space) = begin.await?;

        let limit = self.limits.max_entry_bytes;
        let mut len = 0;
        let mut held = BytesMut::new();
        while let Some(piece) = body.next().await {
            let piece = piece.map_err(|e| Error::Incomplete(e.to_string()))?;
            len += piece.len() as u64;
            if len > limit {
                return Err(Error::TooLarge { limit });
            }
            held.extend_from_slice(&piece);
            if held.len() >= PIECE {
                (writer, held, space) = blocking(move || {
                    reach(&mut space, len)?;
                    writer.write(&held)?;
                    held.clear();
                    Ok((writer, held, space))
                })
                .await?;
            }
        }

        let blob = blocking(move || {
            reach(&mut space, len)?;
            writer.write(&held)?;
            Ok((writer.finish()?, space))
        });
        let (blob, space) = blob.await?;
        self.commit_blob(key, blob, space).await
    }

    /// Make a finished blob the entry of `key`. It is durable after that.
    pub(crate) async fn commit_blob(
        &self,
        key: &EntryKey,
        blob: Blob,
        mut space: Option<Held>,
    ) -> Result<()> {
        if let Some(uses) = &self.uses {
            uses.stored(key, self.parts.clock.now());
        }
        self.commit.submit(key.clone(), blob).await?;
        if let Some(space) = &mut space {
            space.is_stored = true;
        }
        Ok(())
    }
}

#[async_trait]
impl Cache for Engine {
    async fn get(&self, key: &EntryKey) -> Option<Hit> {
        match self.find(key, false).await {
            Ok(Some(hit)) => {
                add(&self.counters.hits, 1);
                return Some(hit);
            }
            Ok(None) => (),
            Err(e) => {
                tracing::warn!("an entry is a miss because of a fault: {e}");
                add(&self.counters.errors, 1);
            }
        }
        let copied = self.get_from_peers(key).await;
        let counter = match copied {
            Some(_) => &self.counters.hits,
            None => &self.counters.misses,
        };
        add(counter, 1);
        copied
    }

    async fn put(&self, key: &EntryKey, len: Option<u64>, body: BodyStream) -> Result<()> {
        let stored = self.store(key, len, body).await;
        match &stored {
            Ok(()) => add(&self.counters.puts, 1),
            Err(Error::Full) => add(&self.counters.refused, 1),
            Err(e) => {
                tracing::warn!("a put was not stored: {e}");
                add(&self.counters.errors, 1);
            }
        }
        stored
    }

    async fn stats(&self) -> Result<Stats> {
        let (store, index) = (self.parts.store.clone(), self.parts.index.clone());
        let read = blocking(move || Ok((index.totals()?, store.disk_bytes()?)));
        let (totals, chunk_bytes) = read.await?;
        let uptime = self.parts.clock.now() - self.started;
        let counters = &self.counters;
        let traffic = self.parts.transport.traffic();
        Ok(Stats {
            hits: counters.hits.load(Relaxed),
            misses: counters.misses.load(Relaxed),
            puts: counters.puts.load(Relaxed),
            errors: counters.errors.load(Relaxed),
            evicted: counters.evicted.load(Relaxed),
            refused: counters.refused.load(Relaxed),
            bytes_served_local: counters.bytes_served_local.load(Relaxed),
            bytes_served_peers: counters.bytes_served_peers.load(Relaxed),
            bytes_received: traffic.received,
            bytes_sent: traffic.sent,
            bad_chunks: counters.bad_chunks.load(Relaxed),
            peers: self.parts.transport.connected().len() as u64,
            uptime_seconds: uptime.as_secs(),
            entries: totals.entries,
            entry_bytes: totals.entry_bytes,
            disk_bytes: totals.disk_bytes + chunk_bytes,
        })
    }
}

pub(crate) fn add(counter: &AtomicU64, n: u64) {
    counter.fetch_add(n, Relaxed);
}

/// Take the space for the first `len` bytes of a put.
pub(crate) fn reach(space: &mut Option<Held>, len: u64) -> Result<()> {
    match space {
        Some(space) => space.reach(len),
        None => Ok(()),
    }
}

/// Maintain the store again and again. It holds no `Engine`, so it does not keep one alive.
async fn maintain(
    store: Arc<dyn ChunkStore>,
    clock: Arc<dyn Clock>,
    every: Duration,
    counters: Arc<Counters>,
) {
    loop {
        clock.sleep(every).await;
        let store = store.clone();
        if let Err(e) = blocking(move || store.maintain()).await {
            tracing::warn!("the maintenance of the store failed: {e}");
            add(&counters.errors, 1);
        }
    }
}

/// Open the blob of `entry` and read all of it one time, because a fault must be a miss and
/// an answer that has started cannot become a miss. This returns the first window.
fn open_checked(store: &dyn ChunkStore, entry: &Entry) -> Result<(Box<dyn BlobReader>, Bytes)> {
    let mut reader = store.open(&entry.root)?;
    if reader.len() != entry.len {
        return Err(Error::Damaged("the entry has another length".into()));
    }
    let first = read_window(&mut *reader, 0)?;
    let mut checked = first.len() as u64;
    while checked < entry.len {
        checked += read_window(&mut *reader, checked)?.len() as u64;
    }
    Ok((reader, first))
}

/// The first window, then the rest of the blob, one window at a time when it is asked for.
fn body(reader: Box<dyn BlobReader>, first: Bytes) -> BodyStream {
    let start = first.len() as u64;
    let rest = stream::try_unfold((reader, start), |(mut reader, offset)| async move {
        if offset == reader.len() {
            return Ok(None);
        }
        let read = blocking(move || {
            let window = read_window(&mut *reader, offset)?;
            Ok((reader, window))
        });
        let (reader, window) = read.await.map_err(|e| {
            tracing::warn!("an answer breaks off because of a fault: {e}");
            std::io::Error::other(e)
        })?;
        let next = offset + window.len() as u64;
        Ok(Some((window, (reader, next))))
    });
    stream::iter([Ok(first)]).chain(rest).boxed()
}

/// The window at `offset`. It is never shorter than the trait says, so a body cannot end
/// early or go on without an end.
fn read_window(reader: &mut dyn BlobReader, offset: u64) -> Result<Bytes> {
    let window = reader.read_at(offset, WINDOW)?;
    if window.len() as u64 != (reader.len() - offset).min(WINDOW as u64) {
        return Err(Error::Damaged(format!("a short read at byte {offset}")));
    }
    Ok(window)
}

/// Run a call of the store or the index off the async threads. A panic in it is an error.
pub(crate) async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(call)
        .await
        .unwrap_or_else(|e| Err(Error::Unavailable(format!("a storage call failed: {e}"))))
}
