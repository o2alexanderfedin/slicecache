//! slicecache as the storage layer inside the sccache server.

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::{StreamExt, TryStreamExt, stream};
use sccache::cache::{
    Cache as Lookup, CacheRead, CacheStorage, CacheWrite, PreprocessorCacheStorage,
};
use slicecache_api::{BodyStream, Cache, EntryKey, Error, Hit, Namespace, Result, Stats};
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

pub struct SccacheStorage {
    cache: Arc<dyn Cache>,
    /// What `sccache --show-stats` says about the place of the cache.
    location: String,
    /// The folders that sccache cuts from paths, so that two worktrees can share entries.
    basedirs: Vec<Vec<u8>>,
}

impl SccacheStorage {
    pub fn new(cache: Arc<dyn Cache>, location: String, basedirs: Vec<Vec<u8>>) -> Self {
        SccacheStorage {
            cache,
            location,
            basedirs,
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

    async fn save(&self, form: &str, key: &str, bytes: Bytes) -> anyhow::Result<Duration> {
        let body = stream::iter([Ok(bytes)]).boxed();
        self.cache.put(&entry_key(form, key)?, body).await?;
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
        self.location.clone()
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

/// The cache when the real one cannot start: each get is a miss and nothing is stored. sccache
/// then compiles as if there were no cache. Without a storage its server would not start, and
/// each build would fail.
pub struct NoCache;

#[async_trait]
impl Cache for NoCache {
    async fn get(&self, _: &EntryKey) -> Option<Hit> {
        None
    }

    async fn put(&self, _: &EntryKey, _: BodyStream) -> Result<()> {
        Err(off())
    }

    async fn stats(&self) -> Result<Stats> {
        Err(off())
    }
}

fn off() -> Error {
    Error::Unavailable("slicecache did not start".into())
}
