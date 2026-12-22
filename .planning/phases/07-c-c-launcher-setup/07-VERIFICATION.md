---
phase: 07-c-c-launcher-setup
verified: 2026-12-22T03:48:47Z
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
covered_digest: "v4:sha256:1c38aee659abcba6506c27687ec88cfcfcdea67a700ec98be7b48f30c290ee62"
behavior_unverified: 0
overrides_applied: 0
---

# Phase 7: C/C++ Launcher Setup Verification Report

**Phase Goal:** A user switches the C/C++ launcher on and off with one command, and setup tells the user about conflicts before a build uses the wrong tool.
**Verified:** 2026-12-22T03:48:47Z
**Status:** passed
**Re-verification:** No (initial verification)
**Tree:** branch `feature/v1.1-phases-6-7` at 1bfb34e (phases 6 and 7 merged; diff base 58ffb45)

## Goal Achievement

### Observable Truths

ROADMAP success criteria (SC) first. Then the PLAN truths and the owner decisions in 07-CONTEXT.md that the SCs do not already cover.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: `setup` writes an env file that sets both CMake launcher variables to the linked `sccache` and prints the one line to source it. After the line is sourced, a new CMake configure and build use slicecache, and a rebuild after a wipe gets hits | VERIFIED | `launcher::env_text` writes the marker, then two `export` lines with the single-quoted `bin/sccache` path. `setup::run` prints `  C/C++:    [ -f '<env>' ] && . '<env>'`. The test `cmake_uses_the_launcher_and_a_rebuild_gets_hits` passed in my run: CMakeCache.txt has both `CMAKE_*_COMPILER_LAUNCHER:STRING=<bin/sccache>`. After the server stops, the folder is wiped and CMake configures again, the build gets 2 or more new hits and 0 new misses. The `--show-stats` output names the slicecache store |
| 2 | SC2: `setup --off` removes what setup wrote for C/C++, `sccache` stays on disk, and a build tree that cached the launcher path still builds | VERIFIED | In `--off`, `check_ours` runs first. Then env.sh is deleted and the marked profile lines are removed, all before the cargo write and the cargo `bail!`. Nothing under `bin/` is deleted. Tests `c_and_cxx_get_the_launcher_and_off_removes_it` and `cmake_uses_the_launcher_...` passed: env.sh is gone, `bin/sccache` and `bin/slicecache` exist, and after `--off` the old tree builds a changed source. My spot-check: with a foreign `slicecache` line in the cargo config, `--off` exits 2, but env.sh and the `.zshrc` line are already removed |
| 3 | SC3: when `CC`, `CXX`, a `CCACHE_*` variable or another launcher conflicts, setup prints a warning that names it and says that an existing build tree needs a new configure | VERIFIED | `conflicts::conflicts()` has 4 rules: Launcher, CompilerCache, OnPath (one per folder), Ccache. `run()` prints `warning: {c}` for each, then `RECONFIGURE`. 7 unit tests passed, and the e2e test `conflicts_are_warnings_that_ask_for_a_new_configure` passed (all 4 texts on stderr, and the reconfigure line is last). The reconfigure note is also printed on stdout on every `on` run |
| 4 | Owner: env file is `~/.local/share/slicecache/env.sh` (from the HOME rule), POSIX sh | VERIFIED | `config::env_file()` = `home()?.join(".local/share/slicecache/env.sh")`. The sandboxed tests read it at `home/.local/share/slicecache/env.sh` |
| 5 | Owner: setup edits the shell profile by default with one marked, guarded line, idempotent (zsh -> .zshrc/$ZDOTDIR, bash -> .bashrc and .bash_profile or .profile, sh -> .profile) | VERIFIED | `launcher::profile_files` and `with_profile_line`. Test `setup_adds_one_line_to_the_shell_profile_and_off_removes_it` passed: one line `<guarded line> # slicecache setup`, a second run changes nothing, and with bash the line goes to `.bashrc` and `.profile`, which sets the variable when sourced. Unit test `each_shell_has_its_profile_files` passed |
| 6 | Owner: `--off` removes only the marked line(s), from every candidate profile | VERIFIED | `all_profile_files` covers .zshrc, $ZDOTDIR/.zshrc, .bashrc, .bash_profile and .profile. `without_our_lines` removes only lines that end in `# slicecache setup`. In the e2e test, the user's `alias ll='ls -l'` line stays byte for byte, and no candidate file names slicecache after `--off` |
| 7 | Printed/profile line is guarded and names the installed path; after `--off` a profile that keeps it still starts with no error | VERIFIED | `source_line` gives `[ -f '<env>' ] && . '<env>'`. `env_file()` is derived from HOME, not from the program folder, so the temp folder of `install.sh` does not matter. The test runs the line after `--off`: no error, and the variables are empty |
| 8 | Setup and `--off` refuse, before any change, an env.sh whose line 1 is not the marker | VERIFIED | Test `a_refusal_changes_nothing` passed: env.sh is unchanged, no cargo config, no `bin/sccache`, and no `.zshrc` with SHELL=zsh |
| 9 | With SHELL unset or another shell, no profile is edited and the user is told to add the line | VERIFIED | `profile_files` returns an empty list for fish, tcsh and unset (unit test). Then `run()` prints "Run this line now, and add it to your shell profile" |
| 10 | Equal launcher, a plain `CC=clang`, and no `CCACHE_*` give no warning (injected lookup) | VERIFIED | Unit tests `another_launcher_is_a_conflict_and_ours_is_not`, `a_compiler_cache_in_cc_or_cxx_is_a_conflict` and `the_variables_of_ccache_are_one_conflict` passed with the `Fake` program lookup. conflicts.rs has no `std::env` call |
| 11 | Help texts, module doc and install.sh header name C/C++ | VERIFIED | `--off` help is "Switch the cache off for cargo and C/C++". The Setup subcommand names "CMake builds". The setup.rs module doc and the install.sh line 2 name C/C++ and CMake |
| 12 | Owner (Phase 6 decision, in STATE.md): the root override is `SLICECACHE_PROJECT_ROOT` | VERIFIED | `cpp_paths.rs:33 const PROJECT_ROOT = "SLICECACHE_PROJECT_ROOT"`. I ran `cargo test -p slicecache --test cpp a_tree_without_git_uses_the_override` myself: 1 passed |
| 13 | A project like clang2rust: the env launcher wins over its `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` default | VERIFIED | CMake 4.4 `Modules/CMakeCXXInformation.cmake:108` sets `CMAKE_CXX_COMPILER_LAUNCHER` from `$ENV{...}` during `project()`, so the check after `project()` sees it. Smoke run `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/vscripts/c2r-smoke.sh`, with clang2rust lines 13-17 copied and the real ccache in PATH. Control: a configure with no source line prints `Compiler cache: .../ccache`. The same folder configured again in a shell that sourced the line has `CMAKE_CXX_COMPILER_LAUNCHER:STRING=<installed bin/sccache>`. Folders a and b with the line: no `Compiler cache:` message, and both launchers are the installed `bin/sccache` |
| 14 | A project like clang2rust: a second worktree (`.git` file, CMakeLists in `cpp/`, build in `cpp/build`) gets hits, and the object holds no path of the first folder | VERIFIED | Smoke stats per step. a configure: 2 misses (try_compile). a build: +3 misses. b configure: +2 misses. b build step alone: **+3 hits, +0 misses** (all 3 project sources). `strings -a` of b's `a.cpp.o` (a hit, with `__FILE__`) finds no path of a. Then `--off` empties `.zshrc`, deletes env.sh, keeps `bin/sccache`, and the old tree of b builds a changed source |

**Score:** 14/14 truths verified (0 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/src/setup/launcher.rs` | env text, quoting, source line, profile files | VERIFIED | 295 lines with 9 unit tests. Used by `setup::run` |
| `crates/slicecache/src/setup/conflicts.rs` | conflict rules, `Programs` trait, `PathPrograms` | VERIFIED | 415 lines with 7 unit tests. Used by `setup::run` |
| `crates/slicecache/src/setup.rs` | on and off wiring | VERIFIED | Calls `launcher::*` and `conflicts::*`. Refusals come before `install()` |
| `crates/slicecache/src/config.rs` | `home()`, `env_file()`, `variables()` | VERIFIED | Used by `setup::run` and `programs_folder()` |
| `crates/slicecache/tests/setup.rs` | e2e on/off, profile, refusal, CMake, conflicts | VERIFIED | 7 tests, all passed |

`gsd-tools verify.artifacts`: 07-01 3/3, 07-02 3/3.

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| setup.rs | setup/launcher.rs | check_ours / env_text / source_line / profile_files / with_profile_line / all_profile_files | WIRED |
| setup.rs | setup/conflicts.rs | `conflicts(&vars, &PathPrograms, wrapper)`, each printed as `warning:`, then RECONFIGURE | WIRED |
| setup.rs | config.rs | env_file(), home(), variables() | WIRED |
| tests/setup.rs | setup.rs | the source line is parsed from stdout and run with `sh -c` before cmake | WIRED |

`gsd-tools verify.key-links`: 07-01 3/3, 07-02 3/3.

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| env.sh launcher value | `wrapper` | `config::programs_folder()/sccache` (HOME rule) | yes: the e2e test reads the same path back from CMakeCache.txt | FLOWING |
| conflict warnings | `vars`, PATH lookup | `config::variables()` (std::env snapshot), `PathPrograms::new(PATH)` | yes: e2e test with a real symlink masquerade folder | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Phase 7 unit tests | `cargo test -p slicecache --lib -- setup::` (separate target dir, RUSTC_WRAPPER=) | 18 passed | PASS |
| Setup e2e incl. real CMake | `cargo test -p slicecache --test setup` | 7 passed (99 s) | PASS |
| fmt / clippy / architecture | `cargo fmt --all -- --check`; `cargo clippy -p slicecache --all-targets --locked --no-deps -- -D warnings`; `scripts/check-architecture.sh` | clean / clean / "architecture rules hold" | PASS |
| `--off` before the cargo bail | sandbox HOME, setup, add a foreign `slicecache` line to cargo config, `setup --off` | exit 2 with the bail text; env.sh gone; .zshrc empty | PASS |
| clang2rust-like project | `sh /Users/alexanderfedin/.claude/jobs/107ba55a/tmp/vscripts/c2r-smoke.sh <target>/debug/slicecache` (sandbox /tmp HOME, real cmake 4.4 and ccache in PATH) | SMOKE-OK. The control takes ccache, then switches to sccache when configured again with the line. Folders a and b get the sccache launcher. The b build step: +3 hits, +0 misses. No path of a. After off, the old tree still builds | PASS |
| Root override | `cargo test -p slicecache --test cpp a_tree_without_git_uses_the_override` | 1 passed | PASS |

### Probe Execution

No probes are declared for this phase, and `scripts/*/tests/probe-*.sh` does not exist. Step 7c does not apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CSET-01 | 07-01, 07-02 | setup writes env file with both launcher variables to the linked sccache, prints the source line | SATISFIED | Truths 1, 4, 5, 7 |
| CSET-02 | 07-01, 07-02 | `--off` removes what setup wrote for C/C++, keeps sccache, old tree still builds | SATISFIED | Truths 2, 6, 8 |
| CSET-03 | 07-02 | warnings for CC, CXX, CCACHE_* or another launcher, plus the reconfigure note | SATISFIED | Truths 3, 10 |

No orphaned requirements. REQUIREMENTS.md maps only CSET-01..03 to Phase 7. They still show "Pending" there, and the orchestrator owns that file.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (phase 7 files) | - | no TBD/FIXME/XXX/TODO/HACK, no `todo!`/`unimplemented!` | - | none |

### Info (not gaps)

- The on output says "A build folder that exists keeps its old launcher". In clang2rust, `set(CMAKE_CXX_COMPILER_LAUNCHER ...)` is a normal variable and not a cache entry. So an existing clang2rust build folder takes the sccache launcher at its next configure in a shell that sourced env.sh. I ran this in the smoke control folder. The text is conservative and does no harm.
- The profile line goes into `.zshrc`, as the owner decided, and zsh reads `.zshrc` only in interactive shells. A clang2rust configure from a script, an IDE or a non-interactive agent shell gets no launcher variable. It then uses ccache again and prints no warning. The user must source env.sh there, or pass the two `-D` flags that setup prints. This is a candidate for the Phase 10 docs.
  - Resolved 2026-12-22: for zsh the line now goes into `$ZDOTDIR/.zshenv` (or `~/.zshenv`), which zsh reads also when it is not interactive. The test `setup_adds_one_line_to_the_shell_profile_and_off_removes_it` checks that `zsh -c` gets the launcher. Rows 5, 6 and 7 above describe the state before this change: see the amendment in `07-CONTEXT.md` (`.zshenv`, `.bash_login`, and the line `if [ -f F ]; then . F; fi`).
- Setup sees only the launcher variables in the environment. It cannot see a launcher that a project's CMakeLists.txt sets with no condition. clang2rust's default has a condition, so it gives way to the env launcher. Phase 10 documents this limit.
- An unrelated `cargo test` run wrote to the same job log. Its `tests/sccache.rs` run (Rust path, Phases 1-5 area) had 4 failures under parallel load. I ran those 4 tests again serially (`--test-threads=1`) on this tree: 4/4 passed. I did not run the default parallel run again, so the cause of those failures is not known.
- I did not do a real 48-minute clang2rust build (that tree is read-only). The smoke project copies its launcher logic, layout and worktree `.git` file. The real numbers come from Phase 8 or dogfooding.

### Human Verification Required

None needed for the phase goal. Each SC was run with a real CMake and the linked sccache in a sandboxed HOME.

### Gaps Summary

None. All three roadmap success criteria and the owner decisions are in the code, are wired, and were run: the env.sh path, the profile edit by default, the removal of only the marked line by `--off`, and `SLICECACHE_PROJECT_ROOT`. A clang2rust-like project gets the slicecache launcher in place of its ccache default and gets hits in a second worktree.

---

_Verified: 2026-12-22T03:48:47Z_
_Verifier: Claude (gsd-verifier)_
