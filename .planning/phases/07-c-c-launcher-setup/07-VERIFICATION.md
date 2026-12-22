---
phase: 07-c-c-launcher-setup
verified: 2026-12-22T06:11:54Z
status: passed
score: 14/14 must-haves verified
covered_files:
  - ".planning/phases/07-c-c-launcher-setup/07-01-PLAN.md"
  - ".planning/phases/07-c-c-launcher-setup/07-01-SUMMARY.md"
  - ".planning/phases/07-c-c-launcher-setup/07-02-PLAN.md"
  - ".planning/phases/07-c-c-launcher-setup/07-02-SUMMARY.md"
  - "crates/slicecache/src/config.rs"
  - "crates/slicecache/src/lib.rs"
  - "crates/slicecache/src/setup.rs"
  - "crates/slicecache/src/setup/conflicts.rs"
  - "crates/slicecache/src/setup/launcher.rs"
  - "crates/slicecache/tests/setup.rs"
  - "install.sh"
covered_digest: "v4:sha256:7393a789c0df9a4604367d87ec5a0b2b1516131aff81340d796187a63775a066"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: passed
  previous_score: 14/14
  gaps_closed: []
  gaps_remaining: []
  regressions: []
---

# Phase 7: C/C++ Launcher Setup Verification Report

**Phase Goal:** A user switches the C/C++ launcher on and off with one command, and setup tells the user about conflicts before a build uses the wrong tool.
**Verified:** 2026-12-22T06:11:54Z
**Status:** passed
**Re-verification:** Yes. The earlier report (passed, 14/14, tree 1bfb34e) was stale after the review fixes in `06-07-REVIEW.md` (REVIEW-FIX). This report is for the tree at 200e4e2.
**Tree:** branch `feature/v1.1-phases-6-7` at 200e4e2. All evidence below comes from runs on this tree in this session.

## Goal Achievement

### Observable Truths

The ROADMAP success criteria (SC) come first. Then the PLAN truths and the owner decisions in 07-CONTEXT.md that the SCs do not cover. The PLAN truths that name `.zshrc` or `[ -f F ] && . F` are given here in the amended form. The amendment of 2026-12-22 in `07-CONTEXT.md` replaces that PLAN text. The SCs do not name a profile file, so this is not a gap.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: `setup` writes an env file that sets both CMake launcher variables to the linked `sccache` and prints the one line to source it. After the line is sourced, a new CMake configure and build use slicecache, and a rebuild after a wipe gets hits | VERIFIED | `launcher::env_text` writes the marker and two `export` lines with the single-quoted `bin/sccache` path. `run()` prints `  C/C++:    if [ -f '<env>' ]; then . '<env>'; fi`. `cmake_uses_the_launcher_and_a_rebuild_gets_hits` passed (11/11 in `--test setup`, with `SLICECACHE_TEST_REQUIRE_TOOLS=ninja`) |
| 2 | SC2: `setup --off` removes what setup wrote for C/C++, `sccache` stays on disk, and a build tree that cached the launcher path still builds | VERIFIED | In `--off`, `check_ours` runs first. Then env.sh is deleted and the marked profile lines are removed, before the cargo write and the cargo `bail!`. Nothing under `bin/` is deleted. `c_and_cxx_get_the_launcher_and_off_removes_it` and the CMake test passed. Spot-check in this session (sandbox HOME, port 4399): a foreign `# slicecache` line in the cargo config makes `--off` exit 2 with the bail text, but env.sh is gone, `.zshenv` is empty, and `bin/` still has `sccache` and `slicecache`. Smoke v2: after `--off`, the old tree of b builds a changed source |
| 3 | SC3: when `CC`, `CXX`, a `CCACHE_*` variable or another launcher conflicts, setup prints a warning that names it and says that an existing build tree needs a new configure | VERIFIED | `conflicts::conflicts()` has 4 rules. `run()` prints `warning: {c}` for each, then `warning: RECONFIGURE`. IN-07 removed the empty `CCACHE_OURS` filter: every `CCACHE_*` variable is now reported, the same behavior as before, because the list was empty. 7 conflicts unit tests passed. `conflicts_are_warnings_that_ask_for_a_new_configure` passed |
| 4 | Owner: env file is `~/.local/share/slicecache/env.sh` (from the HOME rule), POSIX sh | VERIFIED | `config::env_file()` is not changed. The tests read it at `home/.local/share/slicecache/env.sh`. The smoke run shows the same path |
| 5 | Owner, as amended 2026-12-22: setup edits the shell profile by default with one marked, guarded line, idempotent. zsh: `~/.zshenv`, and also `$ZDOTDIR/.zshenv` when ZDOTDIR is absolute and is not HOME. A line from an older setup in `.zshrc` is removed. bash: `.bashrc` and the first of `.bash_profile`/`.bash_login` that exists, else `.profile`. sh/dash/ksh: `.profile` | VERIFIED | `launcher::profile_files`, `old_profile_files` and `zsh_files`. The unit tests `each_shell_has_its_profile_files` and `zsh_loses_the_line_of_an_older_setup_in_zshrc` passed. In the e2e test `setup_adds_one_line_to_the_shell_profile_and_off_removes_it`, `.zshenv` gets one line, a second run changes nothing, and the old `.zshrc` line goes. A real `zsh -c` in the sandbox HOME prints the installed `sccache`. I ran it with `--nocapture`: no "no zsh check" line, so zsh ran. `zsh_with_zdotdir_set_in_zshenv_gets_the_launcher_in_each_shell` passed: `zsh -c`, `zsh -i -c` and a child with ZDOTDIR from its parent all get the launcher |
| 6 | `--off` removes only the marked line(s), from every candidate profile | VERIFIED | `all_profile_files` covers `.zshenv` and `.zshrc` (in HOME and in ZDOTDIR), `.bashrc`, `.bash_profile`, `.bash_login` and `.profile`. The unit test `off_looks_at_the_files_of_all_shells` passed. In the e2e test the user line `alias ll='ls -l'` stays byte for byte, and no candidate file names slicecache after `--off`. In `a_profile_that_is_not_utf8_gets_and_loses_the_line`, a Latin-1 profile comes back byte for byte (WR-08) |
| 7 | The line is guarded, names the installed path, and exits 0 when env.sh is missing (IN-02). After `--off`, a profile that keeps the line still starts with no error | VERIFIED | `source_line` gives `if [ -f '<env>' ]; then . '<env>'; fi`. Unit tests `the_source_line_is_guarded` and `the_source_line_of_a_missing_file_exits_0` (`set -e` plus eval) passed. `with_profile_line` replaces the old `[ -f ] &&` marked line (unit test `a_profile_gets_one_marked_line`) |
| 8 | Setup and `--off` refuse, before any change, an env.sh whose line 1 is not the marker | VERIFIED | `a_refusal_changes_nothing` passed: env.sh is unchanged, there is no cargo config, no `bin/sccache`, and no `.zshenv` with SHELL=zsh. In `run()`, `env_text` and `check_ours` come before `install()` |
| 9 | With SHELL unset or another shell, no profile is edited and the user is told to add the line | VERIFIED | `profile_files` gives an empty list for fish, tcsh and unset SHELL (unit test). `run()` then prints "Run this line now, and add it to your shell profile" |
| 10 | Equal launcher, a plain `CC=clang`, and no `CCACHE_*` give no warning (injected lookup) | VERIFIED | `another_launcher_is_a_conflict_and_ours_is_not`, `a_compiler_cache_in_cc_or_cxx_is_a_conflict` and `the_variables_of_ccache_are_one_conflict` passed with the `Fake` lookup |
| 11 | Help texts, module doc and install.sh header name C/C++ | VERIFIED | `--off` help: "Switch the cache off for cargo and C/C++". The module doc of setup.rs names C/C++ and CMake. These are not changed since the earlier report, and install.sh is not changed |
| 12 | Owner (Phase 6 decision): the root override is `SLICECACHE_PROJECT_ROOT` | VERIFIED | `cargo test -p slicecache --test cpp a_tree_without_git_uses_the_override`: 1 passed in this session |
| 13 | A project like clang2rust: the env launcher wins over its `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` default | VERIFIED | Smoke `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/vscripts/c2r-smoke-v2.sh` (sandbox /tmp HOME, port 4398, real cmake and ccache) in this session. Control with no line: `Compiler cache: .../ccache`. The same folder configured again with the `if … fi` line has the installed `bin/sccache` in CMakeCache.txt. Folders a and b: no `Compiler cache:` message, and both launchers are the installed `bin/sccache` |
| 14 | A project like clang2rust: a second worktree (`.git` file, CMakeLists in `cpp/`) gets hits, and the object holds no path of the first folder | VERIFIED | Same smoke run. Stats: a configure 2 misses, a build 5 misses, b configure 7 misses, b build **3 hits, 7 misses** (+3 hits, +0 misses). `strings -a` of b's `a.cpp.o` finds no path of a. SMOKE-OK |

**Score:** 14/14 truths verified (0 present, behavior-unverified)

### Advisory (New Scope, Unevidenced)

None.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/src/setup/launcher.rs` | env text, quoting, source line, profile files | VERIFIED | 11 unit tests. `run()` calls it |
| `crates/slicecache/src/setup/conflicts.rs` | conflict rules, `Programs` trait, `PathPrograms` | VERIFIED | 7 unit tests. `run()` calls it |
| `crates/slicecache/src/setup.rs` | on and off wiring, profile read/write as bytes | VERIFIED | The refusals come before `install()`. `read_profile` and `write_profiles` give warnings and do not stop setup (WR-09). The `--join` prompt comes first (WR-10). `write` keeps hard links (IN-01) |
| `crates/slicecache/src/config.rs` | `home()`, `env_file()`, `variables()` | VERIFIED | `run()` uses them |
| `crates/slicecache/tests/setup.rs` | e2e on/off, profiles, refusal, CMake, conflicts | VERIFIED | 11 tests, all passed |

`gsd-tools verify.artifacts`: 07-01 3/3, 07-02 3/3 (exit 0).

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| setup.rs | setup/launcher.rs | check_ours / env_text / source_line / profile_files / old_profile_files / with_profile_line / all_profile_files | WIRED |
| setup.rs | setup/conflicts.rs | `conflicts(&vars, &PathPrograms, wrapper)`, each printed as `warning:`, then RECONFIGURE | WIRED |
| setup.rs | config.rs | env_file(), home(), variables(), programs_folder() | WIRED |
| tests/setup.rs | setup.rs | the source line is parsed from stdout and run with `sh -c` or `zsh` before the check | WIRED |

`gsd-tools verify.key-links`: 07-01 3/3, 07-02 3/3.

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| env.sh launcher value | `wrapper` | `config::programs_folder()/sccache` (HOME rule) | yes: the e2e test and the smoke run read the same path back from CMakeCache.txt | FLOWING |
| profile line | `source_line(env_file)` | `config::env_file()` | yes: a real `zsh -c` in the sandbox prints the installed sccache | FLOWING |
| conflict warnings | `vars`, PATH lookup | `config::variables()`, `PathPrograms::new(PATH)` | yes: e2e test with a real symlink folder | FLOWING |

### Behavioral Spot-Checks

All commands ran with `RUSTC_WRAPPER=` and `CARGO_TARGET_DIR=/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/target-verify-07`.

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Phase 7 unit tests | `cargo test -p slicecache --locked --lib -- setup::` | 21 passed | PASS |
| Setup e2e incl. real CMake and zsh | `SLICECACHE_TEST_REQUIRE_TOOLS=ninja cargo test -p slicecache --locked --test setup` | 11 passed (32 s). With `--nocapture`, both zsh tests have no "no zsh check" line | PASS |
| Root override | `cargo test -p slicecache --locked --test cpp a_tree_without_git_uses_the_override` | 1 passed | PASS |
| fmt / clippy / architecture | `cargo fmt --all -- --check`; `cargo clippy -p slicecache --all-targets --locked --no-deps -- -D warnings`; `scripts/check-architecture.sh` | clean / clean / "architecture rules hold" | PASS |
| `--off` before the cargo bail | sandbox HOME, SHELL=zsh, port 4399: setup, add a foreign `# slicecache` line to the cargo config, `setup --off` | exit 2 with the bail text. env.sh is gone, `.zshenv` is empty, and `bin/` has sccache and slicecache | PASS |
| clang2rust-like project | `sh .../vscripts/c2r-smoke-v2.sh <target>/debug/slicecache` | SMOKE-OK (see truths 13 and 14) | PASS |

The workspace gate run (353 passed, 0 failed, 1 ignored, log `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/fix67/test2.log`) is from the orchestrator. I did not run it again.

CI at 200e4e2 (PR #55), seen at 06:11Z: the ubuntu `rust` job passed. The `macos` job and the two apple-darwin build jobs were still running. Run 50974256667 (success) is for f8014de, which is before the zsh commits 002a125 and 39c7f63. So it does not cover the final zsh code. The CI result of phase 7 is not needed for this verdict: the phase 7 tests ran locally on macOS on this tree. Linux GCC is a phase 6 item.

### Probe Execution

No probes are declared for this phase, and `scripts/*/tests/probe-*.sh` does not exist. Step 7c does not apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CSET-01 | 07-01, 07-02 | setup writes the env file with both launcher variables to the linked sccache, and prints the source line | SATISFIED | Truths 1, 4, 5, 7 |
| CSET-02 | 07-01, 07-02 | `--off` removes what setup wrote for C/C++, keeps sccache, and an old tree still builds | SATISFIED | Truths 2, 6, 8 |
| CSET-03 | 07-02 | warnings for CC, CXX, CCACHE_* or another launcher, and the reconfigure note | SATISFIED | Truths 3, 10 |

There are no orphaned requirements. REQUIREMENTS.md maps only CSET-01..03 to Phase 7.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (phase 7 files) | - | no TBD/FIXME/XXX/TODO/HACK, no `todo!`/`unimplemented!` | - | none |

### Info (not gaps)

- **Doc lag after 39c7f63.** The `07-CONTEXT.md` amendment and the REVIEW-FIX note in `06-07-REVIEW.md` say that zsh gets the line in `$ZDOTDIR/.zshenv`, or in `~/.zshenv` when ZDOTDIR is not set. The code (39c7f63) always writes `~/.zshenv`, and also writes `$ZDOTDIR/.zshenv` when ZDOTDIR is absolute and is not HOME. The test `zsh_with_zdotdir_set_in_zshenv_gets_the_launcher_in_each_shell` checks the code behavior. Truth 5 states that behavior. A one-line correction of the amendment is enough.
- The 07-01/07-02 PLAN truths still name `.zshrc`, `$ZDOTDIR/.zshrc` and `[ -f F ] && . F`. The PLAN and SUMMARY files are history, and the CONTEXT amendment replaces that text.
- IN-01: a profile with more than one hard link is written in place, with no backup. A crash during that write can leave part of the text. The review accepts and documents this.
- The on output says "A build folder that exists keeps its old launcher". A project that sets the launcher with a normal `set()`, as clang2rust does, takes the env launcher at its next configure (truth 13, control folder). The text is conservative and does no harm.
- Setup sees only the launcher variables in the environment. It cannot see a launcher that a project's CMakeLists.txt sets with no condition. Phase 10 documents this limit.
- I did not do a real clang2rust build. The smoke project copies its launcher logic, layout and worktree `.git` file. Real numbers come from Phase 8.

### Human Verification Required

None. Each SC was run with real CMake, real zsh and the linked sccache in a sandboxed HOME on this tree.

### Gaps Summary

None. The review fixes keep all three roadmap success criteria and the owner decisions. The zsh line moved to `.zshenv` (and to `$ZDOTDIR/.zshenv`). The source line is `if … fi`. `.bash_login` is handled, profiles that are not UTF-8 or cannot be written are handled, and the `--join` prompt now comes first. The tests and the smoke run cover all of these changes. The only open item is that the CONTEXT and REVIEW-FIX text lags behind the code, which does not affect the goal.

---

_Verified: 2026-12-22T06:11:54Z_
_Verifier: Claude (gsd-verifier)_
