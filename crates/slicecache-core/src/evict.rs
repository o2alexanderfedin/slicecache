//! Keeps the cache below its size limit, and the disk from being full.
//!
//! The least recently used entries go from the index, and then the store frees the chunks that
//! no entry needs. Before each eviction comes a collection that evicts nothing. If not, data that
//! is garbage already would count, and when collections fail again and again the cache would
//! become empty.

use crate::commit::IndexWrites;
use crate::engine::{Counters, add, blocking};
use slicecache_api::{
    ActionCache, ChunkStore, Clock, EntryKey, Error, EvictionPolicy, Result, Root, Volume,
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The time between two looks at the size. It is also the most that a crash loses of the order
/// of use.
pub const CHECK_EVERY: Duration = Duration::from_secs(60);

/// After an eviction that did not make the disk more free, the time in which only the size limit
/// counts. On macOS, snapshots can hold deleted data, and the cache must not empty itself for
/// space that it cannot give.
pub const BLIND_FOR: Duration = Duration::from_secs(60 * 60);

/// Keeps the cache below `max_bytes`, and the disk from being full. Over the limit it evicts down
/// to 80%, so that the next build does not need it again at once.
pub struct LruLimit {
    pub max_bytes: u64,
    /// The disk must have this much free space, or a tenth of its size if that is less. If not,
    /// the cache gets smaller.
    pub free_bytes: u64,
    /// The cache may always use this much. Other programs can have filled the disk, and then an
    /// empty cache does not help.
    pub floor_bytes: u64,
}

impl LruLimit {
    fn limit(&self, used: u64, volume: &Volume) -> u64 {
        let keep_free = self.free_bytes.min(volume.total / 10);
        let room = used.saturating_add(volume.free).saturating_sub(keep_free);
        self.max_bytes.min(room.max(self.floor_bytes))
    }
}

impl EvictionPolicy for LruLimit {
    fn is_over(&self, used: u64, volume: &Volume) -> bool {
        used > self.limit(used, volume)
    }

    /// The estimate is that each byte of an entry needs the same disk space. When it is wrong,
    /// the cache is still over the limit and more entries go.
    fn evict(&self, lens: &[u64], used: u64, volume: &Volume) -> usize {
        if !self.is_over(used, volume) {
            return 0;
        }
        let limit = self.limit(used, volume);
        let mut left: u128 = lens.iter().map(|len| u128::from(*len)).sum();
        let wanted = left * u128::from(limit) * 4 / 5 / u128::from(used);
        let too_much = lens.iter().take_while(|len| {
            let over = left > wanted;
            left -= u128::from(**len);
            over
        });
        too_much.count()
    }
}

/// The uses that the index does not know yet, in their order. A get must not wait for a disk
/// write.
#[derive(Default)]
pub(crate) struct Uses(Mutex<Vec<EntryKey>>);

impl Uses {
    pub(crate) fn note(&self, key: &EntryKey) {
        self.0.lock().unwrap().push(key.clone());
    }

    pub(crate) fn save(&self, index: &dyn ActionCache) -> Result<()> {
        let keys = std::mem::take(&mut *self.0.lock().unwrap());
        if keys.is_empty() {
            return Ok(());
        }
        index.touch(&keys)
    }
}

#[derive(Clone)]
pub(crate) struct Evictor {
    pub policy: Arc<dyn EvictionPolicy>,
    pub store: Arc<dyn ChunkStore>,
    pub index: Arc<dyn ActionCache>,
    pub writes: Arc<IndexWrites>,
    pub uses: Arc<Uses>,
    pub stopping: Arc<AtomicBool>,
    pub counters: Arc<Counters>,
}

/// When the loop ends, also because its runtime ends, a collection that runs must end too, and
/// the last uses must be saved.
struct AtEnd(Evictor);

impl Drop for AtEnd {
    fn drop(&mut self) {
        self.0.stopping.store(true, SeqCst);
        if let Err(e) = self.0.uses.save(&*self.0.index) {
            tracing::warn!("the last uses of entries are not saved: {e}");
        }
    }
}

impl Evictor {
    pub(crate) async fn run(self, clock: Arc<dyn Clock>) {
        let this = AtEnd(self);
        // Until this time the free space does not count.
        let mut blind_until = Duration::ZERO;
        loop {
            clock.sleep(CHECK_EVERY).await;
            let evictor = this.0.clone();
            let blind = clock.now() < blind_until;
            match blocking(move || evictor.shrink(blind)).await {
                Ok(true) => (),
                Ok(false) => blind_until = clock.now() + BLIND_FOR,
                Err(_) if this.0.stopping.load(SeqCst) => return,
                Err(e) => {
                    tracing::warn!("the cache is too large and did not shrink: {e}");
                    add(&this.0.counters.errors, 1);
                }
            }
        }
    }

    /// False when the cache shrank for a disk that is nearly full, and that did not help.
    fn shrink(&self, blind: bool) -> Result<bool> {
        self.uses.save(&*self.index)?;
        let before = self.usage(blind)?;
        if !self.policy.is_over(before.0, &before.1) {
            return Ok(true);
        }
        self.collect(None)?;
        let now = self.usage(blind)?;
        if self.policy.is_over(now.0, &now.1) {
            if self.stopping.load(SeqCst) {
                return Err(Error::Unavailable("the cache stops".into()));
            }
            self.collect(Some(now))?;
        }
        if self.policy.is_over(before.0, &NO_PRESSURE) {
            return Ok(true);
        }
        let after = self.usage(blind)?;
        let given = before.0.saturating_sub(after.0);
        let seen = after.1.free.saturating_sub(before.1.free);
        Ok(seen > given / 2)
    }

    /// The disk space of the cache, and its disk.
    fn usage(&self, blind: bool) -> Result<(u64, Volume)> {
        let used = self.store.disk_bytes()? + self.index.totals()?.disk_bytes;
        let volume = match blind {
            true => NO_PRESSURE,
            false => self.store.volume()?,
        };
        Ok((used, volume))
    }

    /// Free what no entry needs. With the disk space that is in use, evict entries first.
    fn collect(&self, usage: Option<(u64, Volume)>) -> Result<()> {
        let (collection, kept, evicted, writes) = self.writes.between_puts(|| {
            let collection = self.store.begin_collect()?;
            self.uses.save(&*self.index)?;
            let mut old = self.index.by_last_use()?;
            let lens: Vec<u64> = old.iter().map(|(_, entry)| entry.len).collect();
            let count = usage.map_or(0, |(used, volume)| self.policy.evict(&lens, used, &volume));
            let kept = old.split_off(count);
            if !old.is_empty() {
                self.index.remove_many(&old)?;
            }
            Ok((collection, kept, count, self.writes.ended()))
        })?;
        add(&self.counters.evicted, evicted as u64);

        let live: HashSet<Root> = kept.iter().map(|(_, entry)| entry.root).collect();
        let live: Vec<Root> = live.into_iter().collect();
        let broken = collection.run(&live, &self.stopping)?;
        if !broken.is_empty() {
            let broken: HashSet<Root> = broken.into_iter().collect();
            let mut lost = kept;
            lost.retain(|(_, entry)| broken.contains(&entry.root));
            tracing::warn!("{} entries have lost or damaged data", lost.len());
            // As in `IndexWrites::remove`: an entry that was stored again looks the same.
            self.writes
                .between_puts(|| match self.writes.ended() == writes {
                    true => self.index.remove_many(&lost),
                    false => Ok(()), // a get or the next collection removes them
                })?;
        }
        tracing::info!("the cache was collected, and {evicted} old entries are removed");
        Ok(())
    }
}

/// A disk on which only the size limit counts.
const NO_PRESSURE: Volume = Volume {
    free: u64::MAX,
    total: u64::MAX,
};

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: LruLimit = LruLimit {
        max_bytes: 1000,
        free_bytes: 100,
        floor_bytes: 50,
    };

    /// How many of ten equal entries go.
    fn evicted(used: u64, free: u64, total: u64) -> usize {
        POLICY.evict(&[7; 10], used, &Volume { free, total })
    }

    #[test]
    fn the_stricter_of_the_two_limits_counts() {
        assert_eq!(evicted(1000, 100, 5000), 0);
        assert_eq!(evicted(2000, 5000, 9000), 6); // to 800
        assert_eq!(evicted(500, 99, 5000), 3); // to 80% of 499
        assert_eq!(evicted(500, 0, 5000), 4); // to 80% of 400
    }

    #[test]
    fn a_small_disk_needs_a_tenth_free() {
        assert_eq!(evicted(500, 60, 600), 0);
        assert_eq!(evicted(500, 59, 600), 3);
    }

    #[test]
    fn a_full_disk_leaves_the_cache_its_floor() {
        assert_eq!(evicted(50, 0, 5000), 0);
        assert_eq!(evicted(60, 0, 5000), 4); // to 80% of 50
    }
}
