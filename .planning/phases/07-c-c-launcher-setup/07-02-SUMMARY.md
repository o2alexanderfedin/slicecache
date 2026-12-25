---
phase: 07-c-c-launcher-setup
plan: 02
subsystem: setup
status: complete
tags: [setup, shell-profile, conflicts, warnings]
requires: [07-01]
provides:
  - "setup::launcher: profile_files, all_profile_files, with_profile_line"
  - "setup::conflicts: Programs, PathPrograms, Conflict, conflicts(), COMPILER_CACHES, CCACHE_OURS, RECONFIGURE"
  - "config::home(), config::variables()"
  - "tests/setup.rs: Machine::setup_with"
affects: [09-ccache-storage-helper, 10-faults-and-documentation]
tech-stack:
  added: []
  patterns: ["program lookup injected through a trait (Programs), with a fake in the unit tests", "environment read only in config.rs, passed as a BTreeMap snapshot"]
key-files:
  created:
    - crates/slicecache/src/setup/conflicts.rs
  modified:
    - crates/slicecache/src/setup/launcher.rs
    - crates/slicecache/src/setup.rs
    - crates/slicecache/src/config.rs
    - crates/slicecache/src/lib.rs
    - install.sh
    - crates/slicecache/tests/setup.rs
decisions:
  - "The profile line is `<source line> # slicecache setup`, so the old without_our_lines removes it"
  - "The singular or plural CCACHE text is chosen by the number of names, not by a comma in the joined text"
  - "--off reads all candidate profiles before the env.sh delete, then writes them; a profile that is empty after the edit stays"
metrics:
  duration: "about 30 min"
  completed: 2026-12-22
actuals:
  tokens: 9200
  tasks: 3
  commits: 5
plan_head_before: 02a6fcf6e78120992bd64395cd16b8ebf93387f9
plan_head_after: a13d7eeb32409e7a29a2925ab4887cf562509770
requirements-completed: [CSET-01, CSET-02, CSET-03]
---

# Phase 7 Plan 02: Shell profile line and conflict warnings Summary

Setup appends one marked, guarded source line to the profile files of the shell in `SHELL` (zsh, bash, sh, dash, ksh), `--off` removes the marked lines from every candidate profile, and setup prints one `warning:` line for each conflict (another launcher, a compiler cache in `CC`/`CXX` or on `PATH`, set `CCACHE_*` variables), then the reconfigure line.

## Tasks

| Task | Name | Commits | Files |
| ---- | ---- | ------- | ----- |
| 1 (tdd) | Shell profile line: added by setup, removed by --off | 3285be5 (RED), e3eee3a (GREEN) | setup/launcher.rs, setup.rs, config.rs, tests/setup.rs |
| 2 (tdd) | Conflict rules with an injected program lookup, printed by setup | 6e70216 (RED), 1f68642 (GREEN) | setup/conflicts.rs, setup.rs |
| 3 | Test the warnings end to end, update help texts | a13d7ee | setup.rs, lib.rs, install.sh, tests/setup.rs |

## TDD Gate Compliance

- **Task 1 RED (3285be5):** stubs `profile_files`/`all_profile_files` returned an empty list and `with_profile_line` returned the text unchanged. `cargo test -p slicecache --lib launcher` exited 101: the 3 new tests failed on their first `assert_eq!` (for example `left: [] right: ["/h/.zshrc"]`), the 6 old tests passed. The integration test `setup_adds_one_line_to_the_shell_profile_and_off_removes_it` failed on the `.zshrc` content assertion. Semantic assessment: valid RED, each target test ran and failed on the planned behavior, no build or fixture failure.
- **Task 1 GREEN (e3eee3a):** 9 launcher unit tests and 6 setup tests passed.
- **Task 2 RED (6e70216):** stubs returned no conflicts, an empty Display, and an empty PATH walk. `cargo test -p slicecache --lib conflicts` exited 101 with all 7 new tests failing on their assertions. Valid RED.
- **Task 2 GREEN (1f68642):** 7 conflicts tests passed; clippy clean.
- REFACTOR: none needed. The plural rule was changed to count names before the GREEN commit.
- The `gsd_run check tdd-red-evidence` classifier was not run. The RED evidence is the cargo output quoted above.

## What was built

- `config::home()` (used by `programs_folder()` and `env_file()`) and `config::variables()` (UTF-8 snapshot of the environment, with a doc comment on what setup can see).
- `launcher::profile_files`, `all_profile_files` (no duplicates; `ZDOTDIR` only when absolute and another folder), `with_profile_line` (idempotent; replaces an old marked line).
- `setup::run()`: on path reads all profiles before `install()` and writes the changed ones after env.sh. Line 2 of the C/C++ output names the profile files when there are some. `--off` reads all candidate profiles after `check_ours`, then deletes env.sh and writes the profiles, all before the cargo write and the cargo `bail!`, and prints `Setup removed its line from ...`.
- `setup/conflicts.rs`: `Programs` trait, `PathPrograms` (absolute folders only, execute bit, `canonicalize` with fallback), `Conflict` with the CONTEXT texts and `escape_debug()` of values, paths and names, `conflicts()` in the planned rule order. No `std::env` call.
- Help: `--off` help, `Setup` subcommand doc, setup.rs module doc, install.sh header line 2.
- Tests: `setup_adds_one_line_to_the_shell_profile_and_off_removes_it`, `conflicts_are_warnings_that_ask_for_a_new_configure`, extended `a_refusal_changes_nothing` (a refusal with `SHELL=/bin/zsh` creates no `.zshrc`).

## Verification

- `cargo fmt --all -- --check`: clean
- `cargo clippy --workspace --all-targets --locked --no-deps -- -D warnings`: clean; also clean without `--locked --no-deps`
- `scripts/check-architecture.sh`: rules hold
- `cargo test -p slicecache --lib`: 22 passed
- `cargo test -p slicecache --test setup`: 7 passed
- `cargo test --workspace`: 301 passed, 0 failed, 1 ignored (38 result lines)
- `git diff --name-only -- '*Cargo.toml' Cargo.lock crates/slicecache/tests/common crates/slicecache/src/sccache_main.rs .github`: empty
- setup.rs, launcher.rs and conflicts.rs have no `std::env` call; config.rs keeps the reads. `install()` still uses `std::env::current_exe`, which was there before.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Plural rule of the CCACHE warning**
- **Found during:** Task 2
- **Issue:** The first version picked "variable"/"variables" from a comma in the joined names. A name with a comma would give the wrong grammar.
- **Fix:** The rule counts the names.
- **Files modified:** crates/slicecache/src/setup/conflicts.rs
- **Commit:** 1f68642

Otherwise the plan was executed as written.

## Known Stubs

None. The RED stubs were replaced in the GREEN commits.

## Self-Check: PASSED

- FOUND: crates/slicecache/src/setup/conflicts.rs
- FOUND: 3285be5, e3eee3a, 6e70216, 1f68642, a13d7ee (ancestors of HEAD)
