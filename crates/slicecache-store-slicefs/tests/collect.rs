//! Collections on a real SliceFS store. Each store is opened again first, so that its data is of
//! an earlier process: the store keeps the data of its own writer in any case.

mod common;

use common::{Opened, Sandbox, files, open, put, read, xorshift};
use futures_util::FutureExt;
use slicecache_api::{Blob, ChunkStore, Clock, Error, Result, Root};
use slicecache_core::VirtualClock;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

const MIB: usize = 1024 * 1024;
/// Enough space for all copies.
const ROOM: u64 = u64::MAX;

/// Moves the clock until it is dropped, and only while somebody sleeps. So the time that passes is
/// the time that the collector waits.
struct Ticking(Arc<AtomicBool>, Option<std::thread::JoinHandle<()>>);

fn tick(clock: &Arc<VirtualClock>) -> Ticking {
    let (ended, clock) = (Arc::new(AtomicBool::new(false)), clock.clone());
    let end = ended.clone();
    let thread = std::thread::spawn(move || {
        while !end.load(SeqCst) {
            if clock.pending(1).now_or_never().is_some() {
                clock.advance(Duration::from_secs(1));
            }
            std::thread::yield_now();
        }
    });
    Ticking(ended, Some(thread))
}

impl Drop for Ticking {
    fn drop(&mut self) {
        self.0.store(true, SeqCst);
        self.1.take().unwrap().join().unwrap();
    }
}

fn not_stopped() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

fn collect(opened: &Opened, live: &[&Blob]) -> Result<Vec<Root>> {
    let _ticking = tick(&opened.clock);
    let live: Vec<Root> = live.iter().map(|blob| blob.root).collect();
    opened
        .store
        .begin_collect()?
        .run(&live, ROOM, &not_stopped())
}

/// Store the blobs and open the store again.
fn filled<const N: usize>(sandbox: &Sandbox, blobs: [&[u8]; N]) -> (Opened, [Blob; N]) {
    let opened = open(sandbox);
    let blobs = blobs.map(|bytes| put(&*opened.store, bytes).unwrap());
    opened.store.sync().unwrap();
    drop(opened);
    (open(sandbox), blobs)
}

fn same(opened: &Opened, blob: &Blob, bytes: &[u8]) {
    assert!(read(&*opened.store, &blob.root).unwrap() == bytes);
}

#[test]
fn only_the_data_that_no_live_blob_needs_is_freed() {
    let sandbox = Sandbox::new();
    let (shared, own) = (xorshift(1, 4 * MIB), xorshift(2, 8 * MIB));
    let a = [&shared[..], &xorshift(3, MIB)].concat();
    let b = [&shared[..], &own].concat();
    let c = xorshift(4, 3 * MIB);
    let (opened, [blob_a, blob_b, blob_c]) = filled(&sandbox, [&a, &b, &c]);
    let before = opened.store.disk_bytes().unwrap();

    assert_eq!(collect(&opened, &[&blob_a, &blob_c]), Ok(vec![]));
    let freed = before - opened.store.disk_bytes().unwrap();
    assert!((7 * MIB as u64..9 * MIB as u64).contains(&freed), "{freed}");
    same(&opened, &blob_a, &a);
    same(&opened, &blob_c, &c);
    assert_eq!(read(&*opened.store, &blob_b.root), Err(Error::Missing));

    // A chunk that is gone is stored again, and not taken as a duplicate.
    let again = put(&*opened.store, &b).unwrap();
    opened.store.sync().unwrap();
    assert_eq!(again.root, blob_b.root);
    same(&opened, &again, &b);

    drop(opened);
    let opened = open(&sandbox);
    for (blob, bytes) in [(&blob_a, &a), (&blob_b, &b), (&blob_c, &c)] {
        same(&opened, blob, bytes);
    }
}

/// A put finds the chunks of a blob that is not live any more, so they must stay.
#[test]
fn a_put_after_the_begin_stays_also_when_it_shares_dead_chunks() {
    let sandbox = Sandbox::new();
    let (old, live) = (xorshift(1, 4 * MIB), xorshift(2, 4 * MIB));
    let (opened, [blob, live_blob]) = filled(&sandbox, [&old, &live]);
    let collection = opened.store.begin_collect().unwrap();
    let again = put(&*opened.store, &old).unwrap();
    let new = put(&*opened.store, b"new").unwrap();
    assert_eq!(
        (again.root, opened.store.sync()),
        (blob.root, Ok(again.epoch))
    );
    {
        let _ticking = tick(&opened.clock);
        collection
            .run(&[live_blob.root], ROOM, &not_stopped())
            .unwrap();
    }
    for _ in 0..2 {
        same(&opened, &again, &old);
        same(&opened, &new, b"new");
        // The index has them now, so the next collection gets them in its list.
        collect(&opened, &[&again, &new]).unwrap();
    }
}

#[test]
fn a_put_that_began_before_the_collection_is_not_acknowledged() {
    let sandbox = Sandbox::new();
    let (opened, []) = filled(&sandbox, []);
    let before = put(&*opened.store, b"before").unwrap();
    opened.store.begin_collect().unwrap();
    assert_ne!(opened.store.sync().unwrap(), before.epoch);
}

/// Other threads read and write all the time, as a build does.
#[test]
fn reads_and_puts_go_on_during_a_collection() {
    let sandbox = Sandbox::new();
    let bytes: Vec<_> = (1..=12).map(|seed| xorshift(seed, 2 * MIB)).collect();
    let all: [&[u8]; 12] = std::array::from_fn(|i| &bytes[i][..]);
    let (opened, blobs) = filled(&sandbox, all);
    let live = [&blobs[0], &blobs[5], &blobs[11]];
    let ended = AtomicBool::new(false);
    let collection = opened.store.begin_collect().unwrap();
    std::thread::scope(|threads| {
        let reads = threads.spawn(|| {
            while !ended.load(SeqCst) {
                for i in [0, 5, 11] {
                    same(&opened, &blobs[i], &bytes[i]);
                }
            }
        });
        let puts = threads.spawn(|| {
            let mut done = Vec::new();
            for i in (1..=4).cycle() {
                if ended.load(SeqCst) {
                    return done;
                }
                done.push((put(&*opened.store, &bytes[i]).unwrap(), i));
                opened.store.sync().unwrap();
            }
            done
        });
        {
            let _ticking = tick(&opened.clock);
            let roots = live.map(|blob| blob.root);
            assert_eq!(collection.run(&roots, ROOM, &not_stopped()), Ok(vec![]));
        }
        ended.store(true, SeqCst);
        reads.join().unwrap();
        for (blob, i) in puts.join().unwrap() {
            same(&opened, &blob, &bytes[i]);
        }
    });
}

#[test]
fn a_broken_blob_is_reported_and_the_others_are_collected() {
    let sandbox = Sandbox::new();
    let opened = open(&sandbox);
    let lost = put(&*opened.store, &xorshift(1, 2 * MIB)).unwrap();
    opened.store.sync().unwrap();
    for pack in files(&sandbox.store().join("chunks/pack")) {
        std::fs::remove_file(pack).unwrap();
    }
    drop(opened);
    let (good, dead) = (xorshift(2, 2 * MIB), xorshift(3, 6 * MIB));
    let (opened, [blob, _]) = filled(&sandbox, [&good, &dead]);
    let before = opened.store.disk_bytes().unwrap();
    assert_eq!(collect(&opened, &[&lost, &blob]), Ok(vec![lost.root]));
    assert!(opened.store.disk_bytes().unwrap() < before - 5 * MIB as u64);
    same(&opened, &blob, &good);
}

#[test]
fn a_collection_that_is_stopped_hurts_nothing_and_the_next_one_works() {
    let sandbox = Sandbox::new();
    let (good, dead) = (xorshift(1, 2 * MIB), xorshift(2, 6 * MIB));
    let (opened, [blob, _]) = filled(&sandbox, [&good, &dead]);
    let before = opened.store.disk_bytes().unwrap();
    {
        let _ticking = tick(&opened.clock);
        let stopped = Arc::new(AtomicBool::new(true));
        let collection = opened.store.begin_collect().unwrap();
        collection.run(&[blob.root], ROOM, &stopped).unwrap_err();
    }
    same(&opened, &blob, &good);
    collect(&opened, &[&blob]).unwrap();
    assert!(opened.store.disk_bytes().unwrap() < before - 5 * MIB as u64);
    same(&opened, &blob, &good);
}

/// A killed process leaves its lease. With it, the collector waits 15 minutes.
#[test]
fn a_collection_does_not_wait_for_a_killed_process() {
    let sandbox = Sandbox::new();
    let opened = open(&sandbox);
    let blob = put(&*opened.store, b"bytes").unwrap();
    opened.store.sync().unwrap();
    std::mem::forget(opened.store.clone()); // no drop, so the lease stays
    drop(opened);
    let opened = open(&sandbox);
    collect(&opened, &[&blob]).unwrap();
    let waited = opened.clock.now();
    assert!(waited < Duration::from_secs(60), "{waited:?}");
    same(&opened, &blob, b"bytes");
}

/// The state of a killed collection stays too. With it, the next collector waits 15 minutes.
#[test]
fn a_collection_does_not_wait_for_a_killed_collection() {
    let sandbox = Sandbox::new();
    let (good, dead) = (xorshift(1, 2 * MIB), xorshift(2, 6 * MIB));
    let (opened, [blob, _]) = filled(&sandbox, [&good, &dead]);
    let killed = Sandbox::new();
    std::thread::scope(|threads| {
        let collection = opened.store.begin_collect().unwrap();
        let roots = [blob.root];
        let run = threads.spawn(move || collection.run(&roots, ROOM, &not_stopped()));
        // Its first sleep is in a round. What is on disk now is what a kill leaves.
        while opened.clock.pending(1).now_or_never().is_none() {
            std::thread::yield_now();
        }
        copy(&sandbox.store(), &killed.store());
        let _ticking = tick(&opened.clock);
        run.join().unwrap().unwrap();
    });

    let opened = open(&killed);
    let before = opened.store.disk_bytes().unwrap();
    assert_eq!(collect(&opened, &[&blob]), Ok(vec![]));
    let waited = opened.clock.now();
    assert!(waited < Duration::from_secs(60), "{waited:?}");
    assert!(opened.store.disk_bytes().unwrap() < before - 5 * MIB as u64);
    same(&opened, &blob, &good);
}

/// A copy with the same modes and dates. It starts no `cp`: until a new process runs its program,
/// it also holds the locks of the stores of the other tests.
fn copy(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            copy(&entry.path(), &to.join(entry.file_name()));
        }
    } else {
        std::fs::copy(from, to).unwrap();
        let modified = from.metadata().unwrap().modified().unwrap();
        File::open(to).unwrap().set_modified(modified).unwrap();
    }
    std::fs::set_permissions(to, from.metadata().unwrap().permissions()).unwrap();
}

/// A put finds old data that a half collection wants to remove. Only the lease of the killed
/// process said that the data must stay.
#[test]
fn a_kill_during_a_collection_loses_no_put() {
    let sandbox = Sandbox::new();
    let (old, live) = (xorshift(1, 4 * MIB), xorshift(2, MIB));
    let (opened, [blob, live_blob]) = filled(&sandbox, [&old, &live]);
    let collection = opened.store.begin_collect().unwrap();
    let again = put(&*opened.store, &old).unwrap();
    opened.store.sync().unwrap();
    assert_eq!(again.root, blob.root);

    let run = std::thread::spawn(move || collection.run(&[live_blob.root], ROOM, &not_stopped()));
    let mut kills = Vec::new();
    while !run.is_finished() {
        if opened.clock.pending(1).now_or_never().is_some() {
            let killed = Sandbox::new();
            copy(&sandbox.store(), &killed.store());
            kills.push(killed);
            opened.clock.advance(Duration::from_secs(1));
        }
        std::thread::yield_now();
    }
    run.join().unwrap().unwrap();
    assert!(kills.len() > 1);
    for (i, killed) in kills.iter().enumerate() {
        let opened = open(killed);
        for (blob, bytes) in [(&again, &old), (&live_blob, &live)] {
            let read = read(&*opened.store, &blob.root);
            assert!(read.as_ref() == Ok(bytes), "kill {i}: {:?}", read.err());
        }
    }
}

/// The copies of a collection take at most the space that it was given.
#[test]
fn a_collection_with_little_room_copies_in_small_parts() {
    let sandbox = Sandbox::new();
    let opened = open(&sandbox);
    let mut live = Vec::new();
    // Each pack has one half that stays and one that goes.
    for seed in 0..40 {
        let bytes = xorshift(1000 + seed, MIB);
        live.push((put(&*opened.store, &bytes).unwrap(), bytes));
        put(&*opened.store, &xorshift(2000 + seed, MIB)).unwrap();
        opened.store.sync().unwrap();
    }
    drop(opened);
    let opened = open(&sandbox);
    let before = opened.store.disk_bytes().unwrap();
    let most = {
        let ended = AtomicBool::new(false);
        let collection = opened.store.begin_collect().unwrap();
        std::thread::scope(|threads| {
            let most = threads.spawn(|| {
                let mut most = 0;
                while !ended.load(SeqCst) {
                    most = most.max(opened.store.disk_bytes().unwrap());
                }
                most
            });
            let _ticking = tick(&opened.clock);
            let roots: Vec<Root> = live.iter().map(|(blob, _)| blob.root).collect();
            collection
                .run(&roots, 20 * MIB as u64, &not_stopped())
                .unwrap();
            ended.store(true, SeqCst);
            most.join().unwrap()
        })
    };
    assert!(most < before + 21 * MIB as u64, "{before} {most}");
    let after = opened.store.disk_bytes().unwrap();
    assert!(after < before * 6 / 10, "{before} {after}");
    for (blob, bytes) in &live {
        same(&opened, blob, bytes);
    }
}
