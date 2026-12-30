//! The [`ActionCache`] on redb: one file.
//!
//! The order of use is a number that goes up with each use, not a time, so a wrong clock cannot
//! change it. It has tables of its own: a file of an earlier version has none, and its entries
//! count as never used.

use redb::{
    Database, DatabaseError, ReadableDatabase, ReadableTable, TableDefinition, WriteTransaction,
};
use slicecache_api::{ActionCache, Entry, EntryKey, Error, Namespace, Result, Root, Totals};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, RwLock};

/// Namespace and key.
type Key<'a> = (&'a str, &'a [u8]);
/// Root and length.
type Row<'a> = (&'a [u8], u64);

const ENTRIES: TableDefinition<Key, Row> = TableDefinition::new("entries");
/// The number of the last use of an entry.
const USES: TableDefinition<Key, u64> = TableDefinition::new("uses");
/// One row: the number of the last use of all.
const LAST_USE: TableDefinition<(), u64> = TableDefinition::new("last_use");
/// One row: true when a collection began and did not come to its end.
const COLLECTING: TableDefinition<(), bool> = TableDefinition::new("collecting");

type RedbResult<T, E = redb::Error> = std::result::Result<T, E>;
type OpenFile = dyn Fn() -> RedbResult<Database, DatabaseError> + Send + Sync;

/// redb refuses all work after one I/O error, until its file is opened again. So an error
/// closes the file here, and the next call opens it.
pub struct RedbIndex {
    path: PathBuf,
    open_file: Box<OpenFile>,
    /// `None` after an error.
    db: RwLock<Option<Database>>,
    /// True when an open repaired the file: it was not closed cleanly.
    repaired: Arc<AtomicBool>,
}

impl RedbIndex {
    pub fn open(path: &Path) -> Result<RedbIndex> {
        let (file, repaired) = (path.to_owned(), Arc::new(AtomicBool::new(false)));
        let noted = repaired.clone();
        let open_file = Box::new(move || {
            let noted = noted.clone();
            Database::builder()
                .set_repair_callback(move |_| noted.store(true, Relaxed))
                .create(&file)
        });
        Self::with(path, open_file, repaired)
    }

    fn with(path: &Path, open_file: Box<OpenFile>, repaired: Arc<AtomicBool>) -> Result<RedbIndex> {
        let index = RedbIndex {
            path: path.to_owned(),
            open_file,
            db: RwLock::new(None),
            repaired,
        };
        index.open_again()?;
        Ok(index)
    }

    /// True when an open of the file had to repair it, because the last process that had it
    /// did not close it (it ended without its drop).
    pub fn repaired(&self) -> bool {
        self.repaired.load(Relaxed)
    }

    fn open_again(&self) -> Result<()> {
        let mut db = self.db.write().unwrap();
        if db.is_none() {
            *db = Some(open_table(&self.open_file).map_err(error)?);
        }
        Ok(())
    }

    /// Run one transaction. The lock is held to its end, because the old `Database` must be
    /// gone before the file can be opened again. A failed call is not tried again: the next
    /// one is.
    fn run<T>(&self, call: impl FnOnce(&Database) -> RedbResult<T>) -> Result<T> {
        let done = loop {
            let db = self.db.read().unwrap();
            if let Some(db) = &*db {
                break call(db);
            }
            drop(db);
            self.open_again()?;
        };
        done.map_err(|e| {
            *self.db.write().unwrap() = None;
            error(e)
        })
    }
}

/// Make the table now, so that a read never finds it absent.
fn open_table(open_file: &OpenFile) -> RedbResult<Database> {
    let db = open_file()?;
    let tx = db.begin_write()?;
    tx.open_table(ENTRIES)?;
    tx.open_table(USES)?;
    tx.open_table(COLLECTING)?;
    tx.commit()?;
    Ok(db)
}

/// Number the uses of `keys`, which all have an entry.
fn note_uses<'a>(
    tx: &WriteTransaction,
    keys: impl Iterator<Item = &'a EntryKey>,
) -> RedbResult<()> {
    let mut uses = tx.open_table(USES)?;
    let mut last_use = tx.open_table(LAST_USE)?;
    let mut last = last_use.get(())?.map_or(0, |row| row.value());
    for key in keys {
        last += 1;
        uses.insert(table_key(key), last)?;
    }
    last_use.insert((), last)?;
    Ok(())
}

/// Remove the entry of `key` when it is equal to `entry`.
fn remove(tx: &WriteTransaction, key: &EntryKey, entry: &Entry) -> RedbResult<bool> {
    let mut table = tx.open_table(ENTRIES)?;
    let row = table.get(table_key(key))?;
    let same = row.is_some_and(|r| r.value() == (&entry.root.0[..], entry.len));
    if same {
        table.remove(table_key(key))?;
        tx.open_table(USES)?.remove(table_key(key))?;
    }
    Ok(same)
}

impl ActionCache for RedbIndex {
    fn get(&self, key: &EntryKey) -> Result<Option<Entry>> {
        self.run(|db| {
            let table = db.begin_read()?.open_table(ENTRIES)?;
            let row = table.get(table_key(key))?;
            Ok(row.map(|row| entry(row.value())).transpose())
        })?
    }

    fn put_many(&self, entries: &[(EntryKey, Entry)]) -> Result<()> {
        self.run(|db| {
            let tx = db.begin_write()?;
            {
                let mut table = tx.open_table(ENTRIES)?;
                for (key, entry) in entries {
                    table.insert(table_key(key), (&entry.root.0[..], entry.len))?;
                }
            }
            note_uses(&tx, entries.iter().map(|(key, _)| key))?;
            Ok(tx.commit()?)
        })
    }

    fn remove_if(&self, key: &EntryKey, entry: &Entry) -> Result<bool> {
        self.run(|db| {
            let tx = db.begin_write()?;
            let same = remove(&tx, key, entry)?;
            if same {
                tx.commit()?;
            }
            Ok(same)
        })
    }

    fn remove_many(&self, entries: &[(EntryKey, Entry)]) -> Result<()> {
        self.run(|db| {
            let tx = db.begin_write()?;
            for (key, entry) in entries {
                remove(&tx, key, entry)?;
            }
            Ok(tx.commit()?)
        })
    }

    fn touch(&self, keys: &[EntryKey]) -> Result<()> {
        self.run(|db| {
            let tx = db.begin_write()?;
            let mut held = Vec::new();
            {
                let table = tx.open_table(ENTRIES)?;
                for key in keys {
                    if table.get(table_key(key))?.is_some() {
                        held.push(key);
                    }
                }
            }
            note_uses(&tx, held.into_iter())?;
            Ok(tx.commit()?)
        })
    }

    fn by_last_use(&self) -> Result<Vec<(EntryKey, Entry)>> {
        let rows = self.run(|db| {
            let tx = db.begin_read()?;
            let uses = tx.open_table(USES)?;
            let mut rows = Vec::new();
            for row in tx.open_table(ENTRIES)?.iter()? {
                let (key, row) = row?;
                let (ns, bytes) = key.value();
                let last = uses.get((ns, bytes))?.map_or(0, |row| row.value());
                let name = Namespace::parse(ns).and_then(|ns| EntryKey::new(ns, bytes.to_vec()));
                rows.push((last, name, entry(row.value())));
            }
            rows.sort_by_key(|(last, ..)| *last);
            Ok(rows)
        })?;
        let rows = rows.into_iter();
        rows.map(|(_, key, entry)| Ok((key?, entry?))).collect()
    }

    /// This reads the whole table, because a sum that is kept beside it could be wrong.
    fn totals(&self) -> Result<Totals> {
        let file = std::fs::metadata(&self.path).map_err(error)?;
        self.run(|db| {
            let mut totals = Totals {
                entries: 0,
                entry_bytes: 0,
                disk_bytes: file.blocks() * 512,
            };
            for row in db.begin_read()?.open_table(ENTRIES)?.iter()? {
                let (_, len) = row?.1.value();
                totals.entries += 1;
                totals.entry_bytes += len;
            }
            Ok(totals)
        })
    }

    fn note_collection(&self, begins: bool) -> Result<()> {
        self.run(|db| {
            let tx = db.begin_write()?;
            tx.open_table(COLLECTING)?.insert((), begins)?;
            Ok(tx.commit()?)
        })
    }

    fn collection_did_not_end(&self) -> Result<bool> {
        self.run(|db| {
            let table = db.begin_read()?.open_table(COLLECTING)?;
            Ok(table.get(())?.is_some_and(|row| row.value()))
        })
    }
}

fn entry((root, len): Row) -> Result<Entry> {
    let root = root
        .try_into()
        .map_err(|_| Error::Damaged(format!("a root of {} bytes in the index", root.len())))?;
    Ok(Entry {
        root: Root(root),
        len,
    })
}

fn table_key(key: &EntryKey) -> Key<'_> {
    (key.namespace().as_str(), key.key())
}

fn error(e: impl std::fmt::Display) -> Error {
    Error::Unavailable(format!("the index: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use redb::backends::FileBackend;
    use redb::{BackendError, StorageBackend};
    use std::io::ErrorKind;
    use std::ops::Bound;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    use tempfile::TempDir;

    /// What the file does wrong.
    #[derive(Debug, Default)]
    struct Faults {
        one_sync: AtomicBool,
        one_read: AtomicBool,
        all_writes: AtomicBool,
    }

    #[derive(Debug)]
    struct FaultyFile {
        file: FileBackend,
        faults: Arc<Faults>,
    }

    type Done<T> = RedbResult<T, BackendError>;

    fn fail_if(fault: bool) -> Done<()> {
        if fault {
            return Err(std::io::Error::from(ErrorKind::StorageFull).into());
        }
        Ok(())
    }

    impl StorageBackend for FaultyFile {
        fn len(&self) -> Done<u64> {
            self.file.len()
        }

        fn read(&self, offset: u64, out: &mut [u8]) -> Done<()> {
            fail_if(self.faults.one_read.swap(false, SeqCst))?;
            self.file.read(offset, out)
        }

        fn set_len(&self, len: u64) -> Done<()> {
            fail_if(self.faults.all_writes.load(SeqCst))?;
            self.file.set_len(len)
        }

        fn sync_data(&self) -> Done<()> {
            fail_if(self.faults.one_sync.swap(false, SeqCst))?;
            self.file.sync_data()
        }

        fn write(&self, offset: u64, data: &[u8]) -> Done<()> {
            fail_if(self.faults.all_writes.load(SeqCst))?;
            self.file.write(offset, data)
        }

        fn close(&self) -> Done<()> {
            self.file.close()
        }

        // With the locks a second open fails while the first one lives, as on the real file.
        fn try_lock_range(&self, start: Bound<u64>, end: Bound<u64>) -> Done<bool> {
            self.file.try_lock_range(start, end)
        }

        fn unlock_range(&self, start: Bound<u64>, end: Bound<u64>) -> Done<()> {
            self.file.unlock_range(start, end)
        }
    }

    fn index() -> (RedbIndex, Arc<Faults>, TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.redb");
        let faults = Arc::new(Faults::default());
        let (for_file, file) = (faults.clone(), path.clone());
        let open_file = move || {
            let mut options = std::fs::File::options();
            let options = options.read(true).write(true).create(true).truncate(false);
            let backend = FaultyFile {
                file: FileBackend::new(options.open(&file)?),
                faults: for_file.clone(),
            };
            // No page cache, so that each get reads the file.
            let mut builder = Database::builder();
            builder.set_cache_size(0).create_with_backend(backend)
        };
        let index = RedbIndex::with(&path, Box::new(open_file), Default::default()).unwrap();
        (index, faults, dir)
    }

    fn key(name: &str) -> EntryKey {
        EntryKey::new(Namespace::parse("test").unwrap(), name.into()).unwrap()
    }

    const ENTRY: Entry = Entry {
        root: Root([7; 33]),
        len: 9,
    };

    fn put(index: &RedbIndex, name: &str) -> Result<()> {
        index.put_many(&[(key(name), ENTRY)])
    }

    fn unavailable<T>(result: Result<T>) -> bool {
        matches!(result, Err(Error::Unavailable(_)))
    }

    /// A copy of the file while it is open is the file that a process leaves when it ends with
    /// no drop of its index (a SIGKILL): its next open repairs it.
    #[test]
    fn an_open_says_when_it_repaired_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let (path, left) = (dir.path().join("index.redb"), dir.path().join("left.redb"));
        let index = RedbIndex::open(&path).unwrap();
        put(&index, "a").unwrap();
        std::fs::copy(&path, &left).unwrap();
        drop(index);
        let closed = RedbIndex::open(&path).unwrap();
        assert!(!closed.repaired());
        let not_closed = RedbIndex::open(&left).unwrap();
        assert!(not_closed.repaired());
        assert_eq!(not_closed.get(&key("a")), Ok(Some(ENTRY)));
    }

    #[test]
    fn a_failed_commit_does_not_stop_the_next_one() {
        let (index, faults, _dir) = index();
        put(&index, "a").unwrap();
        faults.one_sync.store(true, SeqCst);
        assert!(unavailable(put(&index, "b")));
        put(&index, "c").unwrap();
        assert_eq!(index.get(&key("a")), Ok(Some(ENTRY)));
        assert_eq!(index.get(&key("c")), Ok(Some(ENTRY)));
    }

    #[test]
    fn a_failed_read_does_not_stop_the_next_one() {
        let (index, faults, _dir) = index();
        put(&index, "a").unwrap();
        faults.one_read.store(true, SeqCst);
        assert!(unavailable(index.get(&key("a"))));
        assert_eq!(index.get(&key("a")), Ok(Some(ENTRY)));
    }

    #[test]
    fn a_full_disk_gives_errors_until_there_is_space() {
        let (index, faults, _dir) = index();
        put(&index, "a").unwrap();
        faults.all_writes.store(true, SeqCst);
        assert!(unavailable(put(&index, "b")));
        assert!(unavailable(index.get(&key("a"))));
        faults.all_writes.store(false, SeqCst);
        assert_eq!(index.get(&key("a")), Ok(Some(ENTRY)));
        put(&index, "b").unwrap();
    }

    #[test]
    fn entries_of_a_file_with_no_uses_are_the_oldest() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("index.redb");
        let key = |name: &[u8]| EntryKey::new(Namespace::parse("n").unwrap(), name.into()).unwrap();
        let entry = Entry {
            root: Root([1; 33]),
            len: 1,
        };
        {
            let db = Database::create(&path).unwrap();
            let tx = db.begin_write().unwrap();
            let mut table = tx.open_table(ENTRIES).unwrap();
            table
                .insert(table_key(&key(b"z")), (&[1; 33][..], 1))
                .unwrap();
            drop(table);
            tx.commit().unwrap();
        }
        let index = RedbIndex::open(&path).unwrap();
        index.put_many(&[(key(b"a"), entry)]).unwrap();
        let expected = [(key(b"z"), entry), (key(b"a"), entry)];
        assert_eq!(index.by_last_use().unwrap(), expected);
    }
}
