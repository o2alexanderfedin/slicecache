---
phase: 16-direct-mode-default-and-speed-matrix
plan: 08
subsystem: measurements
tags: [matrix, slicefs, rust, stock-sccache, MEAS-05]
status: in-progress  # Task 2 done; Task 1 (clang2rust) waits for the C/C++ DIR-08 fix and its binary
requires: [16-05 (binary of the switch commit 1175b8a in profile-16c), 16-07]
provides: ["SliceFS matrix rows: cold, default-cold, warm, default-warm"]
key-files:
  created:
    - docs/measurements/matrix/rust-slicefs-16.jsonl
decisions:
  - "SliceFS rows use the switch-commit binary (BIN_COMMIT 1175b8a): the C/C++ DIR-08 fix does not touch the Rust path"
  - "Rows file keeps the plan name rust-slicefs-16.jsonl: no -16c fill file exists for SliceFS"
---

# Phase 16 Plan 08: Matrix steps against the stock tools (partial: Task 2 only)

**Task 2 is done: SliceFS v2.8.2 has its four matrix rows at default settings, all valid. Task 1 (clang2rust) is open: it waits for the C/C++ direct-mode fix of DIR-08 and its new binary.**

## Task 2

### Settings

- Branch head at the start: 9adb180 (`git reset --hard origin/feature/phase-16-direct-default-matrix`).
- Root: `PROFILE_ROOT=$HOME/slicecache-measure/profile-16c` (the plan names profile-16; same deviation as 16-07). Work folder `profile-16c/rust-rows` (the mode folder), build folder `profile-16c/rust-rows/rust`. No symlinks.
- Staging as in 16-04c and 16-07: `PROFILE_DOCS=$PROFILE_ROOT/rows/profile`, `PROFILE_MATRIX_DOCS=$PROFILE_ROOT/rows/matrix`.
- Binary: `profile-16c/bin-default.env`, `profile-16c/target-default/release` (BIN_COMMIT 1175b8acb8a686e1d38e4e216870d83f78205cb0). At head 9adb180: `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock` exit 0; `slicecache --help | grep -c 'direct_mode\] \[default: true\]'` 1; `SCCACHE_REF_BIN --version` `sccache 0.21.0`.
- Command: `scripts/measure/profile.sh rust-rows` (dry run first, then one real call with `nohup`, pid in `profile-16c/logs/rust-rows-1608.pid`). Log: `profile-16c/logs/rust-rows-1608.log`.
- Each step behind `measure_gate --no-wait`, 4 jobs at nice 15, at any load. The steps ran from 16:45 to 17:08 local time (2027-01-02T00:45:08Z to 01:07:59Z), so none ran from 00:00 to 06:00. No gate refusal. The mode ended with `done ... steps: cold default-cold warm default-warm`.

### Rows file

- Staged file: `profile-16c/rows/matrix/rust-slicefs-16.jsonl`. `privacy_scan` with `profile-16c/no-shas.txt` and `no-hits.txt`: exit 0. Copy: `docs/measurements/matrix/rust-slicefs-16.jsonl` (the plan name).
- Plan verify line: `missing [] not valid []`, exit 0. Acceptance: `"arm": "plain sccache (default)"` count 2; `"driver_step": "default-warm"` count 1. `/Users/` or `/home/`: 0.

### Rows (SliceFS v2.8.2, commit 94e990e, rustc 1.100.1, NO_TESTS=1)

| Step | Arm | Hits | Misses | Not cacheable | Wall (s) | CPU (s): all = build + server | Cache on disk | Load mean | Tests |
|---|---|---|---|---|---|---|---|---|---|
| cold | slicecache | 0 | 565 | 25 | 596.07 | 2,000.06 = 55.53 + 1,944.53 | 1,027 MiB | 120.61 | - |
| default-cold | plain sccache (default) | 0 | 320 | 270 | 385.06 | 1,831.13 = 1,060.61 + 770.52 | 264 MiB | 215.23 | - |
| warm | slicecache | 565 | 0 | 25 | 90.80 | 276.11 = 55.91 + 220.20 | 1,027 MiB | 280.41 | null |
| default-warm | plain sccache (default) | 320 | 0 | 270 | 234.36 | 1,143.61 = 1,054.20 + 89.41 | 264 MiB | 261.42 | null |

- All four rows `valid: true`, no `invalid_reasons`. slicecache rows: `store_limit` "default", `direct_setting` "default", `bin_commit` 1175b8a. Stock rows: arm `plain sccache (default)`. Both warm rows: 0 misses, `tests` null.
- slicecache store after cold: 612 entries, 3,846,696,384 entry bytes in 1,077,182,464 disk bytes; 0 errors, 0 bad chunks, 0 evicted.
- Finding (not a fault, no cause given): the slicecache cold is slower than the stock cold on wall time (596.07 s against 385.06 s), at a lower mean load (120.61 against 215.23). Total CPU is 2,000.06 s against 1,831.13 s (about 9% more). The warm is faster for slicecache (90.80 s against 234.36 s).
- Do not compare `cpu_server` of the two arms. rust-matrix.sh sets `cpu_build` = user + sys of the build command and `cpu_server` = user + sys of the server process. The slicecache server runs the rustc of its 565 cached compiles, so they are in `cpu_server` (the build CPU is only 55.53 s). Stock sccache runs 270 compiles as not cacheable in the client, so about 1,055 s of rustc is in its `cpu_build` in each build. The two arms put different numbers of compiles under the server (565 against 320).
- The mean loads of each pair differ by more than 8 (cold 94.62, warm 19.0). The step list does not write `pair_flags`, so this is recorded here.

### Deviations (Task 2)

**1. [Rule 3 - Path] The root is profile-16c, not profile-16** — as in 16-07: the switch-commit binary is in profile-16c. `PROFILE_ROOT=profile-16c`, staging with `PROFILE_DOCS`/`PROFILE_MATRIX_DOCS`, no harness change.

## Task 1

Not run. It waits for the C/C++ direct-mode fix of DIR-08: the slicecache rows of clang2rust need the new binary.

## Known Stubs

None.

## Threat Flags

None. No code change. Each arm ran in its own sandbox in the work folder `profile-16c/rust-rows/rust` (rust-matrix.sh, `arm_env`): the slicecache arm has `SLICECACHE_STORE=$WORK/store`, `SLICECACHE_SOCKET=$WORK/daemon.sock` and `SLICECACHE_CONFIG=$WORK/config.toml`; the stock arm has `SCCACHE_DIR=$WORK/sccache-default-dir` and `SCCACHE_SERVER_UDS=$WORK/sccache-default.sock`. No port 4226; not the owner's install.

## Self-Check (Task 2): PASSED

- FOUND: docs/measurements/matrix/rust-slicefs-16.jsonl (4 rows, all valid)
- FOUND: commit 5ad4091 (`git merge-base --is-ancestor`)
- No process of the run is left: `ps -axo pid,command | grep "profile-16c/rust-rows"` printed nothing (17:10 local).
- The sandbox settings above were read in rust-matrix.sh (lines 172 to 202).
