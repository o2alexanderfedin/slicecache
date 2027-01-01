---
phase: 16-direct-mode-default-and-speed-matrix
plan: 02
subsystem: measurement
tags: [build, release, bin-verify.env]
status: complete
requires: []
provides:
  - "$HOME/slicecache-measure/profile-16/target-verify/release/{slicecache,sccache,ccache-storage-slicecache,slicecache-measure} (release, slicecache 0.7.0, direct mode off by default)"
  - "$HOME/slicecache-measure/profile-16/bin-verify.env (SCCACHE_BIN, SLICECACHE_BIN, MEASURE_BIN, SCCACHE_REF_BIN, BIN_COMMIT)"
affects: [16-03, 16-04, 16-05, 16-06, 16-07, 16-08, 16-09]
tech-stack:
  added: []
  patterns: ["fixed program folder outside the repo, named in one env file"]
key-files:
  created:
    - .planning/phases/16-direct-mode-default-and-speed-matrix/16-02-SUMMARY.md
  modified: []
decisions:
  - "SCCACHE_REF_BIN is the profile-15 stock sccache 0.21.0; its binary holds 107 paths with rustc commit 4fe83d837, which is rustc 1.101.0, so it is the rustc 1.101.0 build and not the nightly build beside it"
metrics:
  duration: "about 7 minutes (14:01 to 14:08 local)"
  completed: 2026-12-31
actuals:
  tokens: 2000
  tasks: 1
  commits: 0  # no repo file changed by the task; only this SUMMARY is committed
plan_head_before: 56cc49a571d463f195148158dc971bd9833f44bc
plan_head_after: 56cc49a571d463f195148158dc971bd9833f44bc
---

# Phase 16 Plan 02: Untimed release build for the verify runs Summary

**The release programs of slicecache 0.7.0 from commit 56cc49a (before the default switch, direct mode `[default: false]`) are in `$HOME/slicecache-measure/profile-16/target-verify/release`, outside every checkout. `bin-verify.env` (mode 600) names them, the stock sccache 0.21.0 reference of profile-15 and BIN_COMMIT.**

## Build (not timed, one time)

| Build | Start (local) | Time | Command | Result |
|-------|---------------|------|---------|--------|
| Release slicecache 0.7.0 | 14:01:10 | 6 min 24 s (cargo: 6m 23s) | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR="$R/target-verify" nice -n 15 cargo build --release --locked -p slicecache -p slicecache-measure` (rustc 1.101.0 4fe83d837, the repo toolchain file) | exit 0 |

- `R=$HOME/slicecache-measure/profile-16` (new, mode 700). `path_within` of lib.sh confirms that R is not in the worktree.
- Before the build, `measure_overrun 14:01 30` returned 0. It ran in `bash -c` (zsh does not split the words in `_gate_overlaps`, see 15-02). No build ran from 00:00 to 06:00. No `gate-refused.txt` was written.
- The load average at 14:01 was 28.5 (1 min), 33.7 (5 min) and 48.4 (15 min). Plan 16-01 ran at the same time in another worktree.
- The sccache lib printed 11 compiler warnings (the same fork code as before). They do not change the result.

## Checks

| Check | Result |
|-------|--------|
| `$R/target-verify/release/slicecache --version` | `slicecache 0.7.0` (the version in crates/slicecache/Cargo.toml) |
| `$R/target-verify/release/sccache --version` | `sccache 0.21.0` (our fork) |
| `$R/target-verify/release/slicecache-measure --version` | `slicecache-measure 0.2.0` |
| `$R/target-verify/release/ccache-storage-slicecache` | runs; with no ccache it prints "ccache starts this program; CRSH_IPC_ENDPOINT is not set" |
| `slicecache --help \| grep -c 'direct_mode\] \[default: false\]'` | 1 |
| Stock reference `--version` | exactly `sccache 0.21.0` |
| Stock reference toolchain | `strings` finds 107 paths `rustc/4fe83d837`; `rustc -vV` of 1.101.0 has commit-hash `4fe83d837d4f...` |
| `bin-verify.env` mode | 600 |
| `grep -c '^BIN_COMMIT=[0-9a-f]\{40\}$'` | 1 |
| `grep -c '^SCCACHE_REF_BIN=.*/profile-15/stock/sccache-0.21.0/target/release/sccache$'` | 1 |
| `set -a; . bin-verify.env; set +a` | the four `*_BIN` names point to programs that run |
| `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock` | exit 0 |
| Plan `<verify>` command | exit 0, count 1 |

## bin-verify.env

```
SCCACHE_BIN=/Users/alexanderfedin/slicecache-measure/profile-16/target-verify/release/sccache
SLICECACHE_BIN=/Users/alexanderfedin/slicecache-measure/profile-16/target-verify/release/slicecache
MEASURE_BIN=/Users/alexanderfedin/slicecache-measure/profile-16/target-verify/release/slicecache-measure
SCCACHE_REF_BIN=/Users/alexanderfedin/slicecache-measure/profile-15/stock/sccache-0.21.0/target/release/sccache
BIN_COMMIT=56cc49a571d463f195148158dc971bd9833f44bc
```

The helper `ccache-storage-slicecache` is in the same folder as `SLICECACHE_BIN`.

Later plans load the file with `set -a; . "$R/bin-verify.env"; set +a`. They stop when `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock` fails. The binary after the default switch is built in plan 16-05.

## Safety

- The cargo call had `RUSTC_WRAPPER=` (empty), 4 jobs, `nice -n 15` and an explicit `CARGO_TARGET_DIR` under R.
- Nothing was installed. The owner's install (`~/.local/share/slicecache`, `~/Library/Caches/slicecache`, `~/.config/slicecache`) and port 4226 were not used.
- `measure_gate` was not called, as the plan says (plan 16-01 ran `test-lib.sh` at the same time).
- No file of plan 16-01 (scripts/measure) was changed.

## Deviations from Plan

1. **The help text has three lines, not two, between `SLICECACHE_DIRECT_MODE` and `[default: false]`.** The plan interface says "two lines later". The text wraps over more lines now. The check of the plan (`grep -c 'direct_mode\] \[default: false\]'`) does not depend on the line count and prints 1. No change.
2. **STATE.md, ROADMAP.md and REQUIREMENTS.md are not updated.** Plan 16-01 runs at the same time on the same branch, and DIR-02 and MEAS-05 are not complete after this plan: it only makes the programs for the verify runs. The orchestrator updates the state when the phase is complete (the same as 15-02).

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: `$R/target-verify/release/{slicecache,sccache,ccache-storage-slicecache,slicecache-measure}`
- FOUND: `$R/bin-verify.env` (mode 600, 5 lines, BIN_COMMIT has 40 hex digits and equals HEAD of the worktree)
- FOUND: `$HOME/slicecache-measure/profile-15/stock/sccache-0.21.0/target/release/sccache` (`sccache 0.21.0`, rustc 1.101.0)

## 16-02b: the build for the gap loop (profile-16b)

Gap step (c) of plan 16-04: a new release build of the branch head after the fix of the `-dI` line digest (fork 1ebc07e7, slicecache ae5f331 and the test 8c477ac). The steps are the same as in Task 1 above, with `R=$HOME/slicecache-measure/profile-16b`.

| Build | Start (local) | Time | Command | Result |
|-------|---------------|------|---------|--------|
| Release slicecache 0.7.0 | 2027-01-01 07:33:21 | 10 min 53 s (load average about 300) | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR="$R/target-verify" nice -n 15 cargo build --release --locked -p slicecache -p slicecache-measure` (rustc 1.101.0 4fe83d837) | exit 0 |

- R is new (mode 700) and `path_within` confirms that it is not in the worktree. `measure_overrun 07:33 30` returned 0 (in `bash -c`).
- `git status --porcelain` was empty; the submodule `third_party/sccache` is at 1ebc07e7 with no `+`.
- Checks: `slicecache 0.7.0`, `sccache 0.21.0` (fork), `slicecache-measure 0.2.0`, `ccache-storage-slicecache` runs; `slicecache --help | grep -c 'direct_mode\] \[default: false\]'` prints 1; the stock reference prints exactly `sccache 0.21.0`.
- `bin-verify.env` in R: mode 600, the same five names; the paths point into `$R/target-verify/release`; `SCCACHE_REF_BIN` is the same profile-15 stock binary; `BIN_COMMIT=8c477acc0a84fb1200e196ebd61abb9d6a1ccfb1`. `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock`: exit 0.
