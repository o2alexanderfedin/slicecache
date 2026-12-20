//! Blobs in a SliceFS store on disk.

mod common;

use chunk_store::file::FileWriter;
use chunk_store::{ChunkStore as SliceFs, Options};
use common::{Sandbox, files, open, put, read, write, xorshift};
use slicecache_api::{ChunkStore, Error};
use slicecache_core::contract::{check_chunk_store, check_exchange};
use slicecache_store_slicefs::{FastCdcChunker, StoreFolder};
use std::path::Path;
use std::sync::Arc;

#[test]
fn the_zstd_level_comes_from_the_header() {
    let text: String = (0..60_000u64).map(|i| format!("{} ", i * i)).collect();
    let pack_bytes = |chunks: &Path| -> u64 {
        let packs = files(&chunks.join("pack")).into_iter();
        packs.map(|p| std::fs::metadata(p).unwrap().len()).sum()
    };
    // What SliceFS makes of the text at this level.
    let slicefs = |zstd_level: i32| {
        let sandbox = Sandbox::new();
        let options = Options {
            zstd_level,
            ..Options::default()
        };
        let store = SliceFs::open(&sandbox.store(), options).unwrap();
        let mut file = FileWriter::new();
        file.write(&store, text.as_bytes()).unwrap();
        file.finish(&store).unwrap();
        store.sync().unwrap();
        pack_bytes(&sandbox.store())
    };
    assert_ne!(slicefs(1), slicefs(3), "the text must show the level");

    for level in [1, 3] {
        let sandbox = Sandbox::new();
        drop(StoreFolder::open(&sandbox.store()).unwrap());
        let header = format!(r#"{{"format":1,"hash":"blake3-256","zstd_level":{level}}}"#);
        std::fs::write(sandbox.store().join("store.json"), header).unwrap();
        let opened = open(&sandbox);
        put(&*opened.store, text.as_bytes()).unwrap();
        opened.store.sync().unwrap();
        assert_eq!(pack_bytes(&sandbox.store().join("chunks")), slicefs(level));
    }
}

#[test]
fn entries_cut_with_different_sizes_live_in_one_store() {
    let sandbox = Sandbox::new();
    let bytes = xorshift(1, 1 << 20);
    let opened = open(&sandbox);
    let roots = [(2, 4, 16), (4, 8, 32)].map(|(min, avg, max)| {
        let chunker = FastCdcChunker::new(min, avg, max).unwrap();
        write(&*opened.store, Arc::new(chunker), &bytes)
            .unwrap()
            .root
    });
    opened.store.sync().unwrap();
    assert_ne!(roots[0], roots[1]);
    drop(opened);
    let opened = open(&sandbox);
    for root in roots {
        assert!(read(&*opened.store, &root).unwrap() == bytes);
    }
}

#[test]
fn a_chunker_over_the_store_maximum_is_refused() {
    let sandbox = Sandbox::new();
    let opened = open(&sandbox);
    let begin = |min, avg, max| {
        let chunker = FastCdcChunker::new(min, avg, max).unwrap();
        opened.store.begin(Arc::new(chunker)).map(drop)
    };
    assert!(matches!(begin(8, 16, 64), Err(Error::BadInput(_))));
    assert_eq!(begin(8, 16, 32), Ok(()));
}

#[test]
fn sizes_that_fastcdc_cannot_cut_are_refused() {
    for (min, avg, max) in [(8, 4, 32), (4, 9, 32), (0, 8, 32), (u32::MAX, 8, 32)] {
        let refused = FastCdcChunker::new(min, avg, max).err();
        assert!(matches!(refused, Some(Error::BadInput(_))));
    }
}

#[test]
fn our_cut_gives_the_same_root_as_the_slicefs_writer() {
    let (ours, theirs) = (Sandbox::new(), Sandbox::new());
    let opened = open(&ours);
    let slicefs = SliceFs::open(&theirs.store(), Options::default()).unwrap();
    for len in [0, 1, 5000, 32768, 3_000_000] {
        let bytes = xorshift(len as u64, len);
        let blob = put(&*opened.store, &bytes).unwrap();
        let mut file = FileWriter::new();
        file.write(&slicefs, &bytes).unwrap();
        assert_eq!(blob.root.0, file.finish(&slicefs).unwrap().0, "{len} bytes");
        assert_eq!(blob.len, len as u64);
    }
}

#[test]
fn the_slicefs_store_follows_the_contract() {
    let sandbox = Sandbox::new();
    let opened = open(&sandbox);
    check_chunk_store(&*opened.store, Arc::new(FastCdcChunker::default()));
}

#[test]
fn a_slicefs_store_takes_chunks_of_another_store() {
    let (one, two) = (Sandbox::new(), Sandbox::new());
    let (from, to) = (open(&one), open(&two));
    check_exchange(
        &*from.store,
        &*to.store,
        Arc::new(FastCdcChunker::default()),
    );
}

#[test]
fn a_pack_that_is_cut_short_is_healed_by_the_next_put() {
    let sandbox = Sandbox::new();
    let bytes = xorshift(1, 3 << 20);
    let opened = open(&sandbox);
    let store = &*opened.store;
    let root = put(store, &bytes).unwrap().root;
    store.sync().unwrap();
    for pack in files(&sandbox.store().join("chunks/pack")) {
        let file = std::fs::File::options().write(true).open(pack).unwrap();
        file.set_len(file.metadata().unwrap().len() / 2).unwrap();
    }
    assert!(matches!(read(store, &root), Err(Error::Damaged(_))));
    put(store, &bytes).unwrap();
    store.sync().unwrap();
    assert!(read(store, &root).unwrap() == bytes);
}
