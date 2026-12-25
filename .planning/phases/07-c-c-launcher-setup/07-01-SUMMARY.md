---
phase: 07-c-c-launcher-setup
plan: 01
subsystem: setup
status: complete
tags: [setup, cmake, launcher, sccache]
requires: []
provides:
  - "setup::launcher: MARKER, check_ours, quote, env_text, source_line"
  - "config::env_file()"
  - "tests/setup.rs helpers: ENV, source_line, Machine::sh, wait_until, store, stop_server, stats"
affects: [07-02, 09-ccache-storage-helper, 10-faults-and-documentation]
tech-stack:
  added: []
  patterns: ["pure text functions in a child module of setup, wired in setup::run()", "groups of lines in env.sh, each under a `# slicecache: ` header"]
key-files:
  created:
    - crates/slicecache/src/setup/launcher.rs
  modified:
    - crates/slicecache/src/setup.rs
    - crates/slicecache/src/config.rs
    - crates/slicecache/tests/setup.rs
decisions:
  - "env.sh is owned by setup as a whole file: line 1 is the marker; other `# slicecache: ` groups are kept in place"
  - "The UTF-8 check of the env path runs only on the on path, so --off still works with a home folder that is not UTF-8"
  - "The post-off check of the source line uses `;` before printf: the guarded line alone exits 1 when the file is absent, which a shell profile ignores"
metrics:
  duration: "about 25 min"
  completed: 2026-12-22
actuals:
  tokens: 5000
  tasks: 2
  commits: 2
plan_head_before: ce8b00a379110225d72460ef30864f702c7c4799
plan_head_after: b9cd9fbb7c4b499f887af55b1eb4ade5e941410c
requirements-completed: [CSET-01, CSET-02]
---

# Phase 7 Plan 01: env.sh with the CMake launcher Summary

`slicecache setup` writes `~/.local/share/slicecache/env.sh` (marker on line 1, two single-quoted exports of the installed `bin/sccache`) and prints the guarded line `[ -f '<env>' ] && . '<env>'`; `--off` deletes the file and keeps the programs. A real CMake configure and build uses the launcher, and a rebuild after a wipe gets only hits.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 (tracer) | env.sh end to end: pure launcher module, setup on and off, guarded source line | 07494dd | setup/launcher.rs, setup.rs, config.rs, tests/setup.rs |
| 2 | CMake end to end: launcher used, hits after a wipe, old tree builds after --off | b9cd9fb | tests/setup.rs |

Tracer gate: the Task 1 `<verify>` passed (6 launcher unit tests, 4 setup tests, clippy, architecture check) before Task 2 started.

## What was built

- `setup/launcher.rs`: `MARKER`, `check_ours`, `quote`, `env_text` (replaces the launcher group in place, keeps other `# slicecache: ` groups and their order, appends when absent), `source_line`. Paths with a newline or a carriage return are refused. Six unit tests, one of them runs the quoted export with `sh -c` for a path with a space, `'`, `$(x)`, a backtick and a backslash.
- `config::env_file()`: `$HOME/.local/share/slicecache/env.sh`, same `HOME` rule as `programs_folder()`.
- `setup::run()`: reads env.sh next to the cargo file. On `--off`: `check_ours` first, then delete (NotFound ignored), before the cargo write and the cargo `bail!`; four output lines as in CONTEXT. On path: `env_text` and `source_line` before `install()`; env.sh written after the cargo file, only when changed; three `C/C++` lines after `switch:`.
- Tests: `c_and_cxx_get_the_launcher_and_off_removes_it`, extended `a_refusal_changes_nothing` (foreign env.sh refused on both paths, nothing installed), `cmake_uses_the_launcher_and_a_rebuild_gets_hits` (skips with a note when cmake or make is absent and `CI` is not set).

## Verification

- `cargo test -p slicecache --lib launcher`: 6 passed
- `cargo test -p slicecache --test setup`: 4 passed after Task 1; the CMake test passed alone after Task 2 (about 24 s). All setup tests passed together in the full runs of plan 07-02 and of the workspace.
- `cargo clippy -p slicecache --all-targets --locked --no-deps -- -D warnings`: clean
- `scripts/check-architecture.sh`: rules hold
- `cargo fmt --all -- --check`: clean
- `git diff --name-only -- '*Cargo.toml' Cargo.lock crates/slicecache/tests/common crates/slicecache/src/sccache_main.rs .github`: empty

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] UTF-8 check of the env path moved to the on path**
- **Found during:** Task 1
- **Issue:** Converting the env path with `to_str()` before the `--off` branch would make `--off` fail for a home folder that is not UTF-8, which worked before.
- **Fix:** The conversion runs after the off branch, next to the conversion of the wrapper path.
- **Files modified:** crates/slicecache/src/setup.rs
- **Commit:** 07494dd

**2. [Plan detail] Post-off check of the source line**
- The plan says that `sh -c` of the old line "still exits 0". The guarded line alone exits 1 when the file is absent (`[ -f ]` fails, so `&&` stops). The test runs `<line>; printf ...`, which exits 0 and prints empty variables. A shell profile ignores the status of one line, so the behavior the plan wants holds.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: crates/slicecache/src/setup/launcher.rs
- FOUND: 07494dd, b9cd9fb (ancestors of HEAD)
