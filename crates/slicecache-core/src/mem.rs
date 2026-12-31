//! In-memory parts for tests. They follow the rules of the traits, and a test can make them
//! fail or hold a call.

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::future::BoxFuture;
use slicecache_api::{
    ActionCache, Blob, BlobReader, BlobWriter, Cache, ChunkId, ChunkStore, Chunker, Collection,
    Discovery, Entry, EntryKey, Error, Frontend, Offer, PeerId, PeerService, PendingLog, Result,
    Root, StageRecord, Target, Timings, Totals, Traffic, Transport, Volume,
};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::watch;

/// Cuts at a fixed size, which is at least 1.
pub struct FixedChunker(pub usize);

impl Chunker for FixedChunker {
    fn max_len(&self) -> usize {
        self.0
    }

    fn first_len(&self, window: &[u8]) -> usize {
        window.len().min(self.0)
    }
}

/// A [`ChunkStore`] in memory. Each blob gets a root of its own, also for equal bytes.
#[derive(Clone, Default)]
pub struct MemStore(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<StoreState>,
    syncs: Gate,
    reads: Gate,
    chunk_reads: Gate,
    local_lens: Gate,
    collections: Gate,
}

#[derive(Default)]
struct StoreState {
    blobs: HashMap<Root, MemBlob>,
    /// The number of blobs that were finished. It is also the root of the last one.
    finished: u64,
    epoch: u64,
    accepted_bytes: u64,
    read_bytes: u64,
    fail_next_sync: bool,
    reopen_at_next_open: bool,
    fail_reads: usize,
    maintain_every: Option<Duration>,
    maintains: usize,
    fail_next_maintain: bool,
    collects: usize,
    /// The space that each collection got for its copies, in their order.
    rooms: Vec<u64>,
    /// The size of the disk, and what other programs use of it.
    disk: Option<(u64, u64)>,
    /// Deleted data keeps its disk space. It has the most that was in use.
    held_space: Option<u64>,
    /// Each chunk takes this part of its length on the disk. 0 is 1.
    shared: u64,
    fail_next_collect: bool,
    next_root: Option<Root>,
    chunk_reads: u64,
    hashes: u64,
    links: u64,
    /// The chunks that writers took with `push_chunk`. As in SliceFS, they stay in the store
    /// when their writer is dropped, until the store opens again. They have no disk space here.
    loose: HashMap<ChunkId, Chunk>,
}

struct MemBlob {
    chunks: Vec<Chunk>,
    len: u64,
    number: u64,
    epoch: u64,
    durable: bool,
}

#[derive(Clone)]
struct Chunk {
    id: ChunkId,
    bytes: Bytes,
    /// What a read of this chunk gives in place of the bytes.
    fault: Option<Error>,
}

impl MemStore {
    fn state(&self) -> MutexGuard<'_, StoreState> {
        self.0.state.lock().unwrap()
    }

    /// Act like a store that is opened again: blobs that are not durable are gone.
    pub fn reopen(&self) {
        let mut state = self.state();
        state.epoch += 1;
        state.blobs.retain(|_, blob| blob.durable);
        state.loose.clear();
    }

    /// For tests: the next [`ChunkStore::open`] first opens the store again, as
    /// [`reopen`](Self::reopen) does (a new epoch; blobs that are not durable are gone).
    pub fn reopen_at_next_open(&self) {
        self.state().reopen_at_next_open = true;
    }

    pub fn lose_chunk(&self, root: &Root, i: usize) {
        self.spoil_chunk(root, i, Error::Missing);
    }

    pub fn damage_chunk(&self, root: &Root, i: usize) {
        self.spoil_chunk(root, i, Error::Damaged("a test damaged the chunk".into()));
    }

    fn spoil_chunk(&self, root: &Root, i: usize, fault: Error) {
        self.state().blobs.get_mut(root).unwrap().chunks[i].fault = Some(fault);
    }

    /// The next `n` reads give [`Error::Unavailable`].
    pub fn fail_reads(&self, n: usize) {
        self.state().fail_reads = n;
    }

    pub fn fail_next_sync(&self) {
        self.state().fail_next_sync = true;
    }

    /// Each sync waits at its start until [`release_syncs`](Self::release_syncs).
    pub fn hold_syncs(&self) {
        self.0.syncs.hold();
    }

    pub fn release_syncs(&self) {
        self.0.syncs.release();
    }

    /// Wait until `n` syncs have started since the store was made.
    pub async fn sync_started(&self, n: usize) {
        self.0.syncs.started(n).await;
    }

    /// Each read waits at its start until [`release_reads`](Self::release_reads).
    pub fn hold_reads(&self) {
        self.0.reads.hold();
    }

    pub fn release_reads(&self) {
        self.0.reads.release();
    }

    /// Wait until `n` reads have started since the store was made.
    pub async fn read_started(&self, n: usize) {
        self.0.reads.started(n).await;
    }

    /// For tests: each [`ChunkStore::read_chunk`] waits at its start until
    /// [`release_chunk_reads`](Self::release_chunk_reads).
    pub fn hold_chunk_reads(&self) {
        self.0.chunk_reads.hold();
    }

    pub fn release_chunk_reads(&self) {
        self.0.chunk_reads.release();
    }

    /// Wait until `n` calls of [`ChunkStore::read_chunk`] have started since the store was made.
    pub async fn chunk_read_started(&self, n: usize) {
        self.0.chunk_reads.started(n).await;
    }

    /// For tests: each [`BlobWriter::local_len`] waits at its start until
    /// [`release_local_lens`](Self::release_local_lens).
    pub fn hold_local_lens(&self) {
        self.0.local_lens.hold();
    }

    pub fn release_local_lens(&self) {
        self.0.local_lens.release();
    }

    /// Wait until `n` calls of [`BlobWriter::local_len`] have started since the store was made.
    pub async fn local_len_started(&self, n: usize) {
        self.0.local_lens.started(n).await;
    }

    /// The number of syncs that have started.
    pub fn syncs(&self) -> usize {
        *self.0.syncs.started.borrow()
    }

    /// The bytes that all writers took.
    pub fn accepted_bytes(&self) -> u64 {
        self.state().accepted_bytes
    }

    /// The bytes that all reads returned.
    pub fn read_bytes(&self) -> u64 {
        self.state().read_bytes
    }

    /// Ask for maintenance. An engine reads this when it starts.
    pub fn set_maintain_every(&self, every: Duration) {
        self.state().maintain_every = Some(every);
    }

    pub fn fail_next_maintain(&self) {
        self.state().fail_next_maintain = true;
    }

    /// The store is on a disk of this size, and other programs use `others` of it.
    pub fn set_disk(&self, total: u64, others: u64) {
        self.state().disk = Some((total, others));
    }

    /// From now on each chunk takes 1/`times` of its length on the disk, as if `times` entries
    /// had it.
    pub fn share_chunks(&self, times: u64) {
        self.state().shared = times;
    }

    /// From now on a delete does not make the disk more free.
    pub fn hold_space(&self) {
        let used = self.disk_bytes().unwrap();
        self.state().held_space = Some(used);
    }

    /// The next blob gets this root, as equal bytes do in a real store.
    pub fn set_next_root(&self, root: Root) {
        self.state().next_root = Some(root);
    }

    /// Let each collection wait after it has found the broken blobs.
    pub fn hold_collections(&self) {
        self.0.collections.hold();
    }

    pub fn release_collections(&self) {
        self.0.collections.release();
    }

    /// Wait until `n` collections have found the broken blobs.
    pub async fn collections_looked(&self, n: usize) {
        self.0.collections.started(n).await;
    }

    pub fn fail_next_collect(&self) {
        self.state().fail_next_collect = true;
    }

    /// The number of collections that ended well.
    pub fn collects(&self) -> usize {
        self.state().collects
    }

    /// The space that each collection got for its copies, the first one first.
    pub fn rooms(&self) -> Vec<u64> {
        self.state().rooms.clone()
    }

    /// The number of `maintain` calls.
    pub fn maintains(&self) -> usize {
        self.state().maintains
    }

    /// For tests: the reads of single chunks that found a good one (`read_chunk` and
    /// `BlobWriter::local_len`).
    pub fn chunk_reads(&self) -> u64 {
        self.state().chunk_reads
    }

    /// For tests: the hashes of chunks of other stores (`BlobWriter::push_chunk`).
    pub fn hashes(&self) -> u64 {
        self.state().hashes
    }

    /// For tests: the chunks that were linked by id (`BlobWriter::push_known`).
    pub fn links(&self) -> u64 {
        self.state().links
    }

    /// The first good chunk with this id in any blob, or a chunk that a writer took.
    fn good_chunk(state: &StoreState, id: &ChunkId) -> Option<Chunk> {
        let mut chunks = state.blobs.values().flat_map(|blob| &blob.chunks);
        let found = chunks.find(|chunk| chunk.fault.is_none() && chunk.id == *id);
        found.or_else(|| state.loose.get(id)).cloned()
    }

    pub fn chunk_lens(&self, root: &Root) -> Vec<usize> {
        let state = self.state();
        let chunks = state.blobs[root].chunks.iter();
        chunks.map(|chunk| chunk.bytes.len()).collect()
    }
}

impl ChunkStore for MemStore {
    fn begin(&self, chunker: Arc<dyn Chunker>) -> Result<Box<dyn BlobWriter>> {
        Ok(Box::new(Writer {
            store: self.clone(),
            chunker,
            epoch: self.state().epoch,
            uncut: BytesMut::new(),
            chunks: Vec::new(),
        }))
    }

    fn sync(&self) -> Result<u64> {
        let (epoch, finished) = {
            let state = self.state();
            (state.epoch, state.finished)
        };
        self.0.syncs.pass();
        let mut state = self.state();
        if std::mem::take(&mut state.fail_next_sync) {
            return Err(Error::Unavailable("a test made the sync fail".into()));
        }
        if state.epoch != epoch {
            return Err(Error::Unavailable("the store was opened again".into()));
        }
        // A blob that was finished after this call began is not covered.
        for blob in state.blobs.values_mut() {
            blob.durable |= blob.epoch == epoch && blob.number <= finished;
        }
        Ok(epoch)
    }

    fn epoch(&self) -> u64 {
        self.state().epoch
    }

    fn open(&self, root: &Root) -> Result<Box<dyn BlobReader>> {
        let mut state = self.state();
        if std::mem::take(&mut state.reopen_at_next_open) {
            state.epoch += 1;
            state.blobs.retain(|_, blob| blob.durable);
            state.loose.clear();
        }
        let len = state.blobs.get(root).ok_or(Error::Missing)?.len;
        drop(state);
        Ok(Box::new(Reader {
            store: self.clone(),
            root: *root,
            len,
        }))
    }

    fn chunks(&self, root: &Root) -> Result<Vec<ChunkId>> {
        let state = self.state();
        let chunks = &state.blobs.get(root).ok_or(Error::Missing)?.chunks;
        Ok(chunks.iter().map(|chunk| chunk.id).collect())
    }

    fn read_chunk(&self, id: &ChunkId) -> Result<Bytes> {
        self.0.chunk_reads.pass();
        let mut state = self.state();
        let chunk = MemStore::good_chunk(&state, id).ok_or(Error::Missing)?;
        state.chunk_reads += 1;
        Ok(chunk.bytes)
    }

    /// The sum of the lengths of all chunks, or a part: see [`share_chunks`](Self::share_chunks).
    fn disk_bytes(&self) -> Result<u64> {
        let state = self.state();
        let chunks = state.blobs.values().flat_map(|blob| &blob.chunks);
        let bytes: u64 = chunks.map(|chunk| chunk.bytes.len() as u64).sum();
        Ok(bytes / state.shared.max(1))
    }

    fn volume(&self) -> Result<Volume> {
        let used = self.disk_bytes()?;
        let state = self.state();
        let (total, others) = state.disk.unwrap_or((u64::MAX, 0));
        let used = used.max(state.held_space.unwrap_or(0));
        Ok(Volume {
            free: total.saturating_sub(others + used),
            total,
        })
    }

    fn begin_collect(&self) -> Result<Box<dyn Collection>> {
        self.reopen();
        Ok(Box::new(MemCollection {
            store: self.clone(),
            epoch: self.state().epoch,
        }))
    }

    fn maintain_every(&self) -> Option<Duration> {
        self.state().maintain_every
    }

    fn maintain(&self) -> Result<()> {
        let mut state = self.state();
        state.maintains += 1;
        if std::mem::take(&mut state.fail_next_maintain) {
            return Err(Error::Unavailable(
                "a test made the maintenance fail".into(),
            ));
        }
        Ok(())
    }
}

/// Good enough for tests: 64 bits.
fn chunk_id(bytes: &[u8]) -> ChunkId {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let mut id = [0; 33];
    id[25..].copy_from_slice(&hasher.finish().to_le_bytes());
    ChunkId(id)
}

struct MemCollection {
    store: MemStore,
    epoch: u64,
}

impl Collection for MemCollection {
    fn run(self: Box<Self>, live: &[Root], room: u64, stop: &Arc<AtomicBool>) -> Result<Vec<Root>> {
        let mut state = self.store.state();
        state.rooms.push(room);
        if std::mem::take(&mut state.fail_next_collect) || stop.load(SeqCst) {
            return Err(Error::Unavailable("the collection stopped".into()));
        }
        let whole = |blob: &MemBlob| blob.chunks.iter().all(|chunk| chunk.fault.is_none());
        let is_broken = |root: &&Root| !state.blobs.get(*root).is_some_and(whole);
        let broken: Vec<Root> = live.iter().filter(is_broken).copied().collect();
        let live: HashSet<&Root> = live.iter().filter(|root| !broken.contains(root)).collect();
        drop(state);
        self.store.0.collections.pass();
        let mut state = self.store.state();
        let epoch = self.epoch;
        state
            .blobs
            .retain(|root, blob| blob.epoch >= epoch || live.contains(root));
        state.collects += 1;
        Ok(broken)
    }
}

struct Writer {
    store: MemStore,
    chunker: Arc<dyn Chunker>,
    epoch: u64,
    uncut: BytesMut,
    chunks: Vec<Chunk>,
}

impl Writer {
    fn cut(&mut self, at_end: bool) {
        let max = self.chunker.max_len();
        while !self.uncut.is_empty() && (at_end || self.uncut.len() >= max) {
            let window = &self.uncut[..self.uncut.len().min(max)];
            let len = self.chunker.first_len(window);
            let bytes = self.uncut.split_to(len).freeze();
            self.chunks.push(Chunk {
                id: chunk_id(&bytes),
                bytes,
                fault: None,
            });
        }
    }
}

impl BlobWriter for Writer {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        self.uncut.extend_from_slice(data);
        self.cut(false);
        self.store.state().accepted_bytes += data.len() as u64;
        Ok(())
    }

    fn push_chunk(&mut self, id: &ChunkId, bytes: &[u8]) -> Result<()> {
        self.store.state().hashes += 1;
        if bytes.is_empty() || chunk_id(bytes) != *id {
            return Err(Error::Damaged("a chunk with another hash".into()));
        }
        self.cut(true);
        let chunk = Chunk {
            id: *id,
            bytes: Bytes::copy_from_slice(bytes),
            fault: None,
        };
        let mut state = self.store.state();
        state.accepted_bytes += chunk.bytes.len() as u64;
        if state.epoch == self.epoch {
            state.loose.insert(*id, chunk.clone());
        }
        drop(state);
        self.chunks.push(chunk);
        Ok(())
    }

    /// A read in memory checks no hash: a chunk with a fault is not found.
    fn local_len(&mut self, id: &ChunkId) -> Result<Option<u64>> {
        self.store.0.local_lens.pass();
        let mut state = self.store.state();
        let Some(chunk) = MemStore::good_chunk(&state, id) else {
            return Ok(None);
        };
        state.chunk_reads += 1;
        Ok(Some(chunk.bytes.len() as u64))
    }

    /// A new epoch since the begin stands for a collection: the chunk may be gone.
    fn push_known(&mut self, id: &ChunkId, len: u64) -> Result<()> {
        let gone = || Error::Unavailable("a chunk went away during the copy".into());
        self.cut(true);
        let own = self.chunks.iter().find(|chunk| chunk.id == *id).cloned();
        let chunk = {
            let mut state = self.store.state();
            if state.epoch != self.epoch {
                return Err(gone());
            }
            let chunk = own.or_else(|| MemStore::good_chunk(&state, id));
            let chunk = chunk.filter(|chunk| chunk.bytes.len() as u64 == len);
            let chunk = chunk.ok_or_else(gone)?;
            state.links += 1;
            chunk
        };
        self.chunks.push(chunk);
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> Result<Blob> {
        self.cut(true);
        let len = self.chunks.iter().map(|c| c.bytes.len() as u64).sum();
        let epoch = self.epoch;
        let mut state = self.store.state();
        state.finished += 1;
        let number = state.finished;
        let mut root = Root([0; 33]);
        root.0[..8].copy_from_slice(&number.to_le_bytes());
        let root = state.next_root.take().unwrap_or(root);
        // The blob of an earlier opening is lost.
        if state.epoch == epoch {
            let blob = MemBlob {
                chunks: std::mem::take(&mut self.chunks),
                len,
                number,
                epoch,
                durable: false,
            };
            state.blobs.insert(root, blob);
        }
        Ok(Blob { root, len, epoch })
    }
}

struct Reader {
    store: MemStore,
    root: Root,
    len: u64,
}

impl BlobReader for Reader {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, offset: u64, max: usize) -> Result<Bytes> {
        self.store.0.reads.pass();
        let mut state = self.store.state();
        if state.fail_reads > 0 {
            state.fail_reads -= 1;
            return Err(Error::Unavailable("a test made the read fail".into()));
        }
        let blob = state.blobs.get(&self.root).ok_or(Error::Missing)?;
        let mut out = BytesMut::new();
        let mut start = 0; // of the chunk
        for chunk in &blob.chunks {
            let end = start + chunk.bytes.len() as u64;
            let at = offset + out.len() as u64;
            if start <= at && at < end && out.len() < max {
                if let Some(fault) = &chunk.fault {
                    return Err(fault.clone());
                }
                let rest = &chunk.bytes[(at - start) as usize..];
                out.extend_from_slice(&rest[..rest.len().min(max - out.len())]);
            }
            start = end;
        }
        state.read_bytes += out.len() as u64;
        Ok(out.freeze())
    }
}

/// Counts calls and can hold them.
#[derive(Default)]
struct Gate {
    held: Mutex<bool>,
    released: Condvar,
    started: watch::Sender<usize>,
}

impl Gate {
    fn pass(&self) {
        self.started.send_modify(|n| *n += 1);
        let held = self.held.lock().unwrap();
        drop(self.released.wait_while(held, |held| *held).unwrap());
    }

    fn hold(&self) {
        *self.held.lock().unwrap() = true;
    }

    fn release(&self) {
        *self.held.lock().unwrap() = false;
        self.released.notify_all();
    }

    async fn started(&self, n: usize) {
        let mut started = self.started.subscribe();
        let enough = started.wait_for(|now| *now >= n).await;
        enough.expect("the gate has the sender");
    }
}

/// An [`ActionCache`] in memory.
#[derive(Default)]
pub struct MemIndex {
    state: Mutex<IndexState>,
    commits: Gate,
}

#[derive(Default)]
struct IndexState {
    entries: HashMap<EntryKey, Entry>,
    /// The keys in the order of their use. A key can be there more than one time.
    uses: Vec<EntryKey>,
    commits: usize,
    fail_next_commit: bool,
    fail_next_get: bool,
    /// The note of [`ActionCache::note_collection`].
    collection_did_not_end: bool,
}

impl MemIndex {
    fn state(&self) -> MutexGuard<'_, IndexState> {
        self.state.lock().unwrap()
    }

    /// Each `put_many` waits at its start until [`release_commits`](Self::release_commits).
    pub fn hold_commits(&self) {
        self.commits.hold();
    }

    pub fn release_commits(&self) {
        self.commits.release();
    }

    /// Wait until `n` calls of `put_many` have started since the index was made.
    pub async fn commit_started(&self, n: usize) {
        self.commits.started(n).await;
    }

    pub fn fail_next_commit(&self) {
        self.state().fail_next_commit = true;
    }

    pub fn fail_next_get(&self) {
        self.state().fail_next_get = true;
    }

    /// The number of `put_many` calls that stored their entries.
    pub fn commits(&self) -> usize {
        self.state().commits
    }

    /// The number of entries.
    #[allow(clippy::len_without_is_empty)] // tests compare the number
    pub fn len(&self) -> usize {
        self.state().entries.len()
    }
}

impl ActionCache for MemIndex {
    fn get(&self, key: &EntryKey) -> Result<Option<Entry>> {
        let mut state = self.state();
        if std::mem::take(&mut state.fail_next_get) {
            return Err(Error::Unavailable("a test made the index fail".into()));
        }
        Ok(state.entries.get(key).copied())
    }

    fn put_many(&self, entries: &[(EntryKey, Entry)]) -> Result<()> {
        // Not under the lock: a get must not wait for a held commit.
        self.commits.pass();
        let mut state = self.state();
        if std::mem::take(&mut state.fail_next_commit) {
            return Err(Error::Unavailable("a test made the commit fail".into()));
        }
        state.entries.extend(entries.iter().cloned());
        let keys = entries.iter().map(|(key, _)| key.clone());
        state.uses.extend(keys);
        state.commits += 1;
        Ok(())
    }

    fn remove_if(&self, key: &EntryKey, entry: &Entry) -> Result<bool> {
        let mut state = self.state();
        let same = state.entries.get(key) == Some(entry);
        if same {
            state.entries.remove(key);
        }
        Ok(same)
    }

    fn remove_many(&self, entries: &[(EntryKey, Entry)]) -> Result<()> {
        for (key, entry) in entries {
            self.remove_if(key, entry)?;
        }
        Ok(())
    }

    fn touch(&self, keys: &[EntryKey]) -> Result<()> {
        self.state().uses.extend_from_slice(keys);
        Ok(())
    }

    fn by_last_use(&self) -> Result<Vec<(EntryKey, Entry)>> {
        let state = self.state();
        let mut seen = HashSet::new();
        let last_first = state.uses.iter().rev().filter(|key| seen.insert(*key));
        let entry = |key: &EntryKey| Some((key.clone(), *state.entries.get(key)?));
        let mut entries: Vec<_> = last_first.filter_map(entry).collect();
        entries.reverse();
        Ok(entries)
    }

    fn totals(&self) -> Result<Totals> {
        let state = self.state();
        Ok(Totals {
            entries: state.entries.len() as u64,
            entry_bytes: state.entries.values().map(|entry| entry.len).sum(),
            disk_bytes: 0,
        })
    }

    fn note_collection(&self, begins: bool) -> Result<()> {
        self.state().collection_did_not_end = begins;
        Ok(())
    }

    fn collection_did_not_end(&self) -> Result<bool> {
        Ok(self.state().collection_did_not_end)
    }
}

/// [`Timings`] that keeps each record in memory.
#[derive(Default)]
pub struct MemTimings(Mutex<Vec<StageRecord>>);

impl MemTimings {
    /// The records so far, in the order they came.
    pub fn records(&self) -> Vec<StageRecord> {
        self.0.lock().unwrap().clone()
    }
}

impl Timings for MemTimings {
    fn record(&self, record: StageRecord) {
        self.0.lock().unwrap().push(record);
    }
}

/// A [`PendingLog`] in memory.
#[derive(Default)]
pub struct MemPendingLog {
    records: Mutex<Vec<(EntryKey, Root)>>,
    fail_next_append: AtomicBool,
}

impl MemPendingLog {
    /// The next `append` fails and adds nothing.
    pub fn fail_next_append(&self) {
        self.fail_next_append.store(true, SeqCst);
    }
}

impl PendingLog for MemPendingLog {
    fn append(&self, key: &EntryKey, root: &Root) -> Result<()> {
        if self.fail_next_append.swap(false, SeqCst) {
            return Err(Error::Unavailable("a test made the append fail".into()));
        }
        self.records.lock().unwrap().push((key.clone(), *root));
        Ok(())
    }

    fn rewrite(&self, pending: &dyn Fn() -> Vec<(EntryKey, Root)>) -> Result<()> {
        let mut records = self.records.lock().unwrap();
        *records = pending();
        Ok(())
    }

    fn read(&self) -> Result<Vec<(EntryKey, Root)>> {
        let records = self.records.lock().unwrap();
        let mut last: Vec<(EntryKey, Root)> = Vec::new();
        let mut at = HashMap::new();
        for (key, root) in records.iter() {
            match at.get(key) {
                Some(&i) => last[i] = (key.clone(), *root),
                None => {
                    at.insert(key.clone(), last.len());
                    last.push((key.clone(), *root));
                }
            }
        }
        Ok(last)
    }
}

/// A list of targets that a test can change.
#[derive(Default)]
pub struct MemDiscovery(pub Mutex<Vec<Target>>);

#[async_trait]
impl Discovery for MemDiscovery {
    async fn targets(&self) -> Vec<Target> {
        self.0.lock().unwrap().clone()
    }
}

/// A [`Transport`] with no network: it calls each peer.
#[derive(Default)]
pub struct MemTransport(Mutex<TransportState>);

#[derive(Default)]
struct TransportState {
    peers: Vec<(PeerId, Arc<dyn PeerService>)>,
    finds: usize,
    fetched: Vec<ChunkId>,
    /// The `find` calls to each peer.
    finds_by: HashMap<PeerId, usize>,
    /// The chunks that came from each peer.
    fetched_by: HashMap<PeerId, Vec<ChunkId>>,
    received: u64,
}

/// A [`MemTransport`] asks its peers for no more than this in one call.
const MEM_FETCH_BYTES: usize = 20_000;

impl MemTransport {
    fn state(&self) -> MutexGuard<'_, TransportState> {
        self.0.lock().unwrap()
    }

    pub fn connect(&self, peer: PeerId, service: Arc<dyn PeerService>) {
        self.state().peers.push((peer, service));
    }

    /// The number of `find` calls to all peers.
    pub fn finds(&self) -> usize {
        self.state().finds
    }

    /// The chunks that came from all peers.
    pub fn fetched(&self) -> Vec<ChunkId> {
        self.state().fetched.clone()
    }

    /// The number of `find` calls to `peer`.
    pub fn finds_of(&self, peer: &PeerId) -> usize {
        self.state().finds_by.get(peer).copied().unwrap_or(0)
    }

    /// The chunks that came from `peer`.
    pub fn fetched_of(&self, peer: &PeerId) -> Vec<ChunkId> {
        let state = self.state();
        state.fetched_by.get(peer).cloned().unwrap_or_default()
    }

    fn peer(&self, peer: &PeerId) -> Result<Arc<dyn PeerService>> {
        let state = self.state();
        let found = state.peers.iter().find(|(id, _)| id == peer);
        let (_, service) = found.ok_or(Error::Unavailable("no such peer".into()))?;
        Ok(service.clone())
    }
}

#[async_trait]
impl Transport for MemTransport {
    fn connected(&self) -> Vec<PeerId> {
        self.state()
            .peers
            .iter()
            .map(|(id, _)| id.clone())
            .collect()
    }

    async fn find(&self, peer: &PeerId, key: &EntryKey) -> Result<Option<Offer>> {
        {
            let mut state = self.state();
            state.finds += 1;
            *state.finds_by.entry(peer.clone()).or_default() += 1;
        }
        self.peer(peer)?.offer(key).await
    }

    async fn fetch(&self, peer: &PeerId, ids: &[ChunkId]) -> Result<Vec<Bytes>> {
        let chunks = self.peer(peer)?.chunks(ids, MEM_FETCH_BYTES).await?;
        let mut state = self.state();
        let came = &ids[..chunks.len().min(ids.len())];
        state.fetched.extend(came);
        let of_peer = state.fetched_by.entry(peer.clone()).or_default();
        of_peer.extend(came);
        state.received += chunks.iter().map(|chunk| chunk.len() as u64).sum::<u64>();
        Ok(chunks)
    }

    fn traffic(&self) -> Traffic {
        let received = self.state().received;
        Traffic { received, sent: 0 }
    }
}

type Served = Option<Arc<dyn Cache>>;

/// A [`Frontend`] with no protocol: it gives the cache to its [`MemClient`].
pub struct MemFrontend(watch::Sender<Served>);

/// The client side of a [`MemFrontend`].
pub struct MemClient(watch::Receiver<Served>);

impl MemFrontend {
    pub fn new() -> (MemFrontend, MemClient) {
        let (served, client) = watch::channel(None);
        (MemFrontend(served), MemClient(client))
    }
}

impl MemClient {
    /// Wait until the front end serves and get its cache.
    pub async fn cache(&self) -> Arc<dyn Cache> {
        let mut served = self.0.clone();
        let cache = served.wait_for(Option::is_some).await;
        let cache = cache.expect("the front end is gone");
        cache.clone().expect("the wait was for a cache")
    }
}

#[async_trait]
impl Frontend for MemFrontend {
    async fn serve(&self, cache: Arc<dyn Cache>, shutdown: BoxFuture<'static, ()>) -> Result<()> {
        self.0.send_replace(Some(cache));
        shutdown.await;
        self.0.send_replace(None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slicecache_api::Namespace;

    fn key(name: &str) -> EntryKey {
        EntryKey::new(Namespace::parse("test").unwrap(), name.into()).unwrap()
    }

    /// A synced blob of three chunks of 4 bytes, and its root.
    fn three_chunks(store: &MemStore) -> Root {
        let mut writer = store.begin(Arc::new(FixedChunker(4))).unwrap();
        writer.write(b"aaaabbbbcccc").unwrap();
        let blob = writer.finish().unwrap();
        store.sync().unwrap();
        blob.root
    }

    #[test]
    fn local_len_reads_and_push_known_links_with_no_hash() {
        let store = MemStore::default();
        let root = three_chunks(&store);
        let ids = store.chunks(&root).unwrap();
        let mut writer = store.begin(Arc::new(FixedChunker(4))).unwrap();
        let counts = || (store.chunk_reads(), store.hashes(), store.links());
        assert_eq!(writer.local_len(&ids[0]), Ok(Some(4)));
        assert_eq!(counts(), (1, 0, 0), "one read, no hash");
        writer.push_known(&ids[0], 4).unwrap();
        assert_eq!(counts(), (1, 0, 1), "one link");
        writer.push_chunk(&ids[1], b"bbbb").unwrap();
        assert_eq!(counts(), (1, 1, 1), "one hash");
        let blob = writer.finish().unwrap();
        assert_eq!(blob.len, 8);
    }

    #[test]
    fn local_len_does_not_find_a_lost_or_damaged_chunk() {
        let store = MemStore::default();
        let root = three_chunks(&store);
        let ids = store.chunks(&root).unwrap();
        store.lose_chunk(&root, 0);
        store.damage_chunk(&root, 1);
        let mut writer = store.begin(Arc::new(FixedChunker(4))).unwrap();
        assert_eq!(writer.local_len(&ids[0]), Ok(None));
        assert_eq!(writer.local_len(&ids[1]), Ok(None));
        assert_eq!(writer.local_len(&ids[2]), Ok(Some(4)));
        assert_eq!(store.chunk_reads(), 1, "only a found chunk counts");
    }

    #[test]
    fn push_known_after_a_new_epoch_is_unavailable() {
        let store = MemStore::default();
        let root = three_chunks(&store);
        let ids = store.chunks(&root).unwrap();
        let mut writer = store.begin(Arc::new(FixedChunker(4))).unwrap();
        assert_eq!(writer.local_len(&ids[0]), Ok(Some(4)));
        store.reopen();
        let linked = writer.push_known(&ids[0], 4);
        assert!(matches!(linked, Err(Error::Unavailable(_))), "{linked:?}");
        assert_eq!(store.links(), 0);
    }

    #[test]
    fn mem_pending_log_reads_what_was_appended() {
        let log = MemPendingLog::default();
        log.append(&key("a"), &Root([1; 33])).unwrap();
        log.append(&key("b"), &Root([2; 33])).unwrap();
        let expected = vec![(key("a"), Root([1; 33])), (key("b"), Root([2; 33]))];
        assert_eq!(log.read().unwrap(), expected);
    }

    #[test]
    fn mem_pending_log_gives_the_last_root_of_a_key() {
        let log = MemPendingLog::default();
        log.append(&key("a"), &Root([1; 33])).unwrap();
        log.append(&key("a"), &Root([3; 33])).unwrap();
        assert_eq!(log.read().unwrap(), vec![(key("a"), Root([3; 33]))]);
    }

    #[test]
    fn mem_pending_log_rewrite_keeps_only_the_snapshot() {
        let log = MemPendingLog::default();
        log.append(&key("a"), &Root([1; 33])).unwrap();
        log.append(&key("b"), &Root([2; 33])).unwrap();
        log.rewrite(&|| vec![(key("b"), Root([2; 33]))]).unwrap();
        assert_eq!(log.read().unwrap(), vec![(key("b"), Root([2; 33]))]);
    }

    #[test]
    fn mem_pending_log_a_failed_append_adds_nothing() {
        let log = MemPendingLog::default();
        log.fail_next_append();
        assert!(log.append(&key("a"), &Root([1; 33])).is_err());
        log.append(&key("b"), &Root([2; 33])).unwrap();
        assert_eq!(log.read().unwrap(), vec![(key("b"), Root([2; 33]))]);
    }
}
