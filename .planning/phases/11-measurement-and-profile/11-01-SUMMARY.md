---
phase: 11-measurement-and-profile
plan: 01
subsystem: measurement
status: complete
tags: [timings, jsonl, daemon, sccache, measurement]
requires: []
provides:
  - "slicecache-api: Timings trait, StageRecord, Stages, Op, Outcome"
  - "slicecache-core: Parts.timings; a get records lookup and read stage times"
  - "slicecache: JsonlTimings writer, --timings / SLICECACHE_TIMINGS"
affects: [11-02, 11-03, 12, 13, 14, 15, 16]
tech-stack:
  added: []
  patterns:
    - "Injected Timings part, opened only in the composition root (daemon::engine)"
    - "Bounded sync_channel + try_send + writer thread: a request never waits for the file"
key-files:
  created:
    - crates/slicecache/src/timings.rs
    - crates/slicecache/tests/timings.rs
  modified:
    - crates/slicecache-api/src/lib.rs
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache-store-slicefs/tests/engine.rs
    - crates/slicecache-store-slicefs/tests/reopen.rs
    - crates/slicecache/src/config.rs
    - crates/slicecache/src/daemon.rs
    - crates/slicecache/src/lib.rs
    - README.md
    - docs/cpp.md
decisions:
  - "A get records Hit for a local hit and Miss for a local miss with no peer copy; a peer copy and a fault get no record yet (plan 11-02 adds Peer and Error)"
  - "find() stays as a thin wrapper over find_timed(), so fetch.rs (not in this plan) is unchanged"
  - "JsonlTimings::dropped() is #[cfg(test)]: the file carries the count in its dropped lines, and clippy -D warnings refuses an unused pub fn in the binary crate"
  - "from_environment's absolute-path check moved into check_absolute(&ConfigArgs), so the relative-path refusal is unit-tested without set_var"
  - "--timings given as a flag to the daemon is made absolute in resolve(), like --store"
metrics:
  duration: 25 min
  completed: 2026-12-26
estimate:
  tokens: 80000
  tasks: 2
actuals:
  tokens: 8900    # git diff f94e45d..ffaa278 | wc -c = 35477, / 4
  tasks: 2
  commits: 5
plan_head_before: f94e45df28f208ee0abd5b60d0f1ef0b7c50a23f
plan_head_after: 33d3e70d552b08dc6493440f7f90fae6659f3f8d
---

# Phase 11 Plan 01: Stage timings (SLICECACHE_TIMINGS) Summary

With `SLICECACHE_TIMINGS=<absolute file>`, the daemon and the sccache server of slicecache append one JSON line per get (format version 1, 14 fields, `lookup_us` and `read_us` measured on the injected clock) through a bounded queue and a writer thread that never blocks a request; off by default, with no clock reads and no record when off.

## What was built

- **API** (`crates/slicecache-api/src/lib.rs`): `Op`, `Outcome`, `Stages` (Default = zero), `StageRecord`, `trait Timings: Send + Sync { fn record(&self, StageRecord) }`.
- **Engine** (`crates/slicecache-core/src/engine.rs`): `Parts.timings: Option<Arc<dyn Timings>>`. `find_timed` times `index.get` (lookup) and `open_checked` (read) inside the blocking closure with a clone of `parts.clock`, only when timings are set. `Cache::get` builds one `StageRecord` (`at` = clock at start, `total` = end - start).
- **Writer** (`crates/slicecache/src/timings.rs`): `JsonlTimings::open` uses `rustix::fs::open` with `WRONLY | APPEND | CREATE | NOFOLLOW | CLOEXEC`, mode 0600, no truncate, no folder made. `QUEUE = 4096`. `record` uses `try_send`; a full queue or a dead writer increments an `AtomicU64`. The thread writes lines through a `BufWriter`, and when the queue is empty it writes `{"v":1,"op":"dropped","count":N}` if the count changed, then flushes. A write error logs one warning and ends the thread.
- **Setting** (`crates/slicecache/src/config.rs`): `--timings FILE` / `SLICECACHE_TIMINGS`, `Config.timings`, must be absolute in `from_environment`, in `SERVER_SETTINGS` (now 6 names).
- **Composition root** (`crates/slicecache/src/daemon.rs`): `daemon::engine` opens `JsonlTimings` when `config.timings` is set; an open error logs a warning and the cache runs without timings. The sccache server gets it through the same `daemon::engine`.
- **README**: settings row and one sentence about the file contents.

## Commits

| Task | Commit | Message |
|------|--------|---------|
| 1 (RED) | 7a532d8 | test(11-01): add failing tests for SLICECACHE_TIMINGS through the daemon and the sccache server |
| 1 | e601f16 | feat(11-01): write a JSON line of stage times per get to SLICECACHE_TIMINGS |
| 2 | ffaa278 | feat(11-01): harden the timings writer and add the README row |
| - | cacfc6a | docs(11-01): add the plan summary |
| - | 33d3e70 | docs(11-01): list SLICECACHE_TIMINGS among the settings the helper passes to its server |

## Tests run (all at CARGO_BUILD_JOBS=4, nice 15, RUSTC_WRAPPER empty)

- `cargo test -p slicecache --test timings`: 3 passed (daemon hit+miss lines, no variable means no file, sccache server writes `sccache-*` get lines)
- `cargo test -p slicecache --lib`: 119 passed (includes 6 writer unit tests, `config_a_relative_timings_file_in_the_environment_is_refused`, `each_setting_is_passed_to_the_server_of_the_helper_or_not_on_purpose`)
- `cargo test -p slicecache-core`: all passed (23 + 3 + 48)
- `cargo test -p slicecache-store-slicefs -p slicecache-api`: all passed
- `cargo test -p slicecache --test stats --test sccache`: 4 + 34 passed (no change in hit, miss and stats behaviour)
- `cargo clippy --workspace --all-targets -- -D warnings`: clean (only the existing warnings of the sccache fork, which is not a workspace member)
- `cargo fmt --check` on the changed crates: clean
- RED check at 7a532d8 (tests only, old code): `cargo test -p slicecache --test timings` gave 1 passed, 2 failed. The daemon test and the sccache-server test failed with "fewer than N get lines" (timings.rs:48); the no-variable test passed, as expected.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `JsonlTimings::dropped` is test-only**
- **Found during:** Task 2 (workspace clippy)
- **Issue:** `pub fn dropped` in the binary crate had no caller outside the tests, so `clippy -D warnings` failed with dead code.
- **Fix:** `#[cfg(test)]` on the method. The count reaches users through the dropped lines in the file.
- **Commit:** ffaa278

**2. [Rule 3 - Testability] `check_absolute` split out of `from_environment`**
- **Found during:** Task 1
- **Issue:** the relative-path behaviour needed a test, and `set_var` is unsafe in edition 2024 and racy between tests.
- **Fix:** the loop over the env paths is now `check_absolute(&ConfigArgs)`, called by `from_environment`; a unit test calls it.
- **Commit:** e601f16

**3. [Rule 2 - Docs] docs/cpp.md lists SLICECACHE_TIMINGS among the server settings**
- **Found during:** final check of other places that list the settings
- **Issue:** docs/cpp.md named the five settings that the ccache helper passes to its server; `SERVER_SETTINGS` now has six.
- **Fix:** added `SLICECACHE_TIMINGS` to that sentence. docs/cpp.md is not in the plan's file list.
- **Commit:** 33d3e70

### TDD order

- Task 1: the RED commit (7a532d8) came first, and the RED run was done afterwards by a checkout of 7a532d8 (result above), not before the code was written.
- Task 2 has no separate RED commit: its unit tests and its code are both in ffaa278.

### Plan ambiguity resolved

- The plan says both "outcome Hit for a local hit or Miss otherwise" and "do not record the peer, body, put or error cases yet". The code records `Hit` for a local hit and `Miss` only for a local `Ok(None)` with no peer copy. A peer copy and a fault (`Err`) write no line yet; plan 11-02 adds `Peer` and `Error`.
- The blocking-sink unit test first sends one record and waits until the sink blocks, then sends capacity + 10 records, so exactly 10 are dropped (the plain "capacity + 10" form can give 9, because the writer has already taken one).
- The sccache-server test uses a two-crate project (a library and a program) like `tests/sccache.rs`, because a program alone does not reach the cache with `SCCACHE_CACHE_LINKED=0`.

## Threat Flags

None beyond the plan's threat model (T-11-01 to T-11-03 are mitigated as planned: NOFOLLOW, append only, mode 0600, no folder made, relative path refused; 14 fields only, no contents or paths; bounded queue with try_send).

## Known Stubs

None. `body`, `peer`, `write` and `sync` stay 0 by design until plan 11-02.

## Self-Check: PASSED

- Files: crates/slicecache/src/timings.rs, crates/slicecache/tests/timings.rs exist.
- Commits 7a532d8, e601f16, ffaa278, cacfc6a, 33d3e70 are ancestors of HEAD; `git rev-list --count f94e45d..33d3e70` = 5.
