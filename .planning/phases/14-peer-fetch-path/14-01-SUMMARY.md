---
phase: 14-peer-fetch-path
plan: 01
subsystem: core
tags: [peer, deadline, stats, PeerCounters, virtual-clock]

requires: []
provides:
  - "slicecache_api::PeerCounters (Clone handle of four atomic counts: timeouts, faults, skipped, switches)"
  - "Stats fields peer_timeouts, peer_faults, peers_skipped, peer_switches (JSON keys of slicecache stats --json)"
  - "slicecache_core::FETCH_CEILING (10 s deadline of each transport.fetch)"
  - "slicecache_core::Parts::peer_counters; daemon::engine takes a PeerCounters"
  - "slicecache stats lines: peer timeouts, other peer faults, peers skipped by breaker, switched to another peer"
affects: [14-03, 14-07, 14-08]

actuals:
  tokens: 7600     # chars/4 over the realized diff (30,319 chars)
  tasks: 3
  commits: 3
plan_head_before: 1d7e546d6870374ea38fa02c3bf7ddd4994e6876
plan_head_after: fe45a012792280b25a5ab397eec5cc6352d120c5

tech-stack:
  added: []
  patterns:
    - "A private Late type from within(): a late answer is told apart from an error answer by type, never by error text"
    - "One counting point (Engine::rest) for find and copy faults: Late adds a timeout, Missing adds nothing, any other answer adds a fault"
    - "The peer-count handle lives in Parts and is made at the composition root; Engine::stats reads parts.peer_counters"

key-files:
  created: []
  modified:
    - crates/slicecache-api/src/lib.rs
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/src/fetch.rs
    - crates/slicecache-core/src/lib.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache-core/tests/timings.rs
    - crates/slicecache-store-slicefs/tests/engine.rs
    - crates/slicecache-store-slicefs/tests/reopen.rs
    - crates/slicecache/src/daemon.rs
    - crates/slicecache/src/sccache_main.rs
    - crates/slicecache/src/lib.rs
    - crates/slicecache/tests/stats.rs

key-decisions:
  - "within() returns Result<T, Late>; the COPY_WAIT path maps Late to the same Unavailable error as before, so its behavior and the errors count do not change, and a COPY_WAIT expiry is never a peer timeout"
  - "The engine reads the counters from parts.peer_counters; it has no second field for them"
  - "A copy that failed with Error::Missing does not arm the switch flag, because Missing is no fault; only a copy after a real peer fault adds a switch"
  - "The drop guard (a get that ends in the middle of a copy) counts a peer fault, not a timeout"

patterns-established:
  - "Peer fault kinds: PeerFault::Late and PeerFault::Answer(Error), private to fetch.rs"

requirements-completed: [PEER-03]

coverage:
  - id: D1
    description: "A fetch with no answer ends the copy at FETCH_CEILING (10 s on the virtual clock), and the get is a miss at exactly that time with one peer timeout and no other fault"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_fetch_with_no_answer_ends_at_its_deadline"
        status: pass
    human_judgment: false
  - id: D2
    description: "slicecache stats and stats --json show peer_timeouts, peer_faults, peers_skipped, peer_switches"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/stats.rs#stats_count_hits_misses_puts_and_bytes, the_text_has_the_same_numbers_as_the_json"
        status: pass
    human_judgment: false
  - id: D3
    description: "The PeerCounters handle given in Parts is the one the engine counts in"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#the_counters_of_the_parts_are_the_ones_counted"
        status: pass
    human_judgment: false
  - id: D4
    description: "Each kind of peer fault is counted (timeout, fault, skipped, switch); Error::Missing never"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#each_kind_of_peer_fault_is_counted"
        status: pass
    human_judgment: false

duration: 75min
completed: 2026-12-30
status: complete
---

# Phase 14 Plan 01: Peer fetch deadline and peer fault counts Summary

**Each peer fetch now has a 10 s deadline (`FETCH_CEILING`) on the injected clock. Late answers, other peer faults, skipped peers and switches go into one `PeerCounters` handle that the composition root makes. `slicecache stats` (text and JSON) shows the four counts.**

## Performance

- Duration: about 75 min (most of it was cargo builds of the `slicecache` binary for the stats tests)
- Tasks: 3 of 3
- Files modified: 12

## Accomplishments

- `slicecache_api::PeerCounters`: a `Clone + Default + Debug` handle (an `Arc` of four `AtomicU64`) with `add_timeout`, `add_fault`, `add_skipped`, `add_switch` and four getters. It is in slicecache-api so that the sccache storage (plan 14-03) can read it without slicecache-core.
- `fetch.rs`: `FETCH_CEILING` = 10 s (exported). Each `transport.fetch` in `copy` runs under it. `within()` now returns `Result<T, Late>`, and the private `PeerFault::{Late, Answer(Error)}` tells a late answer apart from an error answer. `Engine::rest` is the one counting point: `Late` adds a timeout, `Answer(Missing)` adds nothing and does not rest, any other answer adds a fault. Where resting peers are dropped from the candidates, each one adds a skip. A copy that starts after an earlier copy of the same get failed with a peer fault adds a switch. The rest rule (`REST` after one fault) is unchanged; 14-07 replaces it.
- `Parts::peer_counters`; `daemon::engine(.., peer_counters)`. `serve` makes one handle. `sccache_main::storage` makes one next to `DirectCounters`, keeps it in the variable `peer_counters` (for `SccacheStorage::new` in 14-03), and moves a clone into the `opens` closure. All five `Parts` literals have the field.
- `Stats` gets four `#[serde(default)]` fields. `stats_text` has four lines after "wrong chunks of peers" in the group "Since the daemon started".

## Task Commits

1. Task 1 (tracer): a fetch with no answer ends at FETCH_CEILING and counts a peer timeout: `56bc3cb`
2. Task 2: the composition root gives the PeerCounters handle to the engine through Parts: `8cc979d`
3. Task 3: count peer faults, skipped peers and switches in slicecache stats: `fe45a01`

## TDD red results (test first, each seen failing before the code)

- Task 1: `cargo test -p slicecache-core --test engine a_fetch_with_no_answer_ends_at_its_deadline` did not compile: `unresolved import slicecache_core::FETCH_CEILING`, `struct Stats has no field named peer_timeouts`, `no field peer_timeouts on type Stats` (3 errors).
- Task 2: `cargo test -p slicecache-core --test engine the_counters_of_the_parts` did not compile: `struct Parts has no field named peer_counters`.
- Task 3: `cargo test -p slicecache-core --test engine each_kind` did not compile: `Stats has no field named peer_faults / peers_skipped / peer_switches` (6 errors on missing fields).

The red commits were not made separately, because a test file that does not compile would break the build of the branch for the other wave-1 executor. Each task is one commit with its tests (orchestrator rule: one atomic commit per task).

## Test results

- `cargo test -p slicecache-core --test engine`: 68 passed (65 before, plus 3 new tests).
- `cargo test -p slicecache-api -p slicecache-core -p slicecache-store-slicefs`: all targets pass (52 + 3 + 68 + 12 + 9 + 10 + 1 + 6 + 8 + 12, 0 failed).
- `cargo test -p slicecache --test stats`: 4 passed.
- `cargo test -p slicecache --lib`: 165 passed (after Task 2).
- `cargo clippy -p slicecache-api -p slicecache-core -p slicecache-store-slicefs -p slicecache --all-targets --locked --no-deps -- -D warnings`: exit 0. The only warnings are the existing rustc warnings of the `third_party/sccache` fork, which is not part of this plan.
- `cargo fmt --all -- --check` is clean, and `Cargo.lock` has not changed (T-14-SC).

## Decisions Made

- `within()` returns `Result<T, Late>`. The `COPY_WAIT` call maps `Late` to the same `Unavailable("no answer in time")` as before, so the whole-get limit and the `errors` count work as before, and a `COPY_WAIT` expiry is never a peer timeout.
- The engine reads `self.parts.peer_counters` and has no second field for the handle.
- A copy that failed with `Error::Missing` does not make the next copy a switch, because `Missing` is no fault.
- The drop guard counts a fault (it gives `Answer(Unavailable("a copy did not end"))`), not a timeout.

## Deviations from Plan

### Additions to tests (no change of scope)

**1. [Rule 2 - Correctness] The tests also check that a fault is never counted twice**
- Found during: Task 3 (advisor review)
- Issue: the test of the plan could not find a late answer counted as a timeout and as a fault both.
- Fix: `a_fetch_with_no_answer_ends_at_its_deadline` now also asserts `peer_faults == 0`. `each_kind_of_peer_fault_is_counted` compares all four counts as one tuple after each step. `a_peer_rests_when_the_client_stops_in_the_middle_of_its_copy` asserts `(peer_faults, peer_timeouts) == (1, 0)` (the drop guard is a fault, not a timeout). The `Missing` case uses two peers, so it also shows that no switch is counted.
- Files modified: crates/slicecache-core/tests/engine.rs
- Commit: fe45a01

**2. `a_copy_that_takes_too_long_is_a_miss_and_gives_its_space_back`**: unchanged assertions. Its doc comment now says that `FETCH_CEILING` ends the copy before `COPY_WAIT`, and that 14-08 gives `COPY_WAIT` its own test (plan item 7).

Otherwise the plan was executed as written.

## Issues Encountered

- One test did not compile: `tokio::join!(s.get(&key("key")), wait)` dropped a temporary key while it was still borrowed (E0716). Fixed by binding the key first, as the other tests do.

## Known Stubs

None. Every new count has a real counting point and a test.

## Threat Flags

None. No new network endpoint, file access or schema at a trust boundary. T-14-01 and T-14-02 are mitigated as the threat register says.

## Next Phase Readiness

- 14-03 can give `peer_counters` (already a variable in `sccache_main::storage`) to `SccacheStorage::new` and show the `--show-stats` lines.
- 14-07 can replace `Resting` with `PeerHealth` and keep the counting points in `Engine::rest`, the candidate filter and the switch flag.

## Self-Check: PASSED (after the rebase onto 14-02, all plan tests and clippy were run again: same counts, all green)

- All 12 modified files exist; commits 56bc3cb, 8cc979d and fe45a01 are ancestors of HEAD.
