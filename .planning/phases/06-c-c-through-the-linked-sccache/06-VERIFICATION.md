---
phase: 06-c-c-through-the-linked-sccache
verified: 2026-12-22T05:07:16Z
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
covered_digest: "v4:sha256:1b4f81ec2c5ee67cdad67d17cc32d4a9f7a7a49738cb964db0b5a0d911c11d72"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: human_needed
  previous_score: 11/11
  gaps_closed:
    - "Human item 'Linux CI with real GCC': PR #55 (head f8014de = this tree) rust job on ubuntu-26.04 ran tests/cpp.rs, 15 passed, SLICECACHE_TEST_REQUIRE_TOOLS=ninja"
  gaps_remaining: []
  regressions: []
---

# Phase 6: C/C++ Through the Linked sccache Verification Report

**Phase Goal:** A C or C++ compile through the linked sccache is stored in slicecache, and a second clone in another folder gets it from the cache, with objects that hold no path of the first clone and with correct dependency files. Each test for this work uses its own store, config, socket and sccache folder.
**Verified:** 2026-12-22T05:07:16Z
**Status:** passed
**Re-verification:** Yes — after the REVIEW-FIX commits (d0ba4f1..f8014de, fork 726519cc). The earlier report had no `gaps:`, so all truths were checked again in full.

## What changed since the last report

- `cpp_paths.rs`: CR-01 (`cwd_in_root` decides on the real cwd), WR-01 (maps only for GCC/Clang by file name, else a key per folder), WR-02 (spellings sorted shortest first), WR-03/WR-05 (`=` and `/` refused), WR-04 (`--`), WR-06 (more `TAKES_VALUE` options), WR-07 (`is_rustc` by program name), IN-05 (`.CPP`, `.M`).
- Fork `c.rs` (726519cc, contained in `origin/slicecache-linked`, gitlink updated): IN-04, `#ident` and other `#` lines now count in `holds_basedir`.
- `tests/cpp.rs`: new end-to-end test `a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it`; ccache test cannot skip when ccache is required (IN-06).
- `rust.yml`: macOS job installs and requires ccache.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1/HARN-01/HARN-02: own store, `SLICECACHE_CONFIG`, socket, `SCCACHE_DIR`, linked `sccache`; no port 4226, user config or `~/Library/Caches`; teardown stops server and ccache helpers | ✓ VERIFIED | `CppSandbox::command` unchanged in isolation (`env_clear`, sandbox-only paths, `CARGO_BIN_EXE_sccache`). `a_compile_never_reaches_another_sccache` and `teardown_leaves_nothing_listening` pass locally (15/15 in 7 normal runs, plus 12/12 runs of the teardown test alone), in the gate log and in both CI jobs. `ccache_stays_in_the_sandbox` passes locally (ccache 4.14.3) and in the macOS CI job, where ccache is now required (IN-06), so it cannot skip there. No sccache/slicecache process left after all local runs, also after the load runs with failures (`pgrep`). See Warning on load. |
| 2 | SC2/CPP-01: `sccache cc ...` (clang or gcc) stored, second compile a hit in `--show-stats` | ✓ VERIFIED | `the_same_input_twice_is_a_hit` passes locally with `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache,clang,gcc` (Apple clang), and on the ubuntu-26.04 CI job (run 50974256667, job 157366841325), where `cc` is GCC (the runner image default; the log has no compiler version line). |
| 3 | SC3/CPP-02/CPP-04: second clone hits with in-tree and out-of-tree build folders; basedir is the project root; `.git`-less tree with the override gives the same | ✓ VERIFIED | Integration tests `a_second_clone_gets_a_c_file_that_names_its_path`, `make_finds_no_work...` (in tree), `an_out_of_tree_build_beside_the_clone_is_shared`, `ninja_finds_no_work...` (out of tree), `a_tree_without_git_uses_the_override`, and the new `a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it` pass on macOS and Linux/GCC. The nested `<root>/build` branch that CR-01 rewrote (`cwd_in_root`) is covered by unit test `a_relative_source_is_joined_to_the_cwd_without_dots` (cwd `/tmp/p/build` gets only the root maps). |
| 4 | SC4/CPP-03: objects, `__FILE__`, debug info hold root-relative paths, no path of clone one, also with two spellings | ✓ VERIFIED | `a_root_with_two_spellings_is_shared` passes on macOS (clang) and Linux (GCC). The ordering of maps (WR-02) is covered by unit tests `a_shorter_spelling_comes_first_also_when_it_is_only_a_text_prefix`, `a_nested_folder_comes_after_the_one_that_holds_it`, `equal_spellings_still_give_two_maps`. CR-01 wrong hit: the end-to-end test asserts no path of `scratch/one` or clone one in clone two's object. |
| 5 | SC5/CPP-05: after a hit from another folder `ninja -n` and `make -q` report no work | ✓ VERIFIED | `ninja_finds_no_work_after_a_hit_from_another_clone`, `make_finds_no_work_after_a_hit_from_another_clone` pass locally and on both CI jobs (GCC `-MD` deps on Linux). |
| 6 | Path text the map does not cover (`-D` string, generated header, now also `#ident`) keeps the key per folder | ✓ VERIFIED | `a_path_in_a_define_or_header_keeps_the_key_per_folder` passes. Fork unit tests `holds_basedir_finds_a_path_in_a_string` and `holds_basedir_ignores_mapped_paths_hash_lines_and_other_folders` pass (run here in `third_party/sccache`, `cargo test --lib holds_basedir`: 2 passed), including the new `#ident`, `#line` and `# pragma` cases. |
| 7 | A user-set `SCCACHE_BASEDIRS` (also empty) switches the rule off | ✓ VERIFIED | `decide()` still returns no change on `user_basedirs`; `a_user_basedir_switches_the_rule_off` (unit and integration) passes. |
| 8 | No `.git`, no override, source outside cwd: second folder misses; a compiler not known as GCC/Clang also gets a key per folder | ✓ VERIFIED | `a_tree_without_git_or_override_is_kept_per_folder` passes; unit tests `another_compiler_gets_no_map_and_a_key_per_folder` (nvcc, tcc, icc, clang-cl, gcc-ar) and `a_cwd_of_slash_gives_a_key_per_folder` pass. |
| 9 | Non-C-family lines get an empty `SCCACHE_BASEDIRS`; rustc lines unchanged (also with an `@argfile`) | ✓ VERIFIED | Unit tests `other_lines_get_no_basedir_and_no_map`, `rustc_lines_do_not_change`, `rustc_with_an_argument_file_does_not_change` pass (31/31 `cpp_paths` unit tests). |
| 10 | Direct mode stays off with slicecache storage | ✓ VERIFIED | `direct_mode_stays_off` passes locally and on both CI jobs. |
| 11 | Rust builds unchanged; fork commits pushed | ✓ VERIFIED | `tests/sccache.rs`: 34 passed in the gate log on this tree (`fix67/test2.log`) and in CI (WR-07 changed `is_rustc`, the test is still green). Gitlink `726519cc` is in `origin/slicecache-linked`. |

**Score:** 11/11 truths verified (0 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache/src/compiler/compile_hook.rs` | `CompileHook` trait, `NoHook` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/lib.rs` | `main_with_hooks` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/commands.rs` | hook called in `Command::Compile` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/compiler/c.rs` | `holds_basedir` check | ✓ VERIFIED | IN-04 change, 2 unit tests pass |
| `crates/slicecache/src/cpp_paths.rs` | full rule, `FsProbe`, `CppPaths` hook | ✓ VERIFIED | 31 unit tests |
| `crates/slicecache/src/sccache_main.rs` | `CppPaths` into `main_with_hooks` | ✓ VERIFIED | unchanged |
| `crates/slicecache/tests/common/cpp.rs` | `CppSandbox`, `require_tool`, `required`, teardown | ✓ VERIFIED | |
| `crates/slicecache/tests/cpp.rs` | end-to-end tests | ✓ VERIFIED | 15 tests |
| `.github/workflows/rust.yml` | ninja (both jobs), ccache on macOS | ✓ VERIFIED | both jobs green on PR #55 |

`verify.artifacts`: 06-01 5/5, 06-02 3/3, 06-03 2/2 (exit 0).

### Key Link Verification

`verify.key-links`: 06-01 3/3, 06-02 2/2, 06-03 2/2. `before_compile` now passes `exe` into `decide`, which uses it for `is_rustc` and `takes_prefix_map`; the rest of the chain (`sccache_main` → `main_with_hooks` → `run_command` → `before_compile` → `env_vars`) is unchanged.

### Data-Flow Trace (Level 4)

Not applicable (no rendered UI data). The data path (compile → hook → server key → slicecache store → hit in clone two) is exercised end to end by the integration tests.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| C/C++ integration tests | `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache,clang,gcc cargo test -p slicecache --test cpp` | 15 passed | ✓ PASS |
| Same binary, 6 more runs | `cpp-<hash>` with `SLICECACHE_TEST_REQUIRE_TOOLS=ninja` | 6/6 runs 15 passed | ✓ PASS |
| Teardown test alone | `cpp-<hash> --exact teardown_leaves_nothing_listening`, 12 runs | 12/12 passed | ✓ PASS |
| Path-rule unit tests | `cargo test -p slicecache --lib cpp_paths` | 31 passed | ✓ PASS |
| Fork `holds_basedir` | `cargo test --lib holds_basedir` in `third_party/sccache` | 2 passed | ✓ PASS |
| Linux/GCC CI | PR #55 rust job, tests/cpp.rs | 15 passed | ✓ PASS |
| macOS CI with ccache required | PR #55 macos job, tests/cpp.rs | 15 passed | ✓ PASS |
| Load: 3 copies of the cpp binary at the same time, twice | 6 binaries, 45 sandboxes at the same time | 2 runs 15/15; 4 runs with 1, 3, 1 and 4 failures (all at `wait_for`) | ⚠️ see Warning |

### Probe Execution

No probes declared; none under `scripts/*/tests/probe-*.sh` apply. Skipped.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| HARN-01 | 06-01 | Own store, config, socket, SCCACHE_DIR, linked sccache | ✓ SATISFIED | Truth 1 |
| HARN-02 | 06-01 | Teardown stops sccache server and ccache helpers | ✓ SATISFIED | Truth 1 |
| CPP-01 | 06-01 | `sccache cc` stored, second compile a hit (clang or gcc) | ✓ SATISFIED | Truth 2 (clang local, GCC in CI) |
| CPP-02 | 06-02 | Project root as basedir, override for no `.git` | ✓ SATISFIED | Truths 3, 8 |
| CPP-03 | 06-02, 06-03 | `-ffile-prefix-map` for both spellings | ✓ SATISFIED | Truths 4, 6 |
| CPP-04 | 06-02, 06-03 | Second clone hits in and out of tree, no path of clone one | ✓ SATISFIED | Truths 3, 4 |
| CPP-05 | 06-03 | `ninja -n`/`make -q` no work after a hit | ✓ SATISFIED | Truth 5 |

No orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| changed phase files (main repo and fork diff `7360c1d3..HEAD`) | - | TBD/FIXME/XXX/TODO/HACK | none added | The TODOs in fork `c.rs`/`commands.rs` are upstream sccache lines, not in the fork diff |
| `tests/common/cpp.rs` `wait_for` (10 s) + store write path | 112-125 | Under 3 copies of the cpp binary at the same time, 9 test failures in 4 of 6 runs, all in `wait_for("puts", n)`; in each of the 9, `--show-stats` shows `Cache write errors` of 1 or more, so a put to the store failed and the compile was a miss, not a wrong hit | ⚠️ Warning | Only under heavy extra load (45 sandboxes at once). Not seen in normal runs (local, gate log, CI). Cause of the write error not found; the store and adapter code (`slicecache-sccache`, `slicecache-store-slicefs`, `slicecache-core`, `daemon.rs`, `client.rs`, `http.rs`) has no change since 58ffb45 (`git diff --stat` empty). The servers stopped after the failures. |
| `tests/cpp.rs` `teardown_leaves_nothing_listening` | 114-115 | The REVIEW-FIX report says `try_lock` fails with `WouldBlock` about 1 run in 4 (2 of 6 at bf09f06) | ⚠️ Warning | The `WouldBlock` failure was not reproduced: the test passed in 19 of 19 normal local runs, in the gate log and in both CI jobs. It failed 1 time in the load runs, at `wait_for("puts", 1)` before `stop()` and the lock assertion (the write-error case above). Cause of the review's `WouldBlock` not found; no process was left after any run. |
| `crates/slicecache/tests/setup.rs` | - | Phase 7 test compiles C/C++ with its own `Machine` harness, not `CppSandbox` | ℹ️ Info | Phase 7 scope (from the last report) |
| `cpp_paths.rs` | - | A sibling folder whose name only starts with the root name (`proj-src` beside `proj`) still gets `.-src/...` path text | ℹ️ Info | Documented in the code; such a path is no basedir, so the key holds it (no wrong hit). The GCC "last map wins" order has unit tests only, no GCC end-to-end test for this sibling case. |

### Human Verification Required

None. The earlier item (Linux CI with real GCC) is closed by PR #55.

The REVIEW-FIX report marks CR-01, WR-01 and WR-02 "requires human verification". Tests now cover each of them: CR-01 end to end on clang and GCC, WR-01 and WR-02 by unit tests. They are not phase 6 success criteria, so the owner can confirm them in the review and they do not block this phase.

### Gaps Summary

No gaps. All 5 success criteria and the 6 plan truths hold on this tree (f8014de): local tests on macOS/clang pass, and CI on Linux (GCC) and macOS (with ccache required) passes. Two warnings are about test reliability: write errors under heavy extra load, and the teardown lock flake from the review, which did not happen here. Neither changes the result.

---

_Verified: 2026-12-22T05:07:16Z_
_Verifier: Claude (gsd-verifier)_
