//! The rules of two traits as checks. The in-memory part and the real part run the same
//! check, so a test on the in-memory part says something about the real one.
//!
//! Each function panics when a rule is broken.

use bytes::Bytes;
use slicecache_api::{
    ActionCache, Blob, BlobReader, ChunkStore, Chunker, Entry, EntryKey, Error, Namespace, Root,
};
use std::sync::{Arc, Mutex};

/// Check a new store with blobs that `chunker` cuts.
pub fn check_chunk_store(store: &dyn ChunkStore, chunker: Arc<dyn Chunker>) {
    let max = chunker.max_len();
    let len = 10 * max + 1;
    let bytes = noise(len);
    let cuts = Arc::new(Cuts {
        chunker: chunker.clone(),
        seen: Mutex::default(),
    });
    let blob = put(store, cuts.clone(), &bytes);
    assert_eq!(blob.len, len as u64, "the length of the blob");
    let mut rest = len;
    for (window, chunk) in cuts.seen.lock().unwrap().drain(..) {
        assert_eq!(window, rest.min(max), "a window is full until the end");
        assert!((1..=max).contains(&chunk), "a chunk of {chunk} bytes");
        rest -= chunk;
    }
    assert_eq!(rest, 0, "the chunks cover the blob");

    let epoch = store.sync().expect("a sync");
    assert_eq!(epoch, blob.epoch, "the sync covers the blob");
    assert_eq!(store.sync(), Ok(epoch), "a sync with nothing new");

    let mut reader = open(store, &blob.root);
    assert_eq!(reader.len(), len as u64, "the length in the reader");
    for size in [max / 2 + 1, max, 3 * max + 7, len + 1] {
        let mut at = 0;
        while at < len {
            let piece = read_at(&mut *reader, at, size);
            let end = len.min(at + size);
            assert!(piece == bytes[at..end], "{size} bytes at {at}");
            at = end;
        }
    }
    let end = read_at(&mut *reader, len, 1);
    assert!(end.is_empty(), "a read at the end gives nothing");

    check_known_chunks(store, chunker.clone(), &blob, &bytes);

    let empty = put(store, chunker, b"");
    assert_eq!(empty.len, 0, "the length of an empty blob");
    store.sync().expect("a sync");
    let mut reader = open(store, &empty.root);
    assert_eq!(reader.len(), 0, "the length of an empty blob in the reader");
    assert!(read_at(&mut *reader, 0, 1).is_empty());

    let mut unknown = blob.root;
    unknown.0[32] ^= 1;
    let missing = store.open(&unknown).err();
    assert_eq!(missing, Some(Error::Missing), "an unknown root");
}

/// Check `local_len` and `push_known` with the chunks of `blob`, which has `bytes` and is synced.
fn check_known_chunks(
    store: &dyn ChunkStore,
    chunker: Arc<dyn Chunker>,
    blob: &Blob,
    bytes: &[u8],
) {
    let ids = store.chunks(&blob.root).expect("the chunks");
    let mut writer = store.begin(chunker.clone()).expect("a writer");
    let mut lens = Vec::new();
    for id in &ids {
        let len = store.read_chunk(id).expect("a chunk").len() as u64;
        let found = writer.local_len(id).expect("a look for a chunk");
        assert_eq!(found, Some(len), "the length of a chunk that is here");
        lens.push(len);
    }
    let mut unknown = ids[0];
    unknown.0[32] ^= 1;
    let found = writer.local_len(&unknown).expect("a look for a chunk");
    assert_eq!(found, None, "a chunk that is in no blob");

    for (id, len) in ids.iter().zip(&lens) {
        writer
            .push_known(id, *len)
            .expect("a link of a chunk that is here");
    }
    let linked = writer.finish().expect("a blob of linked chunks");
    assert_eq!(linked.len, blob.len, "the length of the linked blob");
    let read = read_at(&mut *open(store, &linked.root), 0, bytes.len());
    assert!(
        read == bytes,
        "the linked blob has the bytes of the first one"
    );

    // Bytes that were written before a link keep their place, as before a pushed chunk.
    let head = noise(chunker.max_len() + 5);
    let mut writer = store.begin(chunker).expect("a writer");
    writer.write(&head).expect("a write");
    for (id, len) in ids.iter().zip(&lens).take(2) {
        writer
            .push_known(id, *len)
            .expect("a link of a chunk that is here");
    }
    let mixed = writer.finish().expect("a blob");
    let expected = [&head[..], &bytes[..(lens[0] + lens[1]) as usize]].concat();
    assert_eq!(
        mixed.len,
        expected.len() as u64,
        "the length of the mixed blob"
    );
    let read = read_at(&mut *open(store, &mixed.root), 0, expected.len());
    assert!(read == expected, "the written bytes come first");
}

/// Check the way of a blob from one new store to another one with the same hash.
pub fn check_exchange(from: &dyn ChunkStore, to: &dyn ChunkStore, chunker: Arc<dyn Chunker>) {
    let half = noise(700 * chunker.max_len());
    let bytes = [&half[..], &half, b"the end"].concat(); // many chunks are there two times
    let blob = put(from, chunker.clone(), &bytes);
    from.sync().expect("a sync");
    let ids = from.chunks(&blob.root).expect("the chunks");
    let chunks: Vec<Bytes> = ids
        .iter()
        .map(|id| from.read_chunk(id).expect("a chunk"))
        .collect();
    assert!(
        chunks.concat() == bytes,
        "the chunks in their order are the blob"
    );
    let empty = put(from, chunker.clone(), b"");
    assert_eq!(from.chunks(&empty.root), Ok(vec![]), "an empty blob");

    let first = &ids[0];
    assert_eq!(to.read_chunk(first), Err(Error::Missing), "a new store");
    let mut other = *first;
    other.0[32] ^= 1;
    let long = vec![7; 64 << 20];
    for (id, bytes) in [
        (&other, &chunks[0][..]),
        (first, b"x"),
        (first, b""),
        (first, &long),
    ] {
        let mut writer = to.begin(chunker.clone()).expect("a writer");
        let pushed = writer.push_chunk(id, bytes);
        let len = bytes.len();
        assert!(
            matches!(pushed, Err(Error::Damaged(_))),
            "{len} bytes: {pushed:?}"
        );
        writer.finish().expect("the store still works");
    }
    let epoch = to.sync().expect("a sync");
    assert_eq!(
        to.read_chunk(first),
        Err(Error::Missing),
        "wrong chunks are not stored"
    );

    let mut writer = to.begin(chunker).expect("a writer");
    for (id, bytes) in ids.iter().zip(&chunks) {
        writer.push_chunk(id, bytes).expect("a good chunk");
    }
    let copy = writer.finish().expect("a blob");
    assert_eq!((copy.len, copy.epoch), (blob.len, epoch));
    to.sync().expect("a sync");
    assert_eq!(to.chunks(&copy.root), Ok(ids), "the same cuts");
    let read = read_at(&mut *open(to, &copy.root), 0, bytes.len());
    assert!(read == bytes, "the copy");
}

/// Check an empty index.
pub fn check_action_cache(index: &dyn ActionCache) {
    let key = |ns: &str, key: &[u8]| {
        let ns = Namespace::parse(ns).expect("a namespace");
        EntryKey::new(ns, key.to_vec()).expect("a key")
    };
    let entry = |n: u8| Entry {
        root: Root([n; 33]),
        len: u64::from(n),
    };
    let get = |key: &EntryKey| index.get(key).expect("a get");
    let put = |entries: &[(EntryKey, Entry)]| index.put_many(entries).expect("a put");
    // The number of entries and the sum of their lengths.
    let totals = || {
        let totals = index.totals().expect("the totals");
        (totals.entries, totals.entry_bytes)
    };

    let (a, b) = (key("one", b"a"), key("one", b"b"));
    assert_eq!(get(&a), None, "an unknown key");
    assert_eq!(totals(), (0, 0), "an empty index");
    put(&[(a.clone(), entry(10)), (b.clone(), entry(20))]);
    assert_eq!(get(&a), Some(entry(10)));
    assert_eq!(get(&b), Some(entry(20)));
    assert_eq!(totals(), (2, 30));

    put(&[(a.clone(), entry(3))]);
    assert_eq!(get(&a), Some(entry(3)), "the last of two calls wins");
    assert_eq!(totals(), (2, 23), "a replaced entry does not count");
    put(&[(a.clone(), entry(4)), (a.clone(), entry(5))]);
    assert_eq!(get(&a), Some(entry(5)), "the last in one call wins");

    let other = key("two", b"a");
    assert_eq!(get(&other), None, "the key is in another namespace");
    put(&[(other.clone(), entry(6))]);
    assert_eq!(get(&other), Some(entry(6)));
    assert_eq!(
        get(&a),
        Some(entry(5)),
        "the other namespace is not changed"
    );

    let odd = [&b"\0"[..], b"\0\xff/", b"\0\xff", b"/"].map(|bytes| key("one", bytes));
    for (n, key) in odd.iter().enumerate() {
        put(&[(key.clone(), entry(10 + n as u8))]);
    }
    for (n, key) in odd.iter().enumerate() {
        assert_eq!(get(key), Some(entry(10 + n as u8)), "a key of any bytes");
    }

    let remove = |key: &EntryKey, entry: Entry| index.remove_if(key, &entry).expect("a remove");
    let other_len = Entry {
        len: 99,
        ..entry(5)
    };
    assert!(!remove(&a, entry(1)), "another entry is stored");
    assert!(!remove(&a, other_len), "an entry with another length");
    assert_eq!(get(&a), Some(entry(5)), "nothing was removed");
    let (entries, entry_bytes) = totals();
    assert!(remove(&a, entry(5)), "the stored entry");
    assert_eq!(get(&a), None, "the entry was removed");
    let fewer = (entries - 1, entry_bytes - 5);
    assert_eq!(totals(), fewer, "a removed entry does not count");
    assert!(!remove(&a, entry(5)), "the entry is gone already");
    assert_eq!(get(&other), Some(entry(6)), "only one entry was removed");

    let held = || index.by_last_use().expect("the entries");
    let order = || held().into_iter().map(|(key, _)| key).collect::<Vec<_>>();
    index.remove_many(&held()).expect("a remove of all");
    assert_eq!(totals(), (0, 0), "all entries were removed");
    let [c, d, e] = [b"c", b"d", b"e"].map(|bytes| key("one", bytes));
    put(&[(c.clone(), entry(1)), (d.clone(), entry(2))]);
    put(&[(e.clone(), entry(3))]);
    assert_eq!(
        order(),
        [c.clone(), d.clone(), e.clone()],
        "the order of puts"
    );
    let touch = |keys: &[EntryKey]| index.touch(keys).expect("a touch");
    touch(&[d.clone(), a.clone(), c.clone(), d.clone()]);
    assert_eq!(
        order(),
        [e.clone(), c.clone(), d.clone()],
        "the last use counts"
    );
    put(&[(e.clone(), entry(4))]);
    assert_eq!(order(), [c.clone(), d.clone(), e.clone()], "a put is a use");
    let removed = [(c.clone(), entry(1)), (d.clone(), entry(9))];
    index.remove_many(&removed).expect("a remove");
    assert_eq!(held(), [(d, entry(2)), (e, entry(4))], "only equal ones go");

    let did_not_end = || index.collection_did_not_end().expect("the note");
    assert!(!did_not_end(), "no note");
    index.note_collection(true).expect("a note");
    assert!(did_not_end(), "a collection began");
    index.note_collection(false).expect("a note");
    assert!(!did_not_end(), "the collection came to its end");
}

/// Notes the length of each window and the cut in it.
struct Cuts {
    chunker: Arc<dyn Chunker>,
    seen: Mutex<Vec<(usize, usize)>>,
}

impl Chunker for Cuts {
    fn max_len(&self) -> usize {
        self.chunker.max_len()
    }

    fn first_len(&self, window: &[u8]) -> usize {
        let len = self.chunker.first_len(window);
        self.seen.lock().unwrap().push((window.len(), len));
        len
    }
}

/// Write the bytes in pieces of uneven size.
fn put(store: &dyn ChunkStore, chunker: Arc<dyn Chunker>, bytes: &[u8]) -> Blob {
    let mut writer = store.begin(chunker).expect("a writer");
    let mut rest = bytes;
    for size in [1, 70_000, 3, 8192].into_iter().cycle() {
        let (piece, later) = rest.split_at(size.min(rest.len()));
        writer.write(piece).expect("a write");
        rest = later;
        if rest.is_empty() {
            break;
        }
    }
    writer.finish().expect("a blob")
}

fn open(store: &dyn ChunkStore, root: &Root) -> Box<dyn BlobReader> {
    store.open(root).expect("a stored blob opens")
}

fn read_at(reader: &mut dyn BlobReader, offset: usize, max: usize) -> Bytes {
    reader.read_at(offset as u64, max).expect("a read")
}

/// Bytes with no pattern, the same on each call.
fn noise(len: usize) -> Vec<u8> {
    let mut x = 1u64;
    let words = std::iter::repeat_with(|| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x.to_le_bytes()
    });
    words.flatten().take(len).collect()
}
