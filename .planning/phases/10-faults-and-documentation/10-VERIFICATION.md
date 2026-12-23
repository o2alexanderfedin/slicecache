---
phase: 10-faults-and-documentation
verified: 2026-12-23T09:40:24Z
status: passed
score: 16/16 must-haves verified (the option P must-have dropped by owner decision)
verified_head: 99e68e5d55ed31718ef33ad5679160cdcb454820
covered_files:
  - .planning/phases/10-faults-and-documentation/10-01-PLAN.md
  - .planning/phases/10-faults-and-documentation/10-01-SUMMARY.md
  - .planning/phases/10-faults-and-documentation/10-02-PLAN.md
  - .planning/phases/10-faults-and-documentation/10-02-SUMMARY.md
  - .planning/phases/10-faults-and-documentation/10-03-PLAN.md
  - .planning/phases/10-faults-and-documentation/10-03-SUMMARY.md
  - README.md
  - crates/slicecache/tests/ccache_faults.rs
  - crates/slicecache/tests/ccache_helper.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/cpp_faults.rs
  - docs/cpp.md
covered_digest: "v4:sha256:fb1712432441e0751938bedf63a353bae6f55f60520098e9a57bab7411fade45"
behavior_unverified: 0
overrides_applied: 0
dropped:
  - must_have: "10-01: with SLICECACHE_CPP_PATH_SWAP=all and no server able to start, a program built from a path define runs and prints a path that names the same folder as the define"
    requirement: CPATH-03
    by: owner decision 2026-12-23 (REQUIREMENTS.md lines 46 and 89; PR #72, merged 2026-12-23T08:53:29Z)
    reason: "Option P was removed from the code (commit ccc15ab), and its fault test went with it. The verifier did not accept this; it follows the recorded owner decision, as 08.1-VERIFICATION.md did. The owner may review it."
---

# Phase 10: Faults and Documentation Verification Report

**Phase Goal:** On both C/C++ paths, a slicecache fault never breaks a build, and a user can read how to set up C/C++ caching and what its limits are.
**Verified:** 2026-12-23T09:40:24Z, at commit 99e68e5 (head of PR #73, branch `feature/v1.1-phase-10-w2`)
**Status:** passed
**Re-verification:** No (initial verification)

## Goal Achievement

### Observable Truths

Roadmap success criteria first (the contract), then the plan truths that add detail.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| SC1 | On the sccache path and on the ccache path, a stopped, slow or full slicecache makes the compile a miss: the build ends with success and gives correct objects | ✓ VERIFIED | `cpp_faults.rs` 7/7 and `ccache_faults.rs` 7/7 pass in the local gate run (macOS, ccache 4.14.3, `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache`, so no ccache test can skip). CI at 99e68e5 also passes all 14 on Linux (`rust` job, ubuntu-latest, pinned ccache 4.14.4, tools required) and on macOS. Each test asserts exit 0, byte-equal objects, and a sign of the fault (rows 1 to 12 below) |
| SC2 | With a slow slicecache, a `get` from ccache gives up before the 10 s data timeout of ccache | ✓ VERIFIED | `a_paused_owner_ends_a_get_before_the_data_timeout`, run alone: "the compile took 5.155606683s"; it asserts that `remote_storage_timeout` does not change (ccache's own 10 s counter), that `remote_storage_error` goes up, and that the helper log has `did not answer in 5 s`. `GET_DEADLINE` = 5 s, `PUT_DEADLINE` = 8 s in `ccache_helper/owner.rs`. The put test, run alone: "8.000001277s after the compile", timeout counter unchanged |
| SC3 | The documentation tells how to use the C/C++ launcher and ccache, says that objects and debug info hold paths relative to the project root, says that all peers need the same toolchain, and gives the limits (GUI IDEs, existing build trees) | ✓ VERIFIED | `docs/cpp.md`: "Switch it on/off", "Make and other build tools", "ccache", "Paths in objects and debug info" (line 98), "Share with other machines" (lines 116 to 122), "Limits" (IDE line 130, build folders line 131, D-06 line 136, D-08 line 137). Each text and time was compared with the code (see "Docs against code" below). README links the page from the status line, install text, install table, What to know and Tools |
| 1 | 10-01: server killed by `kill -9` during `make -j4` of 16 files: make exits 0, objects byte-equal to plain `cc` plus the two path maps, `compiling locally` on stderr | ✓ VERIFIED | `a_server_killed_during_a_parallel_build_does_not_stop_it` passes; it also proves that the next server gets hits |
| 2 | 10-01: store held by `slicecache daemon`, store folder mode 0755, no server can start: exit 0, byte-equal object, `slicecache: none, because` or `compiling locally` | ✓ VERIFIED | `a_store_that_slicecache_daemon_has_does_not_stop_a_compile`, `a_store_folder_that_others_can_open_does_not_stop_a_compile`, `a_compile_runs_locally_when_no_server_can_start` pass |
| 3 | 10-01: with `SLICECACHE_CPP_PATH_SWAP=all` and no server, a program from a path define finds its data | DROPPED (owner decision) | Option P (CPATH-03) was dropped by the owner on 2026-12-23 and removed from the code (PR #72). The test went with the feature. Not counted in the score. See `dropped:` in the frontmatter |
| 4 | 10-01: `SLICECACHE_MAX_STORE_BYTES=1`: exit 0, `refused` >= 1, `entries` 0, the same compile again is no hit, both objects byte-equal | ✓ VERIFIED | `a_full_store_does_not_stop_a_compile_and_stores_nothing` (cpp_faults.rs) passes |
| 5 | 10-01: store lock held by the test: compile < 15 s, byte-equal, `--show-stats` names the busy store; after release the store opens again and a new compile is stored | ✓ VERIFIED | `a_store_that_is_busy_at_the_start_holds_a_compile_for_a_short_time` passes; the late_cache unit test `a_store_that_stays_busy_is_a_miss_after_a_limit_and_is_used_when_it_is_free` passes |
| 6 | 10-01: peer server paused with SIGSTOP: compile in the other sandbox < 10 s, no new hit, no new received bytes, byte-equal; `SIGCONT` before teardown | ✓ VERIFIED | `a_paused_peer_holds_a_compile_for_a_short_time` passes. The test first proves a peer hit (`bytes_served_peers` > 0), then checks that the paused compile leaves `hits` at 1 and `bytes_received` unchanged (stronger than the plan's "0 received bytes", which the plan got wrong: peers exchange bytes before the pause). `Paused` sends `-CONT` on drop and is declared after the sandboxes |
| 7 | 10-01: `tests/cpp.rs` and `tests/sccache.rs` still pass; no server or paused process stays | ✓ VERIFIED | cpp 19/19, sccache 34/34 in the gate run. After all runs, `ps` shows no process from this worktree's target and none with a `/tmp/slc-` path |
| 8 | 10-03: owner paused during a get: exit 0 in < 10 s, `remote_storage_timeout` unchanged, `remote_storage_error` up, object byte-equal | ✓ VERIFIED | See SC2. Wall assert is 10 s + 5 s `LOADED` margin; the exact 10 s check is ccache's own counter |
| 9 | 10-03: owner paused after the get and before the put: exit 0, put part < 10 s, timeout counter unchanged, object byte-equal | ✓ VERIFIED | `a_paused_owner_ends_a_put_before_the_data_timeout`: put part 8.0 s; log has `did not answer in 8 s` |
| 10 | 10-03: `max_store_bytes = 1` in the `@config` file: exit 0, `refused` >= 1, no remote hit on the next compile, objects byte-equal | ✓ VERIFIED | `a_full_store_does_not_stop_a_compile_and_stores_nothing` (ccache_faults.rs) passes; it also checks `remote_storage_error` = 0 (a full store is not a fault for ccache) |
| 11 | 10-03: owner killed and helper killed during a parallel ccache build: make exits 0, all objects byte-equal | ✓ VERIFIED | `an_owner_killed_during_a_parallel_build_does_not_stop_it` (new owner PID, 0 timeouts, path works again) and `a_helper_killed_during_a_parallel_build_does_not_stop_it` (a second helper start line, path works again) pass |
| 12 | 10-03: owner cannot open the store (mode 0755): exit 0 in < 10 s, `remote_storage_error` >= 1, byte-equal | ✓ VERIFIED | `an_owner_that_cannot_open_the_store_costs_a_compile_one_wait` passes; it asserts `remote_storage_timeout` = 0 |
| 13 | 10-03: docs/cpp.md ccache part: `setup --ccache`, what it writes, compression off, `remote_only`, ccache 4.13+, missing-helper limit, fault cost, old helpers after an upgrade, not two caches in one build | ✓ VERIFIED | docs/cpp.md lines 58 to 94 and 137 to 138, compared with `setup.rs` and `setup/ccache.rs` (below) |
| 14 | 10-03: each fault sentence of docs/cpp.md and README.md agrees with what the tests proved | ✓ VERIFIED | Each sentence of "When slicecache fails" maps to a passing test or a constant (table below) |

Plan 10-02 truths (README link, on/off texts, paths, toolchain, limits, faults with time limits, links resolve) are covered by SC3, rows 13 and 14, and the link check below.

**Score:** 16/16 truths verified (the 17 rows above less the dropped row 3; 0 present, behavior-unverified). Rows 8, 13 and 14 overlap SC2 and SC3 and are counted as separate rows.

**Plan wording deviation (not a gap).** The truths of plan 10-03 say "byte-equal to a plain compile". The tests compare with the same line through ccache with no remote storage, an own empty cache folder and `CCACHE_RECACHE=1`, because ccache adds `-fdiagnostics-urls=always` for GCC and GCC writes it into `DW_AT_producer` (stock ccache does the same). The reference runs the real compiler with no cache lookup, so it is the correct object; SC1 asks for "correct objects", and that holds.

### Docs against code

| Doc text (docs/cpp.md) | Code | Match |
|---|---|---|
| Store busy at start holds a compile "about 5 seconds"; server tries again "every 10 seconds" | `PATIENCE` 5 s, `FIRST_RETRIES` 50 ms, `LATER_RETRIES` 10 s (`late_cache.rs:13-15`) | yes |
| Peer: at most 1 s for a find, 30 s for a copy, then not asked for 30 s | `FIND_WAIT` 1 s, `COPY_WAIT` 30 s, `REST` 30 s (`slicecache-core/src/fetch.rs:16-24`) | yes |
| sccache waits at most 60 s for a cache read | `DEFAULT_CACHE_READ_TIMEOUT` 60 s (`third_party/sccache/src/compiler/compiler.rs:253`, unit test at line 2210; the fork is not a workspace member, so this is code evidence) | yes |
| ccache helper: get 5 s, put 8 s, then errors at once for 2 s | `GET_DEADLINE` 5 s, `PUT_DEADLINE` 8 s, `FAULT_MEMORY` 2 s (`ccache_helper/owner.rs:18-23`); unit tests `a_get_ends_at_its_deadline_and_a_put_at_its_own`, `after_a_timeout_requests_answer_err_at_once_for_a_while` pass | yes |
| D-06 hung server: client has no time limit for the server's answer | `do_compile` in `third_party/sccache/src/commands.rs:740-755`: local compile only on an I/O error of `request_compile`, no deadline | yes |
| D-08 missing helper fails each compile; a new shell is safe because `env.sh` is guarded | `if [ -x <helper> ]` group (`setup/ccache.rs:74`); tests `a_missing_helper_path_is_a_build_error` (ccache.rs) and `a_new_shell_builds_with_plain_ccache_when_the_helper_is_gone` pass | yes |
| A helper that does not start costs 10 s and `remote_storage_timeout` | `a_helper_that_exits_at_start_costs_one_wait` passes | yes |
| Toolchain rule: same compiler, headers/SDK, flags, else no hits, never wrong ones | the C key is `HashKeyParams::new(&self.executable_digest, language, &common_and_arch_args, &preprocessor_output)` (`third_party/sccache/src/compiler/c.rs:712-716`): the compiler file digest, the flags and the text after the preprocessor (which holds the system headers) | yes |
| Relative paths: `-ffile-prefix-map=<root>=.` for both spellings; root order `SLICECACHE_PROJECT_ROOT` (absolute, holds the source), nearest `.git`, then the cwd; `SCCACHE_BASEDIRS` off switch; five user maps stop the rule | `cpp_paths.rs` module comment lines 1-26, `PROJECT_ROOT` check with `is_absolute()` (line 337), `USER_MAPS` (5 flags) | yes |
| Path maps only for cc, c++, gcc, g++, clang, clang++, with a target prefix or a version suffix | `MAP_COMPILERS` and `takes_prefix_map` (`cpp_paths.rs:141-160`) | yes |
| Profile files per shell (zsh `.zshenv` and `$ZDOTDIR/.zshenv`; bash `.bashrc` plus first login file; sh/dash/ksh `.profile`) | `setup/launcher.rs:100-114` | yes |
| Printed texts: `C/C++:` line, reconfigure text with `-DCMAKE_C_COMPILER_LAUNCHER=`, `unset CMAKE_C_COMPILER_LAUNCHER CMAKE_CXX_COMPILER_LAUNCHER`, `unset` of the three ccache variables | `setup.rs:123-129, 223, 250-253` | yes |
| `setup --ccache` refuses with no ccache or ccache < 4.13; URL `slicecache://local helper=... @config=... @store=...`; `CCACHE_REMOTE_ONLY=1`, `CCACHE_NOCOMPRESS=1`; a later setup keeps the group; each setup stops old helpers with `ccache --stop-storage-helpers` | `setup.rs:313-358`, `setup/ccache.rs:24,61,74`, `launcher::with_group` keeps other groups, `stop_helpers` loop at `setup.rs:205-214` | yes |
| The helper's server does not stop after 10 minutes idle | `ccache_helper/start.rs:35` sets `SCCACHE_IDLE_TIMEOUT=0` | yes |
| `CCACHE_*` warning does not fire for slicecache's own three variables | `setup/conflicts.rs:171` excludes `ccache::VARIABLES` | yes |

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/tests/cpp_faults.rs` | launcher-path fault matrix | ✓ VERIFIED | 262 lines, 7 tests (stopped 4 with option P gone: killed, daemon, mode, no server; slow 2; full 1), contains `compiling locally` |
| `crates/slicecache/tests/common/cpp.rs` | `prefix_maps`, `Paused` (`-CONT` on drop), `pid_on`, `slow_compiler`, `wait_at_least`, `poll`, `lines`, `make` | ✓ VERIFIED | used by both fault files |
| `crates/slicecache/tests/ccache_faults.rs` | ccache-path fault matrix | ✓ VERIFIED | 481 lines, 7 tests, contains `remote_storage_timeout` |
| `docs/cpp.md` | the C and C++ page | ✓ VERIFIED | 159 lines; contains `cpp-relocatable-paths.md` and `setup --ccache` |
| `README.md` | status line, install table, tools; links to docs/cpp.md | ✓ VERIFIED | lines 5, 17, 21, 22, 61, 225 |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| cpp_faults.rs | common/cpp.rs | `CppSandbox::new`, `prefix_maps`, `Paused`, `pid_on` | WIRED | `use common::cpp::{...}` line 8 |
| cpp_faults.rs | sccache_main.rs (linked sccache) | `CARGO_BIN_EXE_sccache`, `compiling locally` | WIRED | lines 33, 88, 152 |
| cpp_faults.rs | late_cache.rs | busy-store test, `another slicecache daemon` | WIRED | lines 199-217 |
| ccache_faults.rs | common/cpp.rs | `with_ccache`, `Paused`, `pid_on`, `slow_compiler` | WIRED | lines 9-11, 34 |
| ccache_faults.rs | ccache-storage-slicecache | `CARGO_BIN_EXE_ccache-storage-slicecache`, `use_ccache_helper` sets `CCACHE_REMOTE_STORAGE` | WIRED | lines 16, 46 |
| README.md | docs/cpp.md | links | WIRED | all relative links of both files resolve (checked) |
| docs/cpp.md | cpp-relocatable-paths.md, measurements/path-defines.md, measurements/cmake-front.md | links | WIRED | resolve |

### Data-Flow Trace (Level 4)

Not applicable: tests and documentation, no rendered dynamic data.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Build | `cargo build --workspace --all-targets --locked -j 4` | last line "Finished `dev` profile ... in 3m 36s" (warnings only in the fork lib, which has its own lint rules) | ✓ PASS |
| Workspace gate | `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache nice -n 15 cargo test --workspace --locked -j 4 -- --test-threads=4` | exit 0; cpp_faults 7, ccache_faults 7, ccache 9, ccache_helper 8, cpp 19, sccache 34, stats 4, lib 81, core engine 48 passed | ✓ PASS |
| Paused get (SC2) | `cargo test -p slicecache --test ccache_faults -- --exact a_paused_owner_ends_a_get_before_the_data_timeout --nocapture` | 5.16 s, passed | ✓ PASS |
| Paused put | same, `a_paused_owner_ends_a_put_before_the_data_timeout` | put part 8.0 s, passed | ✓ PASS |
| Clippy | `cargo clippy --workspace --all-targets --locked -j 4 -- -D warnings` | last line "Finished `dev` profile ... in 1m 42s", no warning or error lines (the exit code was not captured in zsh; with `-D warnings` a warning would stop before "Finished") | ✓ PASS |
| Format | `cargo fmt --all --check` | exit 0 | ✓ PASS |
| Architecture | `scripts/check-architecture.sh` | "architecture rules hold" | ✓ PASS |
| Linux | CI `rust` job (ubuntu-latest, ccache 4.14.4, `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache`) at 99e68e5 | pass; log shows all 14 fault tests `ok` | ✓ PASS |
| Leftover processes | `ps -axo pid,stat,command` filtered on this worktree and `/tmp/slc-` | none | ✓ PASS |

Load average was about 30 to 36 during the runs. The Linux result comes from CI on the same commit; the OrbStack VM was not used in this verification.

### Probe Execution

No probes declared; none apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CFLT-01 | 10-01, 10-03 | On both paths, a stopped, slow or full slicecache makes the compile a miss, never a build error, and a `get` gives up before ccache's 10 s data timeout | ✓ SATISFIED | SC1, SC2, rows 1 to 12. The one build error (a missing ccache helper with the helper URL form) is owner decision D-08, documented as a limit |
| CFLT-02 | 10-02, 10-03 | Docs: launcher and ccache use, debug-path rule, same toolchain, limits (GUI IDEs, existing build trees) | ✓ SATISFIED | SC3, rows 13, 14 |

No orphaned requirements: REQUIREMENTS.md maps only CFLT-01 and CFLT-02 to Phase 10.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (none) | | `TBD`, `FIXME`, `XXX`, `TODO`, `HACK`, `PLACEHOLDER` | | no match in the six changed files |
| docs/cpp.md | 157 | "No store ... the helper answers with an error in at most 5 seconds" names the get deadline only; a put would wait 8 s | ℹ️ Info | ccache sends the get first and stops using the remote storage for that compile after an error, so a compile sees the 5 s; no change needed |

### Human Verification Required

None.

### Gaps Summary

No gaps. Both C/C++ paths have a full fault matrix with tests that run real tools (sccache fork, ccache 4.14, make) and pass on macOS and Linux. Each fault gives exit 0 and the correct object, and each test checks a sign that the fault fired. The ccache get and put end before ccache's 10 s timeout, checked by ccache's own `remote_storage_timeout` counter. `docs/cpp.md` matches the code for every time limit, printed text and rule, and states D-06 and D-08 as limits by owner decision. One plan truth (the option P fault test) is dropped, not verified, because the owner removed option P on 2026-12-23; the owner may review this.

---

_Verified: 2026-12-23T09:40:24Z_
_Verifier: Claude (gsd-verifier)_
