---
phase: 11-measurement-and-profile
plan: 02
subsystem: measurement
status: complete
tags: [timings, stages, engine, virtual-clock, measurement]
requires:
  - "11-01: Timings trait, StageRecord, Parts.timings, JsonlTimings writer"
provides:
  - "slicecache-core: one stage record per get and per put, with lookup, read, body, peer, write and sync"
  - "slicecache-core: outcomes hit, peer, miss, error (get) and stored, refused, error (put)"
  - "slicecache-core: MemTimings, an in-memory Timings for tests"
affects: [11-03, 11-05, 11-06, 12, 13, 14, 15, 16]
tech-stack:
  added: []
  patterns:
    - "A Tally sends its record from Drop: exactly one record per request, also on cancel or body drop"
    - "Clock read inside the blocking closure (timed()), so queue time of spawn_blocking is not counted"
key-files:
  created:
    - crates/slicecache-core/tests/timings.rs
  modified:
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/src/fetch.rs
    - crates/slicecache-core/src/mem.rs
    - crates/slicecache-core/src/lib.rs
    - crates/slicecache/tests/timings.rs
decisions:
  - "The record is sent by Drop of a private Tally. For a hit the body stream owns it, so the record comes at the end of the body, at a fault in it, or when it is dropped. A get or put that is cancelled before its end gives one record with outcome error."
  - "peer is the time of within(COPY_WAIT, copy_from_any) only, with the commit of the copy. The lookup and the verify read after the copy add to lookup and read, so they are not counted twice."
  - "Outcome error when the get had any fault that the errors counter counts (local find, peer copy other than Full, or the read after a copy) and no entry came back. A copy refused as Full is a miss."
  - "write is the time inside the blocking writer closures (begin, each 256 KiB write, last write and finish, with the room reach() in them); sync is the time of commit_blob in store(), not inside commit_blob, because the copy of a peer also calls it."
  - "For a cancelled request, outcome error means that the caller got no answer, not that nothing was stored: a put cancelled during its group commit still has its entry stored."
  - "find_timed() is folded into find(key, is_copy, &mut Option<Tally>); the old find wrapper is gone."
metrics:
  duration: 45 min
  completed: 2026-12-26
estimate:
  tokens: 70000
  tasks: 2
actuals:
  tokens: 9000    # git diff 717bf1a..01de947 | wc -c = 35972, / 4
  tasks: 2
  commits: 4      # git rev-list --count 717bf1a..01de947, before the summary commit
plan_head_before: 717bf1a8646769e5cb7429ad392d5386ff99e7f6
plan_head_after: 01de947f7db95943f1fefe19baa6c01ffd538822
---

# Phase 11 Plan 02: Full stage record per get and put Summary

The engine now gives exactly one stage record per get and per put: a hit has its verify read (`read`), the second read pass while the body streams (`body`) and a total to the end or drop of the body; a peer get has the copy with its commit in `peer`; a put has `write` (inside the store writer calls only) and `sync` (group commit wait); the outcomes are hit, peer, miss, error, stored and refused. All times come from the injected clock, and virtual-clock tests check exact values.

## What was built

- **`Tally`** (`crates/slicecache-core/src/engine.rs`, private): op, key, start time, `Stages`, outcome (error until known), bytes, fault flag. `Engine::tally` makes one only when `Parts.timings` is set, so with no timings there is no clock read and no record. `Drop` sends the `StageRecord` through the non-blocking `Timings::record`, so each request gives exactly one record.
- **Get**: `find(key, is_copy, &mut Option<Tally>)` adds `lookup` and `read`. On a hit it sets outcome `Hit` or `Peer` and bytes, and moves the tally into the body stream. `body()` adds the time of each read after the first window to `body`, and only the clock goes into the blocking closure, so a body dropped during a read sends at once. `Cache::get` sets `Miss` or `Error` when no entry came back.
- **Peer** (`crates/slicecache-core/src/fetch.rs`): `get_from_peers(key, &mut Option<Tally>)` times `within(COPY_WAIT, copy_from_any)` as `peer` and marks faults.
- **Put**: `store(.., &mut Option<Tally>)` uses `timed()` (blocking plus the clock time inside the closure) for each writer call and adds that to `write`. The wait in `body.next().await` is not counted. `commit_blob` is timed as `sync`, and bytes are the bytes received so far. `Cache::put` sets `Stored`, `Refused` (`Error::Full`) or `Error`.
- **`MemTimings`** (`crates/slicecache-core/src/mem.rs`, exported from `lib.rs`): `Mutex<Vec<StageRecord>>` with `records()`.

## Commits

| Task | Commit | Message |
|------|--------|---------|
| 1 (RED) | 5462af4 | test(11-02): add failing stage-record tests for hit, body, peer, drop and error gets |
| 1 | 50b07b4 | feat(11-02): record the body pass, the peer copy and faults of a get |
| 2 (RED) | d5eafff | test(11-02): add failing put-record tests for sync, write, refused and error |
| 2 | 01de947 | feat(11-02): record the write and sync stages and the outcome of each put |

## Tests run (all at CARGO_BUILD_JOBS=4, nice 15, RUSTC_WRAPPER empty)

- RED, Task 1 at 5462af4: `cargo test -p slicecache-core --test timings` gave 1 passed, 5 failed (miss already recorded by 11-01; hit, body, drop, peer and error failed with no or wrong record).
- RED, Task 2 at d5eafff: core timings gave 6 passed, 4 failed (the 4 put tests: no put record). `cargo test -p slicecache --test timings` gave 2 passed, 1 failed ("fewer than 1 put lines").
- GREEN: `cargo test -p slicecache-core --test timings` gave 11 passed: read 7 ms exact, body 4 ms exact, drop gives one record, miss, peer 20 ms exact, index fault gives error, put sync 50 ms with write 0, client wait not in write, refused, broken body is error with 300 KiB, and a cancelled put gives one error record.
- `cargo test -p slicecache-core`: 23 + 3 + 48 + 11 passed (tests/engine.rs unchanged, `timings: None`).
- `cargo test -p slicecache --test timings`: 3 passed (the daemon put line: op put, outcome stored, bytes 1048576, `sync_us` > 0).
- `cargo test --workspace` (exit 101) and `cargo test --workspace --no-fail-fast` (exit 101): all test binaries passed except `--test setup`. In both runs only `the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start` failed, and the base code fails the same way under load (see Deferred Issues). A later full `--test setup` run of this code passed (23 passed).
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0. The only warnings are the existing ones of the sccache fork in `third_party/sccache`.
- `cargo fmt -p slicecache-core -p slicecache --check`: clean.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Correctness] A cancelled request also gives exactly one record**
- **Found during:** Task 2
- **Issue:** the plan says each get and each put gives exactly one record. A put or get future dropped before its end (for example, a client that goes away) would give none.
- **Fix:** the record is sent from `Drop` of the tally, with outcome error until the real outcome is set. This also replaced the separate body timer of Task 1. Added the test `timings_a_put_that_is_dropped_before_its_end_gives_one_error_record`.
- **Commit:** 01de947

**2. [Plan ambiguity] What the peer stage covers**
- The plan says both "time of get_from_peers as peer" and "time of copy_from_any, with the commit of the copy" (plus "add the find after the copy to lookup and read"). The code times only the copy, so the read after the copy is not counted two times and `total >= sum of stages` holds.

**3. [Plan ambiguity] Error outcome for faults on the peer path**
- The plan names only a local fault. The code also gives `Error` when a peer copy fails with a fault (not `Full`) or the read after a copy fails. These are the same cases where the errors counter goes up. A copy refused as `Full` is a miss.

**4. [Test] The daemon test picks lines by key**
- A hit is now written when its body ends, so the order of the hit and miss lines is not fixed. The test picks get lines by key, not by index.

### TDD order

Both tasks had a RED commit first, run failing before the GREEN code (results above).

## Deferred Issues

- `crates/slicecache/tests/setup.rs` fails under heavy load, also on the base code, so this plan did not cause it. The message is "a first run of .../sccache (or the helper) did not end within 30 s". The two `cargo test --workspace` runs of this plan exited 101 only because of it, so the acceptance line "`cargo test --workspace` exits 0" is not met on this machine at this load. All other test binaries passed.
  - With this plan's code: `the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start` failed in 4 of 5 full runs of `--test setup` (load average 30 to 90). It passed alone (6.8 s) and in the fifth full run (23 passed).
  - With the base code (717bf1a `engine.rs` and `fetch.rs` swapped in, then restored): 1 of 3 full runs passed. Run 2 (load 48 rising to 538) failed `setup_ccache_stops_when_the_helper_cannot_start` and `a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects`. Run 3 (load 538 to 193) failed the same test as above, `the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start`.
  - Cause: the 30 s limit starts before the copy of the programs, and with load about 10 copies of the 95 MB sccache binary wait in their first `--version` at the same time. One first run of a new copy takes about 1.7 s when the machine is not busy. This plan does not change setup, the sccache fork or `--version`.
  - Not fixed here (out of scope). Run `cargo test -p slicecache --test setup` again when the load is low.

## Threat Flags

None. T-11-05: the tally only adds durations and sends through the non-blocking `Timings::record`. Drop takes no lock that the request holds (only the `MemTimings` mutex in tests). T-11-06: the record has the same 14 fields; it has no peer id and no address.

## Known Stubs

None.

## Self-Check: PASSED

- Files: crates/slicecache-core/tests/timings.rs and crates/slicecache-core/src/mem.rs (`pub struct MemTimings`: 1) exist.
- Acceptance greps: `Outcome::Peer` in engine.rs and fetch.rs: 1. `Outcome::Refused` in engine.rs: 1. `"put"` in crates/slicecache/tests/timings.rs: 2.
- Commits 5462af4, 50b07b4, d5eafff and 01de947 are ancestors of HEAD; `git rev-list --count 717bf1a..01de947` = 4.
