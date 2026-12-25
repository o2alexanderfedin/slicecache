---
phase: 07-c-c-launcher-setup
verified: 2026-12-24T17:10:00Z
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
  - "install.sh"
covered_digest: "v4:sha256:2a4ddc0fa47b75d8a4cb907ad02ac9312da0dae8293b5da496c73b629b4687d4"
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
**Verified:** 2026-12-24T17:10:00Z
**Status:** passed
**Re-verification:** Yes. The earlier report (passed, 14/14, tree 200e4e2) is stale: the phase 7 files changed after it (`setup --ccache`, a ccache group in `env.sh`, a warm-up run of the helper, `stop_helpers`, a narrower `CCACHE_*` filter in the conflict check). This report is for the current HEAD (26b3cc3).

**Method:** I read the code of the changed files and the diff since 200e4e2. The test results come from the orchestrator's run on this HEAD (`cargo test --workspace --locked --no-fail-fast`: 469 passed, 0 failed, log `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/test2.log`). I ran no cargo command, no build and no setup. `a_compile_never_reaches_another_sccache` (port 4226) was skipped locally and runs in CI. It is not a phase 7 test.

## Goal Achievement

### Observable Truths

The ROADMAP success criteria (SC) come first, then the PLAN truths and the owner decisions of 07-CONTEXT.md. The PLAN truths that name `.zshrc` or `[ -f F ] && . F` are taken in the amended form (amendment of 2026-12-22 in `07-CONTEXT.md`).

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: `setup` writes an env file that sets both CMake launcher variables to the linked `sccache` and prints the one line to source it. After the line is sourced, a new CMake configure and build use slicecache, and a rebuild after a wipe gets hits | VERIFIED | `launcher::env_text` still writes the launcher group (`export CMAKE_C_COMPILER_LAUNCHER=...`, `CMAKE_CXX_...`) with the quoted `bin/sccache` path, now through the new `with_group` (the unit test `a_new_file_has_the_marker_and_the_two_variables` and the new `a_group_keeps_the_other_groups_and_is_written_one_time` passed). `run()` prints `  C/C++:    {source_line}`. `cmake_uses_the_launcher_and_a_rebuild_gets_hits` passed in the gate log (test binary `tests/setup.rs`, 16 passed in 52 s, which fits a real CMake run) |
| 2 | SC2: `setup --off` removes what setup wrote for C/C++, `sccache` stays on disk, and a build tree that cached the launcher path still builds | VERIFIED | In `run()` the `--off` branch runs `check_ours`, collects the marked profile lines, calls `stop_helpers` only when a ccache group existed (best effort), deletes `env.sh` (the ccache group goes with it), writes the profiles, and only then handles the cargo config and its `bail!`. Nothing under `bin/` is removed ("The programs are still in ..." is printed). `c_and_cxx_get_the_launcher_and_off_removes_it`, `setup_ccache_gives_remote_hits_and_off_removes_the_lines`, and the old-tree build step of the CMake test passed |
| 3 | SC3: when `CC`, `CXX`, a `CCACHE_*` variable or another launcher conflicts, setup prints a warning that names it and says that an existing build tree needs a new configure | VERIFIED (with a recorded narrowing, see Advisory) | `conflicts::conflicts()` still has the four rules (launcher variables, `CC`/`CXX`, compiler cache on `PATH`, `CCACHE_*`). `run()` prints `warning: {conflict}` for each, then `warning: RECONFIGURE`. `conflicts_are_warnings_that_ask_for_a_new_configure` (CMAKE_CXX_COMPILER_LAUNCHER=ccache, CC=ccache clang, a ccache symlink on PATH, CCACHE_DIR) passed, as did the 8 conflicts unit tests. Since 200e4e2 the `CCACHE_*` rule skips five names: `CCACHE_REMOTE_STORAGE`, `CCACHE_REMOTE_ONLY`, `CCACHE_NOCOMPRESS` (the variables that `--ccache` writes) and `CCACHE_BASEDIR`, `CCACHE_NOHASHDIR` (hash-dir settings). Every other `CCACHE_*` name still gives the warning. This is documented in `docs/cpp.md` line 32 and tested (`the_variables_that_setup_writes_are_no_conflict`, `base_dir_is_no_conflict_and_hash_dir_has_its_own_warning`, `setup_ccache_asks_for_base_dir_and_the_prefix_map_and_not_hash_dir`). `CCACHE_NOHASHDIR` has its own warning when a ccache group is on |
| 4 | Owner: env file is `~/.local/share/slicecache/env.sh` (from the HOME rule), POSIX sh | VERIFIED | `config::env_file()` is used by `run()`; the e2e tests read `home/.local/share/slicecache/env.sh` |
| 5 | Owner, as amended 2026-12-22: setup edits the shell profile by default with one marked, guarded line, idempotent; zsh gets `~/.zshenv` (and `$ZDOTDIR/.zshenv`), an older `.zshrc` line is removed; bash and sh files as in the amendment | VERIFIED | `launcher::profile_files`, `old_profile_files` and `with_profile_line` are used in `run()`. `each_shell_has_its_profile_files`, `zsh_loses_the_line_of_an_older_setup_in_zshrc`, `a_profile_gets_one_marked_line`, `each_kind_of_file_gets_the_lines_one_time_and_loses_them_again`, `setup_adds_one_line_to_the_shell_profile_and_off_removes_it` and `zsh_with_zdotdir_set_in_zshenv_gets_the_launcher_in_each_shell` passed |
| 6 | `--off` removes only the marked line(s), from every candidate profile | VERIFIED | `launcher::all_profile_files` feeds the `--off` loop; `off_looks_at_the_files_of_all_shells` and `a_profile_that_is_not_utf8_gets_and_loses_the_line` passed |
| 7 | The line is guarded, names the installed path, and exits 0 when env.sh is missing | VERIFIED | `the_source_line_is_guarded` and `the_source_line_of_a_missing_file_exits_0` passed |
| 8 | Setup and `--off` refuse, before any change, an env.sh whose line 1 is not the marker | VERIFIED | `with_group` and `env_text` call `check_ours` first; in `run()` the refusal comes before `install()` and before any write. `a_file_of_another_program_is_refused`, `a_refusal_changes_nothing` and `setup_ccache_refuses_and_changes_nothing` passed |
| 9 | With SHELL unset or another shell, no profile is edited and the user is told to add the line | VERIFIED | `profile_files` gives an empty list; `run()` prints "Run this line now, and add it to your shell profile". Covered by `each_shell_has_its_profile_files` |
| 10 | Equal launcher, a plain `CC=clang`, and no `CCACHE_*` give no warning (injected lookup) | VERIFIED | `another_launcher_is_a_conflict_and_ours_is_not`, `a_compiler_cache_in_cc_or_cxx_is_a_conflict`, `the_variables_of_ccache_are_one_conflict` passed |
| 11 | Help texts, module doc and install.sh header name C/C++ | VERIFIED | `--off` help: "Switch the cache off for cargo and C/C++". The module doc of `setup.rs` names C/C++ and CMake. The `install.sh` header names CMake builds (C/C++) and now also the `--ccache` option |
| 12 | Owner (Phase 6 decision): the root override is `SLICECACHE_PROJECT_ROOT` | VERIFIED | `a_tree_without_git_uses_the_override` passed in the gate log |
| 13 | A project like clang2rust: the env launcher wins over its `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` default | VERIFIED (carried forward) | The evidence is the smoke run of the earlier report (real cmake and ccache, sandbox HOME). The behavior depends on the env.sh launcher group and the Phase 6 wrapper. The launcher group text did not change (only the function that writes it), and `cmake_uses_the_launcher_and_a_rebuild_gets_hits` passed on this HEAD. I did not repeat the smoke run (not allowed here) |
| 14 | A project like clang2rust: a second worktree gets hits, and the object holds no path of the first folder | VERIFIED (carried forward) | Same as truth 13. This behavior belongs to the Phase 6 wrapper, and no Phase 6 file is in the covered list. Phase 8 measures it on the real project |

**Score:** 14/14 truths verified (0 present, behavior-unverified)

### Advisory (open items of 07-REVIEW.md; they do not fail a must-have)

The code review of the changes since the last report has 4 warnings and 3 info items, all `open` in `07-REVIEW-DISPOSITION.md`. I judged each against the must-haves.

| # | Finding | Bears on | Judgment |
|---|---------|----------|----------|
| WR-01 | The `CCACHE_*` filter skips the three variables that `--ccache` writes by name, so a foreign `CCACHE_REMOTE_STORAGE`, or one that stays in an open shell after `--off`, gets no warning | SC3 | **Warning, not a gap.** The code and the test match the documented rule in `docs/cpp.md`. Every `CCACHE_*` variable that is not one of five named ones still gives the warning, and the four rules for `CC`, `CXX`, launcher and `PATH` are unchanged. The hole is real: the filter looks at the name and not at the value. The fix in the review (skip a name only when its value is the one the env file's group sets) is small. Recommended before release. |
| WR-02 | `run_for` reads the pipe after the child ended, outside the 5 s limit; `stop_helpers` could hang if a ccache descendant keeps the pipe | SC2 (`--off`) | Warning. It happens only when a ccache group existed and ccache leaves a child with the pipe open. The default `--off` path (no ccache group) does not call it. |
| WR-03 | A helper that cannot start is reported as "did not end within 30 s", and `--ccache` still succeeds | none (the `--ccache` option is not a phase 7 requirement) | Warning, out of the phase 7 contract. |
| WR-04 | `config_and_store` accepts a missing explicit `--config` that `resolve` refuses | none (`--ccache` only) | Warning, out of the phase 7 contract. |
| IN-01..03 | `DefaultHasher` socket names; "ccache support is not installed" line for plain setup; stale ccache group kept by plain setup | none | Info. |

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/src/setup/launcher.rs` | env text, groups, quoting, source line, profile files | VERIFIED | 14 unit tests passed; `run()` calls `env_text`, `with_group`, `source_line`, `profile_files`, `old_profile_files`, `all_profile_files`, `with_profile_line`, `check_ours` |
| `crates/slicecache/src/setup/conflicts.rs` | conflict rules, `Programs` trait, `PathPrograms` | VERIFIED | 9 unit tests passed; `run()` calls `conflicts()` and prints each result |
| `crates/slicecache/src/setup/ccache.rs` | the ccache group (new since the last report) | VERIFIED | 6 unit tests passed; used by `--ccache`, and its `VARIABLES` list feeds the `--off` hint and the conflict filter |
| `crates/slicecache/src/setup.rs` | on and off wiring | VERIFIED | The refusals come before `install()`; `--off` is not blocked by `--ccache` code when no group exists |
| `crates/slicecache/src/config.rs` | `home()`, `env_file()`, `variables()`, `config_and_store()` | VERIFIED | `run()` uses them |
| `crates/slicecache/tests/setup.rs` | e2e on/off, profiles, refusal, CMake, conflicts, ccache | VERIFIED | 16 tests, all passed |
| `install.sh` | passes options to `setup` | VERIFIED | Header comment only changed |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| setup.rs | setup/launcher.rs | check_ours, env_text, with_group, source_line, profile_files, old_profile_files, all_profile_files, with_profile_line | WIRED |
| setup.rs | setup/conflicts.rs | `conflicts(&vars, &path_programs, wrapper)`, each printed as `warning:`, then `RECONFIGURE`; `hash_dir_off` and `HASH_DIR_OFF` for the ccache path | WIRED |
| setup.rs | setup/ccache.rs | `ccache::group`, `url_in`, `VARIABLES`, `HELPER` | WIRED |
| setup.rs | config.rs | `env_file()`, `home()`, `variables()`, `programs_folder()`, `config_and_store()` | WIRED |
| conflicts.rs | setup/ccache.rs | `super::ccache::VARIABLES` in the filter | WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| env.sh launcher value | `wrapper` | `config::programs_folder()/sccache` | yes: the CMake e2e test reads the path back from the build | FLOWING |
| profile line | `source_line(env_file)` | `config::env_file()` | yes: the zsh tests run the line in a real shell | FLOWING |
| conflict warnings | `vars`, `PATH` lookup | `config::variables()`, `PathPrograms::new(PATH)` | yes: `conflicts_are_warnings_that_ask_for_a_new_configure` uses a real symlink folder and real environment values | FLOWING |

### Behavioral Spot-Checks

I did not run commands (shared machine rules). The evidence is the orchestrator's gate on this HEAD.

| Behavior | Evidence | Status |
|----------|----------|--------|
| Phase 7 unit tests (`setup::*`) | gate log: 89 passed in the `slicecache` lib, 0 failed | PASS |
| Setup e2e incl. real CMake and zsh | gate log: `tests/setup.rs` 16 passed, 0 failed | PASS |
| Root override | gate log: `a_tree_without_git_uses_the_override ... ok` | PASS |
| Whole workspace | gate log: 469 ok, no `FAILED` line | PASS |

### Probe Execution

No probes are declared for this phase and `scripts/*/tests/probe-*.sh` is not part of it. Step 7c does not apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CSET-01 | 07-01, 07-02 | setup writes the env file with both launcher variables to the linked sccache, and prints the source line | SATISFIED | Truths 1, 4, 5, 7 |
| CSET-02 | 07-01, 07-02 | `--off` removes what setup wrote for C/C++, keeps sccache, and an old tree still builds | SATISFIED | Truths 2, 6, 8 |
| CSET-03 | 07-02 | warnings for CC, CXX, CCACHE_* or another launcher, and the reconfigure note | SATISFIED (see WR-01) | Truths 3, 10 |

All three IDs are in REQUIREMENTS.md (lines 24-26, marked `[x]`; traceability lines 81-83, Phase 7, Complete). REQUIREMENTS.md maps no other ID to Phase 7, so there are no orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (phase 7 files) | - | A scan for `TBD`, `FIXME`, `XXX`, `TODO`, `HACK`, `todo!`, `unimplemented!` finds none that I saw in the files I read (`setup.rs`, `conflicts.rs`, `launcher.rs`) | - | none |

### Human Verification Required

None. WR-01 is a recommendation, not a check that a human must do.

### Gaps Summary

None. The new `setup --ccache` work did not break the launcher on/off path, the profile lines, the refusal rules or the conflict warnings. The three success criteria hold on this HEAD, and the tests that prove them passed in the orchestrator's gate. One real weakness is open and it is cheap to fix: the conflict check hides `CCACHE_REMOTE_STORAGE`, `CCACHE_REMOTE_ONLY` and `CCACHE_NOCOMPRESS` by name, whatever the value (WR-01). It is a documented owner decision with tests, so I keep SC3 as verified, but the value-based filter should be done before the next release.

---

_Verified: 2026-12-24T17:10:00Z_
_Verifier: Claude (gsd-verifier)_
