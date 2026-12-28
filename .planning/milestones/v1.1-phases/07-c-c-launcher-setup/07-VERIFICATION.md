---
phase: 07-c-c-launcher-setup
verified: 2026-12-25T15:41:19Z
verified_head: 97a8722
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
  - "crates/slicecache/src/setup/ccache.rs"
  - "crates/slicecache/src/setup/conflicts.rs"
  - "crates/slicecache/src/setup/launcher.rs"
  - "crates/slicecache/tests/setup.rs"
  - "docs/cpp.md"
  - "install.sh"
covered_digest: "v4:sha256:e50185543be9844bf76681a38fc5c1f837bec7de51e29b1f7a4b6d9956d1d3ae"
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
**Verified:** 2026-12-25T15:41:19Z (delta at 97a8722; full check 2026-12-25T15:27:19Z at df2aebd)
**Code HEAD:** 97a8722 for the delta below; df2aebd for the full check (worktree `final-reverify`)
**Status:** passed
**Re-verification:** Yes. The last report (passed, 14/14, edb1b19) went stale because covered files changed. It had no `gaps:`, so all 14 truths were checked again at this HEAD.

## Delta re-verification at 97a8722 (2026-12-25)

**Changes.** `git diff --stat 5e7097e 97a8722` (5e7097e committed the full-check reports at df2aebd): `crates/slicecache/tests/cpp.rs` +40, `docs/cpp.md` 2 lines, `docs/measurements/cmake-front.md` 2 lines. No source file, script or row file changed.

- `docs/cpp.md` (covered): two text changes, both outside the setup sections. The `SLICECACHE_EXTRA_ROOTS` list now says that the working folder is the root when it holds the source (this agrees with `root()` in `cpp_paths.rs`). The fault-test list names the two socket-folder tests of `cpp_faults.rs`. The sections "Switch it on", the launcher text and `SLICECACHE_PROJECT_ROOT` did not change.
- `tests/cpp.rs` (not a phase 7 file): one new phase 6 test.

**Effect.** No setup source or setup test changed, so all 14 truths stay VERIFIED on the evidence of the full check below.

## What changed since the last report (edb1b19..df2aebd)

- `crates/slicecache/src/config.rs`: new `own_real_folder()` (socket folder check for the sccache front and the ccache helper) and `SLICECACHE_EXTRA_ROOTS` in the test-only list `NOT_FOR_THE_SERVER`. No function that setup calls (`env_file()`, `home()`, `variables()`, `programs_folder()`, `config_and_store()`) changed.
- `crates/slicecache/tests/setup.rs`:
  - `cmake_uses_the_launcher_and_a_rebuild_gets_hits` (f641397): before the rebuild after the wipe, the test starts the server and waits until `stats` answers (`uptime_seconds`), so a slow store open cannot make a hit a miss (lines 594-602). The assertions on the hits did not change.
  - `a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects` (0b60f26): the control project is now built, and the test asserts that the fake ccache was called for the 3 `.cpp` compiles (lines 696-705). This closes the Info note of the last report (the control asserted only the guard condition).
- `docs/cpp.md`: the CPU figure in the first paragraph ("5 to 6 times less CPU", was 4.5), the new section "A dependency outside the project" (`SLICECACHE_EXTRA_ROOTS`), and that variable in the list of settings that the helper does not give to the server.
- `07-0x-SUMMARY.md`: frontmatter only (`requirements-completed`).
- No change to `setup.rs`, `setup/launcher.rs`, `setup/conflicts.rs`, `setup/ccache.rs`, `lib.rs` or `install.sh` (`git diff edb1b19 df2aebd` is empty for them).

## Evidence scope

I did not run cargo. All code at df2aebd is the same as at develop d857c5e (`git diff --stat d857c5e df2aebd -- . ':!.planning'` shows only measurement docs). CI run 51772751526 on d857c5e ended `success`: job `rust` (Linux, 160053796361) 512 passed, 0 failed; job `macos` (160053796171) 513 passed, 0 failed; no `FAILED` or `panicked` line in either log. Both Test steps set `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`, so the CMake tests panic instead of skipping when a tool is missing. Each test cited below is `ok` one time in each log. I looked up every test of `tests/setup.rs` by name: all 23 are `ok` one time on Linux and one time on macOS (among them `setup_adds_one_line_to_the_shell_profile_and_off_removes_it`, `zsh_with_zdotdir_set_in_zshenv_gets_the_launcher_in_each_shell`, `a_profile_that_is_not_utf8_gets_and_loses_the_line`, `a_profile_that_cannot_be_written_does_not_stop_setup_or_off`, `conflicts_are_warnings_that_ask_for_a_new_configure`, `another_remote_storage_of_ccache_is_a_warning`). The `setup::` unit tests (launcher, conflicts, ccache group): 39 lines, all `ok`, in each log.

`verify.artifacts`: 07-01 3/3, 07-02 3/3 (exit 0). `verify.key-links`: 07-01 3/3, 07-02 3/3 (exit 0). The PLANs have no `<human-check>` block and no `prohibitions:` block.

## Goal Achievement

### Observable Truths

ROADMAP SC1 to SC3 first, then the PLAN truths and the owner decisions of 07-CONTEXT.md. The PLAN truths that name `.zshrc` or `[ -f F ] && . F` are taken in the amended form (amendment of 2026-12-22 in 07-CONTEXT.md).

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: `setup` writes an env file that sets both CMake launcher variables to the linked `sccache` and prints the one line to source it; after the line is sourced, a new CMake configure and build use slicecache, and a rebuild after a wipe gets hits | ✓ VERIFIED | `setup.rs` unchanged (`launcher::env_text`, `C/C++:` source line). `cmake_uses_the_launcher_and_a_rebuild_gets_hits` ok on Linux and macOS: hits after the wipe (line 605). The new guarded test reads `CMAKE_CXX_COMPILER_LAUNCHER:STRING=<installed sccache>` from CMakeCache.txt (lines 710, 717). |
| 2 | SC2: `setup --off` removes what setup wrote for C/C++, `sccache` stays on disk, and a build tree that cached the launcher path still builds | ✓ VERIFIED | `--off` branch unchanged. `c_and_cxx_get_the_launcher_and_off_removes_it`, `setup_ccache_gives_remote_hits_and_off_removes_the_lines`, `setup_ccache_off_removes_only_the_ccache_group` ok; the old-tree step of the CMake test ok. |
| 3 | SC3: when `CC`, `CXX`, a `CCACHE_*` variable or another launcher conflicts, setup prints a warning that names it and says that an existing build tree needs a new configure | ✓ VERIFIED | `conflicts.rs` and the warning loop in `setup.rs` unchanged; `conflicts_are_warnings_that_ask_for_a_new_configure`, `another_remote_storage_of_ccache_is_a_warning`, `hash_dir_false_in_the_config_file_of_ccache_is_a_warning` and the `setup::conflicts` unit tests ok in both jobs. |
| 4 | Owner: env file is `~/.local/share/slicecache/env.sh` (HOME rule), POSIX sh | ✓ VERIFIED | `config::env_file()` unchanged. |
| 5 | Owner, amended 2026-12-22: setup edits the shell profile by default with one marked, guarded line, idempotent; zsh gets `~/.zshenv` (and `$ZDOTDIR/.zshenv`); an older `.zshrc` line is removed | ✓ VERIFIED | `launcher.rs` unchanged; `setup_adds_one_line_to_the_shell_profile_and_off_removes_it`, `zsh_with_zdotdir_set_in_zshenv_gets_the_launcher_in_each_shell`, `a_profile_that_is_not_utf8_gets_and_loses_the_line` ok in both jobs. |
| 6 | `--off` removes only the marked line(s), from every candidate profile | ✓ VERIFIED | `launcher::all_profile_files` and the `--off` loop unchanged; `setup_adds_one_line_to_the_shell_profile_and_off_removes_it` and `a_profile_that_cannot_be_written_does_not_stop_setup_or_off` ok. |
| 7 | The line is guarded, names the installed path, and exits 0 when env.sh is missing | ✓ VERIFIED | `source_line` unchanged. |
| 8 | Setup and `--off` refuse, before any change, an env.sh whose line 1 is not the marker | ✓ VERIFIED | `check_ours` unchanged; `a_refusal_changes_nothing` ok. |
| 9 | With SHELL unset or another shell, no profile is edited and the user is told to add the line | ✓ VERIFIED | `profile_files` unchanged; the `setup::launcher` unit tests ok in both jobs. |
| 10 | An equal launcher, a plain `CC=clang`, and no `CCACHE_*` give no warning (injected lookup) | ✓ VERIFIED | `setup::conflicts` unit tests unchanged and ok. |
| 11 | Help texts, module doc and install.sh header name C/C++ | ✓ VERIFIED | `setup.rs` and `install.sh` unchanged. |
| 12 | Owner (Phase 6 decision): the root override is `SLICECACHE_PROJECT_ROOT` | ✓ VERIFIED | `a_tree_without_git_uses_the_override` ok; `docs/cpp.md` still names it. |
| 13 | A project with the guard `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)`: the env launcher wins over the ccache default | ✓ VERIFIED | `a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects` ok on both OSes. Control: `find_program` found the fake ccache (line 694), and the control build called it for 3 compiles (lines 696-705), so the guard really fires without the env file. With the env line sourced and the fake still first on PATH: the sccache launcher is in CMakeCache.txt (line 717), folder B gives exactly 3 hits and 0 new misses (lines 730-734), and the fake ccache was not called (lines 735-739). |
| 14 | The same project: a second worktree gets hits, and the object holds no path of the first folder | ✓ VERIFIED | Same test: folder A gives 3 misses that are put and no hit (lines 724-727); folder B gives 3 hits (lines 730-733); no object of B holds the path of A, as written or with no symbolic link (lines 741-748). |

**Score:** 14/14 truths verified (0 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/src/setup/launcher.rs` | env text, groups, quoting, source line, profile files | ✓ VERIFIED | unchanged since edb1b19 |
| `crates/slicecache/src/setup/conflicts.rs` | conflict rules, `Programs`, `PathPrograms` | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/setup/ccache.rs` | the ccache group | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/setup.rs` | on and off wiring | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/config.rs` | `home()`, `env_file()`, `variables()`, `config_and_store()` | ✓ VERIFIED | these functions unchanged; one new helper for other phases |
| `crates/slicecache/tests/setup.rs` | e2e on/off, profiles, refusal, CMake, conflicts, ccache, guarded CMake in two worktrees | ✓ VERIFIED | two tests made stricter (store open wait; control build through the fake ccache) |
| `install.sh` | passes options to `setup` | ✓ VERIFIED | unchanged |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| `setup.rs` | `setup/launcher.rs` | `check_ours`, `env_text`, `with_group`, `without_group`, `source_line`, `profile_files`, `old_profile_files`, `all_profile_files`, `with_profile_line` | ✓ WIRED (unchanged) |
| `setup.rs` | `setup/conflicts.rs` | `conflicts(&vars, &path_programs, wrapper, new_url)`, each printed as `warning:`, then the reconfigure line | ✓ WIRED (unchanged) |
| `setup.rs` | `setup/ccache.rs` | `ccache::url_in`, `GROUP`, `VARIABLES`, `HELPER` | ✓ WIRED (unchanged) |
| `setup.rs` | `config.rs` | `env_file()`, `home()`, `variables()`, `programs_folder()`, `config_and_store()` | ✓ WIRED (unchanged) |
| `tests/setup.rs` | `setup.rs` | the source line is taken from the `C/C++:` stdout line (`source_line(&machine.good_setup(..))`) | ✓ WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| env.sh launcher value | `wrapper` | `config::programs_folder()/sccache` | yes: the CMake tests read the path back from CMakeCache.txt | FLOWING |
| profile line | `source_line(env_file)` | `config::env_file()` | yes: the zsh tests run the line in a real shell | FLOWING |
| conflict warnings | `vars`, PATH lookup, group URL | `config::variables()`, `PathPrograms::new(PATH)`, `ccache::url_in(&new_env)` | yes: e2e tests set real variables and check the stderr lines | FLOWING |

### Behavioral Spot-Checks

| Behavior | Evidence | Status |
|----------|----------|--------|
| Guarded CMake project, Linux | job 160053796361: `a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects ... ok` | ✓ PASS |
| Guarded CMake project, macOS | job 160053796171: same line, `ok` | ✓ PASS |
| CMake launcher and rebuild after wipe | `cmake_uses_the_launcher_and_a_rebuild_gets_hits ... ok` in both jobs | ✓ PASS |
| on/off, ccache group, refusal | `c_and_cxx_get_the_launcher_and_off_removes_it`, `setup_ccache_gives_remote_hits_and_off_removes_the_lines`, `setup_ccache_off_removes_only_the_ccache_group`, `a_refusal_changes_nothing` ok in both jobs | ✓ PASS |
| The `ok` is a real run | `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache` in both Test steps; the CMake tests panic when cmake or ninja is missing | ✓ PASS |

### Probe Execution

No probes declared for this phase. Not applicable.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CSET-01 | 07-01, 07-02 | setup writes the env file with both launcher variables to the linked sccache, and prints the source line | ✓ SATISFIED | Truths 1, 4, 5, 7, 13 |
| CSET-02 | 07-01, 07-02 | `--off` removes what setup wrote for C/C++, keeps sccache, and an old tree still builds | ✓ SATISFIED | Truths 2, 6, 8 |
| CSET-03 | 07-02 | warnings for CC, CXX, CCACHE_* or another launcher, and the reconfigure note | ✓ SATISFIED | Truths 3, 10 |

The new `requirements-completed` fields of 07-01 and 07-02 agree with the plan frontmatter. REQUIREMENTS.md maps no other ID to Phase 7.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| changed files of this delta | - | TBD/FIXME/XXX/TODO/HACK | none | No marker found. |

### Human Verification Required

None.

### Gaps Summary

No gaps. No source file of the setup command changed since edb1b19. The two changed tests are stricter than before: the rebuild test waits until the store is open, and the guarded-project test now proves that its control build really goes through ccache. Both pass on Linux and macOS CI for the same code. All three success criteria and all 14 truths hold at df2aebd.

---

_Verified: 2026-12-25T15:41:19Z (delta at 97a8722); full check 2026-12-25T15:27:19Z at df2aebd_
_Verifier: Claude (gsd-verifier)_
