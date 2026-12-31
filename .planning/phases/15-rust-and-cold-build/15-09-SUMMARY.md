---
phase: 15-rust-and-cold-build
plan: 09
subsystem: measurement harness
status: complete
tags: [measurement, rust, sccache, jobserver, gap-closure, RUST-02]
requires: [15-07 (the fork fix; only its commit is named, not its sha)]
provides:
  - "COLD_RUST_ROWS: profile.sh cold-rust writes a new pair to a new rows file"
  - "profile.sh edit-rust and rust-matrix.sh steps edit and nocache-edit (the edit loop)"
  - "pair-smoke runs the edit steps after its rust pair"
  - "profile.md subsection 'Gap closure of RUST-02' (rules written before the runs)"
affects: [15-10]
tech-stack:
  added: []
  patterns: ["run-once mode with each step in a subshell, rows appended also on a failure", "EXIT trap reverts the edit, then stops the server"]
key-files:
  created: []
  modified:
    - scripts/measure/profile.sh
    - scripts/measure/rust-matrix.sh
    - scripts/measure/lib.sh
    - scripts/measure/test-lib.sh
    - docs/measurements/profile.md
decisions:
  - "COLD_RUST_ROWS is checked at the top level of profile.sh (modes cold-rust and edit-rust), before the work folder is made, so a bad name refuses in a real run with no folder, marker or gate"
  - "The rules text names the fork fix as 'the fork commit of plan 15-07, which the third_party/sccache pointer names at BIN_COMMIT', so it does not depend on the sha and needs no placeholder (profile.md must keep every line for the no-removed-line guard)"
  - "edit-rust runs each step in a subshell; nocache-edit runs only when edit completed; the rows that exist are appended to the docs file before the stop"
  - "The test of a real (not dry) run with a bad COLD_RUST_ROWS uses the stub tree with a gate that refuses all minutes, so a missing check can never start a real build from test-lib.sh"
metrics:
  duration: "about 35 min"
  completed: 2026-12-31
  tasks: 3
  files: 5
estimate:
  tokens: 75000
  tasks: 3
actuals:
  tokens: 6900
  tasks: 3
  commits: 3
plan_head_before: d97c0b460039b20d7f98fcf4d4b6a8a0fafe82dc
plan_head_after: d12b82c1c76efa679f0fd4e0845eb6f38e2cdfb8
---

# Phase 15 Plan 09: rows file option, edit loop and gap-closure rules Summary

`profile.sh cold-rust` can now write the gap-closure pair to `slicefs-15b.jsonl` as pair 1 of a new file. The new mode `profile.sh edit-rust` measures one rebuild of the largest SliceFS crate after a one-line edit, with slicecache and with no cache. profile.md has the rules that rate both: J at most 4.2, the stage rule, G wall rest at most +5%, and a fallback design. They were committed before any timed run.

## What was built

- **Task 1, COLD_RUST_ROWS** (commit d396e00): `cold_rust_rows` in profile.sh gives the rows file name (default `slicefs-15.jsonl`). It refuses a name with a `/`, a leading `.`, a character other than `[A-Za-z0-9._-]`, or no `.jsonl` end. The check runs before the work folder is made. `mode_cold_rust` passes `$DOCS/$RUST_ROWS` to `pair_run`. The pair markers stay per work folder, so a new rows file needs a new PROFILE_ROOT (the header comment says so and names `profile-15b`).
- **Task 2, the edit loop** (commit 2d902e0):
  - lib.sh: `edit_file_from_metadata WS` (cargo metadata JSON on stdin) and `edit_file WS` (`cargo metadata --no-deps --offline`, no build). They pick the member whose folder of its first lib target (else bin target) holds the most bytes of `.rs`.
  - rust-matrix.sh: `build` keeps the target folder with `KEEP_TARGET=1`. `step_edit` runs `arm_env slicecache`, needs the target and store of cold, and removes neither. `step_nocache_edit` runs `arm_env none`, does a full base build (row `nocache-base`), then the same edit. Both append `// slicecache edit-loop measurement`, rebuild, write the row with `edit_file` (text) and `compiled_units` (a JSON number), and revert. The revert also runs from the EXIT trap, before the server stop. Both fail when the rebuild compiled as many units as the full build. `step_edit` also checks that the store and the target exist after the build.
  - profile.sh: mode `edit-rust`. It needs `cold-rust/pair1.started` and exactly 2 rows in the rows file. It has a dry run. It runs once (`once`), with EXPECT_SLICEFS_EDIT=10 and EXPECT_SLICEFS_NOCACHE_EDIT=25, each step behind the gate, with WORK = `<root>/cold-rust/rust`. The rows go to `${COLD_RUST_ROWS%.jsonl}-edit.jsonl`. `pair-smoke` calls `smoke-edit` and `smoke-nocache-edit` after its rust pair.
- **Task 3, the rules** (commit d12b82c): `### Gap closure of RUST-02` comes after "Build budget of Phase 15" and before the COLD-02 results. It has the budget, conditions 1 to 3 (J, the stage rule with the rating when the extra rustc CPU is 0 or below, G wall rest with E), the RUST-02 decision, the fallback design ((a) SCM_RIGHTS, (b) a token proxy, with the points to check) and the edit loop (reported, not rated). It is inserted only: the diff against 69e6de9 removes no line.

## Verification

- `bash scripts/measure/test-lib.sh`: 284 ok, 0 not ok (240 before). `/bin/bash` 3.2 gives the same result. `bash -n` passes on profile.sh, rust-matrix.sh and lib.sh.
- New cases: 14 for COLD_RUST_ROWS (new file at pair 1 ba, the old file unchanged, the default still stops, five bad names, a real run with a bad name makes no folder and no gate call, an old marker refuses); 21 for edit-rust (dry-run refusals and output, a stub run end to end after a stub cold-rust pair, the order, the folders, the gates 10 and 25, the rows, the second-run refusal, a failed edit that appends its row and skips nocache-edit); 4 for edit_file (the fixture picks `b/src/lib.rs` although `a/src/lib.rs` is larger; no JSON fails; the real `cargo metadata` on the fixture); 5 for pair-smoke (a stub run in a short `/tmp` root with a stub cargo: the edit steps after the rust pair, in `<run>/rust`, nothing in PROFILE_DOCS).
- A one-off check, not in the repo: the real `rust-matrix.sh nocache-edit` ran in a scratch tree with a fake cargo (it prints "Compiling" lines and builds nothing) and a stub gate. Rows: `nocache-base` with compiled_units 2, then `nocache-edit` with `b/src/lib.rs` and 1, and no `hits` field; the source was clean and the target removed. With a fake full rebuild, the step failed with "the edit rebuild compiled every unit (2 of 2 ...)" and the source was still clean (the trap revert).
- Plan acceptance greps: all at their EXPECT values. The `step_edit` body has `arm_env slicecache` one time and no `server_stop` or `safe_rm`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Safety] The real-run refusal test runs in the stub tree**
- **Found during:** Task 1 (RED run)
- **Issue:** A test of a real (not dry) run with a bad COLD_RUST_ROWS called the real profile.sh. Before the fix existed, this went to the real `measure_gate`. The quiet hours refused it, but in the daytime it could have started a SliceFS build.
- **Fix:** The case runs in the stub tree with `STUB_GATE_MAX=0`, so no arm can start, and it also checks that the gate got no call.
- **Files modified:** scripts/measure/test-lib.sh
- **Commit:** d396e00

**2. [Rule 1 - Bug] `units_of` with a missing log**
- **Found during:** Task 2
- **Issue:** `[ -e LOG ] && grep ...` returns 1 for a missing log, and with `set -e` an assignment `full=$(units_of ...)` would end the script with no message.
- **Fix:** `if [ -e LOG ]; then grep -c ... || true; fi`, so the result is empty and the caller gives the reason.
- **Files modified:** scripts/measure/rust-matrix.sh
- **Commit:** 2d902e0

### Other notes

- The stub arm of test-lib.sh now makes its WORK folder and logs `step WORK` to `arm-work`. A copy of it is the stub `rust-matrix.sh`. The existing cases do not change.
- Task 1 test 4 (an old `pair1.started` refuses) passed before the change, because `pair_run` already had the check. It stays as a guard.

## Dependency on plan 15-07

15-07 ran at the same time. No file of 15-07 was changed. The rules text does not need the fork sha: it names "the fork commit of plan 15-07, which the `third_party/sccache` pointer names at BIN_COMMIT". So there is no placeholder for 15-10 to fill in this section. 15-10 gives the short fork commit in its own results sentence, as its plan says.

## Known Stubs

None.

## Threat Flags

None. The edit writes one comment line only into the SliceFS clone under WORK, and reverts it (T-15-38). COLD_RUST_ROWS is checked before any folder or marker (T-15-32).

## Self-Check: PASSED

- FOUND: scripts/measure/profile.sh, scripts/measure/rust-matrix.sh, scripts/measure/lib.sh, scripts/measure/test-lib.sh, docs/measurements/profile.md
- FOUND commits: d396e00, 2d902e0, d12b82c (ancestors of HEAD)
