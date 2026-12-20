//! The one place that syncs the store and writes the index.
//!
//! A sync takes about 100 ms, so puts that arrive together share one sync and one index
//! commit. The order is: data, sync, index entry, success. A put enters the queue after its
//! last byte is in the store, and the sync of its group starts after the group was taken
//! from the queue. So the sync of an acknowledged put always started after its last byte was
//! stored, and an index entry never points to data that is not durable.

use crate::engine::blocking;
use slicecache_api::{ActionCache, Blob, ChunkStore, Clock, Entry, EntryKey, Error, Result};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// Commits finished blobs in groups. The queue has no limit of its own: an item is small
/// and belongs to one open request.
pub struct GroupCommit {
    queue: mpsc::UnboundedSender<Message>,
    writes: Arc<IndexWrites>,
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

enum Message {
    Put(Item),
    Stop,
}

struct Item {
    key: EntryKey,
    blob: Blob,
    answer: oneshot::Sender<Result<()>>,
}

impl GroupCommit {
    /// Each group waits for `wait` after its first put, so that more puts can join. Call it
    /// inside a tokio runtime.
    pub fn start(
        store: Arc<dyn ChunkStore>,
        index: Arc<dyn ActionCache>,
        clock: Arc<dyn Clock>,
        wait: Duration,
    ) -> GroupCommit {
        let (queue, messages) = mpsc::unbounded_channel();
        let writes = Arc::new(IndexWrites::default());
        tokio::spawn(run(messages, store, index, writes.clone(), clock, wait));
        GroupCommit { queue, writes }
    }

    pub fn index_writes(&self) -> Arc<IndexWrites> {
        self.writes.clone()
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
        async {
            let stopped = || Error::Unavailable("the cache has stopped".into());
            result.await.unwrap_or_else(|_| Err(stopped()))
        }
    }

    /// Answer the puts that are in the queue now and take no more.
    pub async fn stop(&self) {
        let _ = self.queue.send(Message::Stop);
        self.queue.closed().await;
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
                Ok(_) => Err(Error::Unavailable(
                    "the store was opened again during the put".into(),
                )),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FixedChunker, MemIndex, MemStore, VirtualClock};
    use futures_util::FutureExt;
    use futures_util::future::{BoxFuture, join_all};
    use slicecache_api::Namespace;

    const WAIT: Duration = Duration::from_millis(10);

    struct Setup {
        store: MemStore,
        index: Arc<MemIndex>,
        clock: Arc<VirtualClock>,
        commit: GroupCommit,
    }

    fn setup() -> Setup {
        let store = MemStore::default();
        let index = Arc::new(MemIndex::default());
        let clock = VirtualClock::new();
        let parts = (Arc::new(store.clone()), index.clone(), clock.clone());
        Setup {
            store,
            index,
            clock,
            commit: GroupCommit::start(parts.0, parts.1, parts.2, WAIT),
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
}
