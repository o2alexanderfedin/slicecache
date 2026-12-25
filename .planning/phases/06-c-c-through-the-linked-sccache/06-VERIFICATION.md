---
phase: 06-c-c-through-the-linked-sccache
verified: 2026-12-25T15:41:19Z
verified_head: 97a8722
status: passed
score: 11/11 must-haves verified
covered_files:
  - ".github/workflows/rust.yml"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-01-PLAN.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-01-SUMMARY.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-02-PLAN.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-02-SUMMARY.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-03-PLAN.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-03-SUMMARY.md"
  - "crates/slicecache/src/compiler_version.rs"
  - "crates/slicecache/src/config.rs"
  - "crates/slicecache/src/cpp_paths.rs"
  - "crates/slicecache/src/late_cache.rs"
  - "crates/slicecache/src/lib.rs"
  - "crates/slicecache/src/sccache_main.rs"
  - "crates/slicecache/tests/common/cpp.rs"
  - "crates/slicecache/tests/common/mod.rs"
  - "crates/slicecache/tests/cpp.rs"
  - "crates/slicecache/tests/cpp_faults.rs"
  - "crates/slicecache/tests/sccache.rs"
  - "third_party/sccache/src/commands.rs"
  - "third_party/sccache/src/compiler/c.rs"
  - "third_party/sccache/src/compiler/compile_hook.rs"
  - "third_party/sccache/src/compiler/compiler.rs"
  - "third_party/sccache/src/compiler/mod.rs"
  - "third_party/sccache/src/compiler/path_defines.rs"
  - "third_party/sccache/src/lib.rs"
  - "third_party/sccache/src/server.rs"
covered_digest: "v4:sha256:0135bdbb7e7f3c8b892a7d1382aeb641e2f4967697a9100a02281bc0ee879f64"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: passed
  previous_score: 11/11
  gaps_closed: []
  gaps_remaining: []
  regressions: []
---

# Phase 6: C/C++ Through the Linked sccache Verification Report

**Phase Goal:** A C or C++ compile through the linked sccache is stored in slicecache, and a second clone in another folder gets it from the cache, with objects that hold no path of the first clone and with correct dependency files. Each test for this work uses its own store, config, socket and sccache folder.
**Verified:** 2026-12-25T15:41:19Z (delta at 97a8722; full check 2026-12-25T15:27:19Z at df2aebd)
**Code HEAD:** 97a8722 for the delta below; df2aebd for the full check (worktree `final-reverify`). Fork submodule `third_party/sccache` at 2c5d2d4d (its checkout in this worktree is at that commit).
**Status:** passed
**Re-verification:** Yes. The last report (passed, 11/11, edb1b19) went stale because covered files changed in PRs #126 to #133. It had no `gaps:`, so all 11 truths were checked again in full at this HEAD.

## Delta re-verification at 97a8722 (2026-12-25)

**Changes.** `git diff --stat 5e7097e 97a8722` (5e7097e committed the full-check reports at df2aebd): `crates/slicecache/tests/cpp.rs` +40, `docs/cpp.md` 2 lines, `docs/measurements/cmake-front.md` 2 lines. No source file, script or row file changed.

- `tests/cpp.rs` (covered): new test `a_path_define_in_an_extra_root_that_reaches_the_object_stays_per_folder`. Two clones each have a dependency folder outside the project, given in `SLICECACHE_EXTRA_ROOTS`. Both compile with `-DDEP="<dep>/data"`: `g3.c` with `-g3` (the macro reaches the debug info) and `control.c` with `-g`. The second clone must get exactly 1 hit (the control), and no object of the second clone may name a path of the first clone.
- `docs/cpp.md` (not covered by phase 6): the extra-root root sentence now says that the working folder wins when it holds the source. This agrees with `root()` in `cpp_paths.rs` (lines 364-366 check the cwd before the extra roots). The fault-test list names the two socket-folder tests of `cpp_faults.rs`.

**Run here.** `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 cargo test -p slicecache --locked --test cpp -- extra_root` on macOS (Apple clang): `a_path_define_in_an_extra_root_that_reaches_the_object_stays_per_folder ... ok`, `an_extra_root_shares_a_dependency_at_another_path ... ok`; 2 passed, 0 failed. This is the first run evidence for the new test; it is not yet in CI. The test can fail: if the extra root were not a basedir, the `-D` value would hold the full dependency path, the control would miss too, and `hits` would be 0, not 1.

**Effect.** Truth 6 now also has an end-to-end test for an extra root (it was "code read" before). No other truth changes. Fork files: `git -C third_party/sccache status --porcelain` is still empty.

## What changed since the last report (edb1b19..df2aebd)

Phase 6 files that changed (`git diff edb1b19 df2aebd`):

- `cpp_paths.rs` (e579906): new opt-in variable `SLICECACHE_EXTRA_ROOTS`. Each folder in it (`:` between them) gets two `-ffile-prefix-map` entries and two basedirs, as the project root does, unless the root holds it. An entry that is not absolute, is `/`, cannot be resolved, or holds `:` or `=` is skipped (`extra_roots()`, `spellings()`). When no root is found in steps 1 to 4, an extra root that holds the source becomes the root (`root()`, last branch). Two new unit tests.
- `config.rs`: `own_real_folder()` (shared check of a socket folder: a real folder, not a link, owned by this user), and `SLICECACHE_EXTRA_ROOTS` in `NOT_FOR_THE_SERVER`.
- `sccache_main.rs`: `own_private_dir()` now calls `config::own_real_folder()`. Same rule as before (`is_dir` on `symlink_metadata`, and the uid check).
- `tests/cpp.rs`: new e2e test `an_extra_root_shares_a_dependency_at_another_path`.
- `06-0x-SUMMARY.md`: frontmatter only (`requirements-completed`).
- No change to the fork (`git diff edb1b19 df2aebd -- third_party` is empty), `rust.yml`, `late_cache.rs`, `compiler_version.rs`, `lib.rs`, `tests/common`, `tests/cpp_faults.rs`, `tests/sccache.rs`.

**Effect on the must-haves.** `SLICECACHE_EXTRA_ROOTS` widens sharing, but only when the user sets it. I read the hook order at HEAD (`cpp_paths.rs` `decide()`, lines 404-464):

1. `self.user_basedirs || is_rustc(...)` is still the first check, so a user `SCCACHE_BASEDIRS` (also empty) still switches the rule off (truth 7), and rustc lines do not change (truth 9).
2. Non-C-family lines and lines with a user map still get no basedir (truth 9).
3. A compiler that is not GCC or Clang by name still goes to `per_folder` before `extra_roots()` is read (truth 8).
4. With the variable unset, `extra_roots()` returns an empty list. Then `root()` is the same as before (its new last branch searches an empty list and gives `None`), and no extra folder is added to the maps. So the no-root path (truth 8) is unchanged.
5. The version probe filter still comes last, and "no" still goes to `per_folder`.

With the variable set, an extra folder is treated as a basedir. So the fork rule K (path text) sees it as it sees the root, and a `-D` path into it that reaches the object stays per folder, as for the root (truth 6). The new e2e test checks that, with the setting, the object of clone two names no path of clone one and no path of its own dependency folder (truth 4).

## Evidence scope

1. **Test run.** I did not run cargo. The worktree's code is the same as develop d857c5e for all code: `git diff --stat d857c5e df2aebd -- . ':!.planning'` shows only `docs/measurements/cmake-front.md` and two measurement JSONL files. CI run 51772751526 on develop d857c5e ended `success` on all three jobs:
   - `rust` (Linux, job 160053796361): 512 passed, 0 failed, 1 ignored; no `FAILED` or `panicked` line. `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`, so the tests that need ninja and ccache cannot skip.
   - `macos` (job 160053796171): 513 passed, 0 failed, 1 ignored; no `FAILED` or `panicked` line; same `SLICECACHE_TEST_REQUIRE_TOOLS`.
   - `sccache fork` (job 160053796439): the submodule was checked out at 2c5d2d4d, then `789 passed; 0 failed`.
2. **Per-test check.** I looked up in both logs each test that a truth below cites. Each one is `ok` one time on Linux and one time on macOS. This includes `a_compile_never_reaches_another_sccache` (port 4226; CI only).
3. **Fork pin.** `git ls-tree HEAD third_party/sccache` gives 2c5d2d4d, and `git -C third_party/sccache rev-parse HEAD` gives the same. `git submodule status` prints a `-` mark in this worktree (the submodule is not registered in this worktree's config), but the files are there and at the pinned commit, and `git -C third_party/sccache status --porcelain` prints nothing (no local change), so the fingerprint is over the files of 2c5d2d4d.
4. **Sandbox.** `CppSandbox::command` starts from `env_clear()`, sets `HOME` to the sandbox and no `XDG_STATE_HOME`, so the compiler answer files of `compiler_version.rs` stay in the sandbox.
5. **`verify.artifacts`:** 06-01 5/5, 06-02 3/3, 06-03 2/2 (exit 0). **`verify.key-links`:** 06-01 3/3, 06-02 2/2, 06-03 2/2 (exit 0). The PLANs have no `<human-check>` block and no `prohibitions:` block.

## Goal Achievement

### Observable Truths

ROADMAP SC1 to SC5 come first, then the PLAN truths that add to them.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1 / HARN-01 / HARN-02: each C/C++ and ccache test has its own store, `SLICECACHE_CONFIG`, socket, `SCCACHE_DIR` and the linked `sccache`; no port 4226, user config or `~/Library/Caches`; teardown stops the server and ccache helpers | ✓ VERIFIED | `teardown_leaves_nothing_listening`, `ccache_stays_in_the_sandbox`, `the_lock_is_free_after_its_give_back_while_a_child_starts` and `a_compile_never_reaches_another_sccache` ok on Linux and macOS (run 51772751526). The socket paths of the tests come from the crate (`slicecache::sccache_socket`, `crsh_socket`). |
| 2 | SC2 / CPP-01: `sccache cc ...` is stored, and a second compile of the same input is a hit | ✓ VERIFIED | `the_same_input_twice_is_a_hit` ok on both OSes. |
| 3 | SC3 / CPP-02 / CPP-04: a second clone hits with in-tree and out-of-tree build folders; the basedir is the project root; a tree with no `.git` and the override gives the same | ✓ VERIFIED | `a_second_clone_gets_a_c_file_that_names_its_path`, `an_out_of_tree_build_beside_the_clone_is_shared`, `a_tree_without_git_uses_the_override`, `a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it` ok on both OSes (GCC on Linux, clang on macOS; each goes through the version probe). |
| 4 | SC4 / CPP-03: objects, `__FILE__` and debug info hold root-relative paths and no path of clone one, also with two spellings of the root | ✓ VERIFIED | `a_root_with_two_spellings_is_shared`, the link-out test, `an_unused_path_define_is_shared_and_equals_a_build_without_the_cache` ok. Units `a_new_gcc_gets_the_map_and_is_probed_one_time`, `the_kind_and_version_come_from_the_version_text`, `the_floors_decide` ok. New: `an_extra_root_shares_a_dependency_at_another_path` ok; the object of clone two names no path of clone one and no path of its dependency folder (`tests/cpp.rs` lines 386-387). |
| 5 | SC5 / CPP-05: after a hit from another folder, `ninja -n` and `make -q` report no work | ✓ VERIFIED | `ninja_finds_no_work_after_a_hit_from_another_clone`, `make_finds_no_work_after_a_hit_from_another_clone` ok on both OSes. |
| 6 | Path text that the map does not cover (`-D` string, generated header) keeps the key per folder | ✓ VERIFIED | `a_path_in_a_define_or_header_keeps_the_key_per_folder`, `a_path_define_that_reaches_the_object_stays_per_folder` ok; fork unit `direct_mode_does_not_share_a_path_define_that_reaches_the_object` in the 789 of the fork job. End to end for an extra root: `a_path_define_in_an_extra_root_that_reaches_the_object_stays_per_folder` ok (run here at 97a8722). An extra root is put in `SCCACHE_BASEDIRS`; the fork reads the basedirs from the compile environment (`c.rs` line 445, `compile_basedirs(&env_vars, ...)`) and gives them to `holds_basedir` and rule K (lines 700-722), so a path into an extra root is treated as a path into the root (code read). |
| 7 | A user-set `SCCACHE_BASEDIRS` (also empty) switches the rule off | ✓ VERIFIED | The check is still first in `decide()` (line 411). Unit and e2e `a_user_basedir_switches_the_rule_off` ok on both OSes. |
| 8 | No `.git` and no override: the second folder misses; a compiler that is not GCC/Clang, or is too old, gets a key per folder | ✓ VERIFIED | `a_tree_without_git_or_override_is_kept_per_folder`, `another_compiler_gets_no_map_and_a_key_per_folder`, `a_cwd_of_slash_gives_a_key_per_folder`, `a_gcc_older_than_8_gets_no_map_and_its_compile_works`, `a_slow_compiler_is_no_and_its_answer_is_not_kept`, `a_program_that_is_not_found_is_no` ok. With `SLICECACHE_EXTRA_ROOTS` unset, `root()` gives the same result as before (code read, item 4 above). |
| 9 | Non-C-family lines get an empty `SCCACHE_BASEDIRS`; rustc lines do not change (also with an `@argfile`) | ✓ VERIFIED | `other_lines_get_no_basedir_and_no_map`, `rustc_lines_do_not_change`, `rustc_with_an_argument_file_does_not_change` ok. |
| 10 | Direct mode stays off with slicecache storage | ✓ VERIFIED | `direct_mode_stays_off` ok on both OSes; fork job 789 passed (includes the four cases of the `AsWritten` direct-mode test). |
| 11 | Rust builds do not change; fork commits are pushed | ✓ VERIFIED | `tests/sccache.rs` passed in both jobs (file not changed since edb1b19); fork 2c5d2d4d checked out by the CI fork job from the remote. |

**Score:** 11/11 truths verified (0 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache/src/compiler/compile_hook.rs` | `CompileHook` trait, `NoHook` | ✓ VERIFIED | unchanged since edb1b19 |
| `third_party/sccache/src/lib.rs` | `main_with_hooks` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/commands.rs` | hook called in `Command::Compile` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/compiler/c.rs` | `holds_basedir`, rule K, direct-mode guard | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/compiler/path_defines.rs` | rule K | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/server.rs` | bind before storage | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/cpp_paths.rs` | full root and map rule, `CppPaths` hook | ✓ VERIFIED | adds `SLICECACHE_EXTRA_ROOTS` (opt-in); order of checks kept |
| `crates/slicecache/src/compiler_version.rs` | version floor for the map | ✓ VERIFIED | unchanged; used by `sccache_main.rs` and `cpp_paths.rs` |
| `crates/slicecache/src/late_cache.rs` | put waits for open; `Counted` | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/sccache_main.rs` | `CppPaths` into `main_with_hooks`; socket folder check | ✓ VERIFIED | check moved to `config::own_real_folder()`, same rule |
| `crates/slicecache/src/config.rs` | socket names, folder check | ✓ VERIFIED | `own_real_folder()` used by `sccache_main.rs` and the ccache helper |
| `crates/slicecache/tests/common/cpp.rs` | `CppSandbox`, teardown | ✓ VERIFIED | unchanged |
| `crates/slicecache/tests/cpp.rs` | end-to-end tests | ✓ VERIFIED | one new test (extra root) |
| `.github/workflows/rust.yml` | ninja and ccache required; fork job | ✓ VERIFIED | unchanged since edb1b19 |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| `sccache_main.rs` | `cpp_paths::CppPaths` | `CppPaths::new(RealFs, ProbedCompilers, ...)` into `main_with_hooks` | ✓ WIRED | unchanged |
| `cpp_paths.rs` `decide()` | `extra_roots()` / `root()` | `let extras = self.extra_roots(env_vars)` before `root(..., &extras)` | ✓ WIRED | e2e test proves the hit with the setting and the miss without it |
| `cpp_paths.rs` | `compiler_version::ProbedCompilers` | `self.compilers.takes_prefix_map(...)` last | ✓ WIRED | "no" goes to `per_folder` |
| `sccache_main.rs` `own_private_dir()` | `config::own_real_folder()` | direct call | ✓ WIRED | `cpp_faults.rs` socket-folder tests ok in both jobs |
| fork `c.rs` | `path_defines::decide` / `as_written_before_text` | key and direct-mode decision | ✓ WIRED | fork job 789 passed |

### Data-Flow Trace (Level 4)

Not applicable (no rendered UI). The path compile, hook, key, store, hit in clone two is run end to end by `tests/cpp.rs`, which reads the object bytes of clone two.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Workspace tests, Linux | CI run 51772751526, job `rust` (code equal to HEAD) | 512 passed, 0 failed, 1 ignored | ✓ PASS |
| Workspace tests, macOS | same run, job `macos` | 513 passed, 0 failed, 1 ignored | ✓ PASS |
| Fork unit tests | same run, job `sccache fork` | 789 passed, 0 failed | ✓ PASS |
| Extra root, end to end | `an_extra_root_shares_a_dependency_at_another_path` in both jobs | ok | ✓ PASS |
| Local cargo | not run: CI covers the same code, and the run rules ask for only the tests needed | - | ? SKIP |

### Probe Execution

No probes declared; none apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| HARN-01 | 06-01 | Own store, config, socket, SCCACHE_DIR, linked sccache | ✓ SATISFIED | Truth 1 |
| HARN-02 | 06-01 | Teardown stops the sccache server and ccache helpers | ✓ SATISFIED | Truth 1 |
| CPP-01 | 06-01 | `sccache cc` stored, second compile a hit | ✓ SATISFIED | Truth 2 |
| CPP-02 | 06-02 | Project root as basedir, override for no `.git` | ✓ SATISFIED | Truths 3, 8 |
| CPP-03 | 06-02, 06-03 | `-ffile-prefix-map` for both spellings | ✓ SATISFIED | Truths 4, 6 (GCC 8, Clang 10, Apple clang 13 and newer) |
| CPP-04 | 06-02, 06-03 | Second clone hits in and out of tree, no path of clone one | ✓ SATISFIED | Truths 3, 4, 6 |
| CPP-05 | 06-03 | `ninja -n` / `make -q` no work after a hit | ✓ SATISFIED | Truth 5 |

The new `requirements-completed` fields of the three SUMMARYs agree with the plan frontmatter. REQUIREMENTS.md maps no other ID to Phase 6.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| changed files of this delta | - | TBD/FIXME/XXX/TODO/HACK | none | No marker found. |
| `cpp_paths.rs` `decide()` | 426-432 | An extra root that holds the project root (for example `$HOME`) is not dropped; it adds maps of its own | ℹ️ Info | Opt-in only. The longer spelling (the root) comes later in the map list, so files in the root keep root-relative paths. Not a phase 6 truth. |
| `compiler_version.rs` | - | A probe that times out (10 s) gives a key per folder for that compile | ℹ️ Info | A miss only, never a wrong hit. |

### Human Verification Required

None.

### Gaps Summary

No gaps. Since edb1b19, the only product change in phase 6 files is the opt-in `SLICECACHE_EXTRA_ROOTS` (and a shared helper for the socket folder check). With the variable unset, the rule is the same as before; with it set, an e2e test shows the hit and that no path of clone one reaches the object. All 11 truths and all 7 requirement IDs hold at df2aebd, with CI evidence on Linux, macOS and the fork for the same code.

---

_Verified: 2026-12-25T15:41:19Z (delta at 97a8722); full check 2026-12-25T15:27:19Z at df2aebd_
_Verifier: Claude (gsd-verifier)_
