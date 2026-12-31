//! Keeps the cache below its size limit, and the disk from being full.
//!
//! The least recently used entries go from the index, and then the store frees the chunks that
//! no entry needs. Before an eviction comes a collection that evicts nothing, at most once an
//! hour. If not, data that is garbage already would count, and when collections fail again and
//! again the cache would become empty.
//!
//! A cache well over its size limit, with entries that are larger than the limit, has no such
//! first collection: puts stop below the limit, so a lower limit brought it there, and not
//! garbage. On a large store this first collection takes long. But after a collection that did
//! not come to its end, also before a restart, the data of the entries that it removed can still
//! be on the disk, so a collection comes first then.

use crate::commit::{IndexWrites, Lazy, commit_pending_locked};
use crate::engine::{Counters, add, blocking};
use crate::room::{Room, is_well_over, start_of_eviction};
use futures_util::future::select;
use slicecache_api::{
    ActionCache, ChunkStore, Clock, Entry, EntryKey, Error, EvictionPolicy, Result, Root, Volume,
};
use std::collections::{HashMap, HashSet};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The time between two looks at the size. It is also the most that a crash loses of the order
/// of use.
pub const CHECK_EVERY: Duration = Duration::from_secs(60);

/// A put that fills the cache starts a check at once, but two checks have at least this time
/// between them.
const CHECK_GAP: Duration = Duration::from_secs(5);

/// An entry that was used in this time is in use, and no put can take its place.
pub const KEEP_FOR: Duration = Duration::from_secs(60 * 60);

/// After an eviction that did not make the disk more free, the time in which only the size limit
/// counts. On macOS, snapshots can hold deleted data, and the cache must not empty itself for
/// space that it cannot give.
pub const BLIND_FOR: Duration = Duration::from_secs(60 * 60);

/// How large the cache may be, before the rule that the disk keeps free space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeLimit {
    /// This many bytes. `u64::MAX` is no limit.
    Fixed(u64),
    /// `percent` of the disk space that the cache can have, which is what it uses and what is
    /// free, but at least `min` and at most `max`. It follows the disk.
    FreeShare { percent: u64, min: u64, max: u64 },
}

impl SizeLimit {
    pub fn bytes(&self, used: u64, volume: &Volume) -> u64 {
        match *self {
            SizeLimit::Fixed(bytes) => bytes,
            SizeLimit::FreeShare { percent, min, max } => {
                let space = u128::from(used) + u128::from(volume.free);
                let share = space * u128::from(percent) / 100;
                u64::try_from(share).unwrap_or(u64::MAX).max(min).min(max)
            }
        }
    }
}

/// Keeps the cache below its size limit, and the disk from being full. Over the limit it evicts
/// down to 80%, so that the next build does not need it again at once.
pub struct LruLimit {
    pub size: SizeLimit,
    /// The disk must have this much free space, or a tenth of its size if that is less. If not,
    /// the cache gets smaller.
    pub free_bytes: u64,
    /// The cache may always use this much. Other programs can have filled the disk, and then an
    /// empty cache does not help.
    pub floor_bytes: u64,
}

impl EvictionPolicy for LruLimit {
    fn limit(&self, used: u64, volume: &Volume) -> u64 {
        let size_limit = self.size_limit(used, volume);
        size_limit.min(self.disk_limit(used, volume))
    }

    fn size_limit(&self, used: u64, volume: &Volume) -> u64 {
        self.size.bytes(used, volume)
    }

    fn disk_limit(&self, used: u64, volume: &Volume) -> u64 {
        let keep_free = self.free_bytes.min(volume.total / 10);
        let room = used.saturating_add(volume.free).saturating_sub(keep_free);
        room.max(self.floor_bytes)
    }

    /// The estimate is that each byte of an entry needs the same disk space. When it is wrong,
    /// the cache is still too large and more entries go.
    fn evict(&self, lens: &[u64], used: u64, limit: u64) -> usize {
        let mut left: u128 = lens.iter().map(|len| u128::from(*len)).sum();
        let wanted = left * u128::from(limit) * 4 / 5 / u128::from(used.max(1));
        let too_much = lens.iter().take_while(|len| {
            let over = left > wanted;
            left -= u128::from(**len);
            over
        });
        too_much.count()
    }
}

/// When entries were used.
#[derive(Default)]
pub(crate) struct Uses(Mutex<UseState>);

#[derive(Default)]
struct UseState {
    /// The uses that the index does not know yet, in their order. A get must not wait for a disk
    /// write.
    unsaved: Vec<EntryKey>,
    /// The entries that were used in the last [`KEEP_FOR`], and some older ones.
    recent: HashMap<EntryKey, Duration>,
}

impl Uses {
    pub(crate) fn hit(&self, key: &EntryKey, now: Duration) {
        let mut state = self.0.lock().unwrap();
        state.unsaved.push(key.clone());
        state.recent.insert(key.clone(), now);
    }

    /// The index notes the use itself.
    pub(crate) fn stored(&self, key: &EntryKey, now: Duration) {
        self.0.lock().unwrap().recent.insert(key.clone(), now);
    }

    fn save(&self, index: &dyn ActionCache) -> Result<()> {
        let keys = std::mem::take(&mut self.0.lock().unwrap().unsaved);
        if keys.is_empty() {
            return Ok(());
        }
        index.touch(&keys)
    }

    /// How many entries from the first one on were not used in the last [`KEEP_FOR`].
    fn not_recent(&self, entries: &[(EntryKey, Entry)], now: Duration) -> usize {
        let mut state = self.0.lock().unwrap();
        state.recent.retain(|_, used| now - *used < KEEP_FOR);
        let old = entries
            .iter()
            .take_while(|(key, _)| !state.recent.contains_key(key));
        old.count()
    }
}

#[derive(Clone)]
pub(crate) struct Evictor {
    pub policy: Arc<dyn EvictionPolicy>,
    pub store: Arc<dyn ChunkStore>,
    pub index: Arc<dyn ActionCache>,
    pub clock: Arc<dyn Clock>,
    pub writes: Arc<IndexWrites>,
    /// The pending puts of lazy mode. `None` in immediate mode.
    pub lazy: Option<Arc<Lazy>>,
    pub room: Arc<Room>,
    pub uses: Arc<Uses>,
    pub stopping: Arc<AtomicBool>,
    pub counters: Arc<Counters>,
    /// The last collection that came to its end.
    pub collected: Arc<Mutex<Option<Duration>>>,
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

#[derive(Clone, Copy)]
struct Usage {
    used: u64,
    volume: Volume,
    limit: u64,
    refused: bool,
}

impl Usage {
    fn is_near_the_limit(&self) -> bool {
        self.used > start_of_eviction(self.limit, self.refused)
    }
}

impl Evictor {
    pub(crate) async fn run(self) {
        let this = AtEnd(self);
        let clock = this.0.clock.clone();
        // Until this time the free space does not count.
        let mut blind_until = Duration::ZERO;
        loop {
            let next_check = clock.sleep(CHECK_EVERY);
            clock.sleep(CHECK_GAP).await;
            select(next_check, pin!(this.0.room.wake.notified())).await;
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
        let refused = self.room.take_refused();
        let before = self.usage(blind, refused)?;
        if !before.is_near_the_limit() {
            return Ok(true);
        }
        let last = *self.collected.lock().unwrap();
        let has_garbage = last.is_none_or(|last| self.clock.now() - last >= KEEP_FOR);
        let mut now = before;
        if has_garbage && !self.is_over_a_lower_limit(before)? {
            self.collect(None)?;
            now = self.usage(blind, refused)?;
        }
        if now.is_near_the_limit() {
            if self.stopping.load(SeqCst) {
                return Err(Error::Unavailable("the cache stops".into()));
            }
            if self.to_evict(&self.index.by_last_use()?, now) > 0 {
                self.collect(Some(now))?;
            } else if !has_garbage {
                return Ok(true); // all that it holds is in use
            }
        }
        let without_pressure = Usage {
            limit: self.policy.size_limit(before.used, &before.volume),
            ..before
        };
        if without_pressure.is_near_the_limit() {
            return Ok(true);
        }
        let after = self.usage(blind, refused)?;
        let given = before.used.saturating_sub(after.used);
        let seen = after.volume.free.saturating_sub(before.volume.free);
        Ok(given == 0 || seen > given / 2)
    }

    /// Well over the size limit, with entries that alone are larger than it. A first collection
    /// cannot bring such a cache below the limit. When the entries are smaller than the limit,
    /// garbage brought the cache there.
    fn is_over_a_lower_limit(&self, now: Usage) -> Result<bool> {
        let size_limit = self.policy.size_limit(now.used, &now.volume);
        Ok(is_well_over(now.used, size_limit)
            && self.index.totals()?.entry_bytes > size_limit
            && !self.index.collection_did_not_end()?)
    }

    fn usage(&self, blind: bool, refused: bool) -> Result<Usage> {
        let (used, volume) = self.room.measure()?;
        let limit = match blind {
            true => self.policy.size_limit(used, &volume),
            false => self.policy.limit(used, &volume),
        };
        Ok(Usage {
            used,
            volume,
            limit,
            refused,
        })
    }

    /// How many of the entries must go. Those in use stay: a build that needs more space than the
    /// limit would remove its own entries, and the next build would find none of them. But well
    /// over the limit, where only other programs or a new limit bring the cache, all can go.
    fn to_evict(&self, entries: &[(EntryKey, Entry)], now: Usage) -> usize {
        let lens: Vec<u64> = entries.iter().map(|(_, entry)| entry.len).collect();
        let count = self.policy.evict(&lens, now.used, now.limit);
        if is_well_over(now.used, now.limit) {
            return count;
        }
        count.min(self.uses.not_recent(entries, self.clock.now()))
    }

    /// Free what no entry needs. With `evict`, entries go first.
    fn collect(&self, evict: Option<Usage>) -> Result<()> {
        *self.collected.lock().unwrap() = None;
        self.index.note_collection(true)?;
        let (collection, kept, evicted, writes) = self.writes.between_puts(|| {
            // The reopen of the collection drops the blobs that have no sync. Under the same
            // lock, each pending put gets its sync and index entry first. When that fails, no
            // collection runs, so that the next batch can still commit them.
            if let Some(lazy) = &self.lazy {
                commit_pending_locked(&*self.store, &*self.index, &self.writes, lazy)?;
            }
            let collection = self.store.begin_collect()?;
            self.uses.save(&*self.index)?;
            let mut old = self.index.by_last_use()?;
            let count = evict.map_or(0, |now| self.to_evict(&old, now));
            let kept = old.split_off(count);
            if !old.is_empty() {
                self.index.remove_many(&old)?;
            }
            Ok((collection, kept, count, self.writes.ended()))
        })?;
        add(&self.counters.evicted, evicted as u64);

        let live: HashSet<Root> = kept.iter().map(|(_, entry)| entry.root).collect();
        let live: Vec<Root> = live.into_iter().collect();
        let held = self.room.for_collection();
        let broken = collection.run(&live, held.bytes, &self.stopping)?;
        drop(held);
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
        *self.collected.lock().unwrap() = Some(self.clock.now());
        if let Err(e) = self.index.note_collection(false) {
            // It costs only a collection that evicts nothing before the next eviction.
            tracing::warn!("the end of the collection is not noted: {e}");
        }
        tracing::info!("the cache was collected, and {evicted} old entries are removed");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: LruLimit = LruLimit {
        size: SizeLimit::Fixed(1000),
        free_bytes: 100,
        floor_bytes: 50,
    };

    /// How many of ten equal entries go.
    fn evicted(used: u64, free: u64, total: u64) -> usize {
        let limit = POLICY.limit(used, &Volume { free, total });
        POLICY.evict(&[7; 10], used, limit)
    }

    #[test]
    fn the_stricter_of_the_two_limits_counts() {
        assert_eq!(evicted(800, 5000, 9000), 0);
        assert_eq!(evicted(1000, 100, 5000), 2); // to 800
        assert_eq!(evicted(2000, 5000, 9000), 6); // to 800
        assert_eq!(evicted(500, 99, 5000), 3); // to 80% of 499
        assert_eq!(evicted(500, 0, 5000), 4); // to 80% of 400
    }

    #[test]
    fn a_small_disk_needs_a_tenth_free() {
        assert_eq!(evicted(500, 600, 600), 0);
        assert_eq!(evicted(500, 59, 600), 3); // to 80% of 499
    }

    #[test]
    fn a_full_disk_leaves_the_cache_its_floor() {
        assert_eq!(evicted(40, 0, 5000), 0);
        assert_eq!(evicted(60, 0, 5000), 4); // to 80% of 50
    }

    /// A quarter of the space that the cache can have, from 100 to 2000.
    const AUTO: SizeLimit = SizeLimit::FreeShare {
        percent: 25,
        min: 100,
        max: 2000,
    };

    fn auto(used: u64, free: u64) -> u64 {
        AUTO.bytes(
            used,
            &Volume {
                free,
                total: 100_000,
            },
        )
    }

    #[test]
    fn an_auto_limit_is_a_share_of_the_space_that_the_cache_can_have() {
        assert_eq!(auto(1000, 3000), 1000); // mid disk: 25% of 4000
        assert_eq!(auto(0, 4000), 1000);
    }

    #[test]
    fn an_auto_limit_has_a_minimum_on_a_small_disk() {
        assert_eq!(auto(100, 100), 100); // 25% is 50
        assert_eq!(auto(0, 0), 100);
    }

    #[test]
    fn an_auto_limit_has_a_maximum_on_a_large_disk() {
        assert_eq!(auto(1000, 100_000), 2000); // 25% is 25250
        assert_eq!(auto(u64::MAX, u64::MAX), 2000);
    }

    #[test]
    fn an_auto_limit_follows_the_disk() {
        assert_eq!(auto(1000, 3000), 1000);
        assert_eq!(auto(1000, 5000), 1500);
        assert_eq!(auto(1000, 1000), 500);
    }

    #[test]
    fn a_fixed_limit_ignores_the_disk() {
        let fixed = SizeLimit::Fixed(1000);
        for (used, free) in [(0, 0), (100, 100), (1000, 100_000), (u64::MAX, u64::MAX)] {
            assert_eq!(
                fixed.bytes(
                    used,
                    &Volume {
                        free,
                        total: u64::MAX
                    }
                ),
                1000
            );
        }
    }

    #[test]
    fn the_disk_keeps_its_free_space_also_with_an_auto_limit() {
        let policy = LruLimit {
            size: AUTO,
            ..POLICY
        };
        let volume = Volume {
            free: 100,
            total: 5000,
        };
        // The auto limit is its minimum, 100, but the disk must keep 100 free.
        assert_eq!(policy.size_limit(50, &volume), 100);
        assert_eq!(policy.limit(50, &volume), 50);
        let volume = Volume {
            free: 10_000,
            total: 20_000,
        };
        assert_eq!(policy.limit(1000, &volume), 2000);
    }
}
