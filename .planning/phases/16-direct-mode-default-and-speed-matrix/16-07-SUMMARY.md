---
phase: 16-direct-mode-default-and-speed-matrix
plan: 07
subsystem: measurements
status: complete
tags: [measurements, direct-mode, DIR-08, MEAS-05, sqlite, abseil]
dependency_graph:
  requires: [16-04 (16-04c fills in profile-16c), 16-05 (binary of the switch commit 1175b8a)]
  provides:
    - "SQLite matrix rows at default settings (slicecache warm, stock sccache and stock ccache cold and warm)"
    - "abseil stock matrix rows (stock sccache cold, stock ccache cold and warm)"
    - "DIR-08 pair 1 and the verdict: DIR-08 not met (G cpu +96.74%)"
    - "a gap item for /gsd-plan-phase 16 --gaps"
  affects: [16-08, 16-09]
tech-stack:
  added: []
  patterns: ["staging of rows outside the repo (PROFILE_DOCS / PROFILE_MATRIX_DOCS), privacy_scan, then a copy to the docs"]
key-files:
  created:
    - docs/measurements/profile/abseil-warm-16.jsonl
  modified:
    - docs/measurements/matrix/c-sqlite-16c.jsonl
    - docs/measurements/matrix/cpp-abseil-16c.jsonl
    - docs/measurements/profile.md
decisions:
  - "The matrix rows go to the -16c files (c-sqlite-16c.jsonl, cpp-abseil-16c.jsonl), because the fill rows of 16-04c are there; the pair rows go to abseil-warm-16.jsonl (the plan name; no earlier file)"
  - "DIR-08 is not met after pair 1 (G cpu +96.74%, the rule stops at +15.00% or more); no second pair, no code change"
  - "DIR-08 and MEAS-05 are not marked complete: DIR-08 is not met, and MEAS-05 goes on in plans 16-08 and 16-09"
metrics:
  duration: "about 90 minutes (15:09 to 16:40 local time, 2027-01-01)"
  completed: 2027-01-01
estimate:
  tokens: 80000
actuals:
  tokens: 7500  # chars/4 over the diff (profile.md section, rows files) and this SUMMARY
  tasks: 3
  commits: 4  # git rev-list --count 04b3ee8..HEAD before the final docs commit
plan_head_before: 04b3ee831233e38eab72ac38c749151384a1d303
plan_head_after: a921517ef068c7b27f0655b44521fff58a282b2c  # before the final docs commit
---

# Phase 16 Plan 07: SQLite and abseil matrix rows, DIR-08 warm pairs Summary

**Bad: DIR-08 is not met. On abseil with a full cache, slicecache warm used 308.78 s of CPU against 156.95 s for stock sccache 0.21.0 (G cpu +96.74% after pair 1; the rule stops at +15.00%). The difference is in the server: 161.37 s against 10.12 s. Stock sccache had 439 direct hits, slicecache 175. The SQLite and abseil matrix rows are all valid. The gap item is below.**

## Setup

- Root: `PROFILE_ROOT=$HOME/slicecache-measure/profile-16c` (the plan names profile-16). Work folders `profile-16c/c-sqlite` and `profile-16c/c-abseil` with the stores of the 16-04c fills. No symlinks.
- Precondition: `tail -n 1 profile-16c/c-{sqlite,abseil,clang2rust}/verify-verdict.txt` printed `verify: pass` three times.
- Binary: `profile-16c/bin-default.env` (BIN_COMMIT 1175b8a). `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock`: exit 0. `slicecache --help | grep -c 'direct_mode\] \[default: true\]'`: 1. `ccache --version`: `ccache version 4.14.3`. `SCCACHE_REF_BIN --version`: `sccache 0.21.0`.
- Staging as in 16-04b/16-04c: `PROFILE_DOCS=$PROFILE_ROOT/rows/profile`, `PROFILE_MATRIX_DOCS=$PROFILE_ROOT/rows/matrix`. After each mode, `privacy_scan` (the empty SHA and hits lists `profile-16c/no-shas.txt`, `no-hits.txt`), then a copy to the docs.
- **File names:** the matrix rows go to `docs/measurements/matrix/c-sqlite-16c.jsonl` and `cpp-abseil-16c.jsonl` (`-16c`, because the fill rows of 16-04c are in these files). The pair rows go to `docs/measurements/profile/abseil-warm-16.jsonl` (the plan name). The acceptance commands of the plan that name `c-sqlite-16.jsonl` and `cpp-abseil-16.jsonl` apply to the `-16c` files.
- Each build: 4 jobs at nice 15, behind `measure_gate --no-wait`, at any load (the load at the step starts was about 120 to 416: SQLite 343 to 416, abseil 120.51 to 393.2). All steps ran from 15:10 to 16:30 local time, so no step ran from 00:00 to 06:00. No gate refusal. Logs: `profile-16c/logs/c-rows-sqlite-1607.log`, `c-rows-abseil-1607.log`, `warm-abseil-p1.log` (exit 0 each).

## Task 1: SQLite c-rows

All five steps ran, exit 0. The file has six valid rows.

| Step | Arm | bin_commit | Wall s | CPU s | Hits | Full hits | Mean load | Direct |
|------|-----|-----------|--------|-------|------|-----------|-----------|--------|
| cold (16-04c) | slicecache | fc89176 | 45.03 | 77.38 | 0 / 102 | no | 103.25 | puts 94, not allowed 0 |
| warm | slicecache (`direct_setting` default, `store_limit` default) | 1175b8a | 22.43 | 17.12 | 102 / 102 | yes | 356.34 | hits 94, no entry 8, changed 0, fault 0 |
| sccache-ref-cold | plain sccache (default) | 1175b8a | 47.47 | 65.86 | 0 / 102 | no | 348.33 | |
| ccache-ref-cold | plain ccache (default) | 1175b8a | 44.28 | 66.81 | 0 / 102 | no | 389.77 | |
| sccache-ref-warm | plain sccache (default) | 1175b8a | 20.42 | 15.94 | 102 / 102 | yes | 380.37 | |
| ccache-ref-warm | plain ccache (default) | 1175b8a | 20.21 | 16.01 | 102 / 102 | yes | 364.54 | |

- The slicecache warm row: 94 direct hits against 94 `direct_puts` of the fill (100%), 0 changed, 0 fault. So the binary of the switch commit uses the direct entries of the fill.
- The 8 misses with no entry are the 8 SQLite files with no include after preprocessing (16-04c found the same 8). The fill has `direct_not_allowed` {} : no rule refused them; there is nothing to record.
- The SQLite warm CPU is 17.12 s for slicecache against 15.94 s for stock sccache (+7.4%) and 16.01 s for stock ccache. These are single matrix rows, not pairs; the rule of DIR-08 is for abseil only.
- Commit 1ce8bde.

## Task 2: abseil c-rows and the DIR-08 pair

### abseil c-rows

All three steps ran, exit 0; all rows valid.

| Step | Arm | Wall s | CPU s | Hits | Full hits | Mean load |
|------|-----|--------|-------|------|-----------|-----------|
| sccache-ref-cold | plain sccache (default) | 670.18 | 1,740.06 | 2 / 439 | no | 264.09 |
| ccache-ref-cold | plain ccache (default) | 727.54 | 1,753.80 | 2 / 439 | no | 212.24 |
| ccache-ref-warm | plain ccache (default) | 35.86 | 159.98 | 439 / 439 | yes | 283.75 |

Commit b04cc8f.

### DIR-08 pair 1 (ORDER=ab)

- Dry run first (`PROFILE_DRY_RUN=1`): `next: pair 1 ORDER=ab`. Then one real call. Pair 1 ran from 23:56:40Z to 00:30:13Z.
- The verdict in the docs was checked with `PAIR_FILL_ROWS=docs/measurements/matrix/cpp-abseil-16c.jsonl pair_verdict docs/measurements/profile/abseil-warm-16.jsonl warm-abseil` (the plan's verify command has no `PAIR_FILL_ROWS`; `pair_verdict warm-abseil` needs it). Its output is the same as the verdict lines of the driver log:

```text
pair 1 ORDER=ab: G cpu +96.74%, G wall +125.75% (not rated); direct hits 175, direct misses 264 (no entry 263, changed 0, fault 0, not allowed 1)
combined (1 usable, one): G cpu +96.74%, G wall +125.75% (not rated)
verdict: DIR-08 not met
next: stop
```

| Arm | Wall s | CPU s | Build CPU s | Server CPU s | Hits | Direct hits | Direct misses | Load before / after | Mean load | Valid |
|-----|--------|-------|-------------|--------------|------|-------------|---------------|---------------------|-----------|-------|
| slicecache (1175b8a, default) | 75.40 | 308.78 | 147.41 | 161.37 | 439 / 439 | 175 | 264 (no entry 263, not allowed 1) | 120.51 / 192.71 | 156.61 | yes |
| stock sccache 0.21.0 | 33.40 | 156.95 | 146.83 | 10.12 | 439 / 439 | 439 (its own stats) | 0 | 356.81 / 345.38 | 351.10 | yes |

- Pair 1 is usable: both rows valid, full hits, direct hits 175 of 175 direct entries of the fill (100%), 0 changed, 0 fault, `direct_setting` "default", not a verify row. So no pair is unusable, and there is no reason to explain per the plan's step 3.
- The 263 misses with no entry and the 1 not allowed are the 264 compiles that the fill refused: 262 `__has_include` probes, 1 `-Xarch_x86_64` flag, 1 framework header (`direct_not_allowed` of the fill: probe 262, flag 1, include_not_modelled 1). These refusals stay on purpose (16-04c decisions).
- The stock sccache stats of the pair (`direct_cache_hits` C/C++ 439, `direct_cache_misses` 0) are kept in `profile-16c/logs/warm-abseil-p1-stock-sccache-stats.json`. So stock sccache 0.21.0 uses its own direct mode (preprocessor cache mode) out of the box, and it does not refuse these 264 compiles.
- Load flag: the pair load difference is 194.49 (more than 8). The slicecache arm ran at the lower load, so the load does not explain the gap.
- In both arms 7 of 359 ctest tests time out (absl_mutex_test shards 3 to 5, absl_spinlock_test shards 0 to 3). The ccache warm row has 8 such tests. It is the high load. "When a row is valid" in profile.md has no smoke rule (checked), so the rows stay valid.
- Pair 1 is also the abseil warm row pair of the matrix.
- Commit 90e3a8c.

## Task 3: result section

`docs/measurements/profile.md`, `## Results: abseil warm pairs (DIR-08)`: the sentence with the times and settings, the pair table, the `pair_verdict` output (the same text as above, checked with diff), and the bullets: "DIR-08 is not met.", the CPU split, the probable cause, the server CPU note, wall G (not rated), the load flag, the ctest timeouts, pair 1 as the matrix warm rows, and the next step. `grep -c "^Phase 16: not measured yet\.$"`: 0. `grep -c "abseil-warm-16.jsonl"`: 2. `grep -c "DIR-08 is met\.\|DIR-08 is not met\."`: 1. Commit a921517.

## Gaps for /gsd-plan-phase 16 --gaps

| # | Class | Project | Evidence |
|---|-------|---------|----------|
| 1 | DIR-08 not met | abseil | combined G cpu +96.74% (1 usable pair, the rule stops at +15.00% or more); G wall +125.75% (not rated) |

- CPU per arm (pair 1): slicecache 308.78 s (build 147.41 s, server 161.37 s); stock sccache 0.21.0 156.95 s (build 146.83 s, server 10.12 s). The difference (151.83 s) is almost all in the server (151.25 s).
- Direct counts: slicecache 175 direct hits, 263 misses with no entry, 1 not allowed, 0 changed, 0 fault; the fill stored 175 direct entries and refused 264 (probe 262, flag 1, include_not_modelled 1). Stock sccache: 439 direct hits.
- Probable cause (not proven): the server runs the preprocessor for the 264 compiles with no direct entry in each warm build; stock sccache gets a direct hit for them. If this is true, the refusals of `__has_include` (kept on purpose, because ccache 4.14.3 gives a stale object in that case) cost about 150 s of CPU on abseil, and DIR-08 cannot be met on abseil while they stay.
- Evidence, not proof: on SQLite the server was up only 29 s (no long smoke run), and its server CPU is 1.92 s (slicecache) against 1.22 s (stock sccache), so 0.70 s for the 8 compiles with no entry, about 0.09 s each. On abseil the server difference is 151.25 s for 264 compiles, about 0.57 s each. The SQLite files with no entry have no include, so their preprocessor runs are cheap; the abseil ones include large headers (gtest, abseil).
- A second point for the profile: the server CPU is read when the server stops, after the ctest run of the step (up time 1,066 s for slicecache, 938 s for stock). So it also contains the CPU of the idle server during ctest. The profiled pair must show how much of the 161.37 s is in the build time and how much is in the idle time.
- Next step of the rule: one profiled pair (`PROFILE=1` with a sample, as in Phase 15) to find where the server CPU goes; then a fix (for example a safe direct entry for the `__has_include` case, or a cheaper path for compiles with no entry), then new pairs with a new binary.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Path] The root is profile-16c, not profile-16**
- **Found during:** Task 1 (orchestrator order)
- **Issue:** the plan names `$HOME/slicecache-measure/profile-16`; the passing verify runs, the fills and the binary of the switch commit are in `profile-16c`.
- **Fix:** `PROFILE_ROOT=profile-16c`, `bin-default.env` of profile-16c, staging with `PROFILE_DOCS`/`PROFILE_MATRIX_DOCS` as in 16-04c. No symlinks, no harness change.
- **Commit:** 1ce8bde (and later)

**2. [Rule 3 - Path] Rows files named -16c for the matrix**
- **Found during:** Task 1
- **Issue:** the plan names `c-sqlite-16.jsonl` and `cpp-abseil-16.jsonl`; the fill rows of 16-04c are in the `-16c` files.
- **Fix:** the staged files (fill + new rows) were copied to the `-16c` files. The pair file keeps the plan name `abseil-warm-16.jsonl`.
- **Commit:** 1ce8bde, b04cc8f

**3. [Rule 3 - Blocking] The verify command of Task 2 needs PAIR_FILL_ROWS**
- **Found during:** Task 2
- **Issue:** `pair_verdict ROWS warm-abseil` refuses with no `PAIR_FILL_ROWS`.
- **Fix:** run it with `PAIR_FILL_ROWS=docs/measurements/matrix/cpp-abseil-16c.jsonl`; the output is the same as the driver's.

## Known Stubs

None.

## Threat Flags

None. No code change; each arm ran in its own sandbox (no port 4226, not the owner's install).

## Self-Check: PASSED

- FOUND: docs/measurements/matrix/c-sqlite-16c.jsonl (6 rows, all valid; warm 1, plain ccache 2, plain sccache 2)
- FOUND: docs/measurements/matrix/cpp-abseil-16c.jsonl (4 rows; ccache-ref-warm 1, sccache-ref-cold 1)
- FOUND: docs/measurements/profile/abseil-warm-16.jsonl (2 rows, pair_mode warm-abseil)
- FOUND: docs/measurements/profile.md (DIR-08 section)
- FOUND on origin: 1ce8bde, b04cc8f, 90e3a8c, a921517
