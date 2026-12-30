//! The stage records of the engine, on in-memory parts and the virtual clock.

use bytes::Bytes;
use futures_util::future::{Either, select};
use futures_util::{StreamExt, TryStreamExt, stream};
use slicecache_api::{
    BodyStream, Cache, Clock, EntryKey, Error, Namespace, Op, Outcome, PeerCounters, PeerId,
    StageRecord,
};
use slicecache_core::{
    AskAllPeers, CHECK_EVERY, Chunkers, Durability, Engine, FixedChunker, Limits, LruLimit,
    MemIndex, MemPendingLog, MemStore, MemTimings, MemTransport, Parts, SizeLimit, VirtualClock,
};
use std::collections::HashMap;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;
const MS: Duration = Duration::from_millis(1);

struct Setup {
    engine: Arc<Engine>,
    store: MemStore,
    index: Arc<MemIndex>,
    clock: Arc<VirtualClock>,
    transport: Arc<MemTransport>,
    timings: Arc<MemTimings>,
}

const NO_LIMITS: Limits = Limits {
    max_entry_bytes: u64::MAX,
    commit_wait: Duration::ZERO,
    durability: Durability::Immediate,
};

fn setup() -> Setup {
    start(None)
}

fn start(eviction: Option<LruLimit>) -> Setup {
    start_with(eviction, NO_LIMITS)
}

fn start_with(eviction: Option<LruLimit>, limits: Limits) -> Setup {
    let store = MemStore::default();
    let index = Arc::new(MemIndex::default());
    let clock = VirtualClock::new();
    let transport = Arc::new(MemTransport::default());
    let timings = Arc::new(MemTimings::default());
    let parts = Parts {
        store: Arc::new(store.clone()),
        index: index.clone(),
        chunkers: Chunkers {
            default: Arc::new(FixedChunker(8192)),
            by_namespace: HashMap::new(),
        },
        peers: Arc::new(AskAllPeers(transport.clone())),
        transport: transport.clone(),
        clock: clock.clone(),
        eviction: eviction.map(|policy| Arc::new(policy) as _),
        timings: Some(timings.clone()),
        pending_log: Arc::new(MemPendingLog::default()),
        peer_counters: PeerCounters::default(),
    };
    Setup {
        engine: Engine::start(parts, limits),
        store,
        index,
        clock,
        transport,
        timings,
    }
}

impl Setup {
    async fn put(&self, key: &EntryKey, bytes: &[u8]) {
        self.engine.put(key, None, body(bytes)).await.unwrap();
    }

    fn records(&self, op: Op) -> Vec<StageRecord> {
        let records = self.timings.records().into_iter();
        records.filter(|record| record.op == op).collect()
    }

    /// The one get record.
    fn get_record(&self) -> StageRecord {
        self.one(Op::Get)
    }

    /// The one record of `op`.
    fn one(&self, op: Op) -> StageRecord {
        let records = self.records(op);
        assert_eq!(records.len(), 1, "{records:?}");
        records.into_iter().next().unwrap()
    }
}

fn key(text: &str) -> EntryKey {
    let ns = Namespace::parse("test").unwrap();
    EntryKey::new(ns, text.into()).unwrap()
}

/// Bytes with no two equal chunks.
fn data(len: usize) -> Vec<u8> {
    let words = (0..len.div_ceil(4) as u32).flat_map(|i| i.to_le_bytes());
    words.take(len).collect()
}

fn body(bytes: &[u8]) -> BodyStream {
    let pieces: Vec<_> = bytes.chunks(100_000).map(Bytes::copy_from_slice).collect();
    stream::iter(pieces.into_iter().map(Ok)).boxed()
}

async fn read(body: BodyStream) -> Vec<u8> {
    let pieces: Vec<Bytes> = body.try_collect().await.unwrap();
    pieces.concat()
}

fn assert_sum(record: &StageRecord) {
    let s = &record.stages;
    let sum = s.lookup + s.read + s.body + s.peer + s.write + s.sync;
    assert!(record.total >= sum, "{record:?}");
}

#[tokio::test]
async fn timings_the_verify_read_of_a_hit_is_its_read_stage() {
    let s = setup();
    s.put(&key("k"), &data(3 * MIB)).await;
    s.store.hold_reads();
    let engine = s.engine.clone();
    let get = tokio::spawn(async move { engine.get(&key("k")).await.unwrap() });
    s.store.read_started(1).await;
    s.clock.advance(7 * MS);
    s.store.release_reads();
    let hit = get.await.unwrap();
    assert!(s.records(Op::Get).is_empty(), "the body has not ended");

    assert!(read(hit.body).await == data(3 * MIB));
    let record = s.get_record();
    assert_eq!((record.op, record.outcome), (Op::Get, Outcome::Hit));
    assert_eq!(record.key, key("k"));
    assert_eq!(record.bytes, 3 * MIB as u64);
    assert_eq!(record.stages.read, 7 * MS);
    assert_eq!(record.stages.lookup, Duration::ZERO);
    assert_eq!(record.stages.body, Duration::ZERO);
    assert_eq!(record.total, 7 * MS);
    assert_sum(&record);
}

#[tokio::test]
async fn timings_the_reads_while_the_body_streams_are_its_body_stage() {
    let s = setup();
    s.put(&key("k"), &data(3 * MIB)).await;
    let hit = s.engine.get(&key("k")).await.unwrap();
    // The verify read was reads 1 to 3; the body reads windows 2 and 3 again.
    s.store.hold_reads();
    let reader = tokio::spawn(read(hit.body));
    s.store.read_started(4).await;
    s.clock.advance(4 * MS);
    s.store.release_reads();
    assert!(reader.await.unwrap() == data(3 * MIB));

    let record = s.get_record();
    assert_eq!(record.outcome, Outcome::Hit);
    assert_eq!(record.stages.body, 4 * MS);
    assert_eq!(record.stages.read, Duration::ZERO);
    assert_eq!(record.total, 4 * MS);
    assert_sum(&record);
}

#[tokio::test]
async fn timings_a_body_that_is_dropped_early_gives_one_record() {
    let s = setup();
    s.put(&key("k"), &data(3 * MIB)).await;
    let mut hit = s.engine.get(&key("k")).await.unwrap();
    let first = hit.body.next().await.unwrap().unwrap();
    assert_eq!(first.len(), MIB);
    assert!(s.records(Op::Get).is_empty());
    s.clock.advance(3 * MS);
    drop(hit);
    let record = s.get_record();
    assert_eq!(
        (record.outcome, record.bytes),
        (Outcome::Hit, 3 * MIB as u64)
    );
    assert_eq!(record.total, 3 * MS);

    // A body read to its end and then dropped gives one record too.
    let hit = s.engine.get(&key("k")).await.unwrap();
    let mut body = hit.body;
    while body.next().await.is_some() {}
    drop(body);
    tokio::task::yield_now().await;
    assert_eq!(s.records(Op::Get).len(), 2);
}

#[tokio::test]
async fn timings_an_unknown_key_with_no_peers_is_a_miss() {
    let s = setup();
    assert!(s.engine.get(&key("unknown")).await.is_none());
    let record = s.get_record();
    assert_eq!((record.op, record.outcome), (Op::Get, Outcome::Miss));
    assert_eq!(record.bytes, 0);
    assert_eq!(record.stages.body, Duration::ZERO);
    assert_eq!(record.stages.peer, Duration::ZERO);
}

#[tokio::test]
async fn timings_a_get_that_a_peer_serves_has_its_copy_in_the_peer_stage() {
    let (a, b) = (setup(), setup());
    b.transport
        .connect(PeerId("a".into()), a.engine.clone() as _);
    a.put(&key("k"), &data(3 * MIB)).await;
    // The peer is slow to read the chunks of its entry. The get does not wait for its own sync.
    a.store.hold_chunk_reads();
    let engine = b.engine.clone();
    let get = tokio::spawn(async move {
        let hit = engine.get(&key("k")).await.unwrap();
        read(hit.body).await
    });
    a.store.chunk_read_started(1).await;
    b.clock.advance(20 * MS);
    a.store.release_chunk_reads();
    assert!(get.await.unwrap() == data(3 * MIB));
    b.engine.settled().await; // the commit of the copy
    assert_eq!(b.index.len(), 1);

    let record = b.get_record();
    assert_eq!((record.op, record.outcome), (Op::Get, Outcome::Peer));
    assert_eq!(record.bytes, 3 * MIB as u64);
    assert_eq!(record.stages.peer, 20 * MS);
    assert_eq!(record.total, 20 * MS);
    assert_sum(&record);
    assert!(a.records(Op::Get).is_empty(), "an offer is not a get");
}

#[tokio::test]
async fn timings_an_index_fault_with_no_peer_is_an_error() {
    let s = setup();
    s.put(&key("k"), b"bytes").await;
    s.index.fail_next_get();
    assert!(s.engine.get(&key("k")).await.is_none());
    let record = s.get_record();
    assert_eq!((record.op, record.outcome), (Op::Get, Outcome::Error));
    assert_eq!(record.bytes, 0);
}

#[tokio::test]
async fn timings_the_group_commit_wait_of_a_put_is_its_sync_stage() {
    let s = setup();
    s.store.hold_syncs();
    let engine = s.engine.clone();
    let put = tokio::spawn(async move { engine.put(&key("k"), None, body(&data(64 * KIB))).await });
    s.store.sync_started(1).await;
    s.clock.advance(50 * MS);
    s.store.release_syncs();
    assert_eq!(put.await.unwrap(), Ok(()));

    let record = s.one(Op::Put);
    assert_eq!((record.op, record.outcome), (Op::Put, Outcome::Stored));
    assert_eq!(record.key, key("k"));
    assert_eq!(record.bytes, 64 * KIB as u64);
    assert_eq!(record.stages.sync, 50 * MS);
    assert_eq!(record.stages.write, Duration::ZERO);
    assert_eq!(record.total, 50 * MS);
    assert_sum(&record);
}

#[tokio::test]
async fn timings_the_wait_for_the_bytes_of_the_client_is_not_write() {
    let s = setup();
    let (waiting, waits) = tokio::sync::oneshot::channel();
    let (go, gone) = tokio::sync::oneshot::channel::<()>();
    let first = stream::iter([Ok(Bytes::from(data(64 * KIB)))]);
    let second = stream::once(async move {
        waiting.send(()).unwrap();
        gone.await.unwrap();
        Ok(Bytes::from(data(64 * KIB)))
    });
    let body = first.chain(second).boxed();
    let engine = s.engine.clone();
    let put = tokio::spawn(async move { engine.put(&key("k"), None, body).await });
    waits.await.unwrap();
    s.clock.advance(30 * MS);
    go.send(()).unwrap();
    assert_eq!(put.await.unwrap(), Ok(()));

    let record = s.one(Op::Put);
    assert_eq!(record.outcome, Outcome::Stored);
    assert_eq!(record.bytes, 128 * KIB as u64);
    assert!(record.stages.write < 30 * MS, "{record:?}");
    assert!(record.total >= 30 * MS, "{record:?}");
}

#[tokio::test]
async fn timings_a_put_over_the_limit_is_refused() {
    const MB: u64 = 1_000_000;
    let s = start(Some(LruLimit {
        size: SizeLimit::Fixed(5 * MB),
        free_bytes: MB,
        floor_bytes: 2 * MB,
    }));
    // Let the engine look at the size one time.
    s.clock.pending(2).await;
    s.clock.advance(CHECK_EVERY);
    s.clock.pending(2).await;
    let big = data(6 * MB as usize);
    let put = s.engine.put(&key("big"), Some(6 * MB), body(&big)).await;
    assert_eq!(put, Err(Error::Full));

    let record = s.one(Op::Put);
    assert_eq!((record.op, record.outcome), (Op::Put, Outcome::Refused));
    assert_eq!(record.bytes, 0);
}

#[tokio::test]
async fn timings_a_put_whose_body_breaks_is_an_error() {
    let s = setup();
    let broken = stream::iter([Err(std::io::Error::other("the client is gone"))]);
    let body = body(&data(300 * KIB)).chain(broken).boxed();
    let put = s.engine.put(&key("k"), None, body).await;
    assert!(matches!(put, Err(Error::Incomplete(_))), "{put:?}");

    let record = s.one(Op::Put);
    assert_eq!((record.op, record.outcome), (Op::Put, Outcome::Error));
    assert_eq!(record.bytes, 300 * KIB as u64);
}

#[tokio::test]
async fn timings_a_put_that_is_dropped_before_its_end_gives_one_error_record() {
    let s = setup();
    s.store.hold_syncs();
    let engine = s.engine.clone();
    let put = tokio::spawn(async move { engine.put(&key("k"), None, body(b"bytes")).await });
    s.store.sync_started(1).await;
    put.abort();
    assert!(put.await.unwrap_err().is_cancelled());
    s.store.release_syncs();

    let record = s.one(Op::Put);
    assert_eq!((record.op, record.outcome), (Op::Put, Outcome::Error));
    assert_eq!(record.bytes, 5);
}

#[tokio::test]
async fn a_lazy_put_has_no_sync_stage() {
    let lazy = Limits {
        durability: Durability::Lazy {
            interval: Duration::from_secs(3600),
            max_pending: 1000,
        },
        ..NO_LIMITS
    };
    let s = start_with(None, lazy);
    s.store.hold_syncs();
    let engine = s.engine.clone();
    let put = tokio::spawn(async move { engine.put(&key("k"), None, body(&data(64 * KIB))).await });
    // In immediate mode a sync would start first, and the put would wait for it.
    let synced = pin!(s.store.sync_started(1));
    let first = select(put, synced).await;
    s.store.release_syncs();
    let Either::Left((put, _)) = first else {
        panic!("a sync started before the lazy put answered");
    };
    assert_eq!(put.unwrap(), Ok(()));

    let record = s.one(Op::Put);
    assert_eq!((record.op, record.outcome), (Op::Put, Outcome::Stored));
    assert_eq!(record.bytes, 64 * KIB as u64);
    assert_eq!(record.stages.sync, Duration::ZERO);
    assert_eq!(s.clock.now(), Duration::ZERO);
    assert_sum(&record);
}
