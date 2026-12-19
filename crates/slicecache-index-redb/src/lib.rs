//! The [`ActionCache`] on redb: one file, one table.

use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use slicecache_api::{ActionCache, Entry, EntryKey, Error, Result, Root};
use std::path::Path;

/// Namespace and key.
type Key<'a> = (&'a str, &'a [u8]);
/// Root and length.
type Row<'a> = (&'a [u8], u64);

const ENTRIES: TableDefinition<Key, Row> = TableDefinition::new("entries");

pub struct RedbIndex(Database);

impl RedbIndex {
    pub fn open(path: &Path) -> Result<RedbIndex> {
        let db = Database::create(path).map_err(error)?;
        // Make the table now, so that a read never finds it absent.
        let tx = db.begin_write().map_err(error)?;
        tx.open_table(ENTRIES).map_err(error)?;
        tx.commit().map_err(error)?;
        Ok(RedbIndex(db))
    }
}

impl ActionCache for RedbIndex {
    fn get(&self, key: &EntryKey) -> Result<Option<Entry>> {
        let tx = self.0.begin_read().map_err(error)?;
        let table = tx.open_table(ENTRIES).map_err(error)?;
        let Some(row) = table.get(table_key(key)).map_err(error)? else {
            return Ok(None);
        };
        let (root, len) = row.value();
        let root = root
            .try_into()
            .map_err(|_| Error::Damaged(format!("a root of {} bytes in the index", root.len())))?;
        Ok(Some(Entry {
            root: Root(root),
            len,
        }))
    }

    fn put_many(&self, entries: &[(EntryKey, Entry)]) -> Result<()> {
        let tx = self.0.begin_write().map_err(error)?;
        {
            let mut table = tx.open_table(ENTRIES).map_err(error)?;
            for (key, entry) in entries {
                table
                    .insert(table_key(key), (&entry.root.0[..], entry.len))
                    .map_err(error)?;
            }
        }
        tx.commit().map_err(error)
    }

    fn remove_if(&self, key: &EntryKey, entry: &Entry) -> Result<bool> {
        let tx = self.0.begin_write().map_err(error)?;
        let same = {
            let mut table = tx.open_table(ENTRIES).map_err(error)?;
            let row = table.get(table_key(key)).map_err(error)?;
            let same = row.is_some_and(|r| r.value() == (&entry.root.0[..], entry.len));
            if same {
                table.remove(table_key(key)).map_err(error)?;
            }
            same
        };
        if same {
            tx.commit().map_err(error)?;
        }
        Ok(same)
    }
}

fn table_key(key: &EntryKey) -> Key<'_> {
    (key.namespace().as_str(), key.key())
}

fn error(e: impl std::fmt::Display) -> Error {
    Error::Unavailable(format!("the index: {e}"))
}
