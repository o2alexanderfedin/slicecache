//! slicecache as the storage layer inside the sccache server.

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::{StreamExt, TryStreamExt, stream};
use sccache::cache::{
    Cache as Lookup, CacheMode, CacheRead, CacheStorage, CacheWrite, PreprocessorCacheStorage,
};
use slicecache_api::{Cache, EntryKey, Error, Namespace, Result};
use std::io::Cursor;
use std::sync::Arc;
use std::time::Duration;

/// Entries as this storage asks for them: a zip of files that are not compressed.
const PLAIN: &str = "sccache-plain";
/// Entries that sccache gives as finished bytes, with zstd inside, as its client-side mode does.
///
/// sccache would take the bytes of the other form for a compiled file. So each form has its own
/// namespace, and a mix-up can only be a miss.
const ZSTD: &str = "sccache-zstd";

/// The size of the pieces of a put. The engine copies each piece, so it must not get all bytes
/// in one.
const PIECE: usize = 256 * 1024;

pub type Location = Box<dyn Fn() -> String + Send + Sync>;

pub struct SccacheStorage {
    cache: Arc<dyn Cache>,
    /// What `sccache --show-stats` says about the cache.
    location: Location,
    /// The folders that sccache cuts from paths, so that two worktrees can share entries.
    basedirs: Vec<Vec<u8>>,
    mode: CacheMode,
}

impl SccacheStorage {
    pub fn new(
        cache: Arc<dyn Cache>,
        location: Location,
        basedirs: Vec<Vec<u8>>,
        mode: CacheMode,
    ) -> Self {
        SccacheStorage {
            cache,
            location,
            basedirs,
            mode,
        }
    }

    /// All bytes of an entry. They are read before sccache writes its first output file, because
    /// a fault after that could not become a miss.
    async fn load(&self, form: &str, key: &str) -> anyhow::Result<Option<Bytes>> {
        let Some(hit) = self.cache.get(&entry_key(form, key)?).await else {
            return Ok(None);
        };
        let mut bytes = BytesMut::with_capacity(usize::try_from(hit.len)?);
        let mut body = hit.body;
        while let Some(piece) = body.try_next().await? {
            bytes.extend_from_slice(&piece);
        }
        Ok(Some(bytes.freeze()))
    }

    async fn save(&self, form: &str, key: &str, mut bytes: Bytes) -> anyhow::Result<Duration> {
        let len = Some(bytes.len() as u64);
        let pieces = std::iter::from_fn(move || {
            let piece = bytes.split_to(bytes.len().min(PIECE));
            (!piece.is_empty()).then_some(Ok(piece))
        });
        let body = stream::iter(pieces).boxed();
        match self.cache.put(&entry_key(form, key)?, len, body).await {
            // A full cache is no fault. An error would be one in the statistics of sccache.
            Ok(()) | Err(Error::Full) => (),
            Err(e) => return Err(e.into()),
        }
        Ok(Duration::ZERO) // sccache measures the time itself
    }
}

fn entry_key(form: &str, key: &str) -> Result<EntryKey> {
    EntryKey::new(Namespace::parse(form)?, key.as_bytes().to_vec())
}

#[async_trait]
impl CacheStorage for SccacheStorage {
    async fn get(&self, key: &str) -> anyhow::Result<Lookup> {
        Ok(match self.load(PLAIN, key).await? {
            Some(bytes) => Lookup::Hit(CacheRead::from_plain(Cursor::new(bytes))?),
            None => Lookup::Miss,
        })
    }

    async fn check(&self) -> anyhow::Result<CacheMode> {
        Ok(self.mode)
    }

    fn plain_entries(&self) -> bool {
        true
    }

    async fn put(&self, key: &str, entry: CacheWrite) -> anyhow::Result<Duration> {
        self.save(PLAIN, key, entry.finish()?.into()).await
    }

    async fn get_raw(&self, key: &str) -> anyhow::Result<Option<Bytes>> {
        self.load(ZSTD, key).await
    }

    async fn put_raw(&self, key: &str, data: Bytes) -> anyhow::Result<Duration> {
        self.save(ZSTD, key, data).await
    }

    fn location(&self) -> String {
        (self.location)()
    }

    fn cache_type_name(&self) -> &'static str {
        "slicecache"
    }

    async fn current_size(&self) -> anyhow::Result<Option<u64>> {
        // sccache shows no statistics at all when this is an error.
        Ok(self.cache.stats().await.ok().map(|stats| stats.disk_bytes))
    }

    async fn max_size(&self) -> anyhow::Result<Option<u64>> {
        Ok(None)
    }

    fn basedirs(&self) -> &[Vec<u8>] {
        &self.basedirs
    }
}

// sccache keeps these entries of C and C++ only on a local disk, so each lookup is a miss.
impl PreprocessorCacheStorage for SccacheStorage {}
