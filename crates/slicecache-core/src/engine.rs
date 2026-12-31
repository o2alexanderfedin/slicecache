use crate::commit::{GroupCommit, Origin, PendingPuts};
use crate::evict::{Evictor, Uses};
use crate::health::PeerHealth;
use crate::room::{Held, Room};
use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::{StreamExt, TryStreamExt, stream};
use slicecache_api::{
    ActionCache, Blob, BlobReader, BodyStream, Cache, ChunkStore, Chunker, Clock, Entry, EntryKey,
    Error, EvictionPolicy, Hit, Namespace, Op, Outcome, PeerCounters, PeerLookup, PendingLog,
    Result, StageRecord, Stages, Stats, Timings, Transport,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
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
    /// Takes the stage times of each request. `None`: no time is taken for it.
    pub timings: Option<Arc<dyn Timings>>,
    /// The lazy client puts that wait for their sync, for the count of lost puts.
    pub pending_log: Arc<dyn PendingLog>,
    /// Where the engine counts peer faults. The composition root keeps a clone for other
    /// readers.
    pub peer_counters: PeerCounters,
}

pub struct Limits {
    /// A put with more bytes is refused.
    pub max_entry_bytes: u64,
    /// How long a put waits for other puts that can share its sync (immediate mode).
    pub commit_wait: Duration,
    /// When a put is acknowledged: after its sync, or before it.
    pub durability: Durability,
}

/// When a put is acknowledged. The mode is the same for all puts of an engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Durability {
    /// After the sync of its data and the write of its index entry.
    Immediate,
    /// After its last byte is in the store, before the sync. A get finds the put before its
    /// index entry is written. A batch syncs and writes the index entries when `interval` has
    /// passed since its first put, or at once when `max_pending` puts wait. A SIGKILL can
    /// lose the puts that have no sync yet; each of them is then a miss.
    Lazy {
        interval: Duration,
        max_pending: usize,
    },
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
    /// The deadlines of each peer, and the peers that are skipped.
    pub(crate) health: PeerHealth,
    pub(crate) counters: Arc<Counters>,
    /// The number of copies from peers whose commit runs in the background (immediate mode).
    background: Arc<watch::Sender<usize>>,
    /// The blobs of those copies, so that a get finds them before their index entries.
    copies: Arc<Copies>,
    /// The time of the clock at the start.
    started: Duration,
}

/// The copies from peers whose commit runs in the background (immediate mode), one per key: a
/// newer copy of a key replaces the older one. A slot leaves only after the end of its commit,
/// so after its index entry when the commit worked.
#[derive(Default)]
struct Copies(Mutex<CopySlots>);

#[derive(Default)]
struct CopySlots {
    /// The blob of each key, and the number of its slot.
    map: HashMap<EntryKey, (u64, Blob)>,
    /// The number of the last slot.
    last: u64,
}

impl Copies {
    /// The lock guards no invariant across a panic: each call changes the map in one step.
    fn slots(&self) -> std::sync::MutexGuard<'_, CopySlots> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The blob of the copy of `key` whose commit runs, if there is one.
    fn get(&self, key: &EntryKey) -> Option<Blob> {
        self.slots().map.get(key).map(|(_, blob)| *blob)
    }

    /// Keep `blob` as the copy of `key` until the drop of the returned slot.
    fn hold(self: &Arc<Self>, key: &EntryKey, blob: Blob) -> CopySlot {
        let mut slots = self.slots();
        slots.last += 1;
        let seq = slots.last;
        slots.map.insert(key.clone(), (seq, blob));
        CopySlot {
            copies: self.clone(),
            key: key.clone(),
            seq,
        }
    }
}

/// The slot of one copy whose commit runs. Its drop removes the slot, unless a newer copy of
/// the key replaced it: at the end of the commit, and also when the task is aborted.
struct CopySlot {
    copies: Arc<Copies>,
    key: EntryKey,
    seq: u64,
}

impl Drop for CopySlot {
    fn drop(&mut self) {
        let mut slots = self.copies.slots();
        if slots
            .map
            .get(&self.key)
            .is_some_and(|(seq, _)| *seq == self.seq)
        {
            slots.map.remove(&self.key);
        }
    }
}

/// One commit that runs in the background, in the count of [`Engine::settled`]. The count goes
/// down at its drop, also when the task is aborted.
struct Running(Arc<watch::Sender<usize>>);

impl Running {
    fn new(count: &Arc<watch::Sender<usize>>) -> Running {
        count.send_modify(|running| *running += 1);
        Running(count.clone())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.send_modify(|running| *running -= 1);
    }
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
    ///
    /// Before it serves, it reads the pending log, counts the lost puts of the last run, and
    /// clears the log. This blocks, like the open of the store.
    pub fn start(parts: Parts, limits: Limits) -> Arc<Engine> {
        let counters = Arc::new(Counters::default());
        let lost = lost_at_start(&*parts.pending_log, &*parts.index, &counters);
        let commit = GroupCommit::start(
            parts.store.clone(),
            parts.index.clone(),
            parts.clock.clone(),
            limits.commit_wait,
            limits.durability,
            parts.pending_log.clone(),
        );
        commit.count_lost(lost);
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
                    lazy: commit.lazy(),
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
            health: PeerHealth::default(),
            counters,
            background: Arc::new(watch::Sender::new(0)),
            copies: Arc::default(),
        })
    }

    /// End the loops and wait until the queued puts are answered. Each later put is an error.
    /// A collection that runs ends soon after. The background commits of copies from peers
    /// need no wait of their own: each one is in the queue before its task starts, so the stop
    /// of the commit answers it too.
    pub async fn stop(&self) {
        let loops = std::mem::take(&mut *self.loops.lock().unwrap());
        for task in loops {
            task.abort();
            let _ = task.await; // it says only that the task was aborted
        }
        self.commit.stop().await;
    }

    /// For tests: wait until no commit of a copy from a peer runs in the background.
    #[doc(hidden)]
    pub async fn settled(&self) {
        let mut count = self.background.subscribe();
        let none = count.wait_for(|running| *running == 0).await;
        none.expect("the engine has the sender");
    }

    /// The lazy puts that wait for their batch. The handle works also after the engine is gone.
    pub fn pending_puts(&self) -> PendingPuts {
        self.commit.pending_puts()
    }

    /// The entry of the lazy put of `key` that waits for its batch, if there is one. Read it
    /// before the index: the batch removes a slot only after its index entry is written.
    pub(crate) fn pending_entry(&self, key: &EntryKey) -> Option<Entry> {
        self.commit.pending_entry(key)
    }

    /// Read an entry of the store. `Ok(None)` when the index does not have the key, no lazy
    /// put of it is pending, and no copy of it from a peer is being committed.
    ///
    /// The times of the stages `lookup` and `read` go into `tally`. On a hit, the body takes
    /// `tally`, so the record is sent when the body ends or is dropped.
    pub(crate) async fn find(
        &self,
        key: &EntryKey,
        tally: &mut Option<Tally>,
    ) -> Result<Option<Hit>> {
        let (store, index) = (self.parts.store.clone(), self.parts.index.clone());
        let writes = self.commit.index_writes();
        let (key, uses) = (key.clone(), self.uses.clone());
        let now = self.parts.clock.now();
        let clock = tally.as_ref().map(|tally| tally.clock.clone());
        // Before the index: the batch removes a slot only after its index entry is written, and
        // so does the commit of a copy.
        let pending = self.commit.pending_entry(&key);
        let copy = self.copies.get(&key);
        let found = blocking(move || {
            let mut stages = Stages::default();
            let found = (|| {
                let before = writes.ended();
                let start = time(&clock);
                let is_pending = pending.is_some();
                let found = match pending {
                    Some(entry) => Some(entry),
                    None => index.get(&key)?,
                };
                stages.lookup = since(&clock, start);
                // A copy only when the index has no entry. So it never hides a client put of
                // the key that was acknowledged after the copy: that put is in the index.
                if let (None, Some(copy)) = (&found, copy) {
                    if let Some(uses) = uses {
                        uses.hit(&key, now);
                    }
                    let start = time(&clock);
                    let checked = open_copy(&*store, &copy);
                    stages.read = since(&clock, start);
                    // A fault of the copy has no index entry to remove.
                    return checked.transpose();
                }
                let Some(entry) = found else {
                    return Ok(None);
                };
                if let Some(uses) = uses {
                    uses.hit(&key, now);
                }
                let start = time(&clock);
                let checked = open_checked(&*store, &entry);
                let (entry, checked, is_pending) = match (checked, is_pending) {
                    // A reopen dropped the pending blob before its sync, and the batch counts
                    // it as lost. An older acknowledged entry of the key can still be a hit.
                    (Err(Error::Missing), true) => match index.get(&key)? {
                        Some(older) => {
                            let checked = open_checked(&*store, &older);
                            (older, checked, false)
                        }
                        None => (entry, Err(Error::Missing), true),
                    },
                    (checked, is_pending) => (entry, checked, is_pending),
                };
                stages.read = since(&clock, start);
                if let (Err(Error::Missing | Error::Damaged(_)), false) = (&checked, is_pending) {
                    // Only this entry: a put may have stored a new one meanwhile. A pending put
                    // is only for the batch to remove.
                    writes.remove(&*index, &key, &entry, before)?;
                }
                checked.map(Some)
            })();
            Ok((found, stages))
        });
        let (found, stages) = found.await?;
        if let Some(tally) = tally {
            tally.add(&stages);
        }
        let Some((reader, first)) = found? else {
            return Ok(None);
        };
        Ok(Some(self.hit(reader, first, Outcome::Hit, tally)))
    }

    /// Serve the blob that this get has just copied from a peer, from its own root. It reads
    /// one window before the first byte, not the whole blob as [`find`](Self::find) does,
    /// because the copy has checked all of it: each local chunk by the verified read of the
    /// store, each fetched chunk by its hash in the writer, and the length against the offer.
    /// The served root is the one that this get copied, not the entry that the index has for
    /// the key now. `Ok(None)` (a miss) when the store was opened again since the copy began:
    /// the commit refuses such a blob, and its chunks may be gone.
    ///
    /// Why an immediate-mode copy may be served before it is in the pending map or the index:
    /// - The epoch is the same before and after the open, so the reader has the same opening
    ///   of the store as the writer had. The chunks that the body reads are those that the
    ///   copy checked.
    /// - A reopen or a collection that comes later keeps the packs of this opening while the
    ///   reader holds them, or makes a read fail. Then the body breaks with an error, as for
    ///   any hit with a damaged byte; it never gives other bytes.
    /// - The root is enough to read the blob; the index entry is not necessary for that.
    /// - The commit task only makes the copy durable and puts it in the index. Until it ends,
    ///   later gets find the copy by its slot ([`find`](Self::find)), with the same epoch rule.
    ///   A lost commit is a later miss here (the peer still has the entry), never a wrong hit.
    pub(crate) async fn serve_copy(
        &self,
        blob: Blob,
        tally: &mut Option<Tally>,
    ) -> Result<Option<Hit>> {
        let store = self.parts.store.clone();
        let clock = tally.as_ref().map(|tally| tally.clock.clone());
        let opened = timed(&clock, move || {
            if store.epoch() != blob.epoch {
                return Ok(None);
            }
            let opened = store.open(&blob.root);
            // Before an error of the open: a reopen drops the blob, and that is a miss.
            if store.epoch() != blob.epoch {
                return Ok(None);
            }
            let mut reader = opened?;
            if reader.len() != blob.len {
                return Err(Error::Damaged("the copy has another length".into()));
            }
            let first = read_window(&mut *reader, 0)?;
            Ok(Some((reader, first)))
        });
        let (opened, took) = opened.await?;
        if let Some(tally) = tally {
            tally.stages.read += took;
        }
        let Some((reader, first)) = opened else {
            return Ok(None);
        };
        Ok(Some(self.hit(reader, first, Outcome::Peer, tally)))
    }

    /// The hit of a reader whose first window is read. `outcome` is [`Outcome::Hit`] for an
    /// entry that was here, or [`Outcome::Peer`] for a copy of this get. The body takes `tally`.
    fn hit(
        &self,
        reader: Box<dyn BlobReader>,
        first: Bytes,
        outcome: Outcome,
        tally: &mut Option<Tally>,
    ) -> Hit {
        let len = reader.len();
        let counters = self.counters.clone();
        let count = move |piece: &Bytes| {
            let served = match outcome {
                Outcome::Peer => &counters.bytes_served_peers,
                _ => &counters.bytes_served_local,
            };
            add(served, piece.len() as u64);
        };
        if let Some(tally) = tally {
            (tally.outcome, tally.bytes) = (outcome, len);
        }
        Hit {
            len,
            body: body(reader, first, tally.take()).inspect_ok(count).boxed(),
        }
    }

    /// `tally` takes the bytes received so far and the times of the stages `write` (in the
    /// calls of the writer, not the wait for the bytes of the client) and `sync`.
    async fn store(
        &self,
        key: &EntryKey,
        len: Option<u64>,
        mut body: BodyStream,
        tally: &mut Option<Tally>,
    ) -> Result<()> {
        let store = self.parts.store.clone();
        let chunker = self.parts.chunkers.for_namespace(key.namespace());
        let mut space = self.room.as_ref().map(Room::for_put);
        let clock = tally.as_ref().map(|tally| tally.clock.clone());
        let write = |tally: &mut Option<Tally>, took: Duration| {
            if let Some(tally) = tally {
                tally.stages.write += took;
            }
        };
        let begin = timed(&clock, move || {
            reach(&mut space, len.unwrap_or(0))?;
            Ok((store.begin(chunker)?, space))
        });
        let ((mut writer, mut space), took) = begin.await?;
        write(tally, took);

        let limit = self.limits.max_entry_bytes;
        let mut len = 0;
        let mut held = BytesMut::new();
        while let Some(piece) = body.next().await {
            let piece = piece.map_err(|e| Error::Incomplete(e.to_string()))?;
            len += piece.len() as u64;
            if let Some(tally) = tally {
                tally.bytes = len;
            }
            if len > limit {
                return Err(Error::TooLarge { limit });
            }
            held.extend_from_slice(&piece);
            if held.len() >= PIECE {
                let took;
                ((writer, held, space), took) = timed(&clock, move || {
                    reach(&mut space, len)?;
                    writer.write(&held)?;
                    held.clear();
                    Ok((writer, held, space))
                })
                .await?;
                write(tally, took);
            }
        }

        let blob = timed(&clock, move || {
            reach(&mut space, len)?;
            writer.write(&held)?;
            Ok((writer.finish()?, space))
        });
        let ((blob, space), took) = blob.await?;
        write(tally, took);
        let start = time(&clock);
        let committed = self.commit_blob(key, blob, space, Origin::Put).await;
        if let Some(tally) = tally {
            tally.stages.sync += since(&clock, start);
        }
        committed
    }

    /// Make a finished blob the entry of `key`. In immediate mode a client put is durable after
    /// that, and a copy from a peer is committed in the background. In lazy mode a get finds
    /// the blob after that, and a batch makes it durable later.
    pub(crate) async fn commit_blob(
        &self,
        key: &EntryKey,
        blob: Blob,
        mut space: Option<Held>,
        origin: Origin,
    ) -> Result<()> {
        if let Some(uses) = &self.uses {
            uses.stored(key, self.parts.clock.now());
        }
        let lazy = matches!(self.limits.durability, Durability::Lazy { .. });
        if lazy || origin == Origin::Copy {
            // The store was opened again (a collection) after the blob began: no later sync
            // can make it durable, so it is refused before the ack, as in immediate mode. A
            // reopen after this check is the short window that the next batch counts. Not on
            // the runtime: a reopen holds the lock that `epoch` reads for the whole open.
            let store = self.parts.store.clone();
            if blob.epoch != blocking(move || Ok(store.epoch())).await? {
                return Err(Error::Unavailable(
                    "the store was opened again during the put".into(),
                ));
            }
        }
        if lazy {
            // The slot keeps the space until its index entry is written.
            let submitted = (self.commit)
                .submit_lazy(key.clone(), blob, space, origin)
                .await;
            // After the slot and before the ack. A refused put has no record. A peer still has
            // its copy, so a copy is no lost put.
            if submitted.is_ok() && origin == Origin::Put {
                self.log_pending(key, blob).await;
            }
            return submitted;
        }
        // A copy has no client acknowledgement: the get serves it now, and a task makes it
        // durable and puts it in the index. Until the end of that task, its slot lets `find`
        // read it when the index has no entry of the key (a client put of the key that was
        // acknowledged meanwhile is in the index, so the copy does not hide it). A crash before
        // the commit loses only the copy, which is a later miss (the peer still has it).
        let slot = (origin == Origin::Copy).then(|| self.copies.hold(key, blob));
        // The item is in the queue when `submit` returns, so a later `stop` also answers it.
        let done = self.commit.submit(key.clone(), blob);
        if origin == Origin::Put {
            // Acknowledged means durable.
            done.await?;
            if let Some(space) = &mut space {
                space.is_stored = true;
            }
            return Ok(());
        }
        let (counters, running) = (self.counters.clone(), Running::new(&self.background));
        tokio::spawn(async move {
            let _running = running;
            // It drops first: after the index write (`find` reads the slot before the index),
            // and before the count of `settled`.
            let _slot = slot;
            match done.await {
                Ok(()) => {
                    if let Some(space) = &mut space {
                        space.is_stored = true;
                    }
                }
                Err(e) => {
                    tracing::warn!("a copy from a peer was not committed here: {e}");
                    add(&counters.errors, 1);
                }
            }
        });
        Ok(())
    }
}

impl Engine {
    /// Append a lazy client put to the pending log. The log is for the count of lost puts only,
    /// so a fault is counted and the put goes on.
    async fn log_pending(&self, key: &EntryKey, blob: Blob) {
        let (log, key) = (self.parts.pending_log.clone(), key.clone());
        let appended = blocking(move || log.append(&key, &blob.root)).await;
        if let Err(e) = appended {
            tracing::warn!("a put is not in the pending log, so its loss is not counted: {e}");
            add(&self.counters.errors, 1);
        }
    }
}

/// The acknowledged puts of the last run that are lost: each key of the pending log that has
/// no index entry, or one with another root. Then the log is cleared. A fault is a warn line
/// and an error, and the start goes on.
fn lost_at_start(log: &dyn PendingLog, index: &dyn ActionCache, counters: &Counters) -> u64 {
    let fault = |what: &str, e: Error| {
        tracing::warn!("{what} the pending log failed, so lost puts may not be counted: {e}");
        add(&counters.errors, 1);
    };
    let records = log.read().unwrap_or_else(|e| {
        fault("the read of", e);
        Vec::new()
    });
    let mut lost = 0;
    for (key, root) in &records {
        match index.get(key) {
            Ok(Some(entry)) if entry.root == *root => (),
            Ok(_) => lost += 1,
            // Not known, so not counted: the count is a lower bound.
            Err(e) => fault("a check of", e),
        }
    }
    if let Err(e) = log.rewrite(&Vec::new) {
        fault("the clear of", e);
    }
    if lost > 0 {
        tracing::warn!("{lost} acknowledged puts were lost when the daemon ended without a stop");
    }
    lost
}

impl Drop for Engine {
    /// The sccache server ends its runtime and never stops the engine, so the pending lazy
    /// puts are committed here. It needs no runtime and blocks for one sync, at the end of the
    /// process only. It does nothing while the thread panics, or when no put is pending. The
    /// sccache server gives its end a time limit, and ends its process when this sync is
    /// slower ([`pending_puts`](Self::pending_puts) then tells how many puts it drops).
    fn drop(&mut self) {
        let pending = self.commit.pending_len();
        if pending == 0 || std::thread::panicking() {
            return;
        }
        match self.commit.commit_now() {
            Ok(()) => {
                let committed = pending.saturating_sub(self.commit.pending_len());
                tracing::info!("{committed} pending puts were committed at the end");
            }
            Err(e) => tracing::warn!("{pending} pending puts were not committed at the end: {e}"),
        }
    }
}

#[async_trait]
impl Cache for Engine {
    async fn get(&self, key: &EntryKey) -> Option<Hit> {
        let mut tally = self.tally(Op::Get, key);
        match self.find(key, &mut tally).await {
            Ok(Some(hit)) => {
                add(&self.counters.hits, 1);
                return Some(hit);
            }
            Ok(None) => (),
            Err(e) => {
                tracing::warn!("an entry is a miss because of a fault: {e}");
                add(&self.counters.errors, 1);
                fault(&mut tally);
            }
        }
        let copied = self.get_from_peers(key, &mut tally).await;
        let counter = match copied {
            Some(_) => &self.counters.hits,
            None => &self.counters.misses,
        };
        add(counter, 1);
        // The body of a copy has taken the tally. Else it is sent here, at its drop.
        if let Some(tally) = &mut tally {
            tally.outcome = match tally.fault {
                true => Outcome::Error,
                false => Outcome::Miss,
            };
        }
        copied
    }

    async fn put(&self, key: &EntryKey, len: Option<u64>, body: BodyStream) -> Result<()> {
        let mut tally = self.tally(Op::Put, key);
        let stored = self.store(key, len, body, &mut tally).await;
        let outcome = match &stored {
            Ok(()) => {
                add(&self.counters.puts, 1);
                Outcome::Stored
            }
            Err(Error::Full) => {
                add(&self.counters.refused, 1);
                Outcome::Refused
            }
            Err(e) => {
                tracing::warn!("a put was not stored: {e}");
                add(&self.counters.errors, 1);
                Outcome::Error
            }
        };
        if let Some(tally) = &mut tally {
            tally.outcome = outcome;
        }
        stored // the tally is sent at its drop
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
            errors: counters.errors.load(Relaxed) + self.commit.log_faults(),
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
            lost_puts: self.commit.lost_puts(),
            pending_puts: self.commit.pending_len() as u64,
            // Only the storage of the sccache server writes direct entries and counts what
            // direct mode did.
            direct_puts: 0,
            direct_dropped: 0,
            direct_remove_failed: 0,
            direct_hits: 0,
            direct_misses_no_entry: 0,
            direct_misses_changed: 0,
            direct_misses_not_allowed: 0,
            direct_misses_fault: 0,
            direct_not_allowed: Default::default(),
            verify_checks: 0,
            verify_mismatches: 0,
            verify_failed: 0,
            peer_timeouts: self.parts.peer_counters.timeouts(),
            peer_faults: self.parts.peer_counters.faults(),
            peers_skipped: self.parts.peer_counters.skipped(),
            peer_switches: self.parts.peer_counters.switches(),
        })
    }
}

impl Engine {
    /// The record of a request that starts now. `None` when there are no [`Parts::timings`].
    pub(crate) fn tally(&self, op: Op, key: &EntryKey) -> Option<Tally> {
        let timings = self.parts.timings.clone()?;
        let clock = self.parts.clock.clone();
        Some(Tally {
            at: clock.now(),
            timings,
            clock,
            op,
            key: key.clone(),
            stages: Stages::default(),
            outcome: Outcome::Error,
            bytes: 0,
            fault: false,
        })
    }
}

/// The record of a get or a put while it runs. It is sent when it is dropped, so exactly one
/// time: at the end of the request, or at the end or drop of the body of a hit. A request
/// that is dropped before its end is an error.
pub(crate) struct Tally {
    timings: Arc<dyn Timings>,
    pub(crate) clock: Arc<dyn Clock>,
    op: Op,
    key: EntryKey,
    /// The time of the clock at the start.
    at: Duration,
    pub(crate) stages: Stages,
    outcome: Outcome,
    bytes: u64,
    /// The request had a fault.
    pub(crate) fault: bool,
}

impl Tally {
    /// The time since `start`.
    pub(crate) fn since(&self, start: Duration) -> Duration {
        self.clock.now().saturating_sub(start)
    }

    fn add(&mut self, more: &Stages) {
        let stages = &mut self.stages;
        stages.lookup += more.lookup;
        stages.read += more.read;
        stages.body += more.body;
        stages.peer += more.peer;
        stages.write += more.write;
        stages.sync += more.sync;
    }
}

impl Drop for Tally {
    /// Give the record to the [`Parts::timings`]. Its total ends now.
    fn drop(&mut self) {
        self.timings.record(StageRecord {
            op: self.op,
            outcome: self.outcome,
            key: self.key.clone(),
            bytes: self.bytes,
            at: self.at,
            stages: std::mem::take(&mut self.stages),
            total: self.since(self.at),
        });
    }
}

/// Mark the request of `tally` as one with a fault.
pub(crate) fn fault(tally: &mut Option<Tally>) {
    if let Some(tally) = tally {
        tally.fault = true;
    }
}

/// The time of `clock`. `None` when there is no clock, because there are no timings.
fn time(clock: &Option<Arc<dyn Clock>>) -> Option<Duration> {
    clock.as_ref().map(|clock| clock.now())
}

/// [`blocking`], and the time of `clock` inside `call`. Zero when there is no clock.
async fn timed<T: Send + 'static>(
    clock: &Option<Arc<dyn Clock>>,
    call: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<(T, Duration)> {
    let clock = clock.clone();
    blocking(move || {
        let start = time(&clock);
        let out = call()?;
        Ok((out, since(&clock, start)))
    })
    .await
}

/// The time of `clock` since `start`. Zero when there is no clock.
fn since(clock: &Option<Arc<dyn Clock>>, start: Option<Duration>) -> Duration {
    match (time(clock), start) {
        (Some(end), Some(start)) => end.saturating_sub(start),
        _ => Duration::ZERO,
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

/// [`open_checked`] for the blob of a copy from a peer whose commit runs, with the epoch rule
/// of [`Engine::serve_copy`]. `None` when the store was opened again since the copy: then the
/// blob may be gone, and its failed commit counts that, so the get copies the entry again with
/// no error of its own.
fn open_copy(store: &dyn ChunkStore, blob: &Blob) -> Option<Result<(Box<dyn BlobReader>, Bytes)>> {
    if store.epoch() != blob.epoch {
        return None;
    }
    let entry = Entry {
        root: blob.root,
        len: blob.len,
    };
    let checked = open_checked(store, &entry);
    // Also after an error of the read: a reopen drops the blob, and that is a miss.
    if store.epoch() != blob.epoch {
        return None;
    }
    Some(checked)
}

/// The first window, then the rest of the blob, one window at a time when it is asked for.
/// The time of these reads goes to the body stage of `tally`.
fn body(reader: Box<dyn BlobReader>, first: Bytes, tally: Option<Tally>) -> BodyStream {
    let start = first.len() as u64;
    let state = (reader, start, tally);
    let rest = stream::try_unfold(state, |(mut reader, offset, mut tally)| async move {
        // At the end, at a fault and at a drop, the tally is dropped and sends its record.
        if offset == reader.len() {
            return Ok(None);
        }
        // Only the clock goes to the read: a body that is dropped during it sends at once.
        let clock = tally.as_ref().map(|tally| tally.clock.clone());
        let read = timed(&clock, move || {
            let window = read_window(&mut *reader, offset)?;
            Ok((reader, window))
        });
        let ((reader, window), took) = read.await.map_err(|e| {
            tracing::warn!("an answer breaks off because of a fault: {e}");
            std::io::Error::other(e)
        })?;
        if let Some(tally) = &mut tally {
            tally.stages.body += took;
        }
        let next = offset + window.len() as u64;
        Ok(Some((window, (reader, next, tally))))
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
