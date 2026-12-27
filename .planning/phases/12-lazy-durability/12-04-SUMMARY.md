---
phase: 12-lazy-durability
plan: 04
subsystem: engine
status: complete
tags: [durability, lazy, pending-log, lost-puts, stats]
requires:
  - phase: 12-lazy-durability
    provides: "12-01 lazy mode (pending map, submit_lazy, lost_puts, pending_len); 12-03 commit_now, commit_pending_locked, the hardened stop, Drop for Engine"
provides:
  - "slicecache-api: trait PendingLog (append, rewrite with a snapshot closure that runs under the log lock, read)"
  - "slicecache-api: Stats.lost_puts and Stats.pending_puts (serde default); the new doc of Cache::put"
  - "slicecache-core: MemPendingLog (fail_next_append); Parts.pending_log"
  - "slicecache-core: Engine::start counts the lost puts of the last run from the log and clears it (in both modes)"
  - "slicecache-core: a lazy client put appends its record after its slot and before its ack; each lazy batch rewrites the log"
  - "slicecache-core: the lost-put counter is in GroupCommit (shared with Lazy), so a start in immediate mode can count"
  - "slicecache: FilePendingLog (<store>/pending.log, mode 0600, no symbolic link, O_APPEND, temp file and rename, bounded strict parse)"
  - "slicecache-store-slicefs: StoreFolder::pending_log_path"
  - "slicecache stats: 'lost puts' after 'errors', 'pending puts' in the Store section; JSON keys lost_puts and pending_puts"
affects: [12-05, 12-06, 12-07]
actuals:
  tokens: 14000
  tasks: 2
  commits: 4
plan_head_before: 836b2c4d5d9b2743916d779266761c5060035c9f
plan_head_after: d38336ece92bd7b93883fcccd09970eb1a45fbbe
tech-stack:
  added: []
  patterns:
    - "A rewrite takes its snapshot inside the lock of the log, and a put appends after its slot is in the map, so no record of a pending put can fall out of the file"
    - "The append runs in Engine::commit_blob after submit_lazy returns Ok, so a refused put is never logged and the unit tests that poll submit_lazy once still work"
key-files:
  created:
    - crates/slicecache/src/pending_log.rs
  modified:
    - crates/slicecache-api/src/lib.rs
    - crates/slicecache-core/src/mem.rs
    - crates/slicecache-core/src/lib.rs
    - crates/slicecache-core/src/commit.rs
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache-core/tests/timings.rs
    - crates/slicecache-store-slicefs/src/folder.rs
    - crates/slicecache-store-slicefs/src/lib.rs
    - crates/slicecache-store-slicefs/tests/engine.rs
    - crates/slicecache-store-slicefs/tests/reopen.rs
    - crates/slicecache/src/lib.rs
    - crates/slicecache/src/daemon.rs
    - crates/slicecache/tests/stats.rs
key-decisions:
  - "The append is in Engine::commit_blob after submit_lazy returns Ok, for Origin::Put only. The order is slot, wake send, append, ack. A refused put (failed send after the close) has no record, which removes the first over-count of the 12-03 notes"
  - "The lost-put counter moved from Lazy to GroupCommit (an Arc shared with Lazy). A daemon that ran lazy, got a SIGKILL and starts in the default immediate mode still counts the losses"
  - "Each lazy batch rewrites the log in commit_lazy after the IndexWrites lock is released (so the loop, commit_now and the stop all do it, also for an empty or failed batch); commit_pending_locked rewrites under the lock of the collection. No change to evict.rs was needed"
  - "give_up does not rewrite: after a failed last batch, the old process counts the slots and the log keeps them, so the next start counts them again (an over-count across two processes, documented in the module doc of commit.rs)"
  - "A failed append is +1 Counters.errors; a failed rewrite is +1 to a log_faults counter of GroupCommit that Engine::stats adds to errors; a failed read, index check or clear at the start is +1 Counters.errors and a warn line, and the start goes on"
  - "An index error during the start check is not counted as a lost put (not known, so the count stays a lower bound)"
  - "FilePendingLog reads at most 16 MiB as bytes and splits on newline, so one bad UTF-8 line does not lose the good lines; hex must be lowercase"
requirements-completed: [DUR-03]
coverage:
  - id: D1
    description: "MemPendingLog: append and read, last root of a key wins, rewrite keeps only the snapshot, a failed append adds nothing"
    requirement: DUR-03
    verification:
      - kind: unit
        ref: "cargo test -p slicecache-core --lib pending_log (4 tests mem_pending_log_*)"
        status: pass
    human_judgment: false
  - id: D2
    description: "FilePendingLog: round trip of three records (key of 1024 bytes, key with a space and a newline byte), torn last line ignored, 13 kinds of bad lines skipped with the good ones kept, a 1 MiB line skipped without a panic, last root wins, append after rewrite goes to the new file, empty rewrite gives an empty file, mode 0600 also after a rewrite over an old 0644 temp file, symbolic link refused and its target kept"
    requirement: DUR-03
    verification:
      - kind: unit
        ref: "cargo test -p slicecache --lib pending_log (8 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Engine: start counts B (no entry) and C (older root) but not A or D (last record of D matches), clears the log, in immediate mode; a lazy client put is in the log until its batch and a peer copy never; a failed append is an error and the put is still acknowledged; an immediate put is not logged; a failed last batch at the stop is counted by the old engine and again by the next start; a reopen before the batch counts the put and not the copy; stop empties the log; lost_puts == 0 after a collection and == 1 after a reopen before the batch"
    requirement: DUR-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#the_start_counts_the_lost_puts_of_the_pending_log_and_clears_it, a_lazy_client_put_is_in_the_log_until_its_batch_and_a_copy_never, a_failed_append_is_an_error_and_the_put_is_still_acknowledged, an_immediate_put_is_not_in_the_log, a_failed_last_batch_leaves_the_put_in_the_log_for_the_next_start, a_reopen_before_the_batch_counts_the_put_and_not_the_copy, engine_stop_syncs_every_lazy_put, a_collection_commits_the_pending_puts_first, a_store_reopen_before_the_batch_makes_the_put_a_miss"
        status: pass
      - kind: unit
        ref: "crates/slicecache-core/src/commit.rs#each_batch_rewrites_the_log_with_the_client_puts_that_are_pending, the_start_can_count_lost_puts_in_immediate_mode"
        status: pass
    human_judgment: false
  - id: D4
    description: "Real daemon: stats --json has lost_puts 0 and pending_puts 0; the text has 'lost puts' and 'pending puts' with the same numbers; both are 0 after a restart; <store>/pending.log exists with mode 0600 and is empty with immediate puts"
    requirement: DUR-03
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/stats.rs (4 tests)"
        status: pass
    human_judgment: false
duration: 40min
completed: 2026-12-27
---

# Phase 12 Plan 04: Count the lost puts with a pending log Summary

**Each acknowledged lazy client put now has one unsynced line in `<store>/pending.log` until its batch; the next start compares the lines with the index, counts each lost put, and clears the file; `slicecache stats` shows `lost_puts` and `pending_puts` in JSON and text.**

## Performance

- **Duration:** about 40 min (00:36 to 01:15 local)
- **Tasks:** 2 of 2
- **Files modified:** 15 (1 created)

## Accomplishments

- `PendingLog` trait in `slicecache-api`. `rewrite` takes a closure that runs under the lock of the log.
- `MemPendingLog` in `mem.rs` (new test module there), exported from `slicecache-core`.
- `FilePendingLog` in `crates/slicecache/src/pending_log.rs`:
  - opens the file as `JsonlTimings` does (0600, `O_APPEND`, `O_NOFOLLOW`, `O_CLOEXEC`);
  - writes each record with one `write_all` of the whole line, with no buffer and no sync;
  - for a rewrite, writes `pending.log.new` (`O_TRUNC`, `O_NOFOLLOW`, `fchmod` 0600), renames it over the log, and opens the append handle again under the same lock;
  - reads at most 16 MiB, skips lines over 4096 bytes, needs lowercase hex, a namespace that parses, a key of 1 to 1024 bytes and a root of 33 bytes, ignores a torn last line, and warns one time with the number of skipped lines.
- `StoreFolder::pending_log_path()`; `daemon::engine` opens the log and fails with a message that names the path.
- Engine:
  - `Engine::start` counts and clears before `GroupCommit::start`, in both modes;
  - `Engine::commit_blob` appends after a lazy client put is accepted;
  - `commit_lazy` and `commit_pending_locked` rewrite the log;
  - `Engine::stats` fills `lost_puts` and `pending_puts`, and adds the faults of the log to `errors`.
- `Stats` has the two fields with `#[serde(default)]`. `stats_text` shows "lost puts" after "errors" and "pending puts" at the end of the Store section.
- The module doc of `commit.rs` gives the bounds of the count: it is too low only after a power loss or a failed log write. The doc lists the over-counts.

## Task Commits

1. **Task 1: PendingLog trait, MemPendingLog, FilePendingLog, pending_log_path** - `d807704` (feat)
2. **Task 2: the engine writes the log, counts lost puts at the start, stats fields** - `dcb4792` (feat). It also has the rustfmt changes of `pending_log.rs`.
3. **First summary** - `44e55cd` (docs).
4. **Fix found in review: no append to a replaced log after a failed re-open** - `d38336e` (fix).

## Tests run

All runs used `RUSTC_WRAPPER=`, `CARGO_BUILD_JOBS=4` and `nice -n 15`. The load average was 48 to 86.

| Command | Result |
|---|---|
| `cargo test -p slicecache-core --lib pending_log` | 4 pass |
| `cargo test -p slicecache --lib pending_log` | 8 pass |
| `cargo test -p slicecache-core` (final code) | lib 48, contract 3, engine 63, timings 12: all pass |
| `cargo test -p slicecache-store-slicefs` | 9, 10, 1, 6, 8, 8: all pass (includes `--test engine --test reopen`) |
| `cargo test -p slicecache --lib --test stats --test durability --test daemon` (final code) | lib 133, daemon 19, durability 1, stats 4: all pass |
| `cargo clippy -p slicecache-api -p slicecache-core -p slicecache-store-slicefs -p slicecache --all-targets -- -D warnings` | exit 0. The only warnings are the 11 old ones of the `third_party/sccache` lib, which are not denied |
| `cargo check --workspace --all-targets` | exit 0 |
| `cargo fmt --all -- --check` | clean |
| `cargo test -p slicecache --no-fail-fast` (at `d38336e`, 01:04 to 01:10, load about 40) | all 19 binaries pass except `the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start` (setup.rs), the known load flake; run alone at 01:13 it passes |
| `cargo clippy -p slicecache --all-targets -- -D warnings` (at `d38336e`) | exit 0 |

The slicefs run was before the rustfmt pass and a change to one doc comment. `cargo check`, clippy and the core tests ran after both.

Mutation checks. Each change was made on purpose, tested, and then put back:
- No append in `commit_blob`: `a_lazy_client_put_is_in_the_log_until_its_batch_and_a_copy_never`, `engine_stop_syncs_every_lazy_put` and `a_failed_append_is_an_error_and_the_put_is_still_acknowledged` fail.
- Copies appended too: `a_lazy_client_put_is_in_the_log_until_its_batch_and_a_copy_never` fails.
- No rewrite in `commit_lazy`: `each_batch_rewrites_the_log_with_the_client_puts_that_are_pending` fails.
- No `count_lost` at the start: `the_start_counts_the_lost_puts_of_the_pending_log_and_clears_it` and `a_failed_last_batch_leaves_the_put_in_the_log_for_the_next_start` fail.
- Copies in the rewrite snapshot: `each_batch_rewrites_the_log_with_the_client_puts_that_are_pending` fails.

The full `cargo test --workspace` was not run. All binaries of the crates that this plan changed were run: core, slicefs, and every binary of `slicecache` (it starts the sccache server, the ccache helper and setup, which now all open `pending.log`).

## Deviations from Plan

### Launcher overrides

- The launcher's cargo cutoff of 05:30 replaces the plan's rule of no cargo from 00:00 to 06:00. All cargo runs were between 00:42 and 00:59.
- The commits are on the worktree branch `worktree-agent-a96503885bfe9397e`, not on `feature/phase-12-lazy-durability`. Nothing was pushed.
- STATE.md, ROADMAP.md and REQUIREMENTS.md were not changed. `windows append` was not run. Plan 12-02 has not run yet (the orchestrator's order).

### Plan adjustments

- **The append is in `Engine::commit_blob`, not in `submit_lazy`.** The lazy unit tests in `commit.rs` poll `submit_lazy` one time (`now_or_never`). An awaited `blocking` append inside it would make them all pending. The rule "slot, then append, then ack" still holds. The append comes after the wake `send` worked, so a put refused at the stop is never logged.
- **The lost-put counter moved to `GroupCommit`.** The plan says "add the count to the lost-put counter of `GroupCommit`". In 12-01 that counter was in `Lazy`, so `lost_puts()` gave 0 in immediate mode. It is now an `Arc<AtomicU64>` that both share. The start test runs in immediate mode to prove this.
- **Log faults in `errors`:** `GroupCommit` has no access to the engine counters. A failed rewrite goes to `GroupCommit::log_faults()`, and `Engine::stats` adds it to `errors`. A failed append is counted in the engine directly.
- **`GroupCommit::start` takes the log.** So the test of `crates/slicecache-store-slicefs/src/lib.rs` changed (one call; this file is not in the plan's list; Rule 3).
- **The rewrite runs after every batch,** also an empty or failed one. So a graceful stop always leaves an empty file, even when the map was already empty. `give_up` does not rewrite, so the record of a failed last batch stays (the plan's behavior).
- **One check was added to `stats.rs`:** `pending.log` exists, has mode 0600 and is empty after immediate puts. `lost_puts` and `pending_puts` were added to the restart test.

### TDD

The tests and the code went into the same commit of each task, with no separate RED commit. A build failure is not RED by `tdd.md`. The mutation checks above show that the tests check the rules.

### Auto-fixed Issues

**1. [Rule 1 - Bug] An append could go to the replaced file after a failed re-open**
- **Found during:** review after Task 2.
- **Issue:** when the open of the append handle failed after the rename, `rewrite` returned an error but kept the old handle. Later appends went into the unlinked file with no error, which breaks T-12-11.
- **Fix:** the handle is an `Option<File>`. It is set to `None` before the open, so each append fails (and is counted in `errors`) until a later rewrite opens the file again.
- **Test:** none. No test can make the open fail right after a rename in the same folder.
- **Files modified:** crates/slicecache/src/pending_log.rs
- **Commit:** `d38336e`

## Notes for 12-05

- `Parts` has a new required field `pending_log`. Each new `Parts { .. }` needs `Arc::new(MemPendingLog::default())`, or `FilePendingLog` through `daemon::engine`.
- `GroupCommit::start` has a sixth argument, the log.
- The sccache server uses `daemon::engine`, so it writes `pending.log` in the store folder too. `Drop for Engine` calls `commit_now`, and `commit_now` rewrites the log. So a server that ends through the drop leaves an empty log when the last sync worked. The test through the real `--stop-server` and the idle exit can check that `pending.log` is empty after the exit, and that `lost_puts` is 0 at the next start.
- `Drop for Engine` returns at once when nothing is pending. In that case it does not rewrite, so a stale record can stay. That record is of a put that its batch committed while its append was still running. At the next start the index has its root, so it is not counted, unless the entry was evicted before the end (an allowed over-count, below).
- **The `sync` stage of a lazy put is no longer exactly 0 on a real clock.** `Engine::store` times `commit_blob` as the `sync` stage, and `commit_blob` now waits for the `blocking` append (one thread hop and one `write`). `a_lazy_put_has_no_sync_stage` still passes, because the virtual clock does not move. A measurement plan that reads `sync_us` of lazy puts (phase criterion 2) must expect a small non-zero value, not assert 0.
- **Over-counts (allowed: no acknowledged put is dropped without a count):**
  - After a failed last batch at a stop, the old process counts the puts and the log keeps them, so the next start counts them again.
  - A refused put whose slot replaced a pending one (12-03 fix `b2ad489`) can be counted by `give_up`.
  - A crash between the read and the clear at the start counts the same puts two times.
  - A stale record of a committed put (see the `Drop` note above) is counted when its entry was evicted before a SIGKILL or before an exit through `Drop` with nothing pending.
  - Each case is in the module doc of `commit.rs`.
- **Under-counts:** the log has no sync, so a power loss can lose records. A failed append (counted in `errors`) and an index error at the start check also give a lower count. Plan 12-06 must say in `docs/durability.md` that the count is a lower bound after a power loss.
- **For the SIGKILL test of 12-06:** the range `misses among acked <= lost_puts <= attempted` holds. A record is written only after the put is accepted. The ack comes after the record, so a put killed between them can be counted without an ack.
- A stale `pending.log.new` after a crash during a rewrite does no harm. The next rewrite truncates it.

## Threat Flags

None beyond the plan's register. The new file `pending.log` is in the plan's threat model, and its mitigations are in place and tested:
- T-12-09: bounded and strict parse; bad lines are skipped; no panic. Tests: `pending_log_skips_bad_lines_and_keeps_the_good_ones`, `pending_log_a_huge_line_is_skipped_without_a_panic`.
- T-12-10: mode 0600 and the symbolic link refused. The warn lines carry counts, not key bytes. Tests: `pending_log_files_have_mode_0600`, `pending_log_a_symbolic_link_is_refused_and_its_target_stays`, and the mode check in `stats.rs`.
- T-12-11: a temp file in the same folder, `O_NOFOLLOW`, rename, and the append handle opened again. Test: `pending_log_an_append_after_a_rewrite_goes_to_the_new_file`.
- T-12-12: the record is written before the ack, and the snapshot is taken under the log lock.
- T-12-SC: no new dependency (`hex`, `rustix` and `tempfile` were already in the tree).

## Self-Check: PASSED

- FOUND: crates/slicecache/src/pending_log.rs
- FOUND: `pub trait PendingLog` = 1, `pub struct MemPendingLog` = 1, `pub fn pending_log_path` = 1, `pub lost_puts` = 1, `pub pending_puts` = 1, `lost_puts` in tests/stats.rs = 3, `lost puts` in src/lib.rs = 1, `pending_log` in daemon.rs = 4
- FOUND: d807704, dcb4792, 44e55cd, d38336e (ancestors of HEAD)
