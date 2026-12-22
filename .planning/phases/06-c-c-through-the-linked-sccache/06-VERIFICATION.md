---
phase: 06-c-c-through-the-linked-sccache
verified: 2026-12-22T06:14:34Z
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
  - "crates/slicecache/src/cpp_paths.rs"
  - "crates/slicecache/src/late_cache.rs"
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
  - "third_party/sccache/src/server.rs"
covered_digest: "v4:sha256:0d950072a3a0b65dc635a3af4dc4fa90cb1eb3f9435f3c68a3c50889fa68f627"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: passed
  previous_score: 11/11
  gaps_closed:
    - "Warning 'write errors under load' from the last report: fixed by the merge of bugfix/put-errors-under-load (32bbce2, 2c91859, fork f050927d); 3 copies of the cpp test binary at once, 2 rounds, 6/6 runs 17 passed here"
  gaps_remaining: []
  regressions: []
---

# Phase 6: C/C++ Through the Linked sccache Verification Report

**Phase Goal:** A C or C++ compile through the linked sccache is stored in slicecache, and a second clone in another folder gets it from the cache, with objects that hold no path of the first clone and with correct dependency files. Each test for this work uses its own store, config, socket and sccache folder.
**Verified:** 2026-12-22T06:14:34Z
**Status:** passed
**Re-verification:** Yes. The last report (6eaa6e9) was for tree f8014de. HEAD is now 200e4e2, which merges `bugfix/put-errors-under-load`. The last report had no `gaps:`, so all 11 truths were checked again on HEAD.

## What changed since the last report (f8014de..200e4e2)

- `crates/slicecache/src/late_cache.rs`: a put waits while the store open runs, up to `OPEN_LIMIT` (60 s) after the server start. Gets and stats keep the 5-s patience. 3 new unit tests.
- Fork `third_party/sccache` 726519cc -> f050927d (`src/server.rs`): the server binds its socket before it makes the storage, so a server that loses the bind never opens the store. f050927d is in `origin/slicecache-linked`.
- `crates/slicecache/tests/cpp.rs`: 2 new tests, `a_parallel_build_from_a_cold_start_stores_each_entry` and `a_server_that_loses_the_socket_never_opens_the_store` (15 -> 17 tests).
- `setup/launcher.rs`, `tests/setup.rs`: phase 7 only.
- `cpp_paths.rs`, fork `c.rs`, `commands.rs`, `compile_hook.rs`, `lib.rs`, `sccache_main.rs`, `tests/common/cpp.rs`, `rust.yml`: no change.

**Evidence scope note:** the gate log `fix67/test2.log` (20:41, `tests/cpp.rs` 15 passed) and CI run 50974256667 are for f8014de, before this merge. They are not used as evidence for HEAD. The evidence below comes from runs on 200e4e2: local runs in this verification, and PR #55 CI run 50986575433 (head 200e4e2).

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1/HARN-01/HARN-02: own store, `SLICECACHE_CONFIG`, socket, `SCCACHE_DIR`, linked `sccache`; no port 4226, user config or `~/Library/Caches`; teardown stops server and ccache helpers | ✓ VERIFIED | `CppSandbox` (`tests/common/cpp.rs`) has no change. `a_compile_never_reaches_another_sccache`, `teardown_leaves_nothing_listening`, `ccache_stays_in_the_sandbox` pass locally (`SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache,clang,gcc`) and in the CI run on HEAD (macOS job requires ccache). After 1 normal run and 6 load runs, no process of the test build is left (`pgrep -fl target-verify-06`: none). |
| 2 | SC2/CPP-01: `sccache cc ...` (clang or gcc) stored, second compile a hit in `--show-stats` | ✓ VERIFIED | `the_same_input_twice_is_a_hit` passes locally (Apple clang) and on the ubuntu-26.04 job of run 50986575433 (job 157406887800, `cc` is GCC, `tests/cpp.rs` 17 passed). |
| 3 | SC3/CPP-02/CPP-04: second clone hits with in-tree and out-of-tree build folders; basedir is the project root; `.git`-less tree with the override gives the same | ✓ VERIFIED | `a_second_clone_gets_a_c_file_that_names_its_path`, `make_finds_no_work...`, `an_out_of_tree_build_beside_the_clone_is_shared`, `ninja_finds_no_work...`, `a_tree_without_git_uses_the_override`, `a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it` pass locally and on both CI jobs on HEAD. `cpp_paths.rs` has no change; 31/31 `cpp_paths` unit tests pass. |
| 4 | SC4/CPP-03: objects, `__FILE__`, debug info hold root-relative paths, no path of clone one, also with two spellings | ✓ VERIFIED | `a_root_with_two_spellings_is_shared` and the link-out test pass on macOS (clang) and Linux (GCC) on HEAD. Map order unit tests pass. |
| 5 | SC5/CPP-05: after a hit from another folder `ninja -n` and `make -q` report no work | ✓ VERIFIED | `ninja_finds_no_work_after_a_hit_from_another_clone`, `make_finds_no_work_after_a_hit_from_another_clone` pass locally and on both CI jobs on HEAD. |
| 6 | Path text the map does not cover (`-D` string, generated header, `#ident`) keeps the key per folder | ✓ VERIFIED | `a_path_in_a_define_or_header_keeps_the_key_per_folder` passes. Fork `cargo test --lib holds_basedir` at f050927d: 2 passed. |
| 7 | A user-set `SCCACHE_BASEDIRS` (also empty) switches the rule off | ✓ VERIFIED | `a_user_basedir_switches_the_rule_off` (unit and integration) passes. |
| 8 | No `.git`, no override, source outside cwd: second folder misses; a compiler not known as GCC/Clang gets a key per folder | ✓ VERIFIED | `a_tree_without_git_or_override_is_kept_per_folder`, `another_compiler_gets_no_map_and_a_key_per_folder`, `a_cwd_of_slash_gives_a_key_per_folder` pass. |
| 9 | Non-C-family lines get an empty `SCCACHE_BASEDIRS`; rustc lines unchanged (also with an `@argfile`) | ✓ VERIFIED | `other_lines_get_no_basedir_and_no_map`, `rustc_lines_do_not_change`, `rustc_with_an_argument_file_does_not_change` pass. |
| 10 | Direct mode stays off with slicecache storage | ✓ VERIFIED | `direct_mode_stays_off` passes locally and on both CI jobs on HEAD. |
| 11 | Rust builds unchanged; fork commits pushed | ✓ VERIFIED | The fork change in `server.rs` (bind before storage) is also on the rustc path. `tests/sccache.rs` on HEAD: 34 passed locally, 34 passed on the macOS CI job, 21 passed on the Linux CI job (21 also on the Linux job of run 50974256667, tree f8014de). Gitlink f050927d is in `origin/slicecache-linked` (`git branch -r --contains`). |

**Score:** 11/11 truths verified (0 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache/src/compiler/compile_hook.rs` | `CompileHook` trait, `NoHook` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/lib.rs` | `main_with_hooks` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/commands.rs` | hook called in `Command::Compile` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/compiler/c.rs` | `holds_basedir` check | ✓ VERIFIED | 2 unit tests pass |
| `third_party/sccache/src/server.rs` | bind before storage (new) | ✓ VERIFIED | `a_server_that_loses_the_socket_never_opens_the_store` passes |
| `crates/slicecache/src/cpp_paths.rs` | full rule, `FsProbe`, `CppPaths` hook | ✓ VERIFIED | 31 unit tests |
| `crates/slicecache/src/late_cache.rs` | put waits for a running open, bounded (new) | ✓ VERIFIED | 7 unit tests pass, 3 of them new |
| `crates/slicecache/src/sccache_main.rs` | `CppPaths` into `main_with_hooks` | ✓ VERIFIED | unchanged |
| `crates/slicecache/tests/common/cpp.rs` | `CppSandbox`, `require_tool`, `required`, teardown | ✓ VERIFIED | unchanged; `server_socket`, `store` used by the new tests |
| `crates/slicecache/tests/cpp.rs` | end-to-end tests | ✓ VERIFIED | 17 tests |
| `.github/workflows/rust.yml` | ninja (both jobs), ccache on macOS | ✓ VERIFIED | both jobs green on run 50986575433 |

`verify.artifacts` on HEAD: 06-01 5/5, 06-02 3/3, 06-03 2/2 (exit 0). The PLANs have no `<human-check>` block.

### Key Link Verification

`verify.key-links` on HEAD: 06-01 3/3, 06-02 2/2, 06-03 2/2. Chain: `sccache_main` -> `main_with_hooks` -> `run_command` -> `before_compile` -> `env_vars`. New link: fork `start_server` binds the listener, then calls the storage factory, which makes the `LateCache` in `sccache_main.rs`.

### Data-Flow Trace (Level 4)

Not applicable (no rendered UI data). The data path (compile -> hook -> server key -> slicecache store -> hit in clone two) is exercised end to end by the integration tests.

### Behavioral Spot-Checks

All on HEAD 200e4e2, `RUSTC_WRAPPER=`, own `CARGO_TARGET_DIR`.

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| C/C++ integration tests | `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache,clang,gcc cargo test -p slicecache --test cpp` | 17 passed | ✓ PASS |
| Lib unit tests (`cpp_paths`, `late_cache`) | `cargo test -p slicecache --lib` | 59 passed (31 `cpp_paths`, 7 `late_cache`) | ✓ PASS |
| Rust path | `cargo test -p slicecache --test sccache` | 34 passed | ✓ PASS |
| Fork `holds_basedir` | `cargo test --lib holds_basedir` in `third_party/sccache` | 2 passed | ✓ PASS |
| Load: 3 copies of the cpp binary at the same time, 2 rounds | 6 runs, 51 sandboxes at once per round | 6/6 runs 17 passed (28-31 s each, 11 s alone) | ✓ PASS |
| Linux/GCC CI | run 50986575433, `rust` job, ubuntu-26.04 | `tests/cpp.rs` 17 passed | ✓ PASS |
| macOS CI with ccache required | run 50986575433, `macos` job | `tests/cpp.rs` 17 passed, `tests/sccache.rs` 34 passed | ✓ PASS |

### Probe Execution

No probes declared; none under `scripts/*/tests/probe-*.sh` apply. Skipped.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| HARN-01 | 06-01 | Own store, config, socket, SCCACHE_DIR, linked sccache | ✓ SATISFIED | Truth 1 |
| HARN-02 | 06-01 | Teardown stops sccache server and ccache helpers | ✓ SATISFIED | Truth 1 |
| CPP-01 | 06-01 | `sccache cc` stored, second compile a hit (clang or gcc) | ✓ SATISFIED | Truth 2 (clang local, GCC in CI on HEAD) |
| CPP-02 | 06-02 | Project root as basedir, override for no `.git` | ✓ SATISFIED | Truths 3, 8 |
| CPP-03 | 06-02, 06-03 | `-ffile-prefix-map` for both spellings | ✓ SATISFIED | Truths 4, 6 |
| CPP-04 | 06-02, 06-03 | Second clone hits in and out of tree, no path of clone one | ✓ SATISFIED | Truths 3, 4 |
| CPP-05 | 06-03 | `ninja -n`/`make -q` no work after a hit | ✓ SATISFIED | Truth 5 |

No orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| added lines of `late_cache.rs`, `tests/cpp.rs`, fork `server.rs` diff `726519cc..f050927d` | - | TBD/FIXME/XXX/TODO/HACK | none | No marker in the added lines |
| `late_cache.rs` `put` | - | A put waits for a slow open (up to `OPEN_LIMIT`, 60 s after start, in total) | ℹ️ Info | Documented trade-off in `.planning/debug/put-errors-under-load.md`: a hung open can hold a build for up to 60 s once. Covered by `an_open_that_hangs_holds_puts_only_until_a_limit_after_the_start`. |
| `tests/cpp.rs` `teardown_leaves_nothing_listening` | - | The REVIEW-FIX report saw `try_lock` `WouldBlock` about 1 run in 4 | ℹ️ Info | Not reproduced: passes in the normal run and in all 6 load runs here, and in both CI jobs. The one failure of it in the last report's load runs was at `wait_for("puts")`, the write-error case that the merged fix removed. |
| fork `server.rs` | - | The Linux-only abstract-socket arm of `start_server` was not compiled on macOS in the debug session | ℹ️ Info | The Linux CI job on HEAD built and passed the workspace. |
| `cpp_paths.rs` | - | A sibling folder whose name only starts with the root name (`proj-src` beside `proj`) gets `.-src/...` path text | ℹ️ Info | Documented in the code; that path is no basedir, so the key holds it (no wrong hit). |

### Human Verification Required

None. The Linux CI with real GCC item was closed in the last report, and the CI run on HEAD (run 50986575433, ubuntu-26.04) confirms it again with 17 cpp tests.

The debug session (`.planning/debug/put-errors-under-load.md`, status `awaiting_human_verify`) suggests an optional check: a cold `ninja -j` build of a real project on a busy machine, then `sccache --show-stats` shows `Cache write errors 0`. That is not a phase 6 success criterion. The load test here (6/6) covers the same failure in the sandbox.

The REVIEW-FIX report marks CR-01, WR-01, WR-02 and IN-07 "requires human verification". Tests cover them: CR-01 end to end (`a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it`, clang local and GCC in CI), WR-01 and WR-02 by unit tests (`another_compiler_gets_no_map_and_a_key_per_folder`, the map order tests). IN-07 is a removal. None of them is a phase 6 success criterion, so the owner can confirm them in the review; they do not block this phase.

### Gaps Summary

No gaps. All 5 success criteria and the 6 plan truths hold on HEAD 200e4e2. Local tests (macOS, clang, ninja, ccache, gcc) pass. CI run 50986575433 on HEAD passes on Linux (GCC) and macOS (ccache required). The load warning of the last report is closed: the store-open fix and the bind-before-storage fix are merged, and 3 copies of the cpp binary at once passed 6 of 6 runs.

---

_Verified: 2026-12-22T06:14:34Z_
_Verifier: Claude (gsd-verifier)_
