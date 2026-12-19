//! The [`ChunkStore`] on SliceFS.

mod chunker;
mod folder;

pub use chunker::FastCdcChunker;
pub use folder::{Header, StoreFolder, check_private, private_dir};

use bytes::Bytes;
use chunk_store::file::{FileReader, FileWriter};
use chunk_store::{ObjectId, Options, engine, hasher_by_name};
use slicecache_api::{Blob, BlobReader, BlobWriter, ChunkStore, Chunker, Error, Result, Root};
use std::sync::Arc;

/// The store is opened one time.
const EPOCH: u64 = 1;

pub struct SliceStore(Arc<chunk_store::ChunkStore>);

impl SliceStore {
    pub fn open(folder: &StoreFolder) -> Result<SliceStore> {
        let Header {
            hash, zstd_level, ..
        } = folder.header();
        let options = Options {
            zstd_level: *zstd_level,
            hasher: hasher_by_name(hash)
                .ok_or_else(|| Error::BadInput(format!("the hash {hash:?} is not known")))?,
            ..Options::default()
        };
        let store = engine::dir_store(&folder.chunks_dir())
            .and_then(|s| chunk_store::ChunkStore::new(s, options))
            .map_err(error)?;
        store.wait_for_upload_slots().map_err(error)?;
        Ok(SliceStore(Arc::new(store)))
    }
}

impl ChunkStore for SliceStore {
    fn begin(&self, chunker: Arc<dyn Chunker>) -> Result<Box<dyn BlobWriter>> {
        let (longest, limit) = (chunker.max_len(), self.0.profile().max() as usize);
        if longest > limit {
            return Err(Error::BadInput(format!(
                "a chunk can have {longest} bytes, but the store takes at most {limit}"
            )));
        }
        Ok(Box::new(Writer {
            store: self.0.clone(),
            chunker,
            uncut: Vec::new(),
            file: FileWriter::new(),
        }))
    }

    fn sync(&self) -> Result<u64> {
        self.0.sync().map_err(error)?;
        Ok(EPOCH)
    }

    fn open(&self, root: &Root) -> Result<Box<dyn BlobReader>> {
        let store = self.0.clone();
        let file = FileReader::open(&store, ObjectId(root.0)).map_err(error)?;
        Ok(Box::new(Reader { store, file }))
    }
}

struct Writer {
    store: Arc<chunk_store::ChunkStore>,
    chunker: Arc<dyn Chunker>,
    /// Bytes that are in no chunk yet.
    uncut: Vec<u8>,
    /// The manifest of the chunks so far.
    file: FileWriter,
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
            let id = self.store.put(chunk).map_err(error)?;
            self.file
                .push_chunk(&self.store, id, len as u64)
                .map_err(error)?;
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

    fn finish(mut self: Box<Self>) -> Result<Blob> {
        self.cut(true)?;
        let len = self.file.len();
        let root = self.file.finish(&self.store).map_err(error)?;
        Ok(Blob {
            root: Root(root.0),
            len,
            epoch: EPOCH,
        })
    }
}

struct Reader {
    store: Arc<chunk_store::ChunkStore>,
    file: FileReader,
}

impl BlobReader for Reader {
    fn len(&self) -> u64 {
        self.file.len()
    }

    fn read_at(&mut self, offset: u64, max: usize) -> Result<Bytes> {
        let bytes = self.file.read(&self.store, offset, max).map_err(error)?;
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
