---
phase: 06-c-c-through-the-linked-sccache
verified: 2026-12-22T03:50:17Z
status: human_needed
score: 11/11 must-haves verified
covered_files:
  - ".github/workflows/rust.yml"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-01-PLAN.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-01-SUMMARY.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-02-PLAN.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-02-SUMMARY.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-03-PLAN.md"
  - ".planning/phases/06-c-c-through-the-linked-sccache/06-03-SUMMARY.md"
  - "crates/slicecache/src/cpp_paths.rs"
  - "crates/slicecache/src/lib.rs"
  - "crates/slicecache/src/sccache_main.rs"
  - "crates/slicecache/tests/common/cpp.rs"
  - "crates/slicecache/tests/common/mod.rs"
  - "crates/slicecache/tests/cpp.rs"
  - "third_party/sccache/src/commands.rs"
  - "third_party/sccache/src/compiler/c.rs"
  - "third_party/sccache/src/compiler/compile_hook.rs"
  - "third_party/sccache/src/compiler/mod.rs"
  - "third_party/sccache/src/lib.rs"
covered_digest: "v4:sha256:e1f03593ed9106142314435e049b1926f6964fe92628bb3ec723525ea95fab14"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "Open the PR for feature/v1.1-phases-6-7 (or push it so the rust workflow runs) and check that the ubuntu job is green, with SLICECACHE_TEST_REQUIRE_TOOLS=ninja, in particular tests/cpp.rs"
    expected: "All 14 tests of tests/cpp.rs pass on Linux with real GCC as cc (and clang): hits from a second clone, no path of clone one in objects (DW_AT_comp_dir included), two-spelling test through the sandbox symlink, ninja -n / make -q clean"
    why_human: "All local runs are on macOS, where gcc is Apple clang 21. No CI run exists for this branch (gh run list is empty for it). SC2 and CPP-01 name gcc; GCC's handling of -ffile-prefix-map, PWD and DW_AT_comp_dir has never been executed."
---

# Phase 6: C/C++ Through the Linked sccache Verification Report

**Phase Goal:** A C or C++ compile through the linked sccache is stored in slicecache, and a second clone in another folder gets it from the cache, with objects that hold no path of the first clone and with correct dependency files. Each test for this work uses its own store, config, socket and sccache folder.
**Verified:** 2026-12-22T03:50:17Z
**Status:** human_needed (one item: Linux/GCC CI run)
**Re-verification:** No — initial verification

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1/HARN-01/HARN-02: each Phase 6 C/C++ and ccache test uses its own store, `SLICECACHE_CONFIG`, socket, `SCCACHE_DIR`, the linked `sccache`; no port 4226, user config or `~/Library/Caches`; teardown stops server and ccache helpers | ✓ VERIFIED | `tests/common/cpp.rs` `CppSandbox::command` uses `env_clear()` and only sandbox paths (HOME, XDG_*, SLICECACHE_STORE/CONFIG, SCCACHE_DIR/CONF, TMPDIR); binary is `env!("CARGO_BIN_EXE_sccache")`. `a_compile_never_reaches_another_sccache` (sets SCCACHE_SERVER_PORT=4226 and a foreign UDS; asserts stats name the sandbox store, foreign socket and `sccache-dir` never created) passes. `teardown_leaves_nothing_listening` asserts server socket and store socket accept before and refuse after `stop()`, and the store lock is free: passes. `ccache_stays_in_the_sandbox` ran for real (local ccache 4.14.3 has `--stop-storage-helpers`, so no skip) and asserts the helper stop succeeded. |
| 2 | SC2/CPP-01: `sccache cc ...` is stored in slicecache and a second compile of the same input is a hit in `--show-stats` | ✓ VERIFIED | `the_same_input_twice_is_a_hit` (cc, c++, clang, gcc on PATH) passes with `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache,clang,gcc`. Spot-check: `--show-stats` shows `Cache hits 1`, `Cache hits (C/C++) 1`, `Cache location slicecache: <sandbox>/store`. GCC proper never run: see Human Verification. |
| 3 | SC3/CPP-02/CPP-04: second clone gets compiles from cache with in-tree and out-of-tree build folders; basedir is the project root; `.git`-less tree with the override gives the same result | ✓ VERIFIED | Tests `a_second_clone_gets_a_c_file_that_names_its_path` (cwd = root), `make_finds_no_work...` (in tree), `an_out_of_tree_build_beside_the_clone_is_shared`, `ninja_finds_no_work...` (out of tree), `a_tree_without_git_uses_the_override` pass. Root rule in `cpp_paths.rs` `root()` (override → nearest `.git` above source → cwd). Nested `<root>/build` cwd (CMake `-B build`) has no integration test; verified by my sandboxed spot-check: hit, object holds `./src/w.c` and `./build`, no path of either clone. |
| 4 | SC4/CPP-03: objects, `__FILE__`, debug info hold root-relative paths and no path of clone one, also with two spellings | ✓ VERIFIED | `cpp_paths.rs` adds `-ffile-prefix-map=<logical>=.` and `=<real>=.` per root (and for a cwd outside the root), and the same spellings into `SCCACHE_BASEDIRS`. `a_root_with_two_spellings_is_shared` (clone one via sandbox symlink with `PWD` in link spelling; clone two in real spelling) asserts no spelling of either clone in `w.o`/`v.o` of both clones and `./src/w.c` present: passes. Byte search replaces `strings -a` (CONTEXT decision). |
| 5 | SC5/CPP-05: after a hit from another folder `ninja -n` and `make -q` report no work | ✓ VERIFIED | `ninja_finds_no_work_after_a_hit_from_another_clone` (`deps = gcc`, `ninja -n` says "no work to do", `ninja -t deps` names clone two's header, nothing of clone one) and `make_finds_no_work_after_a_hit_from_another_clone` (`make -q all` exits 0; `.d` files hold nothing of clone one) pass. Mechanism confirmed in fork `compiler.rs:720`: with local preprocessing the cached `"d"` output is not extracted on a hit. |
| 6 | Path text the map does not cover (`-D` string, generated header) keeps the key per folder | ✓ VERIFIED | Fork `c.rs` `holds_basedir` (empties basedirs and drops `preprocessor_key`) wired in `generate_hash_key`; `a_path_in_a_define_or_header_keeps_the_key_per_folder` passes (1 hit for plain.c, 3 misses, objects name only clone two). |
| 7 | A user-set `SCCACHE_BASEDIRS` (also empty) switches the rule off | ✓ VERIFIED | `sccache_main.rs` captures `user_basedirs` before `share_between_folders`; `decide()` returns no change; `a_user_basedir_switches_the_rule_off` (unit and integration) pass. |
| 8 | No `.git`, no override, source outside cwd: second folder misses, object names only its own folder | ✓ VERIFIED | `per_folder()` sets empty basedir and `SCCACHE_C_CUSTOM_CACHE_BUSTER`; `a_tree_without_git_or_override_is_kept_per_folder` (incl. buster-only `plain.c` case) passes. |
| 9 | Non-C-family lines get an empty `SCCACHE_BASEDIRS`; rustc lines unchanged | ✓ VERIFIED | `c_family_input`, `is_rustc`; unit tests `other_lines_get_no_basedir_and_no_map`, `rustc_lines_do_not_change` pass (24/24 cpp_paths unit tests). |
| 10 | Direct mode stays off with slicecache storage | ✓ VERIFIED | `direct_mode_stays_off` (SCCACHE_DIRECT=true, make and ninja flows, `direct_cache_hits` = 0, no work after) passes. |
| 11 | Rust builds unchanged (tests/sccache.rs unedited and green); fork commits pushed | ✓ VERIFIED | `git diff 58ffb45 -- crates/slicecache/tests/sccache.rs` empty; full `--test sccache` run: 34 passed. Fork HEAD `f9267824` = gitlink, contained in `origin/slicecache-linked`. |

**Score:** 11/11 truths verified (0 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache/src/compiler/compile_hook.rs` | `CompileHook` trait, `NoHook` | ✓ VERIFIED | 39 lines, re-exported in fork `lib.rs` |
| `third_party/sccache/src/lib.rs` | `main_with_hooks`; `main_with_storage` passes `NoHook` | ✓ VERIFIED | |
| `third_party/sccache/src/commands.rs` | hook called after D-10 remap in `Command::Compile` | ✓ VERIFIED | `hook.before_compile(&exe, &mut cmdline, &mut env_vars, &cwd)` |
| `third_party/sccache/src/compiler/c.rs` | `holds_basedir` check | ✓ VERIFIED | plus 2 unit tests |
| `crates/slicecache/src/cpp_paths.rs` | full rule, `FsProbe`, `CppPaths` hook | ✓ VERIFIED | 791 lines, 24 unit tests |
| `crates/slicecache/src/sccache_main.rs` | builds `CppPaths::new(RealFs, user_basedirs, PWD)` and calls `main_with_hooks` | ✓ VERIFIED | |
| `crates/slicecache/tests/common/cpp.rs` | `CppSandbox` isolation, `require_tool`, teardown | ✓ VERIFIED | |
| `crates/slicecache/tests/cpp.rs` | end-to-end tests | ✓ VERIFIED | 14 tests, all pass |
| `.github/workflows/rust.yml` | ninja installed, `SLICECACHE_TEST_REQUIRE_TOOLS=ninja` | ✓ VERIFIED | both jobs; never run on this branch yet |

`verify.artifacts`: 06-01 5/5, 06-02 3/3, 06-03 2/2 (exit 0).

### Key Link Verification

`verify.key-links`: 06-01 3/3, 06-02 2/2, 06-03 2/2 (exit 0). Manually confirmed: `sccache_main` → `main_with_hooks` → `run_command(.., hook)` → `before_compile`; `CppPaths` writes `SCCACHE_BASEDIRS`/`SCCACHE_C_CUSTOM_CACHE_BUSTER` into the compile's `env_vars`, which the server reads per compile (proved end to end by the sharing and per-folder tests).

### Data-Flow Trace (Level 4)

Not applicable (no rendered UI data). The data path (compile → hook → server key → slicecache store → hit in clone two) is exercised end to end by the integration tests.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| C/C++ integration tests, all tools required | `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache,clang,gcc cargo test -p slicecache --test cpp` | 14 passed | ✓ PASS |
| Path-rule unit tests | `cargo test -p slicecache --lib cpp_paths` | 24 passed | ✓ PASS |
| Rust regression | `cargo test -p slicecache --test sccache` | 34 passed (see note) | ✓ PASS |
| Nested `<root>/build` cwd, two clones | sandboxed `env -i` run of the built linked `sccache`, then `--show-stats`, `--stop-server` | `Cache hits 1`, object holds `./src/w.c` and `./build`, 0 matches of either clone path | ✓ PASS |

Note: a first run of `--test sccache` while 3 other `cargo test` jobs ran on the machine had 4 failures (`the_server_of_another_sccache_is_never_used`, `wrong_settings_do_not_stop_a_build`, `a_crate_that_reads_its_folder_compiles_again_in_another_folder`, `a_crate_that_uses_a_proc_macro_with_an_out_dir_is_shared`). They passed serially, and the full binary passed 34/34 in parallel on rerun. The hook returns no change for rustc lines, and the 06-03 SUMMARY records a similar load flake. Classified as load-dependent timing in the Phase 5 harness, not a phase 6 regression.

### Probe Execution

No probes declared; none under `scripts/*/tests/probe-*.sh` apply. Skipped.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| HARN-01 | 06-01 | Own store, config, socket, SCCACHE_DIR, linked sccache; no 4226, user config, ~/Library/Caches | ✓ SATISFIED | Truth 1 |
| HARN-02 | 06-01 | Teardown stops sccache server and ccache helpers | ✓ SATISFIED | Truth 1 |
| CPP-01 | 06-01 | `sccache cc` stored, second compile a hit (clang or gcc) | ✓ SATISFIED (clang); GCC needs CI | Truth 2 |
| CPP-02 | 06-02 | Project root as basedir, override for no `.git` | ✓ SATISFIED | Truths 3, 8 |
| CPP-03 | 06-02, 06-03 | `-ffile-prefix-map` for both spellings | ✓ SATISFIED | Truths 4, 6 |
| CPP-04 | 06-02, 06-03 | Second clone hits in/out of tree, no path of clone one | ✓ SATISFIED | Truths 3, 4 |
| CPP-05 | 06-03 | `ninja -n`/`make -q` no work after a hit | ✓ SATISFIED | Truth 5 |

No orphaned requirements. REQUIREMENTS.md still says "Pending", which the task expects (it must not be edited here).

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (all modified files) | - | TBD/FIXME/XXX/TODO/HACK | none found | - |
| `crates/slicecache/tests/setup.rs` | 357 | Phase 7 test `cmake_uses_the_launcher_and_a_rebuild_gets_hits` compiles C/C++ through its own `Machine` harness (`env_clear`, sandbox `HOME`, `SCCACHE_IDLE_TIMEOUT=60`), not `CppSandbox`; it does not set `SLICECACHE_CONFIG`, `SCCACHE_DIR` or `SCCACHE_CONF` explicitly (they fall under the sandbox `HOME`), and teardown relies on `stop_server` plus the idle timeout | ⚠️ Warning | Phase 7 scope. SC1 wording "each C/C++ test" is fully met only by Phase 6 tests; the Phase 7 verifier should judge this harness |
| test run (Phase 5 `Project` harness) | - | a server (`slc-3SQIjr`) left running after the failed `the_server_of_another_sccache_is_never_used` run | ℹ️ Info | Comes from the Phase 5 `tests/sccache.rs` harness on a failure path, not `CppSandbox`; not HARN-02 evidence. I stopped it. |

### Human Verification Required

### 1. Linux CI with real GCC

**Test:** Run the rust workflow for this branch (open the PR to `develop`) and check the ubuntu job.
**Expected:** All of `tests/cpp.rs` passes with GCC as `cc`, including the two-spelling test and the ninja/make no-work tests.
**Why human:** Every local run is on macOS (gcc is Apple clang). No CI run exists for `feature/v1.1-phases-6-7` or `feature/v1.1-phase-06`. GCC's `-ffile-prefix-map`, `PWD` and `DW_AT_comp_dir` behavior has never been executed.

### Gaps Summary

No gaps. The goal is met in the codebase on macOS/clang. One item is still open: the Linux/GCC CI run that SC2 implies.

---

_Verified: 2026-12-22T03:50:17Z_
_Verifier: Claude (gsd-verifier)_
