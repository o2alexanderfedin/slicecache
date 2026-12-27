---
phase: 12-lazy-durability
plan: 01
subsystem: engine
status: complete
tags: [durability, group-commit, lazy, pending-map, config, virtual-clock]
requires:
  - phase: 11-measurement-and-profile
    provides: "11-01 Timings trait and Parts.timings; 11-02 stage records in Engine::find and Engine::store"
provides:
  - "slicecache-core: pub enum Durability { Immediate, Lazy { interval, max_pending } } and Limits.durability"
  - "slicecache-core: GroupCommit lazy mode: pending map, submit_lazy, batch loop (interval on the injected clock, count wake, stop wake), lost_puts(), pending_len(), pending_entry()"
  - "slicecache-core: Engine::find reads the pending map before the index; commit_blob takes an Origin (client put or peer copy)"
  - "slicecache-core: MemIndex::{hold_commits, commit_started, release_commits}"
  - "slicecache: settings durability, sync_interval_ms, sync_max_pending (flag, env, file); all three in SERVER_SETTINGS"
  - "slicecache: tests/durability.rs, a lazy put through the real daemon, a hit before the sync, SIGTERM, restart"
affects: [12-02, 12-03, 12-04, 12-05, 12-06, 12-07, 14]
actuals:
  tokens: 14000
  tasks: 2
  commits: 3
plan_head_before: 54e6bae1e154765e01850115ef5244cd042a3e8c
plan_head_after: 85d63a838f6a8efd45e91285058fe0b7d401f150
tech-stack:
  added: []
  patterns:
    - "In lazy mode the pending map is the truth; the queue only wakes the loop (Message::Wake)"
    - "One authority removes a slot: the batch, after put_many and ended += 1, or when a sync shows another epoch; removal is by sequence number, so a newer put of the key stays"
    - "A get reads the pending map before the index, so a slot that is removed is always in the index already (no false miss)"
    - "A batch-count watch (batches) lets tests and back-pressure wait for the end of a batch without yield loops"
key-files:
  created:
    - crates/slicecache/tests/durability.rs
  modified:
    - crates/slicecache-core/src/commit.rs
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/src/fetch.rs
    - crates/slicecache-core/src/lib.rs
    - crates/slicecache-core/src/mem.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache-core/tests/timings.rs
    - crates/slicecache-store-slicefs/src/lib.rs
    - crates/slicecache-store-slicefs/tests/engine.rs
    - crates/slicecache-store-slicefs/tests/reopen.rs
    - crates/slicecache/src/config.rs
    - crates/slicecache/src/daemon.rs
key-decisions:
  - "A failed sync or a failed index write of a lazy batch removes no slot; the loop runs the next batch after one more interval, without a new put (it waits on recv only when the map is empty)"
  - "Only client puts (Origin::Put) count in lost_puts; a lost peer copy is removed but not counted"
  - "When the last batch at a stop fails, the slots that are left are dropped and counted as lost (give_up); plan 12-03 hardens the stop"
  - "A Notify wake starts a batch only when the pending count is at the limit or a Stop is queued; else the loop waits on the same interval (an old permit from the last batch must not start a batch early)"
  - "The stop closes the queue before the last snapshot, so each put whose send worked is in that snapshot, and a later put gets Unavailable"
  - "DurabilityMode (clap ValueEnum + serde lowercase) lives in config.rs; resolve builds core's Durability; sync_interval_ms and sync_max_pending of 0 are refused in resolve, so flag, env and file are all checked"
  - "Defaults: immediate on every OS; lazy interval 1000 ms and limit 256 (one batch costs about 100 ms on macOS, so about a tenth of one disk and a loss window near 1 s)"
requirements-completed: [DUR-01, DUR-02]
coverage:
  - id: D1
    description: "A lazy put through the real daemon is a hit with the exact bytes before its sync (index has 0 entries); SIGTERM ends the daemon in seconds; the next daemon has every entry"
    requirement: DUR-01
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/durability.rs#a_lazy_put_is_a_hit_before_its_sync_and_survives_sigterm"
        status: pass
    human_judgment: false
  - id: D2
    description: "The rules of a lazy batch: interval on the injected clock, count limit, newest put wins, removal after the index write, retry after a failed sync or index write, counted loss after a reopen, back-pressure at 4 times the limit, no early batch from an old wake, stop commits at once"
    requirement: DUR-02
    verification:
      - kind: unit
        ref: "cargo test -p slicecache-core --lib commit:: (23 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Settings durability, sync_interval_ms, sync_max_pending: default immediate, file, flag over file, unknown value refused with the file name, 0 refused"
    verification:
      - kind: unit
        ref: "cargo test -p slicecache --lib config (18 tests)"
        status: pass
    human_judgment: false
duration: 50min
completed: 2026-12-27
---

# Phase 12 Plan 01: Lazy durability in the engine Summary

**A daemon-wide `durability = "lazy"` setting makes a put answer after its last byte is in the store: the blob goes into an injected pending map that `Engine::find` reads before the index, and a batch on the injected clock (interval, count limit, or stop) keeps the order data, sync, index entry.**

## Performance

- **Duration:** about 50 min (23:12 to 00:02 local)
- **Tasks:** 2 of 2
- **Files modified:** 13 (1 created)

## Accomplishments

- `Durability` in `Limits`; `Immediate` keeps the old code path and is the default on every OS.
- `GroupCommit` lazy mode: `submit_lazy` (insert, send a wake, notify at the count limit, wait at 4 times the limit), the lazy loop with the stop wake, `commit_lazy` (snapshot under the `IndexWrites` lock, sync, epoch filter, `put_many`, `ended += 1`, then removal by sequence number), `lost_puts()`, `pending_len()`, `pending_entry()`.
- `Engine::find` asks `pending_entry` first. A pending entry goes through `open_checked` (full read and hash check), and a fault there does not touch the map or the index. The peer copy path (`copy_from_any` then `find`) works in lazy mode too.
- The `Held` of a lazy put stays in its slot. It is marked as stored after the index write, so `Room` keeps the space reserved and does not measure again.
- Three settings with flag, env and file forms. All three env names are in `SERVER_SETTINGS`.
- The real-daemon test: puts of 1 byte, 40 KiB and 3 MiB + 1 byte, exact bytes on each get, `entries` 0 in `stats --json`, SIGTERM exit 0 within 20 s (about 3 s at load 35), then every key is a hit after a restart with no durability env.

## Task Commits

1. **Task 1 (tracer): lazy put through the real daemon** - `a1e4131` (feat). It also holds all production code of Task 2 (back-pressure, lost-put counter, fault rules), because both tasks change the same functions.
2. **Task 2: the rules of a lazy batch** - `0c8d8e2` (test). The Task 2 unit tests and the `MemIndex` commit hooks.
3. **Fix found in review: an old wake started a batch early** - `85d63a8` (fix).

## Tests run

| Command | Result |
|---|---|
| `cargo test -p slicecache-core` (final tree) | lib 35, engine 49, timings 11, other 3: all pass |
| `cargo test -p slicecache-core --lib commit::` | 23 pass, run 5 times after the fix |
| `cargo test -p slicecache-store-slicefs` | 9, 10, 1, 6, 8, 8: all pass |
| `cargo test -p slicecache --test durability --test daemon --test stats` | 1, 19, 4: all pass |
| `cargo test -p slicecache --lib config` | 18 pass (6 new) |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 (final tree) |
| `cargo test --workspace --no-fail-fast` (at `0c8d8e2`, before the fix) | all pass except `the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start` (setup.rs), a known high-load failure on the base code; run alone at 00:00 it passes (load 147) |

Mutation checks (the code broken on purpose, then put back): with no back-pressure, `a_put_waits_when_four_times_the_limit_is_pending` fails; with slot removal before `put_many`, `a_slot_goes_only_after_the_index_write` and `a_failed_lazy_index_write_keeps_its_puts_for_the_next_batch` fail; with the old wake rule, `a_wake_of_the_last_batch_does_not_start_the_next_one_early` fails. The other rules have no such proof.

## Deviations from Plan

### Launcher overrides

- Cargo cutoff 05:30 (launcher) in place of the plan's "no cargo 00:00 to 06:00". The last cargo command ran at 00:00; no cargo ran after that.
- Commits are on the worktree branch `worktree-agent-a8329c2d8ec68b769`, not on `feature/phase-12-lazy-durability`. No push.
- STATE.md, ROADMAP.md and REQUIREMENTS.md are not touched (launcher rule). `gsd_run windows append` was not run, because it writes the shared `.planning/WINDOWS.md`, which is outside this plan's files.

### TDD

- **Tests and code were written together, with no separate RED commit.** The `tdd-red-evidence` classifier has no adapter for `cargo test` output, and a build failure is not RED by `tdd.md`. The proof that the tests check the rules is the mutation checks above. Commit mapping: `a1e4131` has all production code of both tasks; `0c8d8e2` has the Task 2 tests and the `MemIndex` hooks.

### Auto-fixed issues

**1. [Rule 1 - Bug] An old wake started a lazy batch early**
- **Found during:** review after Task 2.
- **Issue:** a put that reached the count limit while a batch ran left a `Notify` permit. The next wait then ended at once, and a batch synced one put before its interval. No put was lost, but it broke must-have 4 and would add syncs to the numbers of plan 12-02.
- **Fix:** the loop keeps one sleep per batch. On a wake it takes the queued messages; it starts the batch only when a Stop is queued or the pending count is at the limit, else it waits again on the same sleep. New test `a_wake_of_the_last_batch_does_not_start_the_next_one_early` (it reads the pending sleeps of the virtual clock; a real-time timeout is banned by clippy).
- **Files modified:** crates/slicecache-core/src/commit.rs
- **Commit:** `85d63a8`

**2. [Rule 1 - Bug] The back-pressure test could hang when it fails**
- **Found during:** Task 2 mutation check.
- **Issue:** the test polled the ninth put a second time after it had ended. That panics while a sync is held, and the test then hangs in place of a failure.
- **Fix:** poll the second time only when the first poll gave `Pending`.
- **Commit:** `0c8d8e2`

### Additions beyond the plan

- `give_up`: when the last batch at a stop fails, the slots that are left are dropped and counted in `lost_puts`, so an acknowledged put is never dropped without a count.
- Three more tests: `the_stop_commits_the_pending_puts_at_once` and `a_lost_copy_is_not_a_lost_put` (commit.rs), and `a_lazy_engine_serves_its_puts_and_peer_copies_before_their_sync` (crates/slicecache-core/tests/engine.rs), which covers the peer copy path through `Engine::find`.
- A failed lazy batch is logged with a warn line only. It does not add to `Stats.errors`, because `GroupCommit` has no access to the engine counters (plan 12-04 adds the stats).

## Known limits (for later plans)

- `SLICECACHE_DURABILITY=lazy` now reaches the sccache server through `SERVER_SETTINGS`, and that server has no drain at its exit yet (research F2). The default is immediate, so nothing changes unless a user sets lazy. A later plan of this phase adds the drain.
- The puts that arrive during the stop, the `Drop` drain, the commit before `begin_collect`, the pending log and the stats fields are for plans 12-03 and 12-04.
- Peers see a lazy entry only after its index write (`PeerService::offer` reads the index only). Phase 14 owns this.

## Threat Flags

None. No new network endpoint, file or trust boundary. T-12-01 (bytes of a pending entry go through `open_checked`), T-12-02 (a slot leaves only after its index write or as a counted loss) and T-12-03 (back-pressure at 4 times the limit; 0 refused) are in place and tested.

## Self-Check: PASSED

- FOUND: crates/slicecache/tests/durability.rs
- FOUND: .planning/phases/12-lazy-durability/12-01-SUMMARY.md
- FOUND: a1e4131, 0c8d8e2, 85d63a8 (ancestors of HEAD)
