//! The rules of the engine, on in-memory parts.

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::{FutureExt, StreamExt, TryStreamExt, stream};
use slicecache_api::{
    ActionCache, BodyStream, Cache, ChunkId, ChunkStore, Clock, Entry, EntryKey, Error, Frontend,
    Namespace, Offer, PeerCounters, PeerId, PeerService, PendingLog, Root, Stats,
};
use slicecache_core::{
    AskAllPeers, BLIND_FOR, CHECK_EVERY, COPY_WAIT, Chunkers, Durability, Engine, FETCH_CEILING,
    FETCH_FLOOR, FIND_FLOOR, FIND_WAIT, FixedChunker, KEEP_FOR, Limits, LruLimit, MemFrontend,
    MemIndex, MemPendingLog, MemStore, MemTransport, Parts, REST, SizeLimit, VirtualClock,
};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;

/// An engine and the parts that a test looks at.
struct Setup {
    engine: Arc<Engine>,
    store: MemStore,
    index: Arc<MemIndex>,
    clock: Arc<VirtualClock>,
    transport: Arc<MemTransport>,
    log: Arc<MemPendingLog>,
    /// A clone of the counters in the parts of the engine.
    peer_counters: PeerCounters,
}

const NO_LIMITS: Limits = Limits {
    max_entry_bytes: u64::MAX,
    commit_wait: Duration::ZERO,
    durability: Durability::Immediate,
};

/// Lazy durability with an interval that a test ends only on purpose.
const LAZY: Limits = Limits {
    durability: Durability::Lazy {
        interval: HOUR,
        max_pending: 1000,
    },
    ..NO_LIMITS
};

const HOUR: Duration = Duration::from_secs(3600);

fn setup() -> Setup {
    start(NO_LIMITS, MemStore::default())
}

fn start(limits: Limits, store: MemStore) -> Setup {
    start_with(limits, store, None)
}

fn start_with(limits: Limits, store: MemStore, max_bytes: Option<u64>) -> Setup {
    start_on(limits, store, Arc::new(MemIndex::default()), max_bytes)
}

/// An engine on a store and an index that another engine may have used.
fn start_on(
    limits: Limits,
    store: MemStore,
    index: Arc<MemIndex>,
    max_bytes: Option<u64>,
) -> Setup {
    let log = Arc::new(MemPendingLog::default());
    start_after(limits, store, index, log, max_bytes)
}

/// The same with a pending log that another engine may have left.
fn start_after(
    limits: Limits,
    store: MemStore,
    index: Arc<MemIndex>,
    log: Arc<MemPendingLog>,
    max_bytes: Option<u64>,
) -> Setup {
    let clock = VirtualClock::new();
    let transport = Arc::new(MemTransport::default());
    let go = Arc::new(FixedChunker(4096));
    let peer_counters = PeerCounters::default();
    let parts = Parts {
        store: Arc::new(store.clone()),
        index: index.clone(),
        chunkers: Chunkers {
            default: Arc::new(FixedChunker(8192)),
            by_namespace: HashMap::from([("go".to_owned(), go as _)]),
        },
        peers: Arc::new(AskAllPeers(transport.clone())),
        transport: transport.clone(),
        clock: clock.clone(),
        eviction: max_bytes.map(|max_bytes| Arc::new(policy(max_bytes)) as _),
        timings: None,
        pending_log: log.clone(),
        peer_counters: peer_counters.clone(),
    };
    Setup {
        engine: Engine::start(parts, limits),
        store,
        index,
        clock,
        transport,
        log,
        peer_counters,
    }
}

impl Setup {
    async fn put(&self, key: &EntryKey, bytes: &[u8]) {
        self.engine.put(key, None, body(bytes)).await.unwrap();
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

    async fn stats(&self) -> Stats {
        self.engine.stats().await.unwrap()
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
    let put = s.engine.put(&key("key"), None, body).await;
    assert!(matches!(put, Err(Error::Incomplete(_))));
    assert_eq!(s.index.len(), 0);
}

#[tokio::test]
async fn a_body_over_the_limit_is_refused_and_stores_nothing() {
    let limits = Limits {
        max_entry_bytes: MIB as u64,
        ..NO_LIMITS
    };
    let s = start(limits, MemStore::default());
    let too_large = Err(Error::TooLarge { limit: MIB as u64 });
    let put = s.engine.put(&key("key"), None, body(&data(MIB + 1))).await;
    assert_eq!(put, too_large);

    let (endless, produced) = lazy_body(usize::MAX, |_| ());
    assert_eq!(s.engine.put(&key("key"), None, endless).await, too_large);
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
    s.engine.put(&key("key"), None, body).await.unwrap();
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
    let limits = Limits {
        commit_wait: wait,
        ..NO_LIMITS
    };
    let s = start(limits, MemStore::default());
    let engine = s.engine.clone();
    let put = tokio::spawn(async move { engine.put(&key("key"), None, body(b"bytes")).await });
    s.clock.pending(1).await; // the put is in the queue
    let mut stop = s.engine.stop().boxed();
    assert!((&mut stop).now_or_never().is_none());
    s.clock.advance(wait);
    stop.await;
    assert_eq!(put.await.unwrap(), Ok(()));
    assert_eq!(s.get(&key("key")).await.unwrap(), b"bytes");

    let late = s.engine.put(&key("late"), None, body(b"bytes")).await;
    assert!(matches!(late, Err(Error::Unavailable(_))));
}

#[tokio::test]
async fn a_client_that_goes_away_after_its_last_byte_does_not_hurt_the_group() {
    let s = setup();
    let put = |name: &'static str| {
        let engine = s.engine.clone();
        tokio::spawn(async move { engine.put(&key(name), None, body(b"bytes")).await })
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

const EVERY: Duration = Duration::from_secs(15);

fn with_maintenance() -> Setup {
    let store = MemStore::default();
    store.set_maintain_every(EVERY);
    start(NO_LIMITS, store)
}

#[tokio::test]
async fn maintenance_runs_on_the_injected_clock() {
    let s = with_maintenance();
    for runs in 0..3 {
        // The loop sleeps again when a run has ended.
        s.clock.pending(1).await;
        assert_eq!(s.store.maintains(), runs);
        s.clock.advance(EVERY);
    }
}

#[tokio::test]
async fn a_failed_maintenance_run_does_not_end_the_loop() {
    let s = with_maintenance();
    s.store.fail_next_maintain();
    for runs in 0..3 {
        s.clock.pending(1).await;
        assert_eq!(s.store.maintains(), runs);
        assert_eq!(s.stats().await.errors, runs.min(1) as u64);
        s.clock.advance(EVERY);
    }
}

#[tokio::test]
async fn stop_ends_the_maintenance_loop() {
    let s = with_maintenance();
    s.clock.pending(1).await;
    s.engine.stop().await;
    assert!(s.clock.pending(1).now_or_never().is_none());
}

#[tokio::test]
async fn the_counters_tell_what_happened() {
    let limits = Limits {
        max_entry_bytes: 3 * MIB as u64,
        ..NO_LIMITS
    };
    let s = start(limits, MemStore::default());
    s.put(&key("small"), b"bytes").await;
    s.put(&key("large"), &data(3 * MIB)).await;
    s.put(&key("damaged"), b"bytes").await;
    let refused = s
        .engine
        .put(&key("refused"), None, body(&data(3 * MIB + 1)))
        .await;
    refused.unwrap_err();
    s.get(&key("small")).await.unwrap();
    s.get(&key("large")).await.unwrap();
    s.store.damage_chunk(&s.entry(&key("damaged")).root, 0);
    assert_eq!(s.get(&key("damaged")).await, None);
    assert_eq!(s.get(&key("unknown")).await, None);

    let expected = Stats {
        hits: 2,
        misses: 2,
        puts: 3,
        errors: 2,
        evicted: 0,
        refused: 0,
        bytes_served_local: 3 * MIB as u64 + 5,
        bytes_served_peers: 0,
        bytes_received: 0,
        bytes_sent: 0,
        bad_chunks: 0,
        peers: 0,
        uptime_seconds: 0,
        entries: 2, // the damaged one was removed
        entry_bytes: 3 * MIB as u64 + 5,
        disk_bytes: 3 * MIB as u64 + 10, // nothing deletes its data yet
        lost_puts: 0,
        pending_puts: 0,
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
        peer_timeouts: 0,
        peer_faults: 0,
        peers_skipped: 0,
        peer_switches: 0,
    };
    assert_eq!(s.stats().await, expected);

    // Only the bytes that the front end took are counted.
    let mut hit = s.engine.get(&key("large")).await.unwrap();
    let window = hit.body.next().await.unwrap().unwrap();
    drop(hit);
    let more = s.stats().await.bytes_served_local - expected.bytes_served_local;
    assert_eq!(more, window.len() as u64);
}

#[tokio::test]
async fn uptime_comes_from_the_injected_clock() {
    let s = setup();
    assert_eq!(s.stats().await.uptime_seconds, 0);
    s.clock.advance(Duration::from_secs(90));
    assert_eq!(s.stats().await.uptime_seconds, 90);
}

#[tokio::test]
async fn two_engines_do_not_share_counters() {
    let (one, two) = (setup(), setup());
    one.put(&key("key"), b"bytes").await;
    two.get(&key("key")).await;
    assert_eq!((one.stats().await.puts, one.stats().await.misses), (1, 0));
    assert_eq!((two.stats().await.puts, two.stats().await.misses), (0, 1));
}

#[tokio::test]
async fn the_in_memory_front_end_serves_the_engine() {
    let s = setup();
    let (frontend, client) = MemFrontend::new();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let engine = s.engine.clone();
    let shutdown = stopped.map(|_| ()).boxed();
    let serve = tokio::spawn(async move { frontend.serve(engine, shutdown).await });

    let cache = client.cache().await;
    cache.put(&key("key"), None, body(b"bytes")).await.unwrap();
    let hit = cache.get(&key("key")).await.unwrap();
    assert_eq!(read(hit.body).await.unwrap(), b"bytes");
    assert!(!serve.is_finished());
    stop.send(()).unwrap();
    assert_eq!(serve.await.unwrap(), Ok(()));
}

/// The size of one entry. The numbers of these tests are in this unit.
const MB: u64 = 1_000_000;

/// The disk must have 1 MB free, and 2 MB of entries may always stay.
fn policy(max_bytes: u64) -> LruLimit {
    LruLimit {
        size: SizeLimit::Fixed(max_bytes),
        free_bytes: MB,
        floor_bytes: 2 * MB,
    }
}

fn one() -> Vec<u8> {
    data(MB as usize)
}

/// An engine with a size limit and one entry of 1 MB for each name. They were not used for a
/// long time.
async fn limited(max_bytes: u64, names: &[&str]) -> Setup {
    let s = start_with(NO_LIMITS, MemStore::default(), Some(max_bytes));
    for name in names {
        s.put(&key(name), &one()).await;
    }
    s.check_size().await;
    s.later(KEEP_FOR).await;
    s
}

impl Setup {
    /// Let the engine look at the size one time, to the end.
    async fn check_size(&self) {
        self.later(CHECK_EVERY).await;
    }

    async fn later(&self, d: Duration) {
        self.clock.pending(2).await;
        self.clock.advance(d);
        self.clock.pending(2).await;
    }

    fn held(&self) -> Vec<String> {
        let entries = self.index.by_last_use().unwrap().into_iter();
        entries
            .map(|(key, _)| String::from_utf8(key.key().to_vec()).unwrap())
            .collect()
    }

    async fn try_put(&self, name: &str) -> Result<(), Error> {
        self.engine.put(&key(name), None, body(&one())).await
    }
}

#[tokio::test]
async fn far_from_the_limit_nothing_is_collected() {
    let s = limited(3 * MB, &["a", "b"]).await;
    assert_eq!((s.held().len(), s.store.collects()), (2, 0));
}

#[tokio::test]
async fn a_put_that_fills_the_cache_starts_the_removal_at_once() {
    let s = limited(9_500_000, &["a", "b", "c", "d", "e", "f", "g", "h"]).await;
    s.get(&key("a")).await.unwrap();
    s.put(&key("i"), &one()).await; // 9 MB
    s.later(Duration::from_secs(5)).await; // not a minute
    assert_eq!(s.held(), ["d", "e", "f", "g", "h", "i", "a"]);
    let stats = s.stats().await;
    assert_eq!((stats.evicted, stats.errors, stats.refused), (2, 0, 0));
    assert_eq!(s.get(&key("b")).await, None);
    assert_eq!(s.get(&key("a")).await.unwrap(), one());
}

/// The second build must find what the first one stored.
#[tokio::test]
async fn a_build_that_is_larger_than_the_limit_keeps_its_first_entries() {
    let s = limited(5_500_000, &[]).await;
    for build in 0..3 {
        let mut hits = 0;
        for n in 0..12 {
            let name = n.to_string();
            match s.get(&key(&name)).await {
                Some(bytes) => hits += usize::from(bytes == one()),
                None => {
                    let _ = s.try_put(&name).await;
                }
            }
            assert!(s.stats().await.disk_bytes <= 5_500_000);
            s.check_size().await;
        }
        assert_eq!(hits, if build == 0 { 0 } else { 5 });
    }
    assert_eq!(s.held(), ["0", "1", "2", "3", "4"]);
    let stats = s.stats().await;
    assert_eq!((stats.evicted, stats.errors), (0, 0));
    // After a time with no use, another build gets the space.
    s.later(KEEP_FOR).await;
    let _ = s.try_put("new").await;
    s.later(Duration::from_secs(5)).await;
    s.try_put("new").await.unwrap();
}

/// The cache is never over the limit, also when many puts run at the same time.
#[tokio::test]
async fn puts_at_the_same_time_stay_below_the_limit() {
    let s = limited(10 * MB, &[]).await;
    let names: Vec<String> = (0..40).map(|n| n.to_string()).collect();
    let puts = names.iter().map(|name| s.try_put(name));
    let results = futures_util::future::join_all(puts).await;
    let stored = results.iter().filter(|result| result.is_ok()).count();
    assert!((1..=9).contains(&stored), "{stored}");
    assert!(
        results
            .iter()
            .all(|r| matches!(r, Ok(()) | Err(Error::Full)))
    );
    let stats = s.stats().await;
    assert!(stats.disk_bytes <= 10 * MB, "{}", stats.disk_bytes);
    assert_eq!((stats.refused, stats.errors), (40 - stored as u64, 0));
}

/// A part of a refused put would be garbage that takes the space of entries.
#[tokio::test]
async fn a_put_that_tells_its_length_is_refused_before_it_writes() {
    let s = limited(5 * MB, &[]).await;
    let big = data(6 * MB as usize);
    let put = s.engine.put(&key("big"), Some(6 * MB), body(&big)).await;
    assert_eq!((put, s.store.accepted_bytes()), (Err(Error::Full), 0));
    let put = s.engine.put(&key("big"), None, body(&big)).await;
    assert_eq!(put, Err(Error::Full));
    // The store writes the part with its next sync, and only then the size is right.
    let syncs = s.store.syncs();
    assert!(s.store.accepted_bytes() > 0);
    let put = s.engine.put(&key("big"), Some(6 * MB), body(&big)).await;
    assert_eq!(put, Err(Error::Full));
    assert!(s.store.syncs() > syncs);
}

/// The cache is at 86%, so without the refused put nothing would go.
#[tokio::test]
async fn a_refused_put_makes_old_entries_go() {
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
    let s = limited(10_500_000, &names).await;
    s.check_size().await;
    assert_eq!(s.held(), names);
    let two = data(2 * MB as usize);
    let put = s.engine.put(&key("new"), Some(2 * MB), body(&two)).await;
    assert_eq!(put, Err(Error::Full));
    s.check_size().await;
    assert_eq!(s.held(), names[1..]);
    let put = s.engine.put(&key("new"), Some(2 * MB), body(&two)).await;
    assert_eq!(put, Ok(()));
}

#[tokio::test]
async fn garbage_goes_before_any_entry() {
    // The second put of a key leaves the data of the first one.
    let s = limited(4 * MB, &["a", "a", "b"]).await;
    s.store.set_disk(100 * MB, 96_500_000);
    s.check_size().await;
    assert_eq!(s.held(), ["a", "b"]);
    assert_eq!(
        (s.stats().await.disk_bytes, s.store.collects()),
        (2 * MB, 1)
    );
}

/// Below the limit, the copies of a collection get half of the space that is left under it, so
/// the cache stays below the limit also during the collection.
#[tokio::test]
async fn near_the_limit_the_copies_get_half_of_the_space_under_it() {
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
    let s = limited(10_500_000, &names).await;
    let two = data(2 * MB as usize);
    let put = s.engine.put(&key("new"), Some(2 * MB), body(&two)).await;
    assert_eq!(put, Err(Error::Full));
    s.check_size().await;
    // 98% of 10.5 MB is 10.29 MB, and 9 MB are used.
    assert_eq!(s.store.rooms(), [645_000, 645_000]);
}

/// Ten entries of 1 MB, which share their chunks `shared` times, and then a restart with a lower
/// limit (#159). Puts stop below a limit, so only the lower limit brings the cache over it.
async fn over_a_lower_limit(shared: u64, limit: u64) -> Setup {
    let names: Vec<String> = (0..10).map(|n| n.to_string()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let s = limited(u64::MAX, &names).await;
    s.engine.stop().await;
    s.store.share_chunks(shared);
    start_on(NO_LIMITS, s.store.clone(), s.index.clone(), Some(limit))
}

/// The entries that went before the end of the next collection, which is collection `n` of the
/// store.
async fn evicted_in_collection(s: &Setup, n: usize) -> u64 {
    s.store.hold_collections();
    s.clock.pending(2).await;
    s.clock.advance(CHECK_EVERY);
    s.store.collections_looked(n).await;
    let evicted = s.stats().await.evicted;
    s.store.release_collections();
    s.clock.pending(2).await;
    evicted
}

/// A first collection that evicts nothing cannot bring the cache below the limit, and on a large
/// store it takes long. Meanwhile each put is refused (#159).
#[tokio::test]
async fn a_cache_over_a_lower_limit_evicts_in_its_first_collection() {
    let s = over_a_lower_limit(1, 6 * MB).await;
    assert_eq!(evicted_in_collection(&s, 1).await, 6);
    assert_eq!(s.store.collects(), 1);
    assert_eq!(s.held(), ["6", "7", "8", "9"]);
    let stats = s.stats().await;
    assert_eq!(
        (stats.disk_bytes, stats.refused, stats.errors),
        (4 * MB, 0, 0)
    );
    s.try_put("new").await.unwrap();
    // The collection came to its end, so after a restart with a lower limit it is the same.
    s.engine.stop().await;
    let s = start_on(NO_LIMITS, s.store.clone(), s.index.clone(), Some(2 * MB));
    assert_eq!(evicted_in_collection(&s, 2).await, 4);
    assert_eq!(s.held(), ["new"]);
}

/// The disk has space, so the copies may use it for the time of the collection. With no room,
/// a collection of SliceFS copies a few packs in each round, and each round looks at the whole
/// store (#159).
#[tokio::test]
async fn the_copies_of_a_cache_over_a_lower_limit_get_the_space_of_the_disk() {
    let s = over_a_lower_limit(1, 6 * MB).await;
    s.store.set_disk(100 * MB, 50 * MB); // 40 MB are free, and 1 MB must stay free
    s.check_size().await;
    // 98% of the 49 MB that the disk gives the cache, less the 10 MB that it uses, and half of it.
    assert_eq!(s.store.rooms(), [19_010_000]);
    assert_eq!(s.held(), ["6", "7", "8", "9"]);
    let stats = s.stats().await;
    assert_eq!(
        (stats.disk_bytes, stats.evicted, stats.refused, stats.errors),
        (4 * MB, 6, 0, 0)
    );
    s.try_put("new").await.unwrap();
}

/// The collection of an eviction does not end, for example because the cache stops, and the
/// entries share chunks, so they are still larger than the limit. After the restart, a
/// collection frees the data of the evicted entries before more entries go. Else the eviction
/// would count that data, and each stop during a long collection would remove more entries.
#[tokio::test]
async fn after_a_restart_a_collection_comes_before_the_next_eviction() {
    let s = over_a_lower_limit(2, 2_500_000).await; // 10 MB of entries on 5 MB of disk
    s.store.fail_next_collect();
    s.check_size().await;
    assert_eq!(s.held(), ["6", "7", "8", "9"]);
    let stats = s.stats().await;
    assert_eq!((stats.disk_bytes, stats.errors), (5 * MB, 1));
    s.engine.stop().await;
    let s = start_on(NO_LIMITS, s.store.clone(), s.index.clone(), Some(2_500_000));
    s.check_size().await;
    assert_eq!(s.held(), ["6", "7", "8", "9"]);
    assert_eq!(s.stats().await.disk_bytes, 2 * MB);
    assert_eq!(s.store.collects(), 1);
}

/// The same with no restart.
#[tokio::test]
async fn over_a_lower_limit_collections_that_fail_again_and_again_do_not_empty_the_cache() {
    let s = over_a_lower_limit(2, 2_500_000).await;
    for _ in 0..5 {
        s.store.fail_next_collect();
        s.check_size().await;
    }
    assert_eq!((s.held().len(), s.stats().await.errors), (4, 5));
    s.check_size().await;
    assert_eq!(s.held(), ["6", "7", "8", "9"]);
    assert_eq!(s.stats().await.disk_bytes, 2 * MB);
}

/// Entries that are smaller than the limit did not bring the cache over it: garbage did.
#[tokio::test]
async fn garbage_goes_before_any_entry_also_over_a_lower_limit() {
    let s = limited(u64::MAX, &["a", "a", "a", "a", "a", "a", "a", "b"]).await;
    s.engine.stop().await;
    let s = start_on(NO_LIMITS, s.store.clone(), s.index.clone(), Some(4 * MB));
    s.check_size().await;
    assert_eq!(s.held(), ["a", "b"]);
    assert_eq!(s.stats().await.disk_bytes, 2 * MB);
}

/// Other programs need the disk, and that puts the cache over its limit.
async fn over(names: &[&str], room: u64) -> Setup {
    let s = limited(u64::MAX, names).await;
    s.store.set_disk(100 * MB, 99 * MB - room);
    s
}

#[tokio::test]
async fn a_collection_that_fails_again_and_again_does_not_empty_the_cache() {
    let s = over(&["a", "b", "c", "d"], 3 * MB).await;
    for _ in 0..5 {
        s.store.fail_next_collect();
        s.check_size().await;
    }
    assert_eq!((s.held().len(), s.stats().await.errors), (4, 5));
    s.check_size().await;
    assert_eq!(s.held(), ["c", "d"]);
}

#[tokio::test]
async fn a_collection_removes_entries_with_lost_data() {
    let s = over(&["a", "b", "c"], 2_500_000).await;
    s.store.lose_chunk(&s.entry(&key("b")).root, 0);
    s.check_size().await;
    assert_eq!(s.held(), ["a", "c"]);
    assert_eq!(s.stats().await.evicted, 0);
}

#[tokio::test]
async fn an_entry_that_is_stored_again_during_a_collection_stays() {
    let s = limited(10 * MB, &["a", "b", "c"]).await;
    s.store.set_disk(100 * MB, 96 * MB);
    s.store.lose_chunk(&s.entry(&key("b")).root, 0);
    s.store.hold_collections();
    s.clock.advance(CHECK_EVERY);
    s.store.collections_looked(1).await;
    s.store.set_disk(u64::MAX, 0);
    s.store.set_next_root(s.entry(&key("b")).root);
    s.put(&key("b"), &one()).await;
    s.store.release_collections();
    s.clock.pending(2).await;
    assert_eq!(s.get(&key("b")).await.unwrap(), one());
}

#[tokio::test]
async fn the_stop_saves_the_order_of_use() {
    let s = limited(u64::MAX, &["a", "b"]).await;
    s.get(&key("a")).await.unwrap();
    assert_eq!(s.held(), ["a", "b"]);
    s.engine.stop().await;
    assert_eq!(s.held(), ["b", "a"]);
}

#[tokio::test]
async fn a_disk_that_gets_full_makes_the_cache_smaller() {
    let s = limited(u64::MAX, &["a", "b", "c", "d", "e"]).await;
    s.store.set_disk(100 * MB, 93 * MB); // 2 MB are free
    s.check_size().await;
    assert_eq!(s.held().len(), 5);
    s.store.set_disk(100 * MB, 95 * MB);
    // Also entries in use go, because the cache does not take the space of other programs.
    for name in ["a", "b", "c", "d", "e"] {
        s.get(&key(name)).await.unwrap();
    }
    s.check_size().await;
    // The room is 4 MB, and 80% of it is 3.2 MB.
    assert_eq!(s.held(), ["c", "d", "e"]);
    // Other programs take all the space. The cache keeps its floor.
    s.store.set_disk(100 * MB, 100 * MB);
    for _ in 0..5 {
        s.check_size().await;
        s.later(BLIND_FOR).await;
    }
    assert_eq!(s.held(), ["e"]);
}

#[tokio::test]
async fn the_cache_does_not_empty_itself_for_space_that_it_cannot_give() {
    let s = limited(u64::MAX, &["a", "b", "c", "d", "e"]).await;
    s.store.set_disk(100 * MB, 95 * MB);
    s.store.hold_space();
    for _ in 0..10 {
        s.check_size().await;
    }
    assert_eq!(s.held(), ["c", "d", "e"]);
    s.later(BLIND_FOR).await;
    s.check_size().await;
    assert!(s.held().len() < 3);
}

/// sccache ends its runtime and never stops the engine.
#[test]
fn the_end_of_the_runtime_saves_the_order_of_use() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let s = runtime.block_on(async {
        let s = limited(u64::MAX, &["a", "b"]).await;
        s.get(&key("a")).await.unwrap();
        s.clock.pending(2).await; // the loop has begun
        s
    });
    assert_eq!(s.held(), ["a", "b"]);
    drop(runtime);
    assert_eq!(s.held(), ["b", "a"]);
}

impl Setup {
    fn connect(&self, name: &str, peer: Arc<dyn PeerService>) {
        self.transport.connect(PeerId(name.into()), peer);
    }
}

#[tokio::test]
async fn an_entry_of_a_peer_comes_back_and_is_then_here_too() {
    let (a, b) = (setup(), setup());
    b.connect("a", a.engine.clone());
    let bytes = data(3 * MIB + 5);
    a.put(&key("key"), &bytes).await;
    a.put(&key("empty"), b"").await;
    assert!(b.get(&key("key")).await.unwrap() == bytes);
    assert_eq!(b.get(&key("empty")).await.unwrap(), b"");
    assert_eq!(b.get(&key("unknown")).await, None);
    b.engine.settled().await; // the commits of the copies
    let stats = b.stats().await;
    assert_eq!((stats.hits, stats.misses, stats.errors), (2, 1, 0));
    assert_eq!((stats.entries, stats.peers), (2, 1));
    let len = bytes.len() as u64;
    assert_eq!((stats.bytes_served_peers, stats.bytes_received), (len, len));

    let finds = b.transport.finds();
    assert!(b.get(&key("key")).await.unwrap() == bytes);
    assert_eq!(b.transport.finds(), finds);
    assert_eq!(b.stats().await.bytes_served_local, len);
}

/// A copy is served from the root that it wrote: each chunk was checked when it came in, so
/// the get reads one window (1 MiB) before its first byte, not the whole entry.
#[tokio::test]
async fn a_copy_is_served_without_a_full_read() {
    for limits in [NO_LIMITS, LAZY] {
        let (a, b) = (setup(), start(limits, MemStore::default()));
        b.connect("a", a.engine.clone());
        let bytes = data(3 * MIB);
        a.put(&key("key"), &bytes).await;
        let hit = b.engine.get(&key("key")).await.unwrap();
        let read_first = b.store.read_bytes();
        assert!(read_first <= MIB as u64, "first read: {read_first}");
        assert!(read(hit.body).await.unwrap() == bytes);
        let stats = b.stats().await;
        assert_eq!((stats.hits, stats.misses, stats.errors), (1, 0, 0));
        assert_eq!(stats.bytes_served_peers, bytes.len() as u64);
        b.engine.settled().await;
    }
}

/// The store opens again between the copy and the open of its root: the get is a miss, not a
/// hit with a broken body.
#[tokio::test]
async fn a_copy_of_an_old_epoch_is_not_served() {
    for limits in [NO_LIMITS, LAZY] {
        let (a, b) = (setup(), start(limits, MemStore::default()));
        b.connect("a", a.engine.clone());
        a.put(&key("key"), &data(100 * KIB)).await;
        b.store.reopen_at_next_open();
        assert_eq!(b.engine.get(&key("key")).await.map(|hit| hit.len), None);
        // A background commit of the copy may pass or fail with the reopen: it is not counted
        // here.
        b.engine.settled().await;
        let stats = b.stats().await;
        assert_eq!((stats.hits, stats.misses), (0, 1));
        assert_eq!(stats.bytes_served_peers, 0);
    }
}

#[tokio::test]
async fn only_chunks_that_are_not_here_are_fetched_and_each_one_time() {
    let (a, b) = (setup(), setup());
    b.connect("a", a.engine.clone());
    let mut bytes = data(MIB);
    b.put(&key("old"), &bytes).await;
    bytes[500_000] ^= 1;
    bytes.extend([7; 4 * 8192]); // the same chunk four times
    a.put(&key("new"), &bytes).await;
    assert!(b.get(&key("new")).await.unwrap() == bytes);
    assert_eq!(b.transport.fetched().len(), 2);
}

#[tokio::test]
async fn a_damaged_entry_comes_again_from_a_peer() {
    let (a, b) = (setup(), setup());
    b.connect("a", a.engine.clone());
    for s in [&a, &b] {
        s.put(&key("key"), b"bytes").await;
    }
    b.store.damage_chunk(&b.entry(&key("key")).root, 0);
    assert_eq!(b.get(&key("key")).await.unwrap(), b"bytes");
    b.engine.settled().await; // the commit of the copy
    assert_eq!(b.get(&key("key")).await.unwrap(), b"bytes");
    assert_eq!(b.transport.finds(), 1, "the copy is here now");
}

/// The local and the fetched chunks of a copy.
const LOCAL: usize = 5;
const FETCHED: usize = 3;

/// Machine `a` has the first [`LOCAL`] chunks of the entry "key" of machine `b` in its entry
/// "old"; the other [`FETCHED`] chunks are only on `b`. It gives the bytes of "key" and its
/// chunks.
async fn partly_here(a: &Setup, b: &Setup) -> (Vec<u8>, Vec<ChunkId>) {
    let bytes = data((LOCAL + FETCHED) * 8192);
    a.put(&key("old"), &bytes[..LOCAL * 8192]).await;
    b.put(&key("key"), &bytes).await;
    let ids = b.store.chunks(&b.entry(&key("key")).root).unwrap();
    assert_eq!(ids.len(), LOCAL + FETCHED);
    (bytes, ids)
}

/// The reads, the hashes and the links of chunks in a store.
fn chunk_work(store: &MemStore) -> (u64, u64, u64) {
    (store.chunk_reads(), store.hashes(), store.links())
}

#[tokio::test]
async fn a_copy_reads_each_local_chunk_once_and_hashes_each_fetched_chunk_once() {
    let (a, b) = (setup(), setup());
    let (bytes, ids) = partly_here(&a, &b).await;
    a.connect("b", b.engine.clone());
    let before = chunk_work(&a.store);
    assert!(a.get(&key("key")).await.unwrap() == bytes);
    let after = chunk_work(&a.store);
    let work = (after.0 - before.0, after.1 - before.1, after.2 - before.2);
    let (local, fetched) = (LOCAL as u64, FETCHED as u64);
    assert_eq!(work, (local, fetched, local), "(reads, hashes, links)");
    assert_eq!(a.transport.fetched(), ids[LOCAL..]);
}

#[tokio::test]
async fn a_damaged_local_chunk_is_fetched_in_the_same_get() {
    let (a, b) = (setup(), setup());
    let (bytes, ids) = partly_here(&a, &b).await;
    a.connect("b", b.engine.clone());
    a.store.damage_chunk(&a.entry(&key("old")).root, 1);
    let before = chunk_work(&a.store);
    assert!(a.get(&key("key")).await.unwrap() == bytes);
    let after = chunk_work(&a.store);
    let work = (after.0 - before.0, after.1 - before.1, after.2 - before.2);
    let (local, fetched) = (LOCAL as u64 - 1, FETCHED as u64 + 1);
    assert_eq!(work, (local, fetched, local), "(reads, hashes, links)");
    let expected: Vec<ChunkId> = [&ids[1..2], &ids[LOCAL..]].concat();
    assert_eq!(a.transport.fetched(), expected);
    let stats = a.stats().await;
    assert_eq!((stats.bad_chunks, stats.peer_faults), (0, 0));
}

/// A peer that opens the store of the other machine again, as a collection there does, when it
/// is first asked for chunks.
struct Collecting {
    peer: Arc<Engine>,
    there: MemStore,
    done: AtomicBool,
}

#[async_trait]
impl PeerService for Collecting {
    async fn offer(&self, key: &EntryKey) -> Result<Option<Offer>, Error> {
        self.peer.offer(key).await
    }

    async fn chunks(&self, ids: &[ChunkId], max_bytes: usize) -> Result<Vec<Bytes>, Error> {
        if !self.done.swap(true, Relaxed) {
            self.there.reopen();
        }
        self.peer.chunks(ids, max_bytes).await
    }
}

#[tokio::test]
async fn a_collection_during_a_copy_is_a_miss_and_no_fault_of_the_peer() {
    let (a, b) = (setup(), setup());
    let (bytes, _) = partly_here(&a, &b).await;
    let collecting = Collecting {
        peer: b.engine.clone(),
        there: a.store.clone(),
        done: AtomicBool::new(false),
    };
    a.connect("b", Arc::new(collecting));
    assert_eq!(a.get(&key("key")).await, None);
    let stats = a.stats().await;
    let faults = (stats.peer_faults, stats.peer_timeouts, stats.bad_chunks);
    assert_eq!(
        faults,
        (0, 0, 0),
        "(peer faults, peer timeouts, bad chunks)"
    );
    assert_eq!(a.index.get(&key("key")).unwrap(), None);

    let finds = a.transport.finds();
    assert!(a.get(&key("key")).await.unwrap() == bytes);
    assert_eq!(a.transport.finds(), finds + 1, "the peer is asked again");
}

/// A peer with one entry that does not do what it should.
struct BadPeer {
    offer: Option<Offer>,
    /// `None`: it does not answer.
    chunks: Option<Result<Vec<Bytes>, Error>>,
    asked: Notify,
}

impl BadPeer {
    fn new(offer: Option<Offer>, chunks: Option<Result<Vec<Bytes>, Error>>) -> Arc<BadPeer> {
        let asked = Notify::new();
        Arc::new(BadPeer {
            offer,
            chunks,
            asked,
        })
    }
}

#[async_trait]
impl PeerService for BadPeer {
    async fn offer(&self, _: &EntryKey) -> Result<Option<Offer>, Error> {
        if self.offer.is_none() {
            self.asked.notify_one();
            std::future::pending().await
        }
        Ok(self.offer.clone())
    }

    async fn chunks(&self, _: &[ChunkId], _: usize) -> Result<Vec<Bytes>, Error> {
        if self.chunks.is_none() {
            self.asked.notify_one();
            std::future::pending().await
        }
        self.chunks.clone().unwrap()
    }
}

/// What a good peer offers for `bytes`.
async fn offer_of(bytes: &[u8]) -> Offer {
    let s = setup();
    s.put(&key("key"), bytes).await;
    s.engine.offer(&key("key")).await.unwrap().unwrap()
}

/// A peer is skipped after 3 faults in a row, not after 1 (plan 14-07), so it holds up three
/// gets, each by its find deadline, and then none until its skip ends.
#[tokio::test]
async fn a_peer_that_does_not_say_what_it_has_holds_up_three_gets_only() {
    let s = setup();
    let silent = BadPeer::new(None, None);
    s.connect("silent", silent.clone());
    let key = key("key");
    for finds in 1..=3 {
        let wait = async {
            silent.asked.notified().await;
            s.clock.advance(FIND_WAIT);
        };
        assert!(tokio::join!(s.get(&key), wait).0.is_none());
        assert_eq!(s.transport.finds(), finds);
    }
    assert_eq!(s.get(&key).await, None);
    assert_eq!(s.transport.finds(), 3);

    s.clock.advance(REST);
    let wait = async {
        silent.asked.notified().await;
        s.clock.advance(FIND_WAIT);
    };
    assert!(tokio::join!(s.get(&key), wait).0.is_none());
    assert_eq!(s.transport.finds(), 4);
}

#[tokio::test]
async fn a_fetch_with_no_answer_ends_at_its_deadline() {
    let s = setup();
    let frozen = BadPeer::new(Some(offer_of(b"bytes").await), None);
    s.connect("frozen", frozen.clone());
    let (wanted, wait) = (key("key"), async {
        frozen.asked.notified().await;
        s.clock.pending(2).await; // the deadline of the fetch and that of the get
        s.clock.advance(FETCH_CEILING);
    });
    assert!(tokio::join!(s.get(&wanted), wait).0.is_none());
    assert_eq!(s.clock.now(), FETCH_CEILING);
    let stats = s.stats().await;
    assert_eq!((stats.peer_timeouts, stats.peer_faults), (1, 0));
}

/// The four peer counts of the stats: timeouts, other faults, skipped peers and switches.
fn peer_counts(stats: &Stats) -> (u64, u64, u64, u64) {
    let Stats {
        peer_timeouts,
        peer_faults,
        peers_skipped,
        peer_switches,
        ..
    } = *stats;
    (peer_timeouts, peer_faults, peers_skipped, peer_switches)
}

/// A peer is skipped after 3 faults in a row (plan 14-07), so each fault comes three times
/// before the skip.
#[tokio::test]
async fn each_kind_of_peer_fault_is_counted() {
    let s = setup();
    let offer = offer_of(b"bytes").await;
    for name in ["a", "b"] {
        let broken = Some(Err(Error::Unavailable("broken".into())));
        s.connect(name, BadPeer::new(Some(offer.clone()), broken));
    }
    // The copy from the second peer starts after the copy from the first one failed.
    for n in 1..=3 {
        assert_eq!(s.get(&key("key")).await, None);
        assert_eq!(peer_counts(&s.stats().await), (0, 2 * n, 0, n));
    }

    // The two peers that failed are skipped, and the new one does not say what it has.
    let silent = BadPeer::new(None, None);
    s.connect("silent", silent.clone());
    for n in 1..=3 {
        let (wanted, wait) = (key("key"), async {
            silent.asked.notified().await;
            s.clock.pending(2).await; // the deadline of the find and that of the get
            s.clock.advance(FIND_WAIT);
        });
        assert!(tokio::join!(s.get(&wanted), wait).0.is_none());
        assert_eq!(peer_counts(&s.stats().await), (n, 6, 2 * n, 3));
    }
    assert_eq!(s.clock.now(), 3 * FIND_WAIT);

    // All three are skipped: the next get asks none of them.
    assert_eq!(s.transport.finds(), 9);
    assert_eq!(s.get(&key("key")).await, None);
    assert_eq!(s.transport.finds(), 9);
    assert_eq!(peer_counts(&s.stats().await), (3, 6, 9, 3));

    // Peers that have just removed the entry have no fault, so the next one is no switch.
    let s = setup();
    for name in ["a", "b"] {
        let gone = BadPeer::new(Some(offer.clone()), Some(Err(Error::Missing)));
        s.connect(name, gone);
    }
    assert_eq!(s.get(&key("key")).await, None);
    assert_eq!(s.transport.finds(), 2);
    assert_eq!(peer_counts(&s.stats().await), (0, 0, 0, 0));
}

#[tokio::test]
async fn the_counters_of_the_parts_are_the_ones_counted() {
    let s = setup();
    let frozen = BadPeer::new(Some(offer_of(b"bytes").await), None);
    s.connect("frozen", frozen.clone());
    let (wanted, wait) = (key("key"), async {
        frozen.asked.notified().await;
        s.clock.pending(2).await;
        s.clock.advance(FETCH_CEILING);
    });
    assert!(tokio::join!(s.get(&wanted), wait).0.is_none());
    assert_eq!(s.peer_counters.timeouts(), 1);
}

/// A copy that its client stops is one fault of its peer. A peer is skipped after 3 faults in
/// a row (plan 14-07), so three such copies skip it.
#[tokio::test]
async fn a_peer_rests_after_three_copies_that_the_client_stops() {
    let s = setup();
    let stalled = BadPeer::new(Some(offer_of(b"bytes").await), None);
    s.connect("stalled", stalled.clone());
    let wanted = key("key");
    for finds in 1..=3 {
        tokio::select! {
            _ = s.get(&wanted) => panic!("the peer does not answer"),
            () = stalled.asked.notified() => (),
        }
        assert_eq!(s.transport.finds(), finds);
    }
    assert_eq!(s.get(&key("key")).await, None);
    assert_eq!(s.transport.finds(), 3);
    // The copies did not end, but their peer did not miss a deadline.
    let stats = s.stats().await;
    assert_eq!(peer_counts(&stats), (0, 3, 1, 0));
}

/// A get that ends while the copy does local work (here a read of a local chunk on a slow disk)
/// is no fault of the peer: the peer did not hold up the get.
#[tokio::test]
async fn a_get_that_ends_in_local_work_is_no_fault_of_the_peer() {
    let (a, b) = (setup(), setup());
    partly_here(&a, &b).await;
    a.connect("b", b.engine.clone());
    a.store.hold_local_lens();
    let wanted = key("key");
    let ended = tokio::select! {
        _ = a.get(&wanted) => false,
        started = unless_hung(a.store.local_len_started(1)) => started.is_some(),
    };
    a.store.release_local_lens();
    assert!(ended, "the copy reads no local chunk");
    assert_eq!(peer_counts(&a.stats().await), (0, 0, 0, 0));
}

#[tokio::test]
async fn wrong_answers_are_not_stored_and_the_next_peer_is_tried() {
    let good = offer_of(b"bytes").await;
    let (short, long) = (
        Offer {
            len: 4,
            ..good.clone()
        },
        Offer {
            len: 6,
            ..good.clone()
        },
    );
    let right = || Some(Ok(vec![Bytes::from("bytes")]));
    let cases = [
        (&good, Some(Ok(vec![Bytes::from("bytez")])), 1),
        (&good, Some(Ok(vec![])), 0),
        (&good, Some(Ok(vec![Bytes::from("bytes"); 2])), 0),
        (&good, Some(Err(Error::Unavailable("broken".into()))), 0),
        (&short, right(), 0),
        (&long, right(), 0),
    ];
    for (offer, chunks, bad_chunks) in cases {
        let what = format!("{offer:?} {chunks:?}");
        let (s, a) = (setup(), setup());
        s.connect("bad", BadPeer::new(Some(offer.clone()), chunks));
        assert_eq!(s.get(&key("key")).await, None, "{what}");
        assert_eq!(s.stats().await.bad_chunks, bad_chunks, "{what}");
        assert_eq!(s.index.len(), 0, "{what}");

        s.clock.advance(REST);
        a.put(&key("key"), b"bytes").await;
        s.connect("good", a.engine.clone());
        assert_eq!(s.get(&key("key")).await.unwrap(), b"bytes", "{what}");
    }
}

#[tokio::test]
async fn a_peer_that_has_just_removed_the_entry_does_not_rest() {
    let s = setup();
    let offer = offer_of(b"bytes").await;
    s.connect("peer", BadPeer::new(Some(offer), Some(Err(Error::Missing))));
    for finds in 1..3 {
        assert_eq!(s.get(&key("key")).await, None);
        assert_eq!(s.transport.finds(), finds);
    }
}

/// What a [`ScriptedPeer`] does in one call.
#[derive(Clone)]
enum Act {
    /// The answer of its engine.
    Answer,
    /// No answer, ever.
    Freeze,
    /// The answer of its engine after this time on the clock of the test.
    Delay(Duration),
    /// This error.
    Fail(Error),
    /// The answer of its engine with the chunk at this index of the answer changed.
    Wrong(usize),
}

/// A peer that serves the entries of a real engine, and does in each call what its script
/// says.
struct ScriptedPeer {
    peer: Arc<Engine>,
    clock: Arc<VirtualClock>,
    /// The acts of the next finds, in order. After the last one it answers.
    finds: Mutex<VecDeque<Act>>,
    /// The acts of the next fetches, in order. After the last one it does `then`, so
    /// `fetches(vec![Act::Answer; n], Act::Freeze)` freezes from fetch call `n + 1`.
    fetches: Mutex<VecDeque<Act>>,
    then: Act,
    /// Told when a call begins to freeze.
    frozen: Notify,
    /// Told when a call begins its delay.
    delayed: Notify,
    /// Told when a find has its answer.
    offered: Notify,
}

impl ScriptedPeer {
    /// A peer that answers each call with the entries of `peer`. Its delays run on `clock`.
    fn new(peer: &Setup, clock: &Arc<VirtualClock>) -> ScriptedPeer {
        ScriptedPeer {
            peer: peer.engine.clone(),
            clock: clock.clone(),
            finds: Mutex::default(),
            fetches: Mutex::default(),
            then: Act::Answer,
            frozen: Notify::new(),
            delayed: Notify::new(),
            offered: Notify::new(),
        }
    }

    fn finds(self, acts: Vec<Act>) -> ScriptedPeer {
        *self.finds.lock().unwrap() = acts.into();
        self
    }

    fn fetches(self, acts: Vec<Act>, then: Act) -> ScriptedPeer {
        *self.fetches.lock().unwrap() = acts.into();
        ScriptedPeer { then, ..self }
    }

    async fn act(&self, act: Act) -> Result<(), Error> {
        match act {
            Act::Answer | Act::Wrong(_) => Ok(()),
            Act::Freeze => {
                self.frozen.notify_one();
                std::future::pending().await
            }
            Act::Delay(d) => {
                let delay = self.clock.sleep(d);
                self.delayed.notify_one();
                delay.await;
                Ok(())
            }
            Act::Fail(e) => Err(e),
        }
    }
}

#[async_trait]
impl PeerService for ScriptedPeer {
    async fn offer(&self, key: &EntryKey) -> Result<Option<Offer>, Error> {
        let act = self.finds.lock().unwrap().pop_front();
        self.act(act.unwrap_or(Act::Answer)).await?;
        let offer = self.peer.offer(key).await;
        self.offered.notify_one();
        offer
    }

    async fn chunks(&self, ids: &[ChunkId], max_bytes: usize) -> Result<Vec<Bytes>, Error> {
        let act = self.fetches.lock().unwrap().pop_front();
        let act = act.unwrap_or_else(|| self.then.clone());
        self.act(act.clone()).await?;
        let mut chunks = self.peer.chunks(ids, max_bytes).await?;
        if let Act::Wrong(i) = act {
            let mut wrong = chunks[i].to_vec();
            wrong[0] ^= 1;
            chunks[i] = wrong.into();
        }
        Ok(chunks)
    }
}

const MS: Duration = Duration::from_millis(1);
const SECOND: Duration = Duration::from_secs(1);

fn peer_id(name: &str) -> PeerId {
    PeerId(name.into())
}

/// A get of `key` from `s` while one find does not answer: it ends when the clock passes the
/// find deadline `deadline`, and not before.
async fn frozen_get(s: &Setup, key: &EntryKey, deadline: Duration) -> Option<Vec<u8>> {
    let wait = async {
        // The deadline of the find and that of the get.
        let asked = unless_hung(s.clock.pending(2)).await;
        asked.expect("the peer is not asked");
        s.clock.advance(deadline - MS);
        let early = s.clock.pending(2).now_or_never().is_some();
        assert!(early, "a deadline before {deadline:?}");
        s.clock.advance(MS);
    };
    tokio::join!(s.get(key), wait).0
}

/// B1: a peer that does not answer a find adds at most its find deadline to a get.
#[tokio::test]
async fn peer_health_a_frozen_find_costs_its_deadline_only() {
    let (s, a) = (setup(), setup());
    a.put(&key("key"), b"bytes").await;
    let frozen = ScriptedPeer::new(&a, &s.clock).finds(vec![Act::Freeze]);
    s.connect("frozen", Arc::new(frozen));
    assert_eq!(frozen_get(&s, &key("key"), FIND_WAIT).await, None);
    assert_eq!(s.clock.now(), FIND_WAIT);
    assert_eq!(peer_counts(&s.stats().await), (1, 0, 0, 0));

    // With a good peer too, the hit does not wait for the frozen one.
    let s = setup();
    let frozen = ScriptedPeer::new(&a, &s.clock).finds(vec![Act::Freeze]);
    s.connect("frozen", Arc::new(frozen));
    s.connect("good", a.engine.clone());
    let got = unless_hung(s.get(&key("key"))).await;
    assert_eq!(
        got.expect("the hit waits for the frozen peer").unwrap(),
        b"bytes"
    );
    assert_eq!(s.clock.now(), Duration::ZERO);
    assert_eq!(s.transport.finds_of(&peer_id("frozen")), 1);
    s.engine.settled().await; // the commit of the copy
}

/// B3: a slow fetch that ends before its deadline is no fault.
#[tokio::test]
async fn peer_health_a_slow_fetch_is_no_fault() {
    let (s, a) = (setup(), setup());
    // 9 chunks of 8 KiB: 3 fetch calls of 3 chunks, as `MemTransport` asks for at most
    // 20,000 bytes in one call. The 3 delays (6 s) are less than COPY_WAIT.
    let bytes = data(9 * 8192);
    a.put(&key("key"), &bytes).await;
    let slow = ScriptedPeer::new(&a, &s.clock).fetches(vec![], Act::Delay(2 * SECOND));
    s.connect("slow", Arc::new(slow));
    let wait = async {
        for _ in 0..3 {
            // The deadline of the get, the deadline of the fetch and the delay of the peer.
            s.clock.pending(3).await;
            s.clock.advance(2 * SECOND);
        }
    };
    let wanted = key("key");
    let got = tokio::join!(s.get(&wanted), wait).0;
    assert!(got.unwrap() == bytes);
    assert_eq!(s.clock.now(), 6 * SECOND);
    assert_eq!(s.transport.fetched_of(&peer_id("slow")).len(), 9);
    assert_eq!(peer_counts(&s.stats().await), (0, 0, 0, 0));
    // It is not skipped.
    assert_eq!(s.get(&key("other")).await, None);
    assert_eq!(s.transport.finds_of(&peer_id("slow")), 2);
    s.engine.settled().await;
}

/// B5: after 3 faults in a row a peer is not asked until its skip ends.
#[tokio::test]
async fn peer_health_three_faults_skip_the_peer() {
    let (s, a) = (setup(), setup());
    let frozen = vec![Act::Freeze, Act::Freeze, Act::Freeze];
    s.connect(
        "frozen",
        Arc::new(ScriptedPeer::new(&a, &s.clock).finds(frozen)),
    );
    let frozen = peer_id("frozen");
    for n in 1..=3 {
        assert_eq!(frozen_get(&s, &key("key"), FIND_WAIT).await, None);
        assert_eq!(s.transport.finds_of(&frozen), n);
    }
    let before = s.clock.now();
    let got = unless_hung(s.get(&key("key"))).await;
    assert_eq!(got.expect("a skipped peer holds up a get"), None);
    assert_eq!(s.clock.now(), before);
    assert_eq!(s.transport.finds_of(&frozen), 3);
    assert_eq!(peer_counts(&s.stats().await), (3, 0, 1, 0));
}

/// B6: a success sets the fault count back to 0.
#[tokio::test]
async fn peer_health_a_success_resets_the_count() {
    let (s, a) = (setup(), setup());
    a.put(&key("key"), b"bytes").await;
    let broken = Act::Fail(Error::Unavailable("broken".into()));
    let acts = vec![
        broken.clone(),
        Act::Freeze,
        Act::Answer,
        broken,
        Act::Freeze,
    ];
    s.connect(
        "peer",
        Arc::new(ScriptedPeer::new(&a, &s.clock).finds(acts)),
    );
    let peer = peer_id("peer");
    assert_eq!(s.get(&key("one")).await, None);
    assert_eq!(frozen_get(&s, &key("two"), FIND_WAIT).await, None);
    assert_eq!(s.get(&key("key")).await.unwrap(), b"bytes");
    assert_eq!(s.get(&key("four")).await, None);
    // The find of the success took no time, so the deadline is the floor now.
    assert_eq!(frozen_get(&s, &key("five"), FIND_FLOOR).await, None);
    assert_eq!(s.transport.finds_of(&peer), 5);

    assert_eq!(s.get(&key("six")).await, None);
    assert_eq!(s.transport.finds_of(&peer), 6, "the peer is still asked");
    assert_eq!(peer_counts(&s.stats().await), (2, 2, 0, 0));
    s.engine.settled().await;
}

/// Most finds of a build get "nothing". A peer that answers them but whose fetches never
/// answer is skipped after 3 such copies, also with "nothing" answers between them.
#[tokio::test]
async fn peer_health_nothing_answers_do_not_hide_copies_that_fail() {
    let (s, a) = (setup(), setup());
    a.put(&key("key"), b"bytes").await;
    let frozen = Arc::new(ScriptedPeer::new(&a, &s.clock).fetches(vec![], Act::Freeze));
    s.connect("peer", frozen.clone());
    let peer = peer_id("peer");
    for n in 1..=3 {
        assert_eq!(s.get(&key("other")).await, None);
        let wait = async {
            let asked = unless_hung(frozen.frozen.notified()).await;
            asked.expect("no fetch");
            s.clock.pending(2).await; // the deadline of the fetch and that of the get
            s.clock.advance(FETCH_CEILING);
        };
        assert_eq!(get_while(&s, wait).await, None);
        assert_eq!(s.transport.finds_of(&peer), 2 * n);
    }
    let got = unless_hung(s.get(&key("key"))).await;
    assert_eq!(got.expect("the get waits for a fetch of the peer"), None);
    assert_eq!(s.transport.finds_of(&peer), 6);
    assert_eq!(peer_counts(&s.stats().await), (3, 0, 1, 0));
}

/// A find with no answer in its deadline makes the next deadline longer, so a peer that became
/// slower gets a deadline that it meets.
#[tokio::test]
async fn peer_health_a_timeout_makes_the_next_deadline_longer() {
    let (s, a) = (setup(), setup());
    let acts = vec![Act::Answer, Act::Freeze, Act::Freeze, Act::Freeze];
    s.connect(
        "peer",
        Arc::new(ScriptedPeer::new(&a, &s.clock).finds(acts)),
    );
    // The answer took no time, so the deadline is the floor.
    assert_eq!(s.get(&key("one")).await, None);
    assert_eq!(frozen_get(&s, &key("two"), FIND_FLOOR).await, None);
    // The average is 62.5 ms now: 4 times that is the floor again.
    assert_eq!(frozen_get(&s, &key("three"), FIND_FLOOR).await, None);
    // The average is 109.375 ms now.
    let longer = Duration::from_micros(437_500);
    assert_eq!(frozen_get(&s, &key("four"), longer).await, None);
    assert_eq!(peer_counts(&s.stats().await), (3, 0, 0, 0));
}

/// B7: after the skip one get tests the peer; a fault there skips it again for twice as long.
#[tokio::test]
async fn peer_health_after_the_skip_one_get_tests_the_peer() {
    let (s, a) = (setup(), setup());
    let frozen = vec![Act::Freeze; 4];
    s.connect(
        "peer",
        Arc::new(ScriptedPeer::new(&a, &s.clock).finds(frozen)),
    );
    let peer = peer_id("peer");
    for _ in 0..3 {
        assert_eq!(frozen_get(&s, &key("key"), FIND_WAIT).await, None);
    }
    s.clock.advance(REST - MS);
    assert_eq!(s.get(&key("key")).await, None);
    assert_eq!(s.transport.finds_of(&peer), 3, "the skip has not ended");

    s.clock.advance(MS);
    assert_eq!(frozen_get(&s, &key("key"), FIND_WAIT).await, None);
    assert_eq!(s.transport.finds_of(&peer), 4, "one test");

    s.clock.advance(2 * REST - MS);
    assert_eq!(s.get(&key("key")).await, None);
    assert_eq!(s.transport.finds_of(&peer), 4, "the skip is twice as long");
    s.clock.advance(MS);
    assert_eq!(s.get(&key("key")).await, None);
    assert_eq!(s.transport.finds_of(&peer), 5, "the next test");
    assert_eq!(peer_counts(&s.stats().await), (4, 0, 2, 0));
}

/// 9 chunks of 8 KiB: 3 fetch calls of 3 chunks, as `MemTransport` asks for at most 20,000
/// bytes in one call.
const NINE: usize = 9 * 8192;

/// The entry "key" of `a`: its bytes and its chunks.
async fn entry_of(a: &Setup, bytes: &[u8]) -> Vec<ChunkId> {
    a.put(&key("key"), bytes).await;
    a.store.chunks(&a.entry(&key("key")).root).unwrap()
}

/// Connect two peers to `s`: `first` answers its find at once, and `then` 1 ms later on the
/// clock of `s`, so the copy begins with `first`.
fn two_peers(
    s: &Setup,
    first: ScriptedPeer,
    then: ScriptedPeer,
) -> (Arc<ScriptedPeer>, Arc<ScriptedPeer>) {
    let (first, then) = (Arc::new(first), Arc::new(then.finds(vec![Act::Delay(MS)])));
    s.connect("first", first.clone());
    s.connect("then", then.clone());
    (first, then)
}

/// A get of "key" in which the copy from `first` freezes and ends at the fetch deadline
/// `deadline` of `first`, and not before. `then` offers the entry 1 ms after the start.
async fn switch_get(
    s: &Setup,
    first: &ScriptedPeer,
    then: &ScriptedPeer,
    deadline: Duration,
) -> Option<Vec<u8>> {
    let wait = async {
        let frozen = unless_hung(first.frozen.notified()).await;
        frozen.expect("the copy from the first peer does not freeze");
        s.clock.advance(MS);
        let offered = unless_hung(then.offered.notified()).await;
        offered.expect("the find of the second peer has no answer during the copy");
        s.clock.advance(deadline - 2 * MS);
        // The deadline of the fetch and that of the get.
        let early = s.clock.pending(2).now_or_never().is_some();
        assert!(early, "a deadline before {deadline:?}");
        s.clock.advance(MS);
    };
    get_while(s, wait).await
}

/// A get of "key" from `s` while `wait` moves the clock. A get that does not end is a failure,
/// not a hang.
async fn get_while(s: &Setup, wait: impl Future<Output = ()>) -> Option<Vec<u8>> {
    let wanted = key("key");
    let got = unless_hung(async { tokio::join!(s.get(&wanted), wait).0 }).await;
    got.expect("the get does not end")
}

/// B2: a peer that stops in a copy adds its fetch deadline only. Its first fetch took no time,
/// so that deadline is the floor. Then the copy goes on at once with the other peer that
/// offered the same chunk list: no new find, and the chunks of the first fetch stay in the
/// writer (they are not fetched, read or linked again).
#[tokio::test]
async fn peer_health_a_stop_in_a_copy_goes_on_with_the_next_offer() {
    let (s, a) = (setup(), setup());
    let bytes = data(NINE);
    let ids = entry_of(&a, &bytes).await;
    let stops = ScriptedPeer::new(&a, &s.clock).fetches(vec![Act::Answer], Act::Freeze);
    let (first, then) = two_peers(&s, stops, ScriptedPeer::new(&a, &s.clock));
    let got = switch_get(&s, &first, &then, FETCH_FLOOR).await;
    assert!(got.unwrap() == bytes);
    assert_eq!(s.clock.now(), FETCH_FLOOR);
    assert_eq!(s.transport.finds_of(&peer_id("then")), 1);
    assert_eq!(s.transport.fetched_of(&peer_id("first")), ids[..3]);
    assert_eq!(s.transport.fetched_of(&peer_id("then")), ids[3..]);
    let kept = (s.store.chunk_reads(), s.store.links());
    assert_eq!(
        kept,
        (0, 0),
        "(reads, links) of the chunks of the first fetch"
    );
    assert_eq!(peer_counts(&s.stats().await), (1, 0, 0, 1));
    s.engine.settled().await;
}

/// B2 when the peer stops in its first fetch: it has no fetch time yet, so its deadline is
/// the ceiling.
#[tokio::test]
async fn peer_health_a_stop_on_the_first_batch_costs_the_ceiling() {
    let (s, a) = (setup(), setup());
    let bytes = data(NINE);
    let ids = entry_of(&a, &bytes).await;
    let stops = ScriptedPeer::new(&a, &s.clock).fetches(vec![], Act::Freeze);
    let (first, then) = two_peers(&s, stops, ScriptedPeer::new(&a, &s.clock));
    let got = switch_get(&s, &first, &then, FETCH_CEILING).await;
    assert!(got.unwrap() == bytes);
    assert_eq!(s.clock.now(), FETCH_CEILING);
    assert_eq!(s.transport.finds_of(&peer_id("then")), 1);
    assert_eq!(s.transport.fetched_of(&peer_id("then")), ids);
    assert_eq!(peer_counts(&s.stats().await), (1, 0, 0, 1));
    s.engine.settled().await;
}

/// B4: no get stays in the peer stage longer than COPY_WAIT, also when each fetch of a slow
/// peer ends just inside its deadline. The copy gives its space back.
#[tokio::test]
async fn peer_health_a_slow_copy_ends_at_copy_wait() {
    let (s, a) = (
        start_with(NO_LIMITS, MemStore::default(), Some(5 * MB)),
        setup(),
    );
    // Many more than 4 fetch calls.
    a.put(&key("key"), &data(4 * MB as usize)).await;
    let slow = ScriptedPeer::new(&a, &s.clock).fetches(vec![], Act::Delay(9 * SECOND));
    let slow = Arc::new(slow);
    s.connect("slow", slow.clone());
    let wait = async {
        // The deadline stays FETCH_CEILING (4 x 9 s is more), so no fetch is late. The clock
        // also has the waits of the evictor, so the test waits for each fetch call.
        for step in [9, 9, 9, 3] {
            let called = unless_hung(slow.delayed.notified()).await;
            called.expect("no fetch call");
            s.clock.advance(step * SECOND);
        }
    };
    assert_eq!(get_while(&s, wait).await, None);
    assert_eq!(s.clock.now(), COPY_WAIT);
    assert_eq!(s.transport.fetched_of(&peer_id("slow")).len(), 9);
    // The copy that did not end is a fault of its peer, not a timeout.
    assert_eq!(peer_counts(&s.stats().await), (0, 1, 0, 0));
    let four = data(4 * MB as usize);
    let put = s.engine.put(&key("own"), Some(4 * MB), body(&four)).await;
    assert_eq!(put, Ok(()));
}

/// The second peer offers the entry while the first one still sends chunks. The offer is
/// kept, so when the first peer freezes, the copy goes on with the second one, with no second
/// find and no fault of its find.
#[tokio::test]
async fn an_offer_that_comes_during_a_copy_is_kept() {
    let (s, a) = (setup(), setup());
    let bytes = data(NINE);
    let ids = entry_of(&a, &bytes).await;
    let first =
        Arc::new(ScriptedPeer::new(&a, &s.clock).fetches(vec![Act::Delay(SECOND)], Act::Freeze));
    let half = SECOND / 2;
    let then = Arc::new(ScriptedPeer::new(&a, &s.clock).finds(vec![Act::Delay(half)]));
    s.connect("first", first.clone());
    s.connect("then", then.clone());
    let wait = async {
        // The deadline of the get, of the find and the delay of the second peer, and the
        // deadline and the delay of the first fetch.
        unless_hung(s.clock.pending(5)).await.expect("no fetch");
        s.clock.advance(half);
        let offered = unless_hung(then.offered.notified()).await;
        offered.expect("the find of the second peer has no answer during the copy");
        s.clock.advance(half);
        let frozen = unless_hung(first.frozen.notified()).await;
        frozen.expect("the copy from the first peer does not freeze");
        // The first fetch took 1 s, so the deadline of the second one is 4 s.
        s.clock.advance(4 * SECOND);
    };
    assert!(get_while(&s, wait).await.unwrap() == bytes);
    assert_eq!(s.clock.now(), 5 * SECOND);
    assert_eq!(s.transport.finds_of(&peer_id("then")), 1);
    assert_eq!(s.transport.fetched_of(&peer_id("then")), ids[3..]);
    assert_eq!(peer_counts(&s.stats().await), (1, 0, 0, 1));
    s.engine.settled().await;
}

/// The two peers have other bytes for the key, with the same first chunks. The first one
/// fails after its first fetch, so the copy of the second offer has a new writer. The chunks
/// of the first fetch are in the store, so they are read and linked, not fetched again.
#[tokio::test]
async fn an_offer_with_other_chunks_starts_a_new_writer() {
    let (s, a, b) = (setup(), setup(), setup());
    let first_bytes = data(NINE);
    let mut other = first_bytes.clone();
    other[NINE - 1] ^= 1;
    let first_ids = entry_of(&a, &first_bytes).await;
    let other_ids = entry_of(&b, &other).await;
    assert_eq!(first_ids[..8], other_ids[..8]);
    assert_ne!(first_ids[8], other_ids[8]);
    let broken = Act::Fail(Error::Unavailable("broken".into()));
    let first = Arc::new(ScriptedPeer::new(&a, &s.clock).fetches(vec![Act::Answer], broken));
    let then = Arc::new(ScriptedPeer::new(&b, &s.clock).finds(vec![Act::Delay(MS)]));
    s.connect("first", first.clone());
    s.connect("then", then.clone());
    let wait = async {
        let offered = unless_hung(first.offered.notified()).await;
        offered.expect("no offer of the first peer");
        s.clock.advance(MS);
    };
    assert!(get_while(&s, wait).await.unwrap() == other);
    assert_eq!(s.transport.fetched_of(&peer_id("first")), first_ids[..3]);
    assert_eq!(s.transport.fetched_of(&peer_id("then")), other_ids[3..]);
    let linked = (s.store.chunk_reads(), s.store.links());
    assert_eq!(
        linked,
        (3, 3),
        "(reads, links) of the chunks of the first fetch"
    );
    assert_eq!(peer_counts(&s.stats().await), (0, 1, 0, 1));
    s.engine.settled().await;
}

/// A wrong chunk in the middle of the first fetch call, and in a second run of the last one.
/// The writer keeps the chunks before it; the good peer sends the wrong one and the rest
/// again, and nothing before it.
#[tokio::test]
async fn a_wrong_chunk_in_the_first_or_last_batch_is_counted_and_fetched_again() {
    let a = setup();
    let bytes = data(NINE);
    let ids = entry_of(&a, &bytes).await;
    // The fetch call with the wrong chunk, and the index of that chunk in the entry.
    for (call, wrong) in [(0, 1), (2, 7)] {
        let s = setup();
        let mut acts = vec![Act::Answer; call];
        acts.push(Act::Wrong(1));
        let bad = ScriptedPeer::new(&a, &s.clock).fetches(acts, Act::Answer);
        let (bad, _) = two_peers(&s, bad, ScriptedPeer::new(&a, &s.clock));
        let wait = async {
            let offered = unless_hung(bad.offered.notified()).await;
            offered.expect("no offer of the first peer");
            s.clock.advance(MS);
        };
        assert!(get_while(&s, wait).await.unwrap() == bytes);
        let stats = s.stats().await;
        assert_eq!(stats.bad_chunks, 1, "call {call}");
        assert_eq!(peer_counts(&stats), (0, 1, 0, 1), "call {call}");
        assert_eq!(s.transport.fetched_of(&peer_id("then")), ids[wrong..]);
        // The chunks before the wrong one stayed in the writer.
        let kept = (s.store.chunk_reads(), s.store.links());
        assert_eq!(kept, (0, 0), "(reads, links) in call {call}");
        s.engine.settled().await;
    }
}

#[tokio::test]
async fn an_entry_of_a_peer_that_does_not_fit_is_a_miss() {
    let (a, b) = (
        setup(),
        start_with(NO_LIMITS, MemStore::default(), Some(5 * MB)),
    );
    b.connect("a", a.engine.clone());
    a.put(&key("big"), &data(6 * MB as usize)).await;
    assert_eq!(b.get(&key("big")).await, None);
    let stats = b.stats().await;
    assert_eq!((stats.refused, stats.bytes_received), (1, 0));
}

#[tokio::test]
async fn an_offer_to_a_peer_is_a_use_of_the_entry() {
    let s = limited(u64::MAX, &["a", "b"]).await;
    s.engine.offer(&key("a")).await.unwrap().unwrap();
    s.engine.stop().await;
    assert_eq!(s.held(), ["b", "a"]);
}

#[tokio::test]
async fn a_lazy_engine_serves_its_puts_and_peer_copies_before_their_sync() {
    let lazy = Limits {
        durability: Durability::Lazy {
            interval: Duration::from_secs(3600),
            max_pending: 256,
        },
        ..NO_LIMITS
    };
    let (a, b) = (setup(), start(lazy, MemStore::default()));
    b.connect("a", a.engine.clone());
    let (copied, own) = (data(MIB + 3), data(70_000));
    a.put(&key("copied"), &copied).await;
    b.put(&key("own"), &own).await;
    assert!(b.get(&key("copied")).await.unwrap() == copied);
    assert!(b.get(&key("own")).await.unwrap() == own);
    let stats = b.stats().await;
    assert_eq!((stats.hits, stats.entries, b.store.syncs()), (2, 0, 0));
    b.engine.stop().await;
    assert_eq!((b.stats().await.entries, b.store.syncs()), (2, 1));
    assert!(b.get(&key("own")).await.unwrap() == own);
}

#[tokio::test]
async fn a_lazy_put_is_a_hit_before_its_sync() {
    let s = start(LAZY, MemStore::default());
    let bytes = data(100 * KIB);
    s.store.hold_syncs();
    let put = s.engine.put(&key("key"), None, body(&bytes)).await;
    let before = (s.index.len(), s.get(&key("key")).await);
    s.clock.pending(1).await;
    s.clock.advance(HOUR);
    s.store.sync_started(1).await; // the batch of the interval
    s.store.release_syncs();
    assert_eq!(put, Ok(()));
    assert!(before == (0, Some(bytes.clone())), "before the sync");
    s.engine.stop().await; // waits for the end of that batch
    assert_eq!((s.index.len(), s.store.syncs()), (1, 1));
    assert!(s.get(&key("key")).await == Some(bytes));
}

#[tokio::test]
async fn the_newest_put_wins_over_an_older_index_entry() {
    let old = setup();
    old.put(&key("key"), b"older bytes").await;
    let s = start_on(LAZY, old.store.clone(), old.index.clone(), None);
    s.store.hold_syncs();
    let put = s.engine.put(&key("key"), None, body(b"newer bytes")).await;
    let got = s.get(&key("key")).await;
    s.store.release_syncs();
    assert_eq!(put, Ok(()));
    assert_eq!(got.as_deref(), Some(&b"newer bytes"[..]));
    s.engine.stop().await;
    assert_eq!(
        s.get(&key("key")).await.as_deref(),
        Some(&b"newer bytes"[..])
    );
}

/// The store opens again (a collection) while the body of a lazy put still comes. No later
/// sync can make its blob durable, so the put is refused, as in immediate mode.
#[tokio::test]
async fn a_lazy_put_that_is_open_across_a_reopen_is_refused() {
    let s = start(LAZY, MemStore::default());
    let store = s.store.clone();
    let (body, _) = lazy_body(4, move |made| {
        if made == 64 * KIB as u64 {
            store.reopen();
        }
    });
    let put = s.engine.put(&key("key"), None, body).await;
    assert!(matches!(put, Err(Error::Unavailable(_))), "{put:?}");
    let stats = s.stats().await;
    assert_eq!((stats.pending_puts, stats.puts), (0, 0));
    assert_eq!(s.log.read().unwrap(), []);
    assert_eq!(s.get(&key("key")).await, None);
}

/// A pending put whose blob a reopen dropped does not hide the older acknowledged entry of its
/// key.
#[tokio::test]
async fn a_lost_pending_put_falls_back_to_the_older_index_entry() {
    let old = setup();
    old.put(&key("key"), b"older bytes").await;
    let s = start_on(LAZY, old.store.clone(), old.index.clone(), None);
    s.put(&key("key"), b"newer bytes").await;
    s.store.reopen(); // a fault reopen: the newer blob has no sync
    assert_eq!(s.stats().await.pending_puts, 1);
    assert!(s.get(&key("key")).await == Some(b"older bytes".to_vec()));
    let stats = s.stats().await;
    assert_eq!((stats.hits, stats.errors), (1, 0));
    s.engine.stop().await; // the last batch counts the lost put
    assert_eq!(s.stats().await.lost_puts, 1);
    assert!(s.get(&key("key")).await == Some(b"older bytes".to_vec()));
}

#[tokio::test]
async fn a_lazy_peer_copy_is_a_hit_before_its_sync() {
    let (a, b) = (setup(), start(LAZY, MemStore::default()));
    b.connect("a", a.engine.clone());
    let bytes = data(MIB + 7);
    a.put(&key("key"), &bytes).await;
    b.store.hold_syncs();
    let got = b.get(&key("key")).await;
    let entries = b.index.len();
    b.store.release_syncs();
    assert!(got == Some(bytes), "the copy");
    assert_eq!((entries, b.stats().await.hits), (0, 1));
}

/// The peers see a lazy put before its sync, as a local get does. The sync of a batch can take
/// many seconds on a busy disk, and then another machine would miss each entry of a build.
#[tokio::test]
async fn a_lazy_put_is_offered_to_peers_before_its_sync() {
    let (a, b) = (start(LAZY, MemStore::default()), setup());
    b.connect("a", a.engine.clone());
    let bytes = data(MIB + 7);
    a.put(&key("key"), &bytes).await;
    assert_eq!(a.index.len(), 0, "the put waits for its batch");
    let offer = a.engine.offer(&key("key")).await.unwrap();
    assert_eq!(offer.map(|offer| offer.len), Some(bytes.len() as u64));
    assert!(
        b.get(&key("key")).await == Some(bytes),
        "a copy of the pending put"
    );
    assert_eq!((a.index.len(), b.stats().await.hits), (0, 1));
}

/// A newer pending put of a key is offered, and not the older index entry: a peer gets what a
/// local get of the key gets.
#[tokio::test]
async fn the_newest_pending_put_is_offered_over_an_older_index_entry() {
    let old = setup();
    old.put(&key("key"), b"older bytes").await;
    let a = start_on(LAZY, old.store.clone(), old.index.clone(), None);
    let newer = data(100 * KIB);
    a.put(&key("key"), &newer).await;
    let offer = a.engine.offer(&key("key")).await.unwrap();
    assert_eq!(offer.map(|offer| offer.len), Some(newer.len() as u64));
}

/// A reopen drops a pending blob before its sync. Then the peers get the older entry of the
/// key, as a local get does, and never an offer whose chunks are gone.
#[tokio::test]
async fn a_lost_pending_put_offers_the_older_index_entry() {
    let old = setup();
    old.put(&key("key"), b"older bytes").await;
    let a = start_on(LAZY, old.store.clone(), old.index.clone(), None);
    a.put(&key("key"), &data(100 * KIB)).await;
    a.put(&key("other"), &data(100 * KIB)).await;
    a.store.reopen(); // a fault reopen: the pending blobs have no sync
    let offer = a.engine.offer(&key("key")).await.unwrap();
    assert_eq!(offer.map(|offer| offer.len), Some(11), "the older entry");
    let offer = a.engine.offer(&key("other")).await;
    assert!(matches!(offer, Ok(None)), "{offer:?}");
}

/// The answer of `call`, or `None` after 10 s of wall-clock time. It only turns a hang into a
/// test failure: the tests wait on state, never for this time.
#[allow(clippy::disallowed_methods)] // a guard, not a time of the engine
async fn unless_hung<T>(call: impl Future<Output = T>) -> Option<T> {
    tokio::time::timeout(Duration::from_secs(10), call)
        .await
        .ok()
}

#[tokio::test]
async fn an_immediate_peer_copy_is_a_hit_before_its_sync() {
    let (a, b) = (setup(), setup());
    b.connect("a", a.engine.clone());
    let bytes = data(MIB + 7);
    a.put(&key("key"), &bytes).await;
    b.store.hold_syncs();
    let got = unless_hung(b.get(&key("key"))).await;
    let entries = b.index.len();
    b.store.release_syncs();
    assert!(got.expect("the get waits for the sync") == Some(bytes.clone()));
    assert_eq!(entries, 0, "no index entry before the sync");

    b.engine.settled().await;
    assert_eq!((b.index.len(), b.store.syncs()), (1, 1));
    let finds = b.transport.finds();
    assert!(b.get(&key("key")).await.unwrap() == bytes);
    assert_eq!(b.transport.finds(), finds, "a local hit");
    let stats = b.stats().await;
    assert_eq!((stats.hits, stats.errors), (2, 0));
}

/// The store opens again during the background commit of a copy: the get was a hit, and the
/// commit fails, so it is an error and the copy gets no index entry.
#[tokio::test]
async fn a_failed_background_commit_is_counted() {
    let (a, b) = (setup(), setup());
    b.connect("a", a.engine.clone());
    let bytes = data(100 * KIB);
    a.put(&key("key"), &bytes).await;
    b.store.hold_syncs();
    let got = unless_hung(b.get(&key("key"))).await;
    if got.is_none() {
        b.store.release_syncs(); // so that the end of the runtime does not wait for the sync
    }
    assert!(got.expect("the get waits for the sync") == Some(bytes));
    b.store.sync_started(1).await;
    b.store.reopen();
    b.store.release_syncs();
    b.engine.settled().await;
    let stats = b.stats().await;
    assert_eq!((stats.hits, stats.errors, stats.entries), (1, 1, 0));
    assert_eq!(b.index.len(), 0);
}

/// A get of a key whose copy from a peer is still committed in the background reads that copy
/// here, as it reads a lazy put that waits for its sync. It asks no peer: the peer may be gone.
#[tokio::test]
async fn a_copy_whose_commit_runs_is_a_local_hit() {
    let (a, b) = (setup(), setup());
    b.connect("a", a.engine.clone());
    let bytes = data(MIB + 7);
    a.put(&key("key"), &bytes).await;
    b.store.hold_syncs();
    let first = unless_hung(b.get(&key("key"))).await;
    let finds = b.transport.finds();
    let second = unless_hung(b.get(&key("key"))).await;
    let (finds_after, entries) = (b.transport.finds(), b.index.len());
    b.store.release_syncs();
    assert!(first.expect("the get waits for the sync") == Some(bytes.clone()));
    assert!(second.expect("the second get waits for the sync") == Some(bytes.clone()));
    assert_eq!(entries, 0, "the commit of the copy has not ended");
    assert_eq!(finds_after, finds, "the second get asked the peers again");

    b.engine.settled().await;
    let stats = b.stats().await;
    assert_eq!((stats.hits, stats.errors, stats.entries), (2, 0, 1));
    let local = bytes.len() as u64;
    assert_eq!(
        stats.bytes_served_local, local,
        "the second get is a local hit"
    );
}

/// The store opens again during the commit of a copy, so the blob of the copy may be gone. A
/// get then does not read it: it copies the entry again, and the failed commit is the only
/// error.
#[tokio::test]
async fn a_copy_whose_commit_runs_is_not_read_after_a_reopen() {
    let (a, b) = (setup(), setup());
    b.connect("a", a.engine.clone());
    let bytes = data(100 * KIB);
    a.put(&key("key"), &bytes).await;
    b.store.hold_syncs();
    let first = unless_hung(b.get(&key("key"))).await;
    if first.is_none() {
        b.store.release_syncs(); // so that the end of the runtime does not wait for the sync
    }
    assert!(first.expect("the get waits for the sync") == Some(bytes.clone()));
    b.store.sync_started(1).await;
    b.store.reopen();
    let finds = b.transport.finds();
    let second = unless_hung(b.get(&key("key"))).await;
    let finds_after = b.transport.finds();
    b.store.release_syncs();
    assert!(second.expect("the second get waits for the sync") == Some(bytes));
    assert_eq!(finds_after, finds + 1, "the second get copies again");

    b.engine.settled().await;
    let stats = b.stats().await;
    assert_eq!((stats.hits, stats.errors, stats.entries), (2, 1, 1));
}

/// A client put of the key while the commit of a copy runs: after its ack, a get finds the
/// put, not the copy.
#[tokio::test]
async fn a_put_during_the_commit_of_a_copy_is_found_after_its_ack() {
    let (a, b) = (setup(), setup());
    b.connect("a", a.engine.clone());
    let (copied, put) = (data(100 * KIB), data(70_000));
    a.put(&key("key"), &copied).await;
    b.store.hold_syncs();
    let first = unless_hung(b.get(&key("key"))).await;
    if first.is_none() {
        b.store.release_syncs(); // so that the end of the runtime does not wait for the sync
    }
    assert!(first.expect("the get waits for the sync") == Some(copied));
    // The commit of the copy is in its sync, so the put gets a later sync.
    b.store.sync_started(1).await;
    let (engine, bytes) = (b.engine.clone(), put.clone());
    let putting = tokio::spawn(async move { engine.put(&key("key"), None, body(&bytes)).await });
    b.store.release_syncs();
    assert_eq!(putting.await.unwrap(), Ok(()));
    assert!(b.get(&key("key")).await.unwrap() == put);
    b.engine.settled().await;
    assert!(b.get(&key("key")).await.unwrap() == put);
    assert_eq!(b.stats().await.errors, 0);
}

#[tokio::test]
async fn a_bad_pending_blob_is_a_miss_and_the_get_changes_nothing() {
    let s = start(LAZY, MemStore::default());
    let root = Root([7; 33]);
    s.store.set_next_root(root);
    s.put(&key("key"), &data(100 * KIB)).await;
    s.store.lose_chunk(&root, 0);
    assert_eq!(s.engine.get(&key("key")).await.map(|hit| hit.len), None);
    assert_eq!((s.stats().await.errors, s.index.len()), (1, 0));
    assert_eq!(s.engine.get(&key("key")).await.map(|hit| hit.len), None);
    assert_eq!((s.stats().await.errors, s.index.len()), (2, 0));
    // The slot is still there: the last batch commits it.
    s.engine.stop().await;
    assert_eq!(s.entry(&key("key")).root, root);
}

/// Three lazy puts of other lengths. They have no sync yet.
async fn three_lazy_puts(s: &Setup) -> [(EntryKey, Vec<u8>); 3] {
    let puts =
        [("a", 1000), ("b", 70_000), ("c", MIB + 1)].map(|(name, len)| (key(name), data(len)));
    for (key, bytes) in &puts {
        s.put(key, bytes).await;
    }
    assert_eq!((s.index.len(), s.store.syncs()), (0, 0));
    puts
}

/// After a reopen, which drops each blob that has no sync, a new engine on the same store and
/// index has each put.
async fn check_durable(store: MemStore, index: Arc<MemIndex>, puts: &[(EntryKey, Vec<u8>)]) {
    store.reopen();
    let again = start_on(NO_LIMITS, store, index, None);
    for (key, bytes) in puts {
        assert!(again.get(key).await.as_ref() == Some(bytes), "{key:?}");
    }
}

#[tokio::test]
async fn engine_stop_syncs_every_lazy_put() {
    let s = start(LAZY, MemStore::default());
    let puts = three_lazy_puts(&s).await;
    assert_eq!(s.log.read().unwrap().len(), 3);
    s.engine.stop().await;
    assert_eq!(s.log.read().unwrap(), []);
    assert_eq!(s.clock.now(), Duration::ZERO);
    check_durable(s.store.clone(), s.index.clone(), &puts).await;
}

/// The sccache server drops the engine when its runtime ends, and never stops it.
#[tokio::test]
async fn the_drop_of_the_engine_syncs_every_lazy_put() {
    let s = start(LAZY, MemStore::default());
    let puts = three_lazy_puts(&s).await;
    let Setup {
        engine,
        store,
        index,
        ..
    } = s;
    tokio::task::spawn_blocking(move || drop(engine))
        .await
        .unwrap();
    assert_eq!((index.len(), store.syncs()), (3, 1));
    check_durable(store, index, &puts).await;
}

#[tokio::test]
async fn a_collection_commits_the_pending_puts_first() {
    let s = start_with(LAZY, MemStore::default(), Some(u64::MAX));
    let names = ["a", "b", "c"];
    for name in names {
        s.put(&key(name), &one()).await;
    }
    assert_eq!(s.index.len(), 0);
    // Other programs need the disk, so the cache is at its limit and a collection runs. Its
    // reopen drops each blob that has no sync.
    s.store.set_disk(100 * MB, 96 * MB);
    s.clock.pending(3).await; // the interval of the batch, and the two waits of the evictor
    s.clock.advance(CHECK_EVERY);
    s.clock.pending(3).await; // the evictor waits again, so its check has ended
    assert_eq!(s.store.collects(), 1);
    let stats = s.stats().await;
    assert_eq!((stats.evicted, stats.errors, stats.lost_puts), (0, 0, 0));
    assert_eq!(s.index.len(), names.len() - stats.evicted as usize);
    for name in names {
        assert!(s.get(&key(name)).await == Some(one()), "{name}");
    }
}

#[tokio::test]
async fn a_store_reopen_before_the_batch_makes_the_put_a_miss() {
    let s = start(LAZY, MemStore::default());
    s.put(&key("key"), b"bytes").await;
    s.store.reopen();
    s.engine.stop().await; // the last batch
    assert_eq!(s.index.len(), 0);
    assert_eq!(s.get(&key("key")).await, None);
    assert_eq!(s.stats().await.lost_puts, 1);
}

fn record(name: &str, root: u8) -> (EntryKey, Root) {
    (key(name), Root([root; 33]))
}

/// The puts of the last run that the start finds in the pending log and that have no index
/// entry with their root are lost puts. The count does not need lazy mode.
#[tokio::test]
async fn the_start_counts_the_lost_puts_of_the_pending_log_and_clears_it() {
    let index = Arc::new(MemIndex::default());
    let entry = |root: u8| Entry {
        root: Root([root; 33]),
        len: 1,
    };
    let entries = [("a", 1), ("c", 2), ("d", 5)].map(|(name, root)| (key(name), entry(root)));
    index.put_many(&entries).unwrap();
    let log = Arc::new(MemPendingLog::default());
    let records = [
        record("a", 1), // the index has it
        record("b", 3), // no entry
        record("c", 4), // an older entry
        record("d", 4),
        record("d", 5), // the last record of a key wins
    ];
    for (key, root) in &records {
        log.append(key, root).unwrap();
    }
    let s = start_after(NO_LIMITS, MemStore::default(), index, log, None);
    let stats = s.stats().await;
    assert_eq!(
        (stats.lost_puts, stats.pending_puts, stats.errors),
        (2, 0, 0)
    );
    assert_eq!(s.log.read().unwrap(), []);
}

#[tokio::test]
async fn a_lazy_client_put_is_in_the_log_until_its_batch_and_a_copy_never() {
    let (a, b) = (setup(), start(LAZY, MemStore::default()));
    b.connect("a", a.engine.clone());
    a.put(&key("copied"), b"copied").await;
    b.store.hold_syncs();
    b.put(&key("own"), b"own").await;
    let own = b.engine.get(&key("own")).await.map(|hit| hit.len);
    let copied = b.get(&key("copied")).await;
    let pending = b.stats().await.pending_puts;
    let records = b.log.read().unwrap();
    b.store.release_syncs();
    assert_eq!((own, copied.as_deref()), (Some(3), Some(&b"copied"[..])));
    assert_eq!(pending, 2);
    let own_root = records.first().map(|(_, root)| *root);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].0, key("own"));
    b.engine.stop().await; // the last batch
    assert_eq!(b.entry(&key("own")).root, own_root.unwrap());
    let stats = b.stats().await;
    assert_eq!((stats.pending_puts, stats.lost_puts), (0, 0));
    assert_eq!(b.log.read().unwrap(), []);
}

#[tokio::test]
async fn a_failed_append_is_an_error_and_the_put_is_still_acknowledged() {
    let s = start(LAZY, MemStore::default());
    s.log.fail_next_append();
    let put = s.engine.put(&key("key"), None, body(b"bytes")).await;
    assert_eq!(put, Ok(()));
    let stats = s.stats().await;
    assert_eq!((stats.puts, stats.errors, stats.pending_puts), (1, 1, 1));
    assert_eq!(s.log.read().unwrap(), []);
    assert_eq!(s.get(&key("key")).await.as_deref(), Some(&b"bytes"[..]));
}

#[tokio::test]
async fn an_immediate_put_is_not_in_the_log() {
    let s = setup();
    s.put(&key("key"), b"bytes").await;
    assert_eq!(s.log.read().unwrap(), []);
}

/// The last batch of the stop fails: the old engine counts the put, and the log keeps it, so
/// the next start counts it too.
#[tokio::test]
async fn a_failed_last_batch_leaves_the_put_in_the_log_for_the_next_start() {
    let s = start(LAZY, MemStore::default());
    s.put(&key("key"), b"bytes").await;
    s.store.fail_next_sync();
    s.engine.stop().await;
    assert_eq!(s.stats().await.lost_puts, 1);
    assert_eq!(s.log.read().unwrap().len(), 1);
    s.store.reopen();
    let again = start_after(
        NO_LIMITS,
        s.store.clone(),
        s.index.clone(),
        s.log.clone(),
        None,
    );
    assert_eq!(again.stats().await.lost_puts, 1);
    assert_eq!(again.get(&key("key")).await, None);
}

/// A reopen drops a pending client put and a pending peer copy. Only the put is a lost put.
#[tokio::test]
async fn a_reopen_before_the_batch_counts_the_put_and_not_the_copy() {
    let (a, b) = (setup(), start(LAZY, MemStore::default()));
    b.connect("a", a.engine.clone());
    a.put(&key("copied"), b"copied").await;
    b.put(&key("own"), b"own").await;
    assert!(b.get(&key("copied")).await.is_some());
    assert_eq!(b.stats().await.pending_puts, 2);
    b.store.reopen();
    b.engine.stop().await; // the last batch
    let stats = b.stats().await;
    assert_eq!((stats.lost_puts, stats.pending_puts), (1, 0));
    assert_eq!(b.log.read().unwrap(), []);
}
