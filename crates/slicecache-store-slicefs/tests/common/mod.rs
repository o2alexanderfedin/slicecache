//! What the tests of this crate share.

#![allow(dead_code)] // each test target uses a part of this file

use slicecache_api::{Blob, ChunkStore, Chunker, Result, Root};
use slicecache_core::VirtualClock;
use slicecache_store_slicefs::{FastCdcChunker, SliceStore, StoreFolder};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

/// A folder for a store, below a temp folder.
pub struct Sandbox(TempDir);

impl Sandbox {
    pub fn new() -> Self {
        Sandbox(tempfile::tempdir().unwrap())
    }

    pub fn store(&self) -> PathBuf {
        self.0.path().join("store")
    }
}

/// An open store. Drop it to open the folder again.
pub struct Opened {
    pub store: Arc<SliceStore>,
    pub clock: Arc<VirtualClock>,
    _folder: StoreFolder,
}

pub fn open(sandbox: &Sandbox) -> Opened {
    let folder = StoreFolder::open(&sandbox.store()).unwrap();
    let clock = VirtualClock::new();
    Opened {
        store: Arc::new(SliceStore::open(&folder, clock.clone()).unwrap()),
        clock,
        _folder: folder,
    }
}

pub fn xorshift(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(len);
    out
}

/// Write `bytes` in pieces of uneven size.
pub fn write(store: &dyn ChunkStore, chunker: Arc<dyn Chunker>, bytes: &[u8]) -> Result<Blob> {
    let mut writer = store.begin(chunker)?;
    let mut rest = bytes;
    for size in [1, 70_000, 4096, 300_001].into_iter().cycle() {
        let (piece, later) = rest.split_at(size.min(rest.len()));
        writer.write(piece)?;
        rest = later;
        if rest.is_empty() {
            break;
        }
    }
    writer.finish()
}

pub fn put(store: &dyn ChunkStore, bytes: &[u8]) -> Result<Blob> {
    write(store, Arc::new(FastCdcChunker::default()), bytes)
}

pub fn read(store: &dyn ChunkStore, root: &Root) -> Result<Vec<u8>> {
    let mut reader = store.open(root)?;
    let mut out = Vec::new();
    while (out.len() as u64) < reader.len() {
        let piece = reader.read_at(out.len() as u64, 1 << 20)?;
        assert!(!piece.is_empty(), "a read before the end gives bytes");
        out.extend_from_slice(&piece);
    }
    Ok(out)
}

/// All files below `dir`.
pub fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.push(path);
        }
    }
    out
}

/// Change the byte at offset 1000 of the largest pack. It is in the data of the pack.
pub fn change_a_byte(store: &Path) {
    use std::os::unix::fs::FileExt;
    let size = |path: &PathBuf| std::fs::metadata(path).unwrap().len();
    let pack = files(&store.join("chunks/pack"))
        .into_iter()
        .max_by_key(size);
    let file = std::fs::File::options()
        .read(true)
        .write(true)
        .open(pack.unwrap())
        .unwrap();
    let mut byte = [0];
    file.read_exact_at(&mut byte, 1000).unwrap();
    file.write_all_at(&[byte[0] ^ 1], 1000).unwrap();
}
