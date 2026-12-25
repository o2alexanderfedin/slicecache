---
phase: 10-faults-and-documentation
verified: 2026-12-25T15:41:45Z
verified_head: 97a8722
status: passed
score: 16/16 must-haves verified (the option P must-have dropped by owner decision)
covered_files:
  - .planning/phases/10-faults-and-documentation/10-01-PLAN.md
  - .planning/phases/10-faults-and-documentation/10-01-SUMMARY.md
  - .planning/phases/10-faults-and-documentation/10-02-PLAN.md
  - .planning/phases/10-faults-and-documentation/10-02-SUMMARY.md
  - .planning/phases/10-faults-and-documentation/10-03-PLAN.md
  - .planning/phases/10-faults-and-documentation/10-03-SUMMARY.md
  - README.md
  - crates/slicecache-core/src/fetch.rs
  - crates/slicecache-store-slicefs/src/folder.rs
  - crates/slicecache/src/ccache_helper/owner.rs
  - crates/slicecache/src/compiler_version.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/cpp_paths.rs
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/ccache_faults.rs
  - crates/slicecache/tests/ccache_helper.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/cpp_faults.rs
  - docs/cpp.md
covered_digest: "v4:sha256:57a0d39da7c69524aa576dfcc738922f494bcb9db1fb5764388130be9e3b17a1"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: passed
  previous_score: 16/16
  previous_head: df2aebd (and edb1b19 before it)
  gaps_closed: []
  gaps_remaining: []
  regressions: []
  advisories_closed:
    - "docs/cpp.md l.168 said 'The ccache helper does the same check on this folder', but the helper followed a symbolic link: closed by commit dfdb219. owner.rs open_folder now uses symlink_metadata, refuses a link, and uses the same config::own_real_folder as sccache_main.rs own_private_dir. Test a_socket_folder_that_is_a_symbolic_link_is_refused passed."
    - "The cpp_faults.rs list in 'When slicecache fails' did not name the socket folder case: closed at 97a8722. docs/cpp.md l.176 now says: 'Two more tests there give the launcher a socket folder that other users can open: the compile runs without the cache, and stderr says why'. This matches a_socket_folder_that_others_can_open_is_not_used and a_socket_in_a_folder_that_others_can_open_gets_no_connect (both assert 'without the cache' in stderr; the first also asserts the chmod 700 fix and that no server starts)."
    - "docs/cpp.md said a source in an extra root with no .git above it 'has that folder as its root', but the cwd comes first: closed at 97a8722. l.135 now adds 'unless the working folder of the compile holds the source: then the working folder is the root', which is the order of cpp_paths.rs root() (PROJECT_ROOT, .git, cwd, then extra roots; with no .git, the first two do not apply)."
dropped:
  - must_have: "10-01: with SLICECACHE_CPP_PATH_SWAP=all and no server able to start, a program built from a path define runs and prints a path that names the same folder as the define"
    requirement: CPATH-03
    by: owner decision 2026-12-23 (REQUIREMENTS.md lines 46 and 89; PR #72)
    reason: "Option P was removed from the code, and its fault test went with it. REQUIREMENTS.md lines 46 and 89 still record CPATH-03 as dropped at df2aebd."
---

# Phase 10: Faults and Documentation Verification Report

**Phase Goal:** On both C/C++ paths, a slicecache fault never breaks a build, and a user can read how to set up C/C++ caching and what its limits are.
**Verified:** 2026-12-25T15:41:45Z, delta at HEAD `97a8722` (branch `bugfix/final-reverify`). The full check before it was at `df2aebd` (2026-12-25T15:28:03Z).
**Status:** passed
**Re-verification:** Yes. The previous report (passed, 16/16, at `edb1b19`) had no gaps. It became stale because covered files changed in PRs #126 to #133.

## Delta re-verification at `97a8722` (2026-12-25T15:41:45Z)

`git diff --stat 5e7097e 97a8722`: `tests/cpp.rs` (+40, a phase 8.1 test), `docs/cpp.md`
(2 lines), `docs/measurements/cmake-front.md` (2 lines, not a covered file of this phase). No
code file and no fault test changed, so the fault matrix results of `df2aebd` (9 and 7 passed)
still apply.

| Doc line | New text | Code or test | Match |
|----------|----------|--------------|-------|
| l.135 | A source in an extra root with no `.git` above it has that folder as its root, "unless the working folder of the compile holds the source: then the working folder is the root" | `cpp_paths.rs` `root()`: `SLICECACHE_PROJECT_ROOT` (when it holds the source), then the nearest `.git`, then the cwd when it holds the source, then the first extra root that holds the source | yes (exact) |
| l.176 | "Two more tests there give the launcher a socket folder that other users can open: the compile runs without the cache, and stderr says why (see Limits)" | `cpp_faults.rs:150` `a_socket_folder_that_others_can_open_is_not_used` (asserts `chmod 700 <folder>` and `without the cache` in stderr, `--start-server` fails, no socket in the folder) and `:173` `a_socket_in_a_folder_that_others_can_open_gets_no_connect` (asserts `without the cache`, the listener gets no connect) | yes. The text makes no object claim for them; `compile_a` also compares the object with a reference, so the text says less than the tests check, not more |

Both advisories of the `df2aebd` report are closed (see the frontmatter). The new sentence keeps
"no fault stops a build" true: both cases end in a compile without the cache.

Result: passed, 16/16, no advisory left.

## What changed from `edb1b19` to `df2aebd`

`git diff --stat edb1b19 df2aebd` on the covered files:

- **`ccache_helper/owner.rs` (commit `dfdb219`):** `open_folder` uses `symlink_metadata` and refuses a symbolic link as the owner socket folder; the owner and mode check moved to `config::own_real_folder`. A refused folder gives a `Fault`, so ccache gets an error answer (a miss) and compiles. This only adds a refusal that ends in a compile without the remote cache, never a build error. `GET_DEADLINE` 5 s, `PUT_DEADLINE` 8 s, `FAULT_MEMORY` 2 s and `LATE_OWNER_MEMORY` 30 s are unchanged (`owner.rs:19-28`).
- **`config.rs`, `sccache_main.rs`:** `own_real_folder` is shared; `own_private_dir` gives the same result as before (`is_dir()` and owner uid on `symlink_metadata`). `SLICECACHE_EXTRA_ROOTS` is not given to the server of the helper.
- **`cpp_paths.rs` (commit `e579906`):** `SLICECACHE_EXTRA_ROOTS`. A bad entry (not absolute, `/`, not resolvable, holds `:` or `=`) is skipped: `extra_roots` keeps only folders for which `spellings` gives a value. So no new error path: the comment "No fault here may stop a build" still holds.
- **`docs/cpp.md`:** the CPU sentence (l.3), the new section "A dependency outside the project" (l.122-137), and `SLICECACHE_EXTRA_ROOTS` in the list of settings that the helper does not give to its server (l.83).
- **`.planning`:** `requirements-completed` lines in the three SUMMARY files: 10-01 `[]`, 10-02 `[]`, 10-03 `[CFLT-01, CFLT-02]`, with comments that say 10-03 finished both. This agrees with the PLAN `requirements` lines.
- **Not changed:** `README.md`, `fetch.rs`, `folder.rs`, `late_cache.rs`, `compiler_version.rs`, the four test files.

## Test evidence

Local run by the verifier at HEAD `df2aebd` (`RUSTC_WRAPPER=`, `CARGO_BUILD_JOBS=4`,
`SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache`, real ccache 4.14.3, cmake and ninja on `PATH`):

| Command | Result |
|---------|--------|
| `cargo test -p slicecache --locked --test cpp_faults` | 9 passed |
| `cargo test -p slicecache --locked --test ccache_faults` | 7 passed |
| `cargo test -p slicecache --locked --test ccache_helper` | 11 passed |
| `cargo test -p slicecache --locked --test ccache` | 11 passed |
| `cargo test -p slicecache --locked --test cpp -- --skip a_compile_never_reaches_another_sccache` | 22 passed, 1 filtered |
| `cargo test -p slicecache --locked --test sccache` | 34 passed |
| `cargo test -p slicecache --locked --lib` | 112 passed |

CI run 51804177451 (PR #133, same Rust code as HEAD except the version number): jobs `rust` and
`macos` passed; `a_compile_never_reaches_another_sccache ... ok` on both.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| SC1 | On the sccache path and on the ccache path, a stopped, slow or full slicecache makes the compile a miss: the build ends with success and gives correct objects | VERIFIED | `cpp_faults.rs` 9 passed and `ccache_faults.rs` 7 passed locally at this HEAD. Each test asserts exit 0, byte-equal objects (`objects_are_right` / `object_is_right`), and a sign that the fault fired |
| SC2 | With a slow slicecache, a `get` from ccache gives up before the 10 s data timeout of ccache | VERIFIED | `a_paused_owner_ends_a_get_before_the_data_timeout` passed; `GET_DEADLINE` 5 s, `PUT_DEADLINE` 8 s |
| SC3 | The documentation tells how to use the C/C++ launcher and ccache, says that objects and debug info hold paths relative to the project root, says that all peers need the same toolchain, and gives the limits (GUI IDEs, existing build trees) | VERIFIED | `docs/cpp.md`: Switch it on (l.5), Switch it off (l.37), Make (l.47), ccache (l.58), Paths in objects and debug info (l.110, `./src/main.c` at l.112), Share with other machines (l.145, same toolchain l.147), Limits (l.157: IDE l.161, build folders l.162), When slicecache fails (l.172). README links the page at l.5, 53, 57, 58, 97, 261 |
| 1 | 10-01: server killed by `kill -9` during `make -j4`: make exits 0, objects byte-equal, `compiling locally` | VERIFIED | `a_server_killed_during_a_parallel_build_does_not_stop_it` passed |
| 2 | 10-01: store held by `slicecache daemon`, store folder mode 0755, no server can start: exit 0, byte-equal | VERIFIED | `a_store_that_slicecache_daemon_has_does_not_stop_a_compile`, `a_store_folder_that_others_can_open_does_not_stop_a_compile`, `a_compile_runs_locally_when_no_server_can_start` passed |
| 3 | 10-01: option P (`SLICECACHE_CPP_PATH_SWAP=all`) with no server | DROPPED (owner decision) | CPATH-03 dropped on 2026-12-23. Not counted in the score |
| 4 | 10-01: `SLICECACHE_MAX_STORE_BYTES=1`: exit 0, `refused` >= 1, no stored entry, byte-equal | VERIFIED | `a_full_store_does_not_stop_a_compile_and_stores_nothing` (`cpp_faults.rs`) passed |
| 5 | 10-01: store lock held: compile < 15 s, byte-equal, busy store named in `--show-stats`; after release a new compile is stored | VERIFIED | `a_store_that_is_busy_at_the_start_holds_a_compile_for_a_short_time` passed; `PATIENCE` 5 s, `LATER_RETRIES` 10 s (`late_cache.rs:14,16`) |
| 6 | 10-01: peer server paused with SIGSTOP: compile < 10 s, no new hit, byte-equal | VERIFIED | `a_paused_peer_holds_a_compile_for_a_short_time` passed; `FIND_WAIT` 1 s, `COPY_WAIT` 30 s, `REST` 30 s (`fetch.rs:16,20,24`) |
| 7 | 10-01: `tests/cpp.rs` and `tests/sccache.rs` still pass | VERIFIED | 22 and 34 passed locally; the filtered port-4226 test passed in CI run 51804177451 |
| 8 | 10-03: owner paused during a get: exit 0 in < 10 s, timeout counter unchanged, `remote_storage_error` up | VERIFIED | See SC2 |
| 9 | 10-03: owner paused between get and put: put part < 10 s, timeout counter unchanged | VERIFIED | `a_paused_owner_ends_a_put_before_the_data_timeout` passed |
| 10 | 10-03: `max_store_bytes = 1` in the `@config` file: exit 0, `refused` >= 1, no remote hit next time | VERIFIED | `a_full_store_does_not_stop_a_compile_and_stores_nothing` (`ccache_faults.rs`) passed |
| 11 | 10-03: owner killed and helper killed during a parallel ccache build: make exits 0, objects byte-equal | VERIFIED | `an_owner_killed_during_a_parallel_build_does_not_stop_it`, `a_helper_killed_during_a_parallel_build_does_not_stop_it` passed |
| 12 | 10-03: owner cannot open the store (mode 0755): exit 0, `remote_storage_error` >= 1 | VERIFIED | `an_owner_that_cannot_open_the_store_costs_a_compile_one_wait` passed |
| 13 | 10-03: docs/cpp.md ccache part: `setup --ccache`, what it writes, compression off, `remote_only`, 4.13+, missing-helper limit, fault cost, old helpers after an upgrade, not two caches | VERIFIED | `docs/cpp.md` l.58-108 and Limits l.169-170. The changed line l.83 matches `config.rs` `NOT_FOR_THE_SERVER` (now 7 names, with `SLICECACHE_EXTRA_ROOTS`) |
| 14 | 10-03: each fault sentence of docs/cpp.md and README.md agrees with what the tests of plans 10-01 and 10-03 proved | VERIFIED | The time values in "When slicecache fails" match the constants above. l.168 "The ccache helper does the same check on this folder" is now exact: both checks call `config::own_real_folder` on `symlink_metadata` and check `mode & 0o077`. At `97a8722` the test list at l.176 also names the socket folder tests |

Plan 10-02 truths (README link, on/off texts, paths, toolchain, limits, links resolve) are covered by SC3 and rows 13 and 14.

**Score:** 16/16 truths verified (17 rows less the dropped row 3). 0 present, behavior-unverified.

### New doc text against the code

| Doc line | Sentence | Code | Match |
|----------|----------|------|-------|
| l.3 | a build with a full cache used about 5 to 6 times less CPU than a build with no cache | `docs/measurements/cmake-front.md` l.89 (abseil macOS warm build: 5.8 times less than no cache) and l.90 (second folder: 4.9 times less than no cache) | yes (the warm build is the full-cache case; l.79 compares with the cold build, not with no cache) |
| l.124 | each extra folder gets a map to `.` for both spellings, and a basedir | `cpp_paths.rs` `decide`: the folder list gets the extras; `spellings` gives both spellings; flags and basedirs come from the same list | yes |
| l.132 | set it in the shell that runs the build; it is read for each compile | `extra_roots(env_vars)` reads the compile environment | yes |
| l.133 | paths in objects are relative to the folder (`include/x.h`) | `an_extra_root_shares_a_dependency_at_another_path` asserts `include/dep.h` in the object | yes |
| l.134 | the maps are part of the key; all sharers must set the same number of extra folders | comment and code at `cpp_paths.rs` ("the number of maps is part of the key") | yes |
| l.135 | a source in such a folder with no `.git` above it has that folder as its root, unless the working folder holds the source | `root()`: the cwd check comes before the extra roots | yes (fixed at `97a8722`) |
| l.136 | a folder in the project root adds nothing; a bad entry is skipped | `others` filter `!self.holds(&root, extra)`; `extra_roots` checks absolute and `spellings`; unit test `extra_roots_get_maps_and_basedirs_and_bad_ones_are_skipped` | yes |
| l.137 | the ccache path does not use it | the helper does not pass it (`NOT_FOR_THE_SERVER`); ccache gets no prefix map from slicecache | yes |
| l.83 | `SLICECACHE_PROJECT_ROOT` and `SLICECACHE_EXTRA_ROOTS` are for one compile of the launcher | `config.rs` `NOT_FOR_THE_SERVER`; `start.rs` test list | yes |

### Required Artifacts

`verify.artifacts` at this HEAD: 10-01 2/2, 10-02 2/2, 10-03 3/3. `verify.key-links`: 3/3 for each plan (all exit 0).

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/tests/cpp_faults.rs` | launcher-path fault matrix | VERIFIED | 9 tests, 9 passed |
| `crates/slicecache/tests/ccache_faults.rs` | ccache-path fault matrix | VERIFIED | 7 passed |
| `crates/slicecache/tests/common/cpp.rs` | shared helpers | VERIFIED | unchanged; wired from both fault files |
| `crates/slicecache/tests/ccache_helper.rs` | helper tests | VERIFIED | 11 passed |
| `docs/cpp.md` | the C and C++ page | VERIFIED | all sections present |
| `README.md` | links to `docs/cpp.md` | VERIFIED | unchanged |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| `cpp_faults.rs` / `ccache_faults.rs` | `common/cpp.rs` | `CppSandbox::new`, `with_ccache` | WIRED |
| `owner.rs` `open_folder` | `config::own_real_folder` | direct call | WIRED |
| `sccache_main.rs` `own_private_dir` | `config::own_real_folder` | direct call | WIRED |
| `README.md` | `docs/cpp.md` | relative links and `#ccache` | WIRED |
| `docs/cpp.md` | `measurements/cmake-front.md`, README `#share-the-cache-between-machines` | relative links | WIRED (files and heading exist) |

### Data-Flow Trace (Level 4)

Not applicable: tests and documentation, no rendered dynamic data.

### Behavioral Spot-Checks

See "Test evidence". All PASS.

### Probe Execution

No probes declared; none apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CFLT-01 | 10-01, 10-03 | On both paths, a stopped, slow or full slicecache makes the compile a miss, never a build error, and a `get` gives up before ccache's 10 s data timeout | SATISFIED | SC1, SC2, rows 1 to 12. The one build error (a missing ccache helper with the helper URL) is owner decision D-08, documented as a limit |
| CFLT-02 | 10-02, 10-03 | Docs: launcher and ccache use, debug-path rule, same toolchain, limits (GUI IDEs, existing build trees) | SATISFIED | SC3, rows 13, 14; doc table above |

`REQUIREMENTS.md` lines 53, 54, 98 and 99 map both to Phase 10 as Complete. No orphaned requirements.

### Anti-Patterns Found

No `TBD`, `FIXME` or `XXX` in the changed files (`owner.rs`, `config.rs`, `cpp_paths.rs`, `sccache_main.rs`, `docs/cpp.md`).

### Human Verification Required

None.

### Gaps Summary

No gaps. At `df2aebd` both fault matrices pass (9 and 7 tests), with real ccache, cmake and ninja. The changes since the previous report add one refusal (a symbolic link as the helper's owner socket folder) and one option (`SLICECACHE_EXTRA_ROOTS`); both end in an uncached or per-folder compile when something is wrong, never in a build error. `docs/cpp.md` matches the code for the new section, the server settings list and the socket folder check, which closes one advisory of the previous report. The two small doc advisories of that check (a test list and one precision point) were closed at `97a8722`.

---

_Verified: 2026-12-25T15:41:45Z (delta at 97a8722); 2026-12-25T15:28:03Z (full, at df2aebd)_
_Verifier: Claude (gsd-verifier)_
