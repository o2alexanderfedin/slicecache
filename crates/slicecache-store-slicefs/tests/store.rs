//! Blobs in a SliceFS store on disk.

mod common;

use chunk_store::file::FileWriter;
use chunk_store::{ChunkStore as SliceFs, Options};
use common::{Sandbox, files, open, put, read, write, xorshift};
use slicecache_api::{ChunkStore, Error, Root};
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

/// The pack files of the store. None before the first pack is written.
fn pack_files(sandbox: &Sandbox) -> Vec<std::path::PathBuf> {
    let dir = sandbox.store().join("chunks/pack");
    if dir.exists() {
        files(&dir)
    } else {
        Vec::new()
    }
}

/// What a read of `root` gives. Any other bytes fail the test.
fn read_or_error(store: &dyn ChunkStore, root: &Root, bytes: &[u8]) -> Option<Error> {
    match read(store, root) {
        Ok(read) if read == bytes => None,
        Ok(read) => panic!(
            "other bytes: {} bytes, not the {} stored",
            read.len(),
            bytes.len()
        ),
        Err(error) => Some(error),
    }
}

#[test]
fn a_blob_reads_before_the_sync() {
    let sandbox = Sandbox::new();
    let bytes = xorshift(11, 1 << 20);
    let opened = open(&sandbox);
    let root = put(&*opened.store, &bytes).unwrap().root;
    // 1 MiB is far below the size of a full pack, so no pack is on the disk yet.
    assert_eq!(pack_files(&sandbox), Vec::<std::path::PathBuf>::new());
    assert_eq!(read_or_error(&*opened.store, &root, &bytes), None);
}

#[test]
fn an_unsynced_put_is_gone_after_the_store_opens_again() {
    let sandbox = Sandbox::new();
    let (a, b) = (xorshift(21, 1 << 20), xorshift(22, 1 << 20));
    let opened = open(&sandbox);
    let a_root = put(&*opened.store, &a).unwrap().root;
    opened.store.sync().unwrap();
    // After the sync, so B is only in the open pack.
    let b_root = put(&*opened.store, &b).unwrap().root;
    assert_eq!(read_or_error(&*opened.store, &b_root, &b), None);
    drop(opened);

    let opened = open(&sandbox);
    assert_eq!(read_or_error(&*opened.store, &a_root, &a), None);
    let b_read = read_or_error(&*opened.store, &b_root, &b);
    eprintln!("the unsynced blob after the store opens again: {b_read:?}");
    assert_eq!(b_read, Some(Error::Missing));
}

/// Put and sync 1 MiB, close the store, change each pack file, and open the store again.
/// Returns the error of the read; other bytes fail the test.
fn read_after_each_pack_changes(seed: u64, change: impl Fn(&std::fs::File, u64)) -> Error {
    let sandbox = Sandbox::new();
    let bytes = xorshift(seed, 1 << 20);
    let opened = open(&sandbox);
    let root = put(&*opened.store, &bytes).unwrap().root;
    opened.store.sync().unwrap();
    drop(opened);
    let packs = pack_files(&sandbox);
    assert!(!packs.is_empty(), "the sync writes a pack");
    for pack in packs {
        let file = std::fs::File::options()
            .read(true)
            .write(true)
            .open(pack)
            .unwrap();
        change(&file, file.metadata().unwrap().len());
    }
    let opened = open(&sandbox);
    let error = read_or_error(&*opened.store, &root, &bytes);
    error.expect("a changed pack must not give the blob")
}

#[test]
fn a_pack_cut_short_is_a_miss_and_never_other_bytes() {
    let error = read_after_each_pack_changes(31, |file, len| file.set_len(len - 100).unwrap());
    eprintln!("a read after the packs were cut short: {error:?}");
    assert!(
        matches!(error, Error::Missing | Error::Damaged(_)),
        "{error:?}"
    );
}

#[test]
fn a_changed_byte_in_the_pack_table_is_a_miss() {
    use std::os::unix::fs::FileExt;
    let error = read_after_each_pack_changes(32, |file, len| {
        // The pack ends with its table and a tail of 56 bytes. This is the last byte of the
        // table (the kind of its last object).
        let at = len - 57;
        let mut byte = [0];
        file.read_exact_at(&mut byte, at).unwrap();
        file.write_all_at(&[byte[0] ^ 1], at).unwrap();
    });
    eprintln!("a read after a byte of each pack table changed: {error:?}");
    assert!(
        matches!(error, Error::Missing | Error::Damaged(_)),
        "{error:?}"
    );
}

#[test]
fn a_damaged_chunk_is_not_found_by_local_len() {
    let sandbox = Sandbox::new();
    let bytes = xorshift(41, 3000); // one chunk
    let opened = open(&sandbox);
    let root = put(&*opened.store, &bytes).unwrap().root;
    opened.store.sync().unwrap();
    let ids = opened.store.chunks(&root).unwrap();
    assert_eq!(ids.len(), 1);
    drop(opened);
    common::change_a_byte(&sandbox.store());

    let opened = open(&sandbox);
    let chunker = Arc::new(FastCdcChunker::default());
    let mut writer = opened.store.begin(chunker).unwrap();
    assert_eq!(writer.local_len(&ids[0]), Ok(None));
}

/// The two rules of a copy that goes on with another peer (plan 14-08): a writer that refused a
/// wrong chunk takes the right one and makes a whole blob; and a chunk that a dropped writer
/// took is in the store, so the writer of the next copy finds it with `local_len`.
#[test]
fn a_writer_goes_on_after_a_wrong_chunk_and_a_dropped_one_leaves_its_chunks() {
    let there = Sandbox::new();
    let bytes = xorshift(43, 100_000);
    let from = open(&there);
    let root = put(&*from.store, &bytes).unwrap().root;
    let ids = from.store.chunks(&root).unwrap();
    assert!(ids.len() > 2, "{} chunks", ids.len());
    let chunks: Vec<_> = ids
        .iter()
        .map(|id| from.store.read_chunk(id).unwrap())
        .collect();
    let chunker = || Arc::new(FastCdcChunker::default());

    let here = Sandbox::new();
    let to = open(&here);
    let mut writer = to.store.begin(chunker()).unwrap();
    let mut wrong = chunks[0].to_vec();
    wrong[0] ^= 1;
    let refused = writer.push_chunk(&ids[0], &wrong);
    assert!(matches!(refused, Err(Error::Damaged(_))), "{refused:?}");
    for (id, chunk) in ids.iter().zip(&chunks) {
        writer.push_chunk(id, chunk).unwrap();
    }
    let blob = writer.finish().unwrap();
    assert!(read(&*to.store, &blob.root).unwrap() == bytes);

    let here = Sandbox::new();
    let to = open(&here);
    let mut dropped = to.store.begin(chunker()).unwrap();
    dropped.push_chunk(&ids[0], &chunks[0]).unwrap();
    drop(dropped);
    let mut next = to.store.begin(chunker()).unwrap();
    assert_eq!(next.local_len(&ids[0]), Ok(Some(chunks[0].len() as u64)));
    assert_eq!(next.local_len(&ids[1]), Ok(None));
}
