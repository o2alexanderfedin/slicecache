//! A small wrapper over the SliceFS `ChunkStore`: open a new store, put a body, close.

use anyhow::{Context, Result, anyhow, bail};
use chunk_store::file::{FileWriter, for_each_entry};
use chunk_store::{ChunkProfile, ChunkStore, ObjectId, Options};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

/// A chunk profile in bytes: min, average, max.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub min: u32,
    pub avg: u32,
    pub max: u32,
}

impl FromStr for Profile {
    type Err = anyhow::Error;

    /// Parse `MIN/AVG/MAX` in KiB, for example `4/8/32`.
    fn from_str(s: &str) -> Result<Self> {
        let parts: Vec<&str> = s.split('/').collect();
        if parts.len() != 3 {
            bail!("profile must be MIN/AVG/MAX in KiB, got {s:?}");
        }
        let mut kib = [0u32; 3];
        for (slot, part) in kib.iter_mut().zip(&parts) {
            let v: u32 = part
                .parse()
                .map_err(|_| anyhow!("profile must be MIN/AVG/MAX in KiB, got {s:?}"))?;
            *slot = v
                .checked_mul(1024)
                .ok_or_else(|| anyhow!("profile size too large: {s:?}"))?;
        }
        let p = Profile {
            min: kib[0],
            avg: kib[1],
            max: kib[2],
        };
        p.to_chunk_profile()?;
        Ok(p)
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{}", self.min >> 10, self.avg >> 10, self.max >> 10)
    }
}

impl Profile {
    /// The SliceFS profile, checked by SliceFS itself.
    pub fn to_chunk_profile(&self) -> Result<ChunkProfile> {
        ChunkProfile::new(self.min, self.avg, self.max)
            .map_err(|e| anyhow!("bad chunk profile {self}: {e}"))
    }
}

/// Check that `store` is a safe place to write, given the read-only `cache`.
pub fn check_store_path(cache: &Path, store: &Path) -> Result<()> {
    if cache == store {
        bail!("--store must not be the cache directory {}", cache.display());
    }
    Ok(())
}

/// Create (when absent) and open a new, writable store.
pub fn open_new_store(dir: &Path, profile: Profile, zstd_level: i32) -> Result<ChunkStore> {
    std::fs::create_dir_all(dir).with_context(|| format!("create store dir {}", dir.display()))?;
    let opts = Options {
        profile: profile.to_chunk_profile()?,
        zstd_level,
        ..Options::default()
    };
    let store = ChunkStore::open(dir, opts)
        .map_err(|e| anyhow!("open store {}: {e}", dir.display()))?;
    store
        .wait_for_upload_slots()
        .map_err(|e| anyhow!("wait for upload slots: {e}"))?;
    Ok(store)
}

/// Put one body into the store. `on_chunk` runs once per chunk reference.
/// Returns the root key of the body.
pub fn put_body(
    store: &ChunkStore,
    body: &[u8],
    on_chunk: impl FnMut(ObjectId, u64),
) -> Result<ObjectId> {
    let mut w = FileWriter::new();
    w.write(store, body).map_err(|e| anyhow!("write body: {e}"))?;
    let root = w.finish(store).map_err(|e| anyhow!("finish body: {e}"))?;
    for_each_entry(store, root, on_chunk).map_err(|e| anyhow!("list chunks: {e}"))?;
    Ok(root)
}

/// Make the packs complete on disk and close the store.
pub fn close_store(store: ChunkStore) -> Result<()> {
    store.sync().map_err(|e| anyhow!("sync store: {e}"))?;
    store.close().map_err(|e| anyhow!("close store: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_parses_and_prints_back() {
        let p: Profile = "4/8/32".parse().unwrap();
        assert_eq!((p.min, p.avg, p.max), (4096, 8192, 32768));
        assert_eq!(p.to_string(), "4/8/32");
    }

    #[test]
    fn profile_rejects_bad_input() {
        assert!("3/8/32".parse::<Profile>().is_err());
        assert!("abc".parse::<Profile>().is_err());
        assert!("4/8".parse::<Profile>().is_err());
        assert!("32/8/4".parse::<Profile>().is_err());
    }

    #[test]
    fn open_new_store_refuses_a_non_empty_dir() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("x"), b"x").unwrap();
        let err = open_new_store(t.path(), "4/8/32".parse().unwrap(), 1)
            .err()
            .expect("must refuse");
        assert!(err.to_string().contains("not empty"), "{err}");
    }

    #[test]
    fn open_new_store_creates_an_absent_dir() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("new/store");
        let s = open_new_store(&dir, "4/8/32".parse().unwrap(), 1).unwrap();
        close_store(s).unwrap();
        assert!(dir.join("pack").is_dir());
    }

    #[test]
    fn check_store_path_refuses_cache_and_inside() {
        let t = tempfile::tempdir().unwrap();
        let cache = t.path().join("cache");
        std::fs::create_dir_all(cache.join("a")).unwrap();
        assert!(check_store_path(&cache, &cache).is_err());
        assert!(check_store_path(&cache, &cache.join("a")).is_err());
        assert!(check_store_path(&cache, &cache.join("new/deeper")).is_err());
        assert!(check_store_path(&cache, &t.path().join("store")).is_ok());
        // A sibling with the same name prefix is not inside the cache.
        assert!(check_store_path(&cache, &t.path().join("cache2")).is_ok());
    }
}
