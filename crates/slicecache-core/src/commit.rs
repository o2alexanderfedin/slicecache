//! The one place that syncs the store and writes the index.
//!
//! A sync takes about 100 ms, so puts that arrive together share one sync and one index
//! commit. The order is: data, sync, index entry. A put enters the queue after its last byte
//! is in the store, and the sync of its group starts after the group was taken from the
//! queue. So the sync of a put always started after its last byte was stored, and an index
//! entry never points to data that is not durable.
//!
//! There are two modes ([`Durability`]):
//! - Immediate: the success of a put comes after its index entry.
//! - Lazy: the success of a put comes before its sync. The put goes into a pending map, and a
//!   get finds it there until its index entry is written. A batch starts when the interval
//!   since its first put ends, when the count limit is reached, or at the stop. A batch keeps
//!   the order data, sync, index entry. Only the batch removes a slot from the map: after the
//!   index write, or when its sync shows that the blob is lost.
//!
//! Faults of a lazy batch: a failed sync or a failed index write removes no slot, and the next
//! batch tries again. A put that waits for that batch (at the back-pressure limit) gets its
//! error at once, as in immediate mode; its slot stays, so a later batch can still commit it.
//! The blobs of the current epoch are still in the open pack of the store,
//! so a later sync can make them durable. Only a sync that returns another epoch shows that a
//! blob is lost (the store was opened again). Such a slot leaves the map, and when it is of a
//! client put, it is counted in [`GroupCommit::lost_puts`].
//!
//! The end of a lazy engine: [`GroupCommit::stop`] closes the queue, takes every message that
//! is still in it, runs one last batch and returns only after that batch. A put that comes
//! after the close is refused (`Unavailable`), so no put is acknowledged and then dropped. The
//! drop of the last engine commits the pending puts with [`GroupCommit::commit_now`], which
//! needs no runtime (the sccache server ends its runtime and never stops the engine).
//!
//! A reopen of the store drops the blobs of the old handle that have no sync. The rule for each
//! cause of a reopen:
//! - The collection (`begin_collect`, the only reopen that the engine starts): the pending
//!   puts are committed first, under the same lock ([`commit_pending_locked`]). A put whose
//!   blob began before the reopen is refused before its ack: the engine compares the epoch of
//!   the blob with the epoch of the store, as the epoch filter of immediate mode does. Only a
//!   put that passes this check before the reopen, and puts its slot in the map after the
//!   commit of the pending puts, is lost. The next batch counts it.
//! - Fault reopens, which the store starts by itself in `SliceStore::writable` when its handle
//!   is stale: a lost lease (another process may collect, so the old handle must not write any
//!   more), a failed write or sync (its flush already failed), and a damaged read (the store
//!   marks the handle stale on purpose). The engine has no hook before these, and a flush of
//!   the old handle would not help: its blobs keep the old epoch, and the epoch filter keeps
//!   them out of the index. So the unsynced puts of the old handle are lost, the next batch
//!   counts them as lost puts, and its warn line says "the store was opened again". This is
//!   the recorded deviation from the CONTEXT decision [Handle drops], per [Fault reopens]. Such
//!   a put is always a miss, never wrong bytes.
//!
//! The pending log ([`PendingLog`]) has a record of each acknowledged lazy client put until its
//! batch: the engine appends it after the slot is in the map and before the ack, and each batch
//! rewrites the log with the client puts that are still in the map. So after a SIGKILL the next
//! start finds the puts that may be lost, and counts each one that has no index entry with its
//! root. That count adds to [`GroupCommit::lost_puts`]. The count is too low only after a
//! power loss (the log has no sync) or a failed write of the log (counted in the errors). It
//! can be too high:
//! - When the last batch at a stop fails, the old process counts its slots as lost, and they
//!   stay in the log, so the next start counts them again.
//! - A put that is refused at the stop can be counted: its slot can be in the map when the last
//!   batch fails, or it can replace a slot that the last batch commits.
//! - A put that waited at the back-pressure limit and got the error of a failed batch keeps its
//!   slot, so the log has it, and a later loss of that slot counts it.
//! - A crash between the read of the log at the start and its clear counts the same puts again
//!   at the next start.

use crate::engine::{Durability, blocking};
use crate::room::Held;
use futures_util::future::{Either, select};
use slicecache_api::{
    ActionCache, Blob, ChunkStore, Clock, Entry, EntryKey, Error, PendingLog, Result, Root,
};
use std::collections::HashMap;
use std::pin::pin;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{Notify, mpsc, oneshot, watch};

/// Commits finished blobs in groups. The queue has no limit of its own: an item is small
/// and belongs to one open request.
pub struct GroupCommit {
    queue: mpsc::UnboundedSender<Message>,
    writes: Arc<IndexWrites>,
    /// `None` in immediate mode.
    lazy: Option<Arc<Lazy>>,
    /// For [`commit_now`](Self::commit_now), which runs without the loop.
    store: Arc<dyn ChunkStore>,
    index: Arc<dyn ActionCache>,
    /// Acknowledged client puts that were lost: found at the start, or shown by a sync. It is
    /// here and not in [`Lazy`], because a start in immediate mode can find them too.
    lost: Arc<AtomicU64>,
    /// Writes of the pending log that failed.
    log_faults: Arc<AtomicU64>,
}

/// Keeps the removal of a bad index entry away from the puts.
///
/// Equal bytes have the same root, so an entry that was stored again is equal to the bad one,
/// and the index cannot tell them apart. So a removal counts only when no put wrote the index
/// since the bad entry was read.
#[derive(Default)]
pub struct IndexWrites {
    /// Held during each removal, and from the sync of a put to the end of its write.
    lock: Mutex<()>,
    /// The number of writes that have ended. A get reads it without the lock, so it does not
    /// wait for a write.
    ended: AtomicU64,
}

impl IndexWrites {
    /// Read this before the entry.
    pub fn ended(&self) -> u64 {
        self.ended.load(SeqCst)
    }

    /// The lock guards no data, so a panic of the index in one put must not stop the later ones.
    fn lock(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Run `call` while no put is between its sync and its index entry. So each blob of an
    /// earlier epoch is in the index now, or never gets there.
    pub fn between_puts<T>(&self, call: impl FnOnce() -> T) -> T {
        let _lock = self.lock();
        call()
    }

    /// Remove the bad `entry`, if no write ended since `before`. If one did, the next get
    /// finds the entry again when it is still bad.
    pub fn remove(
        &self,
        index: &dyn ActionCache,
        key: &EntryKey,
        entry: &Entry,
        before: u64,
    ) -> Result<()> {
        let _lock = self.lock();
        if self.ended() == before {
            index.remove_if(key, entry)?;
        }
        Ok(())
    }
}

/// The number of lazy puts that have no index entry yet. It does not keep the store or the
/// index, and it works while the engine drops: the end of the sccache server reads it when its
/// time is over, to tell how many puts it drops.
#[derive(Clone)]
pub struct PendingPuts(Option<Arc<Lazy>>);

impl PendingPuts {
    /// A slot leaves the map only after its index entry is written, so a put in this count has
    /// no index entry yet, or it got one a moment ago.
    pub fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |lazy| lazy.slots().map.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Where a lazy put comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    /// A put of a client. Only these count as lost puts.
    Put,
    /// A copy from a peer. The peer still has the entry.
    Copy,
}

enum Message {
    Put(Item),
    /// A lazy put is in the pending map.
    Wake,
    Stop,
}

struct Item {
    key: EntryKey,
    blob: Blob,
    answer: oneshot::Sender<Result<()>>,
}

/// The state of lazy mode. The pending map is the truth; the queue only wakes the loop.
pub(crate) struct Lazy {
    interval: Duration,
    max_pending: usize,
    slots: Mutex<Slots>,
    /// Ends the wait of a batch: at the count limit and at the stop.
    wake: Notify,
    /// The number of batches that have ended.
    batches: watch::Sender<u64>,
    /// See [`GroupCommit::lost_puts`].
    lost: Arc<AtomicU64>,
    /// Each batch writes the client puts of the map to it.
    log: Arc<dyn PendingLog>,
    log_faults: Arc<AtomicU64>,
    /// True when the loop has ended.
    ended: watch::Sender<bool>,
}

#[derive(Default)]
struct Slots {
    map: HashMap<EntryKey, Slot>,
    /// The sequence number of the last slot.
    last: u64,
}

/// A lazy put that has no index entry yet.
struct Slot {
    blob: Blob,
    /// A newer put of the same key gets a higher number.
    seq: u64,
    origin: Origin,
    /// The disk space of the put. It is marked as stored after the index write.
    space: Option<Held>,
    /// The puts that wait for the end of this slot, because too many puts were pending.
    waiters: Vec<oneshot::Sender<Result<()>>>,
}

/// The slots that a batch took out of the map.
#[derive(Default)]
struct Done {
    stored: Vec<Slot>,
    lost: Vec<Slot>,
}

impl Lazy {
    fn slots(&self) -> MutexGuard<'_, Slots> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Write the client puts of the map to the pending log. The snapshot is taken under the
    /// lock of the log, so a record that is appended later is not lost from it.
    fn rewrite_log(&self) {
        let pending = || {
            let slots = self.slots();
            let puts = slots
                .map
                .iter()
                .filter(|(_, slot)| slot.origin == Origin::Put);
            puts.map(|(key, slot)| (key.clone(), slot.blob.root))
                .collect::<Vec<(EntryKey, Root)>>()
        };
        if let Err(e) = self.log.rewrite(&pending) {
            tracing::warn!("the pending log was not written, so a loss may not be counted: {e}");
            self.log_faults.fetch_add(1, SeqCst);
        }
    }

    /// Remove the slot of `key` if it is still the one with `seq`.
    fn remove_if(&self, key: &EntryKey, seq: u64) -> Option<Slot> {
        let mut slots = self.slots();
        match slots.map.get(key) {
            Some(slot) if slot.seq == seq => slots.map.remove(key),
            _ => None,
        }
    }

    /// Answer the puts that wait for the slots of a failed batch with its error. A slot that a
    /// newer put replaced is not in the batch; its waiters wait for the next one. The slots stay,
    /// so the next batch still commits them.
    fn fail_waiters<'a>(&self, batch: impl IntoIterator<Item = (&'a EntryKey, u64)>, e: &Error) {
        let mut slots = self.slots();
        for (key, seq) in batch {
            let Some(slot) = slots.map.get_mut(key).filter(|slot| slot.seq == seq) else {
                continue;
            };
            for waiter in slot.waiters.drain(..) {
                let _ = waiter.send(Err(e.clone()));
            }
        }
    }

    /// Key, sequence number and blob of each slot.
    fn snapshot(&self) -> Vec<(EntryKey, u64, Blob)> {
        let slots = self.slots();
        let each = slots.map.iter();
        each.map(|(key, slot)| (key.clone(), slot.seq, slot.blob))
            .collect()
    }
}

/// Tells the waiters of [`GroupCommit::stop`] that the lazy loop has ended, also at a panic.
struct Ended(Arc<Lazy>);

impl Drop for Ended {
    fn drop(&mut self) {
        self.0.ended.send_replace(true);
    }
}

/// What the lazy loop uses.
struct LazyLoop {
    messages: mpsc::UnboundedReceiver<Message>,
    store: Arc<dyn ChunkStore>,
    index: Arc<dyn ActionCache>,
    writes: Arc<IndexWrites>,
    clock: Arc<dyn Clock>,
    lazy: Arc<Lazy>,
}

fn stopped() -> Error {
    Error::Unavailable("the cache has stopped".into())
}

fn reopened() -> Error {
    Error::Unavailable("the store was opened again during the put".into())
}

impl GroupCommit {
    /// Each group waits for `wait` after its first put, so that more puts can join (immediate
    /// mode). In lazy mode, the interval and the count limit of `durability` start a batch,
    /// and each batch rewrites `log`. Call it inside a tokio runtime.
    pub fn start(
        store: Arc<dyn ChunkStore>,
        index: Arc<dyn ActionCache>,
        clock: Arc<dyn Clock>,
        wait: Duration,
        durability: Durability,
        log: Arc<dyn PendingLog>,
    ) -> GroupCommit {
        let (queue, messages) = mpsc::unbounded_channel();
        let writes = Arc::new(IndexWrites::default());
        let lost = Arc::new(AtomicU64::new(0));
        let log_faults = Arc::new(AtomicU64::new(0));
        let lazy = match durability {
            Durability::Immediate => {
                let parts = (store.clone(), index.clone(), writes.clone());
                tokio::spawn(run(messages, parts.0, parts.1, parts.2, clock, wait));
                None
            }
            Durability::Lazy {
                interval,
                max_pending,
            } => {
                let lazy = Arc::new(Lazy {
                    interval,
                    max_pending: max_pending.max(1),
                    slots: Mutex::default(),
                    wake: Notify::new(),
                    batches: watch::Sender::new(0),
                    lost: lost.clone(),
                    log,
                    log_faults: log_faults.clone(),
                    ended: watch::Sender::new(false),
                });
                let parts = LazyLoop {
                    messages,
                    store: store.clone(),
                    index: index.clone(),
                    writes: writes.clone(),
                    clock,
                    lazy: lazy.clone(),
                };
                tokio::spawn(run_lazy(parts));
                Some(lazy)
            }
        };
        GroupCommit {
            queue,
            writes,
            lazy,
            store,
            index,
            lost,
            log_faults,
        }
    }

    pub fn index_writes(&self) -> Arc<IndexWrites> {
        self.writes.clone()
    }

    /// The state of lazy mode, for [`commit_pending_locked`]. `None` in immediate mode.
    pub(crate) fn lazy(&self) -> Option<Arc<Lazy>> {
        self.lazy.clone()
    }

    /// Commit the pending lazy puts now, without the loop and without a runtime. It blocks for
    /// one sync. An empty map makes no sync, and immediate mode has nothing to commit.
    pub fn commit_now(&self) -> Result<()> {
        let Some(lazy) = &self.lazy else {
            return Ok(());
        };
        let (done, result) = commit_lazy(&*self.store, &*self.index, &self.writes, lazy);
        finish(lazy, done);
        result
    }

    /// Put a finished blob in the queue, before this returns. The future ends when the blob
    /// and its index entry are durable.
    pub fn submit(
        &self,
        key: EntryKey,
        blob: Blob,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        let (answer, result) = oneshot::channel();
        // After a stop the item is dropped here, and its answer with it.
        let _ = self.queue.send(Message::Put(Item { key, blob, answer }));
        async { result.await.unwrap_or_else(|_| Err(stopped())) }
    }

    /// Put a finished blob in the pending map (lazy mode). It returns before the sync, except
    /// when at least 4 times the count limit of puts are pending: then it waits for the batch
    /// of its blob, as in immediate mode. When that batch fails, it returns the error of the
    /// batch.
    pub(crate) async fn submit_lazy(
        &self,
        key: EntryKey,
        blob: Blob,
        space: Option<Held>,
        origin: Origin,
    ) -> Result<()> {
        let Some(lazy) = &self.lazy else {
            return Err(Error::Unavailable("the commit is not lazy".into()));
        };
        let (answer, result) = oneshot::channel();
        let (seq, pending, waits, older) = {
            let mut slots = lazy.slots();
            let pending = slots.map.len();
            let waits = pending >= lazy.max_pending.saturating_mul(4);
            slots.last += 1;
            let seq = slots.last;
            let mut slot = Slot {
                blob,
                seq,
                origin,
                space,
                waiters: Vec::new(),
            };
            let mut older = slots.map.remove(&key);
            if let Some(older) = older.as_mut() {
                // They wait for the newest put of their key.
                slot.waiters.append(&mut older.waiters);
                // A copy that replaces an acknowledged client put keeps the count of its loss:
                // the log keeps the key, and a loss of the slot is a lost put.
                if older.origin == Origin::Put {
                    slot.origin = Origin::Put;
                }
            }
            if waits {
                slot.waiters.push(answer);
            }
            slots.map.insert(key.clone(), slot);
            (seq, slots.map.len(), waits, older)
        };
        let replaced = older.is_some();
        drop(older); // its space was not stored; not under the lock of the map
        // Send after the insert: a closed queue means that the last batch may have run.
        if self.queue.send(Message::Wake).is_err() {
            // The slot of a put that replaced an older one stays: that older put may be
            // acknowledged, and the last batch must still commit the key (or count it as lost).
            // The entry of this refused put is then harmless, as it has the same key.
            if !replaced {
                drop(lazy.remove_if(&key, seq));
            }
            return Err(stopped());
        }
        if pending >= lazy.max_pending {
            lazy.wake.notify_one();
        }
        if !waits {
            return Ok(());
        }
        result.await.unwrap_or_else(|_| Err(stopped()))
    }

    /// The entry of the pending put of `key`, if one has no index entry yet. Read it before
    /// the index: the batch removes a slot only after its index entry is written.
    pub fn pending_entry(&self, key: &EntryKey) -> Option<Entry> {
        let lazy = self.lazy.as_ref()?;
        let slots = lazy.slots();
        let Blob { root, len, .. } = slots.map.get(key)?.blob;
        Some(Entry { root, len })
    }

    /// The number of lazy puts that have no index entry yet.
    pub fn pending_len(&self) -> usize {
        self.pending_puts().len()
    }

    /// A handle that gives [`pending_len`](Self::pending_len) also after this commit is gone.
    pub fn pending_puts(&self) -> PendingPuts {
        PendingPuts(self.lazy.clone())
    }

    /// The lost acknowledged client puts, one per key: the keys that the start found in the
    /// pending log with no index entry of their last root, and the slots that a sync showed to
    /// be lost or that the stop gave up. A pending put that a newer put of its key replaced is
    /// not counted on its own.
    pub fn lost_puts(&self) -> u64 {
        self.lost.load(SeqCst)
    }

    /// Add the lost puts that the start found.
    pub(crate) fn count_lost(&self, n: u64) {
        self.lost.fetch_add(n, SeqCst);
    }

    /// The writes of the pending log that failed.
    pub(crate) fn log_faults(&self) -> u64 {
        self.log_faults.load(SeqCst)
    }

    /// Answer the puts that are in the queue now and take no more. In lazy mode, commit the
    /// pending puts first: this returns after the last batch has ended, and at once when the
    /// loop has ended already.
    pub async fn stop(&self) {
        let _ = self.queue.send(Message::Stop);
        match &self.lazy {
            None => self.queue.closed().await,
            Some(lazy) => {
                lazy.wake.notify_one();
                let mut ended = lazy.ended.subscribe();
                let _ = ended.wait_for(|ended| *ended).await;
            }
        }
    }

    /// Wait until `n` lazy batches have ended.
    #[cfg(test)]
    async fn batches_ended(&self, n: u64) {
        let lazy = self.lazy.as_ref().expect("lazy mode");
        let mut batches = lazy.batches.subscribe();
        let _ = batches.wait_for(|ended| *ended >= n).await;
    }
}

async fn run(
    mut messages: mpsc::UnboundedReceiver<Message>,
    store: Arc<dyn ChunkStore>,
    index: Arc<dyn ActionCache>,
    writes: Arc<IndexWrites>,
    clock: Arc<dyn Clock>,
    wait: Duration,
) {
    let mut stopped = false;
    while !stopped {
        let Some(Message::Put(first)) = messages.recv().await else {
            return;
        };
        if !wait.is_zero() {
            clock.sleep(wait).await;
        }
        let mut group = vec![first];
        while let Ok(message) = messages.try_recv() {
            match message {
                Message::Put(item) => group.push(item),
                Message::Wake => (),
                Message::Stop => {
                    stopped = true;
                    break;
                }
            }
        }

        let blobs = group.iter().map(|i| (i.key.clone(), i.blob)).collect();
        let (store, index, writes) = (store.clone(), index.clone(), writes.clone());
        let synced = blocking(move || commit(&*store, &*index, &writes, blobs)).await;
        for Item { blob, answer, .. } in group {
            let result = match &synced {
                Ok(epoch) if *epoch == blob.epoch => Ok(()),
                Ok(_) => Err(reopened()),
                Err(e) => Err(e.clone()),
            };
            // Nobody listens when the client went away. The entry is stored all the same.
            let _ = answer.send(result);
        }
    }
}

/// Make the blobs durable, then their index entries. A blob of another epoch than the one
/// that this returns may be lost, so it gets no entry.
fn commit(
    store: &dyn ChunkStore,
    index: &dyn ActionCache,
    writes: &IndexWrites,
    blobs: Vec<(EntryKey, Blob)>,
) -> Result<u64> {
    let _lock = writes.lock();
    let epoch = store.sync()?;
    let durable = blobs.into_iter().filter(|(_, blob)| blob.epoch == epoch);
    let entries: Vec<_> = durable
        .map(|(key, Blob { root, len, .. })| (key, Entry { root, len }))
        .collect();
    if !entries.is_empty() {
        let written = index.put_many(&entries);
        // After the write: a get that sees the new number also sees the new entries.
        writes.ended.fetch_add(1, SeqCst);
        written?;
    }
    Ok(epoch)
}

/// The loop of lazy mode: wait for a put, then for the interval or a wake, then run a batch.
/// While slots are left after a batch (a fault), the next batch comes without a new put.
async fn run_lazy(mut parts: LazyLoop) {
    let lazy = parts.lazy.clone();
    let _ended = Ended(lazy.clone());
    let mut stopping = false;
    loop {
        // A wake can be old: a batch may have taken its put before the wake was sent. With an
        // empty map it must not start an interval, so the loop waits again.
        while !stopping && lazy.slots().map.is_empty() {
            match parts.messages.recv().await {
                Some(Message::Stop) | None => stopping = true,
                Some(_) => (),
            }
        }
        if !stopping {
            let mut sleep = parts.clock.sleep(lazy.interval);
            loop {
                let woken = pin!(lazy.wake.notified());
                if let Either::Left(_) = select(&mut sleep, woken).await {
                    break;
                }
                // A wake can be old: it may come from puts that the last batch took.
                if take_messages(&mut parts.messages) {
                    stopping = true;
                    break;
                }
                if lazy.slots().map.len() >= lazy.max_pending {
                    break;
                }
            }
        }
        stopping |= take_messages(&mut parts.messages);
        if stopping {
            // A later put is an error. Each put whose send worked is in the map now. After the
            // close, tokio takes every message only with `recv` until `None`.
            parts.messages.close();
            while parts.messages.recv().await.is_some() {}
        }

        let (store, index) = (parts.store.clone(), parts.index.clone());
        let (writes, batch) = (parts.writes.clone(), lazy.clone());
        let committed = blocking(move || Ok(commit_lazy(&*store, &*index, &writes, &batch)));
        let (done, result) = match committed.await {
            Ok(committed) => committed,
            Err(e) => {
                // The batch did not end, so no put may wait for it.
                let all = lazy.snapshot();
                lazy.fail_waiters(all.iter().map(|(key, seq, _)| (key, *seq)), &e);
                (Done::default(), Err(e))
            }
        };
        if let Err(e) = &result {
            tracing::warn!("a batch of puts was not committed; the next batch tries again: {e}");
        }
        finish(&lazy, done);
        if stopping {
            give_up(&lazy);
        }
        lazy.batches.send_modify(|n| *n += 1);
        if stopping {
            return;
        }
    }
}

/// Take the messages of the queue. True when one of them is the stop. The pending map has
/// the puts, so the wakes are not needed.
fn take_messages(messages: &mut mpsc::UnboundedReceiver<Message>) -> bool {
    let mut stop = false;
    while let Ok(message) = messages.try_recv() {
        stop |= matches!(message, Message::Stop);
    }
    stop
}

/// One lazy batch under the lock of `writes`, then the rewrite of the pending log, also when the
/// batch was empty or failed. The slots that leave the map come back, so that their space is
/// not given back under the lock.
fn commit_lazy(
    store: &dyn ChunkStore,
    index: &dyn ActionCache,
    writes: &IndexWrites,
    lazy: &Lazy,
) -> (Done, Result<()>) {
    let committed = {
        let _lock = writes.lock();
        commit_batch(store, index, writes, lazy)
    };
    lazy.rewrite_log();
    committed
}

/// Commit the pending puts while the caller holds the lock of `writes`
/// ([`IndexWrites::between_puts`]); that lock is not re-entrant. The collection calls it before
/// `begin_collect`, so each slot that is in the map now gets its index entry before the reopen.
pub(crate) fn commit_pending_locked(
    store: &dyn ChunkStore,
    index: &dyn ActionCache,
    writes: &IndexWrites,
    lazy: &Lazy,
) -> Result<()> {
    let (done, result) = commit_batch(store, index, writes, lazy);
    lazy.rewrite_log();
    finish(lazy, done);
    result
}

/// One lazy batch: sync, then the index entries of the blobs that the sync made durable. The
/// caller holds the lock of `writes`. An empty map makes no sync.
fn commit_batch(
    store: &dyn ChunkStore,
    index: &dyn ActionCache,
    writes: &IndexWrites,
    lazy: &Lazy,
) -> (Done, Result<()>) {
    let mut done = Done::default();
    // Inside the lock: a put that comes later gets the next batch.
    let batch = lazy.snapshot();
    if batch.is_empty() {
        return (done, Ok(()));
    }
    let epoch = match store.sync() {
        Ok(epoch) => epoch,
        Err(e) => {
            lazy.fail_waiters(batch.iter().map(|(key, seq, _)| (key, *seq)), &e);
            return (done, Err(e));
        }
    };
    let (durable, lost): (Vec<_>, Vec<_>) = batch
        .into_iter()
        .partition(|(_, _, blob)| blob.epoch == epoch);
    // No later sync can make these durable.
    let lost = lost
        .iter()
        .filter_map(|(key, seq, _)| lazy.remove_if(key, *seq));
    done.lost.extend(lost);
    if durable.is_empty() {
        return (done, Ok(()));
    }
    let entries: Vec<_> = durable
        .iter()
        .map(|(key, _, Blob { root, len, .. })| {
            let entry = Entry {
                root: *root,
                len: *len,
            };
            (key.clone(), entry)
        })
        .collect();
    let written = index.put_many(&entries);
    // After the write: a get that sees the new number also sees the new entries.
    writes.ended.fetch_add(1, SeqCst);
    if let Err(e) = written {
        lazy.fail_waiters(durable.iter().map(|(key, seq, _)| (key, *seq)), &e);
        return (done, Err(e));
    }
    // After the index write: a get that does not find the slot finds the index entry.
    let stored = durable
        .iter()
        .filter_map(|(key, seq, _)| lazy.remove_if(key, *seq));
    done.stored.extend(stored);
    (done, Ok(()))
}

/// Count the lost slots, mark the space of the stored ones, and answer their waiters.
fn finish(lazy: &Lazy, done: Done) {
    let lost = done.lost.iter().filter(|slot| slot.origin == Origin::Put);
    let lost = lost.count() as u64;
    if lost > 0 {
        tracing::warn!("{lost} acknowledged puts are lost, because the store was opened again");
        lazy.lost.fetch_add(lost, SeqCst);
    }
    for slot in done.lost {
        // Its space drops unmarked, so the room is measured again.
        for waiter in slot.waiters {
            let _ = waiter.send(Err(reopened()));
        }
    }
    for mut slot in done.stored {
        if let Some(space) = &mut slot.space {
            space.is_stored = true;
        }
        for waiter in slot.waiters.drain(..) {
            let _ = waiter.send(Ok(()));
        }
    }
}

/// After the last batch: a slot that is still in the map cannot be committed any more. The
/// pending log keeps its record (the last batch wrote it), so the next start counts it again.
fn give_up(lazy: &Lazy) {
    let left: Vec<Slot> = lazy.slots().map.drain().map(|(_, slot)| slot).collect();
    let lost = left
        .iter()
        .filter(|slot| slot.origin == Origin::Put)
        .count() as u64;
    if lost > 0 {
        tracing::warn!("{lost} acknowledged puts are lost, because the last sync failed");
        lazy.lost.fetch_add(lost, SeqCst);
    }
    for slot in left {
        for waiter in slot.waiters {
            let _ = waiter.send(Err(stopped()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FixedChunker, MemIndex, MemPendingLog, MemStore, VirtualClock};
    use futures_util::FutureExt;
    use futures_util::future::{BoxFuture, join_all};
    use slicecache_api::{Namespace, Root};
    use std::pin::pin;

    const WAIT: Duration = Duration::from_millis(10);
    const SECOND: Duration = Duration::from_secs(1);
    const HOUR: Duration = Duration::from_secs(3600);

    struct Setup {
        store: MemStore,
        index: Arc<MemIndex>,
        clock: Arc<VirtualClock>,
        log: Arc<MemPendingLog>,
        commit: GroupCommit,
    }

    fn setup() -> Setup {
        start(Durability::Immediate)
    }

    /// A setup in lazy mode.
    fn lazy_setup(interval: Duration, max_pending: usize) -> Setup {
        start(Durability::Lazy {
            interval,
            max_pending,
        })
    }

    fn start(durability: Durability) -> Setup {
        let store = MemStore::default();
        let index = Arc::new(MemIndex::default());
        let clock = VirtualClock::new();
        let log = Arc::new(MemPendingLog::default());
        let parts = (Arc::new(store.clone()), index.clone(), clock.clone());
        let commit = GroupCommit::start(parts.0, parts.1, parts.2, WAIT, durability, log.clone());
        Setup {
            store,
            index,
            clock,
            log,
            commit,
        }
    }

    impl Setup {
        fn blob(&self, bytes: &[u8]) -> Blob {
            let mut writer = self.store.begin(Arc::new(FixedChunker(8192))).unwrap();
            writer.write(bytes).unwrap();
            writer.finish().unwrap()
        }

        /// Store `name` as its own content and submit it.
        fn submit(&self, name: &str) -> BoxFuture<'static, Result<()>> {
            let blob = self.blob(name.as_bytes());
            self.commit.submit(key(name), blob).boxed()
        }

        /// Let the group wait of the next group end.
        async fn end_wait(&self) {
            self.clock.pending(1).await;
            self.clock.advance(WAIT);
        }

        fn entry(&self, name: &str) -> Option<Entry> {
            self.index.get(&key(name)).unwrap()
        }

        /// Store `name` as its own content and submit it lazily. It must be acknowledged at
        /// once.
        fn ack(&self, name: &str) -> Blob {
            let blob = self.blob(name.as_bytes());
            self.ack_blob(name, blob);
            blob
        }

        fn ack_blob(&self, name: &str, blob: Blob) {
            let put = self.commit.submit_lazy(key(name), blob, None, Origin::Put);
            assert_eq!(put.now_or_never(), Some(Ok(())), "{name}");
        }

        /// Let the interval of the next lazy batch end.
        async fn end_interval(&self) {
            self.clock.pending(1).await;
            self.clock.advance(SECOND);
        }

        fn pending_root(&self, name: &str) -> Option<Root> {
            self.commit
                .pending_entry(&key(name))
                .map(|entry| entry.root)
        }
    }

    fn key(name: &str) -> EntryKey {
        EntryKey::new(Namespace::parse("test").unwrap(), name.into()).unwrap()
    }

    // A test that holds a sync releases it before its first assertion. If not, a failed
    // assertion would wait for the held thread for ever.

    #[tokio::test]
    async fn puts_submitted_together_share_one_sync_and_one_index_commit() {
        let s = setup();
        let first = s.submit("first");
        let others: Vec<_> = (1..8).map(|i| s.submit(&format!("key {i}"))).collect();
        s.end_wait().await;
        assert_eq!(first.await, Ok(()));
        // One group is answered in one go, so the others do not have to wait.
        let others = join_all(others).now_or_never();
        assert_eq!(others, Some(vec![Ok(()); 7]));
        assert_eq!((s.store.syncs(), s.index.commits()), (1, 1));
        assert_eq!(s.index.len(), 8);
    }

    #[tokio::test]
    async fn a_put_is_not_acknowledged_before_its_sync_ends() {
        let s = setup();
        s.store.hold_syncs();
        let mut put = s.submit("key");
        s.end_wait().await;
        s.store.sync_started(1).await;
        let early = (&mut put).now_or_never();
        let early_entry = s.entry("key");
        s.store.release_syncs();
        assert_eq!((early, early_entry), (None, None));
        assert_eq!(put.await, Ok(()));
        assert!(s.entry("key").is_some());
    }

    #[tokio::test]
    async fn a_put_that_arrives_during_a_sync_gets_the_next_sync() {
        let s = setup();
        s.store.hold_syncs();
        let a = s.submit("a");
        s.end_wait().await;
        s.store.sync_started(1).await;
        let mut b = s.submit("b");
        s.store.release_syncs();
        assert_eq!(a.await, Ok(()));
        assert_eq!((&mut b).now_or_never(), None);
        assert_eq!((s.store.syncs(), s.entry("b")), (1, None));
        s.end_wait().await;
        assert_eq!(b.await, Ok(()));
        assert_eq!(s.store.syncs(), 2);
        s.store.reopen();
        assert!(s.store.open(&s.entry("b").unwrap().root).is_ok());
    }

    #[tokio::test]
    async fn a_failed_sync_fails_every_put_in_the_group_and_the_next_group_works() {
        let s = setup();
        s.store.fail_next_sync();
        check_failed_group(&s).await;
    }

    #[tokio::test]
    async fn a_failed_index_commit_fails_every_put_in_the_group() {
        let s = setup();
        s.index.fail_next_commit();
        check_failed_group(&s).await;
    }

    #[tokio::test]
    async fn a_panic_in_the_index_does_not_stop_later_puts() {
        let s = setup();
        let writes = s.commit.index_writes();
        let panicked = std::thread::spawn(move || {
            let _lock = writes.lock();
            panic!("a test made the index panic");
        });
        assert!(panicked.join().is_err());
        let put = s.submit("key");
        s.end_wait().await;
        assert_eq!(put.await, Ok(()));
    }

    async fn check_failed_group(s: &Setup) {
        let puts = ["a", "b", "c"].map(|name| s.submit(name));
        s.end_wait().await;
        let results = join_all(puts).await;
        let failed = |r: &Result<()>| matches!(r, Err(Error::Unavailable(_)));
        assert!(results.iter().all(failed), "{results:?}");
        assert_eq!(s.index.len(), 0);

        let next = s.submit("d");
        s.end_wait().await;
        assert_eq!(next.await, Ok(()));
        assert_eq!(s.index.len(), 1);
    }

    #[tokio::test]
    async fn a_put_from_an_old_epoch_is_not_acknowledged() {
        let s = setup();
        let a = s.submit("a");
        s.store.reopen();
        let b = s.submit("b");
        s.end_wait().await;
        assert!(matches!(a.await, Err(Error::Unavailable(_))));
        assert_eq!(b.await, Ok(()));
        assert_eq!((s.store.syncs(), s.entry("a")), (1, None));
        let mut reader = s.store.open(&s.entry("b").unwrap().root).unwrap();
        assert_eq!(reader.read_at(0, 10).unwrap(), "b");
    }

    #[tokio::test]
    async fn the_group_wait_runs_on_the_injected_clock() {
        let s = setup();
        let mut put = s.submit("key");
        s.clock.pending(1).await;
        assert_eq!(((&mut put).now_or_never(), s.store.syncs()), (None, 0));
        s.clock.advance(WAIT - Duration::from_nanos(1));
        s.clock.pending(1).await;
        assert_eq!(((&mut put).now_or_never(), s.store.syncs()), (None, 0));
        s.clock.advance(Duration::from_nanos(1));
        assert_eq!(put.await, Ok(()));
        assert_eq!(s.store.syncs(), 1);
    }

    #[tokio::test]
    async fn the_last_put_of_a_key_in_a_group_wins() {
        let s = setup();
        let (first, last) = (s.blob(b"first"), s.blob(b"last"));
        let puts = [first, last].map(|blob| s.commit.submit(key("key"), blob));
        s.end_wait().await;
        assert_eq!(join_all(puts).await, [Ok(()), Ok(())]);
        assert_eq!(s.entry("key").unwrap().root, last.root);
    }

    #[tokio::test]
    async fn a_dropped_put_does_not_hurt_its_group() {
        let s = setup();
        let [a, b, c] = ["a", "b", "c"].map(|name| s.submit(name));
        drop(b);
        s.end_wait().await;
        assert_eq!((a.await, c.await), (Ok(()), Ok(())));
        assert_eq!(s.store.syncs(), 1);
    }

    #[tokio::test]
    async fn a_put_after_the_stop_is_an_error() {
        let s = setup();
        s.commit.stop().await;
        assert!(matches!(s.submit("key").await, Err(Error::Unavailable(_))));
        s.commit.stop().await;
    }

    #[tokio::test]
    async fn a_lazy_put_is_acknowledged_before_its_sync() {
        let s = lazy_setup(SECOND, 256);
        s.store.hold_syncs();
        let blob = s.blob(b"bytes");
        let put = s.commit.submit_lazy(key("key"), blob, None, Origin::Put);
        let acked = put.now_or_never();
        let before = (s.store.syncs(), s.index.len(), s.pending_root("key"));
        s.end_interval().await;
        s.store.sync_started(1).await;
        s.store.release_syncs();
        assert_eq!(acked, Some(Ok(())));
        assert_eq!(before, (0, 0, Some(blob.root)));
        s.commit.batches_ended(1).await;
        let entry = Entry {
            root: blob.root,
            len: blob.len,
        };
        assert_eq!((s.entry("key"), s.commit.pending_len()), (Some(entry), 0));
    }

    #[tokio::test]
    async fn the_stop_commits_the_pending_puts_at_once() {
        let s = lazy_setup(HOUR, 256);
        let blob = s.ack("key");
        s.commit.stop().await;
        assert_eq!(s.entry("key").map(|entry| entry.root), Some(blob.root));
        assert_eq!((s.store.syncs(), s.commit.pending_len()), (1, 0));
        let late = s.blob(b"late");
        let put = s.commit.submit_lazy(key("late"), late, None, Origin::Put);
        assert!(matches!(put.await, Err(Error::Unavailable(_))));
        assert_eq!(s.commit.pending_len(), 0);
        s.commit.stop().await;
    }

    #[tokio::test]
    async fn stop_commits_the_pending_puts_without_the_interval() {
        let s = lazy_setup(HOUR, 256);
        for name in ["a", "b", "c"] {
            s.ack(name);
        }
        s.commit.stop().await;
        assert_eq!(s.clock.now(), Duration::ZERO);
        let counts = (s.index.len(), s.store.syncs(), s.commit.pending_len());
        assert_eq!(counts, (3, 1, 0));
    }

    #[tokio::test]
    async fn stop_returns_after_the_last_batch_ends() {
        let s = lazy_setup(HOUR, 256);
        s.store.hold_syncs();
        for name in ["a", "b", "c"] {
            s.ack(name);
        }
        let mut stop = pin!(s.commit.stop());
        let early = (&mut stop).now_or_never();
        s.store.sync_started(1).await;
        // A future that has ended must not be polled again.
        let during = match early {
            Some(()) => None,
            None => (&mut stop).now_or_never(),
        };
        s.store.release_syncs();
        assert_eq!((early, during), (None, None));
        stop.await;
        assert_eq!((s.index.len(), s.commit.pending_len()), (3, 0));
    }

    #[tokio::test]
    async fn a_put_that_races_the_stop_is_committed_or_refused() {
        let s = lazy_setup(HOUR, 256);
        s.store.hold_syncs();
        for name in ["a", "b", "c"] {
            s.ack(name);
        }
        let mut stop = pin!(s.commit.stop());
        let early = (&mut stop).now_or_never();
        s.store.sync_started(1).await;
        let late = s.blob(b"late");
        let raced = s.commit.submit_lazy(key("late"), late, None, Origin::Put);
        let raced = raced.now_or_never();
        s.store.release_syncs();
        assert_eq!(early, None);
        stop.await;
        let entry = s.entry("late").map(|entry| entry.root);
        match raced {
            Some(Ok(())) => assert_eq!(entry, Some(late.root), "acknowledged and dropped"),
            Some(Err(Error::Unavailable(_))) => assert_eq!(entry, None),
            other => panic!("the put that raced the stop gave {other:?}"),
        }
        assert_eq!((s.index.len() >= 3, s.commit.pending_len()), (true, 0));
        assert_eq!(s.commit.lost_puts(), 0);
    }

    /// A put that comes after the close replaces the acknowledged put of its key in the map.
    /// The refusal must not take that key out of the last batch.
    #[tokio::test]
    async fn a_refused_put_does_not_drop_the_acknowledged_put_of_its_key() {
        let s = lazy_setup(HOUR, 256);
        let (a, b) = (s.blob(b"a"), s.blob(b"b"));
        // The last batch waits for this lock after the close, before its snapshot.
        let writes = s.commit.index_writes();
        let (held, is_held) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let holder = std::thread::spawn(move || {
            writes.between_puts(|| {
                held.send(()).unwrap();
                let _ = released.recv();
            })
        });
        is_held.recv().unwrap();
        s.ack_blob("key", a);
        let mut stop = pin!(s.commit.stop());
        let early = (&mut stop).now_or_never();
        s.commit.queue.closed().await;
        let refused = s.commit.submit_lazy(key("key"), b, None, Origin::Put);
        let refused = refused.now_or_never();
        drop(release);
        holder.join().unwrap();
        assert_eq!(early, None);
        assert!(
            matches!(refused, Some(Err(Error::Unavailable(_)))),
            "{refused:?}"
        );
        stop.await;
        let entry = s.entry("key").map(|entry| entry.root);
        assert!(entry == Some(a.root) || entry == Some(b.root), "{entry:?}");
        assert_eq!((s.commit.pending_len(), s.commit.lost_puts()), (0, 0));
    }

    #[tokio::test]
    async fn a_second_stop_returns_at_once() {
        let s = lazy_setup(HOUR, 256);
        s.ack("key");
        s.commit.stop().await;
        assert_eq!(s.commit.stop().now_or_never(), Some(()));
        assert_eq!((s.index.len(), s.store.syncs()), (1, 1));
    }

    #[tokio::test]
    async fn a_commit_now_commits_what_is_pending() {
        let s = lazy_setup(HOUR, 256);
        s.ack("a");
        s.ack("b");
        let committed = std::thread::scope(|scope| scope.spawn(|| s.commit.commit_now()).join());
        assert_eq!(committed.unwrap(), Ok(()));
        let counts = (s.index.len(), s.commit.pending_len(), s.store.syncs());
        assert_eq!(counts, (2, 0, 1));
        // An empty map makes no sync.
        assert_eq!(s.commit.commit_now(), Ok(()));
        assert_eq!(s.store.syncs(), 1);
        // Immediate mode has nothing to commit.
        assert_eq!(setup().commit.commit_now(), Ok(()));
    }

    #[tokio::test]
    async fn an_old_wake_with_an_empty_map_starts_no_interval() {
        let s = lazy_setup(SECOND, 256);
        s.ack("a");
        // The loop has not run yet: the slot is committed, and its wake is still queued.
        assert_eq!(s.commit.commit_now(), Ok(()));
        tokio::task::yield_now().await;
        let waits = s.clock.pending(1).now_or_never().is_some();
        assert!(
            !waits,
            "an old wake started an interval with nothing pending"
        );
        s.ack("b");
        s.end_interval().await;
        s.commit.batches_ended(1).await;
        assert_eq!((s.index.len(), s.store.syncs()), (2, 2));
    }

    #[tokio::test]
    async fn lazy_sync_starts_on_the_injected_clock() {
        let s = lazy_setup(SECOND, 256);
        s.ack("key");
        s.clock.pending(1).await;
        s.clock.advance(SECOND - Duration::from_nanos(1));
        s.clock.pending(1).await;
        assert_eq!((s.store.syncs(), s.index.len()), (0, 0));
        s.clock.advance(Duration::from_nanos(1));
        s.commit.batches_ended(1).await;
        assert_eq!((s.store.syncs(), s.index.len()), (1, 1));
    }

    #[tokio::test]
    async fn lazy_sync_starts_at_the_pending_limit() {
        let s = lazy_setup(HOUR, 4);
        for i in 0..4 {
            s.ack(&format!("key {i}"));
        }
        s.commit.batches_ended(1).await;
        assert_eq!(s.clock.now(), Duration::ZERO);
        let counts = (s.store.syncs(), s.index.len(), s.commit.pending_len());
        assert_eq!(counts, (1, 4, 0));
    }

    #[tokio::test]
    async fn a_wake_of_the_last_batch_does_not_start_the_next_one_early() {
        let s = lazy_setup(SECOND, 2);
        s.store.hold_syncs();
        s.ack("a");
        s.ack("b");
        s.store.sync_started(1).await;
        // The map has 3 puts, so this wakes the loop, but "c" is alone after the batch.
        s.ack("c");
        s.store.release_syncs();
        s.commit.batches_ended(1).await;
        // The loop ran up to its next wait in the poll that ended the batch. An early batch would
        // have dropped the sleep of the interval.
        let waits = s.clock.pending(1).now_or_never().is_some();
        assert!(waits, "a batch started before its interval");
        assert_eq!((s.store.syncs(), s.commit.pending_len()), (1, 1));
        s.end_interval().await;
        s.commit.batches_ended(2).await;
        assert_eq!((s.store.syncs(), s.index.len()), (2, 3));
    }

    #[tokio::test]
    async fn the_newest_put_of_a_key_wins_and_a_put_during_a_sync_waits_for_the_next_batch() {
        let s = lazy_setup(SECOND, 256);
        let (a, b) = (s.blob(b"a"), s.blob(b"b"));
        s.store.hold_syncs();
        s.ack_blob("key", a);
        s.end_interval().await;
        s.store.sync_started(1).await;
        s.ack_blob("key", b);
        s.store.release_syncs();
        s.commit.batches_ended(1).await;
        assert_eq!(s.pending_root("key"), Some(b.root));
        s.end_interval().await;
        s.commit.batches_ended(2).await;
        assert_eq!(s.entry("key").map(|entry| entry.root), Some(b.root));
        assert_eq!((s.pending_root("key"), s.store.syncs()), (None, 2));
    }

    #[tokio::test]
    async fn a_slot_goes_only_after_the_index_write() {
        let s = lazy_setup(SECOND, 256);
        s.index.hold_commits();
        let blob = s.ack("key");
        s.end_interval().await;
        s.index.commit_started(1).await;
        let during = s.pending_root("key");
        s.index.release_commits();
        s.commit.batches_ended(1).await;
        assert_eq!(during, Some(blob.root));
        let after = (s.pending_root("key"), s.entry("key").map(|e| e.root));
        assert_eq!(after, (None, Some(blob.root)));
    }

    #[tokio::test]
    async fn a_failed_lazy_sync_keeps_its_puts_for_the_next_batch() {
        let s = lazy_setup(SECOND, 256);
        s.store.fail_next_sync();
        check_kept_after_a_fault(&s).await;
    }

    #[tokio::test]
    async fn a_failed_lazy_index_write_keeps_its_puts_for_the_next_batch() {
        let s = lazy_setup(SECOND, 256);
        s.index.fail_next_commit();
        check_kept_after_a_fault(&s).await;
    }

    /// The first batch fails. The next one, with no new put, commits all.
    async fn check_kept_after_a_fault(s: &Setup) {
        for name in ["a", "b", "c"] {
            s.ack(name);
        }
        s.end_interval().await;
        s.commit.batches_ended(1).await;
        let counts = (s.index.len(), s.commit.lost_puts(), s.commit.pending_len());
        assert_eq!(counts, (0, 0, 3));
        s.end_interval().await;
        s.commit.batches_ended(2).await;
        let counts = (s.index.len(), s.commit.lost_puts(), s.commit.pending_len());
        assert_eq!(counts, (3, 0, 0));
    }

    #[tokio::test]
    async fn a_reopen_before_the_sync_loses_and_counts_the_put() {
        let s = lazy_setup(SECOND, 256);
        s.ack("key");
        s.store.reopen();
        s.end_interval().await;
        s.commit.batches_ended(1).await;
        let after = (s.entry("key"), s.commit.pending_len(), s.commit.lost_puts());
        assert_eq!(after, (None, 0, 1));

        let again = s.ack("key");
        s.end_interval().await;
        s.commit.batches_ended(2).await;
        assert_eq!(s.entry("key").map(|entry| entry.root), Some(again.root));
        assert_eq!(s.commit.lost_puts(), 1);
    }

    #[tokio::test]
    async fn a_lost_copy_is_not_a_lost_put() {
        let s = lazy_setup(SECOND, 256);
        let blob = s.blob(b"copy");
        let copy = s.commit.submit_lazy(key("copy"), blob, None, Origin::Copy);
        assert_eq!(copy.now_or_never(), Some(Ok(())));
        s.store.reopen();
        s.end_interval().await;
        s.commit.batches_ended(1).await;
        assert_eq!((s.commit.pending_len(), s.commit.lost_puts()), (0, 0));
    }

    #[tokio::test]
    async fn each_batch_rewrites_the_log_with_the_client_puts_that_are_pending() {
        let s = lazy_setup(SECOND, 256);
        let blob = s.blob(b"copy");
        let copy = s.commit.submit_lazy(key("copy"), blob, None, Origin::Copy);
        assert_eq!(copy.now_or_never(), Some(Ok(())));
        let put = s.ack("put");
        // The engine appends; here an older record of a committed put stands for that.
        s.log.append(&key("old"), &Root([9; 33])).unwrap();
        s.store.fail_next_sync();
        s.end_interval().await;
        s.commit.batches_ended(1).await;
        assert_eq!(s.log.read().unwrap(), [(key("put"), put.root)]);
        s.end_interval().await;
        s.commit.batches_ended(2).await;
        assert_eq!(s.log.read().unwrap(), []);
        assert_eq!(s.commit.log_faults(), 0);
    }

    #[tokio::test]
    async fn the_start_can_count_lost_puts_in_immediate_mode() {
        let s = setup();
        s.commit.count_lost(2);
        assert_eq!(s.commit.lost_puts(), 2);
    }

    #[tokio::test]
    async fn a_put_waits_when_four_times_the_limit_is_pending() {
        let s = lazy_setup(HOUR, 2);
        s.store.hold_syncs();
        for i in 0..8 {
            s.ack(&format!("key {i}"));
        }
        let blob = s.blob(b"ninth");
        let mut ninth = pin!(s.commit.submit_lazy(key("ninth"), blob, None, Origin::Put));
        let early = (&mut ninth).now_or_never();
        s.store.sync_started(1).await;
        // A future that has ended must not be polled again.
        let during = match early {
            Some(_) => None,
            None => (&mut ninth).now_or_never(),
        };
        s.store.release_syncs();
        assert_eq!((early, during), (None, None));
        assert_eq!(ninth.await, Ok(()));
        assert_eq!((s.index.len(), s.commit.pending_len()), (9, 0));
    }

    #[tokio::test]
    async fn a_put_that_waits_gets_the_error_of_a_failed_sync() {
        let s = lazy_setup(HOUR, 2);
        s.store.fail_next_sync();
        check_waiter_gets_the_fault(&s).await;
    }

    #[tokio::test]
    async fn a_put_that_waits_gets_the_error_of_a_failed_index_write() {
        let s = lazy_setup(HOUR, 2);
        s.index.fail_next_commit();
        check_waiter_gets_the_fault(&s).await;
    }

    /// A put at the back-pressure limit waits for its batch. When that batch fails, the put gets
    /// the error, as in immediate mode, and does not wait for a later batch. Its slot stays, so
    /// the next batch commits it.
    async fn check_waiter_gets_the_fault(s: &Setup) {
        for i in 0..8 {
            s.ack(&format!("key {i}"));
        }
        let blob = s.blob(b"ninth");
        let mut ninth = pin!(s.commit.submit_lazy(key("ninth"), blob, None, Origin::Put));
        assert_eq!((&mut ninth).now_or_never(), None);
        s.commit.batches_ended(1).await;
        let answer = (&mut ninth).now_or_never();
        assert!(
            matches!(answer, Some(Err(Error::Unavailable(_)))),
            "the waiting put after a failed batch gave {answer:?}"
        );
        assert_eq!((s.index.len(), s.commit.pending_len()), (0, 9));
        s.clock.pending(1).await;
        s.clock.advance(HOUR);
        s.commit.batches_ended(2).await;
        let counts = (s.index.len(), s.commit.pending_len(), s.commit.lost_puts());
        assert_eq!(counts, (9, 0, 0));
    }

    /// The commit without the loop also answers the waiters of a batch that fails.
    #[tokio::test]
    async fn a_failed_commit_now_answers_the_puts_that_wait() {
        let s = lazy_setup(HOUR, 1);
        for i in 0..4 {
            s.ack(&format!("key {i}"));
        }
        let blob = s.blob(b"fifth");
        let mut fifth = pin!(s.commit.submit_lazy(key("fifth"), blob, None, Origin::Put));
        assert_eq!((&mut fifth).now_or_never(), None);
        s.store.fail_next_sync();
        let committed = std::thread::scope(|scope| scope.spawn(|| s.commit.commit_now()).join());
        assert!(matches!(committed.unwrap(), Err(Error::Unavailable(_))));
        let answer = (&mut fifth).now_or_never();
        assert!(
            matches!(answer, Some(Err(Error::Unavailable(_)))),
            "{answer:?}"
        );
        assert_eq!(s.commit.pending_len(), 5);
    }

    /// A copy from a peer replaces the pending client put of its key. The loss of that key must
    /// still count: the log keeps the key, and a reopen counts it as a lost put.
    #[tokio::test]
    async fn a_copy_that_replaces_a_pending_client_put_keeps_its_count() {
        let s = lazy_setup(SECOND, 256);
        let put = s.ack("key");
        // The engine appends the record of the client put before its ack.
        s.log.append(&key("key"), &put.root).unwrap();
        let copy = s.blob(b"copy");
        let copied = s.commit.submit_lazy(key("key"), copy, None, Origin::Copy);
        assert_eq!(copied.now_or_never(), Some(Ok(())));
        s.store.fail_next_sync();
        s.end_interval().await;
        s.commit.batches_ended(1).await;
        assert_eq!(s.log.read().unwrap(), [(key("key"), copy.root)]);
        s.store.reopen();
        s.end_interval().await;
        s.commit.batches_ended(2).await;
        assert_eq!((s.commit.pending_len(), s.commit.lost_puts()), (0, 1));
    }
}
