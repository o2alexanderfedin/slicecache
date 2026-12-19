---
phase: 02-local-cache-daemon
plan: 03
subsystem: store
tags: [rust, slicefs, redb, durability, lease, reopen, on-disk-format, contract-tests]
status: complete

requires:
  - phase: 02-local-cache-daemon
    provides: "02-01: StoreFolder, SliceStore, RedbIndex and the daemon test harness; 02-02: GroupCommit with epochs, the maintenance loop, VirtualClock, MemStore and MemIndex"
provides:
  - "store.json (format 1): format, hash and zstd level; a foreign folder or another version is refused and not changed"
  - "FastCdcChunker::new for any profile up to 32 KiB"
  - "SliceStore with epochs, lease renewal on the injected clock and reopen"
  - "SliceClock: one clock drives the engine and SliceFS"
  - "RedbIndex that opens its file again after an I/O error"
  - "slicecache_core::contract: check_chunk_store and check_action_cache"
  - "Damage tests on the real daemon"
affects: [02-04, phase-02.1, phase-03, phase-04]

actuals:
  tokens: 18277
  tasks: 3
  commits: 4

plan_head_before: a58c8a47589464d599fb7409b103336d645282d0
plan_head_after: eefb796fca26a314886b39b2f7bbc182e736694b

tech-stack:
  added: [storage-engine v2.7.0 (same SliceFS repository and tag as chunk-store), "direct use of serde and serde_json, which were in Cargo.lock already"]
  patterns:
    - "A writer and a reader keep the Arc of the store handle that they began with"
    - "A test puts a call at one place of the code with a #[cfg(test)] hook, not with time"
    - "One contract check runs on the in-memory part and on the real part"

key-files:
  created:
    - crates/slicecache-store-slicefs/src/clock.rs
    - crates/slicecache-store-slicefs/tests/common/mod.rs
    - crates/slicecache-store-slicefs/tests/folder.rs
    - crates/slicecache-store-slicefs/tests/store.rs
    - crates/slicecache-store-slicefs/tests/reopen.rs
    - crates/slicecache-core/src/contract.rs
    - crates/slicecache-core/tests/contract.rs
    - crates/slicecache-index-redb/tests/contract.rs
    - crates/slicecache/tests/damage.rs
  modified:
    - Cargo.lock
    - crates/slicecache-store-slicefs/Cargo.toml
    - crates/slicecache-store-slicefs/src/lib.rs
    - crates/slicecache-store-slicefs/src/folder.rs
    - crates/slicecache-store-slicefs/src/chunker.rs
    - crates/slicecache-index-redb/Cargo.toml
    - crates/slicecache-index-redb/src/lib.rs
    - crates/slicecache-core/src/lib.rs
    - crates/slicecache/src/daemon.rs

key-decisions:
  - "A sync counts only when its store handle is still in use after the flush; the lock of a reopen is held from the pack list to the swap"
  - "Each error of a write, sync or renewal makes the store open again on the next write or maintenance run; each damaged root does it at most one time"
  - "store.json is format 1; a folder with other files and no header is refused, so a store made before this plan must be deleted"

requirements-completed: [CORE-03, CORE-05, CORE-06]

duration: 25 min
completed: 2026-12-18
---

# Phase 2 Plan 03: Robust SliceFS Store and Index Summary

**The daemon now goes on after a lost lease, a failed disk sync or an I/O error of the index, and it never acknowledges a put whose data a reopen lost. A header file keeps slicecache out of folders that are not its own.**

## Commits

| Task | Commit | Content |
|------|--------|---------|
| 1 | `f2c3072` | `store.json`, refusal of foreign and other-version folders, chunk sizes |
| 2 | `1ee0411` | `SliceClock`, epochs, lease renewal, reopen |
| 3 | `12c3f56` | Reopen of the index, contract checks, damage tests on the real daemon |
| 2 (comment) | `eefb796` | Why the old store handle lives longer than the lock of a reopen |

## Verify results

| Check | Result |
|-------|--------|
| Task 1: store crate, then `--test daemon` | folder 6, store 5, daemon 13 passed |
| Task 2: store crate | lib 4, reopen 8, folder 6, store 5 passed; `--lib a_reopen` 2 passed |
| Task 3: architecture, clippy `-D warnings`, `cargo test --workspace --locked` | all clean; 144 passed, 0 failed (daemon 13, damage 3, core lib 15 + contract 2 + engine 25, index lib 3 + contract 2, store lib 4 + folder 6 + reopen 8 + store 7, `slicecache-measure` 56) |
| `follows_the_contract` | 4 tests passed |
| `grep` and `cargo tree` criteria | as expected |
| Repeated runs | store lib and reopen 20 of 20; the four changed crates 3 of 3 (88 tests each) |
| New packages in `Cargo.lock` | none |
| Daemon processes and test folders in `/tmp` after the tests | none |

CI itself did not run, because the branch is not pushed.

## Can the tests fail?

The code was broken on purpose and then restored.

| Break | What fails |
|-------|-----------|
| **No check of the current handle after the flush** | `a_reopen_during_a_flush_fails_the_put` |
| **Write lock released between the pack list and the swap** | `the_lock_is_held_from_the_pack_list_to_the_swap` |
| **Reopen on every damaged read** | `a_lasting_damage_opens_the_store_again_only_one_time` |
| The epoch does not grow | six tests, among them `a_blob_of_the_old_epoch_is_not_covered_by_a_new_sync` |
| A write error does not lead to a reopen | four tests, among them `a_failed_sync_opens_the_store_again` |
| A damaged read does not lead to a reopen | `a_lasting_damage_...`, `a_pack_that_is_cut_short_is_healed_by_the_next_put` |
| SliceFS keeps the system clock | `slicefs_reads_the_injected_clock` |
| Lock file made before the header check | four folder tests |
| No check for foreign files, no chunk limit, fixed zstd level | one named test each |
| The index does not drop the old `Database`, or opens the new one before the drop | all three I/O error tests |
| Namespace ignored in the index, chunk window cut too early, wrong epoch in `MemStore` | the contract test of that part |

## Memory of the daemon

The cause is in SliceFS and in the macOS allocator, so no code was changed.

- **Live memory: about 100 MiB, and it does not follow the entry size.** It was 99 MiB with 300 MB stored and 101 MiB with 1300 MB stored.
- **94 MiB of it are pack buffers of the SliceFS writer** (`Writer::store_in`, seen with `malloc_history` after a put and a get of 100 MB). A pack has up to 32 MiB. The writer holds the open pack, up to two packs in upload, and keeps one free buffer for the next pack. The limits are `pack_bytes` and `seals_in_flight` in `Tuning`.
- **The rest of the resident set is memory that is free already.** After a get of 1000 MB the resident set was 155 to 159 MiB, but the physical footprint was 103 MiB. The allocator keeps freed pages, and the kernel takes them back when it needs them.
- Our own code holds at most one window of 1 MiB for each open get and 256 KiB for each open put.

If 100 MiB is too much, `ChunkStore::open_tuned` shows the way: a smaller `pack_bytes`. It gives more pack files. That is a choice for the owner.

## Deviations from Plan

**1. [Test] One more hook and one more test.** No test of the plan fails when the write lock is released between the pack list and the swap. The test `the_lock_is_held_from_the_pack_list_to_the_swap` uses a second `#[cfg(test)]` hook, `before_swap`, and fails for exactly this.

**2. [Interface] `stale` is a `Mutex<Option<Error>>`, not an `AtomicBool`.** The log line of a reopen must have its reason, so the handle keeps the first error.

**3. [Rule] A damaged read through a handle that is stale already is not noted in the set of damaged roots.** An old reader would else use up the one reopen of its root, and the new handle would never be opened again for it.

**4. [Test] `sizes_that_fastcdc_cannot_cut_are_refused`** is a test for `FastCdcChunker::new` that the plan does not list.

**5. [Dependencies] `futures-util` is a dev-dependency, and `tracing` is a dependency of `slicecache-store-slicefs`.** The plan asks for the log line but does not name the crate. Both were in `Cargo.lock`.

**6. [TDD] Each task is one commit.** The tests use new functions, so a commit with the tests alone does not compile. The table of breaks above takes the place of a failing first run.

No Rule 4 change, no new package, no auth gate, no stub.

## Limits that stay (for the owner)

- **One changed byte in the data of a pack** makes each entry with that chunk a lasting miss. SliceFS takes a new put as a duplicate of the damaged chunk, also after a reopen. The answer is never wrong. The repair belongs in SliceFS.
- **A pack that somebody deletes while the daemon has its file open** can be read until the store opens again. Until then a new put of the same bytes is acknowledged but not stored, so it is a miss after the next opening. This was seen in a small trial on SliceFS. It needs a person who deletes files below a running daemon, so no code handles it.
- Both are in the module doc of `SliceStore`.

## For the next plans

- **02-04:** `daemon.rs` makes the one `SystemClock` first and gives it to `SliceStore::open(folder, clock)` and to the engine.
- **02-04:** A store folder without `store.json` is refused when it has other files. So a config file or a log must not go into the store folder before the first start. After the first start other files do no harm.
- **02-04:** A store that was made before this plan has no header and is refused. Delete it.
- **Phase 2.1:** SliceFS gives the lease back when a handle is dropped. Only a killed daemon leaves its lease file in `chunks/lease`. Such a lease counts as dead after 15 minutes without a change, so the collector must be planned with that.
- **Phase 2.1:** After a lost lease a flush can still succeed until the next renewal. This is safe only as long as no collector runs.
- **Phase 2.1:** A reopen makes each put that is open at that moment an error.
- **Phase 2.1:** An old reader or writer keeps the old handle and its buffers alive, so memory can double for that time. When the last one ends, SliceFS flushes the old handle on that thread. This can be an async thread, for about 100 ms.
- **All:** While the disk is full each get is a miss, because redb cannot open its file again without a write.

## Self-Check: PASSED

All files of the list exist, and all commits of the table are in the branch.
