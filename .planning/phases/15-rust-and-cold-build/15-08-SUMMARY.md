---
phase: 15-rust-and-cold-build
plan: 08
subsystem: measurement-programs
tags: [rust-02, release-build, bin-env, gap-closure]
status: complete
requires:
  - "slicecache commit 9562cea (plan 15-07): submodule pointer to fork commit cedc5c97"
provides:
  - "release programs of slicecache commit 67d63c8 in $HOME/slicecache-measure/profile-15b/target/release (sccache has the per-rustc jobserver fix)"
  - "$HOME/slicecache-measure/profile-15b/bin.env (mode 600) with BIN_COMMIT=67d63c8893dfc45cf1d9a63343b19d2817bd247a"
affects: [15-10]
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - .planning/phases/15-rust-and-cold-build/15-08-SUMMARY.md
  modified: []
decisions:
  - "15-08: the programs for the new SliceFS pair (15-10) are in profile-15b with BIN_COMMIT 67d63c8; profile-15 and its bin.env (BIN_COMMIT 89b2258) stay for the old rows"
metrics:
  duration: "about 12 minutes (06:03 to 06:15 local time); the build took 9 min 59 s"
  completed: 2026-12-31
actuals:
  tokens: 2500
  tasks: 2
  commits: 0
plan_head_before: 67d63c8893dfc45cf1d9a63343b19d2817bd247a
plan_head_after: 67d63c8893dfc45cf1d9a63343b19d2817bd247a
---

# Phase 15 Plan 08: release rebuild into profile-15b Summary

**The release programs of slicecache commit `67d63c8` (it contains the 15-07 pointer commit `9562cea` to fork commit `cedc5c97`) are in `$HOME/slicecache-measure/profile-15b/target/release`. The `sccache` program has the fix text. The new `bin.env` names them with `BIN_COMMIT=67d63c8893dfc45cf1d9a63343b19d2817bd247a`. Profile-15 is not changed.**

## Commits

This plan changes no file in the repo. It makes only the metadata commit of this SUMMARY (with STATE.md and ROADMAP.md). The measured `commits` is 0: `plan_head_before` and `plan_head_after` are both `67d63c8`.

## Source checks (before the build)

| Check | Result |
|-------|--------|
| `git submodule status third_party/sccache` | ` cedc5c97d843011e7b56f8fccea353a1cf374ad7 third_party/sccache (attempt/remap-folders-93-gcedc5c97)`, starts with a space |
| Submodule HEAD is an ancestor of `origin/slicecache-linked` (after fetch) | yes |
| Submodule HEAD contains the 15-07 fork commit `cedc5c97` | yes (it is `cedc5c97`) |
| Worktree HEAD contains the 15-07 parent commit `9562cea` | yes |
| `git status --porcelain` | empty |
| `BIN_COMMIT=$(git rev-parse HEAD)` | `67d63c8893dfc45cf1d9a63343b19d2817bd247a` (the 15-07 metadata commit; it also holds the 15-09 commits) |

## Quiet-hours check

`bash -c '. scripts/measure/lib.sh; measure_overrun "$(date +%H:%M)" 30'` at 06:03 local time returned 0. `MEASURE_QUIET_HOURS` was not set. The build did not go through `measure_gate`, as the plan says.

## Build (not timed, one time)

| Build | Start (local) | Load at start (1 / 5 / 15 min) | Time | Command | Result |
|-------|---------------|--------------------------------|------|---------|--------|
| Release slicecache 0.7.0 | 06:04:16 | 187 / 125 / 146 | 599 s (cargo: `Finished release profile [optimized] target(s) in 9m 59s`) | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR="$R/target" nice -n 15 cargo build --release --locked -p slicecache -p slicecache-measure` (rustc 1.101.0, the repo toolchain file), from the worktree root | exit 0 |

- `R=$HOME/slicecache-measure/profile-15b`. It did not exist before. It was made with mode 700. `path_within` of lib.sh confirms that R is not in the worktree or in the main checkout.
- The load at the end was 259 / 271 / 224.
- The build log and its marks are in R: `build.start` (start time, load, epoch), `build.end` (epoch), `build.rc` (exit code 0), `build.log` (cargo output). Plan 15-10 does not read them.
- Cargo printed 11 warnings for the `sccache` lib (unused imports and variables, deprecated `filetime` calls, fields that are never read: `inputs`, `crate_link_paths`, `crate_types`). None is the `Pool::inner` warning that 15-07 removed. They are not in the scope of this plan.

## Checks

| Check | Result |
|-------|--------|
| `$R/target/release/slicecache --version` | `slicecache 0.7.0` |
| `$R/target/release/sccache --version` | `sccache 0.21.0` (our fork) |
| `$R/target/release/slicecache-measure --version` | `slicecache-measure 0.2.0` |
| `$R/target/release/ccache-storage-slicecache` | executable; with no ccache it prints "ccache starts this program; CRSH_IPC_ENDPOINT is not set" |
| `grep -c -a 'failed to create the jobserver of the compiler' $R/target/release/sccache` | 1 (the fix is in the program) |
| Task 1 verify, run two times (the second run is the tracer gate) | pass, pass |
| `$HOME/slicecache-measure/profile-15/bin.env` | still has `BIN_COMMIT=89b225835b14adfbc77e5765c4414f10955aa276` |
| `bin.env` mode | 600 |
| `bin.env` loaded in bash with `set -a; . bin.env; set +a` | the three `*_BIN` programs run; `"$SCCACHE_REF_BIN" --version` prints exactly `sccache 0.21.0` |
| `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock` | pass |

## bin.env

`$R/bin.env` has these five lines (in the file, `$HOME` is the full path):

```
SCCACHE_BIN=$HOME/slicecache-measure/profile-15b/target/release/sccache
SLICECACHE_BIN=$HOME/slicecache-measure/profile-15b/target/release/slicecache
MEASURE_BIN=$HOME/slicecache-measure/profile-15b/target/release/slicecache-measure
BIN_COMMIT=67d63c8893dfc45cf1d9a63343b19d2817bd247a
SCCACHE_REF_BIN=$HOME/slicecache-measure/profile-15/stock/sccache-0.21.0/target/release/sccache
```

`SCCACHE_REF_BIN` is the stock sccache 0.21.0 of profile-15 (reused, read only; cold-rust does not use it). The helper `ccache-storage-slicecache` is in the same folder as `SLICECACHE_BIN`.

Plan 15-10 must check `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock` before its pair. When it fails, the programs are old and must be built again with the command above.

## Safety

- The cargo call had `RUSTC_WRAPPER=` (empty), 4 jobs and `nice -n 15`, and an explicit `CARGO_TARGET_DIR` under R. It ran one time.
- Nothing was installed. The owner's install (`~/.local/share/slicecache`, `~/Library/Caches/slicecache`, `~/.config/slicecache`) and port 4226 were not used. The programs ran only with `--version` (no server started).
- Profile-15 was only read (`bin.env` check and `SCCACHE_REF_BIN --version`). No file in it changed.
- `--locked` build from the repo lock file; no new package.

## Deviations from Plan

None - plan executed exactly as written.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: $HOME/slicecache-measure/profile-15b/target/release/{slicecache,sccache,slicecache-measure,ccache-storage-slicecache}
- FOUND: $HOME/slicecache-measure/profile-15b/bin.env (mode 600, BIN_COMMIT 67d63c8, not 89b2258)
- FOUND: BIN_COMMIT 67d63c8 is an ancestor of HEAD
- FOUND: profile-15/bin.env unchanged
