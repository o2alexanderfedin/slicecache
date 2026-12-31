---
phase: 15-rust-and-cold-build
plan: 12
subsystem: measurement-programs
tags: [rust-02, release-build, bin-env, gap-closure]
status: complete
requires:
  - "slicecache commit 42ad467 (plan 15-11): submodule pointer to fork commit 0fcace09 (fd passing of the jobserver of cargo)"
provides:
  - "release programs of slicecache commit a80da4b in $HOME/slicecache-measure/profile-15c/target/release (sccache has the fd passing)"
  - "$HOME/slicecache-measure/profile-15c/bin.env (mode 600) with BIN_COMMIT=a80da4b1831ce2bb6edd04ad91f59db337ca5c2f"
affects: [15-14]
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - .planning/phases/15-rust-and-cold-build/15-12-SUMMARY.md
  modified: []
decisions:
  - "15-12: the programs for the new SliceFS pairs (15-14) are in profile-15c with BIN_COMMIT a80da4b; profile-15 (BIN_COMMIT 89b2258) and profile-15b (BIN_COMMIT 67d63c8) stay for their rows"
requirements-completed: []  # RUST-02 stays open; plan 15-14 measures it
metrics:
  duration: "about 10 minutes (09:30 to 09:40 local time); the build took 7 min 53 s"
  completed: 2026-12-31
actuals:
  tokens: 2600
  tasks: 2
  commits: 0
plan_head_before: a80da4b1831ce2bb6edd04ad91f59db337ca5c2f
plan_head_after: a80da4b1831ce2bb6edd04ad91f59db337ca5c2f
---

# Phase 15 Plan 12: release rebuild into profile-15c Summary

**The release programs of slicecache commit `a80da4b` (it contains the 15-11 pointer commit `42ad467` to fork commit `0fcace09`) are in `$HOME/slicecache-measure/profile-15c/target/release`. The `sccache` program has the fd-passing text. The new `bin.env` names them with `BIN_COMMIT=a80da4b1831ce2bb6edd04ad91f59db337ca5c2f`. Profile-15 and profile-15b are not changed.**

## Commits

This plan changes no file in the repo. It makes only the metadata commit of this SUMMARY (with STATE.md and ROADMAP.md, as plan 15-08 did). The measured `commits` is 0: `plan_head_before` and `plan_head_after` are both `a80da4b`.

## Source checks (before the build)

| Check | Result |
|-------|--------|
| `git submodule status third_party/sccache` | ` 0fcace0914a3caf14c4f49918c03f1ba9649ef47 third_party/sccache (attempt/remap-folders-94-g0fcace09)`, starts with a space |
| Submodule HEAD is an ancestor of `origin/slicecache-linked` (after fetch) | yes |
| Submodule HEAD contains the 15-11 fork commit `0fcace09` | yes (it is `0fcace09`) |
| Worktree HEAD contains the 15-11 parent commit `42ad467` | yes |
| `git status --porcelain` | empty |
| `BIN_COMMIT=$(git rev-parse HEAD)` | `a80da4b1831ce2bb6edd04ad91f59db337ca5c2f` (the last 15-11 docs commit; it also holds the 15-13 commits) |
| The check text is in the fork source | `src/server.rs:1694`, `debug!("the compile uses the jobserver of the build")` (code, not a comment or a test) |

## Quiet-hours check

`bash -c '. scripts/measure/lib.sh; measure_overrun "$(date +%H:%M)" 30'` at 09:30 local time returned 0. `MEASURE_QUIET_HOURS` was not set. The build did not go through `measure_gate`, as the plan says.

## Build (not timed, one time)

| Build | Start (local) | Load at start (1 / 5 / 15 min) | Time | Command | Result |
|-------|---------------|--------------------------------|------|---------|--------|
| Release slicecache 0.7.0 | 09:30:25 | 72.68 / 77.79 / 66.98 | 475 s (cargo: `Finished release profile [optimized] target(s) in 7m 53s`) | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR="$R/target" nice -n 15 cargo build --release --locked -p slicecache -p slicecache-measure` (rustc 1.101.0, the repo toolchain file), from the worktree root | exit 0 |

- `R=$HOME/slicecache-measure/profile-15c`. It did not exist before. It was made with mode 700. `path_within` of lib.sh confirms that R is not in the worktree or in the main checkout.
- The load at the end (09:38:20) was 75.70 / 75.63 / 71.33.
- The build log and its marks are in R: `build.start` (start time, load, epoch), `build.end` (end time, load, epoch), `build.rc` (exit code 0), `build.log` (cargo output). Plan 15-14 does not read them.
- Cargo printed the same 11 warnings for the `sccache` lib as in 15-08 (unused imports and variables, deprecated `filetime` calls, fields that are never read). They are not in the scope of this plan.

## Checks

| Check | Result |
|-------|--------|
| `$R/target/release/slicecache --version` | `slicecache 0.7.0` |
| `$R/target/release/sccache --version` | `sccache 0.21.0` (our fork) |
| `$R/target/release/slicecache-measure --version` | `slicecache-measure 0.2.0` |
| `$R/target/release/ccache-storage-slicecache` | executable; with no ccache it prints "ccache starts this program; CRSH_IPC_ENDPOINT is not set" |
| `grep -c -a 'the compile uses the jobserver of the build' $R/target/release/sccache` | 4 (at least 1: the fd passing is in the program) |
| Task 1 verify, run two times (the second run is the tracer gate) | pass, pass |
| `$HOME/slicecache-measure/profile-15/bin.env` | still has `BIN_COMMIT=89b225835b14adfbc77e5765c4414f10955aa276`; folder time unchanged (Dec 30 22:39) |
| `$HOME/slicecache-measure/profile-15b/bin.env` | still has `BIN_COMMIT=67d63c8893dfc45cf1d9a63343b19d2817bd247a`; folder time unchanged (Dec 31 06:44) |
| `bin.env` mode | 600 |
| Task 2 verify (in bash: `bin.env` loads, the three `*_BIN` programs run, `"$SCCACHE_REF_BIN" --version` prints exactly `sccache 0.21.0`, BIN_COMMIT has 40 hex digits and is not 67d63c8, `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock`) | pass |

## bin.env

`$R/bin.env` has these five lines (in the file, `$HOME` is the full path):

```
SCCACHE_BIN=$HOME/slicecache-measure/profile-15c/target/release/sccache
SLICECACHE_BIN=$HOME/slicecache-measure/profile-15c/target/release/slicecache
MEASURE_BIN=$HOME/slicecache-measure/profile-15c/target/release/slicecache-measure
BIN_COMMIT=a80da4b1831ce2bb6edd04ad91f59db337ca5c2f
SCCACHE_REF_BIN=$HOME/slicecache-measure/profile-15/stock/sccache-0.21.0/target/release/sccache
```

`SCCACHE_REF_BIN` is the stock sccache 0.21.0 of profile-15 (reused, read only; cold-rust does not use it). The helper `ccache-storage-slicecache` is in the same folder as `SLICECACHE_BIN`.

Plan 15-14 must check `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock` before its pairs. When it fails, the programs are old and must be built again with the command above.

## Safety

- The cargo call had `RUSTC_WRAPPER=` (empty), 4 jobs and `nice -n 15`, and an explicit `CARGO_TARGET_DIR` under R. It ran one time.
- Nothing was installed. The owner's install (`~/.local/share/slicecache`, `~/Library/Caches/slicecache`, `~/.config/slicecache`) and port 4226 were not used. The programs ran only with `--version` (no server started).
- Profile-15 was only read (`bin.env` check and `SCCACHE_REF_BIN --version`). Profile-15b was only read (`bin.env` check). No file in them changed.
- `--locked` build from the repo lock file; no new package.

## Deviations from Plan

None - plan executed exactly as written. The metadata commit holds this SUMMARY with STATE.md and ROADMAP.md, as the 15-08 metadata commit did. REQUIREMENTS.md is not changed: RUST-02 stays open.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: $HOME/slicecache-measure/profile-15c/target/release/{slicecache,sccache,slicecache-measure,ccache-storage-slicecache}
- FOUND: $HOME/slicecache-measure/profile-15c/bin.env (mode 600, BIN_COMMIT a80da4b, not 67d63c8 or 89b2258)
- FOUND: BIN_COMMIT a80da4b is HEAD at build time and an ancestor of HEAD
- FOUND: profile-15/bin.env and profile-15b/bin.env unchanged
