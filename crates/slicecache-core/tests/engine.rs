//! The rules of the engine, on in-memory parts.

use bytes::Bytes;
use futures_util::{FutureExt, StreamExt, TryStreamExt, stream};
use slicecache_api::{ActionCache, BodyStream, Cache, Entry, EntryKey, Error, Namespace};
use slicecache_core::{
    Chunkers, Engine, FixedChunker, Limits, MemIndex, MemStore, Parts, VirtualClock,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;

/// An engine and the parts that a test looks at.
struct Setup {
    engine: Arc<Engine>,
    store: MemStore,
    index: Arc<MemIndex>,
    clock: Arc<VirtualClock>,
}

fn setup() -> Setup {
    with_limits(Limits {
        max_entry_bytes: u64::MAX,
        commit_wait: Duration::ZERO,
    })
}

fn with_limits(limits: Limits) -> Setup {
    let store = MemStore::default();
    let index = Arc::new(MemIndex::default());
    let clock = VirtualClock::new();
    let go = Arc::new(FixedChunker(4096));
    let parts = Parts {
        store: Arc::new(store.clone()),
        index: index.clone(),
        chunkers: Chunkers {
            default: Arc::new(FixedChunker(8192)),
            by_namespace: HashMap::from([("go".to_owned(), go as _)]),
        },
        clock: clock.clone(),
    };
    Setup {
        engine: Engine::start(parts, limits),
        store,
        index,
        clock,
    }
}

impl Setup {
    async fn put(&self, key: &EntryKey, bytes: &[u8]) {
        self.engine.put(key, body(bytes)).await.unwrap();
    }

    /// The whole body of a hit.
    async fn get(&self, key: &EntryKey) -> Option<Vec<u8>> {
        let hit = self.engine.get(key).await?;
        let bytes = read(hit.body).await.unwrap();
        assert_eq!(hit.len, bytes.len() as u64);
        Some(bytes)
    }

    fn entry(&self, key: &EntryKey) -> Entry {
        self.index.get(key).unwrap().expect("the key is stored")
    }

    /// The number of the last chunk of an entry.
    fn last_chunk(&self, entry: &Entry) -> usize {
        self.store.chunk_lens(&entry.root).len() - 1
    }
}

fn key(text: &str) -> EntryKey {
    key_in("test", text)
}

fn key_in(ns: &str, text: &str) -> EntryKey {
    EntryKey::new(Namespace::parse(ns).unwrap(), text.into()).unwrap()
}

/// Bytes with no two equal chunks.
fn data(len: usize) -> Vec<u8> {
    let words = (0..len.div_ceil(4) as u32).flat_map(|i| i.to_le_bytes());
    words.take(len).collect()
}

/// A body in pieces of uneven sizes.
fn body(bytes: &[u8]) -> BodyStream {
    let mut rest = Bytes::copy_from_slice(bytes);
    let mut sizes = [1, 70_000, 3, 300_000, 8192].into_iter().cycle();
    let pieces = std::iter::from_fn(move || {
        let size = sizes.next()?.min(rest.len());
        (size > 0).then(|| Ok(rest.split_to(size)))
    });
    stream::iter(pieces).boxed()
}

async fn read(body: BodyStream) -> std::io::Result<Vec<u8>> {
    let pieces: Vec<Bytes> = body.try_collect().await?;
    Ok(pieces.concat())
}

#[tokio::test]
async fn a_put_comes_back_byte_identical() {
    let s = setup();
    for len in [0, 1, 3 * MIB + 1] {
        s.put(&key("key"), &data(len)).await;
        assert!(s.get(&key("key")).await == Some(data(len)), "{len} bytes");
    }
}

#[tokio::test]
async fn equal_keys_in_two_namespaces_are_two_entries() {
    let s = setup();
    s.put(&key_in("one", "key"), b"first").await;
    s.put(&key_in("two", "key"), b"second").await;
    assert_eq!(s.get(&key_in("one", "key")).await.unwrap(), b"first");
    assert_eq!(s.get(&key_in("two", "key")).await.unwrap(), b"second");
}

#[tokio::test]
async fn an_unknown_key_is_a_miss() {
    let s = setup();
    s.put(&key("known"), b"bytes").await;
    assert_eq!(s.get(&key("unknown")).await, None);
}

#[tokio::test]
async fn a_missing_chunk_late_in_an_entry_is_a_miss_and_removes_the_entry() {
    let s = setup();
    s.put(&key("key"), &data(3 * MIB)).await;
    let entry = s.entry(&key("key"));
    s.store.lose_chunk(&entry.root, s.last_chunk(&entry));
    assert!(s.engine.get(&key("key")).await.is_none());
    assert_eq!(s.index.len(), 0);
}

#[tokio::test]
async fn a_damaged_chunk_late_in_an_entry_is_a_miss_and_removes_the_entry() {
    let s = setup();
    s.put(&key("key"), &data(3 * MIB)).await;
    let entry = s.entry(&key("key"));
    s.store.damage_chunk(&entry.root, s.last_chunk(&entry));
    assert!(s.engine.get(&key("key")).await.is_none());
    assert_eq!(s.index.len(), 0);
}

#[tokio::test]
async fn an_entry_with_another_length_is_a_miss_and_is_removed() {
    let s = setup();
    s.put(&key("key"), b"bytes").await;
    let mut entry = s.entry(&key("key"));
    entry.len += 1;
    s.index.put_many(&[(key("key"), entry)]).unwrap();
    assert!(s.engine.get(&key("key")).await.is_none());
    assert_eq!(s.index.len(), 0);
}

#[tokio::test]
async fn an_entry_that_was_replaced_meanwhile_is_kept() {
    let s = setup();
    s.put(&key("key"), &data(3 * MIB)).await;
    let old = s.entry(&key("key"));
    s.store.damage_chunk(&old.root, s.last_chunk(&old));

    s.store.hold_reads();
    let engine = s.engine.clone();
    let get = tokio::spawn(async move { engine.get(&key("key")).await.is_none() });
    s.store.read_started(1).await;
    s.put(&key("key"), b"new bytes").await;
    s.store.release_reads();

    assert!(get.await.unwrap(), "the old entry is damaged");
    assert_eq!(s.get(&key("key")).await.unwrap(), b"new bytes");
}

#[tokio::test]
async fn an_io_error_is_a_miss_and_keeps_the_entry() {
    let s = setup();
    s.put(&key("key"), b"bytes").await;
    s.store.fail_reads(1);
    assert_eq!(s.get(&key("key")).await, None);
    assert_eq!(s.get(&key("key")).await.unwrap(), b"bytes");
}

#[tokio::test]
async fn an_index_error_is_a_miss() {
    let s = setup();
    s.put(&key("key"), b"bytes").await;
    s.index.fail_next_get();
    assert_eq!(s.get(&key("key")).await, None);
    assert_eq!(s.get(&key("key")).await.unwrap(), b"bytes");
}

#[tokio::test]
async fn a_fault_after_the_first_byte_breaks_the_body() {
    let s = setup();
    s.put(&key("key"), &data(3 * MIB)).await;
    let mut hit = s.engine.get(&key("key")).await.unwrap();
    let entry = s.entry(&key("key"));
    s.store.damage_chunk(&entry.root, s.last_chunk(&entry));

    let mut got = Vec::new();
    let end = loop {
        match hit.body.next().await {
            Some(Ok(piece)) => got.extend_from_slice(&piece),
            end => break end,
        }
    };
    assert!(matches!(end, Some(Err(_))), "the body must not just end");
    assert!(got.len() < 3 * MIB && data(3 * MIB).starts_with(&got));
}

#[tokio::test]
async fn an_incomplete_body_stores_nothing() {
    let s = setup();
    let broken = stream::iter([Err(std::io::Error::other("the client is gone"))]);
    let body = body(&data(300 * KIB)).chain(broken).boxed();
    let put = s.engine.put(&key("key"), body).await;
    assert!(matches!(put, Err(Error::Incomplete(_))));
    assert_eq!(s.index.len(), 0);
}

#[tokio::test]
async fn a_body_over_the_limit_is_refused_and_stores_nothing() {
    let s = with_limits(Limits {
        max_entry_bytes: MIB as u64,
        commit_wait: Duration::ZERO,
    });
    let too_large = Err(Error::TooLarge { limit: MIB as u64 });
    let put = s.engine.put(&key("key"), body(&data(MIB + 1))).await;
    assert_eq!(put, too_large);

    let (endless, produced) = lazy_body(usize::MAX, |_| ());
    assert_eq!(s.engine.put(&key("key"), endless).await, too_large);
    assert!(produced.load(Relaxed) <= (MIB + 64 * KIB) as u64);
    assert_eq!(s.index.len(), 0);

    s.put(&key("key"), &data(MIB)).await;
}

/// A body of `pieces` times 64 KiB that is made when it is asked for, and the number of
/// bytes it made so far. `look` sees this number after each piece.
fn lazy_body(
    pieces: usize,
    mut look: impl FnMut(u64) + Send + 'static,
) -> (BodyStream, Arc<AtomicU64>) {
    let produced = Arc::new(AtomicU64::new(0));
    let count = produced.clone();
    let piece = Bytes::from(data(64 * KIB));
    let body = stream::iter(0..pieces).map(move |_| {
        let before = count.fetch_add(piece.len() as u64, Relaxed);
        look(before + piece.len() as u64);
        Ok(piece.clone())
    });
    (body.boxed(), produced)
}

#[tokio::test]
async fn put_memory_does_not_grow_with_the_entry() {
    let s = setup();
    let most_held = Arc::new(AtomicU64::new(0));
    let (store, most) = (s.store.clone(), most_held.clone());
    let (body, produced) = lazy_body(1024, move |produced| {
        most.fetch_max(produced - store.accepted_bytes(), Relaxed);
    });
    s.engine.put(&key("key"), body).await.unwrap();
    assert_eq!(produced.load(Relaxed), 64 * MIB as u64);
    let most_held = most_held.load(Relaxed);
    assert!(most_held <= (256 + 64) * KIB as u64, "{most_held}");
}

#[tokio::test]
async fn a_get_reads_one_window_at_a_time() {
    let s = setup();
    s.put(&key("key"), &data(16 * MIB)).await;
    let mut hit = s.engine.get(&key("key")).await.unwrap();
    let checked = s.store.read_bytes();
    assert_eq!(checked, 16 * MIB as u64, "the check reads the whole entry");
    let mut windows = 0;
    while let Some(window) = hit.body.next().await {
        assert!(window.unwrap().len() <= MIB);
        windows += 1;
        let more = s.store.read_bytes() - checked;
        assert!(more <= (windows + 1) * MIB as u64, "{windows}: {more}");
    }
    assert_eq!(windows, 16);

    // An entry of one window is read one time.
    s.put(&key("small"), &data(MIB)).await;
    let before = s.store.read_bytes();
    s.get(&key("small")).await.unwrap();
    assert_eq!(s.store.read_bytes() - before, MIB as u64);
}

#[tokio::test]
async fn the_chunker_is_chosen_by_namespace() {
    let s = setup();
    for (ns, lens) in [("go", vec![4096, 4096, 1808]), ("test", vec![8192, 1808])] {
        let key = key_in(ns, "key");
        s.put(&key, &data(10_000)).await;
        assert_eq!(s.store.chunk_lens(&s.entry(&key).root), lens);
    }
}

#[tokio::test]
async fn stop_answers_the_puts_that_are_queued() {
    let wait = Duration::from_millis(10);
    let s = with_limits(Limits {
        max_entry_bytes: u64::MAX,
        commit_wait: wait,
    });
    let engine = s.engine.clone();
    let put = tokio::spawn(async move { engine.put(&key("key"), body(b"bytes")).await });
    s.clock.pending(1).await; // the put is in the queue
    let mut stop = s.engine.stop().boxed();
    assert!((&mut stop).now_or_never().is_none());
    s.clock.advance(wait);
    stop.await;
    assert_eq!(put.await.unwrap(), Ok(()));
    assert_eq!(s.get(&key("key")).await.unwrap(), b"bytes");

    let late = s.engine.put(&key("late"), body(b"bytes")).await;
    assert!(matches!(late, Err(Error::Unavailable(_))));
}

#[tokio::test]
async fn a_client_that_goes_away_after_its_last_byte_does_not_hurt_the_group() {
    let s = setup();
    let put = |name: &'static str| {
        let engine = s.engine.clone();
        tokio::spawn(async move { engine.put(&key(name), body(b"bytes")).await })
    };
    s.store.hold_syncs();
    let gone = put("gone");
    s.store.sync_started(1).await; // all of its bytes are in the store
    gone.abort();
    let gone = gone.await;
    let others = [put("one"), put("two")];
    s.store.release_syncs();
    assert!(gone.unwrap_err().is_cancelled());
    for other in others {
        assert_eq!(other.await.unwrap(), Ok(()));
    }
    assert_eq!(s.index.len(), 3, "its entry is stored too");
}
