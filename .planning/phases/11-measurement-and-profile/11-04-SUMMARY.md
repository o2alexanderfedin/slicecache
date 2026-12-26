---
phase: 11-measurement-and-profile
plan: 04
subsystem: measurement
status: complete
tags: [measurement, shell, gate, load-rule, profile]
requires: []
provides:
  - "load_rule JOBS NICE MEAN [OTHER] in scripts/measure/lib.sh"
  - "measure_gate MINUTES [--no-wait] in scripts/measure/lib.sh"
  - "scripts/measure/client-time.sh (CLIENT_TIMES_DIR, CLIENT_TIME_PROG)"
  - "docs/measurements/profile.md method part and MEAS-02 decision rule"
affects: [11-05, 11-06, 11-07]
tech-stack:
  added: []
  patterns:
    - "ps snapshot to a file by plain redirect, then one awk pass that excludes the own run tree"
    - "fixture inputs through GATE_PS_FILE, GATE_SELF_PID, GATE_NOW_HM, GATE_LOAD"
key-files:
  created:
    - scripts/measure/test-lib.sh
    - scripts/measure/client-time.sh
    - docs/measurements/profile.md
  modified:
    - scripts/measure/lib.sh
decisions:
  - "load_rule with jobs above 8 prints only 'jobs above 8'; nice must be at least 15 for 5 to 8 jobs"
  - "measure_gate refuses when ps fails or the process snapshot is empty (fail closed)"
  - "With GATE_NOW_HM set, the quiet-hours check adds the waited minutes to the fixture time"
  - "An empty quiet window (start equal to end) never refuses; MEASURE_QUIET_HOURS accepts HH-HH or HH:MM-HH:MM"
requirements: [MEAS-01, MEAS-02]
metrics:
  duration: "about 10 minutes"
  completed: 2026-12-25
commits: 3
plan_head_before: 1e807db864b8b6f63cbe828c970a8c93311b1880
plan_head_after: 93ab6637036130b92987070cda63becc43d0afc5
actuals:
  tokens: 6200
  tasks: 2
  commits: 3
---

# Phase 11 Plan 04: Load rule, measurement gate and profile method Summary

`load_rule` and `measure_gate` in lib.sh (bash 3.2, awk, fixture-tested in 35 cases), a `client-time.sh` wrapper that records per-call client CPU, and the method part of `docs/measurements/profile.md` with the MEAS-02 decision rule fixed before any timed build.

## What was built

- **`load_rule JOBS NICE MEAN_LOAD [OTHER]`** (lib.sh): returns 0 with no output when the row is valid. Else it prints the reasons `jobs above 8`, `jobs above 4 without nice 15`, `no load value`, or `mean load differs from the other arm by <d> (more than <LOAD_PAIR_MAX>)`, and returns 1. The difference is rounded to 3 places before the compare.
- **`measure_gate MINUTES [--no-wait]`** (lib.sh): returns 2 without MINUTES. Check 1: other measurement processes, from a `ps -axww` snapshot written by plain redirect. The own run is the top-most measurement script of the ppid chain of `$$` and all its descendants. Check 2: load above `LOAD_START` (24) waits in 60 s steps for at most `GATE_WAIT_MIN` (30) minutes, re-checks check 1 at each step, then starts at any load. Check 3: quiet hours `MEASURE_QUIET_HOURS` (`00-06`), interval now to now + MINUTES, crossing midnight handled with minutes of the day.
- **`client-time.sh`**: `exec /usr/bin/time -p -a -o "$CLIENT_TIMES_DIR/c.$$"` on `$CLIENT_TIME_PROG` (if set) and the arguments. It exits 2 when `CLIENT_TIMES_DIR` is not a folder.
- **`test-lib.sh`**: 35 fixture cases (all behavior-block cases of both tasks, plus a pair difference of exactly 8, an empty process list, and the wait path with quiet hours checked after the wait). Gate cases run under `"$BASH"`, so `/bin/bash scripts/measure/test-lib.sh` tests bash 3.2.
- **`docs/measurements/profile.md`**: what is measured, the four CPU numbers and their sources, stage records, the validity rule, the gate and the refusal procedure (`gate-refused.txt`), the build budget, the MEAS-02 decision rule, clang2rust privacy, the instrumented pair (`lto = true`, `codegen-units = 1` for stock), and three result sections with "Not measured yet.".

## Verification

- `/bin/bash scripts/measure/test-lib.sh`: 35 `ok` lines, no `not ok`, exit 0 (GNU bash 3.2.57).
- `/bin/bash -n` of lib.sh, test-lib.sh and cmake-front.sh: no errors.
- One live run of `measure_gate 1 --no-wait` against the real process list: status 0, `gate: load 21.95`.
- Acceptance greps: `load_rule()` 1, `measure_gate()` 1, `LOAD_PAIR_MAX` present; profile.md has 3 `## Results:` headings, 3 "Not measured yet", `codegen-units` present, and 9 lines that match the method keywords.
- No cargo, cmake or timed build ran.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Critical] ps output could be cut and a failed ps would pass the gate**
- **Found during:** review after Task 2
- **Issue:** BSD `ps` can cut the command column at the terminal width, so a long worktree path could hide `cmake-front.sh`. A failed `ps` gave an empty snapshot, and the gate then passed.
- **Fix:** `ps -axww -o pid=,ppid=,command=`; the gate refuses when ps fails or the snapshot is empty.
- **Files modified:** scripts/measure/lib.sh, scripts/measure/test-lib.sh
- **Commit:** 93ab663

**2. [Rule 1 - Bug] Gate tests did not run under /bin/bash 3.2**
- **Issue:** the gate cases used `bash -c`, which found a newer bash (`~/.local/bin/bash`) first on PATH.
- **Fix:** the cases use `"$BASH" -c`. A float rounding fix for a pair difference of exactly 8 is in the same commit.
- **Commit:** 93ab663

### Process deviations

- The two tasks are marked `tdd="true"`, but there is no separate RED commit: the tests and the code were written together and committed together.
- `client-time.sh` and its four test cases are in the Task 1 commit (7dc40f7), not in the Task 2 commit, because test-lib.sh holds all cases in one file. The Task 2 commit (84f2292) holds only the doc.
- STATE.md, ROADMAP.md and REQUIREMENTS.md were not updated, as the orchestrator asked.

## Known Stubs

- docs/measurements/profile.md: the three sections "Results: abseil cold pair", "Results: clang2rust warm hits" and "Results: Rust warm build of SliceFS" hold "Not measured yet.". This is intended: plans 11-05 to 11-07 fill them.

## Commits

- 7dc40f7: feat(11-04): add load_rule, measure_gate and client-time.sh with fixture tests
- 84f2292: docs(11-04): write the method part of the profile report
- 93ab663: fix(11-04): harden measure_gate and run the gate tests under the calling bash

## Self-Check: PASSED

- FOUND: scripts/measure/lib.sh, scripts/measure/test-lib.sh, scripts/measure/client-time.sh, docs/measurements/profile.md
- FOUND: 7dc40f7, 84f2292, 93ab663 (ancestors of HEAD)
