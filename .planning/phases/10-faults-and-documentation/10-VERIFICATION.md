---
phase: 10-faults-and-documentation
verified: 2026-12-24T12:00:00Z
status: passed
score: 16/16 must-haves verified (the option P must-have dropped by owner decision)
verified_head: 26b3cc32821803dfeca71ccd8ffd3076fbe05e51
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
covered_digest: "v4:sha256:74b3d81b2c46162da5fa7f89d222858d6ec26becab361fb8e76a240801c5c28b"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: passed
  previous_score: 16/16
  gaps_closed: []
  gaps_remaining: []
  regressions: []
dropped:
  - must_have: "10-01: with SLICECACHE_CPP_PATH_SWAP=all and no server able to start, a program built from a path define runs and prints a path that names the same folder as the define"
    requirement: CPATH-03
    by: owner decision 2026-12-23 (REQUIREMENTS.md lines 46 and 89; PR #72, merged 2026-12-23T08:53:29Z)
    reason: "Option P was removed from the code (commit ccc15ab), and its fault test went with it. The verifier did not accept this; it follows the recorded owner decision, as 08.1-VERIFICATION.md did. The owner may review it. This still holds: REQUIREMENTS.md line 46 and line 89 still record CPATH-03 as dropped."
---

# Phase 10: Faults and Documentation Verification Report

**Phase Goal:** On both C/C++ paths, a slicecache fault never breaks a build, and a user can read how to set up C/C++ caching and what its limits are.
**Verified:** 2026-12-24, at commit 26b3cc3 (branch `bugfix/reverify-v1.1-phases`)
**Status:** passed
**Re-verification:** Yes. The prior report (head 99e68e5) was a pass. Covered files changed after it, so each truth was checked again against the files at this head.

## What changed since the prior verdict

`git diff 99e68e5 HEAD` touches these files that bear on the phase:

- `docs/cpp.md` (+20/-3): the ccache section now says which settings the helper's server gets (`SERVER_SETTINGS`), that `CCACHE_BASEDIR` needs a prefix map, that `CCACHE_NOHASHDIR` is not advised, and that the two-caches warning also runs with `--ccache`.
- `README.md`: a Performance section and tables, and a logo (no fault or setup text lost; the links to `docs/cpp.md` are still at lines 5, 53, 57, 58, 97, 261).
- `crates/slicecache/tests/ccache_helper.rs`, `tests/common/cpp.rs`: a new test `a_failed_start_waits_for_a_server_that_binds_late`, and a `warm_up` helper.
- Source (not covered files, but they carry the behavior): `ccache_helper/owner.rs` (a failed start now waits for a server that runs and has not yet bound the owner socket, bounded by the request deadline), `ccache_helper/start.rs` (the sharing settings pass to the server), `late_cache.rs`/`sccache_main.rs` (a get before the store opens counts as a miss), `client.rs` (a clearer error), `setup.rs`/`setup/conflicts.rs`.
- `tests/ccache_faults.rs` and `tests/cpp_faults.rs` are unchanged since 99e68e5.

None of these changes weakens a fault path. The owner change keeps the helper's deadlines: `GET_DEADLINE` 5 s, `PUT_DEADLINE` 8 s and `FAULT_MEMORY` 2 s are unchanged (`owner.rs:18-23`), and the late wait ends at the request deadline.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| SC1 | On the sccache path and on the ccache path, a stopped, slow or full slicecache makes the compile a miss: the build ends with success and gives correct objects | ✓ VERIFIED | Gate run at this HEAD (orchestrator, `cargo test --workspace --locked --no-fail-fast`, 469 passed, 0 failed, log `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/test2.log`): `tests/cpp_faults.rs` 7 passed, `tests/ccache_faults.rs` 7 passed. The test files are unchanged since the prior verification, where each test was read: each asserts exit 0, byte-equal objects, and a sign that the fault fired |
| SC2 | With a slow slicecache, a `get` from ccache gives up before the 10 s data timeout of ccache | ✓ VERIFIED | `a_paused_owner_ends_a_get_before_the_data_timeout` passes in the gate run. `GET_DEADLINE` = 5 s and `PUT_DEADLINE` = 8 s still in `ccache_helper/owner.rs:18-20`, both below 10 s. The test asserts that ccache's own `remote_storage_timeout` counter does not change. The new late-server wait in `owner.rs` is inside the same request deadline (the loop after `start_once` runs until the deadline), so it does not extend a get past 5 s |
| SC3 | The documentation tells how to use the C/C++ launcher and ccache, says that objects and debug info hold paths relative to the project root, says that all peers need the same toolchain, and gives the limits (GUI IDEs, existing build trees) | ✓ VERIFIED | `docs/cpp.md` sections: Switch it on (l.5), Switch it off (37), Make and other build tools (47), ccache (58), Paths in objects and debug info (110), Share with other machines (128: same compiler, same headers and SDK, same flags), Limits (140: IDE, build folders, copied CMake cache, hung server D-06, missing helper D-08), When slicecache fails (154). README links the page from the status line and four more places |
| 1 | 10-01: server killed by `kill -9` during `make -j4`: make exits 0, objects byte-equal, `compiling locally` | ✓ VERIFIED | `a_server_killed_during_a_parallel_build_does_not_stop_it` in `cpp_faults.rs`, gate run: 7/7 pass |
| 2 | 10-01: store held by `slicecache daemon`, store folder mode 0755, no server can start: exit 0, byte-equal | ✓ VERIFIED | `a_store_that_slicecache_daemon_has_does_not_stop_a_compile`, `a_store_folder_that_others_can_open_does_not_stop_a_compile`, `a_compile_runs_locally_when_no_server_can_start` (each present, 7/7 pass) |
| 3 | 10-01: option P (`SLICECACHE_CPP_PATH_SWAP=all`) with no server | DROPPED (owner decision) | CPATH-03 is dropped by the owner on 2026-12-23: `REQUIREMENTS.md` line 46 (`[ ] ... dropped by owner decision`) and line 89 (`Dropped (owner decision 2026-12-23; removed)`). The code and its test were removed. This verdict follows the decision; the owner may review it. Not counted in the score |
| 4 | 10-01: `SLICECACHE_MAX_STORE_BYTES=1`: exit 0, `refused` >= 1, no stored entry, byte-equal | ✓ VERIFIED | `a_full_store_does_not_stop_a_compile_and_stores_nothing` in `cpp_faults.rs` |
| 5 | 10-01: store lock held: compile < 15 s, byte-equal, busy store named in `--show-stats`; after release a new compile is stored | ✓ VERIFIED | `a_store_that_is_busy_at_the_start_holds_a_compile_for_a_short_time` (cpp_faults.rs); `late_cache.rs` constants unchanged (`PATIENCE` 5 s, `LATER_RETRIES` 10 s, lines 14-16). The change "count a get before the store opens as a miss" (`EarlyMisses`) makes the stats more exact; the 7/7 run still passes |
| 6 | 10-01: peer server paused with SIGSTOP: compile < 10 s, no new hit, byte-equal; `SIGCONT` at teardown | ✓ VERIFIED | `a_paused_peer_holds_a_compile_for_a_short_time`; `FIND_WAIT` 1 s, `COPY_WAIT` 30 s, `REST` 30 s unchanged in `slicecache-core/src/fetch.rs:16-24` |
| 7 | 10-01: `tests/cpp.rs` and `tests/sccache.rs` still pass | ✓ VERIFIED | Gate run: the cpp binary 19 passed and the sccache binary 34 passed; no failure anywhere in the 469 |
| 8 | 10-03: owner paused during a get: exit 0 in < 10 s, timeout counter unchanged, `remote_storage_error` up | ✓ VERIFIED | See SC2 |
| 9 | 10-03: owner paused between get and put: put part < 10 s, timeout counter unchanged | ✓ VERIFIED | `a_paused_owner_ends_a_put_before_the_data_timeout` present, passes; `PUT_DEADLINE` 8 s |
| 10 | 10-03: `max_store_bytes = 1` in the `@config` file: exit 0, `refused` >= 1, no remote hit next time | ✓ VERIFIED | `a_full_store_does_not_stop_a_compile_and_stores_nothing` in `ccache_faults.rs` |
| 11 | 10-03: owner killed and helper killed during a parallel ccache build: make exits 0, objects byte-equal | ✓ VERIFIED | `an_owner_killed_during_a_parallel_build_does_not_stop_it`, `a_helper_killed_during_a_parallel_build_does_not_stop_it` present, 7/7 pass |
| 12 | 10-03: owner cannot open the store (mode 0755): exit 0, `remote_storage_error` >= 1 | ✓ VERIFIED | `an_owner_that_cannot_open_the_store_costs_a_compile_one_wait` present, passes |
| 13 | 10-03: docs/cpp.md ccache part: `setup --ccache`, what it writes, compression off, `remote_only`, 4.13+, missing helper limit, fault cost, old helpers after an upgrade, not two caches | ✓ VERIFIED | `docs/cpp.md` ccache section (l.58 to 108) and Limits (l.151, 152). Checked again below against code |
| 14 | 10-03: each fault sentence of docs/cpp.md and README.md agrees with what the tests proved | ✓ VERIFIED | "When slicecache fails" (l.154 onward) names `cpp_faults.rs` and `ccache_faults.rs` and their fault kinds; both files have those tests. The D-06 and D-08 limits are stated as limits, with the unchanged `late_cache` and `owner` constants behind the time texts |

Plan 10-02 truths (README link, on/off texts, paths, toolchain, limits, links resolve) are covered by SC3, rows 13 and 14, and the link check below.

**Score:** 16/16 truths verified (17 rows less the dropped row 3). 0 present, behavior-unverified. SC2, rows 8, 13 and 14 overlap SC2 and SC3 and count as separate rows, as in the prior report.

### Docs against code (re-checked at this head)

| Doc text | Code | Match |
|---|---|---|
| Helper's server gets `SLICECACHE_GROUP_KEY`, `_PEERS`, `_PEER_PORT`, `_MDNS`, `_MAX_STORE_BYTES` | `config::SERVER_SETTINGS` (`config.rs:103-109`, exactly these five); `start.rs` keeps them and still drops other `SLICECACHE_`, `SCCACHE_`, `CRSH_` | yes |
| The server does not stop after 10 minutes idle | `start.rs:38` pushes `SCCACHE_IDLE_TIMEOUT=0` | yes |
| Store busy at start: "about 5 seconds", retry "every 10 seconds" | `late_cache.rs:14-16` | yes |
| Peer: 1 s find, 30 s copy, then not asked for 30 s | `fetch.rs:16-24` | yes |
| ccache helper: get 5 s, put 8 s, errors at once for 2 s | `owner.rs:18-23` | yes |
| `ccache --stop-storage-helpers` after each setup | `setup.rs` (checked by the review at l.93, 212, 411). The text "each run" holds when `ccache` is on `PATH` (see IN-03) | yes, with a small caveat |
| D-08 missing helper fails each compile; new shell safe | the `env.sh` group is guarded by `if [ -x '<helper>' ]` (`setup/ccache.rs`); tests `a_missing_helper_path_is_a_build_error` and `a_new_shell_builds_with_plain_ccache_when_the_helper_is_gone` pass in the gate run (ccache binary 9 passed) | yes |

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/tests/cpp_faults.rs` | launcher-path fault matrix, 7 tests | ✓ VERIFIED | unchanged since 99e68e5; 7 passed |
| `crates/slicecache/tests/ccache_faults.rs` | ccache-path fault matrix, 7 tests | ✓ VERIFIED | unchanged since 99e68e5; 7 passed |
| `crates/slicecache/tests/common/cpp.rs` | shared helpers (`Paused`, `pid_on`, `slow_compiler`, `warm_up`, ...) | ✓ VERIFIED | wired from both fault files |
| `crates/slicecache/tests/ccache_helper.rs` | helper tests, including the late-bind test | ✓ VERIFIED | 8 passed |
| `docs/cpp.md` | the C and C++ page | ✓ VERIFIED | all sections present (list above) |
| `README.md` | links to `docs/cpp.md` | ✓ VERIFIED | lines 5, 53, 57, 58, 97, 261 |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| README.md | docs/cpp.md | relative links and `#ccache` anchor | WIRED | `## ccache` heading exists at l.58 of docs/cpp.md |
| docs/cpp.md | README `#share-the-cache-between-machines` | link at l.139 | WIRED | the README keeps that section |
| ccache_faults.rs / cpp_faults.rs | common/cpp.rs | `use common::cpp::{...}` | WIRED | unchanged |
| OwnerBackend | sccache server socket | `server: Option<PathBuf>`, `server_answers()` | WIRED | new in `owner.rs`; unit test `a_failed_start_waits_for_a_server_that_runs_and_binds_late` and the integration test pass |

### Data-Flow Trace (Level 4)

Not applicable: tests and documentation, no rendered dynamic data.

### Behavioral Spot-Checks

The orchestrator ran the gate on this exact HEAD. This verification did not run cargo, as the task rules require.

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Workspace gate | `cargo test --workspace --locked --no-fail-fast` (orchestrator) | 469 passed, 0 failed; `cpp_faults` 7, `ccache_faults` 7, `ccache_helper` 8, `ccache` 9, `cpp` 19, `sccache` 34 (grep of the log) | ✓ PASS |
| Port-bound test | `a_compile_never_reaches_another_sccache` | skipped locally only (port 4226 is reserved on this machine); it runs in CI | ? SKIP (not a Phase 10 must-have; it belongs to the harness of Phase 6) |

### Probe Execution

No probes declared; none apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CFLT-01 | 10-01, 10-03 | On both paths, a stopped, slow or full slicecache makes the compile a miss, never a build error, and a `get` gives up before ccache's 10 s data timeout | ✓ SATISFIED | SC1, SC2, rows 1 to 12. The one build error (a missing ccache helper with the helper URL form) is owner decision D-08, documented as a limit |
| CFLT-02 | 10-02, 10-03 | Docs: launcher and ccache use, debug-path rule, same toolchain, limits (GUI IDEs, existing build trees) | ✓ SATISFIED | SC3, rows 13, 14 |

Plan frontmatter: 10-01 `[CFLT-01]`, 10-02 `[CFLT-02]`, 10-03 `[CFLT-01, CFLT-02]`. Both IDs are accounted for, and `REQUIREMENTS.md` lines 53, 54, 98 and 99 map them to Phase 10 as Complete. No orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (none) | | `TBD`, `FIXME`, `XXX` | | no match in README.md, docs/cpp.md or the four test files |

### Code review (advisory, `10-REVIEW.md`)

One warning, three info, no critical. None touches a must-have:

- WR-01 (`warm_up` doc says more than it does) is a test-helper doc issue. The fault tests do not depend on it.
- IN-01 (late owner thread never joined) is test hygiene.
- IN-02 (README has two numbers for the same measurement) is a documentation consistency point, outside CFLT-02.
- IN-03 (`docs/cpp.md` says setup stops old helpers without "when ccache is on PATH", and the URL is shown unencoded) is a small precision gap in a doc sentence. The doc still tells the user how to set up ccache and what the limits are, so CFLT-02 holds. It is worth a one-line fix.

The disposition file lists all four as `open`.

### Human Verification Required

None.

### Gaps Summary

No gaps. Both C/C++ paths still have a full fault matrix; the tests are unchanged since the prior pass and pass at this head (14 of 14, in a 469-test gate with 0 failures). The changes since 99e68e5 keep the helper's time limits (5 s get, 8 s put) below the 10 s ccache timeout, and `docs/cpp.md` matches the code for the settings list, the time limits and the limits. One plan truth (the option P fault test) stays dropped by owner decision, recorded in `REQUIREMENTS.md`; the owner may review it.

---

_Verified: 2026-12-24_
_Verifier: Claude (gsd-verifier)_
