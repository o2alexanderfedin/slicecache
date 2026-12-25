---
phase: 09-ccache-storage-helper
verified: 2026-12-25T01:10:00Z
status: passed
score: 5/5 must-haves verified
covered_files:
  - ".github/workflows/release.yml"
  - ".github/workflows/rust.yml"
  - ".planning/phases/09-ccache-storage-helper/09-01-PLAN.md"
  - ".planning/phases/09-ccache-storage-helper/09-01-SUMMARY.md"
  - ".planning/phases/09-ccache-storage-helper/09-02-PLAN.md"
  - ".planning/phases/09-ccache-storage-helper/09-02-SUMMARY.md"
  - ".planning/phases/09-ccache-storage-helper/09-03-PLAN.md"
  - ".planning/phases/09-ccache-storage-helper/09-03-SUMMARY.md"
  - ".planning/phases/09-ccache-storage-helper/09-04-PLAN.md"
  - ".planning/phases/09-ccache-storage-helper/09-04-SUMMARY.md"
  - ".planning/phases/09-ccache-storage-helper/09-05-PLAN.md"
  - ".planning/phases/09-ccache-storage-helper/09-05-SUMMARY.md"
  - ".planning/phases/09-ccache-storage-helper/09-06-PLAN.md"
  - ".planning/phases/09-ccache-storage-helper/09-06-SUMMARY.md"
  - "Cargo.toml"
  - "crates/slicecache-crsh/Cargo.toml"
  - "crates/slicecache-crsh/src/client.rs"
  - "crates/slicecache-crsh/src/codec.rs"
  - "crates/slicecache-crsh/src/lib.rs"
  - "crates/slicecache-crsh/src/server.rs"
  - "crates/slicecache-crsh/tests/protocol.rs"
  - "crates/slicecache/Cargo.toml"
  - "crates/slicecache/src/bin/ccache-storage-slicecache.rs"
  - "crates/slicecache/src/ccache_helper.rs"
  - "crates/slicecache/src/ccache_helper/owner.rs"
  - "crates/slicecache/src/ccache_helper/start.rs"
  - "crates/slicecache/src/client.rs"
  - "crates/slicecache/src/config.rs"
  - "crates/slicecache/src/daemon.rs"
  - "crates/slicecache/src/late_cache.rs"
  - "crates/slicecache/src/sccache_main.rs"
  - "crates/slicecache/src/setup.rs"
  - "crates/slicecache/src/setup/ccache.rs"
  - "crates/slicecache/src/setup/conflicts.rs"
  - "crates/slicecache/tests/ccache.rs"
  - "crates/slicecache/tests/ccache_helper.rs"
  - "crates/slicecache/tests/common/cpp.rs"
  - "crates/slicecache/tests/daemon.rs"
  - "crates/slicecache/tests/setup.rs"
  - "docs/measurements/cmake-front.md"
  - "docs/measurements/cmake-front/abseil-ccache-macos.jsonl"
  - "docs/measurements/cmake-front/abseil-ccache-peer.jsonl"
  - "install.sh"
  - "scripts/check-architecture.sh"
  - "scripts/measure/cmake-front.sh"
  - "scripts/measure/cmake-peer.sh"
  - "scripts/measure/cmake-report.py"
  - "scripts/try-installation.sh"
covered_digest: "v4:sha256:03843070be5a1472bf394228a50eab014a0c693a2deac8461335ac1a2f14c337"
behavior_unverified: 0
overrides_applied: 1
overrides:
  - must_have: "The report has a section for the ccache path and names the ccache settings (base_dir = folder root, hash_dir = false, remote_only = true, compression = false)"
    reason: "The project rule in docs/cpp.md (line 92) says never set hash_dir = false; use base_dir plus -ffile-prefix-map. The 09-06 arm follows that rule (hash_dir = true, prefix map set) and the report names the real settings and the reason. Recorded as a Phase 09 decision in STATE.md. Only the value of one plan-level setting differs; the roadmap criterion does not name hash_dir."
    accepted_by: "project owner (rule in docs/cpp.md, commit dfd80be; STATE.md Phase 09 decision)"
    accepted_at: "2026-12-23T10:31:05Z"
re_verification:
  previous_status: passed
  previous_score: 5/5
  gaps_closed: []
  gaps_remaining: []
  regressions: []
human_verification: []
---

# Phase 9: ccache Storage Helper Verification Report

**Phase Goal:** A user of ccache 4.13 or later points ccache at slicecache with one setup command; ccache entries go to the same store with ccache compression off, and other folders and peers get them from the cache.
**Verified:** 2026-12-25T01:10:00Z
**Status:** passed
**Re-verification:** Yes. The first verdict (passed, 5/5, at 3d6738b) is checked again because covered files changed after it: PR #97 (a get before the store opens counts as a miss), PR #98 (socket folder message), PR #99 (setup runs the new helper once), PR #100 (the helper waits for a server that opens the store), plus test and measurement-script changes.

**Evidence rule of this run:** no cargo, build, ccache or measurement was run by the verifier. Test evidence is the orchestrator's regression gate on this exact HEAD: `cargo test --workspace --locked --no-fail-fast`, 469 tests passed, 0 failed, 0 ignored (log `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/test2.log`, read by the verifier). A real ccache 4.14.3 is installed on that machine, and the ccache test file ran its real-compile tests (the log shows ccache's own error line for the negative test). CI also runs the ccache tests with ccache 4.13 (`.github/workflows/rust.yml`). Measurement evidence is the committed rows in `docs/measurements/cmake-front/`; `git diff 3d6738b HEAD` on `docs/measurements/cmake-front*` is empty, so the rows are the ones that the first verdict used.

## Goal Achievement

### Observable Truths (roadmap success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A written decision, from runs of real ccache 4.14, states the URL form, what ccache does after `err` or a timeout, whether `put` replaces, and which process hosts the store when only ccache runs | VERIFIED | `09-SPIKE.md` sections 1, 5, 6 (unchanged since the first verdict; the later code follows it: helper form URL `slicecache://local helper=... @config=... @store=...`, `put` with `overwrite=1`, the lease owner hosts the store and the helper starts `sccache --start-server`). The start-race fix (PR #100) works inside the "helper starts the owner" decision; it changes only what the helper does after its own start fails |
| 2 | Tests with no ccache binary show the greeting and `get`, `put`, `remove`, `stop`, `info`, `exists`; keys over 255 bytes and entries over the size limit are refused | VERIFIED | `slicecache-crsh/tests/protocol.rs`: 30 passed in the gate log (lines 538-573). The crate files `codec.rs`, `server.rs`, `client.rs`, `lib.rs` are unchanged since 3d6738b (`git diff --stat` shows none of them) |
| 3 | The helper reads and writes through the process that owns the store lease and never opens the store itself | VERIFIED | grep of `ccache_helper.rs`, `ccache_helper/` and the helper binary for `slicecache_store`, `index_redb`, `ChunkStore`, `StoreFolder`: no match (only `slicecache_core::SystemClock`/`VirtualClock`, the clock). New code in `owner.rs` adds only `server_answers()`, a `UnixStream::connect` to the sccache server socket of the store: it opens no store. `config::helper_settings` still reads only the config file and computes socket paths. Owners serve CRSH: `sccache_main.rs:134` and `daemon.rs:192`. Tests (gate log): `a_second_compile_gets_a_remote_hit_through_the_helper` (owner holds the lease, helper still hits), `the_first_compile_after_a_cold_start_starts_the_owner`, `twelve_parallel_compiles_share_one_helper`, `a_get_with_no_owner_starts_the_server_and_then_round_trips` |
| 4 | After an install from `install.sh` or a release package, `slicecache setup --ccache` configures ccache with `compression = false` | VERIFIED | `setup/ccache.rs` writes `CCACHE_REMOTE_STORAGE`, `CCACHE_REMOTE_ONLY`, `CCACHE_NOCOMPRESS` (lines 12-14, 146) in one guarded group. `release.yml` still packs `ccache-storage-slicecache` (line 45), checks it is executable (line 54), and installs ccache 4.14.4 for the try-installation step. The new `warm` in `setup.rs:339-367` runs the installed helper once after the copy with `env_clear`, a 30 s limit, and returns false (a warning, not a failure) when it does not end; it sits after the copy and before the group is written, so it cannot remove the group. Tests (gate log, `tests/setup.rs` 16 passed): `setup_ccache_gives_remote_hits_and_off_removes_the_lines`, `setup_ccache_asks_for_base_dir_and_the_prefix_map_and_not_hash_dir`, `a_plain_setup_installs_the_helper_too`, `setup_ccache_refuses_and_changes_nothing`; unit tests `warm_runs_the_helper_one_time_with_no_variables`, `warm_stops_waiting_for_a_slow_helper`, `warm_of_a_helper_that_does_not_start_is_no_fault` |
| 5 | With ccache, a C/C++ project gets hits from a second folder and from a peer, and the CMEAS script reports them | VERIFIED | Committed rows, re-read by the verifier: `abseil-ccache-macos.jsonl` step `ccache-folder` has 439 hits, 0 `remote_storage_error`, 0 `remote_storage_timeout`; `ccache-warm` rows 439 hits each; `abseil-ccache-peer.jsonl` three `ccache-peer` rows with 439 hits each, `bad_chunks` 0, all `valid: true`. `cmake-front.md` renders them. The rows were made before PRs #97-#100; those PRs change start timing and one counter, not the get and put path, and the real-ccache tests on this HEAD (`a_second_compile_gets_a_remote_hit_through_the_helper`, `base_dir_and_the_prefix_map_share_across_folders_with_the_right_object`, `twelve_parallel_compiles_share_one_helper`: 11 passed in `tests/ccache.rs`) show hits and a cross-folder object that is correct |

**Score:** 5/5 truths verified (0 present, behavior-unverified)

### Changes since the first verdict (regression check)

| Change | Behavior claim | Evidence | Status |
|--------|----------------|----------|--------|
| PR #100: after a failed `--start-server`, wait for the owner socket until the request deadline when the sccache socket answers | A late owner is a miss or a hit, not an `err` plus 2 s fault memory | `owner.rs:186-198`; unit tests `a_failed_start_waits_for_a_server_that_runs_and_binds_late` (no log line, `Ok(None)`, no fault memory) and `a_server_that_never_binds_is_a_fault_at_the_deadline`; integration test `a_failed_start_waits_for_a_server_that_binds_late` in `tests/ccache_helper.rs`; all in the gate log, passed. `config::sccache_socket` is now the one path function used by both `sccache_main::server_socket` and `helper_settings`, and `helper_settings` has an assertion that `server_socket == sccache_socket(store)` | VERIFIED (behavioral test passed) |
| PR #99: setup runs the new helper once | The first ccache start of a new file on macOS is not slow | `warm` and its three unit tests (above). The effect on a real macOS first start is a timing claim that no test here can show; it is a mitigation of a miss (not a build failure) and is not a roadmap criterion | VERIFIED as code and tests; no status impact |
| PR #97: a get before the store opens is counted as a miss | Stats count each early miss once | `late_cache.rs`: `EarlyMisses`, `WithEarlyMisses::stats` adds the counter; `LateCache::get` increments only on the error path; `sccache_main::open` wraps the engine with `early_misses.add_to`. Test `a_get_before_a_slow_open_ends_is_counted_as_a_miss` (gate log, passed) asserts `misses == 1` after an early get and a later get to the open cache | VERIFIED |
| PR #98: socket folder message | The client names an open socket folder as the cause | `client.rs` `open_folder` uses `check_private`; test `a_client_names_a_socket_folder_that_others_can_open` (gate log, passed) | VERIFIED |

### Required Artifacts and Key Links

All artifacts of plans 09-01 to 09-06 exist and are substantive (the first verdict ran `verify.artifacts` and `verify.key-links` 4/4, 4/4, 4/4, 2/2, 3/3, 4/4 and 3/3, 2/2, 2/2, 3/3, 2/2, 2/2). Re-check of the wiring that the new commits touch:

| From | To | Via | Status |
|------|----|-----|--------|
| `ccache_helper.rs:87` | `config::helper_settings` | `settings.server_socket` into `OwnerBackend::new(owner, server, ...)` | WIRED |
| `sccache_main::server_socket` | `config::sccache_socket` | same hash and folder as the helper uses to probe | WIRED |
| `sccache_main::open` | `EarlyMisses` | `early_misses.add_to(engine)`; the engine that the CRSH and HTTP sockets serve is the wrapped one | WIRED |
| `setup::install` | `warm` | after each helper copy, before the ccache group | WIRED |
| `bin/ccache-storage-slicecache.rs` | `ccache_helper::main` | binary entry, packed by `release.yml` line 45 | WIRED |

### Behavioral Spot-Checks (from the gate log of this HEAD)

| Test file | Result |
|-----------|--------|
| `slicecache-crsh/tests/protocol.rs` | 30 passed |
| `slicecache/tests/ccache.rs` (real ccache) | 11 passed |
| `slicecache/tests/ccache_helper.rs` | 9 passed (was 8; the new one is the start-race test) |
| `slicecache/tests/ccache_faults.rs` (Phase 10 scope, supplementary) | 7 passed |
| `slicecache/tests/setup.rs` | 16 passed |
| `slicecache` unit tests (`owner`, `late_cache`, `setup::warm`, `config`) | 89 passed |
| Whole workspace | 469 passed, 0 failed, 0 ignored |

### Probe Execution

Not applicable: the phase declares no `probe-*.sh`.

### Requirements Coverage

| Requirement | Source Plan | Status | Evidence |
|-------------|-------------|--------|----------|
| CCH-01 | 09-01 | SATISFIED | Truth 1 |
| CCH-02 | 09-01, 09-02, 09-05 | SATISFIED | Truth 2 |
| CCH-03 | 09-01, 09-03, 09-05 | SATISFIED | Truth 3 |
| CCH-04 | 09-04, 09-05 | SATISFIED | Truth 4 |
| CCH-05 | 09-06 | SATISFIED | Truth 5 |

REQUIREMENTS.md lines 36-40 mark CCH-01 to CCH-05 `[x]` and the traceability table (lines 93-97) maps all five to Phase 9. No orphaned IDs: every ID is claimed by a plan.

### Anti-Patterns Found

No `TBD`, `FIXME`, `XXX` in the phase files changed since the first verdict (`owner.rs`, `late_cache.rs`, `setup.rs`, `client.rs`, `config.rs`, `sccache_main.rs`, `ccache_helper.rs`). The two items of `deferred-items.md` (first start of a new helper on macOS; start race of the owner) are marked resolved by PR #99 and PR #100, and the code and tests above agree.

### Advisory findings of 09-REVIEW.md (no status impact)

The review has 0 critical and 3 warnings. None breaks a roadmap criterion. All are recorded as `open` in `09-REVIEW-DISPOSITION.md`.

| Finding | Bearing on the must-haves | Judgment |
|---------|--------------------------|----------|
| WR-01: when a server answers but never binds the owner socket, each request waits up to its deadline (5 s get, 8 s put), with only a 2 s fault memory | Truths 3 and 5 hold in the normal path (tests show the owner binds and hits). The bad case is a degraded store (bind failed, or the store is held by another process). The deadlines are below the 10 s of ccache, so the result is a miss and the build works; the cost is speed, not correctness. The unit test `a_server_that_never_binds_is_a_fault_at_the_deadline` confirms the deadline end | Warning; follow up in Phase 10 style fault work or a quick task (longer fault memory, re-check that the server still answers) |
| WR-02: during the wait, each new request can run its own `sccache --start-server` | Burst of short processes while a server opens the store; no wrong result | Warning; fix: test `server_answers()` before `start_once()` |
| WR-03: `warm` returns false for both "slow" and "did not start", and setup prints the "did not end within 30 s" text for both | Setup still installs the helper and writes the group (Truth 4 holds). For a helper that cannot start at all the text is wrong and setup still reports success | Warning; fix: return `Done`, `Slow`, `NotStarted(error)` and print the OS error |

IN-01 to IN-04 are style and test-quality notes (two socket inputs that must agree; `sccache` is not warmed; a weak assertion in one test; a `grep -q` under `pipefail` in a measurement script that a single JSON write makes unlikely to fail).

### Human Verification Required

None. All five criteria have test or committed-measurement evidence. Two points are real-machine timing that no test shows and that have no roadmap criterion: that `warm` removes the 22 s first-start wait on a loaded Mac, and the effect of the start-race wait on a real cold start. Both are mitigations of a single miss, not of a build failure.

### Gaps Summary

No gaps. The phase goal holds on this HEAD: `slicecache setup --ccache` installs the helper, warms it, and writes the ccache settings (remote storage through the helper, `remote_only`, compression off); the helper reaches the store only through the lease owner; and the committed measurements show 439 of 439 hits in a second folder and on a peer with an empty store. The changes since the first verdict (start-race wait, warm, socket-folder message, miss count) each have a named passing test, and the full workspace gate passed with 469 tests.

---

_Verified: 2026-12-25T01:10:00Z_
_Verifier: Claude (gsd-verifier)_
