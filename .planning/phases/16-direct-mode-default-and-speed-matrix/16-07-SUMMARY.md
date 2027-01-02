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
    - "16-07b (BIN 46fd50e, profile-16d): DIR-08 met (G cpu +7.85%, median of 3 usable pairs); the SQLite slicecache warm row with the new binary"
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
    - docs/measurements/matrix/c-sqlite-16d.jsonl (16-07b)
    - docs/measurements/matrix/cpp-abseil-16d.jsonl (16-07b)
    - docs/measurements/profile/abseil-warm-16d.jsonl (16-07b)
decisions:
  - "The matrix rows go to the -16c files (c-sqlite-16c.jsonl, cpp-abseil-16c.jsonl), because the fill rows of 16-04c are there; the pair rows go to abseil-warm-16.jsonl (the plan name; no earlier file)"
  - "DIR-08 is not met after pair 1 (G cpu +96.74%, the rule stops at +15.00% or more); no second pair, no code change"
  - "DIR-08 and MEAS-05 are not marked complete: DIR-08 is not met, and MEAS-05 goes on in plans 16-08 and 16-09"
  - "16-07b: DIR-08 met with binary 46fd50e (G cpu +7.85%, median of 3 usable pairs); the pair of 16-07 stays as history in abseil-warm-16.jsonl"
  - "16-07b: the stock fill ran again in profile-16d (c-rows abseil, all 3 stock steps); only the sccache-ref-cold row is shipped (the fill of the pairs); the ccache rows and the 4 new SQLite stock rows stay in staging"
  - "16-07b: DIR-08 is not marked complete in REQUIREMENTS.md by this round (left to the orchestrator; the clang2rust verify run with the same binary is still open)"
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
round_16_07b:
  commits: 7  # git rev-list --count 46fd50e..e610a8b (16-04d and 16-07b together, docs only)
  plan_head_before: 46fd50e2cca90b904a6c4e0a294fab70ce0ca5b9
  plan_head_after: e610a8b01a71478bab3b4684ac51aafe692ca4b7
---

# Phase 16 Plan 07: SQLite and abseil matrix rows, DIR-08 warm pairs Summary

**Current result (16-07b, at the end of this file): Good: DIR-08 is met with binary 46fd50e (G cpu +7.85%, the median of 3 usable pairs; limit +10.00%).** First result (binary 1175b8a): **Bad: DIR-08 is not met. On abseil with a full cache, slicecache warm used 308.78 s of CPU against 156.95 s for stock sccache 0.21.0 (G cpu +96.74% after pair 1; the rule stops at +15.00%). The difference is in the server: 161.37 s against 10.12 s. Stock sccache had 439 direct hits, slicecache 175. The SQLite and abseil matrix rows are all valid. The gap item is below.**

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

## 16-07b: DIR-08 pairs with the alias fix (profile-16d), round 4

**Good: DIR-08 is met. Binary 46fd50e against stock sccache 0.21.0 on abseil with a full cache: G cpu +6.29% (pair 1, ab), +8.53% (pair 2, ba), +7.85% (pair 3, ab); combined +7.85% (median of 3 usable pairs, limit +10.00%). The slicecache arm has 437 direct hits of 439; its server CPU is about 19 s against about 9.5 s for stock. The SQLite slicecache warm row ran again with the new binary: 94 direct hits of 94, 17.44 s CPU.**

### Setup

- Root `PROFILE_ROOT=$HOME/slicecache-measure/profile-16d` (new; no symlinks), binary and env files of 16-04d (`bin-default.env` and `bin-verify.env` name the same binaries, `BIN_COMMIT` 46fd50e, the same `SCCACHE_REF_BIN`). Staging with `PROFILE_DOCS=$R/rows/profile` and `PROFILE_MATRIX_DOCS=$R/rows/matrix`, `privacy_scan`, then a copy to the `-16d` files, as in 16-04c and 16-07.
- The verify verdicts of 16-04d came first: SQLite and abseil `verify: pass` (clang2rust waits for tomorrow, see 16-04d).
- The stock fill: `warm-abseil` needs the c-rows step `sccache-ref-cold` in the same work folder. The fills of profile-16c were not moved (whether the stock cache survives a move to a new path was not tested), so `PROJECT=abseil` c-rows ran in profile-16d: sccache-ref-cold (04:41:55Z to 04:53:24Z, 675.52 s wall, 1,769.85 s CPU, valid), then ccache-ref-cold and ccache-ref-warm (the step list has no way to stop after the first step). The two ccache rows stay in the staging file only; the stock ccache rows of the matrix stay those of cpp-abseil-16c.jsonl.
- Each pair: a dry run first (`next: pair N ORDER=...`), then one call of `profile.sh warm-abseil` with `EXPECT_ABSEIL_WARM=20` (see Deviations), in a small driver outside the repo that stops when the driver says stop, when a call fails or when the gate refuses. All steps ran from 21:18 to 22:59 local time; no gate refusal; no step near 00:00. `PAIR_FILL_ROWS` is the staged `cpp-abseil-16.jsonl` (fill rows of profile-16d).

### DIR-08 pairs

| Pair | Order | Arm | Wall s | CPU s | Build CPU s | Server CPU s | Hits | Direct hits | Direct misses | Load before / after | Mean load | Valid |
|------|-------|-----|--------|-------|-------------|--------------|------|-------------|---------------|---------------------|-----------|-------|
| 1 | ab | slicecache (46fd50e, default) | 30.77 | 160.58 | 141.69 | 18.89 | 439 / 439 | 437 | 2 (no entry 1, not allowed 1) | 182.00 / 174.44 | 178.22 | yes |
| 1 | ab | stock sccache 0.21.0 | 27.72 | 151.08 | 141.56 | 9.52 | 439 / 439 | – | – | 130.63 / 131.72 | 131.18 | yes |
| 2 | ba | stock sccache 0.21.0 | 28.78 | 151.89 | 142.63 | 9.26 | 439 / 439 | – | – | 172.15 / 185.44 | 178.80 | yes |
| 2 | ba | slicecache (46fd50e, default) | 37.12 | 164.85 | 145.41 | 19.44 | 439 / 439 | 437 | 2 (no entry 1, not allowed 1) | 247.90 / 280.34 | 264.12 | yes |
| 3 | ab | slicecache (46fd50e, default) | 36.56 | 166.57 | 147.12 | 19.45 | 439 / 439 | 437 | 2 (no entry 1, not allowed 1) | 303.59 / 305.77 | 304.68 | yes |
| 3 | ab | stock sccache 0.21.0 | 31.71 | 154.44 | 144.46 | 9.98 | 439 / 439 | – | – | 216.25 / 221.03 | 218.64 | yes |

```text
pair 1 ORDER=ab: G cpu +6.29%, G wall +11.00% (not rated); direct hits 437, direct misses 2 (no entry 1, changed 0, fault 0, not allowed 1)
pair 2 ORDER=ba: G cpu +8.53%, G wall +28.98% (not rated); direct hits 437, direct misses 2 (no entry 1, changed 0, fault 0, not allowed 1)
pair 3 ORDER=ab: G cpu +7.85%, G wall +15.29% (not rated); direct hits 437, direct misses 2 (no entry 1, changed 0, fault 0, not allowed 1)
combined (3 usable, median): G cpu +7.85%, G wall +15.29% (not rated)
verdict: DIR-08 met
next: stop
```

- The same output comes from `PAIR_FILL_ROWS=docs/measurements/matrix/cpp-abseil-16d.jsonl pair_verdict docs/measurements/profile/abseil-warm-16d.jsonl warm-abseil` (checked with diff against the driver log).
- Pair 1 ran 05:18:48Z to 05:49:46Z, pair 2 05:49:51Z to 06:23:11Z, pair 3 06:23:16Z to 06:59:05Z.
- All 6 rows are valid, with full hits. Each slicecache row: 437 direct hits for 436 direct puts of the fill (at least 90%), 0 changed, 0 fault, `direct_setting` "default", not a verify row. So all 3 pairs are usable.
- The CPU split: build CPU almost equal in each pair; the server difference is about 9.5 to 10.2 s (in 16-07 it was 151.25 s). This agrees with the sandbox of the debug record (server about 19 s against 10 s).
- Each pair has the load flag (47.04, 85.32, 86.04); the slicecache arm had the higher mean load in each pair.
- ctest: 6 or 7 of 359 tests fail by timeout in each arm (mutex and spinlock shards), as in 16-07; not a validity rule.
- Pair 1 is usable, so its two rows are the abseil warm rows of the matrix.
- The sandbox estimate of the debug record was "about +5 to +6%". The official pairs give +6.29% to +8.53% at a higher load for the slicecache arm.

### SQLite warm row with the new binary

`PROJECT=sqlite` c-rows in profile-16d after its c-verify (19:42 to 19:45 local): all 5 steps ran, all rows valid. Only the slicecache rows go to the docs (`docs/measurements/matrix/c-sqlite-16d.jsonl`: the fill and the warm row); the 4 new stock rows stay in the staging file, and the stock rows of the matrix stay those of c-sqlite-16c.jsonl.

| Step | Arm | bin_commit | Wall s | CPU s (build / server) | Hits | Direct | Mean load |
|------|-----|-----------|--------|------------------------|------|--------|-----------|
| cold (fill) | slicecache (`direct_setting` true) | 46fd50e | 44.08 | 74.53 (22.32 / 52.21) | 0 / 102 | puts 94, not allowed 0 | 100.70 |
| warm | slicecache (`direct_setting` default) | 46fd50e | 18.31 | 17.44 (15.62 / 1.82) | 102 / 102 | hits 94, no entry 8, changed 0, fault 0 | 99.00 |

For comparison (not shipped): stock sccache warm 16.60 s and stock ccache warm 16.07 s CPU in the same session (profile-16d staging), 15.94 s and 16.01 s in c-sqlite-16c.jsonl.

### The matrix rows that plan 16-09 reads now

| Project | slicecache cold | slicecache warm | stock sccache cold | stock sccache warm | stock ccache cold / warm |
|---------|-----------------|-----------------|--------------------|--------------------|--------------------------|
| SQLite | c-sqlite-16d.jsonl (cold) | c-sqlite-16d.jsonl (warm) | c-sqlite-16c.jsonl | c-sqlite-16c.jsonl | c-sqlite-16c.jsonl |
| abseil | cpp-abseil-16d.jsonl (cold) | abseil-warm-16d.jsonl pair 1 | cpp-abseil-16c.jsonl (the 16d row in cpp-abseil-16d.jsonl is the fill of the pairs) | abseil-warm-16d.jsonl pair 1 | cpp-abseil-16c.jsonl |
| clang2rust | cpp-clang2rust-16c.jsonl (binary fc89176; a new fill comes with its verify run tomorrow) | not run yet (plan 16-08 Task 1, open) | not run yet | not run yet | not run yet |
| SliceFS (Rust) | rust-slicefs-16.jsonl (binary 1175b8a, plan 16-08 Task 2) | rust-slicefs-16.jsonl (1175b8a) | rust-slicefs-16.jsonl | rust-slicefs-16.jsonl | – |

Slicecache rows that still have `bin_commit` 1175b8a: the 2 SliceFS rows of rust-slicefs-16.jsonl (16-08 decided that the C/C++ fix does not touch the Rust path), the SQLite warm row of c-sqlite-16c.jsonl (replaced by c-sqlite-16d.jsonl) and the abseil pair of abseil-warm-16.jsonl (history). The stock sccache cold row of abseil exists twice (16c and 16d); the shipped warm pair is on the 16d fill. Which one is the matrix row is the orchestrator's choice; this table keeps the 16c row, because the task said the stock rows stay.

### Deviations (16-07b)

1. **[Rule 3 - Blocking] The stock fill ran again in the new root.** The task named only the new slicecache fill; `warm-abseil` refuses without the c-rows step `sccache-ref-cold` in its work folder. c-rows of abseil ran all three stock steps (about 37 minutes); the two ccache rows are not shipped.
2. **`EXPECT_ABSEIL_WARM=20` for the pairs** (default 10). One warm step with its ctest took about 15 to 17 minutes at this load, so 10 minutes per arm would let the gate start a pair that ends after 00:00. The knob changes only the gate minutes (it is in no row).
3. **Rows files named `-16d`**: matrix `c-sqlite-16d.jsonl`, `cpp-abseil-16d.jsonl`; pairs `abseil-warm-16d.jsonl` (the pair of 16-07 stays in `abseil-warm-16.jsonl` as history).
4. **Two gate refusals that I caused** before the smoke and the abseil c-verify (see 16-04d). No pair and no c-rows step was refused.

### Gaps

None for DIR-08. Open: the clang2rust verify run with binary 46fd50e (about 3 hours; start after 06:00 on 2027-01-02): `PROJECT=clang2rust` c-verify with `profile-16d/bin-verify.env` and `PROFILE_ROOT=$HOME/slicecache-measure/profile-16d` (the driver `profile-16d/run.sh` does this: `run.sh bin-verify.env c-verify-clang2rust c-verify PROJECT=clang2rust`). Plan 16-08 Task 1 (clang2rust matrix rows) must use the fill of that run.

### Self-Check (16-07b): PASSED

- FOUND: docs/measurements/profile/abseil-warm-16d.jsonl (6 rows, pair_n 1 to 3, all valid, bin_commit 46fd50e)
- FOUND: docs/measurements/matrix/cpp-abseil-16d.jsonl (cold and sccache-ref-cold), c-sqlite-16d.jsonl (cold and warm), docs/measurements/profile/verify-16d.jsonl (4 rows)
- FOUND: profile.md `DIR-08 is met.` (1 sentence of the form "DIR-08 is met./is not met."), the pair of 16-07 under "(history)"
- FOUND on origin: b5d294f, 2cf4833, 96e1701, 0675c2c, 026b806, 68db48b
