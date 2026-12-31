---
status: awaiting_human_verify
trigger: "GitHub issue #159: after max_store_bytes is set below the current store size, the daemon evicts nothing and refuses every put as full (not stored (full) grows, evicted entries stays 0, bytes on disk unchanged after 1296 s). 0.5.1, 72.5 GB store, 29,060 entries, 484 GB of entry bytes (heavy dedup), 32 GiB limit."
created: 2026-12-30T00:00:00Z
updated: 2026-12-30T16:45:00Z
---

## Current Focus

bug_class: Bohrbug (deterministic logic; the trigger is a store far over a new, lower limit)

reasoning_checkpoint:
  hypothesis: "Three causes on one path, all fixed. (A) After each start, a collection that evicts nothing came before the first eviction. On a large store it takes long, and evicted stays 0 and each put is refused meanwhile. (B) Room::for_collection gave the copies of a cache over its limit room 0, also with a free disk, so SliceFS copied 8 packs a round and looked at the whole store for each round. (C) In rounds() of the SliceFS adapter, with room 0 a round that copied nothing set the next rounds to 8 packs, also for packs with only dead data."
  confirming_evidence:
    - "engine experiment: before 21 rounds and 161.1 s (first collection 19.0 s with evicted 0); after 1 round and 46.8 s, evicted at 0.6 s"
    - "direct collection on SliceFS: room 0 -> 12 rounds, room u64::MAX -> 1 round, same end size"
    - "unit test of rounds() with room 0 and 96 dead packs: 8 rounds before, 3 after"
    - "code: the evicted counter is added before the run of the evicting collection, so evicted 0 means that the first collection had not ended"
  falsification_test: "a_cache_over_a_lower_limit_evicts_in_its_first_collection (evicted 0 before), the_copies_of_a_cache_over_a_lower_limit_get_the_space_of_the_disk (rooms), with_no_room_the_dead_packs_go_in_rounds_of_the_most_packs (rounds); if a fix leaves them red, that part is not fixed"
  fix_rationale: "(A) the index keeps a durable note that a collection began and did not end, so a start can skip the first collection when the cache is well over its size limit, its entries are larger than the limit, and no collection was left open: then only the lower limit made it large. (B) the copies of a cache well over its size limit get half of the space under the disk rule. (C) a round that copied nothing does not change the size of the next round."
  blind_spots: "Not measured on a real 72.5 GB store; the time of its one round is the SliceFS copy work. A cache well over a lower limit that also has much garbage counts the garbage as entries in its first eviction (more misses only). An index of an older version has no note, so an eviction that a kill stopped before the update is not seen (more misses only, once). The report has no errors counter, so a collection that fails each time cannot be excluded."
  candidate_causes:
    - "code: the collection that evicts nothing before the first eviction (A)"
    - "code: the room of the copies taken from the size limit, not the disk (B)"
    - "code: rounds() with room 0 after a round that copied nothing (C)"
    - "data: heavy dedup makes the estimate low, so more than one eviction can be needed (not the cause of evicted 0)"
    - "environment: the time of a SliceFS round grows with the chunk references, which turns rounds into minutes"
  and_gate: "yes: the long time needs (A) or (B) AND a large store; (C) needs a full disk AND more than 512 dead packs"

coordinator_decision: "2026-12-30: make (A) with a guard that lives across a restart; test and fix the room-0 path of rounds(); measure again"
hypothesis: confirmed, see reasoning_checkpoint and Resolution
test: core, index and SliceFS adapter tests (red before, green after), mutations, engine experiment before and after
expecting: on the real machine, after a restart with max_store_bytes below the store size, evicted entries > 0 within about a minute, then the bytes on disk below the limit after one SliceFS round, and puts stored
next_action: owner checks on the real store (a copy of it, or the next limit change)

## Symptoms

expected: at start or at the first put, evict LRU entries until bytes on disk <= max_store_bytes (the policy goes to 80%), then store puts again
actual: evicted entries 0, not stored (full) 37, puts 0, bytes on disk 72.49 GB after 1296 s
errors: none reported in the issue (the errors counter is not in the report)
reproduction: store of 72.5 GB under the default limit; set max_store_bytes = 34359738368; restart the server; compile
started: seen on 0.5.1; the eviction code did not change in its logic since then

## Eliminated

- hypothesis: BLIND_FOR treats the size limit like a full disk
  evidence: shrink() returns Ok(true) when the cache is near the limit without the disk rule (without_pressure); only Ok(false) sets blind_until. With a Fixed limit that binds, blind mode never starts, and in blind mode the size limit counts anyway.
  timestamp: 2026-12-30T15:00:00Z

- hypothesis: the eviction frees room only for one new entry at a time
  evidence: the experiment evicted 39 of 60 and 385 of 600 entries in one collection
  timestamp: 2026-12-30T15:00:00Z

- hypothesis: the policy stops after one round because shared chunks keep the bytes on disk up
  evidence: later checks evicted again (385, then 417, then 424 entries) and the store went below the limit; the estimate wanted = left*limit*4/5/used can need more than one round with heavy dedup, but each round evicts more
  timestamp: 2026-12-30T15:00:00Z

## Evidence

- timestamp: 2026-12-30T00:00:00Z
  checked: crates/slicecache-core/src/evict.rs Evictor::shrink and collect
  found: the evicted counter is added right after the index removal, before the collection run. So evicted 0 means the code never got to collect(Some(..)) in 1296 s. The first check after a start always runs collect(None) first (collected is None).
  implication: the cause is before the eviction: collect(None) is slow, fails, or shrink returns early

- timestamp: 2026-12-30T00:00:00Z
  checked: crates/slicecache-core/src/room.rs Room::for_collection, crates/slicecache-store-slicefs/src/collect.rs
  found: room = (end_of_puts(limit) - used) / 2 = 0 when used > limit. With room 0, fitting_packs gives NO_ROOM_PACKS = 8, and rounds() goes on while a round removes at least half of max_packs, up to MAX_ROUNDS = 1000. Each SliceFS round lists all packs, marks all live objects, can rebuild the store index, and waits at least one poll (2 s) for the writers.
  implication: on a store of about 2,200 packs of 32 MiB a collection with room 0 can need hundreds of rounds

- timestamp: 2026-12-30T14:40:00Z
  checked: experiment (debug build) - real SliceFS store, engine, MemIndex; 60 entries of 4.25 MiB from 8 shared parts of 2 MiB and 256 KiB own data (267 MB of entry bytes, 33.7 MB on disk); restart with SizeLimit::Fixed(45% of disk); a put each 250 ms
  found: the first check ran collect(None) with room 0 (2 SliceFS rounds, both freed nothing, 2.9 to 8.6 s real); evicted stayed 0 and each put was Full during all of it. Only after it, 39 entries were evicted. The bytes on disk did not drop until the second (evicting) collection ended. Only 5 blocking sleeps in all collections, so the time is work, not waits.
  implication: the eviction waits for a whole collection that frees nothing, and its time grows with the store

- timestamp: 2026-12-30T14:45:00Z
  checked: the same experiment in release, 600 entries (2.67 GB of entry bytes, 184 MB on disk), limit 83 MB
  found: collect(None) 13.3 s real (2 rounds, nothing freed), evicted 0 and 15 puts refused during it; then 385 entries evicted, the evicting collection 18.5 s; disk 184 MB -> 77.5 MB, then puts are stored again. End state 68.5 MB, below the limit.
  implication: the code does shrink, but only after two full collections. At the reported scale (about 400 times the disk bytes, 180 times the entry bytes) the first collection alone takes some 40 to 90 minutes if the time is linear, which is longer than the 1296 s of the report. So evicted 0 after 1296 s follows from the order of the steps, with no fault needed.

- timestamp: 2026-12-30T14:50:00Z
  checked: .planning/milestones/v1.0-phases/03.2-size-limit/03.2-01-SUMMARY.md
  found: "Known limits: A cache that is already over the limit (a lower limit, or a disk that other programs fill) stays over it until the removal ends." and "Near it, a collection has little room and works in small rounds of 6 to 7 s"
  implication: the slow path for a cache over its limit is a known limit of phase 03.2, not a regression

- timestamp: 2026-12-30T14:56:00Z
  checked: direct collection on a real SliceFS store (release), 600 blobs of 256 KiB, a sync each 6 puts (195 pack files), 40% of the roots live in an order that is not the order of the packs; run(live, room) with room 0 and with u64::MAX
  found: room 0: 12 SliceFS rounds (67 dead packs, then 8 packs a round 10 times, then 5), 19.9 s. Room u64::MAX: 1 round (144 packs), 7.9 s. Same end size (69 MB).
  implication: with room 0 the rounds are about the partly dead packs / 8, and each round marks the whole store again. Room::for_collection gives 0 to each collection of a cache over its limit, also when the disk has much free space. At 72.5 GB (more than 2,000 packs of 32 MiB) that is hundreds of rounds.

- timestamp: 2026-12-30T15:05:00Z
  checked: the engine experiment again (release), now with a sync each 6 puts and an order of use that is not the order of the packs (600 entries, 184 MB on disk, limit 83 MB)
  found: collect(None) 7.8 s with evicted 0; then 385 entries evicted, and the evicting collection ran 1 round of dead packs and then rounds of 8 packs, 10 to 13 s each (each marks all 2.67 GB of entry bytes again); below the limit and a put stored only after 219.7 s
  implication: with partly dead packs, room 0 is the larger part of the time; at 400 times the size this is hours or days

- timestamp: 2026-12-30T15:10:00Z
  checked: the first new core tests in crates/slicecache-core/tests/engine.rs before the fix (the tests of (A) went with it)
  found: a_cache_over_a_lower_limit_evicts_in_its_first_collection: evicted 0 while the first collection runs (wants 6). the_copies_of_a_cache_over_a_lower_limit_get_the_space_of_the_disk: rooms [0, 0] (wants [19010000]). over_a_lower_limit_collections_that_fail_again_and_again_do_not_empty_the_cache: (10, 5) (wants (4, 5)). near_the_limit_the_copies_get_half_of_the_space_under_it passes (guard of the soft limit).
  implication: the tests reproduce (A) and (B) on the in-memory parts

- timestamp: 2026-12-30T15:20:00Z
  checked: the engine experiment with a first fix of (A) and (B) (release, same store as the baseline)
  found: 385 entries evicted 0.5 s after the start; one collection with room 224 GB (the adapter takes at most half of the free disk) and 1 SliceFS round (174 packs, 59 MB copied); below the limit and a put stored after 54.6 s and 68.4 s (two runs), against 219.7 s before. Phases of the collection: sort 46 ms, end_old_collection 0.56 s, the round about 64 s with 1 blocking sleep.
  implication: this first fix took away 1 collection and 20 of 21 rounds. The rest is the copy work of SliceFS (about 1 MB/s here: 8-pack rounds about 11 s against 4 s for a round that copies nothing), which is upstream

- timestamp: 2026-12-30T15:25:00Z
  checked: mutations of the first fix of (A) and (B), crates/slicecache-core/tests/engine.rs (tests that went with (A))
  found: each part has a test that fails without it: no entry_bytes check -> garbage_goes_before_any_entry_also_over_a_lower_limit; no Failed guard -> over_a_lower_limit_collections_that_fail_again_and_again_do_not_empty_the_cache (with share_chunks(2); without shared chunks the entry_bytes check hides the guard); copies under the limit -> the_copies_of_a_cache_over_a_lower_limit_get_the_space_of_the_disk; copies always under the disk rule -> near_the_limit_the_copies_get_half_of_the_space_under_it; never at once -> 3 tests
  implication: the tests guard each rule

- timestamp: 2026-12-30T15:25:00Z
  checked: the late-cache part of the report ("Cache location: slicecache: none, because it starts" and 1 cache write error), on origin/feature/phase-14-peer-fetch-path at 294398c (after 6d88b59 and 28aadaa)
  found (from reading the code, not a run): while the store opens, the location is still "slicecache: none, because it starts" (sccache_main.rs, the location closure on state.fault(); late_cache.rs State::Opening("it starts")). A put before the open is not stored: it counts as a lost put and returns Unavailable("the store is not open: it starts"), so sccache counts a cache write error. Since 28aadaa a get waits for the open, with one budget of 3 s for all gets of a server start.
  implication: it still happens on the current branch, by design; no change here

- timestamp: 2026-12-30T15:35:00Z
  checked: probe test with (A) in place: share_chunks(2), 10 entries, limit 2.5 MB; the evicting collection fails; stop; restart; check
  found: 4 entries after the failed eviction, 1 entry after the restart. Collected::Failed is only in memory, so after a restart the rule evicts again while the data of the first eviction still counts.
  implication: (A) is not safe without a guard that lives across a restart; a stop during a long collection on a large store is likely. (A) is dropped; the test after_a_restart_a_collection_comes_before_the_next_eviction keeps the first collection

- timestamp: 2026-12-30T15:41:00Z
  checked: engine experiment with (B) only (release; load average 49 / 88 / 131 from other jobs, so the times are not comparable to the runs before)
  found: the first collection: 1 round, nothing freed, 16.3 s; the evicting collection: 1 round (175 packs, 59 MB copied), 148.8 s; below the limit and a put stored after 166.8 s. Rounds: 2, against 21 before the fix.
  implication: (B) takes away 19 of 21 rounds. (A) would take away the first collection. On this small store that is one short round, but its time grows with the store (see the estimate below), so on a large store (A) can be about half of the wait. (A) brings the restart risk, so it is an owner decision

- timestamp: 2026-12-30T15:45:00Z
  checked: the final test file against the parent evict.rs, room.rs and slicecache-api lib.rs (mem.rs with rooms and share_chunks)
  found: the_copies_of_a_cache_over_a_lower_limit_get_the_space_of_the_disk fails with rooms [0, 0]; near_the_limit_the_copies_get_half_of_the_space_under_it and after_a_restart_a_collection_comes_before_the_next_eviction pass (guards)
  implication: one red test for the fix, two guards

- timestamp: 2026-12-30T16:00:00Z
  checked: estimate, not measured: scale the first collection of the experiments to the reported store
  found: the first collection took 8 to 16 s for 2.67 GB of entry bytes (600 entries). The report has 484 GB of entry bytes, about 181 times more. If its time grows with the chunk references, one collection there takes in the order of 25 to 50 minutes.
  implication: one collection alone can explain "evicted 0 after 1296 s". With this fix the reporter can still see evicted 0 and refused puts for the time of the first collection; what changes is what follows: about one more round, not (partly dead packs / 8) rounds of that length

- timestamp: 2026-12-30T16:05:00Z
  checked: the new engine tests against the evictor of ae23486 (the API, MemIndex and the tests of this change in place)
  found: 4 tests fail: a_cache_over_a_lower_limit_evicts_in_its_first_collection (evicted 0, want 6), the_copies_of_a_cache_over_a_lower_limit_get_the_space_of_the_disk (rooms [19010000, 19010000], want one collection), after_a_restart_a_collection_comes_before_the_next_eviction (10 entries held, the first collection failed and evicted nothing), over_a_lower_limit_collections_that_fail_again_and_again_do_not_empty_the_cache ((10, 5), want (4, 5)). garbage_goes_before_any_entry_also_over_a_lower_limit passes (guard).
  implication: the first collection that evicts nothing is gone only with the change

- timestamp: 2026-12-30T16:10:00Z
  checked: mutations of the saved note in crates/slicecache-core/src/evict.rs
  found: no check of the note -> the restart test (["9"], want ["6".."9"]) and the failure test ((1, 5)) fail; no note at the start of a collection -> the same two fail; the note never cleared -> the second lower limit of a_cache_over_a_lower_limit_evicts_in_its_first_collection fails (evicted 0, want 4); no entry_bytes check -> the garbage test fails ([], want ["a", "b"])
  implication: each rule of the change has a test that fails without it

- timestamp: 2026-12-30T16:20:00Z
  checked: rounds() of crates/slicecache-store-slicefs/src/collect.rs with room 0 (a full disk) and 96 packs with only dead data, rounds of at most 48 packs (the pass with no copies, scaled down from 1024), new unit test with_no_room_the_dead_packs_go_in_rounds_of_the_most_packs
  found: before the fix 8 rounds: 48, then 8 packs a round, because a round that copied nothing gave copy 0, fit = room / 1 / 2 = 0, and the clamp to NO_ROOM_PACKS. After the fix 3 rounds (48, 48, none). At the real size (1024 a round) the number of rounds after the first one is (dead packs - 1024) / 8 before the fix, and each round looks at the whole store.
  implication: the room-0 path is slow on a full disk with more than 512 dead packs. Fixed: a round that copied nothing does not change the size of the next round. The test time (about 24 s) is mostly the fsync of 96 packs, not the rounds

- timestamp: 2026-12-30T16:36:00Z
  checked: the engine experiment on a real SliceFS store (600 entries, 184 MB on disk, 2.67 GB of entry bytes, limit 83 MB, fresh MemIndex as after an update), release, one run each and one after the other; before = 1a2a4dd (no fix of #159), after = this change (the saved note, the copies with room, the rounds fix)
  found: fill 238.8 s (before) and 22.3 s (after), so the load changed during the runs. Before (load 49 -> 38): the first collection evicts nothing (19.0 s, room 0), 385 entries evicted at 21.2 s, 21 SliceFS rounds, below the limit and a put stored after 161.1 s. After (load 42 -> 38): 385 entries evicted at 0.6 s, 1 collection with 1 round (174 packs, 59 MB copied, room 236 GB), below the limit and a put stored after 46.8 s. Earlier, with only the room fix (ae23486, load 49 to 131): 2 rounds, 166.8 s.
  implication: the whole path goes from 21 rounds to 1. The time that is left is the copy work of the one round (upstream SliceFS). The times come from a virtual clock that runs free and a loaded machine: compare the rounds, and the seconds only as an order

- timestamp: 2026-12-30T16:55:00Z
  checked: estimate, not measured: the reported store against the test store
  found: the test store has 174 packs, fewer than ROUND_PACKS (1024), so one round takes all. The reported store has at least about 2,200 packs (72.5 GB / 32 MiB), so it needs about (partly dead packs / 1024) rounds, each one looking at the whole store, against (partly dead packs / 8) before. The time of one round there is not known: 46.8 s here, scaled by disk bytes (x 393) is about 5 h, scaled by packs (x 13) about 10 min; and the same round took 46 s and 149 s in two runs here at different load.
  implication: the fix takes away the first collection and most rounds, but these data cannot show that a large store is below the limit within minutes. The check on a copy of the real store is the open test

- timestamp: 2026-12-30T16:55:00Z
  checked: a graceful stop during SliceCollection::run (read in the code: storage-engine v2.9.2 collect.rs, collect_until and round; the adapter run())
  found: the collector returns Err(Stopped) when its flag is set, at the start of each round and in an inner loop; CollectorClock sets the flag when the stop of the engine is set; run() passes the error on (the main pass returns it when ended is set). So the note stays "began" after a stop. a_collection_that_is_stopped_hurts_nothing_and_the_next_one_works covers a stop before the run only; a stop in a round has no test. A kill leaves the note as it is.
  implication: the guard holds for a stop, from the code; untested for a stop in the middle of a round

## Resolution

root_cause: "Three causes on one path. (A) Evictor::shrink ran a whole collection that evicts nothing before the first eviction after each start; on a large store it takes long (estimate for 484 GB of entries: tens of minutes), and evicted stays 0 and each put is refused meanwhile. (B) Room::for_collection gave the copies of a cache over its limit room 0, also with a free disk, so SliceFS copied at most 8 packs a round (NO_ROOM_PACKS) and marked the whole store for each round. (C) rounds() in the SliceFS adapter: with room 0, a round that copied nothing set the next rounds to 8 packs, so on a full disk more than 512 dead packs went 8 a round."
fix: "(A) ActionCache gets note_collection(begins) and collection_did_not_end() (MemIndex; RedbIndex with a one-row table that stays across a restart; contract). Evictor::collect notes the begin before it removes entries and the end after the run. shrink skips the first collection when the cache is more than 5% over its size limit, its entry bytes are more than the limit, and no collection was left open. (B, 763e1b3) the copies of a cache well over its size limit get half of the space under EvictionPolicy::disk_limit. (C) a round that copied nothing does not change the size of the next round. docs/setup.md tells it."
verification: "red before, green after: a_cache_over_a_lower_limit_evicts_in_its_first_collection, the_copies_of_a_cache_over_a_lower_limit_get_the_space_of_the_disk, after_a_restart_a_collection_comes_before_the_next_eviction, over_a_lower_limit_collections_that_fail_again_and_again_do_not_empty_the_cache, with_no_room_the_dead_packs_go_in_rounds_of_the_most_packs; guards: garbage_goes_before_any_entry_also_over_a_lower_limit, near_the_limit_the_copies_get_half_of_the_space_under_it, the redb note across a reopen, the contract. Mutations of each rule fail a test. Engine experiment: 21 rounds and 161.1 s before, 1 round and 46.8 s after. Whole workspace, clippy -D warnings, fmt, scripts/check-architecture.sh: see the commit."
oracle_type: specified (the issue: shrink to the limit, then store puts), derived (the exact room; the number of rounds)
files_changed:
  - crates/slicecache-api/src/lib.rs
  - crates/slicecache-core/src/contract.rs
  - crates/slicecache-core/src/evict.rs
  - crates/slicecache-core/src/mem.rs
  - crates/slicecache-core/src/room.rs (763e1b3)
  - crates/slicecache-core/tests/engine.rs
  - crates/slicecache-index-redb/src/lib.rs
  - crates/slicecache-index-redb/tests/contract.rs
  - crates/slicecache-store-slicefs/src/collect.rs
  - docs/setup.md

open_points:
  - "Upstream: SliceFS copies about 1 MB/s in these rounds, so the one round of a large store with many partly dead packs can still take long."
  - "A cache well over a lower limit that also has much garbage counts the garbage as entries in its first eviction, so more entries go than needed (misses only)."
  - "An index of an older version has no note: an eviction that a kill stopped before the update counts its data once (misses only)."
  - "Not verified on a real 72.5 GB store: there it needs about (partly dead packs / 1024) rounds, and the time of one round is not known (estimate from about 10 min to about 5 h). The times in this file come from a virtual clock that runs free and a loaded machine; compare the rounds, not the seconds."
  - "A graceful stop in the middle of a SliceFS round returns an error (read in the code), so the note stays; no test covers that case."
