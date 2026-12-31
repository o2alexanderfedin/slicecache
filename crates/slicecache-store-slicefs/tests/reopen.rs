//! The lease and the reopen of a store that refuses to write.

mod common;

use bytes::Bytes;
use common::{Opened, Sandbox, change_a_byte, files, open, put, read, xorshift};
use futures_util::{StreamExt, TryStreamExt, stream};
use slicecache_api::{
    BodyStream, Cache, ChunkStore, EntryKey, Error, Namespace, PeerCounters, Result,
};
use slicecache_core::{
    AskAllPeers, Chunkers, Durability, Engine, Limits, MemIndex, MemPendingLog, MemTransport, Parts,
};
use slicecache_store_slicefs::FastCdcChunker;
use std::collections::HashMap;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const MIB: usize = 1 << 20;
const RENEW: Duration = Duration::from_secs(15);

/// An engine on a SliceFS store and an index in memory.
struct Setup {
    engine: Arc<Engine>,
    opened: Opened,
    sandbox: Sandbox,
}

fn setup() -> Setup {
    let sandbox = Sandbox::new();
    let opened = open(&sandbox);
    let transport = Arc::new(MemTransport::default());
    let parts = Parts {
        store: opened.store.clone(),
        index: Arc::new(MemIndex::default()),
        chunkers: Chunkers {
            default: Arc::new(FastCdcChunker::default()),
            by_namespace: HashMap::new(),
        },
        peers: Arc::new(AskAllPeers(transport.clone())),
        transport,
        clock: opened.clock.clone(),
        eviction: None,
        timings: None,
        pending_log: Arc::new(MemPendingLog::default()),
        peer_counters: PeerCounters::default(),
    };
    let limits = Limits {
        max_entry_bytes: u64::MAX,
        commit_wait: Duration::ZERO,
        durability: Durability::Immediate,
    };
    Setup {
        engine: Engine::start(parts, limits),
        opened,
        sandbox,
    }
}

impl Setup {
    async fn put(&self, name: &str, bytes: &[u8]) -> Result<()> {
        let piece = Ok(Bytes::copy_from_slice(bytes));
        self.put_body(name, stream::iter([piece]).boxed()).await
    }

    async fn put_body(&self, name: &str, body: BodyStream) -> Result<()> {
        self.engine.put(&key(name), None, body).await
    }

    async fn get(&self, name: &str) -> Option<Vec<u8>> {
        let hit = self.engine.get(&key(name)).await?;
        let pieces: Vec<Bytes> = hit.body.try_collect().await.unwrap();
        Some(pieces.concat())
    }

    /// Wait until the maintenance loop sleeps, move the clock and wait until it sleeps again.
    async fn advance(&self, d: Duration) {
        self.opened.clock.pending(1).await;
        self.opened.clock.advance(d);
        self.opened.clock.pending(1).await;
    }
}

fn key(name: &str) -> EntryKey {
    EntryKey::new(Namespace::parse("test").unwrap(), name.into()).unwrap()
}

/// The files of the leases and their contents.
fn leases(sandbox: &Sandbox) -> Vec<(PathBuf, Vec<u8>)> {
    let files = files(&sandbox.store().join("chunks/lease")).into_iter();
    files
        .map(|path| (path.clone(), std::fs::read(path).unwrap()))
        .collect()
}

fn lose_the_lease(sandbox: &Sandbox) {
    for (path, _) in leases(sandbox) {
        std::fs::remove_file(path).unwrap();
    }
}

/// SliceFS can write nothing and cannot open while this lives.
struct NoWrites(PathBuf);

impl NoWrites {
    fn new(sandbox: &Sandbox) -> Self {
        let temp = sandbox.store().join("chunks/temp");
        std::fs::set_permissions(&temp, Permissions::from_mode(0o555)).unwrap();
        NoWrites(temp)
    }
}

impl Drop for NoWrites {
    fn drop(&mut self) {
        std::fs::set_permissions(&self.0, Permissions::from_mode(0o755)).unwrap();
    }
}

#[tokio::test]
async fn the_lease_is_renewed_every_15_seconds_of_the_injected_clock() {
    let s = setup();
    let first = leases(&s.sandbox);
    assert_eq!(first.len(), 1);
    let nearly = RENEW - Duration::from_millis(1);
    s.advance(nearly).await;
    assert_eq!(leases(&s.sandbox), first);
    s.advance(RENEW - nearly).await;
    let renewed = leases(&s.sandbox);
    assert_eq!(renewed.len(), 1);
    assert_eq!(renewed[0].0, first[0].0);
    assert_ne!(renewed[0].1, first[0].1);
}

#[tokio::test]
async fn a_lost_lease_opens_the_store_again_and_service_goes_on() {
    let s = setup();
    let (a, b) = (xorshift(1, 3 * MIB), xorshift(2, 3 * MIB));
    s.put("a", &a).await.unwrap();
    let old = leases(&s.sandbox);
    lose_the_lease(&s.sandbox);
    s.advance(RENEW).await;
    assert!(s.get("a").await == Some(a));
    s.put("b", &b).await.unwrap();
    assert!(s.get("b").await == Some(b));
    let new = leases(&s.sandbox);
    assert_eq!(new.len(), 1);
    assert_ne!(new[0].0, old[0].0);
}

#[test]
fn a_blob_of_the_old_epoch_is_not_covered_by_a_new_sync() {
    let sandbox = Sandbox::new();
    let opened = open(&sandbox);
    let store = &opened.store;
    let blob = put(&**store, &xorshift(1, 3 * MIB)).unwrap();
    lose_the_lease(&sandbox);
    store.maintain().unwrap();
    assert_ne!(store.sync().unwrap(), blob.epoch);
    assert_eq!(store.open(&blob.root).err(), Some(Error::Missing));
}

#[tokio::test]
async fn a_put_that_was_open_during_a_reopen_is_not_acknowledged() {
    let s = setup();
    let bytes = Bytes::from(xorshift(1, 3 * MIB));
    let (first, rest) = (bytes.slice(..MIB), bytes.slice(MIB..));
    // The engine asks for the rest when it has given the first piece to the store.
    let reopen = async {
        lose_the_lease(&s.sandbox);
        s.advance(RENEW).await;
    };
    let (go, gone) = tokio::sync::oneshot::channel();
    let (asked, ask) = tokio::sync::oneshot::channel();
    let rest = async move {
        asked.send(()).unwrap();
        gone.await.unwrap();
        Ok(rest)
    };
    let body = stream::iter([Ok(first)]).chain(stream::once(rest)).boxed();
    let (answer, ()) = tokio::join!(s.put_body("key", body), async {
        ask.await.unwrap();
        reopen.await;
        go.send(()).unwrap();
    });
    assert!(matches!(answer, Err(Error::Unavailable(_))), "{answer:?}");
    assert_eq!(s.get("key").await, None);
}

#[test]
fn a_reader_that_was_open_during_a_reopen_reads_to_the_end() {
    let sandbox = Sandbox::new();
    let opened = open(&sandbox);
    let store = &opened.store;
    let bytes = xorshift(1, 3 * MIB);
    let blob = put(&**store, &bytes).unwrap();
    store.sync().unwrap();
    let mut reader = store.open(&blob.root).unwrap();
    let first = reader.read_at(0, MIB).unwrap();
    lose_the_lease(&sandbox);
    store.maintain().unwrap();
    let rest = reader.read_at(MIB as u64, 2 * MIB).unwrap();
    assert!([first, rest].concat() == bytes);
}

#[tokio::test]
async fn a_failed_sync_opens_the_store_again() {
    let s = setup();
    let epoch = s.opened.store.sync().unwrap();
    let no_writes = NoWrites::new(&s.sandbox);
    s.put("key", b"first").await.unwrap_err();
    drop(no_writes);
    s.put("key", b"second").await.unwrap();
    assert_eq!(s.get("key").await.unwrap(), b"second");
    assert!(s.opened.store.sync().unwrap() > epoch);
}

#[tokio::test]
async fn when_the_store_cannot_open_again_reads_go_on() {
    let s = setup();
    let a = xorshift(1, 3 * MIB);
    s.put("a", &a).await.unwrap();
    let no_writes = NoWrites::new(&s.sandbox);
    lose_the_lease(&s.sandbox);
    s.advance(RENEW).await;
    assert!(s.get("a").await == Some(a));
    s.put("b", b"bytes").await.unwrap_err();
    drop(no_writes);
    s.put("b", b"bytes").await.unwrap();
    assert_eq!(s.get("b").await.unwrap(), b"bytes");
}

#[test]
fn a_lasting_damage_opens_the_store_again_only_one_time() {
    let sandbox = Sandbox::new();
    let bytes = xorshift(1, 3 * MIB);
    let opened = open(&sandbox);
    let root = put(&*opened.store, &bytes).unwrap().root;
    opened.store.sync().unwrap();
    drop(opened);
    change_a_byte(&sandbox.store());

    let opened = open(&sandbox);
    let store = &opened.store;
    let damaged = || matches!(read(&**store, &root), Err(Error::Damaged(_)));
    assert!(damaged());
    put(&**store, &bytes).unwrap();
    assert_eq!(store.sync(), Ok(2));

    let other = xorshift(2, MIB);
    let mut writer = store.begin(Arc::new(FastCdcChunker::default())).unwrap();
    assert!(damaged());
    put(&**store, &bytes).unwrap();
    writer.write(&other).unwrap();
    let blob = writer.finish().unwrap();
    assert_eq!(store.sync(), Ok(2));
    assert_eq!(blob.epoch, 2);
    assert!(read(&**store, &blob.root).unwrap() == other);
}
