//! Frees the data that no entry needs, with the collector of SliceFS.
//!
//! The collector keeps what a name leads to, and what a live writer stored or found. This store
//! has no names, because its index is its own. So each collection first publishes one tag that
//! leads to all live roots.

use crate::clock::SliceClock;
use crate::{Handle, dir_store, error, is_tight, open_slicefs};
use chunk_store::file::{K_CHUNK, K_SFM, SfmRefs, sfm_refs};
use chunk_store::{ChunkStore as SliceFs, ObjectId, Options, engine};
use slicecache_api::{Clock, Collection, Error, Result, Root, Volume};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use storage::Space;
use storage_engine::{CollectOptions, Refs, Store, Writer};

/// The kind of a list of ids. SliceFS uses the kinds 0 to 11.
const K_LIST: u8 = 100;

/// The ids in one list. An object of SliceFS has at most 1 MiB.
const LIST_IDS: usize = 30_000;

/// The packs that one round can remove. The last steps of a round sync a file for each pack, and
/// a stop has to wait for them.
const ROUND_PACKS: usize = 1024;

/// The packs of a round when there is no room at all for copies. With one at a time, a collection
/// would have no end.
const NO_ROOM_PACKS: usize = 8;

fn min_packs(room: u64) -> usize {
    if room == 0 { NO_ROOM_PACKS } else { 1 }
}

/// The memory of one sort when the disk is nearly full. A sort that needs more writes a file.
const TIGHT_SORT_BYTES: usize = 64 << 20;

const MAX_ROUNDS: usize = 1000;

/// With fewer small packs than this, the collector does not join them. Each join needs disk
/// space for the copies until the old packs go.
const SMALL_PACKS: usize = 1000;

/// The number of names or leases that one look takes.
const PAGE: usize = 1000;

pub(crate) struct SliceCollection {
    pub chunks_dir: PathBuf,
    pub options: Options,
    pub clock: Arc<dyn Clock>,
    /// The handle before the collection. A read or a put can still use it.
    pub old: Weak<Handle>,
    /// The handle of the epoch that began with this collection, and those of later epochs. The
    /// lease of each one protects the puts of its epoch, so they must live until the end.
    pub opened: Arc<Handles>,
}

pub(crate) type Handles = Mutex<Vec<Arc<Handle>>>;

impl Collection for SliceCollection {
    fn run(self: Box<Self>, live: &[Root], room: u64, stop: &Arc<AtomicBool>) -> Result<Vec<Root>> {
        let (whole, broken) = self.sort(live, stop)?;

        let ended = Arc::new(AtomicBool::new(false));
        let mut store = dir_store(&self.chunks_dir).map_err(error)?;
        store.clock = Arc::new(CollectorClock {
            clock: self.clock.clone(),
            old: self.old.clone(),
            opened: self.opened.clone(),
            stop: stop.clone(),
            ended: ended.clone(),
        });
        let mut store = SliceFs::prepare(store, &self.options).map_err(error)?;

        let tag = format!("live-{:032x}", (store.ids)().map_err(unavailable)?);
        // A bare writer has no index of all chunks. The index is a file, and the disk can be full.
        let names = Writer::open_bare(&store).map_err(unavailable)?;
        let published = put_list(&names, whole).and_then(|list| {
            let commit = names.publish(&tag, list, K_LIST, b"");
            commit.map_err(unavailable)
        });
        // Also after an error, or the next collector would wait for its lease.
        let closed = names.close().map_err(unavailable);
        published?;
        closed?;
        for old in store.list_tags("", None, PAGE).map_err(unavailable)? {
            if old != tag {
                store.delete_tag(&old).map_err(unavailable)?;
            }
        }

        let mut how = CollectOptions {
            // A deleted name is never used again, so nobody needs its tombstone.
            tombstone_grace: Duration::ZERO,
            small_packs: SMALL_PACKS,
            max_packs: ROUND_PACKS,
            ..CollectOptions::default()
        };
        if is_tight(&self.chunks_dir) {
            how.sort_bytes = TIGHT_SORT_BYTES;
        }
        end_old_collection(&mut store, &how)?;
        let room = room.min(volume(&self.chunks_dir)?.free / 2);
        let fitting = fitting_packs(&self.chunks_dir, room).map_err(unavailable)?;
        if fitting >= ROUND_PACKS {
            rounds(&store, &how, room, &ended)?;
            return Ok(broken);
        }
        // First the packs that have only dead data: they go with no copy.
        let no_copies = CollectOptions {
            dead_one_of: 0,
            small_packs: usize::MAX,
            ..how.clone()
        };
        rounds(&store, &no_copies, room, &ended)?;
        how.max_packs = fitting;
        if let Err(e) = rounds(&store, &how, room, &ended) {
            if ended.load(SeqCst) {
                return Err(e);
            }
            // The disk can be too full for copies. An error here would stop each later eviction.
            tracing::warn!("a part of the dead data stays: {e}");
        }
        Ok(broken)
    }
}

/// How many packs can be copied into `room` bytes, also when they are the largest ones. At least
/// a fifth of such a pack is dead.
fn fitting_packs(chunks_dir: &Path, room: u64) -> std::io::Result<usize> {
    let mut lens = Vec::new();
    for folder in std::fs::read_dir(chunks_dir.join("pack"))? {
        for pack in std::fs::read_dir(folder?.path())? {
            lens.push(pack?.metadata()?.len());
        }
    }
    lens.sort_unstable_by(|a, b| b.cmp(a));
    let mut left = room;
    let fit = lens.iter().take_while(|len| {
        let copy = *len / 5 * 4;
        let fits = copy <= left;
        left = left.saturating_sub(copy);
        fits
    });
    let fit = fit.count();
    let packs = if fit == lens.len() { ROUND_PACKS } else { fit };
    Ok(packs.clamp(min_packs(room), ROUND_PACKS))
}

/// Collect until there is not much left to do. The copies of each round need about `room` bytes
/// at most. It gives the number of rounds.
fn rounds(store: &Store, how: &CollectOptions, room: u64, ended: &AtomicBool) -> Result<usize> {
    let mut how = how.clone();
    for done in 1..=MAX_ROUNDS {
        let round = storage_engine::collect_until(store, &ListRefs, &how, ended);
        let round = round.map_err(unavailable)?;
        tracing::info!("a collection round: {round:?}");
        // A new name makes a round skip its deletes. A round that did nearly all that it may do
        // left work for the next one.
        if round.skipped == 0 && round.packs < (how.max_packs as u64).div_ceil(2) {
            return Ok(done);
        }
        // A round that copied nothing tells nothing about the room that the copies need. With
        // no room, the next rounds would get the fewest packs, also for packs with only dead data.
        if round.copied == 0 {
            continue;
        }
        if let Some(copy) = round.copied.checked_div(round.packs) {
            // Most packs are smaller than the largest ones, and more of them is dead.
            let fit = usize::try_from(room / copy.max(1) / 2).unwrap_or(usize::MAX);
            let fit = fit.min(how.max_packs * 4);
            how.max_packs = fit.clamp(min_packs(room), ROUND_PACKS);
        }
    }
    Ok(MAX_ROUNDS)
}

impl SliceCollection {
    /// The roots that are there as a whole, and the others. One unreadable manifest would stop
    /// the collector, because it cannot know what the manifest leads to.
    fn sort(&self, live: &[Root], stop: &AtomicBool) -> Result<(Vec<ObjectId>, Vec<Root>)> {
        let (mut whole, mut broken) = (Vec::new(), Vec::new());
        let mut seen = HashSet::new();
        let handle = self.opened.lock().unwrap()[0].clone();
        for root in live {
            if stop.load(SeqCst) {
                return Err(unavailable("it was stopped"));
            }
            match is_whole(&handle.store, ObjectId(root.0), &mut seen)? {
                true => whole.push(ObjectId(root.0)),
                false => broken.push(*root),
            }
        }
        Ok((whole, broken))
    }
}

/// The store has each node and each chunk of a manifest. `seen` has the nodes that passed.
fn is_whole(store: &SliceFs, node: ObjectId, seen: &mut HashSet<ObjectId>) -> Result<bool> {
    if seen.contains(&node) {
        return Ok(true);
    }
    let data = match store.read(&node).map_err(error) {
        Ok(data) => data,
        Err(Error::Missing | Error::Damaged(_)) => return Ok(false),
        Err(e) => return Err(e),
    };
    let Ok(links) = sfm_refs(&data) else {
        return Ok(false);
    };
    for (id, kind) in links {
        let there = match kind {
            // Not `contains`: for it, an error of the disk is a chunk that is lost.
            K_CHUNK => store.try_contains(&id).map_err(error)?,
            _ => is_whole(store, id, seen)?,
        };
        if !there {
            return Ok(false);
        }
    }
    seen.insert(node);
    Ok(true)
}

/// Store a list of all `roots`: one object, or a tree of them.
fn put_list(writer: &Writer, roots: Vec<ObjectId>) -> Result<ObjectId> {
    let (mut ids, mut level) = (roots, 0);
    loop {
        // Also with no ids there is one list.
        let parts = ids.chunks(LIST_IDS).map(<[_]>::to_vec);
        let parts: Vec<_> = match ids.is_empty() {
            true => vec![Vec::new()],
            false => parts.collect(),
        };
        let lists = parts.iter().map(|part| {
            let mut data = vec![level];
            data.extend(part.iter().flat_map(|id| id.0));
            writer.put(&data).map_err(unavailable)
        });
        ids = lists.collect::<Result<_>>()?;
        if let [top] = ids[..] {
            return Ok(top);
        }
        level = 1;
    }
}

/// The links of the manifests of SliceFS, and of our lists. The first byte of a list is 0 when
/// its ids are roots of blobs, and 1 when they are lists.
struct ListRefs;

impl Refs for ListRefs {
    fn refs(&self, kind: u8, data: &[u8]) -> storage_engine::Result<Vec<(ObjectId, u8)>> {
        if kind != K_LIST {
            return SfmRefs.refs(kind, data);
        }
        let damaged = || storage_engine::Error::Corrupt("a list of roots is damaged".into());
        let (level, ids) = data.split_first().ok_or_else(damaged)?;
        let of = if *level == 0 { K_SFM } else { K_LIST };
        let (ids, []) = ids.as_chunks() else {
            return Err(damaged());
        };
        Ok(ids.iter().map(|id| (ObjectId(*id), of)).collect())
    }
}

/// End the collection of a process that was killed. The collector would wait 15 minutes, because
/// it cannot know that the other one is dead. We know it: this process has the lock of the store
/// folder. Call it when the tag of all live roots is there, or with a live writer, because this
/// can begin a round.
fn end_old_collection(store: &mut Store, how: &CollectOptions) -> Result<()> {
    let slept = Arc::new(AtomicBool::new(false));
    let skip = SkipClock {
        clock: store.clock.clone(),
        by: store.t.expire,
        slept: slept.clone(),
    };
    let clock = std::mem::replace(&mut store.clock, Arc::new(skip));
    let round = storage_engine::collect_until(store, &ListRefs, how, &slept);
    store.clock = clock;
    match round {
        Ok(_) | Err(storage_engine::Error::Stopped) => Ok(()),
        Err(e) => Err(unavailable(e)),
    }
}

/// The first sleep jumps over the wait for another collector. It also stops the round, which
/// must not wait for our own writers in this way.
struct SkipClock {
    clock: Arc<dyn storage_engine::Clock>,
    by: Duration,
    slept: Arc<AtomicBool>,
}

impl storage_engine::Clock for SkipClock {
    fn now(&self) -> Duration {
        let skipped = self.slept.load(SeqCst).then_some(self.by);
        self.clock.now() + skipped.unwrap_or_default()
    }

    fn sleep(&self, _: Duration) {
        self.slept.store(true, SeqCst);
    }
}

/// The collector sleeps while it waits for an answer of each writer, and a renewal is the
/// answer. So this renews our writers, and the collector does not have to wait for the next
/// maintenance.
struct CollectorClock {
    clock: Arc<dyn Clock>,
    old: Weak<Handle>,
    opened: Arc<Handles>,
    stop: Arc<AtomicBool>,
    /// Ends the collection: somebody asked for it, or the lease that protects the puts of this
    /// epoch is lost.
    ended: Arc<AtomicBool>,
}

impl storage_engine::Clock for CollectorClock {
    fn now(&self) -> Duration {
        if self.stop.load(SeqCst) {
            self.ended.store(true, SeqCst);
        }
        self.clock.now()
    }

    fn sleep(&self, d: Duration) {
        if let Some(old) = self.old.upgrade() {
            let _ = old.store.renew(); // the collection does not need this one
        }
        let opened = self.opened.lock().unwrap().clone();
        let lost = opened.iter().any(|handle| handle.store.renew().is_err());
        if lost || self.stop.load(SeqCst) {
            self.ended.store(true, SeqCst);
            return;
        }
        self.clock.sleep_blocking(d);
    }
}

/// A process that was killed leaves its leases, and perhaps a half collection. Call this with the
/// lock of the store folder, before the store opens: then no other process uses the store.
pub(crate) fn clean_up_after_a_kill(
    chunks_dir: &Path,
    options: &Options,
    clock: &Arc<dyn Clock>,
) -> Result<()> {
    let started = clock.now();
    let took = || clock.now().saturating_sub(started);
    if !end_old_leases(chunks_dir)? {
        return Ok(()); // a collector also has a lease
    }
    let leases = took();
    // The half collection can have a list of packs that it wants to remove. Until the list goes,
    // a store that opens does not see these packs, and entries look lost. A collector that takes
    // over drops the list. This one finds the lease of `waiting`, which is new, so it sleeps
    // before it looks at any data, and the sleep stops it.
    let waiting = open_slicefs(chunks_dir, options, clock)?;
    let opened = took();
    let mut store = dir_store(chunks_dir).map_err(error)?;
    store.clock = Arc::new(SliceClock(clock.clone()));
    let mut store = SliceFs::prepare(store, options).map_err(error)?;
    end_old_collection(&mut store, &CollectOptions::default())?;
    let ended = took();
    drop(waiting);
    let all = took();
    tracing::debug!(
        "the clean-up after a kill took {all:?}: old leases {leases:?}, open {:?}, old \
         collection {:?}, close {:?}",
        opened.saturating_sub(leases),
        ended.saturating_sub(opened),
        all.saturating_sub(ended),
    );
    Ok(())
}

/// Remove the leases of processes that were killed. The collector would wait 15 minutes for each
/// of them. False when there was none.
fn end_old_leases(chunks_dir: &Path) -> Result<bool> {
    let values = engine::dir_store(chunks_dir).map_err(error)?.values;
    let mut found = false;
    loop {
        let leases = values.list(Space::Lease, "", None, PAGE);
        let leases = leases.map_err(unavailable)?;
        found |= !leases.is_empty();
        for (key, _) in &leases {
            values.remove(Space::Lease, key).map_err(unavailable)?;
        }
        if leases.len() < PAGE {
            return Ok(found);
        }
    }
}

pub(crate) fn volume(dir: &Path) -> Result<Volume> {
    let disk = rustix::fs::statvfs(dir).map_err(unavailable)?;
    Ok(Volume {
        free: disk.f_bavail * disk.f_frsize,
        total: disk.f_blocks * disk.f_frsize,
    })
}

fn unavailable(e: impl std::fmt::Display) -> Error {
    Error::Unavailable(format!("the collection: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chunk_store::file::FileWriter;
    use storage::mem_shared::MemShared;

    /// All blob roots that the list leads to.
    fn roots(store: &SliceFs, list: ObjectId) -> Vec<ObjectId> {
        let links = ListRefs.refs(K_LIST, &store.read(&list).unwrap()).unwrap();
        let below = |(id, kind)| match kind {
            K_SFM => vec![id],
            _ => roots(store, id),
        };
        links.into_iter().flat_map(below).collect()
    }

    #[test]
    fn a_list_of_any_length_leads_to_all_roots() {
        for count in [0, 1, LIST_IDS, LIST_IDS + 1, 2 * LIST_IDS + 5] {
            let dir = tempfile::tempdir().unwrap();
            let open = || engine::dir_store(dir.path()).unwrap();
            let id = |i: usize| ObjectId(std::array::from_fn(|at| (i >> (at % 8 * 8)) as u8));
            let ids: Vec<_> = (0..count).map(id).collect();
            let writer = Writer::open_bare(&open()).unwrap();
            let list = put_list(&writer, ids.clone()).unwrap();
            writer.publish("live", list, K_LIST, b"").unwrap();
            writer.close().unwrap();
            let store = SliceFs::new(open(), Options::default()).unwrap();
            assert!(roots(&store, list) == ids, "{count} roots");
        }
    }

    #[test]
    fn a_damaged_list_is_an_error() {
        for data in [&[][..], &[0, 1], &[1; 33]] {
            assert!(ListRefs.refs(K_LIST, data).is_err(), "{data:?}");
        }
    }

    /// One round removes only a part of the packs.
    #[test]
    fn the_rounds_go_on_until_all_dead_packs_are_gone() {
        let dir = tempfile::tempdir().unwrap();
        let pack = |i: u8| {
            let store = engine::dir_store(dir.path()).unwrap();
            let store = SliceFs::new(store, Options::default()).unwrap();
            store.put(&[i]).unwrap();
            store.sync().unwrap();
        };
        (0..30).for_each(pack);
        let folders = || std::fs::read_dir(dir.path().join("pack")).unwrap();
        let files = |folder: std::io::Result<std::fs::DirEntry>| {
            let folder = std::fs::read_dir(folder.unwrap().path());
            folder.unwrap().count()
        };
        let packs = || folders().map(files).sum::<usize>();
        let before = packs();
        let store = engine::dir_store(dir.path()).unwrap();
        let how = CollectOptions {
            max_packs: 8,
            ..CollectOptions::default()
        };
        rounds(&store, &how, 0, &AtomicBool::new(false)).unwrap();
        assert!(before >= 30 && packs() < 4, "{before} {}", packs());
    }

    /// The disk is full, so there is no room for copies. The packs that have only dead data need
    /// none, so the rounds stay as large as they can be: each round looks at the whole store.
    #[test]
    fn with_no_room_the_dead_packs_go_in_rounds_of_the_most_packs() {
        let dir = tempfile::tempdir().unwrap();
        let pack = |i: u8| {
            let store = engine::dir_store(dir.path()).unwrap();
            let store = SliceFs::new(store, Options::default()).unwrap();
            store.put(&[i]).unwrap();
            store.sync().unwrap();
        };
        (0..96).for_each(pack);
        let store = engine::dir_store(dir.path()).unwrap();
        let no_copies = CollectOptions {
            dead_one_of: 0,
            small_packs: usize::MAX,
            max_packs: 48,
            ..CollectOptions::default()
        };
        let rounds = rounds(&store, &no_copies, 0, &AtomicBool::new(false)).unwrap();
        // 2 rounds of 48 packs, and one that finds no more.
        assert_eq!(rounds, 3);
    }

    /// The disk gives an error that says nothing about the data.
    #[test]
    fn an_error_of_the_disk_is_not_lost_data() {
        let mem = Arc::new(MemShared::new());
        let writer = SliceFs::on_mem(mem.clone(), Options::default()).unwrap();
        let mut file = FileWriter::new();
        file.write(&writer, &[7; 100_000]).unwrap();
        let root = file.finish(&writer).unwrap();
        writer.sync().unwrap();
        let reader = SliceFs::on_mem(mem.clone(), Options::default()).unwrap();
        let handle = Arc::new(Handle {
            store: reader,
            epoch: 1,
            stale: Mutex::default(),
        });
        let collection = SliceCollection {
            chunks_dir: PathBuf::new(),
            options: Options::default(),
            clock: slicecache_core::VirtualClock::new(),
            old: Weak::new(),
            opened: Arc::new(Mutex::new(vec![handle])),
        };
        let root = Root(root.0);
        mem.fail_reads(true);
        let failed = collection.sort(&[root], &AtomicBool::new(false));
        assert!(matches!(failed, Err(Error::Unavailable(_))), "{failed:?}");
        mem.fail_reads(false);
        let whole = collection.sort(&[root], &AtomicBool::new(false));
        assert_eq!(whole, Ok((vec![ObjectId(root.0)], vec![])));
    }
}
