//! The engine on a real SliceFS store, where equal bytes have the same root.

mod common;

use bytes::Bytes;
use common::{Sandbox, files, open, xorshift};
use futures_util::{StreamExt, stream};
use slicecache_api::{
    BlobReader, BlobWriter, Cache, ChunkId, ChunkStore, Chunker, Collection, EntryKey, Namespace,
    PeerCounters, Result, Root, Volume,
};
use slicecache_core::{
    AskAllPeers, Chunkers, Durability, Engine, Limits, MemIndex, MemPendingLog, MemTransport, Parts,
};
use slicecache_store_slicefs::{FastCdcChunker, SliceStore};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Call = Box<dyn FnOnce() + Send>;

/// The real store. The first `open` that fails makes a call before it returns its error.
struct SlowToFail {
    store: Arc<SliceStore>,
    call: Mutex<Option<Call>>,
}

impl ChunkStore for SlowToFail {
    fn begin(&self, chunker: Arc<dyn Chunker>) -> Result<Box<dyn BlobWriter>> {
        self.store.begin(chunker)
    }

    fn sync(&self) -> Result<u64> {
        self.store.sync()
    }

    fn epoch(&self) -> u64 {
        self.store.epoch()
    }

    fn open(&self, root: &Root) -> Result<Box<dyn BlobReader>> {
        self.store.open(root).inspect_err(|_| {
            let call = self.call.lock().unwrap().take();
            if let Some(call) = call {
                call();
            }
        })
    }

    fn chunks(&self, root: &Root) -> Result<Vec<ChunkId>> {
        self.store.chunks(root)
    }

    fn read_chunk(&self, id: &ChunkId) -> Result<Bytes> {
        self.store.read_chunk(id)
    }

    fn disk_bytes(&self) -> Result<u64> {
        self.store.disk_bytes()
    }

    fn volume(&self) -> Result<Volume> {
        self.store.volume()
    }

    fn begin_collect(&self) -> Result<Box<dyn Collection>> {
        self.store.begin_collect()
    }
}

/// Build A finds that the entry is lost. Before it removes the entry from the index, build B
/// stores the same bytes again. The new entry is equal to the lost one and must stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_get_does_not_remove_an_entry_that_was_stored_again() {
    let sandbox = Sandbox::new();
    let index = Arc::new(MemIndex::default());
    let key = EntryKey::new(Namespace::parse("test").unwrap(), b"key".to_vec()).unwrap();
    let bytes = Bytes::from(xorshift(1, 300_000));
    let body = || stream::iter([Ok(bytes.clone())]).boxed();
    let start = |opened: &common::Opened| {
        let store = Arc::new(SlowToFail {
            store: opened.store.clone(),
            call: Mutex::default(),
        });
        let transport = Arc::new(MemTransport::default());
        let parts = Parts {
            store: store.clone(),
            index: index.clone(),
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
        (Engine::start(parts, limits), store)
    };

    let opened = open(&sandbox);
    let (engine, store) = start(&opened);
    engine.put(&key, None, body()).await.unwrap();
    engine.stop().await;
    drop((engine, store, opened));
    for pack in files(&sandbox.store().join("chunks/pack")) {
        std::fs::remove_file(pack).unwrap();
    }

    let opened = open(&sandbox);
    let (engine, store) = start(&opened);
    let put = {
        let (engine, key, body) = (engine.clone(), key.clone(), body());
        async move { engine.put(&key, None, body).await.unwrap() }
    };
    let runtime = tokio::runtime::Handle::current();
    *store.call.lock().unwrap() = Some(Box::new(move || runtime.block_on(put)));
    assert!(engine.get(&key).await.is_none(), "this get saw the loss");
    assert!(store.call.lock().unwrap().is_none(), "the put ran");
    assert!(engine.get(&key).await.is_some(), "the put was acknowledged");
}
