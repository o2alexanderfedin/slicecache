---
phase: 07-c-c-launcher-setup
verified: 2026-12-25T05:25:48Z
verified_head: 90a535b
status: human_needed
score: 12/14 must-haves verified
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
covered_digest: "v4:sha256:761808a7c7f8046ee84c033bb40f04c9a23e488e81049d2c282b499880386490"
behavior_unverified: 2
overrides_applied: 0
re_verification:
  previous_status: passed
  previous_score: 14/14
  gaps_closed: []
  gaps_remaining: []
  regressions: []
behavior_unverified_items:
  - truth: "A project like clang2rust: the env launcher wins over its `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` default"
    test: "In a sandbox HOME, run `slicecache setup`, source the printed line, and configure a CMake project that has the guard `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` after `project()`, with ccache on PATH"
    expected: "CMakeCache.txt has CMAKE_CXX_COMPILER_LAUNCHER set to the installed bin/sccache, not ccache"
    why_human: "The CMake fixture of `cmake_uses_the_launcher_and_a_rebuild_gets_hits` has no such guard. The last evidence was a smoke run on an older tree. 07-VALIDATION.md lists this check as manual-only"
  - truth: "A project like clang2rust: a second worktree gets hits, and the object holds no path of the first folder"
    test: "With the same setup, configure and build the project in two worktrees. Check `sccache --show-stats` for hits in the second, and `strings` of an object of the second for the path of the first"
    expected: "The second build gets hits, and no object of the second worktree holds the path of the first"
    why_human: "No test runs a CMake project in two worktrees. Since the last smoke run, PRs #103 (rule K) and #120 (-ffile-prefix-map only for compilers new enough) changed the wrapper behavior that this truth depends on. 07-VALIDATION.md lists this check as manual-only"
human_verification:
  - test: "In a sandbox HOME (never the real ccache or sccache folders), run `slicecache setup`, source the printed line, then configure and build clang2rust (or a project with `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)`) in two worktrees"
    expected: "CMakeCache.txt names the installed bin/sccache as the C and C++ launcher; the second worktree gets hits (`sccache --show-stats`); `strings` of an object of the second worktree does not show the path of the first"
    why_human: "Needs a real project build in two worktrees. No automated test covers the CMake guard or the two-worktree CMake case (07-VALIDATION.md, manual-only)"
---

# Phase 7: C/C++ Launcher Setup Verification Report

**Phase Goal:** A user switches the C/C++ launcher on and off with one command, and setup tells the user about conflicts before a build uses the wrong tool.
**Verified:** 2026-12-25T05:25:48Z
**Status:** human_needed
**Re-verification:** Yes. The earlier report (passed, 14/14, HEAD 26b3cc3) is stale. The phase 7 files changed after it in PRs #106, #107, #108, #109, #110 and #116 to #121. This report is for code HEAD 90a535b (the worktree HEAD 018265f adds only `.planning` commits; `git diff 90a535b HEAD -- crates install.sh docs` is empty).

**Method:** I read the diff of each covered file since 26b3cc3 and the current `setup::run()`. I ran `verify.artifacts` and `verify.key-links` on both PLANs. The test results come from the orchestrator's single run on this HEAD: `cargo test --workspace --locked --no-fail-fast`, log `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/reverify-test.log`, `EXIT 0`, 505 passed, 0 failed, 1 ignored, 1 filtered out (`a_compile_never_reaches_another_sccache`, port 4226; CI runs it; it is a Phase 6 test). I ran no cargo command, no build and no setup.

**What changed for phase 7 since 26b3cc3:**
- `conflicts.rs`: the `CCACHE_*` filter is now value-based (fixes 07-REVIEW WR-01). `conflicts()` takes the URL of the ccache group in `env.sh`. `CCACHE_REMOTE_STORAGE` is skipped only when it has that URL, and `CCACHE_REMOTE_ONLY` / `CCACHE_NOCOMPRESS` only when the value is `1` and a group exists. `hash_dir_off` now also reads `hash_dir = false` from the ccache config file (`ccache_config_file`).
- `setup.rs`: new `setup --ccache --off` (removes only the ccache group, by the new `launcher::without_group`); `install()` warms `sccache --version` and checks the helper (`HelperUse`, `Warm`); `run_for` reads stdout in a thread with a time limit and `stop_helpers` uses no pipe (fixes WR-02, WR-03). The plain `--off` branch is unchanged in what it removes.
- `config.rs`: socket names from a BLAKE3 hash (IN-01), `old_sccache_socket`, `config_and_store` refuses a named config file that is absent (WR-04).
- `ccache.rs`: the version parser takes the leading digits of each part (IN-02).
- `07-REVIEW-DISPOSITION.md`: all 7 findings `fixed`, `open: 0`. `07-SECURITY.md`: `status: verified`, `threats_open: 0`.

## Goal Achievement

### Observable Truths

The ROADMAP success criteria (SC) come first, then the PLAN truths and the owner decisions of 07-CONTEXT.md. The PLAN truths that name `.zshrc` or `[ -f F ] && . F` are taken in the amended form (amendment of 2026-12-22 in `07-CONTEXT.md`).

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: `setup` writes an env file that sets both CMake launcher variables to the linked `sccache` and prints the one line to source it. After the line is sourced, a new CMake configure and build use slicecache, and a rebuild after a wipe gets hits | VERIFIED | `run()` calls `launcher::env_text(wrapper, &env_old)` and prints the `C/C++:` source line. `cmake_uses_the_launcher_and_a_rebuild_gets_hits ... ok` in the gate log. The test asserts `CMAKE_C_COMPILER_LAUNCHER:STRING=<installed sccache>` and the CXX line in CMakeCache.txt, then hits after a wipe. Outside CI this test returns `ok` with no output when cmake or make is missing, so the `ok` line alone does not prove a real run. cmake and make are on this machine (`~/.local/bin/cmake`, `/usr/bin/make`); the orchestrator should confirm that its test PATH had `~/.local/bin`. CI panics on the skip path |
| 2 | SC2: `setup --off` removes what setup wrote for C/C++, `sccache` stays on disk, and a build tree that cached the launcher path still builds | VERIFIED | The `--off` branch (setup.rs 90-150) runs `check_ours`, removes the marked profile lines, stops ccache helpers only when a group and ccache exist, deletes `env.sh`, writes the profiles, and only then handles the cargo file and its `bail!`. Nothing under `bin/` is removed. The new `--ccache --off` branch returns before it and changes only the ccache group. `c_and_cxx_get_the_launcher_and_off_removes_it`, `setup_ccache_gives_remote_hits_and_off_removes_the_lines`, `setup_ccache_off_removes_only_the_ccache_group` and the old-tree step of the CMake test all `ok` |
| 3 | SC3: when `CC`, `CXX`, a `CCACHE_*` variable or another launcher conflicts, setup prints a warning that names it and says that an existing build tree needs a new configure | VERIFIED | `conflicts()` keeps the four rules. The `CCACHE_*` rule now skips a group variable only when its value is the value that the group in `env.sh` sets; `CCACHE_BASEDIR` and `CCACHE_NOHASHDIR` stay out (NOHASHDIR and `hash_dir = false` in the config file have their own warning). `run()` prints `warning: {conflict}` for each, then the reconfigure line. Unit tests `another_remote_storage_is_a_conflict`, `the_variables_of_a_group_that_is_gone_are_a_conflict`, `the_variables_that_setup_writes_are_no_conflict` and the e2e tests `conflicts_are_warnings_that_ask_for_a_new_configure`, `another_remote_storage_of_ccache_is_a_warning`, `setup_ccache_off_removes_only_the_ccache_group` (open-shell variables after `--ccache --off` give the warning) all `ok`. The narrowing of the last report (name-based filter, WR-01) is gone |
| 4 | Owner: env file is `~/.local/share/slicecache/env.sh` (from the HOME rule), POSIX sh | VERIFIED | `config::env_file()` is the source in `run()`; the e2e tests read `home/.local/share/slicecache/env.sh` |
| 5 | Owner, as amended 2026-12-22: setup edits the shell profile by default with one marked, guarded line, idempotent; zsh gets `~/.zshenv` (and `$ZDOTDIR/.zshenv`), an older `.zshrc` line is removed | VERIFIED | `profile_files`, `old_profile_files`, `with_profile_line` used in `run()`. `setup_adds_one_line_to_the_shell_profile_and_off_removes_it` and `zsh_with_zdotdir_set_in_zshenv_gets_the_launcher_in_each_shell` `ok`, with the `setup::launcher::*` unit tests (12 `ok`). New: `a_profile_that_is_a_link_stays_a_link ok` |
| 6 | `--off` removes only the marked line(s), from every candidate profile | VERIFIED | `launcher::all_profile_files` feeds the `--off` loop (setup.rs 93-101); unit and e2e tests `ok` |
| 7 | The line is guarded, names the installed path, and exits 0 when env.sh is missing | VERIFIED | `source_line` unchanged; its unit tests are in the 12 `setup::launcher` tests, all `ok` |
| 8 | Setup and `--off` refuse, before any change, an env.sh whose line 1 is not the marker | VERIFIED | `env_text`, `with_group` and the new `without_group` call `check_ours` first; `--off` calls it before any write. `a_refusal_changes_nothing ok` |
| 9 | With SHELL unset or another shell, no profile is edited and the user is told to add the line | VERIFIED | `profile_files` gives an empty list for other shells (unit test `ok`); `run()` prints the hand-add text |
| 10 | Equal launcher, a plain `CC=clang`, and no `CCACHE_*` give no warning (injected lookup) | VERIFIED | `another_launcher_is_a_conflict_and_ours_is_not`, `a_compiler_cache_in_cc_or_cxx_is_a_conflict`, `the_variables_of_ccache_are_one_conflict` `ok` (13 `setup::conflicts` unit tests `ok`) |
| 11 | Help texts, module doc and install.sh header name C/C++ | VERIFIED | `--off` help: "Switch the cache off for cargo and C/C++ ... With --ccache, only ccache is switched off". `install.sh` did not change since 26b3cc3 |
| 12 | Owner (Phase 6 decision): the root override is `SLICECACHE_PROJECT_ROOT` | VERIFIED | `a_tree_without_git_uses_the_override ... ok` |
| 13 | A project like clang2rust: the env launcher wins over its `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` default | PRESENT_BEHAVIOR_UNVERIFIED | The CMake e2e test proves that the sourced env sets the CMake cache entry `CMAKE_CXX_COMPILER_LAUNCHER`. No test has a project with this guard; the only direct evidence is a smoke run on an older tree, carried forward twice. 07-VALIDATION.md lists it as manual-only. See Human Verification |
| 14 | A project like clang2rust: a second worktree gets hits, and the object holds no path of the first folder | PRESENT_BEHAVIOR_UNVERIFIED | Each part is tested on this HEAD: the CMake launcher reaches the wrapper (truth 1), and the Phase 6 tests `a_second_clone_gets_a_c_file_that_names_its_path`, `an_out_of_tree_build_beside_the_clone_is_shared`, `a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it` are `ok`. But no test runs a CMake project in two worktrees, and #103 and #120 changed the wrapper since the last smoke run. See Human Verification |

**Score:** 12/14 truths verified (2 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/src/setup/launcher.rs` | env text, groups, quoting, source line, profile files | VERIFIED | `verify.artifacts` pass; 12 unit tests `ok`; new `without_group` used by `ccache_off` |
| `crates/slicecache/src/setup/conflicts.rs` | conflict rules, `Programs`, `PathPrograms`, hash-dir check | VERIFIED | `verify.artifacts` pass; 13 unit tests `ok`; `run()` calls `conflicts(&vars, &path_programs, wrapper, new_url)` |
| `crates/slicecache/src/setup/ccache.rs` | the ccache group | VERIFIED | 6 unit tests `ok`; used by `--ccache`, `--ccache --off` and the `--off` hint |
| `crates/slicecache/src/setup.rs` | on and off wiring | VERIFIED | Refusals before `install()`; plain `--off` unchanged in what it removes |
| `crates/slicecache/src/config.rs` | `home()`, `env_file()`, `variables()`, `config_and_store()` | VERIFIED | `verify.artifacts` pass; 8 `config::` unit tests `ok` |
| `crates/slicecache/tests/setup.rs` | e2e on/off, profiles, refusal, CMake, conflicts, ccache | VERIFIED | 22 tests, all `ok` (6 new since 26b3cc3) |
| `install.sh` | passes options to `setup` | VERIFIED | No change since 26b3cc3 |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| setup.rs | setup/launcher.rs | check_ours, env_text, with_group, without_group, source_line, profile_files, old_profile_files, all_profile_files, with_profile_line | WIRED (`verify.key-links` 3/3 and 3/3) |
| setup.rs | setup/conflicts.rs | `conflicts(&vars, &path_programs, wrapper, new_url)`, each printed as `warning:`, then the reconfigure line; `ccache_config_file` and `hash_dir_off` for the ccache path | WIRED |
| setup.rs | setup/ccache.rs | `ccache::url_in`, `GROUP`, `VARIABLES`, `HELPER` | WIRED |
| setup.rs | config.rs | `env_file()`, `home()`, `variables()`, `programs_folder()`, `config_and_store()` | WIRED |
| tests/setup.rs | setup.rs | source line taken from the `C/C++:` stdout line | WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| env.sh launcher value | `wrapper` | `config::programs_folder()/sccache` | yes: the CMake e2e test reads the path back from CMakeCache.txt | FLOWING |
| profile line | `source_line(env_file)` | `config::env_file()` | yes: the zsh tests run the line in a real shell | FLOWING |
| conflict warnings | `vars`, `PATH` lookup, group URL | `config::variables()`, `PathPrograms::new(PATH)`, `ccache::url_in(&new_env)` | yes: e2e tests set real variables and check the exact stderr lines | FLOWING |

### Behavioral Spot-Checks

I ran no tests (shared machine rules). The evidence is the orchestrator's single gate run on this HEAD.

| Behavior | Evidence | Status |
|----------|----------|--------|
| Phase 7 unit tests | `slicecache` lib 109 passed; of these `setup::*` 39 `ok` (conflicts 13, launcher 12, ccache 6, setup 8) | PASS |
| Setup e2e incl. CMake and zsh | `tests/setup.rs` 22 passed, 0 failed (the CMake test skips silently outside CI when cmake is not on PATH; cmake is in `~/.local/bin` here) | PASS |
| Root override | `a_tree_without_git_uses_the_override ... ok` | PASS |
| Whole workspace | `EXIT 0`; 505 passed, 0 failed, 1 ignored, 1 filtered out; no `FAILED` or `panicked` line | PASS |

### Probe Execution

No probes are declared for this phase, and `scripts/*/tests/probe-*.sh` is not part of it. Step 7c does not apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CSET-01 | 07-01, 07-02 | setup writes the env file with both launcher variables to the linked sccache, and prints the source line | SATISFIED | Truths 1, 4, 5, 7 |
| CSET-02 | 07-01, 07-02 | `--off` removes what setup wrote for C/C++, keeps sccache, and an old tree still builds | SATISFIED | Truths 2, 6, 8 |
| CSET-03 | 07-02 | warnings for CC, CXX, CCACHE_* or another launcher, and the reconfigure note | SATISFIED | Truths 3, 10 (value-based filter, WR-01 fixed) |

All three IDs are in REQUIREMENTS.md (lines 24-26, `[x]`; traceability lines 81-83, Phase 7, Complete). REQUIREMENTS.md maps no other ID to Phase 7, so there are no orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (covered files) | - | A grep for `TBD`, `FIXME`, `XXX`, `TODO`, `HACK`, `todo!`, `unimplemented!` in `setup.rs`, `setup/`, `config.rs`, `tests/setup.rs` and `install.sh` finds none | - | none |

### Human Verification Required

### 1. A guarded CMake project in two worktrees (truths 13 and 14)

**Test:** In a sandbox HOME (never the real ccache or sccache folders), run `slicecache setup` and source the printed line. Configure and build clang2rust, or a CMake project with `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` after `project()`, with ccache on PATH, in two worktrees.
**Expected:** CMakeCache.txt names the installed `bin/sccache` as the C and C++ launcher, not ccache. The second worktree gets hits (`sccache --show-stats`). `strings` of an object of the second worktree does not show the path of the first.
**Why human:** No test has a CMake project with the guard, or a CMake project in two worktrees. The last direct evidence is a smoke run on an older tree, and #103 and #120 changed the wrapper since then. 07-VALIDATION.md lists this check as manual-only.

### Gaps Summary

No gaps. The three success criteria hold on code HEAD 90a535b, and the tests that prove them passed in the orchestrator's gate (505 passed, 0 failed). The weak point of the last report is fixed: the `CCACHE_*` warning now looks at the values, so a foreign `CCACHE_REMOTE_STORAGE`, or the variables that an open shell keeps after `--off`, give a warning (WR-01, tested). All 7 review findings are `fixed`, and the security file has no open threat.

The status is `human_needed`, not `passed`, for one reason: truths 13 and 14 (the clang2rust guard, and hits with no path in a second CMake worktree) have no test. Their only direct evidence is an old smoke run, carried forward twice, and the wrapper code they depend on changed since then. One manual run of the check in 07-VALIDATION.md closes both.

---

_Verified: 2026-12-25T05:25:48Z_
_Verifier: Claude (gsd-verifier)_
