---
phase: 02-local-cache-daemon
plan: 02
subsystem: engine
tags: [rust, tokio, group-commit, durability, virtual-clock, in-memory, tracing]
status: complete

requires:
  - phase: 02-local-cache-daemon
    provides: "02-01: the traits, the Engine with a single commit, the real daemon and its test harness"
provides:
  - "GroupCommit: the one place that syncs the store and writes the index"
  - "Clock trait, SystemClock and VirtualClock (async and blocking sleeps)"
  - "MemStore, MemIndex, FixedChunker, MemFrontend, MemClient, MemDiscovery, MemTransport"
  - "The traits PeerLookup, Discovery, Transport (unstable) and AskAllPeers"
  - "The maintenance loop, Stats and Cache::stats, Engine::stop"
  - "A daemon that stops within about 5 s also when a client stalls, and logs to stderr"
affects: [02-03, 02-04, phase-03, phase-04]

actuals:
  tokens: 18389
  tasks: 3
  commits: 7

plan_head_before: fe10ba40252edcb8268ce0d3ecf1525c14e5ace8
plan_head_after: 535a3d0fe09613c095445644209cfd0c4628e249

tech-stack:
  added: [tracing 0.1, tracing-subscriber 0.3]
  patterns:
    - "Tests wait for events (pending sleeps, started calls, channels) and never for real time"
    - "A test that holds a call releases it before its first assertion, because a held thread blocks the end of the runtime"
    - "Counters are fields of the Engine value"

key-files:
  created:
    - crates/slicecache-core/src/commit.rs
    - crates/slicecache-core/src/clock.rs
    - crates/slicecache-core/src/virtual_clock.rs
    - crates/slicecache-core/src/mem.rs
    - crates/slicecache-core/src/peers.rs
    - crates/slicecache-core/tests/engine.rs
  modified:
    - Cargo.lock
    - crates/slicecache-api/src/lib.rs
    - crates/slicecache-core/Cargo.toml
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/src/lib.rs
    - crates/slicecache/Cargo.toml
    - crates/slicecache/src/daemon.rs
    - crates/slicecache/tests/daemon.rs

key-decisions:
  - "The stop of GroupCommit is a message in the queue, so each put that was queued before it is answered"
  - "Open requests have 5 s after SIGTERM or SIGINT, then the daemon ends them"
  - "MemStore gives each blob a root of its own, also for equal bytes"

requirements-completed: [CORE-02, CORE-05, CORE-06]

duration: 18 min
completed: 2026-12-18
---

# Phase 2 Plan 02: Engine Rules and Group Commit Summary

**The engine now checks a whole entry before the first byte and turns each fault into a miss. Puts that arrive together share one sync and one index commit. All of it is tested on in-memory parts and a virtual clock.**

## Commits

| Task | Commit | Content |
|------|--------|---------|
| 1 (tests) | `949dfd2` | In-memory parts, both clocks, 15 engine tests; five fail |
| 1 | `54ead6b` | Whole check before the answer; a missing or damaged entry is removed |
| 2 | `effe0e6` | `GroupCommit`, `Engine::stop` |
| Addition | `8fa70e6` | A client that stalls does not hold up the stop |
| 3 | `cc081d1` | Peers, maintenance loop, counters, log to stderr |
| Docs | `bbfd9fc` | The first version of this summary |
| 2 (test) | `535a3d0` | A put with a sync of its own now fails a named test |

## Verify results

| Check | Result |
|-------|--------|
| Task 1: `cargo test -p slicecache-core --locked` | lib 3 passed, engine 15 passed |
| Task 2: the same, then `--test daemon` | lib 13, engine 17, daemon 12 passed |
| `--lib commit::` | 10 passed |
| `--test daemon sigkill` | 2 passed |
| Task 3: architecture, clippy `-D warnings`, `cargo test --workspace --locked` | all clean; 109 passed, 0 failed (lib 15, engine 25, daemon 13, `slicecache-measure` 56) |
| `grep` acceptance criteria of all tasks | as expected |
| Repeated runs | core 30 of 30 passed, and 20 of 20 after the last test change; daemon 4 of 4 passed |
| Daemon processes and `/tmp/slc-*` folders after the tests | none |

CI itself did not run, because the branch is not pushed.

## Can the tests fail?

The code of `commit.rs` was broken on purpose after its commit, and then restored:

| Break | What fails |
|-------|-----------|
| Acknowledge before the sync | 12 tests, among them `a_put_is_not_acknowledged_before_its_sync_ends` |
| Take items after the sync started | `a_put_that_arrives_during_a_sync_gets_the_next_sync` |
| No epoch check at all, only in the answer, or only in the index | `a_put_from_an_old_epoch_is_not_acknowledged`, each time |
| Index entry before the sync | `a_put_is_not_acknowledged_before_its_sync_ends`, `a_failed_sync_fails_every_put_in_the_group_and_the_next_group_works` |
| One sync for each put | `puts_submitted_together_share_one_sync_and_one_index_commit`, since `535a3d0`. Other tests hang under this break, because a second group waits for the clock |

Failing runs before the code was written:

- Task 1: the late missing chunk, the late damaged chunk, the other length, the replaced entry and the window test failed. The other ten passed, because plan 02-01 already gave that behavior.
- Task 3: both peer tests and both counter tests failed. The maintenance, front end and `peers.rs` tests were not run before their code.
- Task 2: there was no failing run before the code. The table above takes its place.
- Stop: the new test failed with a timeout after 20 s, so the daemon really did not stop.

## Manual check (debug build, 100 kB of random bytes)

- Eight puts one after the other: 0.51 s. Eight puts at the same time: 0.06 s. All had the same content.
- Stdout has the ready line only. A client that goes away in a put gives one WARN line on stderr.

## Deviations from Plan

**1. [Addition, asked for by the orchestrator] The stop is bounded.** A client that stalls in a put did hold up the stop without end. Now `daemon.rs` gives open requests 5 s on the injected clock, then answers the queued puts and ends the rest. The test `a_client_that_stalls_in_a_put_does_not_hold_up_the_stop` runs the real daemon on the system clock, so it takes about 5 s. The daemon target has 13 tests now, not 12.

**2. [Tests] Five more tests than the plan lists:** `an_entry_with_another_length_is_a_miss_and_is_removed`, `a_fault_after_the_first_byte_breaks_the_body`, `a_dropped_put_does_not_hurt_its_group`, `a_put_after_the_stop_is_an_error`, `stop_ends_the_maintenance_loop`. The first two and the last are rules of the plan that had no named test.

**3. [Test] `a_client_that_goes_away_after_its_last_byte_does_not_hurt_the_group`** drops a put that is alone in its group, and the other puts are in the next group. At the engine no event tells that a put has reached the queue. `a_dropped_put_does_not_hurt_its_group` in `commit.rs` covers one shared group.

**4. [Log] Faults in a get and puts that were not stored are logged too**, not only failed maintenance runs. Without it nobody could see why an entry is a miss. Keys are not in the log.

**5. [TDD] There is no RED evidence record**, for the same reason as in plan 02-01: `gsd_run check tdd-red-evidence` does not read the output of `cargo test`.

No Rule 4 change, no package outside the audit table, no auth gate, no stub.

## For the next plans

- **02-03:** `maintain_every` is read one time, in `Engine::start`. `maintain` runs in `spawn_blocking`, so it may block. After a stop, one `maintain` call can still run until the runtime ends.
- **02-03:** With `commit_wait` above zero on a `VirtualClock`, a put and `Engine::stop` wait until the test moves the clock. Use `Duration::ZERO` when the wait is not the subject. The maintenance loop holds one pending sleep all the time.
- **02-03:** `MemStore::reopen` raises the epoch, and blobs that are not durable are gone. `MemStore::open` finds a blob also before its sync. Epochs start at 0 there and at 1 in SliceStore.
- **02-03:** `VirtualClock::sleep_blocking` must not run on an async thread; `spawn_blocking` is fine.
- **02-03:** The daemon tests count 13 now.
- **02-04:** `Cache::stats` exists and gives the six counters. `Stats` has no serde yet. Uptime needs the value of `clock.now()` at the start.
- **02-04:** The log level is fixed at info in `daemon.rs`.
- **02-04:** A put whose client closes the connection is counted as an error when the engine sees the broken body. If the HTTP server drops the request first, nothing counts it. This case was not tested.
- **Phase 4:** A get waits for `peers_with` with no deadline. With the empty peer list that costs nothing, but a real `Transport` needs a deadline on the clock.
- **Phase 4:** `bytes_served_peers` is a constant 0 in `Engine::stats`.
- **All:** A get reads an entry of more than 1 MiB two times: one time for the check and one time for the answer.

## Self-Check: PASSED

All files of the list exist, and all commits of the table are in the branch.
