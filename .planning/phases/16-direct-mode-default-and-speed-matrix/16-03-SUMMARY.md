---
phase: 16-direct-mode-default-and-speed-matrix
plan: 03
subsystem: measurement
tags: [measure, harness, direct-mode, verify, DIR-08, pair_verdict, profile.sh, rules]
status: complete
requires:
  - "16-01: step_run, flow_c_verify, flow_c_rows, flow_rust_rows, the stub arm with STUB_SLICECACHE"
provides:
  - "lib.sh pair_verdict mode warm-abseil (the DIR-08 rule, with the fill of PAIR_FILL_ROWS)"
  - "lib.sh verify_verdict FILLROWS VERIFYROWS PROJECT (the verify rule of D9)"
  - "profile.sh mode warm-abseil (DIR-08 pairs, rows to docs/measurements/profile/abseil-warm-16.jsonl)"
  - "profile.sh c-verify writes verify-verdict.txt after its three steps"
  - "profile.sh mode smoke-16 (all Phase 16 paths once on tiny projects, no docs rows)"
  - "docs/measurements/profile.md: Rules for Phase 16 and two empty result headings, pushed in their own commit"
affects: [16-04, 16-05, 16-06, 16-07, 16-08, 16-09]
tech-stack:
  added: []
  patterns:
    - "a new pair_verdict mode in its own branch with its own formatter and an early exit, so the old modes print the same bytes"
    - "the fill check runs before any pair, also with no rows, so pair_run stops before the gate"
key-files:
  created:
    - .planning/phases/16-direct-mode-default-and-speed-matrix/16-03-SUMMARY.md
  modified:
    - scripts/measure/lib.sh
    - scripts/measure/profile.sh
    - scripts/measure/test-lib.sh
    - docs/measurements/profile.md
decisions:
  - "pair_verdict warm-abseil checks the fill (PAIR_FILL_ROWS set, a cold row, direct_puts above 0) before it reads any pair, also with no pair; so pair_run stops before it passes the gate (T-16-08)"
  - "warm-abseil: a missing wall does not make a pair unusable (wall is not rated); a missing cpu does (reason 'no cpu')"
  - "verify_verdict gives 'no verify row' also when the verify-folder row is missing (after the mismatch check), because 'pass' needs 0 mismatches in both verify rows"
  - "smoke-16 refuses a dry run (it is not a pair mode or a step list)"
  - "smoke-16 runs the rust steps in <run>/r (not <run>/rust) and checks +23 characters (r/sccache-default.sock, the longest socket path), so the run folder of PROFILE_ROOT=$HOME/slicecache-measure/profile-16 (78 characters) gives 101 bytes, below the limit of 103"
  - "smoke-16 gives the rust steps EXPECT_SMOKE minutes (not the SliceFS minutes 30, 30, 10, 10)"
  - "warm-abseil also exports SAMPLE_SECS=0, as c-rows does, so a caller's SAMPLE_SECS cannot start a sample in a matrix row"
  - "need_stock_ccache: one ccache 4.14.3 check for c-rows and smoke-16 (the messages did not change)"
metrics:
  duration: "about 44 minutes (01:18 to 02:02 local time, 2027-01-01)"
  completed: 2027-01-01
actuals:
  tokens: 15800  # chars/4 over the diff of scripts and docs (63311 chars)
  tasks: 3
  commits: 7  # 6 code and docs commits and the first state commit a61ecd9; this SUMMARY update comes on top
plan_head_before: bffc3bdf4ddce9161b7a69cd755f3c45e4d76b0f
plan_head_after: 40f3d33b91f14d9227d5960ce0fd844b93f778bb
---

# Phase 16 Plan 03: DIR-08 pair mode, verify verdict, smoke-16 and the Phase 16 rules Summary

**The DIR-08 rule (`pair_verdict ROWS warm-abseil`) and the verify rule of D9 (`verify_verdict`) are now tested functions in lib.sh. profile.sh has the modes `warm-abseil` and `smoke-16`, and c-verify writes its verify verdict. The Phase 16 rules are in docs/measurements/profile.md in their own commit (61ea03d), pushed before any timed build. test-lib.sh runs 621 "ok" lines, with no "not ok", under bash 5.2.37 and /bin/bash 3.2.57.**

## What changed

| File | Change |
|------|--------|
| `scripts/measure/lib.sh` | `pair_verdict` accepts `warm-abseil`. The new mode has its own branch: the fill check first, then one line per pair (G cpu and G wall with two decimals, "(not rated)" for wall, the direct hits and the direct misses per kind), then the combined line, the verdict and the next pair. The function `comb` moved to the top of the Python part (same code, so the old modes print the same text). New function `verify_verdict`. |
| `scripts/measure/profile.sh` | Mode `warm-abseil`: W = `PROFILE_ROOT/c-abseil`; checks stock sccache 0.21.0, ABSEIL_COMMIT, the markers of c-verify and of the c-rows step sccache-ref-cold, the file sccache-ref-cold.done and the arm of the stock fill row, also in a dry run; then `pair_run warm-abseil` with REF_DEFAULT=1, WARM_RUNS=1, STORE_LIMIT=default, PROFILE=0, SAMPLE_SECS=0 and no DIRECT or VERIFY. `flow_c_verify` runs `verify_verdict` after its steps (not in a dry run), writes `verify-verdict.txt` and says "the default switch waits" for a verdict other than pass. Mode `smoke-16`. Function `need_stock_ccache`. Header paragraphs, the mode list, the usage line and the dry-run case. |
| `scripts/measure/test-lib.sh` | 149 new cases: the DIR-08 rule at its limits with 1, 2 and 3 pairs and every not-usable reason; the fill errors; the verify rule with every verdict; dry runs and stub runs of warm-abseil; the verdict of a stub c-verify; a dry run and a stub run of smoke-16 (short /tmp root, stub cargo, stub ccache). The stub arm now writes `project` (when PROJECT is set) and `verify_direct: true` (when VERIFY=true), as cmake-front.sh does. |
| `docs/measurements/profile.md` | `## Rules for Phase 16` (arms, binaries and settings; verify runs; DIR-08 rule; matrix rows; build budget; a mismatch) and the headings `## Results: verify runs (DIR-02)` and `## Results: abseil warm pairs (DIR-08)`, each with "Phase 16: not measured yet." |

## Verification

- `/bin/bash -n` passes on lib.sh and profile.sh.
- `bash scripts/measure/test-lib.sh`: 621 ok, 0 not ok, exit 0 (bash 5.2.37 at `~/.local/bin/bash`).
- `/bin/bash scripts/measure/test-lib.sh` (3.2.57): 621 ok, 0 not ok, exit 0.
- The old pair_verdict cases pass unchanged, including the byte compare of the cold-rust verdict with the text block in profile.md.
- Acceptance greps: `warm-abseil` in lib.sh 5, `DIR-08 met` in lib.sh 4, `warm-abseil` in profile.sh code lines 9, `abseil-warm-16.jsonl` in profile.sh 2, `warm-abseil` in test-lib.sh 104; `^verify_verdict()` 1, `verify_verdict` in profile.sh code lines 1, `smoke-16` in profile.sh code lines 5, `verify_verdict` in test-lib.sh 30; profile.md: the rules heading 1, "not measured yet" 2, each result heading 1, `verify_verdict` 1, `C2R_TESTS=OFF` 1, `#170` 1.
- All profile.sh cases run in the stub tree (stub measure_gate, stub arms) or exit before any gate. No build, no cargo, no real gate ran.
- Tracer gate after Task 1 (interactive, human_verify_mode end-of-phase, automated verify): the verify ran again under both shells and passed, so Task 2 went on.

## TDD Gate Compliance

- Task 1: RED `cba86af` (82 new cases fail, the negative cases pass), GREEN `74c6a30` (563 ok).
- Task 2: RED `95bbc15` (49 new cases fail), GREEN `be5f728` (619 ok).
- Fix after the review: `40f3d33` (621 ok; the stub run of smoke-16 now uses a root of 51 characters, which the old +26 check refused).
- Task 3 is docs only (no TDD).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The socket paths of smoke-16**
- **Found during:** Task 2, and again in the last review
- **Issue:** The plan names `<run>/c/sccache-ref.sock` as the longest socket path (+19 characters). The rust steps run rust-matrix.sh, whose stock arm uses `$WORK/sccache-default.sock`. With `<run>/rust` this is +26. Plan 16-04 uses PROFILE_ROOT=$HOME/slicecache-measure/profile-16, so the run folder has 78 characters and the path would have 104 bytes, above the limit of 103: the smoke would refuse.
- **Fix:** The rust sub folder is `<run>/r`, and the check uses +23 (101 bytes with the 16-04 root). The stub run uses a root of 51 characters, as on this Mac.
- **Files modified:** scripts/measure/profile.sh, scripts/measure/test-lib.sh
- **Commits:** be5f728, 40f3d33

**1b. [Rule 1 - Bug] Gate minutes of the smoke rust steps**
- **Found during:** the last review
- **Issue:** `flow_rust_rows` uses EXPECT_SLICEFS_COLD, REF and WARM (30, 30, 10, 10). The header of smoke-16 says EXPECT_SMOKE minutes per step.
- **Fix:** smoke-16 sets the three values to EXPECT_SMOKE. The stub run checks that the largest gate value is 10 (the pair gate, 5 + 5).
- **Files modified:** scripts/measure/profile.sh, scripts/measure/test-lib.sh
- **Commit:** 40f3d33

**2. [Rule 2 - Correctness] verify_verdict with no verify-folder row**
- **Found during:** Task 2
- **Issue:** The verdict order of the plan gives "pass" when the verify-folder row is missing, but "pass needs 0 mismatches in both verify rows".
- **Fix:** After the mismatch check, a missing verify-folder row gives "no verify row". A test case covers it.
- **Files modified:** scripts/measure/lib.sh, scripts/measure/test-lib.sh
- **Commit:** be5f728

**3. [Rule 2 - Correctness] SAMPLE_SECS=0 in warm-abseil**
- **Found during:** Task 1
- **Issue:** The plan's export list for warm-abseil has no SAMPLE_SECS. A caller's SAMPLE_SECS would reach the arms (cmake-front.sh samples only with PROFILE=1, so the effect is small, but c-rows sets it to 0 too).
- **Fix:** warm-abseil exports SAMPLE_SECS=0.
- **Files modified:** scripts/measure/profile.sh
- **Commit:** 74c6a30

**4. [Test count] The ok count of the plan is old**
- The plan says `HEAD=341 EXPECT>=388` (+47). After plan 16-01 the base was 472 ok. This plan adds 149 cases: 621 ok.

## Known Stubs

- `docs/measurements/profile.md`, the two result headings have the line "Phase 16: not measured yet." The plan wants these empty headings. Plan 16-04 (verify runs) and the DIR-08 pair plan fill them. They are not defects, so they are not in `.planning/WINDOWS.md`.

## Checks against the real arm scripts (read only)

- Real rows of cmake-front.sh have `project` (sqlite, abseil, clang2rust, tiny) and `full_hits` on each kind of row, also the stock sccache rows (`docs/measurements/matrix/*.jsonl`, `profile/abseil-15.jsonl`). So the stub rows match the real rows in the fields that the two functions read.
- cmake-front.sh accepts PROJECT=tiny for every step, and the tiny source is a git project with 4 commits, so the folder step (git worktree) works on it. WARM_RUNS=1 replaces the tiny default of 2.

## Smoke run

- This plan defines `smoke-16` but does not run it ("No build and no timed run in this plan"). The real smoke run is the first step of plan 16-04. It builds, so it waits until 06:00 local time (this plan ran at about 01:20 to 01:50, in the quiet hours).

## Requirements

- DIR-08, DIR-02 and MEAS-05 are not marked complete. This plan gives the rules and the driver for them. DIR-02 needs the verify runs and the switch (16-04, 16-05). DIR-08 needs the pairs. MEAS-05 needs the measured rows.

## Self-Check: PASSED
