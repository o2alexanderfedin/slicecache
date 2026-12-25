---
phase: 10-faults-and-documentation
plan: 03
subsystem: tests
tags: [faults, ccache, crsh, docs]
status: complete
requires: [10-01, 10-02, 09-01, 09-02, 09-03, 09-04, 09-05]
provides:
  - "crates/slicecache/tests/ccache_faults.rs: the fault matrix of the ccache path (7 tests)"
  - "crates/slicecache/tests/common/cpp.rs: pub poll, lines and make (moved from cpp_faults.rs)"
  - "docs/cpp.md: the ccache part, the ccache limits and faults; README names ccache"
affects: []
tech-stack:
  added: []
  patterns:
    - "The ccache tests put the endpoint of the helper into the sandbox with XDG_RUNTIME_DIR, so a test signals only its own helper"
    - "A reference object on the ccache path is the same line through ccache with no remote storage, an own empty cache folder and CCACHE_RECACHE"
key-files:
  created:
    - crates/slicecache/tests/ccache_faults.rs
  modified:
    - crates/slicecache/tests/common/cpp.rs
    - crates/slicecache/tests/cpp_faults.rs
    - crates/slicecache/tests/ccache_helper.rs
    - docs/cpp.md
    - README.md
decisions:
  - "No product change: all 7 ccache fault tests are green at HEAD; the helper and slicecache-crsh are unchanged"
  - "The 10 s of ccache is checked by its own counter remote_storage_timeout (must stay 0) and by the deadline line of the helper log; the wall-clock limits get 5 s more for a loaded machine"
  - "A killed owner gives no ccache error: the helper starts a new owner inside its deadline. The sign of the fault is the new owner PID"
metrics:
  duration: "about 45 min"
  completed: 2026-12-23
actuals:
  tokens: 10300
  tasks: 3
  commits: 5
plan_head_before: f97ad5f909915ac3d43d0e9ae8551c62973893d7
plan_head_after: 01cf8ec07fad2fed5b911ace068857e5cccd439a
requirements-completed: [CFLT-01, CFLT-02]
---

# Phase 10 Plan 03: C/C++ Faults on the ccache Path, and Docs Summary

Seven fault tests in `crates/slicecache/tests/ccache_faults.rs` prove CFLT-01 on the ccache path with real ccache: a paused, killed or full slicecache, a killed helper and an owner that cannot open the store all give exit 0 and objects that are byte-equal to the same compile through ccache with no remote storage (ccache adds flags of its own, so a plain `cc` is not the right reference with GCC). With the owner paused, the helper answers a get and a put before the 10 s `data-timeout` of ccache (`remote_storage_timeout` stays 0). `docs/cpp.md` has a ccache part, and each fault sentence of the page and the README now has a test.

## Precondition

The plan asks that each `09-*-PLAN.md` has a SUMMARY. Plans 09-01 to 09-05 have one and are merged in `develop`. Plan 09-06 has none: it is a measurement that waits for Phase 8, and the orchestrator said that this precondition does not apply to it. The other two checks hold: `grep -c -- '--ccache' crates/slicecache/src/setup.rs` is 1 or more, and `cargo build -p slicecache` builds `ccache-storage-slicecache`.

## Tests

"At HEAD" is the result of the test against the product code of HEAD (D-10). No test needed a product fix.

| Test | Fault (D-02) | At HEAD | Fix | Sign of the fault |
|---|---|---|---|---|
| `a_paused_owner_ends_a_get_before_the_data_timeout` | slow: owner paused (SIGSTOP) during a get | red once at the plan's 10 s wall limit (12.4 s, load average 30, the counters were not read in that run); 10 reruns in a row and all other runs green | none | `remote_storage_error` up, `remote_storage_timeout` the same, helper log `did not answer in 5 s`; compile 5.0 to 7.5 s, in the 10 reruns 5.13 to 5.18 s |
| `a_paused_owner_ends_a_put_before_the_data_timeout` | slow: owner paused after the gets, before the put | green | none | `remote_storage_error` up, `remote_storage_timeout` the same, helper log `did not answer in 8 s`; put part 8.0 to 9.3 s, in the 10 reruns 8.01 to 8.03 s |
| `an_owner_killed_during_a_parallel_build_does_not_stop_it` | stopped: `kill -9` of the owner during `make -j4` (16 files) | green | none | a new owner PID on `daemon.sock`; 0 errors and 0 timeouts; the path works again |
| `a_helper_killed_during_a_parallel_build_does_not_stop_it` | stopped: `kill -9` of the helper during `make -j4` | red at the first run from a test bug (deviation 1), then green | none | a second start line in the helper log; the path works again. Seen, not checked: 4 errors, 0 timeouts |
| `an_owner_that_cannot_open_the_store_costs_a_compile_one_wait` | stopped: store folder of mode 0755 | green | none | `remote_storage_error` >= 1, no timeout; compile 5.0 to 5.4 s |
| `a_full_store_does_not_stop_a_compile_and_stores_nothing` | full: `max_store_bytes = 1` in the `@config` file | green | none | `refused` >= 1, `entries` 0, no ccache error, no remote hit on the next compile |
| `a_new_shell_builds_with_plain_ccache_when_the_helper_is_gone` | the helper program deleted after `setup --ccache` (D-08 guard) | green | none | `CCACHE_REMOTE_STORAGE` unset in a new shell that sources `env.sh` |

On Linux, all 7 tests were red at the first run from a test bug (deviation 2: the reference object), then green. A limit of 1 byte refuses the first entry, so the full test needs no other value. The slow compiler of plan 10-01 (`<dir>/cc`) works with ccache: ccache sees it as compiler type "other" and caches it.

The paused tests and the recovery check: after `kill -CONT`, a compile makes `remote_storage_write` higher and the same compile again makes `remote_storage_read_hit` higher. The plan says "higher by 1"; one compile writes two entries (a result and a manifest), so the tests check "higher".

### Phase 9 tests for the other rows of D-07

- `tests/ccache.rs`: `a_missing_helper_path_is_a_build_error` (the D-08 limit), `a_helper_that_exits_at_start_costs_one_wait` (one 10 s wait, `remote_storage_timeout` 1), `an_owner_that_cannot_start_is_a_fast_error` (no `sccache` next to the helper), `a_slow_owner_gives_up_before_ccache` (a fake owner that never answers a get: part of the get row; the new paused test adds a real owner and the byte-equal object), `a_manifest_put_replaces_the_old_one`, `twelve_parallel_compiles_share_one_helper`.
- Unit tests on the virtual clock in `ccache_helper/owner.rs`: `a_get_ends_at_its_deadline_and_a_put_at_its_own` (5 s, 8 s), `after_a_timeout_requests_answer_err_at_once_for_a_while` (2 s).
- `setup/ccache.rs`: `the_group_sets_all_three_only_when_the_helper_is_there` proves the guard with `sh`, but runs no compile. So the missing-helper test above was written.

### Runs

- The gates on macOS: `cargo build`, `cargo clippy --workspace --all-targets -D warnings`, `cargo fmt --check`, `scripts/check-architecture.sh` and `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache cargo test --workspace --locked` pass (all with `-j 4`, `--test-threads=4` and `nice -n 15`).
- macOS (ccache 4.14.3, Apple clang): all 7, five runs. `ccache`, `cpp`, `cpp_faults` and `sccache` tests pass with the moved helpers.
- Linux on the OrbStack VM `slicecache-a` (Ubuntu 24.04, gcc 13.3, the pinned official ccache 4.14.4 of `rust.yml`, SHA-256 checked, in a VM-local folder): `ccache_faults` 7 of 7 and `cpp_faults` 8 of 8, in a copy of the sources in a VM-local folder. `pid_on` found the helper with `ss`.

## Docs: what changed, and why (D-13, D-14)

`10-01-SUMMARY.md` lists no "Docs to update". Each fault sentence was compared with the tests.

`docs/cpp.md`:
- The opening names both ways: the CMake launcher and ccache.
- "The object is the same as without the cache" became "the same as the object of a compile with no fault", and each test file says what it compares with: with ccache and GCC, an object is never the same as a plain compile (deviation 2).
- "Stop it with `sccache --stop-server`" names the full installed path, because a stock sccache can also be on `PATH`.
- New part "ccache": `slicecache setup --ccache` (or `-s -- --ccache`), ccache 4.13 or later, the guarded group in `env.sh` with a table of the three variables (`remote_only`, compression off), the URL form, open shells, ccache only where a build calls it, the server that the helper starts (no idle end), `base_dir` and `hash_dir` for hits from another folder, one copy, `--off` with the `unset` line, the helper stays, helpers stopped after an update (`ccache --stop-storage-helpers`), not two caches in one build, links to the toolchain and limit parts.
- Limits: the item "ccache (planned)" became two items. "A missing helper" (proved by `a_missing_helper_path_is_a_build_error` and `a_new_shell_builds_with_plain_ccache_when_the_helper_is_gone`). "A helper that does not start" costs a 10 s wait and a `remote_storage_timeout` (`a_helper_that_exits_at_start_costs_one_wait`; the 10 s is the default `data-timeout`, 09-SPIKE).
- When slicecache fails:
  - The first paragraph now names the one exception (a missing ccache helper) and both test files.
  - "A store that is busy ... holds a compile for **at most** 5 seconds" became "**about** 5 seconds". The unit test `a_store_that_stays_busy_is_a_miss_after_a_limit_and_is_used_when_it_is_free` asserts `PATIENCE + FIRST_RETRIES` (5.05 s).
  - New ccache paragraph and four items (stopped, no store, slow, full), each from a test of the table above or a unit test of the helper. A first text "so a slow server costs one wait, not one wait for each compile" was removed again: the unit test proves only the 2 s of errors at once, and a compile after them waits again. The ccache part says "less than 10 seconds" only for faults of the server (stopped, slow, no store), because a helper that does not start costs the full 10 s.
- Kept with their proof: `compiling locally` and a new server (`a_server_killed_during_a_parallel_build_does_not_stop_it`, `a_compile_runs_locally_when_no_server_can_start`); `slicecache: none, because` (`a_store_that_slicecache_daemon_has_does_not_stop_a_compile`, `a_store_folder_that_others_can_open_does_not_stop_a_compile`); "tries again every 10 seconds" (`LATER_RETRIES` in the `late_cache` unit test above, and the busy-store test of 10-01); 1 s, 30 s and the 30 s rest of a peer (`a_peer_that_does_not_say_what_it_has_holds_up_one_get_only`, `a_copy_that_takes_too_long_is_a_miss_and_gives_its_space_back` in `slicecache-core/tests/engine.rs`); 60 s (`test_parse_cache_read_timeout` in the fork); "not stored (full)" (`tests/stats.rs`, and the full tests of both fault files).

`README.md`:
- The status line names ccache.
- New install table row: `-s -- --ccache`, with a link to the ccache part.
- Tools: ccache 4.13 or later is a supported tool through `ccache-storage-slicecache`; Gradle stays a tool for later ("Gradle or ccache" is gone).
- Removed: "With no server, that line shows the folder of a normal sccache, which this program does not use." No test proves it.

Privacy (D-15): no name, path or number of the owner's private project; the verify line checks the names.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the test] The endpoint of the helper was outside the sandbox**
- **Found during:** Task 2 (the helper-killed test)
- **Issue:** ccache 4.14 makes the endpoint in `/tmp/ccache-tmp-<uid>`, which all ccache runs of the user share. `CCACHE_TEMPDIR` does not change it (checked by a run); `XDG_RUNTIME_DIR` does (`$XDG_RUNTIME_DIR/ccache-tmp`). `pid_on` refuses a path outside `/tmp/slc-`.
- **Fix:** the sandbox of `ccache_faults.rs` sets `XDG_RUNTIME_DIR` to a folder in the sandbox. The test takes the endpoint and the PID from the start line of the helper log, checks that the endpoint is in the sandbox, and checks that `pid_on(endpoint)` gives the same PID. No search by program name. The guard of `pid_on` is unchanged.
- **Commit:** 56b9c3c

**2. [Rule 1 - Bug in the test] On Linux, a plain `cc` object differs from each ccache object**
- **Found during:** the Linux run
- **Issue:** ccache adds `-fdiagnostics-color -fdiagnostics-urls=always` for GCC, and GCC 13 writes `-fdiagnostics-urls=always` into `DW_AT_producer`. Not a fault of slicecache: stock ccache does it.
- **Fix:** the reference is the same line through ccache, with the same compiler, no remote storage, an own empty cache folder and `CCACHE_RECACHE=1`. The references of a parallel build run in parallel.
- **Commit:** 5e9319c

**3. [Plan text] Time limits**
- The plan gives 10 s for the get and 12 s for the put (with the 2 s compiler). One run of the get test took 12.4 s at a load average of 30, with all tests under `nice -n 15`. Ten reruns in a row of both paused tests (load average 21 to 43) were all green, with a get of 5.13 to 5.18 s and a put part of 8.01 to 8.03 s. The slow runs (7.5 s and 12.4 s) came in the first run after a rebuild; a likely cause is the check that macOS makes at the first start of a new program file (09-04 deviation 1), but this was not proved. The 10 s of ccache is now checked exactly by ccache itself: `remote_storage_timeout` must stay 0, and the helper log must name its 5 s or 8 s deadline. The put part is measured from the moment the object appears. The wall-clock limits are those values plus `LOADED` (5 s), written next to each assert, as plans 09-03, 09-05 and 10-01 did.

**4. [Plan text] No error for a killed owner**
- The plan asks for "a counted error" in the done text. With the owner killed, the helper starts a new owner inside its deadline, so ccache counted 0 errors. The test checks a new owner PID and `remote_storage_timeout` = 0.

**5. [Reuse] Shared helpers**
- `poll`, `lines` and `make` moved from `cpp_faults.rs` to `tests/common/cpp.rs` (D-09). `cpp_faults.rs` is not in the plan's file list; the move changes no test.
- `sandbox`, `start_owner` and `helper_log` of `tests/ccache.rs` are private there, and the plan says not to edit that file, so `ccache_faults.rs` has small copies of its own.

**6. [Rule 3 - Blocking] A race in a Phase 9 test**
- **Found during:** the workspace gate run
- **Issue:** `the_helper_binds_first_and_greets` (`tests/ccache_helper.rs`, a Phase 9 file outside the plan) read the mode of the socket as soon as the file existed. The helper sets 0600 just after the bind, so on a loaded machine the test read the mode of the bind and failed at the mode assert. The run output did not keep the value; by 09-03 deviation 1 the mode of the bind is 0700 on macOS. Both modes let only the owner connect.
- **Fix:** the test waits up to 5 s for mode 0600. No product change.
- **Commit:** 01cf8ec

**7. [Process] Branch check**
- The branch is `feature/v1.1-phase-10-w2`, as the orchestrator asked. The agent-branch check of the executor does not apply; the protected-branch check passed for each commit.

## Observations (not fixed)

- The "plain compile" truths of the plan and T-10-10 are met in this form: each object is byte-equal to the same line through ccache with the same compiler and no remote storage. With GCC, a plain `cc` object differs from any ccache object, also with no slicecache.

- An owner that cannot open the store costs the first ccache compile one wait of the get deadline (5 s), because the server runs but serves no ccache frames. The launcher path has no wait in that case. A faster answer is possible (the server could tell the helper why), but the cost is below the 10 s of ccache, so it is no goal blocker.

## Known Stubs

None.

## Threat Flags

None. The tests signal only processes that they started: the owner by its `daemon.sock` in the sandbox, and the helper by its endpoint in the sandbox, cross-checked with the PID of its log (T-10-07).

## Self-Check: PASSED

- Files exist: crates/slicecache/tests/ccache_faults.rs, docs/cpp.md, README.md.
- Commits exist: d3a38d4, 56b9c3c, 9d91508, 5e9319c, 01cf8ec.
- Acceptance greps: `remote_storage_timeout` 10, `Paused::new` 2, `max_store_bytes` 1, `kill` 11 in ccache_faults.rs; the Task 3 verify line passes.
