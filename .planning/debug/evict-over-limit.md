---
status: awaiting_human_verify
trigger: "GitHub issue #159: after max_store_bytes is set below the current store size, the daemon evicts nothing and refuses every put as full (not stored (full) grows, evicted entries stays 0, bytes on disk unchanged after 1296 s). 0.5.1, 72.5 GB store, 29,060 entries, 484 GB of entry bytes (heavy dedup), 32 GiB limit."
created: 2026-12-30T00:00:00Z
updated: 2026-12-30T16:00:00Z
---

## Current Focus

bug_class: Bohrbug (deterministic logic; the trigger is a store far over a new, lower limit)

reasoning_checkpoint:
  hypothesis: "Two causes on one path. (B, fixed) Room::for_collection gives the copies of a collection half of the space left under the size limit. For a cache over its limit that is 0, also when the disk is free. Then SliceFS copies at most 8 packs a round (NO_ROOM_PACKS) and marks the whole store again for each round, so the bytes on disk drop only after (partly dead packs / 8) rounds, and the puts stay Full. (A, kept) After each start, a whole collection that evicts nothing comes before the first eviction; on a large store it keeps evicted at 0 for its time."
  confirming_evidence:
    - "direct collection on SliceFS: room 0 -> 12 rounds, room u64::MAX -> 1 round, same end size"
    - "engine experiment (baseline.log): 21 rounds (2 in the first collection + 19) before the fix, 2 rounds (1 + 1) with (B), 1 round with (A) and (B)"
    - "code: the evicted counter is added before the run of the evicting collection, so evicted 0 means that the first collection had not ended"
  falsification_test: "core test the_copies_of_a_cache_over_a_lower_limit_get_the_space_of_the_disk: rooms [0, 0] before the fix; if a fix leaves them 0, (B) is not fixed"
  fix_rationale: "A cache well over its size limit (more than 5%, the threshold of to_evict) gives its copies half of the space under the disk rule (new EvictionPolicy::disk_limit), so the collection works in one or a few rounds. Near the limit nothing changes, so the soft limit stays. (A) stays: skipping the first collection evicts again after each restart during a long evicting collection (probe: 4 entries -> 1), because the data of the evicted entries still counts."
  blind_spots: "The report has no errors counter, so a collection that fails each time cannot be excluded on the reported machine. The time of a SliceFS round on a 72.5 GB store is not measured. With (A) kept, evicted stays 0 for the time of one collection after the start. The store can be over its limit more for the time of one round (the copies)."
  candidate_causes:
    - "code: the room of the copies is taken from the size limit, not the disk (B)"
    - "code: the collection that evicts nothing before the first eviction (A)"
    - "data: heavy dedup makes the estimate low, so more than one eviction can be needed (not the cause of evicted 0)"
    - "environment: the time of a SliceFS round grows with the chunk references, which turns rounds into minutes"
  and_gate: "yes: the long time with no space needs (B) or (A) AND a large store; on a small store both are seconds"

hypothesis: confirmed, see reasoning_checkpoint and Resolution
test: core engine tests (red before, green after) and the engine experiment on real SliceFS
expecting: on the real machine, after a restart with max_store_bytes below the store size, evicted entries > 0 within about a minute, then the bytes on disk go below the limit and puts are stored
next_action: owner checks on the real store (a copy of it, or the next limit change), and decides on (A)

candidates:
  - "code: Evictor::shrink runs collect(None) before each first eviction; on a store over its limit Room::for_collection gives room 0, so the collection copies at most 8 packs per round (NO_ROOM_PACKS), each round a full mark of the store; it can run for hours before any entry is evicted"
  - "code: collect(None) fails each time; collected stays None, so each check starts again with collect(None) and never evicts"
  - "code: LruLimit::evict estimate wanted = left*limit*4/5/used with heavy dedup"
  - "code: evicted entries share chunks with kept ones, so the bytes on disk do not drop, and room 0 keeps the collector from copying the partly dead packs"
  - "config/code: BLIND_FOR after an eviction that did not free disk space"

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

## Resolution

root_cause: "Room::for_collection gave the copies of a collection half of the space left under the size limit. For a cache over its limit (after a lower limit) that is 0, also with much free disk, so SliceFS copied at most 8 packs a round and marked the whole store again for each round. The bytes on disk dropped only after (partly dead packs / 8) rounds, and each put was Full meanwhile. Contributing, by design and kept: after each start a collection that evicts nothing comes first, so evicted stays 0 for its time."
fix: "Room::measure keeps copies_limit: when the cache is more than 5% over its size limit (is_well_over, now shared with to_evict), the limit of the disk rule (new EvictionPolicy::disk_limit with a default of the limit; LruLimit::limit = min(size_limit, disk_limit)); else the limit. for_collection gives half of the space under copies_limit. docs/setup.md tells it."
verification: "rooms test red before ([0, 0]) and green after; near-limit and restart guards; mutation: copies under the limit -> rooms test fails, copies always under the disk rule -> near-limit test fails; slicecache-core tests; the whole workspace, clippy -D warnings, fmt, scripts/check-architecture.sh (see the commit); engine experiment 21 -> 2 SliceFS rounds. In MemStore a collection has no rounds, so only the rooms assertion is red before the fix; the shrink and put assertions pass before and after"
oracle_type: derived (the exact room = (98% of the disk limit - used) / 2) and specified (below the limit, then a put is stored)
files_changed:
  - crates/slicecache-api/src/lib.rs
  - crates/slicecache-core/src/evict.rs
  - crates/slicecache-core/src/room.rs
  - crates/slicecache-core/src/mem.rs
  - crates/slicecache-core/tests/engine.rs
  - docs/setup.md

open_points:
  - "Owner decision: evict in the first collection when a cache is well over a lower limit (A). On a large store this can be about half of the wait (estimate). It saves one collection after a start, but needs a guard that lives across a restart (for example in the index), or each stop during a long evicting collection removes more entries."
  - "From reading the code, not from a run: collect.rs rounds() with room 0 sets max_packs to 8 also after a round that copied nothing (copied / packs = 0 gives fit = 0). With more than 512 dead packs on a full disk they go 8 a round. In the runs here the pass of dead packs ended after its first round."
  - "Upstream: SliceFS copies about 1 MB/s in these rounds (8-pack rounds about 11 s against about 4 s for a round that copies nothing), so a large store with many partly dead packs can still take long."
  - "Not verified on a real 72.5 GB store. The times in this file come from a free-running virtual clock and a loaded machine; compare the rounds, not the seconds."
