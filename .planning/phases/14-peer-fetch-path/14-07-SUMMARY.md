---
phase: 14-peer-fetch-path
plan: 07
subsystem: core
tags: [peer, deadline, circuit-breaker, health, PEER-03]

requires:
  - "14-01: FETCH_CEILING, the Late marker of within(), PeerCounters and its four counting points"
  - "14-04: IDLE_CLOSE (15 min) in slicecache-net-libp2p, the value of the stale limit"
  - "14-06: copy_from_any gives the Blob; Engine::settled; unless_hung"
provides:
  - "health.rs: PeerHealth (find and fetch averages, fault count, trips, skip end, probe) on times of the injected clock; Admit { Ask, Probe, Skip }"
  - "Exported constants FIND_FLOOR (250 ms), FETCH_FLOOR (1 s), REST_CAP (10 min); crate constants FAULTS_TO_SKIP (3), MULTIPLIER (4), STALE (15 min = IDLE_CLOSE)"
  - "copy_from_any admits each candidate; each find runs under find_deadline and each fetch under fetch_deadline of its peer"
  - "The Asked drop guard replaces Resting and RestOnDrop: a stopped copy is one fault of its peer; a probe with no result is freed"
  - "MemTransport::finds_of and fetched_of; ScriptedPeer (Answer, Freeze, Delay, Fail per call) in tests/engine.rs"
affects: [14-08]

actuals:
  tokens: 13400    # chars/4 over the realized diff (53,581 chars)
  tasks: 3
  commits: 3       # git rev-list --count plan_head_before..plan_head_after (the summary commit comes after)
plan_head_before: 157b29ea28dec51dcc39ead3d1dc65d69e35c930
plan_head_after: 3f1da1a9250f256514840a0730a31dcc0506cbec

tech-stack:
  added: []
  patterns:
    - "A per-peer policy part with no clock inside: each call gets the time of the injected clock"
    - "A drop guard per get ends what the get started (a probe, a copy) when the get is dropped"
    - "Virtual-clock bound tests: advance to 1 ms before the deadline, check that both sleeps still wait, then advance 1 ms"

key-files:
  created:
    - crates/slicecache-core/src/health.rs
  modified:
    - crates/slicecache-core/src/lib.rs
    - crates/slicecache-core/src/fetch.rs
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/src/mem.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache/tests/peers.rs
    - docs/setup.md
    - docs/cpp.md

key-decisions:
  - "Only a whole success of a peer in a get sets its fault count back: a find that says it has nothing, or a copy that ends well. A find that gives an offer, and each fetched batch, are only time samples. Else a peer that answers finds (or the first batch) and then freezes would never be skipped"
  - "A fault of a peer that is skipped and not probed changes nothing, so a burst of faults from gets that run at the same time does not make the skip longer"
  - "A fault in a probe skips the peer again at once, for twice as long (30, 60, 120, 240, 480, 600, 600 s)"
  - "The counting of timeouts and faults stays in fetch.rs (Engine::charge), not in health.rs: health.rs knows no counters"
  - "Warn only when a fault starts a skip; other faults are debug lines"

requirements-completed: []   # PEER-03 is complete after 14-08 (failover, B2 and B4)

coverage:
  - id: B1
    description: "A peer that does not answer a find adds at most its find deadline (FIND_WAIT) to a get; with a good peer too the hit comes at once"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#peer_health_a_frozen_find_costs_its_deadline_only"
        status: pass
    human_judgment: false
  - id: B3
    description: "A slow fetch that ends before its deadline is no fault; the deadline follows the answer times"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#peer_health_a_slow_fetch_is_no_fault"
        status: pass
      - kind: unit
        ref: "crates/slicecache-core/src/health.rs#the_deadline_is_four_times_the_average_between_floor_and_ceiling"
        status: pass
    human_judgment: false
  - id: B5
    description: "After 3 faults in a row a peer is not asked until its skip ends, and each get that leaves it out counts in peers_skipped"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#peer_health_three_faults_skip_the_peer"
        status: pass
    human_judgment: false
  - id: B6
    description: "A success resets the fault count"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#peer_health_a_success_resets_the_count"
        status: pass
    human_judgment: false
  - id: B7
    description: "After the skip one get tests the peer; a fault there skips it again for twice as long, up to REST_CAP"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#peer_health_after_the_skip_one_get_tests_the_peer"
        status: pass
      - kind: unit
        ref: "crates/slicecache-core/src/health.rs#a_failed_probe_doubles_the_skip_up_to_the_cap"
        status: pass
    human_judgment: false
  - id: B8
    description: "Error::Missing is never a fault"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_peer_that_has_just_removed_the_entry_does_not_rest"
        status: pass
      - kind: unit
        ref: "crates/slicecache-core/src/health.rs#missing_is_no_fault"
        status: pass
    human_judgment: false

duration: 20min   # 03:03 UTC to about 03:21 UTC on 2026-12-30
completed: 2026-12-30
status: complete
---

# Phase 14 Plan 07: Peer deadlines and circuit breaker Summary

**Each find and each fetch of a peer now has a deadline of its own: 4 times the recent average answer time of that peer, between a floor and a ceiling (find 250 ms to 1 s, fetch 1 s to 10 s). After 3 faults in a row a peer is skipped for 30 s; then one get tests it, and a failed test doubles the skip up to 10 minutes. `PeerHealth` in `health.rs` replaces the one-fault `Resting` map.**

## Accomplishments

- `crates/slicecache-core/src/health.rs` (new): `PeerHealth` with `admit`, `find_deadline`, `fetch_deadline`, `found`, `fetched`, `fault` and `probe_ended`. The time comes from the caller (the injected clock); the part has no clock. An average older than `STALE` (15 min, equal to `IDLE_CLOSE` of slicecache-net-libp2p, coupled by its doc comment) counts as none, so the ceiling is the deadline again.
- `fetch.rs`:
  - `copy_from_any` asks `PeerHealth::admit` for each candidate. `Skip` adds to `peers_skipped`. `Probe` is asked as usual and is noted in the drop guard.
  - Each find runs under `find_deadline`, and each `transport.fetch` under `fetch_deadline`. A fetch that answers adds a time sample with `fetched`.
  - `Engine::charge` replaces `Engine::rest`. It keeps the 14-01 counting points (late answer: timeout; other error: fault; `Missing`: nothing), and gives the fault to `PeerHealth::fault`.
  - The `Asked` drop guard replaces `RestOnDrop`. It ends each probe that the get did not end, and a copy that the get stopped in the middle is one fault of its peer (not a timeout).
  - `Resting`, `RestOnDrop` and `within(FIND_WAIT, ..)` are gone. `FIND_WAIT`, `FETCH_CEILING` and `REST` stay in fetch.rs as the two ceilings and the first skip.
- `Engine` holds `health: PeerHealth` in place of `resting`.
- `MemTransport::finds_of(&PeerId)` and `fetched_of(&PeerId)` (the global counts stay).
- `tests/engine.rs`: `ScriptedPeer` wraps a real engine and the test clock, with a script of `Act::{Answer, Freeze, Delay, Fail}` for finds and for fetches (`fetches(acts, then)`, so "freeze from fetch call N" is `fetches(vec![Act::Answer; N - 1], Act::Freeze)`). The helper `frozen_get` checks that a get is still waiting 1 ms before the deadline and ends at it.
- Docs: docs/setup.md bullet "A slow or dead peer" and docs/cpp.md bullet "Slow" give the deadlines, the 3-fault rule, the doubling skip and its cap, and link to "Slow or broken peers". The comment of `a_daemon_goes_on_when_its_peer_is_killed_and_finds_it_again` tells the new rule (assertion unchanged).

## Task Commits

1. Task 1: PeerHealth part with adaptive deadlines and a 3-fault breaker: `60f5821`
2. Task 2: finds and fetches use per-peer deadlines and the 3-fault breaker: `bddae44`
3. Task 3: the peer deadlines and the breaker in setup and cpp docs: `3f1da1a`

## Test-first results (red)

- Task 1, `health::` unit tests: written before the code. With the module only holding the tests, the lib test target did not compile (82 errors: `cannot find type PeerHealth`, `cannot find value FETCH_FLOOR`, `FIND_FLOOR` and others).
- Task 2, tests and test support written before the fetch.rs change and run against the old code (1-fault rest, fixed `FIND_WAIT` and `FETCH_CEILING`). The run printed only FAILED or "running for over 60 seconds"; the causes in brackets below are inferred from the old code, not read from the output:
  - `a_peer_rests_after_three_copies_that_the_client_stops`: FAILED (the second get did not ask the resting peer).
  - `each_kind_of_peer_fault_is_counted`: FAILED (the counts after one fault).
  - `peer_health_three_faults_skip_the_peer`, `peer_health_a_success_resets_the_count`, `peer_health_after_the_skip_one_get_tests_the_peer`, `a_peer_that_does_not_say_what_it_has_holds_up_three_gets_only`, `a_copy_that_takes_too_long_is_a_miss_and_gives_its_space_back`: hung (the old code rested the peer after one fault, so the second get never asked it, and the test waited for a find that never came). The run was stopped by hand. After that, `frozen_get` waits through `unless_hung`, so a regression of this kind is now a failure with "the peer is not asked", not a hang.
  - `peer_health_a_frozen_find_costs_its_deadline_only` (B1) and `peer_health_a_slow_fetch_is_no_fault` (B3): passed on the old code too. The old fixed deadlines (1 s find, 10 s fetch) already met these two bounds. The tests guard them for the new adaptive deadlines.
  - `a_peer_that_has_just_removed_the_entry_does_not_rest` (B8): green before and after.

No separate red commits were made: each task is one commit with its tests (orchestrator rule, as in 14-01).

## Old tests changed to the new rule (not deleted)

- `a_peer_that_does_not_say_what_it_has_holds_up_one_get_only` is now `a_peer_that_does_not_say_what_it_has_holds_up_three_gets_only`: three gets wait for its find deadline, the fourth does not ask it, and after `REST` one get tests it again. The old name was false under the 3-fault rule.
- `a_peer_rests_when_the_client_stops_in_the_middle_of_its_copy` is now `a_peer_rests_after_three_copies_that_the_client_stops`: a dropped copy is one fault; three of them skip the peer. Counts `(0, 3, 1, 0)`.
- `each_kind_of_peer_fault_is_counted`: each fault comes three times before the skip. The tuples are `(0, 2n, 0, n)`, then `(n, 6, 2n, 3)`, then `(3, 6, 9, 3)` with 9 finds.
- `a_copy_that_takes_too_long_is_a_miss_and_gives_its_space_back`: the second get now asks the peer again (one fault does not skip it), so it also advances the clock, and `finds` is 2. Plan 14-08 gives this test its final form.

## Test results

- `cargo test -p slicecache-core -p slicecache-store-slicefs`: core lib 67 (12 new `health::`), contract 3, engine 80 (75 before + 5 new), timings 12; slicefs lib 10, collect 13, engine 1, folder 6, reopen 8, store 13. All pass.
- The core engine target ran 3 more times in a row: all pass.
- `cargo test -p slicecache --test peers`: 5 passed.
- `cargo clippy -p slicecache-core -p slicecache --all-targets --locked --no-deps -- -D warnings`: exit 0. The only warnings are the old rustc warnings of the `third_party/sccache` fork.
- `cargo fmt --all -- --check`: clean. `Cargo.lock` did not change, and no package was added (T-14-SC).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A find answer and a fetched batch do not reset the fault count**
- **Found during:** Task 1 (design), before code.
- **Issue:** The research sketch resets the count on each `found` and each `fetched`. Then a peer that answers its finds (or its first batch) and freezes later would have the count set back in each get and would never be skipped. Two tests of the plan show this case (`a_peer_rests_..._client_stops`, `each_kind_of_peer_fault_is_counted`).
- **Fix:** `found` (sample + reset) is called when the find says "nothing here", or when the copy from that peer ends well (with the find time). A find with an offer gives no reset by itself. `fetched` is a time sample only. Unit test `a_fetch_sample_alone_does_not_reset_the_count`.
- **Files modified:** `crates/slicecache-core/src/health.rs`, `crates/slicecache-core/src/fetch.rs`
- **Commit:** `60f5821`, `bddae44`

**2. [Rule 2 - Missing functionality] Faults during a skip change nothing**
- **Found during:** Task 1.
- **Issue:** Many gets of a build can ask a frozen peer at the same time. Without a rule, each late fault after the trip would trip again and push the skip to the cap.
- **Fix:** A fault of a peer that is skipped and not probed returns false and changes nothing. Unit test `faults_during_a_skip_change_nothing`.
- **Commit:** `60f5821`

**3. [Rule 2] A probe with no result is freed**
- **Found during:** Task 2.
- **Issue:** A probe could stay "running" for ever when its get ended for another reason (another peer won, `Fault::Here`, `COPY_WAIT`, the client went away, or a `Missing` answer). Then no get would ever test the peer again.
- **Fix:** The `Asked` guard calls `PeerHealth::probe_ended` for each probe of the get that has no success or fault. Unit test `a_probe_that_ends_with_no_answer_lets_the_next_get_probe`.
- **Commit:** `bddae44`

**Other notes**
- health.rs has 12 unit tests, not 9: the three above are added.
- The plan's key link names `add_skipped` in health.rs. The counters are called in fetch.rs (`copy_from_any` for skips, `Engine::charge` for timeouts and faults), at the same 14-01 counting points. health.rs has no counter handle.
- The test `a_copy_that_takes_too_long_is_a_miss_and_gives_its_space_back` was not in the plan's list of changed tests, but it also assumed a rest after one fault (see above).

## Known Stubs

None.

## Next Phase Readiness

- Plan 14-08 can build the failover loop on `Asked` (it already tracks the copying peer and the probes) and on `ScriptedPeer` (`fetches(vec![Act::Answer; n], Act::Freeze)` for B2).
- No engine test fails yet if `copy` used `FETCH_CEILING` in place of `fetch_deadline`: B3 also passes with the fixed ceiling. The unit tests cover the fetch deadline; B2 of 14-08 (a freeze after a fast first batch ends at `FETCH_FLOOR`) gives the engine-level check. The find side is covered by B6 (`FIND_FLOOR` after a fast find).
- A find answer that waits unpolled while the copy of another peer runs gets a `took` that includes that copy. This can only make the average of that peer longer (up to the ceiling), so the bounds hold. The joint polling of finds and copy in 14-08 removes it.
- The `cpp_faults.rs` comment "FIND_WAIT (1 s) in fetch.rs" is still true (the find ceiling); that test was not run here.

## Self-Check: PASSED

- Files: `crates/slicecache-core/src/health.rs` exists; all modified files are in the three commits.
- Commits `60f5821`, `bddae44`, `3f1da1a` are ancestors of HEAD.
