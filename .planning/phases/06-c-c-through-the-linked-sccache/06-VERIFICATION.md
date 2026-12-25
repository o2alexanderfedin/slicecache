---
phase: 06-c-c-through-the-linked-sccache
verified: 2026-12-25T03:00:00Z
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
covered_digest: "v4:sha256:ea2f7b81be834e147160c1f6cd02c83f95876e5762bca8a048c5dd87c10951db"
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
**Verified:** 2026-12-25
**Status:** passed
**Re-verification:** Yes. The last report (status passed, 11/11, HEAD 26b3cc3, fork 8ee63b76) went stale when PR #103 changed the fork (`compiler/c.rs`, `compiler/path_defines.rs`, now 8331af9d) and `crates/slicecache/tests/cpp.rs`. It had no `gaps:`, so all 11 truths were checked again on HEAD 0a95b15.

## What changed since the last report (26b3cc3..HEAD)

Code changes (the rest is docs):

- Fork `8ee63b76..8331af9d`: `path_defines.rs` has a new `define_body()`. It reads `-D`, `-U`, `--define-macro=` and `--undefine-macro=` as one thing. `path_defines()` no longer skips a define that follows `-Xclang` (the old `after_xclang` skip is gone there). `key_args()` and `hash_key_arguments()` in `c.rs` now use `define_body` instead of `starts_with("-D")`/`("-U")`. 4 new unit tests in `path_defines.rs`, 1 in `c.rs`.
- `crates/slicecache/tests/cpp.rs`: one more case (`long_g3.c`, `--define-macro=ROOT=<root>/a -g3`) in `a_path_define_that_reaches_the_object_stays_per_folder`. The expected put count goes from `+3` to `+4`.
- The fork commit 8331af9d is in `origin/slicecache-linked`. `git submodule status` shows no `+`/`-` marker, and the fork worktree is clean.
- Not changed: `cpp_paths.rs`, `late_cache.rs`, `sccache_main.rs`, `compile_hook.rs`, `commands.rs`, `server.rs`, `rust.yml`.

Effect on the must-haves. The change can only make rule K see more define spellings. It checks the three places that read a define (decision, `WithoutBasedirs` key, `AsWritten` key) through one predicate. Any compile with a path define after `-Xclang` is `AsWritten` (`-Xclang` is itself in `flag_reason`), so it keeps the per-folder key: the safe side. The key of an `AsBefore` compile does not change (`hash_arguments` passes `defines_as_written = false`), so existing cache entries stay valid. Sharing does not widen for any new spelling. I read the diff of both fork files and found no new bug in it (this agrees with 06-REVIEW.md, 0 critical).

## Evidence scope

1. Gate given by the caller, on this HEAD: `cargo test -p slicecache --locked --no-fail-fast -- --skip a_compile_never_reaches_another_sccache`, 243 passed, 0 failed. Fork: `compiler::path_defines` and `compiler::c::`, 46 passed, 0 failed. I did not re-run these.
2. My own narrow run (`-j 2`, nice 15, `RUSTC_WRAPPER=` empty, 4 test threads): `cargo test -p slicecache --locked --test cpp -- --skip a_compile_never_reaches_another_sccache` gives `18 passed; 0 failed; 1 filtered out`. This includes `a_path_define_that_reaches_the_object_stays_per_folder` (with the new `--define-macro=` case), `an_unused_path_define_is_shared_and_equals_a_build_without_the_cache`, `a_path_in_a_define_or_header_keeps_the_key_per_folder`, both ninja/make tests, `direct_mode_stays_off`, `teardown_leaves_nothing_listening` and `ccache_stays_in_the_sandbox`.
3. `a_compile_never_reaches_another_sccache` sets port 4226, which is reserved on this machine, so it was skipped locally. It passed in CI on both OSes at the earlier report (CI run 51693649032). The change since then does not touch the harness or port handling.
4. Code reading: the fork diff `8ee63b76..8331af9d` and the test diff.
5. `verify.artifacts`: 06-01 5/5, 06-02 3/3, 06-03 2/2 (exit 0). `verify.key-links`: 3/3, 2/2, 2/2. The PLANs have no `<human-check>` block.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1/HARN-01/HARN-02: own store, `SLICECACHE_CONFIG`, socket, `SCCACHE_DIR`, linked `sccache`; no port 4226, user config or `~/Library/Caches`; teardown stops server and ccache helpers | ✓ VERIFIED | `teardown_leaves_nothing_listening`, `ccache_stays_in_the_sandbox` pass on this HEAD; the sandbox code is unchanged since the last report; the port-4226 test passed in CI earlier and its code is unchanged. |
| 2 | SC2/CPP-01: `sccache cc ...` stored, second compile a hit | ✓ VERIFIED | `the_same_input_twice_is_a_hit` passes. |
| 3 | SC3/CPP-02/CPP-04: second clone hits, in-tree and out-of-tree; basedir is the project root; `.git`-less tree with the override | ✓ VERIFIED | `a_second_clone_gets_a_c_file_that_names_its_path`, `an_out_of_tree_build_beside_the_clone_is_shared`, `a_tree_without_git_uses_the_override`, `a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it` pass. |
| 4 | SC4/CPP-03: objects, `__FILE__`, debug info hold root-relative paths, no path of clone one, both spellings | ✓ VERIFIED | `a_root_with_two_spellings_is_shared`, the link-out test, and `an_unused_path_define_is_shared_and_equals_a_build_without_the_cache` pass (hit object byte-equal to a native build, names no path of clone one). |
| 5 | SC5/CPP-05: after a hit from another folder `ninja -n` and `make -q` report no work | ✓ VERIFIED | `ninja_finds_no_work_after_a_hit_from_another_clone`, `make_finds_no_work_after_a_hit_from_another_clone` pass. |
| 6 | Path text the map does not cover (`-D` string, generated header) keeps the key per folder | ✓ VERIFIED | `a_path_in_a_define_or_header_keeps_the_key_per_folder` and `a_path_define_that_reaches_the_object_stays_per_folder` pass. The second now has 8 per-folder cases (the 7 old ones with `-Wp`, bare `-g3` and the new `--define-macro= -g3`); only the control hits and no object names clone one. Unit tests `a_path_define_through_xclang_is_seen`, `a_long_path_define_is_seen`, `a_separated_path_define_is_seen` pin the new spellings to "not AsBefore, and AsWritten with a debug flag". |
| 7 | A user-set `SCCACHE_BASEDIRS` (also empty) switches the rule off | ✓ VERIFIED | `a_user_basedir_switches_the_rule_off` passes. |
| 8 | No `.git`, no override: second folder misses; compiler not known as GCC/Clang gets a key per folder | ✓ VERIFIED | `a_tree_without_git_or_override_is_kept_per_folder` passes; `another_compiler_gets_no_map_and_a_key_per_folder` and `a_cwd_of_slash_gives_a_key_per_folder` are unit tests in the 243-pass gate; `decide` still returns `AsBefore` for other compilers. |
| 9 | Non-C-family lines get an empty `SCCACHE_BASEDIRS`; rustc lines unchanged (also with an `@argfile`) | ✓ VERIFIED | `other_lines_get_no_basedir_and_no_map`, `rustc_lines_do_not_change`, `rustc_with_an_argument_file_does_not_change` are in the 243-pass gate; `cpp_paths.rs` is unchanged. |
| 10 | Direct mode stays off with slicecache storage | ✓ VERIFIED | `direct_mode_stays_off` passes (`direct_cache_hits == 0`). |
| 11 | Rust builds unchanged; fork commits pushed | ✓ VERIFIED | `tests/sccache.rs` is in the 243-pass gate; fork 8331af9d is in `origin/slicecache-linked`; submodule status is clean. |

**Score:** 11/11 truths verified (0 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache/src/compiler/compile_hook.rs` | `CompileHook` trait, `NoHook` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/lib.rs` | `main_with_hooks` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/commands.rs` | hook called in `Command::Compile` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/compiler/c.rs` | `holds_basedir` check, rule K wiring | ✓ VERIFIED | `hash_key_arguments` now calls `path_defines::define_body`; wiring to `decide`/`key_args` intact |
| `third_party/sccache/src/compiler/path_defines.rs` | rule K | ✓ VERIFIED | substantive, wired from `c.rs`, tests pass |
| `third_party/sccache/src/server.rs` | bind before storage | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/cpp_paths.rs` | full rule, `CppPaths` hook | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/late_cache.rs` | put waits for open; `EarlyMisses` | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/sccache_main.rs` | `CppPaths` into `main_with_hooks` | ✓ VERIFIED | unchanged |
| `crates/slicecache/tests/common/cpp.rs` | `CppSandbox`, teardown | ✓ VERIFIED | unchanged |
| `crates/slicecache/tests/cpp.rs` | end-to-end tests | ✓ VERIFIED | 19 tests (18 local, 1 CI-only on port 4226) |
| `.github/workflows/rust.yml` | ninja, ccache required | ✓ VERIFIED | unchanged |

### Data-Flow Trace (Level 4)

Not applicable (no rendered UI). The path compile -> hook -> key -> slicecache store -> hit in clone two is exercised end to end by the integration tests, which read the object bytes of clone two.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| C/C++ integration tests | `cargo test -p slicecache --locked --test cpp -- --skip a_compile_never_reaches_another_sccache` | 18 passed, 0 failed, 1 filtered | ✓ PASS |
| slicecache package | caller's gate | 243 passed, 0 failed | ✓ PASS |
| Fork rule K and `c.rs` units | caller's gate | 46 passed, 0 failed | ✓ PASS |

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

All 7 IDs appear in plan frontmatter (06-01: HARN-01, HARN-02, CPP-01; 06-02: CPP-02, CPP-03, CPP-04; 06-03: CPP-05, CPP-03, CPP-04) and are `[x]`/Complete in REQUIREMENTS.md. No orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `path_defines.rs`, `c.rs`, `tests/cpp.rs` | - | TBD/FIXME/XXX | none | No marker in the changed files. |
| fork `c.rs` ~494-570 (review WR-01, carried over) | - | A preprocessor-cache (direct mode) hit returns before rule K runs, so an `AsWritten` key can be shared across folders | ⚠️ Warning, latent | Direct mode is off with slicecache storage (`SccacheStorage` takes the empty `PreprocessorCacheStorage`; `direct_mode_stays_off` asserts `direct_cache_hits == 0`). Not reachable on the phase path. Hardening belongs with CPP-06 (direct mode, v2). Open in the disposition. |
| fork `path_defines.rs` 85-100 (review WR-02, necessity) | - | `key_args` skips a define after `-Xclang`, which no caller can now produce | ⚠️ Warning, dead logic | No wrong result today: `-Xclang` is a reason to keep defines as written, so `key_args` never sees it. A later edit could make the halves disagree; the outcome would still be a per-folder key (a miss, the safe side). |
| review IN-02..IN-06 | - | `-fembed-bitcode` not in the flag list; `EarlyMisses` contract; test/CI hygiene; new case does not compare object bytes | ℹ️ Info | No effect on the phase goal. |

### Human Verification Required

None.

### Gaps Summary

No gaps. PR #103 only widens what rule K sees (long `-D`/`-U` spellings and defines after `-Xclang`), and the new spellings resolve to the per-folder key whenever the value can reach the object. All 11 truths and all 7 requirement IDs hold on HEAD. The two review warnings are advisory: WR-01 needs direct mode (kept off and guarded by a test), and WR-02 is dead logic with a safe failure direction.

---

_Verified: 2026-12-25_
_Verifier: Claude (gsd-verifier)_
