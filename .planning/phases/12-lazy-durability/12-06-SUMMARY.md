---
phase: 12-lazy-durability
plan: 06
subsystem: tests, docs
status: complete
tags: [durability, sigkill, lazy, slicefs, pending-log, docs]
requires:
  - phase: 12-lazy-durability
    provides: "12-03 stop/drop/collection drain and fault-reopen rule; 12-04 pending.log, lost_puts, pending_puts; 12-05 sccache server drain and the immediate pin in each harness"
provides:
  - "slicecache-store-slicefs tests/store.rs: four SliceFS crash-behaviour tests (read before sync, unsynced put gone, cut pack, changed table byte)"
  - "slicecache tests/durability.rs: three real-SIGKILL tests of lazy mode"
  - "docs/durability.md: the rule per event, no wrong or partial bytes, the overwritten-key rule, lost_puts and pending_puts"
  - "README.md: one line in What to know that points to docs/durability.md"
affects: [12-07]
actuals:
  tokens: 5500
  tasks: 3
  commits: 5
plan_head_before: eddc15e3c4983a0d55764b0dde993b19c6243508
plan_head_after: d02e4baefbdb484066e3f5752bc405892c17e552
tech-stack:
  added: []
  patterns:
    - "A crash test prints what it saw (Missing or Damaged, the overwrite case, hits, misses, lost_puts) with eprintln, so one --nocapture run gives the facts for the docs"
key-files:
  created:
    - docs/durability.md
  modified:
    - crates/slicecache-store-slicefs/tests/store.rs
    - crates/slicecache/tests/durability.rs
    - README.md
decisions:
  - "The changed-byte test changes the last byte of the table (length - 57, before the 56-byte tail), so it tests the table hash and not only the tail magic"
  - "The cut and changed-byte tests change every pack file of the store, because one sync can write one pack per size class"
  - "docs/durability.md links docs/measurements/durability.md, which plan 12-02 writes; the repo has no link check, so the link is in place now"
  - "The README line says 'in lazy sync mode', because the default is still immediate until plan 12-07"
metrics:
  duration: "about 15 min"
  completed: 2026-12-27
---

# Phase 12 Plan 06: SIGKILL rule proven with real processes and SliceFS files, and documented Summary

**Four store tests and three real-SIGKILL tests show that a lazy put is lost only as a whole entry, that no read gives wrong or partial bytes, and that `lost_puts` counts the losses within the documented range. docs/durability.md states the rule for each event.**

## Observed behaviour (all as 12-RESEARCH.md "Flag 2" says; no difference)

| Test | What it saw |
|---|---|
| `a_blob_reads_before_the_sync` | No file in `chunks/pack` after a 1 MiB put; the read through the same store gives the exact bytes |
| `an_unsynced_put_is_gone_after_the_store_opens_again` | A reads; B is `Err(Missing)` |
| `a_pack_cut_short_is_a_miss_and_never_other_bytes` | `Missing` (each pack cut by 100 bytes; the store opens normally) |
| `a_changed_byte_in_the_pack_table_is_a_miss` | `Missing` (the last table byte changed in each pack) |
| `sigkill_loses_whole_puts_and_counts_them` | 0 hits, 12 misses, `lost_puts` 12 (two runs); `lost_puts` 0 at the next start |
| `sigkill_during_puts_never_serves_wrong_bytes` | Run 1: 42 acknowledged, 24 hits, 18 misses, `lost_puts` 18. Run 2: 24 acknowledged, 9 hits, 15 misses, `lost_puts` 15 |
| `sigkill_after_an_overwrite_gives_an_acknowledged_value_or_a_miss` | Case **A** (the older acknowledged entry), `lost_puts` 1 (two runs), as expected with SliceFS v2.8.0 |

So `lost_puts` was equal to the misses in each run. The tests check the range `misses <= lost_puts <= attempted`, as planned.

## Task Commits

1. **Task 1: SliceFS crash behaviour at store level** - `cf6f46b` (test)
2. **Task 2: real SIGKILL tests of lazy mode** - `50bf58f` (test)
3. **Task 3: docs/durability.md and the README line** - `c3a4f1b` (docs)
4. **First summary** - `d9713a0` (docs)
5. **Doc fixes found in review** - `d02e4ba` (docs): a failed batch is a warn line, not an `errors` count; the sccache server is a process of its own; the over-count list is examples and has the removed-entry case; a cut pack is `Missing` after a reopen and can be `Damaged` in an open store.

`commits` and `plan_head_after` in the frontmatter are measured at `d02e4ba`; the commit of this updated summary comes after it.

## Tests run

All cargo runs used `RUSTC_WRAPPER=`, `CARGO_BUILD_JOBS=4` and `nice -n 15`, between 01:50 and 02:06 local time. The load average was 37 to 72.

| Command | Result |
|---|---|
| `cargo test -p slicecache-store-slicefs --test store -- --nocapture` | 12 passed (8 old, 4 new) |
| `cargo test -p slicecache --test durability -- --nocapture` (before fmt) | 4 passed |
| `cargo test -p slicecache --test durability --test daemon --test damage -- --nocapture` (committed code) | 4 + 19 + 3 passed |
| `cargo fmt -p slicecache -p slicecache-store-slicefs --check` | first a diff in durability.rs (long `assert!` lines); `cargo fmt` fixed it before the commit; the check after it: exit 0 |
| `cargo test -p slicecache-store-slicefs --test store` (committed code, after fmt) | 12 passed |
| `cargo clippy -p slicecache-store-slicefs -p slicecache --tests -- -D warnings` | exit 0 (only the 11 old warnings of the `third_party/sccache` lib, which are not denied) |
| Acceptance greps | each test name 1; `lost_puts` in durability.rs 9; docs: `SIGKILL` 5, `lost_puts` 10, `pending.log` 6, `stop-server` 1, `older acknowledged` 2, `lost lease` 1; README `durability.md` 1 |

No load flake failed.

## Deviations from Plan

### Launcher overrides

- The launcher's cargo cutoff of 05:30 replaces the plan's rule of no cargo from 00:00 to 06:00. All cargo runs were between 01:50 and 02:06.
- The commits are on the worktree branch `worktree-agent-a8c60670c8d189557`, not on `feature/phase-12-lazy-durability`. Nothing was pushed.
- STATE.md, ROADMAP.md and REQUIREMENTS.md were not changed. `windows append` was not run. Plan 12-02 has not run (the orchestrator's order); its file docs/measurements/durability.md was not created.

### Plan adjustments

- **`a_blob_reads_before_the_sync` also checks that no pack file is on the disk** before the read. Without it the test does not show that the read came from the open pack.
- **The changed byte is the last byte of the table** (`len - 57`), not any byte of the last 64. The tail is 56 bytes (magic, count, data length, hash, origin), so a byte in it tests other checks. The table byte is covered only by the tail hash.
- **The overwrite test also checks `entries == 1`** after the restart of the lazy daemon, so A was committed by the SIGTERM before B.
- **The test helpers have names that do not start with a test name** (`read_after_each_pack_changes`, `read_or_error`, `pack_files`, `hits_and_misses`, `counter`, `lazy`, `entry`), so each acceptance grep gives 1.

### Docs content added beyond the plan's list

- The three points of the launcher: the count is a lower bound after a power loss, a failed log write, or an index error at the start; `--stop-server` returns before the drain and the puts are safe when the server releases `store/daemon.lock`; SIGTERM to the sccache server is not a graceful stop.
- A graceful stop whose last sync fails: the puts are lost and counted (the warning text of `commit.rs`).
- A large lazy put can fill a pack that SliceFS writes at once; the entry is still a miss after a SIGKILL, because its index entry waits for the batch.
- The back-pressure rule (4 times `sync_max_pending`).

### Auto-fixed Issues

None. All tests passed on the code of plans 12-01 to 12-05 at the first run.

## Known Stubs

None. The link to docs/measurements/durability.md has no target yet: plan 12-02 writes it. The repo has no link check.

## Notes for 12-07

- docs/durability.md has the sentence "Today the default is `immediate` on all systems." directly below the settings table. Replace it with the "Default per OS" section. The settings table in docs/durability.md has a `Default` column with `immediate`; change that cell too.
- The settings table in docs/durability.md already has the flag, variable and file key of the three settings. The README "Settings" table does not have them yet (12-07 Task 1 adds them).
- The README line in "What to know" says "In lazy sync mode (`--durability lazy`)". When lazy becomes the macOS default, the line can stay, or say "In lazy sync mode (the default on macOS)".
- This branch has no docs/setup.md. On `develop`, the recent commits moved the settings and parts of the README to docs/setup.md, so the README edits of 12-06 and 12-07 can conflict at the merge into develop.
- docs/durability.md links `measurements/durability.md`; plan 12-02 must write that file at `docs/measurements/durability.md`.

## Threat Flags

None. Only tests and docs changed. T-12-15 and T-12-16 are mitigated as planned: the store tests and the SIGKILL tests compare whole bodies and fail on other bytes; docs/durability.md has one row per event, the lower-bound note and the overwritten-key rule.

## Self-Check: PASSED

- FOUND: crates/slicecache-store-slicefs/tests/store.rs, crates/slicecache/tests/durability.rs, docs/durability.md, README.md
- FOUND: cf6f46b, 50bf58f, c3a4f1b, d9713a0, d02e4ba (ancestors of HEAD)
