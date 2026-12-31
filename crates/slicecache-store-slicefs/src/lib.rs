//! The [`ChunkStore`] on SliceFS.
//!
//! SliceFS checks the hash of each chunk, so a read never gives wrong bytes. Two kinds of
//! damage last longer than one put:
//!
//! - One changed byte in the data of a pack. The table of the pack is still good, so SliceFS
//!   takes a new put of the chunk as a duplicate of the damaged one, also after a reopen.
//!   Each entry with this chunk is a miss until the pack is gone. The repair belongs in
//!   SliceFS.
//! - A pack that somebody deletes while SliceFS has its file open. The data can be read until
//!   the store opens again, and until then a new put of it is a duplicate that is not stored.

mod chunker;
mod clock;
mod collect;
mod folder;

pub use chunker::FastCdcChunker;
pub use folder::{Header, StoreFolder, check_private, private_dir};

use bytes::Bytes;
use chunk_store::file::{FileReader, FileWriter, K_SFM, sfm_refs};
use chunk_store::{ChunkStore as SliceFs, ObjectId, Options, engine, hasher_by_name};
use clock::SliceClock;
use slicecache_api::{
    Blob, BlobReader, BlobWriter, ChunkId, ChunkStore, Chunker, Clock, Collection, Error, Result,
    Root, Volume,
};
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::Duration;

/// How many damaged roots a store remembers.
const MAX_DAMAGED: usize = 256;

/// A SliceFS store that opens itself again when SliceFS refuses to write.
///
/// SliceFS stops all writes after a lost lease (the laptop slept) and after a failed fsync.
/// Each opening has an epoch. Data of an earlier epoch that was not synced is lost, so
/// [`sync`](ChunkStore::sync) covers only the blobs of the epoch that it returns.
pub struct SliceStore {
    chunks_dir: PathBuf,
    options: Options,
    clock: Arc<dyn Clock>,
    current: RwLock<Arc<Handle>>,
    /// The handles that opened since the begin of the collection that runs. Each writer has a
    /// clone, so it knows when a collection runs.
    collecting: Arc<Mutex<Weak<collect::Handles>>>,
    damaged: Arc<Damaged>,
    /// Runs one time in the next sync, between the choice of the handle and the flush.
    #[cfg(test)]
    before_flush: tests::Hook,
    /// Runs one time in the next reopen, when the new handle has listed the packs and is not
    /// in place yet.
    #[cfg(test)]
    before_swap: tests::Hook,
}

/// One opening of the store. A writer and a reader keep the handle that they began with, so a
/// reopen never changes the store under them.
struct Handle {
    store: SliceFs,
    epoch: u64,
    /// Why the store must be opened again.
    stale: Mutex<Option<Error>>,
}

impl Handle {
    /// A call that writes. `SliceFs::is_failed` does not see a failed fsync, so each error
    /// makes the handle stale.
    fn write<T>(&self, call: impl FnOnce(&SliceFs) -> chunk_store::Result<T>) -> Result<T> {
        call(&self.store).map_err(|e| {
            let e = error(e);
            self.make_stale(&e);
            e
        })
    }

    /// A call that writes for a writer that linked chunks by id. A node put pins each link, and
    /// the pin of a chunk that a collection removed is `Missing`. That is no fault of this
    /// handle: the handle does not get stale, so the unsynced puts of its epoch stay. Each other
    /// error follows the rule of [`write`](Self::write).
    fn write_links<T>(&self, call: impl FnOnce(&SliceFs) -> chunk_store::Result<T>) -> Result<T> {
        call(&self.store).map_err(|e| match e {
            chunk_store::Error::Missing(_) => {
                Error::Unavailable("a chunk went away during the copy".into())
            }
            e => {
                let e = error(e);
                self.make_stale(&e);
                e
            }
        })
    }

    fn make_stale(&self, reason: &Error) {
        let mut stale = self.stale.lock().unwrap();
        stale.get_or_insert_with(|| reason.clone());
    }

    fn stale(&self) -> Option<Error> {
        self.stale.lock().unwrap().clone()
    }
}

/// The roots that were damaged since the start.
///
/// After a reopen SliceFS ignores a pack that was cut short, so a new put stores its data
/// again. A changed byte stays damaged also after a reopen. So each root makes the store open
/// again at most one time, and not on each build that asks for it.
#[derive(Default)]
struct Damaged(Mutex<HashSet<Root>>);

impl Damaged {
    /// The error of a read of `root` through `handle`.
    fn read_error(&self, handle: &Handle, root: Root, e: chunk_store::Error) -> Error {
        let e = error(e);
        // A stale handle is or will be replaced. Only a read through the new one tells if
        // the damage is still there.
        if matches!(e, Error::Damaged(_)) && handle.stale().is_none() {
            let mut roots = self.0.lock().unwrap();
            if roots.len() < MAX_DAMAGED && roots.insert(root) {
                handle.make_stale(&e);
            }
        }
        e
    }
}

impl SliceStore {
    /// Open the store of a folder. Keep the [`StoreFolder`] until this store is dropped,
    /// because it has the lock.
    pub fn open(folder: &StoreFolder, clock: Arc<dyn Clock>) -> Result<SliceStore> {
        let Header {
            hash, zstd_level, ..
        } = folder.header();
        let options = Options {
            zstd_level: *zstd_level,
            hasher: hasher_by_name(hash)
                .ok_or_else(|| Error::BadInput(format!("the hash {hash:?} is not known")))?,
            ..Options::default()
        };
        let chunks_dir = folder.chunks_dir();
        let started = clock.now();
        collect::clean_up_after_a_kill(&chunks_dir, &options, &clock)?;
        let cleaned = clock.now().saturating_sub(started);
        let first = Handle {
            store: open_slicefs(&chunks_dir, &options, &clock)?,
            epoch: 1,
            stale: Mutex::default(),
        };
        let all = clock.now().saturating_sub(started);
        tracing::debug!(
            "the chunk store opened in {all:?}: clean-up {cleaned:?}, open {:?}",
            all.saturating_sub(cleaned)
        );
        Ok(SliceStore {
            chunks_dir,
            options,
            clock,
            current: RwLock::new(Arc::new(first)),
            collecting: Arc::default(),
            damaged: Arc::default(),
            #[cfg(test)]
            before_flush: Mutex::default(),
            #[cfg(test)]
            before_swap: Mutex::default(),
        })
    }

    /// The handle in use, stale or not.
    fn current(&self) -> Arc<Handle> {
        self.current.read().unwrap().clone()
    }

    /// A handle that can write. It opens the store again when the current one is stale. When
    /// that fails the old handle stays, so reads go on, and the next call tries again.
    fn writable(&self) -> Result<Arc<Handle>> {
        // After a reopen this is the old handle. Its last drop flushes it, so it must live
        // longer than the lock below, or the flush holds up all reads.
        let handle = self.current();
        if handle.stale().is_none() {
            return Ok(handle);
        }
        // A new handle lists the packs only when it opens. The lock is held from before this
        // list until the handle is in place: see `sync`.
        let mut current = self.current.write().unwrap();
        let Some(reason) = current.stale() else {
            return Ok(current.clone()); // another call was faster
        };
        tracing::warn!("the store opens again: {reason}");
        self.reopen(&mut current)
    }

    /// Put a new handle in place. The old one stays when this fails.
    fn reopen(&self, current: &mut Arc<Handle>) -> Result<Arc<Handle>> {
        let store = open_slicefs(&self.chunks_dir, &self.options, &self.clock)?;
        #[cfg(test)]
        tests::run(&self.before_swap);
        let epoch = current.epoch + 1;
        tracing::info!("the store was opened again, epoch {epoch}");
        *current = Arc::new(Handle {
            store,
            epoch,
            stale: Mutex::default(),
        });
        if let Some(opened) = self.collecting.lock().unwrap().upgrade() {
            opened.lock().unwrap().push(current.clone());
        }
        Ok(current.clone())
    }
}

/// With less free space than this, the temporary data of SliceFS stays in memory. Its files need
/// about 1 % of the size of the store, and without them no collection can free space.
const TIGHT_BYTES: u64 = 1 << 30;

/// The index entries that stay in memory then: at most about 400 MB.
const TIGHT_INDEX_IN_RAM: usize = 4 << 20;

fn is_tight(dir: &Path) -> bool {
    collect::volume(dir).is_ok_and(|disk| disk.free < TIGHT_BYTES)
}

/// It gives a new SliceFS folder handle when an fsync of the old one failed.
fn dir_store(dir: &Path) -> chunk_store::Result<storage_engine::Store> {
    let mut store = engine::dir_store(dir)?;
    if is_tight(dir) {
        store.t.index_in_ram = TIGHT_INDEX_IN_RAM;
    }
    Ok(store)
}

fn open_slicefs(dir: &Path, options: &Options, clock: &Arc<dyn Clock>) -> Result<SliceFs> {
    let open = || {
        let mut store = dir_store(dir)?;
        // SliceFs keeps the clock that the store has now.
        store.clock = Arc::new(SliceClock(clock.clone()));
        let store = SliceFs::new(store, options.clone())?;
        store.wait_for_upload_slots()?;
        Ok(store)
    };
    open().map_err(error)
}

impl ChunkStore for SliceStore {
    fn begin(&self, chunker: Arc<dyn Chunker>) -> Result<Box<dyn BlobWriter>> {
        let (longest, limit) = (chunker.max_len(), self.options.profile.max() as usize);
        if longest > limit {
            return Err(Error::BadInput(format!(
                "a chunk can have {longest} bytes, but the store takes at most {limit}"
            )));
        }
        Ok(Box::new(Writer {
            handle: self.writable()?,
            chunker,
            uncut: Vec::new(),
            file: FileWriter::new(),
            linked: false,
            collecting: self.collecting.clone(),
        }))
    }

    /// The flush runs without the lock, so the store can open again meanwhile. The new handle
    /// may have listed the packs before the flush gave the new pack its name. Then a read
    /// through it is `Missing`, and the engine would remove the entry of a put that was
    /// acknowledged. So the flush counts only when its handle is still in use after it.
    ///
    /// A reopen that starts after this check is safe: the new pack has its name, so the new
    /// handle lists it. A reopen that had listed the packs before holds the lock until its
    /// handle is in place, so the check waits for it and sees the new handle.
    fn sync(&self) -> Result<u64> {
        let handle = self.writable()?;
        #[cfg(test)]
        tests::run(&self.before_flush);
        handle.write(SliceFs::sync)?;
        if self.current().epoch != handle.epoch {
            return Err(Error::Unavailable(
                "the store was opened again during the sync".into(),
            ));
        }
        Ok(handle.epoch)
    }

    /// The epoch of the current handle, also when it is stale: a stale handle opens again at
    /// its next write, so its blobs get no later sync either way.
    fn epoch(&self) -> u64 {
        self.current().epoch
    }

    fn open(&self, root: &Root) -> Result<Box<dyn BlobReader>> {
        let handle = self.current();
        let file = FileReader::open(&handle.store, ObjectId(root.0))
            .map_err(|e| self.damaged.read_error(&handle, *root, e))?;
        Ok(Box::new(Reader {
            handle,
            damaged: self.damaged.clone(),
            root: *root,
            file,
        }))
    }

    fn chunks(&self, root: &Root) -> Result<Vec<ChunkId>> {
        let handle = self.current();
        let fault = |e| self.damaged.read_error(&handle, *root, e);
        let mut chunks = Vec::new();
        // The nodes of the manifest that are still to read, the next one last.
        let mut nodes = vec![ObjectId(root.0)];
        while let Some(node) = nodes.pop() {
            let node = handle.store.read(&node).map_err(fault)?;
            let links = sfm_refs(&node).map_err(|e| Error::Damaged(e.to_string()))?;
            for (id, kind) in links.iter().rev() {
                if *kind == K_SFM {
                    nodes.push(*id);
                }
            }
            let leaves = links.iter().filter(|(_, kind)| *kind != K_SFM);
            chunks.extend(leaves.map(|(id, _)| ChunkId(id.0)));
        }
        Ok(chunks)
    }

    fn read_chunk(&self, id: &ChunkId) -> Result<Bytes> {
        let handle = self.current();
        let bytes = handle.store.read(&ObjectId(id.0)).map_err(error)?;
        Ok(bytes.into())
    }

    fn disk_bytes(&self) -> Result<u64> {
        allocated(&self.chunks_dir).map_err(|e| {
            let dir = self.chunks_dir.display();
            Error::Unavailable(format!("read the size of {dir}: {e}"))
        })
    }

    fn volume(&self) -> Result<Volume> {
        collect::volume(&self.chunks_dir)
    }

    /// The new epoch has a writer of its own, which never commits. So SliceFS keeps all that it
    /// stores, and all old data that its puts find, for as long as it is open.
    fn begin_collect(&self) -> Result<Box<dyn Collection>> {
        // As in `writable`: the last drop of the old handle must come after the lock.
        let old = self.current();
        let opened = Arc::default();
        {
            let mut current = self.current.write().unwrap();
            *self.collecting.lock().unwrap() = Arc::downgrade(&opened);
            self.reopen(&mut current)?;
        }
        Ok(Box::new(collect::SliceCollection {
            chunks_dir: self.chunks_dir.clone(),
            options: self.options.clone(),
            clock: self.clock.clone(),
            old: Arc::downgrade(&old),
            opened,
        }))
    }

    fn maintain_every(&self) -> Option<Duration> {
        Some(self.current().store.tuning().renew_every())
    }

    /// Renew the lease, and open the store again when that is not possible.
    fn maintain(&self) -> Result<()> {
        if self.writable()?.write(SliceFs::renew).is_err() {
            self.writable()?;
        }
        Ok(())
    }
}

/// The disk space of all files below `dir`. SliceFS renames and deletes files meanwhile, so one
/// that is gone does not count, and one that is there under two names counts one time.
fn allocated(dir: &Path) -> std::io::Result<u64> {
    let mut files = HashMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(below) = dirs.pop() {
        let entries = match std::fs::read_dir(&below) {
            Err(e) if e.kind() == ErrorKind::NotFound && below != dir => continue,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                dirs.push(entry.path());
                continue;
            }
            match entry.metadata() {
                Ok(meta) => _ = files.insert(meta.ino(), meta.blocks() * 512),
                Err(e) if e.kind() == ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
        }
    }
    Ok(files.values().sum())
}

struct Writer {
    handle: Arc<Handle>,
    chunker: Arc<dyn Chunker>,
    /// Bytes that are in no chunk yet.
    uncut: Vec<u8>,
    /// The manifest of the chunks so far.
    file: FileWriter,
    /// True after the first chunk that was linked by id.
    linked: bool,
    /// See [`SliceStore::collecting`].
    collecting: Arc<Mutex<Weak<collect::Handles>>>,
}

/// A write of the manifest of a writer through its handle: see [`Handle::write_links`].
fn write<T>(
    handle: &Handle,
    linked: bool,
    call: impl FnOnce(&SliceFs) -> chunk_store::Result<T>,
) -> Result<T> {
    match linked {
        true => handle.write_links(call),
        false => handle.write(call),
    }
}

impl Writer {
    /// Store each chunk that later bytes cannot change, or all bytes when the data ends
    /// here.
    fn cut(&mut self, at_end: bool) -> Result<()> {
        let max = self.chunker.max_len();
        let mut start = 0;
        while start < self.uncut.len() && (at_end || self.uncut.len() - start >= max) {
            let end = self.uncut.len().min(start + max);
            let len = self.chunker.first_len(&self.uncut[start..end]);
            let chunk = &self.uncut[start..start + len];
            let file = &mut self.file;
            write(&self.handle, self.linked, |store| {
                let id = store.put(chunk)?;
                file.push_chunk(store, id, len as u64)
            })?;
            start += len;
        }
        self.uncut.drain(..start);
        Ok(())
    }
}

impl BlobWriter for Writer {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        self.uncut.extend_from_slice(data);
        self.cut(false)
    }

    fn push_chunk(&mut self, id: &ChunkId, bytes: &[u8]) -> Result<()> {
        // Before SliceFS sees it: an error there makes the store open again.
        let limit = self.handle.store.profile().max() as usize;
        if bytes.is_empty() || bytes.len() > limit {
            let len = bytes.len();
            return Err(Error::Damaged(format!(
                "a chunk of {len} bytes, not 1 to {limit}"
            )));
        }
        if self.handle.store.hasher().id(bytes).0 != id.0 {
            return Err(Error::Damaged("a chunk with another hash".into()));
        }
        self.cut(true)?;
        let file = &mut self.file;
        write(&self.handle, self.linked, |store| {
            let id = store.put(bytes)?;
            file.push_chunk(store, id, bytes.len() as u64)
        })
    }

    /// One read through the handle of this writer: SliceFS checks the hash of what it reads.
    /// Each error means "fetch it". The read does not go through [`Handle::write`], so a
    /// failed read makes no handle stale.
    fn local_len(&mut self, id: &ChunkId) -> Result<Option<u64>> {
        let read = self.handle.store.read(&ObjectId(id.0));
        Ok(read.ok().map(|bytes| bytes.len() as u64))
    }

    /// A link with `FileWriter::push_chunk`: no hash and no put. The node put that holds the
    /// link pins the chunk, so a collection keeps it from then on.
    ///
    /// While a collection runs, a pin can come too late: after a round chose the pack of the
    /// chunk, the pin is `Missing`. So then the chunk is read and put again, as a write does,
    /// and the put stores a new copy when the old pack is to go.
    ///
    /// The check of the collection and `begin_collect` do not share a lock, so a collection can
    /// begin just after the check said "none". That is safe: `begin_collect` puts a new handle
    /// in place, so the blob of this writer has an old epoch and its commit refuses it. And a
    /// pin that comes after a round chose the pack is `Missing`, so the copy is a miss. In no
    /// case is a blob made that reads other bytes.
    fn push_known(&mut self, id: &ChunkId, len: u64) -> Result<()> {
        self.cut(true)?;
        self.linked = true;
        let id = ObjectId(id.0);
        // The lock only for the clone: the last drop of the handles can flush them.
        let collecting = self.collecting.lock().unwrap().clone();
        let collecting = collecting.upgrade().is_some();
        let file = &mut self.file;
        if !collecting {
            return write(&self.handle, true, |store| file.push_chunk(store, id, len));
        }
        let gone = || Error::Unavailable("a chunk went away during the copy".into());
        // Not through `Handle::write`: a failed read makes no handle stale.
        let bytes = self.handle.store.read(&id).map_err(|_| gone())?;
        if bytes.len() as u64 != len {
            return Err(gone());
        }
        write(&self.handle, true, |store| {
            let id = store.put(&bytes)?;
            file.push_chunk(store, id, len)
        })
    }

    fn finish(mut self: Box<Self>) -> Result<Blob> {
        self.cut(true)?;
        let len = self.file.len();
        let Writer {
            handle,
            file,
            linked,
            ..
        } = *self;
        let root = write(&handle, linked, |store| file.finish(store))?;
        Ok(Blob {
            root: Root(root.0),
            len,
            epoch: handle.epoch,
        })
    }
}

struct Reader {
    handle: Arc<Handle>,
    damaged: Arc<Damaged>,
    root: Root,
    file: FileReader,
}

impl BlobReader for Reader {
    fn len(&self) -> u64 {
        self.file.len()
    }

    fn read_at(&mut self, offset: u64, max: usize) -> Result<Bytes> {
        let read = self.file.read(&self.handle.store, offset, max);
        let bytes = read.map_err(|e| self.damaged.read_error(&self.handle, self.root, e))?;
        Ok(bytes.into())
    }
}

fn error(e: chunk_store::Error) -> Error {
    use chunk_store::Error as E;
    match e {
        E::Missing(_) => Error::Missing,
        E::Corrupt(_) | E::UnknownHash(_) => Error::Damaged(e.to_string()),
        E::Io(_) | E::TooLarge(_) => Error::Unavailable(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slicecache_api::{EntryKey, Namespace};
    use slicecache_core::{Durability, GroupCommit, MemIndex, MemPendingLog, VirtualClock};
    use std::sync::mpsc;
    use tempfile::TempDir;

    /// A call that a test puts at one place in the code. It runs one time.
    pub(crate) type Hook = Mutex<Option<Box<dyn FnOnce() + Send>>>;

    pub(crate) fn run(hook: &Hook) {
        let call = hook.lock().unwrap().take();
        if let Some(call) = call {
            call();
        }
    }

    fn set(hook: &Hook, call: impl FnOnce() + Send + 'static) {
        *hook.lock().unwrap() = Some(Box::new(call));
    }

    struct Setup {
        store: Arc<SliceStore>,
        clock: Arc<VirtualClock>,
        // In this order: the lock goes before the folder.
        _folder: StoreFolder,
        _dir: TempDir,
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let folder = StoreFolder::open(&dir.path().join("store")).unwrap();
        let clock = VirtualClock::new();
        Setup {
            store: Arc::new(SliceStore::open(&folder, clock.clone()).unwrap()),
            clock,
            _folder: folder,
            _dir: dir,
        }
    }

    /// 3 MiB that zstd cannot make smaller.
    fn data() -> Vec<u8> {
        let mut x = 1u64;
        let words = std::iter::repeat_with(|| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x.to_le_bytes()
        });
        words.take(3 << 17).flatten().collect()
    }

    fn put(store: &SliceStore, bytes: &[u8]) -> Blob {
        let mut writer = store.begin(Arc::new(FastCdcChunker::default())).unwrap();
        writer.write(bytes).unwrap();
        writer.finish().unwrap()
    }

    /// Open the store again now, as after a damaged read.
    fn reopen(store: &SliceStore) {
        let epoch = store.current().epoch;
        store.current().make_stale(&Error::Damaged("a test".into()));
        drop(store.begin(Arc::new(FastCdcChunker::default())).unwrap());
        assert_eq!(store.current().epoch, epoch + 1);
    }

    /// Each epoch has a lease of its own, and no list of live roots has these puts.
    #[test]
    fn puts_stay_when_the_store_opens_again_two_times_during_a_collection() {
        let s = setup();
        let collection = s.store.begin_collect().unwrap();
        reopen(&s.store);
        let blob = put(&s.store, &data());
        s.store.sync().unwrap();
        reopen(&s.store);
        let run = std::thread::spawn(move || collection.run(&[], u64::MAX, &Arc::default()));
        while !run.is_finished() {
            s.clock.advance(Duration::from_millis(100));
            std::thread::yield_now();
        }
        assert_eq!(run.join().unwrap(), Ok(vec![]));
        assert!(s.store.open(&blob.root).is_ok());
    }

    /// A linked chunk is not put again: only the nodes of the manifest are.
    #[test]
    fn a_known_chunk_is_linked_not_put() {
        let s = setup();
        let bytes = &data()[..200 << 10];
        let blob = put(&s.store, bytes);
        s.store.sync().unwrap();
        let ids = s.store.chunks(&blob.root).unwrap();
        let put_bytes = || s.store.current().store.put_counts().bytes;

        let before = put_bytes();
        let mut writer = s.store.begin(Arc::new(FastCdcChunker::default())).unwrap();
        let mut smallest = u64::MAX;
        for id in &ids {
            let len = writer.local_len(id).unwrap().expect("the chunk is here");
            smallest = smallest.min(len);
            writer.push_known(id, len).unwrap();
        }
        let linked = writer.finish().unwrap();
        assert_eq!((linked.root, linked.len), (blob.root, blob.len));
        let grown = put_bytes() - before;
        assert!(
            grown < smallest,
            "{grown} bytes put, a chunk has {smallest}"
        );

        let before = put_bytes();
        put(&s.store, bytes);
        let grown = put_bytes() - before;
        assert!(grown >= bytes.len() as u64, "a write puts each chunk");
    }

    #[test]
    fn slicefs_reads_the_injected_clock() {
        let s = setup();
        s.clock.advance(Duration::from_secs(3600));
        let now = s.store.current().store.clock().now();
        assert_eq!(now, Duration::from_secs(3600));
    }

    #[tokio::test]
    async fn a_reopen_during_a_flush_fails_the_put() {
        let s = setup();
        let index = Arc::new(MemIndex::default());
        let (store, clock) = (s.store.clone(), s.clock.clone());
        let immediate = Durability::Immediate;
        let commit = GroupCommit::start(
            store.clone(),
            index.clone(),
            clock,
            Duration::ZERO,
            immediate,
            Arc::new(MemPendingLog::default()),
        );
        let key = EntryKey::new(Namespace::parse("test").unwrap(), b"key".into()).unwrap();

        let lost = put(&store, &data());
        let (reopened, reopens) = mpsc::channel();
        let in_flush = store.clone();
        set(&store.before_flush, move || {
            reopen(&in_flush); // it lists the packs before the flush makes the new one
            reopened.send(()).unwrap();
        });
        let answer = commit.submit(key.clone(), lost).await;
        reopens.try_recv().expect("the store was opened again");
        assert!(matches!(answer, Err(Error::Unavailable(_))), "{answer:?}");
        assert_eq!(index.len(), 0);
        assert_eq!(store.open(&lost.root).err(), Some(Error::Missing));

        let again = put(&store, &data());
        assert_eq!(again.root, lost.root);
        commit.submit(key, again).await.unwrap();
        assert!(store.open(&again.root).is_ok());
    }

    #[test]
    fn a_reopen_after_the_flush_finds_the_new_pack() {
        let s = setup();
        let blob = put(&s.store, &data());
        assert_eq!(s.store.sync(), Ok(1));
        reopen(&s.store);
        let mut reader = s.store.open(&blob.root).unwrap();
        assert!(reader.read_at(0, 4 << 20).unwrap() == data());
    }

    /// A sync that ends between the list and the swap must not see the old handle, because
    /// the new one does not know its pack.
    #[test]
    fn the_lock_is_held_from_the_pack_list_to_the_swap() {
        let s = setup();
        let (looked, look) = mpsc::channel();
        let store = s.store.clone();
        set(&s.store.before_swap, move || {
            looked.send(store.current.try_read().is_err()).unwrap();
        });
        reopen(&s.store);
        assert!(look.try_recv().unwrap(), "a sync can pass its check here");
    }
}
