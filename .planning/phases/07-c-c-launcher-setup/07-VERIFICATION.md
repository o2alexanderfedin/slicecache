---
phase: 07-c-c-launcher-setup
verified: 2026-12-25T06:15:07Z
verified_head: edb1b19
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
covered_digest: "v4:sha256:459fba086c5ed1078bc5cdc7c2d3cba5a16fef51051cc9d0fa670fc3de1ba892"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: human_needed
  previous_score: 12/14
  gaps_closed:
    - "Truth 13: a project like clang2rust: the env launcher wins over its `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` default (was PRESENT_BEHAVIOR_UNVERIFIED; now tested by `a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects`, PR #124)"
    - "Truth 14: a project like clang2rust: a second worktree gets hits, and the object holds no path of the first folder (was PRESENT_BEHAVIOR_UNVERIFIED; now tested by the same test)"
  gaps_remaining: []
  regressions: []
---

# Phase 7: C/C++ Launcher Setup Verification Report

**Phase Goal:** A user switches the C/C++ launcher on and off with one command, and setup tells the user about conflicts before a build uses the wrong tool.
**Verified:** 2026-12-25T06:15:07Z
**Status:** passed
**Re-verification:** Yes, after the gap closure in PR #124. This report is for develop edb1b19.

**History:**
- First report: passed, 14/14, HEAD 26b3cc3. Truths 13 and 14 had only a smoke run as evidence.
- Second report: human_needed, 12/14, HEAD 90a535b (2026-12-25T05:25:48Z). The phase 7 files changed after 26b3cc3 in PRs #106 to #110 and #116 to #121. The `CCACHE_*` warning became value-based (07-REVIEW WR-01). `setup --ccache --off` was added. `run_for` and `stop_helpers` were fixed (WR-02, WR-03). `config_and_store` refuses an absent named config file (WR-04). Socket names come from a BLAKE3 hash (IN-01). The ccache version parser was fixed (IN-02). All 7 review findings are `fixed`, and 07-SECURITY.md has `threats_open: 0`. Truths 13 and 14 had no test, and #103 and #120 had changed the wrapper since the smoke run. So they were PRESENT_BEHAVIOR_UNVERIFIED.
- This report: PR #124 adds the e2e test `a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects` (crates/slicecache/tests/setup.rs, lines 616-733). It closes truths 13 and 14.

**Method (delta check):** `git diff --stat 90a535b edb1b19 -- crates install.sh docs` shows only three files. `crates/slicecache/tests/setup.rs` has +119 lines and no removed lines, so the older tests did not change. `docs/cpp.md` has 5 changed lines. `docs/measurements/path-defines.md` also changed, but it is not a covered file and no truth uses it. `.github/workflows/rust.yml` also changed (PR #123 adds a CI job for the unit tests of the sccache fork); it is not a covered file. No file under `crates/slicecache/src/` and no `install.sh` change. Thus the evidence of truths 1 to 12 from the second report stays valid. I read the new test and its helpers (`Machine::command`, `sh`, `wait_until`, `common::cpp::holds`). I ran no cargo command, no build and no setup. The run evidence for the new test is from CI: see Behavioral Spot-Checks.

**docs/cpp.md delta:** the path section now says that the map is added only for compilers that are new enough (this agrees with #120). The Limits section now names `$XDG_STATE_HOME/slicecache/compilers` and adds a "socket folder" item. No truth of phase 7 depends on these lines.

## Goal Achievement

### Observable Truths

The ROADMAP success criteria (SC) come first, then the PLAN truths and the owner decisions of 07-CONTEXT.md. The PLAN truths that name `.zshrc` or `[ -f F ] && . F` are taken in the amended form (amendment of 2026-12-22 in `07-CONTEXT.md`).

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1: `setup` writes an env file that sets both CMake launcher variables to the linked `sccache` and prints the one line to source it. After the line is sourced, a new CMake configure and build use slicecache, and a rebuild after a wipe gets hits | VERIFIED | Carried forward (no source change since 90a535b). `run()` calls `launcher::env_text(wrapper, &env_old)` and prints the `C/C++:` source line. `cmake_uses_the_launcher_and_a_rebuild_gets_hits` is unchanged. The new test also checks the `CMAKE_CXX_COMPILER_LAUNCHER:STRING=<installed sccache>` entry (line 700) and gets hits through that launcher (line 716) |
| 2 | SC2: `setup --off` removes what setup wrote for C/C++, `sccache` stays on disk, and a build tree that cached the launcher path still builds | VERIFIED | Carried forward. The `--off` branch of setup.rs did not change since 90a535b. Tests `c_and_cxx_get_the_launcher_and_off_removes_it`, `setup_ccache_gives_remote_hits_and_off_removes_the_lines`, `setup_ccache_off_removes_only_the_ccache_group` and the old-tree step of the CMake test are unchanged |
| 3 | SC3: when `CC`, `CXX`, a `CCACHE_*` variable or another launcher conflicts, setup prints a warning that names it and says that an existing build tree needs a new configure | VERIFIED | Carried forward. `conflicts.rs` and the warning loop in `run()` did not change. The value-based `CCACHE_*` filter (WR-01) and its unit and e2e tests are unchanged |
| 4 | Owner: env file is `~/.local/share/slicecache/env.sh` (from the HOME rule), POSIX sh | VERIFIED | Carried forward. `config::env_file()` did not change |
| 5 | Owner, as amended 2026-12-22: setup edits the shell profile by default with one marked, guarded line, idempotent; zsh gets `~/.zshenv` (and `$ZDOTDIR/.zshenv`), an older `.zshrc` line is removed | VERIFIED | Carried forward. `launcher.rs` did not change; the profile tests are unchanged |
| 6 | `--off` removes only the marked line(s), from every candidate profile | VERIFIED | Carried forward. `launcher::all_profile_files` and the `--off` loop did not change |
| 7 | The line is guarded, names the installed path, and exits 0 when env.sh is missing | VERIFIED | Carried forward. `source_line` did not change |
| 8 | Setup and `--off` refuse, before any change, an env.sh whose line 1 is not the marker | VERIFIED | Carried forward. `check_ours` and its callers did not change; `a_refusal_changes_nothing` is unchanged |
| 9 | With SHELL unset or another shell, no profile is edited and the user is told to add the line | VERIFIED | Carried forward. `profile_files` did not change |
| 10 | Equal launcher, a plain `CC=clang`, and no `CCACHE_*` give no warning (injected lookup) | VERIFIED | Carried forward. The `setup::conflicts` unit tests did not change |
| 11 | Help texts, module doc and install.sh header name C/C++ | VERIFIED | Carried forward. setup.rs and `install.sh` did not change |
| 12 | Owner (Phase 6 decision): the root override is `SLICECACHE_PROJECT_ROOT` | VERIFIED | Carried forward. `a_tree_without_git_uses_the_override` is unchanged |
| 13 | A project like clang2rust: the env launcher wins over its `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` default | VERIFIED | New test, project from `guarded_project` (lines 637-652) with the guard after `project()`. Control without the env file: line 687 asserts that `find_program` found the fake ccache (`CCACHE_PROGRAM:FILEPATH=<fake>`), so the guard condition is true unless a launcher is set. With the env line sourced and the fake still first on PATH (line 698): line 700 asserts the sccache launcher entry in CMakeCache.txt; lines 716-717 assert that sccache counted exactly 3 new hits and 0 new misses for the 3 compiles of folder B (primary proof that sccache, not ccache, ran each compile); lines 718-722 assert that the fake ccache was never called in the configure and build of both folders (support) |
| 14 | A project like clang2rust: a second worktree gets hits, and the object holds no path of the first folder | VERIFIED | Same test. Folder A (`one/g`) and folder B (`other/two/g`) are at different paths. Lines 707-710: folder A gives exactly 3 misses that are all put, and no hit (`wait_until` panics after its time limit). Lines 716-717: folder B gives exactly 3 hits and 0 misses, so each compile in B is a hit. Line 730: none of `a.cpp.o` (which names its path with `__FILE__`), `b.cpp.o`, `c.cpp.o` of B holds the path of A, as written or with no symbolic link (line 725). All compile with `-g` |

**Score:** 14/14 truths verified (0 present, behavior-unverified)

**Note on truth 13 (info, not a gap):** the control at lines 682-687 asserts the guard condition, not the guard effect. It does not build the control project, and no assertion shows that the fake writes `ccache-calls` when it is the launcher. The proof that the env launcher wins is thus lines 716-717 (sccache counts a hit for each compile), with line 718 as support. A stronger control would build the control project and assert that `ccache-calls` exists. This does not change the result.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/src/setup/launcher.rs` | env text, groups, quoting, source line, profile files | VERIFIED | No change since 90a535b; carried forward |
| `crates/slicecache/src/setup/conflicts.rs` | conflict rules, `Programs`, `PathPrograms`, hash-dir check | VERIFIED | No change since 90a535b; carried forward |
| `crates/slicecache/src/setup/ccache.rs` | the ccache group | VERIFIED | No change since 90a535b; carried forward |
| `crates/slicecache/src/setup.rs` | on and off wiring | VERIFIED | No change since 90a535b; carried forward |
| `crates/slicecache/src/config.rs` | `home()`, `env_file()`, `variables()`, `config_and_store()` | VERIFIED | No change since 90a535b; carried forward |
| `crates/slicecache/tests/setup.rs` | e2e on/off, profiles, refusal, CMake, conflicts, ccache, guarded CMake in two worktrees | VERIFIED | 23 tests (one new). Additions only since 90a535b |
| `install.sh` | passes options to `setup` | VERIFIED | No change since 26b3cc3 |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| setup.rs | setup/launcher.rs | check_ours, env_text, with_group, without_group, source_line, profile_files, old_profile_files, all_profile_files, with_profile_line | WIRED (no change since 90a535b) |
| setup.rs | setup/conflicts.rs | `conflicts(&vars, &path_programs, wrapper, new_url)`, each printed as `warning:`, then the reconfigure line | WIRED (no change) |
| setup.rs | setup/ccache.rs | `ccache::url_in`, `GROUP`, `VARIABLES`, `HELPER` | WIRED (no change) |
| setup.rs | config.rs | `env_file()`, `home()`, `variables()`, `programs_folder()`, `config_and_store()` | WIRED (no change) |
| tests/setup.rs | setup.rs | source line taken from the `C/C++:` stdout line (`source_line(&machine.good_setup(..))`, line 689 of the new test) | WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| env.sh launcher value | `wrapper` | `config::programs_folder()/sccache` | yes: the CMake tests read the path back from CMakeCache.txt (new test line 700) | FLOWING |
| profile line | `source_line(env_file)` | `config::env_file()` | yes: the zsh tests run the line in a real shell | FLOWING |
| conflict warnings | `vars`, `PATH` lookup, group URL | `config::variables()`, `PathPrograms::new(PATH)`, `ccache::url_in(&new_env)` | yes: e2e tests set real variables and check the exact stderr lines | FLOWING |

### Behavioral Spot-Checks

I ran no tests (shared machine rules). The evidence for the new test is the CI log of PR #124 (run 51735978938, head 3512aa4). `git diff 3512aa4 edb1b19 -- crates` is empty, so the crate code is the same as develop edb1b19.

| Behavior | Evidence | Status |
|----------|----------|--------|
| New test on Linux | job 159935634518 (`rust`, Test step): `test a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects ... ok` | PASS |
| New test on macOS | job 159935634855 (`macos`, Test step): the same line, `ok` | PASS |
| The `ok` is a real run, not a skip | Both Test steps run `cargo test --workspace --locked` with no filter, with `CI` set and `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache` (rust.yml lines 55-57 and 118-120). On that path the test panics when cmake or ninja is missing (lines 664-668) | PASS |
| Sandbox | `Machine::command` clears the environment and sets PATH, a sandbox HOME and `SCCACHE_IDLE_TIMEOUT` only. No caller `CC`, `CXX`, `CMAKE_*` or `CCACHE_*` reaches the configure, and no real cache folder is used | PASS |
| Truths 1 to 12 | Carried forward from the second report (gate run at 90a535b: 505 passed, 0 failed). No source file changed since then | PASS |

### Probe Execution

No probes are declared for this phase, and `scripts/*/tests/probe-*.sh` is not part of it. Step 7c does not apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CSET-01 | 07-01, 07-02 | setup writes the env file with both launcher variables to the linked sccache, and prints the source line | SATISFIED | Truths 1, 4, 5, 7, 13 |
| CSET-02 | 07-01, 07-02 | `--off` removes what setup wrote for C/C++, keeps sccache, and an old tree still builds | SATISFIED | Truths 2, 6, 8 |
| CSET-03 | 07-02 | warnings for CC, CXX, CCACHE_* or another launcher, and the reconfigure note | SATISFIED | Truths 3, 10 |

All three IDs are in REQUIREMENTS.md (`[x]`, Phase 7, Complete). REQUIREMENTS.md maps no other ID to Phase 7, so there are no orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `crates/slicecache/tests/setup.rs` | 681-687 | The control asserts the guard condition only (comment says "the test can see the guard fire") | Info | The result of truth 13 rests on lines 716-718, see the note above |

The new lines have no `TBD`, `FIXME`, `XXX`, `TODO`, `HACK`, `todo!` or `unimplemented!`.

### Human Verification Required

None. The manual check of the second report (a guarded CMake project in two worktrees) is now an automated test that ran on Linux and macOS CI.

### Gaps Summary

No gaps. The three success criteria hold on develop edb1b19. Truths 13 and 14 were the open items of the second report. The new e2e test now covers them: with the env file sourced, a CMake project with the clang2rust guard uses the installed sccache and never calls ccache, each compile in the second worktree is a hit, and no object of the second worktree holds the path of the first. The test passed on Linux and macOS CI, where the skip path panics.

---

_Verified: 2026-12-25T06:15:07Z_
_Verifier: Claude (gsd-verifier)_
