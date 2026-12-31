//! The disk space that puts may still use. Each put takes its space before it writes, so a build
//! cannot push the cache over its limit.

use slicecache_api::{ActionCache, ChunkStore, Error, EvictionPolicy, Result, Volume};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::Notify;

/// The disk space of an entry besides its bytes: the index, the manifest, and the ends of files.
const ENTRY_COST: u64 = 16 * 1024;

/// The same for each byte: the tables and the lists of chunks need about 1%.
fn cost(bytes: u64) -> u64 {
    bytes.saturating_add(bytes / 32)
}

/// Over this, old entries go. It is below the limit, so that puts go on meanwhile. A put that
/// was refused needs more space than the last tenth, so then it is the size to which an eviction
/// goes.
pub(crate) fn start_of_eviction(limit: u64, refused: bool) -> u64 {
    limit / 10 * if refused { 8 } else { 9 }
}

/// Over this, a put is not stored. The rest is for what nobody counts, such as the growth of
/// the index file.
fn end_of_puts(limit: u64) -> u64 {
    limit - limit / 50
}

/// More than 5% over the limit. Puts stop below it, so only other programs that fill the disk,
/// or a lower limit, bring the cache there.
pub(crate) fn is_well_over(used: u64, limit: u64) -> bool {
    used > limit.saturating_add(limit / 20)
}

pub(crate) struct Room {
    store: Arc<dyn ChunkStore>,
    index: Arc<dyn ActionCache>,
    policy: Arc<dyn EvictionPolicy>,
    state: Mutex<State>,
    /// One measurement at a time.
    measuring: Mutex<()>,
    /// The cache is nearly full.
    pub wake: Notify,
}

#[derive(Default)]
struct State {
    limit: u64,
    /// The copies of a collection stay below this.
    copies_limit: u64,
    /// The last measurement, and all that ended puts took since it began. Chunks are shared and
    /// compressed, so the real number is lower.
    used: u64,
    /// What open puts and a collection hold.
    held: u64,
    /// What all ended puts took.
    settled: u64,
    measurements: u64,
    /// A put was not stored since the last check.
    refused: bool,
    /// The store can have data of a put that failed, and writes it with the next sync.
    has_unwritten: bool,
}

impl Room {
    pub fn new(
        store: Arc<dyn ChunkStore>,
        index: Arc<dyn ActionCache>,
        policy: Arc<dyn EvictionPolicy>,
    ) -> Arc<Self> {
        Arc::new(Room {
            store,
            index,
            policy,
            state: Mutex::default(),
            measuring: Mutex::default(),
            wake: Notify::new(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The disk space of the cache, and its disk.
    pub fn measure(&self) -> Result<(u64, Volume)> {
        let (settled, has_unwritten) = {
            let mut state = self.state();
            (state.settled, std::mem::take(&mut state.has_unwritten))
        };
        if has_unwritten && let Err(e) = self.store.sync() {
            self.state().has_unwritten = true;
            return Err(e);
        }
        let used = self.store.disk_bytes()? + self.index.totals()?.disk_bytes;
        let volume = self.store.volume()?;
        let mut state = self.state();
        state.limit = self.policy.limit(used, &volume);
        // A cache well over its size limit has no space under it. With no space, a collection
        // copies a few packs in each round, and each round looks at the whole store. So then
        // the copies can use the space that the disk gives, for the time of one round.
        let size_limit = self.policy.size_limit(used, &volume);
        state.copies_limit = match is_well_over(used, size_limit) {
            true => self.policy.disk_limit(used, &volume),
            false => state.limit,
        };
        state.used = used + (state.settled - settled);
        state.measurements += 1;
        Ok((used, volume))
    }

    /// True when a put was refused since the last call.
    pub fn take_refused(&self) -> bool {
        std::mem::take(&mut self.state().refused)
    }

    /// The space of one put.
    pub fn for_put(self: &Arc<Self>) -> Held {
        Held {
            room: self.clone(),
            len: 0,
            bytes: 0,
            is_put: true,
            is_stored: false,
        }
    }

    /// Half of the space that is left, for the copies of a collection.
    pub fn for_collection(self: &Arc<Self>) -> Held {
        let mut state = self.state();
        let taken = state.used + state.held;
        let bytes = end_of_puts(state.copies_limit).saturating_sub(taken) / 2;
        state.held += bytes;
        Held {
            room: self.clone(),
            len: 0,
            bytes,
            is_put: false,
            is_stored: false,
        }
    }

    /// Give `bytes` to a put, or the number of the measurement that has no space for them.
    fn take(&self, bytes: u64) -> std::result::Result<(), u64> {
        let mut state = self.state();
        let taken = (state.used + state.held).saturating_add(bytes);
        if taken > start_of_eviction(state.limit, false) {
            self.wake.notify_one();
        }
        if taken > end_of_puts(state.limit) {
            return Err(state.measurements);
        }
        state.held += bytes;
        Ok(())
    }
}

/// Space that nobody else can take. The drop gives it back.
pub(crate) struct Held {
    room: Arc<Room>,
    /// The bytes of the entry that it is enough for.
    len: u64,
    pub bytes: u64,
    is_put: bool,
    /// The put ended well, so all its data is on the disk.
    pub is_stored: bool,
}

impl Held {
    /// Take the space for the first `len` bytes of an entry. It blocks.
    pub fn reach(&mut self, len: u64) -> Result<()> {
        if self.bytes > 0 && len <= self.len {
            return Ok(());
        }
        let first = if self.bytes == 0 { ENTRY_COST } else { 0 };
        let bytes = cost(len.saturating_sub(self.len)).saturating_add(first);
        if let Err(old) = self.room.take(bytes) {
            // The count is too high, because it knows nothing of shared chunks.
            let one = self.room.measuring.lock();
            let _one = one.unwrap_or_else(PoisonError::into_inner);
            if self.room.state().measurements == old {
                self.room.measure()?;
            }
            if self.room.take(bytes).is_err() {
                self.room.state().refused = true;
                return Err(Error::Full);
            }
        }
        self.bytes += bytes;
        self.len = len;
        Ok(())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut state = self.room.state();
        state.held -= self.bytes;
        if self.is_put {
            // Also a put that failed can have data in the store.
            state.has_unwritten |= self.bytes > 0 && !self.is_stored;
            state.settled += self.bytes;
            state.used += self.bytes;
        }
    }
}
