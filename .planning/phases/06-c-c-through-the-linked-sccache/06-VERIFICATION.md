---
phase: 06-c-c-through-the-linked-sccache
verified: 2026-12-25T06:15:54Z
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
covered_digest: "v4:sha256:de5dc1ce7af2b611979eb9390446e3a4301785f77e43f3b60b7eb549302a391f"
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
**Verified:** 2026-12-25T06:15:54Z (delta re-verification at develop edb1b19). Full check before that: 2026-12-25T05:26:32Z at develop 90a535b.
**Code HEAD:** develop edb1b19 for this delta. Full check: develop 90a535b (worktree 018265f = 90a535b plus planning-only commits). Fork submodule `third_party/sccache` at 2c5d2d4d.
**Status:** passed
**Re-verification:** Yes. The last report (passed, 11/11, HEAD 0a95b15, fork 8331af9d) went stale because covered files changed. It had no `gaps:`, so I checked all 11 truths again in full on this HEAD.

## Delta re-verification at edb1b19 (2026-12-25)

**Why the report showed stale.** The stored digest changed only because `.github/workflows/rust.yml` changed (PR #123 adds the `fork` job). Proof: with `rust.yml` put back to its 90a535b bytes for a moment, `verification.fingerprint` over the same 20 files gives the stored digest `eb6432c9...` again. So the other 25 covered files, and all eight fork files at 2c5d2d4d, have the same bytes as at the full check. The fork files were also named in the stale message, but that name list is an advisory time check, not the digest. The superproject `git log` gives no commit time for a path in a submodule (`git log -- third_party/sccache/src/lib.rs` prints nothing). So the tool used the mtime of each fork file, which is the checkout time of this worktree (06:11:37Z). That is later than the commit time of the report (05:32:27Z). The fork content did not change: `git diff 90a535b edb1b19 -- third_party/sccache` is empty, and `git submodule status` shows 2c5d2d4d with no `+` or `-`.

**Changes since 90a535b.** `git diff --stat 90a535b edb1b19`:

- `.github/workflows/rust.yml` (covered): adds the job `fork` only. It checks out the submodule and runs `cargo test --lib --locked` in `third_party/sccache`. The `rust` and `macos` jobs did not change.
- `crates/slicecache/tests/setup.rs`: one new phase 7 test (guarded CMake project in two worktrees). Not a phase 6 file. No product code changed.
- `docs/cpp.md`, `docs/measurements/path-defines.md`: text only.
- `.planning` files.

No file in `crates/slicecache/src`, `tests/cpp.rs`, `tests/cpp_faults.rs`, `tests/sccache.rs`, `tests/common` or the fork changed. Thus no truth below changed in behavior, and all 11 stay VERIFIED on the evidence of the full check.

**New evidence.** CI run 51737432788 on develop at edb1b19, job `sccache fork`: success. The log shows `Submodule path 'third_party/sccache': checked out '2c5d2d4d...'`, then `test result: ok. 789 passed; 0 failed`. The four cases of `direct_mode_does_not_share_a_path_define_that_reaches_the_object` are `ok`. This replaces these older statements in the body below: Evidence scope item 4, the "fork test not run here" part of Truth 10, the "Fork unit tests ... SKIP" row in Behavioral Spot-Checks, and the "fork unit tests" Info row in Anti-Patterns. The `rust.yml` row in Required Artifacts now also adds the `fork` job. The `rust` and `macos` jobs of this run were still running when I wrote this note, so I do not cite them. The PR runs of the two parent branches ended with success (#123 at 66d6f0d, #124 at 3512aa4).

**Not run by me:** no cargo, no measurements, no VMs.

## What changed since the last report (0a95b15..90a535b)

Code changes that touch phase 6 (the rest is docs, setup, the ccache helper and measure scripts):

- **PR #120, `crates/slicecache/src/compiler_version.rs` (new) and `cpp_paths.rs`.** The hook now gives `-ffile-prefix-map` only to a compiler that is GCC 8, Clang 10 or Apple clang 13 or newer. It asks the compiler (`--version`, and `-dumpversion` for GCC) and keeps the answer in a file per compiler under `<state folder>/compilers`. A probe that fails, takes more than 10 s, or gives an unknown text gives "no": no map and a key per folder (the `None` branch goes to `per_folder`). The probe runs last, only for GCC or Clang by name, so other compiles do not pay for it. A new compiler gets the same map as before, so sharing does not change for the supported compilers.
- **PR #121, `sccache_main.rs`.** The socket folder must be a real folder (not a link) that this user owns, with no group or other bits. Else the socket is `/dev/null/slicecache.sock`, no server listens, and the compile runs without the cache and says why. New tests in `tests/cpp_faults.rs`.
- **PR #106, `sccache_main.rs` and `config.rs`.** `config::socket_stem()` (BLAKE3) replaces `DefaultHasher` for the socket name, and `stop_old_server()` stops a server under the socket name of releases up to 0.4.0.
- **PR #106, `late_cache.rs` (same PR).** `LateCache::start` takes a `Counted`, which only `EarlyMisses::add_to` makes. The type now enforces that early misses are counted (review IN-03).
- **Fork 8331af9d..2c5d2d4d (PR #108; fork PRs #6, #7).** `c.rs`: a compile whose defines go into the key as written does no direct-mode lookup and writes no direct-mode entry; when only the text gives `AsWritten`, no entry is written either (review WR-01). `path_defines.rs`: `decide_on_args()` and `as_written_before_text()` are split out; `key_args` has one rule for all defines, with no `-Xclang` skip (WR-02); `-fembed-bitcode*` keeps defines as written (IN-02). `compiler.rs`: one new unit test only.
- **Tests.** `tests/cpp.rs`: the path-define test has a `pragma_y.c` case and an `-Xclang -DROOT=... -g3` case (clang only), and reads the objects of all miss cases (IN-05); new tests for the lock give-back, the warm-up and the old socket name. `tests/common/cpp.rs` gets socket paths from the crate (`slicecache::sccache_socket`, `crsh_socket`) instead of copying the hash.
- **`rust.yml`.** `curl --retry 3`, and no `head` in a pipe under pipefail (IN-04).
- **PR #109, `tests/sccache.rs`.** Only the teardown changed: it waits on the store lock with `common::wait_for_unlock`, and one test gives the lock back with `common::give_back` instead of `drop`. No assertion changed. (06-01 and 06-03 say this file is not edited; the edit is harness only, so the Rust truth still holds.)

Effect on the must-haves: no change widens sharing. #120 can only turn a shared key into a per-folder key (a miss), never the reverse. #121 can only turn a cached compile into an uncached one. The fork change removes direct-mode sharing for `AsWritten` compiles. All three fail to the safe side.

## Evidence scope

1. **Gate given by the caller, on this HEAD:** `cargo test --workspace --locked --no-fail-fast`, with `a_compile_never_reaches_another_sccache` skipped (port 4226). The log ends with `EXIT 0`. Totals: 505 passed, 0 failed, 1 ignored, 1 filtered out. The `slicecache` package alone: 276 passed (lib 109, `ccache` 11, `ccache_faults` 7, `ccache_helper` 11, `config` 10, `cpp` 21 with 1 filtered, `cpp_faults` 9, `daemon` 19, `damage` 3, `peers` 4, `sccache` 34, `setup` 22, `share_target` 12, `stats` 4). I did not run cargo myself.
2. **Per-test check:** I looked up in the log each test that a truth below cites. Each one shows `... ok` (the warm-up test shows `should panic ... ok`).
3. **Port-4226 test:** CI run 51730354642 on develop at 90a535b ended with `success` on both jobs. Its log shows `test a_compile_never_reaches_another_sccache ... ok` on `rust` (Linux) and on `macos`, and the two new #121 socket-folder tests `ok` on both.
4. **Fork unit tests are not in this gate.** The workspace excludes `third_party`, and the fork has no CI runs. So the fork tests (`path_defines`, `c.rs`, and the new `direct_mode_does_not_share_a_path_define_that_reaches_the_object`) were not run here. Fork PRs #6 and #7 claim 776 and 777 passed; that is a claim, not evidence. I read the fork diff `8331af9d..2c5d2d4d`. This does not block: the phase truths rest on the end-to-end tests in `tests/cpp.rs`, which run the fork code through the linked `sccache`, and direct mode stays off with slicecache storage (`direct_mode_stays_off`).
5. **Fork pin:** `git submodule status` shows 2c5d2d4d with no `+`/`-` marker; 2c5d2d4d is in `origin/slicecache-linked`.
6. **`verify.artifacts`:** 06-01 5/5, 06-02 3/3, 06-03 2/2 (exit 0). **`verify.key-links`:** 3/3, 2/2, 2/2. The PLANs have no `<human-check>` block.
7. **Sandbox and the probe cache:** `CppSandbox::command` starts from `env_clear()` and sets `HOME` to the sandbox and no `XDG_STATE_HOME`, so `config::state_folder()` (and the #120 answer files in it) is in the sandbox.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1/HARN-01/HARN-02: own store, `SLICECACHE_CONFIG`, socket, `SCCACHE_DIR`, linked `sccache`; no port 4226, user config or `~/Library/Caches`; teardown stops the server and ccache helpers | ✓ VERIFIED | `teardown_leaves_nothing_listening`, `ccache_stays_in_the_sandbox`, `the_lock_is_free_after_its_give_back_while_a_child_starts` ok in the gate. `a_compile_never_reaches_another_sccache` ok in CI at 90a535b on both OSes. The test helpers now take the socket paths from the crate, so they cannot drift from the program. The #120 answer files stay in the sandbox HOME (scope item 7). |
| 2 | SC2/CPP-01: `sccache cc ...` stored, second compile a hit | ✓ VERIFIED | `the_same_input_twice_is_a_hit` ok. |
| 3 | SC3/CPP-02/CPP-04: second clone hits, in-tree and out-of-tree; basedir is the project root; `.git`-less tree with the override | ✓ VERIFIED | `a_second_clone_gets_a_c_file_that_names_its_path`, `an_out_of_tree_build_beside_the_clone_is_shared`, `a_tree_without_git_uses_the_override`, `a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it` ok. These run with the real `cc`, which goes through the #120 probe; the hits prove that the probe said "yes" for it. CI at 90a535b ran them with GCC (Linux) and clang (macOS). |
| 4 | SC4/CPP-03: objects, `__FILE__`, debug info hold root-relative paths, no path of clone one, both spellings | ✓ VERIFIED | `a_root_with_two_spellings_is_shared`, the link-out test, `an_unused_path_define_is_shared_and_equals_a_build_without_the_cache` ok (hit object byte-equal to a native build, names no path of clone one). #120 units: `a_new_gcc_gets_the_map_and_is_probed_one_time` (map given, answer kept, probe runs once), `the_kind_and_version_come_from_the_version_text`, `the_floors_decide` ok. |
| 5 | SC5/CPP-05: after a hit from another folder `ninja -n` and `make -q` report no work | ✓ VERIFIED | `ninja_finds_no_work_after_a_hit_from_another_clone`, `make_finds_no_work_after_a_hit_from_another_clone` ok. |
| 6 | Path text the map does not cover (`-D` string, generated header) keeps the key per folder | ✓ VERIFIED | `a_path_in_a_define_or_header_keeps_the_key_per_folder` and `a_path_define_that_reaches_the_object_stays_per_folder` ok. The second test now also has `pragma_y.c` and, with clang, `-Xclang -DROOT=... -g3`; only the control hits, and the objects of all miss cases name no path of clone one. |
| 7 | A user-set `SCCACHE_BASEDIRS` (also empty) switches the rule off | ✓ VERIFIED | `a_user_basedir_switches_the_rule_off` in `tests/cpp.rs` (sets `SCCACHE_BASEDIRS` to the empty value) and the unit test of the same name ok; the check is still first in the hook. |
| 8 | No `.git`, no override: second folder misses; a compiler not known as GCC/Clang, or too old, gets a key per folder | ✓ VERIFIED | `a_tree_without_git_or_override_is_kept_per_folder`, `another_compiler_gets_no_map_and_a_key_per_folder`, `a_cwd_of_slash_gives_a_key_per_folder` ok. New with #120: `a_gcc_older_than_8_gets_no_map_and_its_compile_works`, `a_slow_compiler_is_no_and_its_answer_is_not_kept`, `a_program_that_is_not_found_is_no` ok; the "no" answer goes to `per_folder` (code read, `cpp_paths.rs` ~418-428). |
| 9 | Non-C-family lines get an empty `SCCACHE_BASEDIRS`; rustc lines unchanged (also with an `@argfile`) | ✓ VERIFIED | `other_lines_get_no_basedir_and_no_map`, `rustc_lines_do_not_change`, `rustc_with_an_argument_file_does_not_change` ok. |
| 10 | Direct mode stays off with slicecache storage | ✓ VERIFIED | `direct_mode_stays_off` ok (`direct_cache_hits == 0`). The fork now also refuses direct mode for `AsWritten` compiles (code read; fork test not run here). |
| 11 | Rust builds unchanged; fork commits pushed | ✓ VERIFIED | `tests/sccache.rs` 34 passed; its PR #109 edit is teardown only, no assertion changed; fork 2c5d2d4d is in `origin/slicecache-linked`; submodule status is clean. |

**Score:** 11/11 truths verified (0 present, behavior-unverified)

### Advisory (New Scope, Unevidenced)

None.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache/src/compiler/compile_hook.rs` | `CompileHook` trait, `NoHook` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/lib.rs` | `main_with_hooks` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/commands.rs` | hook called in `Command::Compile` | ✓ VERIFIED | unchanged |
| `third_party/sccache/src/compiler/c.rs` | `holds_basedir` check, rule K wiring | ✓ VERIFIED | adds the direct-mode guard (`as_written_before_text`, and `preprocessor_key = None` on `AsWritten`) |
| `third_party/sccache/src/compiler/path_defines.rs` | rule K | ✓ VERIFIED | `decide_on_args` split out; `key_args` one rule; `-fembed-bitcode*` |
| `third_party/sccache/src/server.rs` | bind before storage | ✓ VERIFIED | unchanged |
| `crates/slicecache/src/cpp_paths.rs` | full rule, `CppPaths` hook | ✓ VERIFIED | takes a `PrefixMapSupport`; wired from `sccache_main.rs` with `ProbedCompilers` |
| `crates/slicecache/src/compiler_version.rs` | version floor for the map (#120) | ✓ VERIFIED | substantive (probe, timeout, kept answers); `mod compiler_version` in `lib.rs`; used by `sccache_main.rs` and `cpp_paths.rs` |
| `crates/slicecache/src/late_cache.rs` | put waits for open; `EarlyMisses` | ✓ VERIFIED | `Counted` type; `open()` in `sccache_main.rs` returns it |
| `crates/slicecache/src/sccache_main.rs` | `CppPaths` into `main_with_hooks` | ✓ VERIFIED | plus `usable()`/`own_private_dir()` socket-folder check (#121) |
| `crates/slicecache/tests/common/cpp.rs` | `CppSandbox`, teardown | ✓ VERIFIED | teardown waits on the store lock with `wait_for_unlock` |
| `crates/slicecache/tests/cpp.rs` | end-to-end tests | ✓ VERIFIED | 22 tests (21 in the gate, 1 CI-only on port 4226) |
| `.github/workflows/rust.yml` | ninja, ccache required | ✓ VERIFIED | retry and pipefail fixes only |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| `sccache_main.rs` | `cpp_paths::CppPaths` | `CppPaths::new(RealFs, ProbedCompilers, ...)` into `main_with_hooks` | ✓ WIRED | `verify.key-links` 7/7 over the three PLANs |
| `cpp_paths.rs` | `compiler_version::ProbedCompilers` | `self.compilers.takes_prefix_map(...)` filter before the map | ✓ WIRED | "no" goes to `per_folder` |
| fork `c.rs` | `path_defines::decide` / `as_written_before_text` | key and direct-mode decision | ✓ WIRED | code read |
| `sccache_main.rs` `open()` | `LateCache::start` | `Counted` from `EarlyMisses::add_to` | ✓ WIRED | type-checked by the gate build |

### Data-Flow Trace (Level 4)

Not applicable (no rendered UI). The path compile -> hook -> key -> slicecache store -> hit in clone two is run end to end by the integration tests, which read the object bytes of clone two.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Whole workspace | caller's gate, `cargo test --workspace --locked --no-fail-fast` (port-4226 test skipped) | 505 passed, 0 failed, 1 ignored, 1 filtered; `EXIT 0` | ✓ PASS |
| C/C++ integration tests | same gate, `tests/cpp.rs` | 21 passed, 0 failed, 1 filtered | ✓ PASS |
| Socket-folder faults (#121) | same gate, `tests/cpp_faults.rs` | 9 passed, 0 failed | ✓ PASS |
| Port-4226 isolation | CI run 51730354642 at 90a535b | `ok` on Linux and macOS | ✓ PASS |
| Fork unit tests | not run (outside the workspace, no fork CI) | - | ? SKIP (not needed for a truth) |

### Probe Execution

No probes declared; none apply. Skipped.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| HARN-01 | 06-01 | Own store, config, socket, SCCACHE_DIR, linked sccache | ✓ SATISFIED | Truth 1 |
| HARN-02 | 06-01 | Teardown stops sccache server and ccache helpers | ✓ SATISFIED | Truth 1 |
| CPP-01 | 06-01 | `sccache cc` stored, second compile a hit | ✓ SATISFIED | Truth 2 |
| CPP-02 | 06-02 | Project root as basedir, override for no `.git` | ✓ SATISFIED | Truths 3, 8 |
| CPP-03 | 06-02, 06-03 | `-ffile-prefix-map` for both spellings | ✓ SATISFIED | Truths 4, 6 (for GCC 8, Clang 10, Apple clang 13 and newer; older compilers get a key per folder, see Truth 8) |
| CPP-04 | 06-02, 06-03 | Second clone hits in and out of tree, no path of clone one | ✓ SATISFIED | Truths 3, 4, 6 |
| CPP-05 | 06-03 | `ninja -n`/`make -q` no work after a hit | ✓ SATISFIED | Truth 5 |

All 7 IDs appear in plan frontmatter (06-01: HARN-01, HARN-02, CPP-01; 06-02: CPP-02, CPP-03, CPP-04; 06-03: CPP-05, CPP-03, CPP-04) and are `[x]`/Complete in REQUIREMENTS.md. No orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| changed files (`compiler_version.rs`, `config.rs`, `lib.rs`, `cpp_paths.rs`, `late_cache.rs`, `sccache_main.rs`, `rust.yml`, `tests/cpp.rs`, `tests/sccache.rs`, `tests/cpp_faults.rs`, `tests/common/*.rs`, fork `c.rs`/`path_defines.rs`/`compiler.rs` diff) | - | TBD/FIXME/XXX/TODO/HACK | none | No marker found. |
| review WR-01, WR-02, IN-01..IN-05 | - | earlier warnings and info | closed | 06-REVIEW-DISPOSITION.md: 7 findings, 0 open. I read the code of WR-01, WR-02, IN-02 (fork diff), IN-03 (`Counted`), IN-04 (`rust.yml`, `prefix_maps`) and IN-05 (miss objects read in `tests/cpp.rs`). |
| `compiler_version.rs` | 27-31 | A probe that times out (10 s) gives a per-folder key for that compile | ℹ️ Info | A miss only, never a wrong hit. A good answer is kept, so this is paid once per compiler. |
| fork unit tests | - | Not run by the workspace gate, and the fork has no CI | ℹ️ Info | Fork test results come only from PR claims. Not a phase gap, because the phase truths rest on the end-to-end tests. |

### Human Verification Required

None.

### Gaps Summary

No gaps. Since the last report, PR #120 (compiler version floor), PR #121 (socket folder check), PR #106 (`Counted`, BLAKE3 socket names), PR #109 (test teardown) and the fork change (direct-mode guard, one rule in `key_args`, `-fembed-bitcode`) changed covered files. Each change fails to the safe side: a miss or an uncached compile, never a shared key that carries a path of clone one. All 11 truths and all 7 requirement IDs hold on 90a535b. The workspace gate ended `EXIT 0` (505 passed, 0 failed), and CI at 90a535b ran the port-4226 test `ok` on both OSes. All review findings for phase 6 are closed.

---

_Verified: 2026-12-25T06:15:54Z (delta at edb1b19); full check 2026-12-25T05:26:32Z at 90a535b_
_Verifier: Claude (gsd-verifier)_
