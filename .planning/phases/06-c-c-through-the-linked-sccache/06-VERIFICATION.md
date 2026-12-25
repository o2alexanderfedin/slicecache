---
phase: 06-c-c-through-the-linked-sccache
verified: 2026-12-24T12:00:00Z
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
  - "third_party/sccache/src/compiler/path_defines.rs"
  - "third_party/sccache/src/lib.rs"
  - "third_party/sccache/src/server.rs"
covered_digest: "v4:sha256:be3efc4779f78eaaef13b5d15285b1e06b28784f2b3fd0612c717f920ebe591d"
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
**Verified:** 2026-12-24
**Status:** passed
**Re-verification:** Yes. The last report was for 200e4e2 and had no `gaps:`, so all 11 truths were checked again on HEAD 26b3cc3.

## What changed since the last report (200e4e2..HEAD)

Covered files that changed:

- `third_party/sccache` 8ee63b76 (was f050927d): rule K, a new file `compiler/path_defines.rs`. A `-D`/`-U` value that holds a basedir stays out of the key only when it cannot reach the object. Flags that can carry it (`-g3`, `-frecord-gcc-switches`, PCH, modules), a basedir in the preprocessed text, a pragma, or stderr text that names the value give the per-folder key. The path swap (option P) was added and then removed, and nothing of it is left (`grep` for "path swap" in the fork compiler files and `cpp_paths.rs`: no hit).
- `late_cache.rs`: `EarlyMisses`. A get that ends before the store opens is counted as a miss in the stats.
- `sccache_main.rs`: the CRSH socket for ccache helpers starts when the store opens. `server_socket` uses `config::sccache_socket`.
- `lib.rs`: `pub mod ccache_helper`.
- `tests/common/cpp.rs` (+302 lines), `tests/cpp.rs`: 2 new tests (`an_unused_path_define_is_shared_and_equals_a_build_without_the_cache`, `a_path_define_that_reaches_the_object_stays_per_folder`). 17 -> 19 tests.
- `.github/workflows/rust.yml`: pinned ccache 4.14.4 on Linux, `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`, and a 4.13 floor step.
- Unchanged: `cpp_paths.rs` (apart from the path-swap removal that is already in the base), `compile_hook.rs`, `commands.rs`, `server.rs`, fork `lib.rs`.

## Evidence scope

I did not run cargo (shared-machine rule). Evidence:

1. The orchestrator's regression gate on this HEAD: `cargo test --workspace --locked --no-fail-fast`, 469 passed, 0 failed (`test2.log`). `tests/cpp.rs`: 18 passed, 1 filtered. The filtered test is `a_compile_never_reaches_another_sccache`, which sets port 4226 (reserved on this machine).
2. CI on develop at 9abcc16 (run 51693649032, both jobs green). `git diff 9abcc16 HEAD -- crates third_party .github` is empty, so HEAD differs only in docs. Both jobs ran the cpp binary with `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`: `running 19 tests`, `test result: ok. 19 passed`, and `a_compile_never_reaches_another_sccache ... ok`. The `rust` job is ubuntu (GCC); the `macos` job is Apple clang.
3. Code reading of the changed files and the tests that exercise them.

Not run here: the unit tests inside the fork (12 `#[test]` in `path_defines.rs`; `holds_basedir` tests in `c.rs`). The fork is not a workspace member, so the workspace gate does not run them. The integration tests in `tests/cpp.rs` reach rule K through the real linked binary, and the fork has its own CI. This is a coverage note, not a gap.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1/HARN-01/HARN-02: own store, `SLICECACHE_CONFIG`, socket, `SCCACHE_DIR`, linked `sccache`; no port 4226, user config or `~/Library/Caches`; teardown stops server and ccache helpers | ✓ VERIFIED | `CppSandbox` (`tests/common/cpp.rs`) uses `env_clear` and sandbox paths only; `teardown_leaves_nothing_listening`, `ccache_stays_in_the_sandbox` pass in the local gate; `a_compile_never_reaches_another_sccache` passes in CI on both OSes (skipped only locally). |
| 2 | SC2/CPP-01: `sccache cc ...` stored, second compile a hit | ✓ VERIFIED | `the_same_input_twice_is_a_hit`: local (clang) and CI (GCC + clang). |
| 3 | SC3/CPP-02/CPP-04: second clone hits, in-tree and out-of-tree; basedir is the project root; `.git`-less tree with the override | ✓ VERIFIED | `a_second_clone_gets_a_c_file_that_names_its_path`, `an_out_of_tree_build_beside_the_clone_is_shared`, `a_tree_without_git_uses_the_override`, `a_build_folder_that_links_out_of_the_clone_...` pass locally and in CI. |
| 4 | SC4/CPP-03: objects, `__FILE__`, debug info hold root-relative paths, no path of clone one, both spellings | ✓ VERIFIED | `a_root_with_two_spellings_is_shared`, the link-out test, and the new `an_unused_path_define_is_shared_and_equals_a_build_without_the_cache` (the hit object is byte-equal to a native build with the same maps, and names no path of clone one). |
| 5 | SC5/CPP-05: after a hit from another folder `ninja -n` and `make -q` report no work | ✓ VERIFIED | `ninja_finds_no_work_after_a_hit_from_another_clone`, `make_finds_no_work_after_a_hit_from_another_clone` pass locally and in CI. |
| 6 | Path text the map does not cover (`-D` string, generated header) keeps the key per folder | ✓ VERIFIED | `a_path_in_a_define_or_header_keeps_the_key_per_folder` (1 hit of 7 gets: only `plain.c`), and `a_path_define_that_reaches_the_object_stays_per_folder`: 7 cases (string, pragma, `-I` text, wide string, `sizeof`, `-g3`, `-frecord-gcc-switches`) plus `-Wp,-D` with `-g3` and a bare `-D` with `-g3` all miss in clone two; only the control hits (`hits == 1`); no object names clone one. Rule K can only widen sharing when `decide` returns `WithoutBasedirs`, and its default for any doubt is the per-folder key. |
| 7 | A user-set `SCCACHE_BASEDIRS` (also empty) switches the rule off | ✓ VERIFIED | `a_user_basedir_switches_the_rule_off` (unit and integration) pass. |
| 8 | No `.git`, no override: second folder misses; compiler not known as GCC/Clang gets a key per folder | ✓ VERIFIED | `a_tree_without_git_or_override_is_kept_per_folder`, `another_compiler_gets_no_map_and_a_key_per_folder`, `a_cwd_of_slash_gives_a_key_per_folder` pass. `path_defines::decide` returns `AsBefore` for other compilers. |
| 9 | Non-C-family lines get an empty `SCCACHE_BASEDIRS`; rustc lines unchanged (also with an `@argfile`) | ✓ VERIFIED | `other_lines_get_no_basedir_and_no_map`, `rustc_lines_do_not_change`, `rustc_with_an_argument_file_does_not_change` pass. |
| 10 | Direct mode stays off with slicecache storage | ✓ VERIFIED | `direct_mode_stays_off` passes locally and in CI. `impl PreprocessorCacheStorage for SccacheStorage {}` takes the empty default (`crates/slicecache-sccache/src/lib.rs:138`), and the test asserts `direct_cache_hits == 0`. |
| 11 | Rust builds unchanged; fork commits pushed | ✓ VERIFIED | `tests/sccache.rs` 34 passed in the local gate; the fork commit 8ee63b76 is in `origin/slicecache-linked`; `git submodule status` shows no `+`/`-` marker and the fork worktree is clean. |

**Score:** 11/11 truths verified (0 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache/src/compiler/compile_hook.rs` | `CompileHook` trait, `NoHook` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/lib.rs` | `main_with_hooks` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/commands.rs` | hook called in `Command::Compile` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/compiler/c.rs` | `holds_basedir` check, rule K wiring | ✓ VERIFIED | `holds_basedir` at 1642; `path_defines::decide` / `key_args` / `preprocessor_key_args` called at 666-708 |
| `third_party/sccache/src/compiler/path_defines.rs` | rule K (new) | ✓ VERIFIED | 634 lines, 12 tests, substantive and wired from `c.rs` |
| `third_party/sccache/src/server.rs` | bind before storage | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/cpp_paths.rs` | full rule, `CppPaths` hook | ✓ VERIFIED | unit tests in the gate pass |
| `crates/slicecache/src/late_cache.rs` | put waits for open; `EarlyMisses` | ✓ VERIFIED | unit tests pass, incl. `a_get_before_a_slow_open_ends_is_counted_as_a_miss` |
| `crates/slicecache/src/sccache_main.rs` | `CppPaths` into `main_with_hooks`; `open` adds `EarlyMisses`; CRSH socket | ✓ VERIFIED | read; used in the Rust and C paths |
| `crates/slicecache/tests/common/cpp.rs` | `CppSandbox`, `require_tool`, teardown | ✓ VERIFIED | |
| `crates/slicecache/tests/cpp.rs` | end-to-end tests | ✓ VERIFIED | 19 tests (18 local + 1 CI-only) |
| `.github/workflows/rust.yml` | ninja, ccache required on both jobs | ✓ VERIFIED | both jobs green on 9abcc16 |

`verify.artifacts` on HEAD: 06-01 5/5, 06-02 3/3, 06-03 2/2 (exit 0). `verify.key-links`: 3/3, 2/2, 2/2. The PLANs have no `<human-check>` block.

### Data-Flow Trace (Level 4)

Not applicable (no rendered UI). The data path (compile -> hook -> key -> slicecache store -> hit in clone two) is exercised end to end by the integration tests, which read the object bytes of clone two and check that they name no path of clone one.

### Behavioral Spot-Checks

No new commands run (rule: no cargo). See "Evidence scope" for the gate and CI results.

| Behavior | Source | Result | Status |
|----------|--------|--------|--------|
| C/C++ integration tests | local gate `tests/cpp.rs` | 18 passed, 1 filtered (port 4226) | ✓ PASS |
| Same, with `ninja,ccache` required | CI 51693649032, `rust` and `macos` | 19 passed each | ✓ PASS |
| Rust path | local gate `tests/sccache.rs` | 34 passed | ✓ PASS |
| Whole workspace | local gate | 469 passed, 0 failed | ✓ PASS |

### Probe Execution

No probes declared; none apply. Skipped.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| HARN-01 | 06-01 | Own store, config, socket, SCCACHE_DIR, linked sccache | ✓ SATISFIED | Truth 1 |
| HARN-02 | 06-01 | Teardown stops sccache server and ccache helpers | ✓ SATISFIED | Truth 1 |
| CPP-01 | 06-01 | `sccache cc` stored, second compile a hit | ✓ SATISFIED | Truth 2 |
| CPP-02 | 06-02 | Project root as basedir, override for no `.git` | ✓ SATISFIED | Truths 3, 8 |
| CPP-03 | 06-02, 06-03 | `-ffile-prefix-map` for both spellings | ✓ SATISFIED | Truths 4, 6 |
| CPP-04 | 06-02, 06-03 | Second clone hits in and out of tree, no path of clone one | ✓ SATISFIED | Truths 3, 4, 6 |
| CPP-05 | 06-03 | `ninja -n`/`make -q` no work after a hit | ✓ SATISFIED | Truth 5 |

All 7 IDs are claimed by plans and are marked complete in REQUIREMENTS.md. No orphaned requirements (CPP-06 and CPP-07 are v2 items).

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| changed files (`path_defines.rs`, `late_cache.rs`, `sccache_main.rs`, `tests/cpp.rs`, `tests/common/cpp.rs`) | - | TBD/FIXME/XXX | none | No marker. |
| fork `c.rs` 495-548 (code review WR-01) | - | A preprocessor-cache (direct mode) hit returns before rule K runs, so an `AsWritten` decision could share a key across folders | ⚠️ Warning, latent | Direct mode is off with slicecache storage (`direct_mode_stays_off`, empty `PreprocessorCacheStorage`). Not reachable on the phase path, so no must-have fails. The fix is a hardening for CPP-06 (direct mode, v2); I suggest the owner tracks it there. |
| fork `path_defines.rs` (review IN-01, IN-02) | - | `-D` after `-Xclang` and `-fembed-bitcode` not treated as a reason to keep defines as written | ℹ️ Info | IN-01 gives the pre-rule-K key (no regression). IN-02 is unconfirmed and affects only Apple bitcode builds. |
| `late_cache.rs`, `tests/`, `rust.yml` (review IN-03, IN-04) | - | A contract that no type enforces; a duplicated test helper; CI `curl` with no retry | ℹ️ Info | No effect on the phase goal. |

### Human Verification Required

None. The two cases that were open in earlier reports (real GCC on Linux, `ccache` required in CI) are confirmed by CI run 51693649032, which ran 19 cpp tests on ubuntu and on macOS with `ninja,ccache` required.

### Gaps Summary

No gaps. Every success criterion holds on HEAD. Rule K widens sharing only when the `-D` value cannot reach the object, and the two new tests check both directions: the unused define is shared and byte-equal to a native build, and seven value-reaches-object cases plus `-Wp` and `-g3` variants all stay per folder. The review's one warning (WR-01) needs direct mode, which slicecache keeps off and a test guards.

---

_Verified: 2026-12-24_
_Verifier: Claude (gsd-verifier)_
