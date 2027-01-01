---
phase: 16-direct-mode-default-and-speed-matrix
plan: 01
subsystem: measurement
tags: [measure, harness, direct-mode, verify, matrix, profile.sh]
status: complete
requires: []
provides:
  - "cmake-front.sh and rust-matrix.sh knobs DIRECT, VERIFY, STORE_LIMIT (config.toml lines direct_mode and verify_direct; the store limit of the binary)"
  - "row fields direct_setting, verify_direct, store_limit in slicecache rows"
  - "rust-matrix.sh step default-warm"
  - "profile.sh step_run (resumable step lists) and the modes c-verify, c-rows, rust-rows"
  - "profile.sh flow functions flow_c_verify, flow_c_rows, flow_rust_rows (plan 16-03 calls them with PROJECT=tiny and DIRECTVAL=true)"
affects: [16-03, 16-04, 16-05, 16-06, 16-07, 16-08, 16-09]
tech-stack:
  added: []
  patterns:
    - "resumable step list: markers step-NAME.started, .built, .copied; copy-only retry after a refused copy"
    - "knobs checked before any folder is made; fixed config lines only"
key-files:
  created:
    - .planning/phases/16-direct-mode-default-and-speed-matrix/16-01-SUMMARY.md
  modified:
    - scripts/measure/cmake-front.sh
    - scripts/measure/rust-matrix.sh
    - scripts/measure/profile.sh
    - scripts/measure/test-lib.sh
decisions:
  - "c-rows: the direct-hit check after the slicecache warm runs only in the call that ran (or copied) warm; when it stops the mode, the next call goes on with the stock steps (the same rule as a row that is not valid)"
  - "c-rows: the fill check (direct_puts above 0) is skipped in a dry run and when warm is already copied; the 90% rule uses integer math (hits * 10 >= puts * 9)"
  - "step_run writes step-NAME.built only when the build ended with exit 0 and wrote at least one row; else .started stays and the next call refuses (no copy-only loop on an empty rows file)"
  - "step_run treats a refusal of the inner gates (the gate of call, or the gate of the arm script) like a refusal of its own gate: no row and gate-refused.txt present remove .started, so the step runs at the next call"
  - "the privacy scan applies to steps of cmake-front.sh with PROJECT=clang2rust only; rust-rows never scans"
metrics:
  duration: "about 20 minutes (22:11 to 22:31 UTC)"
  completed: 2026-12-31
actuals:
  tokens: 15000  # chars/4 over the diff of the 5 code commits (60096 chars)
  tasks: 2
  commits: 5  # code commits; the docs commits 851f844 and the next one come on top
plan_head_before: 02c1b5496e8cb09662b1b97a93c2a5d351128e2e
plan_head_after: 1d484907e42305b794226e4f5725b4b2d0d5857e
---

# Phase 16 Plan 01: Measurement knobs, default-warm and the Phase 16 step lists Summary

**cmake-front.sh and rust-matrix.sh now take DIRECT, VERIFY and STORE_LIMIT, write `direct_mode` and `verify_direct` into the sandbox config.toml, can use the store limit of the binary, and record the three values in each slicecache row. profile.sh has a resumable `step_run` and the modes c-verify, c-rows and rust-rows. test-lib.sh has 131 new cases and runs 472 "ok" lines, with no "not ok", under bash 5 and /bin/bash 3.2.**

## What changed

| File | Change |
|------|--------|
| `scripts/measure/cmake-front.sh` | Knob checks right after the PROJECT check, before the WORK guards. The config lines are appended after the peer block, as fixed text only. `SLICECACHE_MAX_STORE_BYTES` is exported only when STORE_LIMIT is empty. `row` records `direct_setting` and `verify_direct` for kind cache, and `store_limit` for kind cache and ccache-helper. There is a header paragraph. |
| `scripts/measure/rust-matrix.sh` | The same knob checks, after the WORK guards and before the first `mkdir`. The same config lines. `arm_env slicecache` exports the store limit only when STORE_LIMIT is empty. Rows of ARM slicecache record the three fields. Step `default-warm` (`default-cold \| default-warm \| default-folder`). Header and usage lines updated. |
| `scripts/measure/profile.sh` | `unset DIRECT VERIFY STORE_LIMIT` after the mode check. `MDOCS` (PROFILE_MATRIX_DOCS). New EXPECT defaults. The PROJECT check and C2R_TESTS=OFF for c-verify and c-rows, before the work folder. W = `$ROOT/c-$PROJECT`. New functions `step_run`, `step_finish`, `c_min`, `c_rows_file`, `flow_c_verify`, `flow_c_rows`, `direct_fill_check`, `direct_hit_check` and `flow_rust_rows`, and the modes `c-verify`, `c-rows` and `rust-rows`, in the dry-run case too. Header paragraphs for the step lists and each mode. |
| `scripts/measure/test-lib.sh` | Cases that run the Python part of `row` of both arm scripts on fake input files, to check the three fields on each kind of row. The stub arm also logs its step and knobs to `arm-env`. Its row has `full_hits` and a `slicecache` object (STUB_SLICECACHE). New knobs STUB_INVALID and STUB_EXTRA. The knob cases run the real arm scripts with only the step `toolchain`. Stub cases for c-verify, c-rows and rust-rows. |

## Verification

- `/bin/bash -n` passes on cmake-front.sh, rust-matrix.sh and profile.sh.
- `bash scripts/measure/test-lib.sh` gives 472 ok and 0 not ok (exit 0). `/bin/bash scripts/measure/test-lib.sh` (bash 3.2.57) gives the same result. The count before this plan was 341.
- Acceptance greps, Task 1: STORE_LIMIT in cmake-front.sh 6 (need at least 3), direct_setting 2 (at least 2), `^step_run()` 1 (exactly 1), c-verify in profile.sh 7 (at least 2), verify-16.jsonl 2 (at least 1).
- Acceptance greps, Task 2: `default-cold | default-warm | default-folder` 1 (exactly 1), STORE_LIMIT in rust-matrix.sh 5 (at least 2), c-rows 8, rust-rows 5, rust-slicefs-16.jsonl 2, `ccache version 4.14.3` 2.
- Tracer gate (Task 1): the `<verify>` ran again end to end before Task 2 started, with 406 ok under both shells.
- No build and no timed run. No case calls the real `measure_gate`. The real arm scripts get only the step `toolchain`. The profile.sh cases run the stub copy, with PROFILE_ROOT, PROFILE_DOCS and PROFILE_MATRIX_DOCS in the test temp folder. Port 4226 and the installed slicecache were not touched.

## TDD Gate Compliance

| Task | RED commit | GREEN commit | RED evidence |
|------|------------|--------------|--------------|
| 1 | `ac25d4f` test(16-01) | `70c5b29` feat(16-01) | 353 ok, 53 not ok. The new knob cases failed on their assertions: no config line, and status 0 where 1 was expected. The c-verify cases failed because profile.sh refused the unknown mode with its usage line. The 341 old cases passed. |
| 2 | `3fe31ef` test(16-01) | `fbbc032` feat(16-01) | 418 ok, 42 not ok. The rust-matrix knob cases failed on status or config lines, the default-warm grep found no match, and c-rows and rust-rows failed as unknown modes. Cases 1 to 417 passed. |

The classifier `check tdd-red-evidence` returned `INVALID_RED` / `invalid_record` for both tasks. Its `report_errors` are "Non-TAP data in report", "Missing or incomplete TAP plan" and "Malformed TAP": test-lib.sh prints "ok N - name" lines with no TAP plan line, and other lines between them. Neither task got `RED_EVIDENCE_OK`. The output was not edited to make it parse. The raw RED outputs are only in `/tmp/gsd-16-01/red-task1.txt` and `red-task2.txt` (not in the repo). Semantic assessment: each failing case is a new target case, and each one failed on the planned assertion. No failure came from syntax, a fixture or a case that is not related. There is no refactor commit.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The knob cases use SLICECACHE_BIN=/usr/bin/false, not /usr/bin/true**
- **Found during:** Task 1 (orientation run of the toolchain step)
- **Issue:** with `/usr/bin/true`, `store_alive` (`slicecache stats --json`) succeeds. The script then tries to stop "a server of an earlier run", waits 30 s and exits 1.
- **Fix:** `/usr/bin/false` passes the `-x` check, and no server seems to be alive. SCCACHE_BIN and MEASURE_BIN stay `/usr/bin/true`.
- **Files modified:** scripts/measure/test-lib.sh
- **Commit:** ac25d4f

**2. [Rule 2 - Missing critical] Inner gate refusals leave no marker**
- **Found during:** Task 1
- **Issue:** `step_run` gates and then `call` gates again, and the arm script has its own gate. In the plan, only the first gate refusal leaves no marker. If a later gate refuses (for example, the clock passes into the quiet hours between the gates), `.started` stays, so the next call refuses a step that never built anything.
- **Fix:** before the call, step_run removes `W/gate-refused.txt`. When the call fails with no row and `gate-refused.txt` exists, step_run removes `.started` and stops with "measure_gate refused step NAME before its build".
- **Files modified:** scripts/measure/profile.sh
- **Commit:** 70c5b29

**3. [Rule 1 - Bug prevention] `.built` needs at least one row**
- **Found during:** Task 1
- **Issue:** if a call ends with exit 0 and no row, and `.built` is written, every later call does a copy-only retry of an empty file and stops with "no row". FORCE cannot get past `.built`.
- **Fix:** `.built` is written only when the exit is 0 and the kept rows file has rows. Else `.started` stays, and FORCE=1 runs the step again.
- **Files modified:** scripts/measure/profile.sh
- **Commit:** 70c5b29

**4. [Rule 2 - Test coverage] Extra test knobs and cases**
- The stub env log also records NO_TESTS and PLAIN_SCCACHE, which the rust-rows cases need. STUB_EXTRA adds the SHA text for the privacy case.
- rust-matrix.sh also has config.toml cases (toolchain step with stub `rustc` and `cargo` on PATH), in addition to the refusals that the plan names.

**5. [Rule 1 - Bug] STORE_LIMIT=default did not reach the server that the ccache helper starts**
- **Found during:** the final check (a grep of `max_store` and `config.toml` writers)
- **Issue:** `helper_setup` appends `max_store_bytes = $max_store` (200 GiB) to config.toml for the server that the ccache helper starts. With STORE_LIMIT=default, that server still had a limit of 200 GiB, but its row recorded `store_limit` "default".
- **Fix:** with STORE_LIMIT=default, `helper_setup` writes no `max_store_bytes`. No case covers this: it needs `slicecache setup --ccache` of a real binary. No Phase 16 step uses the ccache helper arm.
- **Files modified:** scripts/measure/cmake-front.sh
- **Commit:** 1d48490

### Not done on purpose

- **Requirements DIR-02 and MEAS-05 are not marked complete.** The plan lists them, but this plan only builds the harness for them. DIR-02 needs the verify runs and the default switch (plans 16-04 and 16-05). MEAS-05 needs the measured rows (plans 16-06 to 16-09). `requirements.mark-complete` was run and then reverted.
- **STATE.md plan position set by hand.** `state.advance-plan` refused, because STATE.md had "Plan: Not started". The line is now `Plan: 2 of 9`, the disk count: the SUMMARY files of 16-01 and 16-02.

### Process note

- Plan 16-02 and a planner pushed commits during this plan. After the first rebase, the plan ledger base is `02c1b54`. The 5 code commits of this plan are all the commits in `02c1b54..1d48490`, except the docs commit 851f844.

## Known Limitations

- The row fields are checked by running the Python part of `row` on fake input files, not on a real build, because this plan runs no build. The cold row of the smoke in plan 16-03 is the first check on a real build.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: scripts/measure/cmake-front.sh, scripts/measure/rust-matrix.sh, scripts/measure/profile.sh, scripts/measure/test-lib.sh
- FOUND commits: ac25d4f, 70c5b29, 3fe31ef, fbbc032, 1d48490 (all ancestors of HEAD)
