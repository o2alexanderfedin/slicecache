---
phase: 16-direct-mode-default-and-speed-matrix
plan: 04
subsystem: measurement
tags: [measure, direct-mode, verify, DIR-02, smoke-16, gap]
status: halted
requires:
  - "16-02: the verify binary (bin-verify.env, BIN_COMMIT 56cc49a)"
  - "16-03: smoke-16, c-verify with verify_verdict, the Phase 16 rules (61ea03d)"
provides:
  - "one smoke-16 run with the verify binary: every Phase 16 path ran on tiny projects; the verify verdict of tiny is `verify: mismatch`"
  - "the gap item for /gsd-plan-phase 16 --gaps (below)"
affects: [16-05, 16-06, 16-07, 16-08, 16-09]
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - .planning/phases/16-direct-mode-default-and-speed-matrix/16-04-SUMMARY.md
  modified: []
decisions:
  - "The tracer gate after Task 1 failed (tiny verify: mismatch), so Task 2 and Task 3 did not start: no timed build of SQLite, abseil or clang2rust ran"
  - "The smoke fault is in the product (the verify of direct mode in a second folder), not in the harness, so the plan does not fix it (no code change in this plan) and does not run a second smoke"
  - "profile.md and the rows files stay as they are: no real project ran, so 'Phase 16: not measured yet.' is still true under both result headings"
metrics:
  duration: "about 35 minutes of work (05:42 to 06:17 local time, 2027-01-01, with the wait for 06:00); the smoke ran from 06:01:27 to 06:04:52"
  completed: null
actuals:
  tokens: 2500  # chars/4 over this SUMMARY only; no code or rows changed
  tasks: 1  # Task 1 ran and failed its gate; Tasks 2 and 3 did not start
  commits: 0  # measured before this SUMMARY commit
plan_head_before: 28fbfb71bb3abd8bfef5abd00906314b0db8653c
plan_head_after: 28fbfb71bb3abd8bfef5abd00906314b0db8653c
---

# Phase 16 Plan 04: verify sessions (halted at the smoke) Summary

**The smoke-16 run found a verify mismatch on the tiny project in the second folder: 2 of 2 checked direct entries are "mismatch" in the folder build, 0 of 2 in the same folder. The harness worked: all 14 steps ran and all rows are valid. The plan stopped at the tracer gate of Task 1. No timed build of SQLite, abseil or clang2rust ran. The three verify verdicts are "not run". Plan 16-05 (the default switch) must not start.**

## Task 1: smoke-16

- Start: 06:01:27 local (2027-01-01T14:01:27Z), after the wait for 06:00. End: 14:04:52Z.
- Command: `PROFILE_ROOT=$HOME/slicecache-measure/profile-16 scripts/measure/profile.sh smoke-16`, with bin-verify.env (BIN_COMMIT 56cc49a = HEAD for crates, third_party, Cargo.toml, Cargo.lock).
- Run folder: `$PROFILE_ROOT/smoke-16/run-270101-140127`. Log: `$PROFILE_ROOT/logs/smoke-16.log`.
- Exit: the driver ran under nohup, so this run did not record its exit status. The driver printed its `done` line with all 14 steps: cold verify-warm verify-folder warm sccache-ref-cold ccache-ref-cold sccache-ref-warm ccache-ref-warm warm sccache-ref-warm cold default-cold warm default-warm.
- Load: 125 to 157 (other work on the Mac), recorded by the gate; no wait.
- `git status --porcelain docs/measurements` after the smoke: empty (no row in the docs).

### Checks of the plan

| Check | Result |
|-------|--------|
| `verify: pass` for tiny | **no: `verify: mismatch`** |
| a pair verdict | yes: pair 1 ORDER=ab, "verdict: cannot tell yet" (one pair only, as the smoke does) |
| four rows files, none in the repo | yes: c/matrix.jsonl, c/verify.jsonl, c/pair.jsonl, r/matrix.jsonl |
| slicecache rows: direct_setting "true", store_limit "default" | yes (all 6 slicecache rows) |
| stock rows: arm `plain sccache (default)` or `plain ccache (default)` | yes (all 6 stock rows) |
| verify rows: verify_direct true, verify_checks above 0 | yes: 2 and 2 |
| SliceFS rows: four steps | yes: cold, default-cold, warm, default-warm |
| c-rows warm: direct hits at least 90% of direct_puts of the fill | yes: 2 of 2 (100%) |
| all rows valid | yes |

### The verify verdict of tiny (verify-verdict.txt)

```text
fill: direct_puts 2, direct_dropped 0, direct_not_allowed {"path_define": 1}
verify-warm: checks 2, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 2, changed 0, fault 0
verify-folder: checks 2, mismatches 2, failed 0, remove failed 0, direct hits 0, direct misses no entry 2, changed 0, fault 0
coverage: 2 of 2 direct entries checked (100.0%)
verify: mismatch
```

### The mismatch (tiny is public)

- Warning lines in the folder server log (`c/logs/folder-server.log`): 2 lines with `the entry is removed. Likely reason:`. This is equal to `verify_mismatches` 2 of the verify-folder row. Lines with `so the check failed; the entry stays`: 0 (equal to `verify_failed` 0). The verify-warm server log has 0 warning lines and 2 "is right" lines.
- Files: `file.c` and `main.cpp` of tiny, in the second folder (the git worktree `src/.claude/worktrees/m2` at commit c1).
- `Likely reason` text of both lines: "no input difference found (an input that the entry does not model)".
- The entry gives the preprocessor key of the first folder (file.c 2ddff820..., main.cpp 0bd32931...; these are the keys that the verify-warm build in the first folder also computed). In the second folder the preprocessor gives other keys (file.c 9aa9578a..., main.cpp 138c8db2...).
- The objects are equal: `folder_objects` is 4 objects, 1 differs. The object that differs is `scratch.cpp.o`, the compile with the path define, which the rules keep per folder (expected). So the objects of file.c and main.cpp that the entries gave would have been right; the verify compares the preprocessor key, and that key is not the same in the two folders.
- The harness is not the cause: the folder step gives the compile the map flag of its own folder (`-ffile-prefix-map=<m2>=.`), as the cold step gives `-ffile-prefix-map=<src>=.`. Both steps use the same arm, config (`direct_mode = true`) and binary.
- Earlier rows with direct mode off (docs/measurements/matrix/c-sqlite.jsonl and cpp-abseil.jsonl, the folder step) have `other_misses` 0: there, the preprocessor key was the same in both folders.
- What the two files that failed share: `a.c` is in the same target as `file.c` (the same flags, also `-g`), has no `#include`, and is the 1 hit of the folder build (the preprocessor key is the same in both folders). `file.c` and `main.cpp` both include a system header (`string.h`, `cstdio`) and both have a direct entry from the fill. `main.cpp` has no `__FILE__`. So neither `-g` nor `__FILE__` alone is the cause; the candidates are the included headers (their text or paths in the preprocessed output) and the direct entry path. This is a lead for the gap work, not a result.
- Open question for the planner: the two compiles also missed by the preprocessor key in the second folder (`other_misses` 2 in the folder row), but the real projects had 0 with direct mode off. No tiny folder row with direct mode off exists. So it is not known if direct mode itself makes the preprocessor key per folder (that would also be a loss of hits across folders, not only a verify report), or if tiny is per folder with direct mode off too. This run did not do that build, because the plan does not name it.

## Gaps for /gsd-plan-phase 16 --gaps

| # | Class | Projects | Count | Evidence |
|---|-------|----------|-------|----------|
| 1 | Second folder: the preprocessor key of a compile is not the same in the second folder, but the direct key is the same and the object is equal ("no input difference found") | tiny (smoke-16) | 2 of 2 checked entries in the folder build; 0 of 2 in the same folder | verify-verdict.txt above; folder_objects 1 of 4 differs (only the path-define compile) |

The fix loop (the plan's loop, with the smoke first):

- (a) A synthetic test in crates/slicecache/tests (for example tests/direct_verify.rs with the CppSandbox) that fills in one folder and verifies in a second folder, with a source that includes a system header (as file.c and main.cpp of tiny do), and that fails first with the same mismatch; a source with no include (as a.c) as the control. First find which side is wrong: the verify (it compares a key that holds the folder, so a right entry is reported as a mismatch) or the direct key (it must hold the same folder part as the preprocessor key).
- (b) The root-cause fix.
- (c) A new release build in `$HOME/slicecache-measure/profile-16b`, with its own env file.
- (d) smoke-16 with the new binary (it must print `verify: pass`), then the c-verify steps of SQLite, abseil and clang2rust with PROFILE_ROOT `$HOME/slicecache-measure/profile-16b` and rows files named `-16b`. Only after all three say `verify: pass` does the default switch (plan 16-05) start.

## Deviations from Plan

1. **Tasks 2 and 3 did not run.** The tracer gate of Task 1 failed (the plan's acceptance: the smoke prints `verify: pass`). The fault is in the product, not in the harness, so the "harness fix, then one more smoke" path of Task 1 does not apply, and a code fix is not allowed in this plan. So no timed build ran, and `docs/measurements/profile.md` and the rows files did not change. Plan 16-05 must not start.
2. **Exit status of the smoke not recorded.** The driver ran with nohup and `&`, so its exit status was not kept. The log shows the `done` line of the driver and no `stopped` line.

3. **The GSD tools count this plan as complete.** `init.execute-phase 16` leaves 16-04 out of `incomplete_plans` because this SUMMARY file exists (the tools do not read `status: halted`). The blocker in STATE.md says that plan 16-05 must not start; the orchestrator must not take the plan list as "16-05 is next".
4. **The broken-windows ledger was not written.** `windows append --kind unrun-verify` refused: the table in `.planning/WINDOWS.md` does not agree with its JSON block. This run did not edit WINDOWS.md (out of scope).

## Resume

1. `/gsd-plan-phase 16 --gaps` with the gap item above.
2. After the fix and the new binary: smoke-16, then `PROJECT=sqlite`, `PROJECT=abseil` and `PROJECT=clang2rust scripts/measure/profile.sh c-verify` (PROFILE_ROOT of the new binary), then the result section `## Results: verify runs (DIR-02)`.
3. The work folders `$HOME/slicecache-measure/profile-16/c-sqlite`, `c-abseil` and `c-clang2rust` do not exist yet (no step ran). The smoke run folder stays for the gap work.

## Known Stubs

- `docs/measurements/profile.md`: both Phase 16 result headings keep "Phase 16: not measured yet." (no real project ran).

## Requirements

- DIR-02 and MEAS-05 are not complete.

## Self-Check: PASSED

- FOUND: `$HOME/slicecache-measure/profile-16/smoke-16/run-270101-140127/c/verify-verdict.txt` (last line `verify: mismatch`)
- FOUND: the four smoke rows files in the run folder
- `git status --porcelain docs/measurements`: empty
- No process of the smoke run folder is left (ps, 06:16 local)
