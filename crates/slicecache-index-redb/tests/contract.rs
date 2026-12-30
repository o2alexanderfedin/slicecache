use slicecache_api::{ActionCache, Entry, EntryKey, Namespace, Root};
use slicecache_core::contract::check_action_cache;
use slicecache_index_redb::RedbIndex;

#[test]
fn the_redb_index_follows_the_contract() {
    let dir = tempfile::tempdir().unwrap();
    let index = RedbIndex::open(&dir.path().join("index.redb")).unwrap();
    check_action_cache(&index);
    assert!(index.totals().unwrap().disk_bytes > 0);
}

#[test]
fn entries_are_there_after_the_index_opens_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.redb");
    let key = EntryKey::new(Namespace::parse("test").unwrap(), b"key".into()).unwrap();
    let entry = Entry {
        root: Root([7; 33]),
        len: 9,
    };
    let index = RedbIndex::open(&path).unwrap();
    index.put_many(&[(key.clone(), entry)]).unwrap();
    drop(index);
    let index = RedbIndex::open(&path).unwrap();
    assert_eq!(index.get(&key), Ok(Some(entry)));
}

/// A collection that did not come to its end before a stop can have left data of removed entries.
#[test]
fn the_note_of_a_collection_is_there_after_the_index_opens_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.redb");
    let index = RedbIndex::open(&path).unwrap();
    index.note_collection(true).unwrap();
    drop(index);
    let index = RedbIndex::open(&path).unwrap();
    assert_eq!(index.collection_did_not_end(), Ok(true));
    index.note_collection(false).unwrap();
    drop(index);
    let index = RedbIndex::open(&path).unwrap();
    assert_eq!(index.collection_did_not_end(), Ok(false));
}
