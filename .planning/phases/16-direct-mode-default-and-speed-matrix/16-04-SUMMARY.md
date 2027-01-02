---
phase: 16-direct-mode-default-and-speed-matrix
plan: 04
subsystem: measurement
tags: [measure, direct-mode, verify, DIR-02, smoke-16, gap]
status: complete
requires:
  - "16-02: the verify binary (bin-verify.env, BIN_COMMIT 56cc49a)"
  - "16-03: smoke-16, c-verify with verify_verdict, the Phase 16 rules (61ea03d)"
provides:
  - "first run (BIN 56cc49a): smoke-16 on tiny gave `verify: mismatch` in the second folder (gap 1)"
  - "16-04b (BIN 8c477ac, profile-16b): gap 1 closed (tiny and abseil `verify: pass`); SQLite `verify: no fill` (gap 2, `-dynamic`); clang2rust not run"
  - "the gap items for /gsd-plan-phase 16 --gaps (16-04b; both gaps closed in 16-04c)"
  - "16-04c (BIN fc89176, profile-16c): smoke-16, SQLite, abseil and clang2rust `verify: pass`; DIR-02 result section in profile.md; rows -16c"
  - "16-04d (BIN 46fd50e, fork 9a2f485e, FORMAT_VERSION 8, profile-16d): smoke-16, SQLite, abseil and clang2rust `verify: pass` (clang2rust on 2027-01-02, 06:07 to 07:41 local); rows -16d"
affects: [16-05, 16-06, 16-07, 16-08, 16-09]
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - .planning/phases/16-direct-mode-default-and-speed-matrix/16-04-SUMMARY.md
  modified:
    - docs/measurements/profile.md
    - docs/measurements/profile/verify-16c.jsonl
    - docs/measurements/matrix/c-sqlite-16c.jsonl
    - docs/measurements/matrix/cpp-abseil-16c.jsonl
    - docs/measurements/matrix/cpp-clang2rust-16c.jsonl
    - docs/measurements/profile/verify-16d.jsonl (16-04d)
    - docs/measurements/matrix/c-sqlite-16d.jsonl (16-04d)
    - docs/measurements/matrix/cpp-abseil-16d.jsonl (16-04d)
    - docs/measurements/matrix/cpp-clang2rust-16d.jsonl (16-04d, the clang2rust fill)
    - .planning/debug/resolved/direct-probe-alias-cacheable.md (16-04d, moved from debug/)
decisions:
  - "The tracer gate after Task 1 failed (tiny verify: mismatch), so Task 2 and Task 3 did not start: no timed build of SQLite, abseil or clang2rust ran"
  - "The smoke fault is in the product (the verify of direct mode in a second folder), not in the harness, so the plan does not fix it (no code change in this plan) and does not run a second smoke"
  - "profile.md and the rows files stay as they are: no real project ran, so 'Phase 16: not measured yet.' is still true under both result headings (first run; 16-04c wrote the DIR-02 section)"
  - "16-04c: keep the -Xarch_x86_64 refusal (1 of 439 abseil compiles; the fork reads the value as arch-free, so allowing it is unsafe)"
  - "16-04c: keep the __has_include refusal (ccache 4.14.3 returns a stale object in that case; following the gtest alias would be a new unproven rule)"
  - "16-04c: the Phase 16 root is profile-16c (work folders, stores, staging rows); plans 16-05 to 16-08 must read it instead of profile-16"
  - "16-04d: verify runs again with binary 46fd50e (fork 9a2f485e, format 8) in profile-16d; bin-verify.env and bin-default.env name the same binaries; clang2rust c-verify after 06:00 on 2027-01-02"
  - "16-04d: clang2rust c-verify with binary 46fd50e says `verify: pass` (the same counts as in 16-04c); the debug record direct-probe-alias-cacheable moves to resolved/ and DIR-08 is complete"
metrics:
  duration: "about 35 minutes of work (05:42 to 06:17 local time, 2027-01-01, with the wait for 06:00); the smoke ran from 06:01:27 to 06:04:52"
  completed: 2027-01-01
  duration_16c: "09:56 to 14:20 local (build 7.5 min, smoke 3 min, SQLite 3 min, abseil 35 min, clang2rust 196 min)"
actuals:
  tokens: 12000  # chars/4 over the 16-04c changes (SUMMARY, profile.md section, debug records; rows files not counted)
  tasks: 3  # 16-04c: all three tasks done (first run: Task 1 only)
  commits: 5  # 16-04c: git rev-list --count fc89176..HEAD before the final docs commit
plan_head_before: fc8917657c1f54cc619fceeb19dff46b443e2ce8  # 16-04c round
round_16_04d:
  commits: 7  # git rev-list --count 46fd50e..e610a8b (16-04d and 16-07b together, docs only)
  plan_head_before: 46fd50e2cca90b904a6c4e0a294fab70ce0ca5b9
  plan_head_after: e610a8b01a71478bab3b4684ac51aafe692ca4b7
plan_head_after: 28d49388132bb95befe9d7f6cf2055b8bdc682ec  # before the final docs commit
---

# Phase 16 Plan 04: verify sessions (pass after two gap rounds) Summary

**Current result (16-04d, at the end of this file): with binary 46fd50e (the DIR-08 alias fix) in `profile-16d`, smoke-16, SQLite, abseil and clang2rust say `verify: pass` (clang2rust on 2027-01-02 from 06:07 to 07:41 local time). Status: complete for all three projects.** Earlier result (16-04c): smoke-16, SQLite, abseil and clang2rust say `verify: pass` with binary fc89176 in `profile-16c`. DIR-02 verify runs: pass on all three projects; the default switch can start.** The sections below are the record of the first run and of 16-04b.

**First run, superseded by the 16-04b section at the end of this file.** **The smoke-16 run found a verify mismatch on the tiny project in the second folder: 2 of 2 checked direct entries are "mismatch" in the folder build, 0 of 2 in the same folder. The harness worked: all 14 steps ran and all rows are valid. The plan stopped at the tracer gate of Task 1. No timed build of SQLite, abseil or clang2rust ran. The three verify verdicts are "not run". Plan 16-05 (the default switch) must not start.**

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

First run; superseded by "Gaps for /gsd-plan-phase 16 --gaps (after 16-04b)" below (gap 1 is closed).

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

First run; superseded by the Resume part of the 16-04b section below.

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

## 16-04b: gap steps (c) and (d) with the binary of the fix (profile-16b)

**Bad: the second-folder fix works (tiny and abseil pass, 0 mismatches), but SQLite gives `verify: no fill`, so the verify steps are not complete. Every SQLite compile has `-dynamic`, and this flag is not on the direct-mode allow list. clang2rust did not run. Plan 16-05 (the default switch) must not start.**

### Setup

- Binary: slicecache 0.7.0, `BIN_COMMIT` 8c477ac (fork 1ebc07e7), in `$HOME/slicecache-measure/profile-16b/target-verify/release` (16-02b section of 16-02-SUMMARY.md). `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock`: exit 0.
- Settings: `PROFILE_ROOT=$HOME/slicecache-measure/profile-16b`; direct mode on in the sandbox config; verify on for the two verify builds; 4 jobs at nice 15; ccache 4.14.3 on PATH; the rules commit 61ea03d is on origin.
- `profile.sh` writes to file names with `-16` and has no setting for the name. So `PROFILE_DOCS` and `PROFILE_MATRIX_DOCS` point to a staging folder outside the repo (`$PROFILE_ROOT/rows/profile` and `$PROFILE_ROOT/rows/matrix`). After each project, `privacy_scan` (an empty SHA list) checked the staged files, and then they were copied to the `-16b` files in the docs. No harness code changed.
- Load: the mean load of the rows is 259 to 353 (other work on the Mac; the gate printed 109 to 334 at the step starts). Each build started at once, as the rules say.
- Each step ran from 07:46 to 08:47 local time (2027-01-01), so no step ran from 00:00 to 06:00.

### smoke-16 (the tracer)

- Run folder `$PROFILE_ROOT/smoke-16/run-270101-154622`, 15:46:22Z to 15:49:11Z. **Exit 0** (kept this time). All 14 steps ran; all rows are valid.
- Verdict of tiny: **`verify: pass`**.

```text
fill: direct_puts 2, direct_dropped 0, direct_not_allowed {"path_define": 1}
verify-warm: checks 2, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 2, changed 0, fault 0
verify-folder: checks 2, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 2, changed 0, fault 0
coverage: 2 of 2 direct entries checked (100.0%)
verify: pass
```

- The folder build now has 3 hits and 1 miss (before the fix: 1 hit and 3 misses). The miss is `scratch.cpp`, the compile with the path define, which stays per folder by design. `folder_objects`: 4 objects, 1 differs (the same `scratch.cpp.o`).
- Warning lines: the warm server log and the folder server log each have 2 `Direct mode verify:` lines, both "is right"; 0 lines with `the entry is removed. Likely reason:` (= `verify_mismatches` 0 + 0) and 0 lines with `so the check failed; the entry stays` (= `verify_failed` 0 + 0).
- The other checks of Task 1 pass: slicecache rows `direct_setting` "true" and `store_limit` "default"; stock rows `plain sccache (default)` or `plain ccache (default)`; SliceFS rows cold, default-cold, warm, default-warm; the c-rows warm has 2 direct hits for 2 `direct_puts` of the fill (100%); one pair row set ("cannot tell yet", as the smoke does); `git status --porcelain docs/measurements` is empty.

### c-verify

| Project | Build | Compiles | Direct entries written | Direct entries not allowed | Checks | Mismatches | Failed checks | Failed removes | Hits | Coverage |
|---------|-------|----------|------------------------|----------------------------|--------|------------|---------------|----------------|------|----------|
| SQLite | fill | 102 (103 requests) | 0 | 102 (flag 102) | 0 | 0 | 0 | 0 | 0 | n/a |
| SQLite | verify warm | 102 (103 requests) | 0 | 102 (flag 102) | 0 | 0 | 0 | 0 | 102 | |
| SQLite | verify folder | 102 (103 requests) | 0 | 102 (flag 102) | 0 | 0 | 0 | 0 | 102 | |
| abseil | fill | 439 | 175 | 264 (probe 262, flag 1, include_not_modelled 1) | 0 | 0 | 0 | 0 | 2 | 175 of 175 (100%) |
| abseil | verify warm | 439 | 0 | 264 (the same) | 175 | 0 | 0 | 0 | 439 | |
| abseil | verify folder | 439 | 0 | 264 (the same) | 175 | 0 | 0 | 0 | 439 | |

- SQLite: 15:50:00Z to 15:53:13Z, exit 0. Verdict:

```text
fill: direct_puts 0, direct_dropped 0, direct_not_allowed {"flag": 102}
verify-warm: checks 0, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 0, changed 0, fault 0
verify-folder: checks 0, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 0, changed 0, fault 0
coverage: n/a (the fill has no direct entry)
verify: no fill
```

- abseil: 15:54:16Z to 16:47:15Z, exit 0. Verdict:

```text
fill: direct_puts 175, direct_dropped 0, direct_not_allowed {"flag": 1, "include_not_modelled": 1, "probe": 262}
verify-warm: checks 175, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 263, changed 0, fault 0
verify-folder: checks 175, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 263, changed 0, fault 0
coverage: 175 of 175 direct entries checked (100.0%)
verify: pass
```

- Warning lines of abseil: warm server log 175 `Direct mode verify:` lines, folder server log 175, all "is right"; 0 lines with `the entry is removed. Likely reason:` (= 0 + 0 mismatches) and 0 with `so the check failed; the entry stays` (= 0 + 0 failed). SQLite: 0 verify lines in both logs (no entry). All counts agree with the rows.
- No `verify_failed` and no `direct_remove_failed` above 0 in any row, so nothing needs an explanation.
- The folder builds have all hits (SQLite 102 of 102, abseil 439 of 439), and `folder_objects` has 0 objects that differ (SQLite 102, abseil 439).
- abseil refusals (public): the 1 flag is `-Xarch_x86_64`; the 1 include_not_modelled is a framework header of the macOS SDK; 262 compiles have a `__has_include` probe that cannot be recorded. These 264 compiles run the preprocessor, as with direct mode off. It is not a verify fault, but only 175 of 439 abseil compiles (40%) can have a direct hit. This is for the DIR-08 pairs and the matrix to show.
- Rows: [docs/measurements/matrix/c-sqlite-16b.jsonl](../../../docs/measurements/matrix/c-sqlite-16b.jsonl), [docs/measurements/matrix/cpp-abseil-16b.jsonl](../../../docs/measurements/matrix/cpp-abseil-16b.jsonl), [docs/measurements/profile/verify-16b.jsonl](../../../docs/measurements/profile/verify-16b.jsonl) (4 rows). All rows are valid and have `bin_commit` 8c477ac.
- clang2rust: **not run**. The plan (Task 3, step 2) runs it only when SQLite and abseil both say `verify: pass`. The fix of gap 2 needs a new binary and the c-verify of all three projects again, so a clang2rust build now would cost about 4 hours for rows that the loop replaces. No clang2rust file, path or log is in any public file.

### `direct_not_allowed.basedir_in_text` (the debugger's question)

| Rows | profile-16 (BIN 56cc49a) | profile-16b (BIN 8c477ac) |
|------|--------------------------|---------------------------|
| smoke tiny: fill, c-rows warm, verify-warm, verify-folder | 0 (`{"path_define": 1}` on each) | 0 (`{"path_define": 1}` on each) |
| SQLite: fill, verify-warm, verify-folder | no row | 0, but it says nothing: the flag rule refuses each compile first, and a compile counts only its first refusal |
| abseil: fill, verify-warm, verify-folder | no row | 0 on each row (`probe` 262, `flag` 1, `include_not_modelled` 1) |

No rise on tiny. On abseil, 175 compiles wrote a direct entry and none was refused for `basedir_in_text`, so `enters_file` did not miss a real include shape there. A compile that another rule refused first (for example `probe`) can hide a `basedir_in_text` refusal, because only the first rule is counted.

## Gaps for /gsd-plan-phase 16 --gaps (after 16-04b)

| # | Class | Projects | Count | Status |
|---|-------|----------|-------|--------|
| 1 | Second folder: the result key held the folder (the `-dI` line digest) | tiny | 2 of 2 | **closed**: tiny 0 of 2 and abseil 0 of 175 mismatches in the folder build; folder hits 3 of 4 and 439 of 439 |
| 2 | A flag that is not on the direct-mode allow list refuses every compile: `-dynamic` (the SQLite makefile on macOS puts it in each compile) | SQLite | 102 of 102 compiles; 0 direct entries; `verify: no fill` | open |

Lead for gap 2 (not a result): the research of Phase 13 (13-RESEARCH E6b) counted the SQLite flags as only `-D`, `-I` and `-c`, from another build of SQLite (a compile_commands.json file), so the allow list did not get `-dynamic`. The 102 SQLite compiles use no other flag that the allow list refuses: their flags are `-dynamic`, `-O2`, `-g`, `-D`, `-I` and `-c`, and `-O`, `-g`, `-D`, `-I` and `-c` are on the list. Also, c-rows of SQLite stops before the warm step while `direct_puts` of the fill is 0.

The fix loop for gap 2:

- (a) A test in crates/slicecache/tests that compiles a source with `-dynamic` in direct mode and wants a direct entry, a direct hit in the warm build and 0 verify mismatches; it fails first with the refusal `flag`.
- (b) The root-cause fix: decide if `-dynamic` is safe for direct mode (it must not change which files the preprocessor reads or what it writes), and add it to the allow list in the fork (`direct_rules.rs`), or refuse it with a reason.
- (c) A new release build in `$HOME/slicecache-measure/profile-16c`, with its own `bin-verify.env`.
- (d) smoke-16 (must print `verify: pass`), then c-verify of SQLite, abseil and clang2rust in this order, with PROFILE_ROOT `$HOME/slicecache-measure/profile-16c` and rows files named `-16c` (the same staging method as above). Only after all three say `verify: pass` does plan 16-05 start.

### Resume

1. `/gsd-plan-phase 16 --gaps` with gap 2.
2. Then steps (c) and (d) above. The work folders of profile-16b (`c-sqlite`, `c-abseil`) stay; the rows files `-16b` stay in the docs as the record of this loop.
3. profile.md `## Results: verify runs (DIR-02)` keeps "Phase 16: not measured yet.", because not all three projects passed. The debug record `.planning/debug/direct-verify-second-folder.md` stays in `debug/` (the user's rule: move it only after smoke and all three c-verify pass).

### Deviations (16-04b)

1. **Rows files named `-16b` through a staging folder.** The harness has no setting for the file name, and this run changes no code. The staged files passed `privacy_scan` before the copy. The acceptance commands of the plan that name `verify-16.jsonl` apply to the `-16b` files here.
2. **clang2rust not run**, by the plan rule (see above), though the order given for this run named it. The orchestrator can reverse this choice: the gate lets the clang2rust cold step start up to 21:00 local time today.
3. **profile.md not changed.** Plan Task 3 (steps 3 and 5) also writes the result section on the gap path. The order for this run says to write the DIR-02 section only when all three pass, so `## Results: verify runs (DIR-02)` keeps "Phase 16: not measured yet." The acceptance commands of the plan on profile.md do not apply to this run.

### Self-check (16-04b): PASSED

- FOUND: docs/measurements/matrix/c-sqlite-16b.jsonl (1 row), docs/measurements/matrix/cpp-abseil-16b.jsonl (1 row), docs/measurements/profile/verify-16b.jsonl (4 rows)
- FOUND on origin: fa79bea, 90893d7, 4f13305, 7885ff2
- FOUND: `$HOME/slicecache-measure/profile-16b/c-sqlite/verify-verdict.txt` (`verify: no fill`), `c-abseil/verify-verdict.txt` (`verify: pass`), `smoke-16/run-270101-154622/c/verify-verdict.txt` (`verify: pass`)
- No process of profile-16b is left (ps, 08:57 local)

## 16-04c: gap steps (c) and (d), round 3, with the `-dynamic` fix (profile-16c)

**Good: smoke-16, SQLite, abseil and clang2rust all say `verify: pass` (0 mismatches, 0 failed checks, 0 failed removes, in the same folder and in a second folder). DIR-02 verify runs: pass on all three projects; the default switch can start. Plan 16-05 can start, but it must use `profile-16c` as its root (see "For plans 16-05 to 16-08").**

### Setup

- Build (gap step c): slicecache 0.7.0 from the branch head fc89176 (fork 4a62b365, `-dynamic` on the allow list). Quiet-hours check `measure_overrun 09:56 30`: 0. `R=$HOME/slicecache-measure/profile-16c` is new (mode 700), not in the worktree (`path_within`). Command: `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR="$R/target-verify" nice -n 15 cargo build --release --locked -p slicecache -p slicecache-measure` (rustc 1.101.0), 09:56:30 to 10:04:00 local (7 min 29 s), exit 0.
- Checks: `slicecache 0.7.0`, `sccache 0.21.0` (fork), `slicecache-measure 0.2.0`, `ccache-storage-slicecache` is there; `slicecache --help | grep -c 'direct_mode\] \[default: false\]'` prints 1; the stock reference prints exactly `sccache 0.21.0`.
- `$R/bin-verify.env`: mode 600; SCCACHE_BIN, SLICECACHE_BIN and MEASURE_BIN in `$R/target-verify/release`; `SCCACHE_REF_BIN` is the same profile-15 stock binary; `BIN_COMMIT=fc8917657c1f54cc619fceeb19dff46b443e2ce8`. `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock`: exit 0 before each c-verify.
- Settings: `PROFILE_ROOT=$HOME/slicecache-measure/profile-16c`; `PROFILE_DOCS=$PROFILE_ROOT/rows/profile` and `PROFILE_MATRIX_DOCS=$PROFILE_ROOT/rows/matrix` (staging outside the repo, as in 16-04b); `privacy_scan` on each staged file, then a copy to the `-16c` files in the docs. Direct mode on in the sandbox config; verify on for the two verify builds; 4 jobs at nice 15; ccache 4.14.3 on PATH; the rules heading is in profile.md (count 1). The load at the step starts was 42 to 219 (other work on the Mac); each build started at once.

### smoke-16

- Run folder `$PROFILE_ROOT/smoke-16/run-270101-180431`, 18:04:31Z to 18:07:33Z, **exit 0**; all 14 steps ran; all 14 rows are valid and have `bin_commit` fc89176.
- Verdict of tiny: **`verify: pass`** (fill 2 entries, `{"path_define": 1}`; verify warm and folder 2 checks each, 0 mismatches). Warning lines: 0 with `the entry is removed. Likely reason:`, 0 with `so the check failed; the entry stays`. `git status --porcelain docs/measurements` was empty.

### c-verify

| Project | Build | Compiles | Direct entries written | Direct entries not allowed | Checks | Mismatches | Failed checks | Failed removes | Hits | Coverage |
|---------|-------|----------|------------------------|----------------------------|--------|------------|---------------|----------------|------|----------|
| SQLite | fill | 102 (103 requests) | 94 | 0 | 0 | 0 | 0 | 0 | 0 | 94 of 94 (100%) |
| SQLite | verify warm | 102 | 0 | 0 | 94 | 0 | 0 | 0 | 102 | |
| SQLite | verify folder | 102 | 0 | 0 | 94 | 0 | 0 | 0 | 102 | |
| abseil | fill | 439 | 175 | 264 (probe 262, flag 1, include_not_modelled 1) | 0 | 0 | 0 | 0 | 2 | 175 of 175 (100%) |
| abseil | verify warm | 439 | 0 | 264 (the same) | 175 | 0 | 0 | 0 | 439 | |
| abseil | verify folder | 439 | 0 | 264 (the same) | 175 | 0 | 0 | 0 | 439 | |
| clang2rust | fill | 377 | 111 | 243 (time_macro 243) | 0 | 0 | 0 | 0 | 0 | 111 of 111 (100%) |
| clang2rust | verify warm | 377 | 0 | 243 (the same) | 111 | 0 | 0 | 0 | 377 | |
| clang2rust | verify folder | 377 | 4 | 243 (the same) | 107 | 0 | 0 | 0 | 375 | |

- SQLite: 18:07:56Z to 18:10:46Z, exit 0, `verify: pass`. The 8 compiles with no entry are the 8 files with no include after preprocessing (the replay of the debug record found the same 8); no refusal of any rule.
- abseil: 18:10:58Z to 18:46:05Z, exit 0, `verify: pass`. The same refusals as in 16-04b.
- Warning lines: SQLite 94 + 94, abseil 175 + 175 `Direct mode verify:` lines, all "is right"; 0 with `the entry is removed. Likely reason:` and 0 with `so the check failed; the entry stays`. This agrees with the rows (0 mismatches, 0 failed).
- `folder_objects`: SQLite 102 objects, abseil 439 objects, 0 differ.
- clang2rust (C2R_TESTS=OFF, label c1, `variant` "tests OFF"): 18:49:14Z to 22:05:39Z (10:49 to 14:05 local), exit 0, `verify: pass`. The cold step started at 10:49, long before the last start of 21:00. Fill 6417 s wall, verify warm 1752 s, verify folder 2454 s; mean load 222 to 327.
  - Warning lines in the private logs: warm 111 and folder 107 `Direct mode verify:` lines, all "is right"; 0 with `the entry is removed. Likely reason:` and 0 with `so the check failed; the entry stays`. This agrees with the rows.
  - `direct_dropped` 23 (in each build): 23 entries are larger than the limit for one direct entry (16 MiB), so they are not written (log lines "a direct entry of N bytes is not written"; 23 to 57 MB). Class: "entry over the size limit". It costs direct hits, not correctness.
  - 243 compiles are refused by `time_macro` (class: "a header with a time macro").
  - Folder build: 375 of 377 hits. The 2 misses are compiles where a basedir stays in the preprocessed text, so the key keeps the folder (class: "a path define that reaches the text"); their 2 objects also differ between the folders. This is by design, as with the tiny `scratch.cpp`.
  - Folder build: 107 checks, not 111. 4 entries gave no direct result in the second folder (4 more "no entry" misses, then the preprocessor gave a hit and 4 new entries were written). No log line gives the reason. It costs direct hits, not correctness. A candidate (not checked): a generated header that is new in the second folder.
  - No file name, path, hash or log of clang2rust is in a public file. `privacy_scan` with `$PROFILE_ROOT/c-clang2rust/private/shas.txt` (10 SHAs) and an empty hits list passed on all staged rows files and on profile.md.
- Rows: docs/measurements/matrix/c-sqlite-16c.jsonl, cpp-abseil-16c.jsonl, cpp-clang2rust-16c.jsonl, docs/measurements/profile/verify-16c.jsonl (6 rows). All 9 rows are valid and have `bin_commit` fc89176. Commits bc1b171, 5bc80da, a90bc0d.
- `basedir_in_text` is 0 on every row of 16-04c. But only the first refusal of a compile counts, so the 0 holds only for the compiles that reached the entry step (SQLite 94, abseil 175, clang2rust 134: 111 written and 23 too large); on clang2rust, time_macro refuses 243 compiles first, and the folder log shows compiles with a basedir left in the text among them. For SQLite the 0 now says something, because no rule refuses first.

### Result section and debug records

- docs/measurements/profile.md `## Results: verify runs (DIR-02)`: the line "Phase 16: not measured yet." is replaced by the sessions, the binary, the settings, the table of the 9 builds, the three `verify_verdict` outputs, the refusals that stay and the sentence "DIR-02 verify runs: pass on all three projects; the default switch can start." (commit 28d4938). The DIR-08 heading keeps its line.
- `.planning/debug/direct-verify-second-folder.md` and `direct-dynamic-and-probe-reach.md` are in `.planning/debug/resolved/`, with `status: resolved` and the 16-04c evidence. Two entries are in `.planning/debug/knowledge-base.md`.

### Decisions (orchestrator, recorded here)

- The `-Xarch_x86_64` refusal stays (1 of 439 abseil compiles). The fork reads the value as a flag for all archs, so to allow it is not safe.
- The `__has_include` refusal stays (262 of 439 abseil compiles, all from the googletest alias). ccache 4.14.3 gave a stale object in that case; to follow the alias would be a new rule with no field test.

### For plans 16-05 to 16-08

The plans name `$HOME/slicecache-measure/profile-16` and the `-16` file names. The verify runs that passed are in `profile-16c`:

- Work folders with the stores of the fills and the `.copied` markers of c-verify: `$HOME/slicecache-measure/profile-16c/c-sqlite`, `c-abseil`, `c-clang2rust`. Each has `verify-verdict.txt` with the last line `verify: pass`. `profile-16/c-*` does not exist, so the preconditions of 16-05 and 16-07 must read `profile-16c`.
- The fill rows that c-rows and warm-abseil read: the staging folder `$HOME/slicecache-measure/profile-16c/rows/matrix/*-16.jsonl` (with `PROFILE_MATRIX_DOCS` and `PROFILE_DOCS` set to `rows/matrix` and `rows/profile`), and the copies `docs/measurements/matrix/*-16c.jsonl`.
- Do not remove the work folders or the staging folder. bin-verify.env of profile-16c names the verify binary (fc89176). The switch binary (16-05) can go into `profile-16c/target-default` with `profile-16c/bin-default.env`, so that one root holds all Phase 16 data.

### Deviations (16-04c)

1. **Rows files named `-16c` through the staging folder**, as in 16-04b. The acceptance commands of the plan that name `verify-16.jsonl` and `*-16.jsonl` apply to the `-16c` files: `grep -c '"driver_step": "verify-' docs/measurements/profile/verify-16c.jsonl` is 6, and each matrix file has 1 cold row.
2. **Verdicts are in `profile-16c`, not `profile-16`** (see "For plans 16-05 to 16-08").
3. **Requirements not marked complete.** DIR-02 needs the default switch (plan 16-05), and MEAS-05 needs the matrix rows of plans 16-07 and 16-08.

### Self-check (16-04c): PASSED

- FOUND: docs/measurements/matrix/c-sqlite-16c.jsonl, cpp-abseil-16c.jsonl, cpp-clang2rust-16c.jsonl (1 cold row each), docs/measurements/profile/verify-16c.jsonl (6 verify rows; the 2 clang2rust rows have `"variant": "tests OFF"`)
- FOUND: `verify: pass` as the last line of `$HOME/slicecache-measure/profile-16c/smoke-16/run-270101-180431/c/verify-verdict.txt` and of `c-sqlite`, `c-abseil`, `c-clang2rust/verify-verdict.txt`
- FOUND on origin: bc1b171, 5bc80da, eebd29b, a90bc0d, 28d4938
- `grep -c "^Phase 16: not measured yet\.$" docs/measurements/profile.md` is 1 (only the DIR-08 heading)
- privacy_scan passed on profile.md and the rows files

## 16-04d: verify runs with the DIR-08 alias fix (profile-16d), round 4

**Good: smoke-16, SQLite, abseil and (on 2027-01-02) clang2rust say `verify: pass` with binary 46fd50e (fork 9a2f485e, direct entry format 8). Status: complete for all three projects. The abseil fill now writes 436 direct entries (was 175); only the flag (1) and the framework header (1) are refused. 0 mismatches, 0 failed checks, 0 failed removes. clang2rust is not run: its c-verify takes about 3 hours and cannot end before 00:00 tonight. Start it tomorrow after 06:00.**

### Setup

- Build: slicecache 0.7.0 from the branch head 46fd50e (fork 9a2f485e, FORMAT_VERSION 8; see `.planning/debug/direct-probe-alias-cacheable.md`). Quiet-hours check `measure_overrun 19:24 30`: 0. `R=$HOME/slicecache-measure/profile-16d` is new (mode 700), outside the worktree (`path_within`). No symlinks. Command: `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR="$R/target" nice -n 15 cargo build --release --locked -p slicecache -p slicecache-measure`, 19:24:46 to 19:33:39 local (8 min 53 s), exit 0.
- Checks: `slicecache 0.7.0`, `sccache 0.21.0` (fork), `slicecache-measure --help` exit 0, `ccache-storage-slicecache` is there; `slicecache --help | grep -c 'direct_mode\] \[default: true\]'` prints 1; the stock reference prints `sccache 0.21.0`; `ccache --version` prints `ccache version 4.14.3`.
- `$R/bin-verify.env` and `$R/bin-default.env` (mode 600) name the same new binaries in `$R/target/release`, the same `SCCACHE_REF_BIN` (profile-15 stock build) and `BIN_COMMIT=46fd50e2cca90b904a6c4e0a294fab70ce0ca5b9`. Direct mode is on by default in this binary; the verify steps turn verify on in the sandbox config (`VERIFY=true`) and set `DIRECT=true`, as before.
- Each call went through a small driver `$R/run.sh` (outside the repo): it sources the env file, sets `RUSTC_WRAPPER=` (empty) explicitly, `PROFILE_ROOT=$R`, `PROFILE_DOCS=$R/rows/profile`, `PROFILE_MATRIX_DOCS=$R/rows/matrix` (staging outside the repo, as in 16-04b/c), `ABSEIL_COMMIT=c74b5eef58a62c50fff819c69773e93ef9afd356`, checks `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock`, and writes the log and the exit status to `$R/logs`. `privacy_scan` (empty SHA and hits lists) on each staged file, then a copy to the `-16d` files in the docs. 4 jobs at nice 15; each build behind `measure_gate --no-wait`, at any load.

### smoke-16

- Run folder `$R/smoke-16/run-270102-033555`, 03:35:55Z to 03:38:28Z (19:35 to 19:38 local), **exit 0**; all 14 steps ran; all 14 rows are valid and have `bin_commit` 46fd50e.
- Verdict of tiny: **`verify: pass`** (fill 2 entries, `{"path_define": 1}`; verify warm and folder 2 checks each, 0 mismatches). 0 warning lines with `the entry is removed. Likely reason:` or `so the check failed; the entry stays`. `git status --porcelain docs/measurements` was empty.

### c-verify

| Project | Build | Compiles | Direct entries written | Direct entries not allowed | Checks | Mismatches | Failed checks | Failed removes | Hits | Wall s | CPU s (build / server) | Mean load |
|---------|-------|----------|------------------------|----------------------------|--------|------------|---------------|----------------|------|--------|------------------------|-----------|
| SQLite | fill | 102 (103 requests) | 94 | 0 | 0 | 0 | 0 | 0 | 0 | 44.08 | 74.53 (22.32 / 52.21) | 100.70 |
| SQLite | verify warm | 102 | 0 | 0 | 94 | 0 | 0 | 0 | 102 | 22.27 | 29.33 (15.64 / 13.69) | 113.94 |
| SQLite | verify folder | 102 | 0 | 0 | 94 | 0 | 0 | 0 | 102 | 32.09 | 35.88 (22.45 / 13.43) | 116.63 |
| abseil | fill | 439 | 436 | 2 (flag 1, include_not_modelled 1) | 0 | 0 | 0 | 0 | 2 | 812.97 | 1,959.34 (152.96 / 1,806.38) | 200.92 |
| abseil | verify warm | 439 | 0 | 2 (the same) | 437 | 0 | 0 | 0 | 439 | 125.95 | 398.40 (150.07 / 248.33) | 286.31 |
| abseil | verify folder | 439 | 0 | 2 (the same) | 433 | 0 | 0 | 0 | 439 | 135.46 | 404.95 (145.33 / 259.62) | 205.14 |

The `verify_verdict` output:

```text
SQLite
fill: direct_puts 94, direct_dropped 0, direct_not_allowed {}
verify-warm: checks 94, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 8, changed 0, fault 0
verify-folder: checks 94, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 8, changed 0, fault 0
coverage: 94 of 94 direct entries checked (100.0%)
verify: pass

abseil
fill: direct_puts 436, direct_dropped 0, direct_not_allowed {"flag": 1, "include_not_modelled": 1}
verify-warm: checks 437, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 1, changed 0, fault 0
verify-folder: checks 433, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 5, changed 0, fault 0
coverage: 437 of 436 direct entries checked (100.2%)
verify: pass
```

- SQLite: 03:39Z to 03:41Z (19:39 to 19:41 local), exit 0. The same 8 compiles with no include have no entry, as in 16-04c.
- abseil: the cold step ran 03:47:03Z to 04:03:20Z, verify warm to 04:20:03Z, verify folder to 04:41:44Z (19:47 to 20:41 local), exit 0. The 262 googletest compiles that the probe rule refused in 16-04c now have a direct entry (the alias rule of the fix). The fill has 436 puts and 1 direct hit (a second compile with the same direct key), so 437 compiles have an entry and the warm build checks 437.
- Folder build: 433 checks, not 437. The 4 extra misses with no entry are the 4 googletest library sources (gmock-all.cc, gmock_main.cc, gtest-all.cc, gtest_main.cc): their input is the googletest of the work folder outside the abseil tree, so their direct key keeps the folder. This is by design (DIR-06 shares compiles inside the tree), and the debug record predicted 433. It costs direct hits in a second folder, not correctness.
- Warning lines: SQLite 94 + 94, abseil 437 + 433 `Direct mode verify:` lines, all "is right"; 0 lines with `the entry is removed. Likely reason:` and 0 with `so the check failed; the entry stays`. This agrees with the rows.
- `folder_objects`: SQLite 102 objects, abseil 439 objects, 0 differ. `basedir_in_text` is 0 (not in `direct_not_allowed`) on every row; for abseil it now covers 437 of 439 compiles, because only 2 compiles are refused first.
- The abseil fill costs more server CPU than before: 1,806.38 s against 1,786.83 s in 16-04c (the 262 new entry writes; the debug record "cold_cost" names the follow-ups). Its wall time is 812.97 s against 665.85 s, at a higher load (200.92 against 144.92).
- clang2rust: **not run on 2027-01-01** (see "clang2rust verify run (2027-01-02)" below for the run). Its c-verify took 3 h 16 min in 16-04c (fill 107 min). Started after 19:47 it cannot end before 00:00, and no timed build may run from 00:00 to 06:00. The alias and macro-call rules can make clang2rust compiles cacheable that no verify run checked yet, so this run is still needed: `PROJECT=clang2rust` c-verify with `$R/bin-verify.env`, tomorrow after 06:00 (same driver, `PROFILE_ROOT=$R`).
- Rows: `docs/measurements/profile/verify-16d.jsonl` (4 verify rows), `docs/measurements/matrix/c-sqlite-16d.jsonl` (fill and warm rows) and `docs/measurements/matrix/cpp-abseil-16d.jsonl` (fill row and, after 16-07b, the stock fill of the pair). Commits b5d294f, 2cf4833.

### Deviations (16-04d)

1. **Two gate refusals that I caused (no build ran, no marker stayed).** The gate refuses while a process with `scripts/measure/...sh` in its command line runs. My first smoke-16 call (19:35:23) and my first abseil c-verify call (19:45:41) were refused because a shell of mine that had this text in its command line was still running. Both were called again at once (smoke 19:35:55, abseil 19:47:03). The refused logs are kept as `logs/smoke-16-refused-selfmatch.log`, `logs/c-verify-abseil-refused-selfmatch.log` and `c-abseil/gate-refused-selfmatch-1945.txt`. The empty run folder `smoke-16/run-270102-033523` stays.
2. **Rows files named `-16d`** through the staging folder, as in 16-04b/c.
3. **clang2rust not run** (quiet hours), see above.

### For the clang2rust run tomorrow (after 06:00)

- `$HOME/slicecache-measure/profile-16d/run.sh bin-verify.env c-verify-clang2rust c-verify PROJECT=clang2rust` (in the background; it sets `RUSTC_WRAPPER=`, the staging folders and `PROFILE_ROOT`, and checks `BIN_COMMIT` against HEAD for crates and third_party). Before it: `tail -n 1` of the last verdicts, the quiet-hours check, and no shell of yours with `scripts/measure/...sh` in its command line while it runs (the gate sees it as another measurement).
- The harness writes `$R/c-clang2rust/private/shas.txt` itself and runs `privacy_scan` before each copy. Rows to the `-16d` files after the scan of the staged files.
- The debug record `.planning/debug/direct-probe-alias-cacheable.md` stays in `debug/` until that run says `verify: pass`.

### clang2rust verify run (2027-01-02)

**Good: `verify: pass`, 0 mismatches, 0 failed checks, 0 failed removes.**

- Call: `$R/run.sh bin-verify.env c-verify-clang2rust c-verify PROJECT=clang2rust` (background). `run.sh` now has `REPO` set to the worktree of this run, because the worktree that 16-04d used does not exist any more; the check `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock` passed (head 45458ec). Quiet hours: it started 06:07:44 local and ended 07:41:05 local (14:07:45Z to 15:41:05Z), exit 0. No gate refusal.
- The run took 93 minutes, against 196 minutes in 16-04c, at a lower load (mean load of the rows 28 to 54, against 222 to 327).

| Build | Compiles | Direct entries written | Direct entries not allowed | Checks | Mismatches | Failed checks | Failed removes | Hits | Wall s | CPU s (build / server) | Mean load |
|-------|----------|------------------------|----------------------------|--------|------------|---------------|----------------|------|--------|------------------------|-----------|
| fill | 377 | 111 (23 dropped: too large) | 243 (time_macro 243) | 0 | 0 | 0 | 0 | 0 | 4,289.99 | 13,614.85 (416.49 / 13,198.36) | 54.23 |
| verify warm | 377 | 0 | 243 (the same) | 111 | 0 | 0 | 0 | 377 | 467.23 | 1,680.09 (367.04 / 1,313.05) | 27.88 |
| verify folder | 377 | 0 | 243 (the same) | 107 | 0 | 0 | 0 | 375 | 425.64 | 1,514.00 (332.49 / 1,181.51) | 28.94 |

```text
clang2rust
fill: direct_puts 111, direct_dropped 23, direct_not_allowed {"time_macro": 243}
verify-warm: checks 111, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 266, changed 0, fault 0
verify-folder: checks 107, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 270, changed 0, fault 0
coverage: 111 of 111 direct entries checked (100.0%)
verify: pass
```

- The counts are the same as with binary fc89176 in 16-04c: the alias and macro-call rules of the fix make no clang2rust compile cacheable that was refused before (the 243 `time_macro` refusals come first).
- Server logs (read only in `c-clang2rust/private`): 111 and 107 `Direct mode verify:` lines, all "is right"; 0 lines `the entry is removed. Likely reason:` and 0 lines `so the check failed; the entry stays`. This agrees with the rows.
- The folder build: 375 of 377 hits; the 2 misses keep the folder in their key (basedir in the preprocessed text), as in 16-04c.
- Rows: `privacy_scan` with `c-clang2rust/private/shas.txt` (10 SHAs) and the empty hits list passed on the staged files (a new helper `$R/scan-c2r.sh`, because `$R/scan.sh` uses the empty SHA list and the old worktree). Copies: `docs/measurements/profile/verify-16d.jsonl` (now 6 verify rows) and `docs/measurements/matrix/cpp-clang2rust-16d.jsonl` (the fill row, `bin_commit` 46fd50e, `variant` "tests OFF").
- Closed: the debug record moved to `.planning/debug/resolved/direct-probe-alias-cacheable.md`; DIR-08 is complete in `.planning/REQUIREMENTS.md`; `docs/measurements/profile.md` has the clang2rust result under "Verify runs of round 4".

### Self-check (16-04d): PASSED

- FOUND: `verify: pass` as the last line of `$HOME/slicecache-measure/profile-16d/smoke-16/run-270102-033555/c/verify-verdict.txt`, `c-sqlite/verify-verdict.txt`, `c-abseil/verify-verdict.txt` and (2027-01-02) `c-clang2rust/verify-verdict.txt`
- FOUND: docs/measurements/profile/verify-16d.jsonl (4 verify rows, bin_commit 46fd50e), docs/measurements/matrix/c-sqlite-16d.jsonl, cpp-abseil-16d.jsonl
- FOUND on origin: b5d294f, 2cf4833, 96e1701
- privacy_scan passed on all staged rows files and on profile.md
