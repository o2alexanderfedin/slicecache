---
phase: 14-peer-fetch-path
plan: 05
subsystem: core, store-slicefs
tags: [peer, copy, chunks, hash-once, slicefs, collection, PEER-02]

requires:
  - "14-01: FETCH_CEILING per fetch, PeerFault kinds, PeerCounters"
provides:
  - "slicecache_api::BlobWriter::local_len (one read; the store checks the hash; None when missing or damaged)"
  - "slicecache_api::BlobWriter::push_known (link by id, no hash, no put; Unavailable when the chunk went away)"
  - "MemStore counters chunk_reads(), hashes(), links() for tests"
  - "contract::check_chunk_store checks both new methods on MemStore and SliceStore"
  - "SliceFS adapter: Handle::write_links (Missing at a node put is Unavailable, the handle does not get stale), SliceStore::collecting as Arc<Mutex<Weak<collect::Handles>>> held by each Writer"
  - "fetch.rs copy loop: one local_len per new id, a map of known lengths per copy, push_known for local chunks, push_chunk for fetched chunks"
affects: [14-06, 14-07, 14-08]

actuals:
  tokens: 9600     # chars/4 over the realized diff (38,501 chars)
  tasks: 3
  commits: 3
plan_head_before: 7146be2f9eea60a7aaaf5c24b98af1f7e5fae9b6
plan_head_after: 6568938b1ff7f6cd133ba9db0068badfc2a7eed4

tech-stack:
  added: []
  patterns:
    - "A writer that linked a chunk by id writes its manifest through Handle::write_links: a lost link is a miss of the copy, not a reason to open the store again"
    - "Push errors of a copy are tagged by the call that failed (Pushed::Known or Pushed::Fetched), not by the error kind"

key-files:
  created: []
  modified:
    - crates/slicecache-api/src/lib.rs
    - crates/slicecache-core/src/mem.rs
    - crates/slicecache-core/src/contract.rs
    - crates/slicecache-core/src/fetch.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache-store-slicefs/src/lib.rs
    - crates/slicecache-store-slicefs/tests/collect.rs
    - crates/slicecache-store-slicefs/tests/store.rs

key-decisions:
  - "push_known also links a chunk that this writer pushed before in the same copy, so an id that comes again in the offer is hashed one time only (MemStore looks in the chunks of the writer first)"
  - "MemStore chunk_reads counts only reads that found a good chunk (read_chunk and local_len); a miss is not a read of a chunk"
  - "The 'Missing is not stale' rule applies to every manifest write of a writer after its first link (cut, push_chunk, push_known, finish), because any node put can pin an earlier link"
  - "While a collection runs, push_known reads and puts the chunk again; a failed read there is Unavailable and makes no handle stale"
  - "The Weak of a running collection is cloned under the lock and upgraded after it, so a last drop of the collection's handles never runs under the lock"

requirements-completed: [PEER-02]

coverage:
  - id: D1
    description: "Each local chunk is read one time and linked (no hash, no put); each fetched chunk is hashed one time"
    requirement: PEER-02
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_copy_reads_each_local_chunk_once_and_hashes_each_fetched_chunk_once"
        status: pass
      - kind: unit
        ref: "crates/slicecache-store-slicefs/src/lib.rs#a_known_chunk_is_linked_not_put"
        status: pass
    human_judgment: false
  - id: D2
    description: "A damaged local chunk is fetched in the same get; bad_chunks stays 0"
    requirement: PEER-02
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_damaged_local_chunk_is_fetched_in_the_same_get"
        status: pass
      - kind: integration
        ref: "crates/slicecache-store-slicefs/tests/store.rs#a_damaged_chunk_is_not_found_by_local_len"
        status: pass
    human_judgment: false
  - id: D3
    description: "A collection during a copy is a miss, not a damaged hit and not a fault of the peer; the next get asks the peer again"
    requirement: PEER-02
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_collection_during_a_copy_is_a_miss_and_no_fault_of_the_peer"
        status: pass
    human_judgment: false
  - id: D4
    description: "On SliceFS a link is kept by a running collection, or the copy fails; a collected chunk is not found; a lost link does not open the store again"
    requirement: PEER-02
    verification:
      - kind: integration
        ref: "crates/slicecache-store-slicefs/tests/collect.rs#a_linked_chunk_survives_a_collection_or_the_copy_fails, a_collected_chunk_is_fetched_not_linked, a_lost_link_does_not_reopen_the_store"
        status: pass
    human_judgment: false
  - id: D5
    description: "Both stores follow the contract of local_len and push_known"
    requirement: PEER-02
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/contract.rs#the_in_memory_store_follows_the_contract; crates/slicecache-store-slicefs/tests/store.rs#the_slicefs_store_follows_the_contract"
        status: pass
    human_judgment: false

duration: 50min   # start time not recorded; first task commit 02:05 UTC, last commit 02:35 UTC
completed: 2026-12-30
status: complete
---

# Phase 14 Plan 05: Read each local chunk once, hash each fetched chunk once Summary

**A peer copy now reads each local chunk one time (SliceFS checks its hash) and links it by id with no hash and no put. Each fetched chunk is hashed one time, by the writer. A broken local chunk is fetched in the same get. On SliceFS a link is kept by a running collection or fails as a miss. A lost link does not open the store again. The SliceFS follow-up issue is https://github.com/o2alexanderfedin/slicefs/issues/894.**

## Performance

- Duration: about 50 min (the start time was not recorded; the first task commit is at 02:05 UTC and the last commit at about 02:35 UTC on 2026-12-30)
- Tasks: 3 of 3
- Files modified: 8

## Accomplishments

- `BlobWriter::local_len` and `BlobWriter::push_known` (required trait methods, no default bodies). They are implemented on both stores.
- MemStore: `local_len` finds a good chunk in any blob and counts `chunk_reads`. `push_known` refuses with `Unavailable` after a new epoch (a model of a collection), finds the chunk among the writer's own chunks first, and counts `links`. `push_chunk` counts `hashes`.
- SliceFS adapter:
  - `local_len` reads through the writer's handle. Any error gives `None`. The read does not go through `Handle::write`.
  - `push_known` cuts first. When no collection runs, it links with `FileWriter::push_chunk` and does no put. While a collection runs, it reads the chunk and puts it again.
  - After the first link, every manifest write of the writer goes through `Handle::write_links`. There, `Missing` becomes `Unavailable("a chunk went away during the copy")` with no stale handle. Other errors keep the stale rule.
- `fetch.rs` `copy`: for each batch, one blocking call runs `local_len` for the ids that are not known yet in this copy. Then the missing ids are fetched under `FETCH_CEILING`. Then one blocking call pushes the batch in its order: `push_known` for known ids and `push_chunk` for fetched ids. A fetched id goes into the map after its push, so a repeated id is linked and not hashed again. `local_chunks` is removed.
- Fault kinds: a `Damaged` from `push_chunk` is a peer fault and adds to `bad_chunks`, as before. Any error from `push_known` is `Fault::Here`: the get is a miss, and no peer is counted or rested.

## SliceFS facts found (recorded as the plan asks)

- **A read of a collected chunk gives `Missing`.** In `a_collected_chunk_is_fetched_not_linked`, `read_chunk` returned `Error::Missing` for each of the 21 chunks after the collection, and `local_len` returned `None`. The research had said this could be `Missing` or an I/O error. The test asserts only that the read is an error (the copy needs no more), and prints the error, so a later SliceFS version that gives another error does not break it.
- **Timing of the gap (experiment, not committed).** A full collection of one small dead blob sleeps 4 times on the virtual clock. A link-only copy (link, then `finish`) made at sleep 0 or 1 is kept: the pin of the node put saves the pack. At sleep 2 or 3 the pin is `Missing` and the copy fails. So the read-and-put while a collection runs is needed for a hit there; without it the result is a miss, never other bytes.

## Task Commits

1. Task 1: BlobWriter::local_len and push_known on both stores, with contract checks: `e0427da`
2. Task 2: SliceFS links stay safe during a collection: `491e98c`
3. Task 3: a copy reads each local chunk once, links it, and hashes each fetched chunk once: `6568938`

## TDD red results (each test written before the code)

- Task 1: `cargo test -p slicecache-core --test contract` did not compile: `not all trait items implemented, missing: local_len, push_known`. The MemStore unit tests were written with the trait methods and passed after the MemStore code.
- Task 2:
  - `a_linked_chunk_survives_a_collection_or_the_copy_fails`: red on the link-only code of Task 1. Message: "the link at sleep 2: Unavailable("a chunk went away during the copy")". Case (a) now makes the link at each sleep of the collection in turn, not only before the first round. A link before the first round was already green on link-only code (see the timing above).
  - `a_lost_link_does_not_reopen_the_store`: Task 1 already had the `write_links` rule, so this test was checked for red with two temporary changes. The code was restored after each.
    - All writes went through `Handle::write` again. The test failed at its first assert with `Err(Missing)`.
    - `write_links` kept the `Unavailable` mapping but made the handle stale. The test failed at "a new writer has the same epoch" (`left: 3`, `right: 2`): the store opened again. So the test guards the "no stale handle" rule (T-14-12).
  - `a_known_chunk_is_linked_not_put`, `a_collected_chunk_is_fetched_not_linked`, `a_damaged_chunk_is_not_found_by_local_len`: green at once on the Task 1 code. They test `local_len` and `push_known` of Task 1, not the collection rule.
- Task 3:
  - `a_copy_reads_each_local_chunk_once_and_hashes_each_fetched_chunk_once`: red. `(reads, hashes, links)` was `(5, 8, 0)`; the expected value is `(5, 3, 5)`.
  - `a_damaged_local_chunk_is_fetched_in_the_same_get`: red. It was `(4, 8, 0)`; the expected value is `(4, 4, 4)`.
  - `a_collection_during_a_copy_is_a_miss_and_no_fault_of_the_peer`: green before the change. The old code also gave a miss with no peer fault, because the immediate commit refuses a blob of an old epoch. Now the miss comes earlier, from `push_known` (`Unavailable`, `Fault::Here`). The test keeps both rules.

## Test results

- `cargo test -p slicecache-core`: lib 55, contract 3, engine 71 (68 before + 3 new), timings 12. All pass.
- `cargo test -p slicecache-api -p slicecache-store-slicefs`: lib 10 (+1), collect 13 (+3), engine 1, folder 6, reopen 8, store 13 (+1). All pass.
- `cargo test -p slicecache --test peers` (two daemons on real SliceFS stores): 5 passed.
- `cargo clippy -p slicecache-api -p slicecache-core -p slicecache-store-slicefs --all-targets --locked --no-deps -- -D warnings`: clean.
- `Cargo.lock` is unchanged, and no package was added (T-14-SC).

## Decisions Made

See `key-decisions` in the frontmatter. The most important ones:

- The "Missing is not stale" rule covers all manifest writes of a writer after its first link. A node put in `cut`, `push_chunk` or `finish` can pin an earlier link.
- `push_known` also links a chunk that this writer pushed earlier. Then an id that comes many times in an offer is fetched and hashed one time. The existing test `only_chunks_that_are_not_here_are_fetched_and_each_one_time` has such an id (the same chunk four times).

## Deviations from Plan

### Changes to tests (no change of scope)

**1. [Rule 1 - Test strength] Case (a) of `a_linked_chunk_survives_a_collection_or_the_copy_fails` runs the link at each sleep of the collection**
- Found during: Task 2 (red check)
- Issue: the case of the plan ("after `begin_collect`, before the run ends") was green on link-only code when the link came before the first round. So it did not test the collection rule.
- Fix: the test loops over each sleep of the collection and makes the link there. It asserts outside the clock loop, because an assert inside it would leave the collector waiting for the clock.
- Commit: 491e98c

**2. [Rule 1 - Test strength] `a_lost_link_does_not_reopen_the_store` also fails a pin on the current handle**
- Issue: in case (b), the writer holds the handle from before the collection. A stale old handle never makes the store open again, so the test passed also with the old rule.
- Fix: a second writer of the current epoch links the collected chunks and finishes. The test asserts `Unavailable`, the same epoch, and that an unsynced blob still reads.
- Commit: 491e98c

**3. Blob size in the SliceFS tests**
- The tests use blobs of 200 KiB (fewer than 64 chunks), so no manifest node is put before `finish` and the bound "less than the smallest chunk" holds. `chunks_of` asserts this.

Otherwise the plan was executed as written.

## Issues Encountered

- The first version of case (a) put an assert inside the loop that moves the clock. When it failed, the collection thread waited for the clock and the test did not end. I stopped the process and moved the assert out of the loop.
- Before the rebase, `cargo fmt --all -- --check` reported a diff in `crates/slicecache-net-libp2p/src/node.rs` (from plan 14-02, out of scope, not changed here). After the rebase onto 14-04 the check is clean.

## SliceFS follow-up

- Duplicate search: `gh issue list -R o2alexanderfedin/slicefs --state all` with the searches "pin", "known id", "push_chunk", "hash again" and two others. No issue asks for the same thing.
- Filed: https://github.com/o2alexanderfedin/slicefs/issues/894, "Public pin of a chunk, and a put with an id that the caller checked". It is not urgent; slicecache works with v2.9.2.

## Known Stubs

None.

## Threat Flags

None. T-14-10 (a fetched chunk is hashed before the put; `bad_chunks` counts a wrong one), T-14-11 (a local chunk gets one checked read before the link) and T-14-12 (a lost link does not make the handle stale, and the chunk is put again during a collection) are mitigated and tested. No new endpoint, file access or schema.

## Self-Check: PASSED (after the rebase onto 14-03 and 14-04; core and SliceFS tests, clippy and `cargo fmt --check` were run again, all green)

- All 8 modified files exist. Commits e0427da, 491e98c and 6568938 are ancestors of HEAD.
