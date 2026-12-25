---
phase: 09-ccache-storage-helper
verified: 2026-12-25T06:46:53Z
verified_head: edb1b19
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
  - "crates/slicecache/src/setup/launcher.rs"
  - "crates/slicecache/tests/ccache.rs"
  - "crates/slicecache/tests/ccache_helper.rs"
  - "crates/slicecache/tests/common/cpp.rs"
  - "crates/slicecache/tests/daemon.rs"
  - "crates/slicecache/tests/setup.rs"
  - "docs/cpp.md"
  - "docs/measurements/cmake-front.md"
  - "docs/measurements/cmake-front/abseil-ccache-macos.jsonl"
  - "docs/measurements/cmake-front/abseil-ccache-peer.jsonl"
  - "install.sh"
  - "scripts/check-architecture.sh"
  - "scripts/measure/cmake-front.sh"
  - "scripts/measure/cmake-peer.sh"
  - "scripts/measure/cmake-report.py"
  - "scripts/try-installation.sh"
covered_digest: "v4:sha256:cb7be60d3ad2891424a2b09357d70513af9357867384e543a2377836a98df6a8"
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
  previous_head: 90a535b
  gaps_closed: []
  gaps_remaining: []
  regressions: []
human_verification: []
---

# Phase 9: ccache Storage Helper Verification Report

**Phase Goal:** A user of ccache 4.13 or later points ccache at slicecache with one setup command; ccache entries go to the same store with ccache compression off, and other folders and peers get them from the cache.
**Verified:** 2026-12-25T05:32:17Z, at develop 90a535b (fork pin 2c5d2d4d)
**Status:** passed
**Re-verification:** Yes. The previous verdict (passed, 5/5) was recorded in 1de7be3 (the merge of PR #102). Covered files changed after it, in PRs #103 to #121. This run checks all five criteria again against the code of 90a535b.

**Evidence rule of this run:** the verifier ran no cargo, build, ccache or measurement. Test evidence is the orchestrator's gate on this HEAD: `cargo test --workspace --locked --no-fail-fast -j 4 -- --skip a_compile_never_reaches_another_sccache`, exit 0, 505 passed, 0 failed, 1 ignored (`mdns_finds_the_peer`, needs multicast), 1 filtered (`a_compile_never_reaches_another_sccache`, port 4226, CI runs it). Log: `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/reverify-test.log`, read by the verifier. Measurement evidence is the committed rows in `docs/measurements/cmake-front/`. `git diff --stat 3d6738b 90a535b` on those rows and on `cmake-front.md` is empty, so the rows are the ones that the first verdict used.

**Did the real-ccache tests run?** Yes. The ccache tests skip with a "skipped" line when ccache 4.13 or later is not on `PATH` (`tests/common/cpp.rs:165-183,212-227`), and the test harness hides that line for a passed test. So the pass count alone is not proof. The proof: ccache 4.14.3 is at `~/.local/bin/ccache` on this machine; the log has ccache's own error line `ccache: error: unknown remote storage scheme: slicecache` (line 231), which only a real ccache prints, from a test behind the same `ccache_ready()` gate; `tests/ccache.rs` took 10.55 s, `tests/ccache_faults.rs` 23.61 s and `tests/setup.rs` 69.47 s, which agrees with real compiles. `tests/setup.rs` has its own gate (`ccache_ready` at `tests/setup.rs:714-723`, a plain `ccache --version` from `PATH`); it ran in the same `cargo test` process environment as `tests/ccache.rs`, so the same ccache was found, and its 69 s run time agrees. In CI, `SLICECACHE_TEST_REQUIRE_TOOLS` names ccache (`.github/workflows/rust.yml:57,74,102`), so a missing ccache fails there instead of a skip, and CI runs `a_second_compile_gets_a_remote_hit_through_the_helper` with ccache 4.13 (`rust.yml:59-74`). The verifier did not touch the user's ccache folder.

## Delta re-verification at edb1b19 (2026-12-25T06:46:53Z)

A delta check, not a full run. No cargo, no measurement.

- Between 90a535b and edb1b19, only 3 covered files changed: `.github/workflows/rust.yml` (adds the `sccache fork` job; the `rust` and `macos` jobs did not change), `crates/slicecache/tests/setup.rs` (one new phase 7 test; lines added only) and `docs/cpp.md` (compiler floor, `XDG_STATE_HOME`, and a new "socket folder" limit). With these 3 files put back to their 90a535b bytes, `verification.fingerprint` gives the old digest `50bf7b85...` again. The two `Cargo.toml` files that gsd-tools named did not change (`git diff 90a535b edb1b19` is empty); the tool named them by the modification time of the fresh checkout.
- The new `docs/cpp.md` sentence about the ccache helper matches `ccache_helper/owner.rs` `open_folder` (lines 385-400): the helper does not use the owner socket in a folder that another user owns or can open, so ccache compiles without the remote cache. One wording difference: the helper follows a symbolic link (`metadata`), and the sccache path refuses one. Both refuse a folder of another user, so this is no security gap (advisory, also in the phase 10 report).
- No file in `crates/slicecache/src`, `crates/slicecache-crsh` or the ccache tests changed. The 5 truths carry forward.
- Result: passed, 5/5.

## Goal Achievement

### Observable Truths (roadmap success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A written decision, from runs of real ccache 4.14, states the URL form, what ccache does after `err` or a timeout, whether `put` replaces, and which process hosts the store when only ccache runs | VERIFIED | `09-SPIKE.md` sections 1, 5, 6 (`git diff --stat 3d6738b 90a535b` on it is empty). The code still follows it: URL `slicecache://local helper=... @config=... @store=...` (`setup/ccache.rs:78-84`), `put` with overwrite, the lease owner hosts the store, and the helper starts `sccache --start-server` when no owner runs. The changes of PR #106 (no start while the sccache socket of the store answers; a new start when that server ends during the wait) stay inside the "helper starts the owner" decision |
| 2 | Tests with no ccache binary show the greeting and `get`, `put`, `remove`, `stop`, `info`, `exists`; keys over 255 bytes and entries over the size limit are refused | VERIFIED | `slicecache-crsh/tests/protocol.rs`: 30 passed (log lines 585-619). `git diff --stat 1de7be3 90a535b -- crates/slicecache-crsh` is empty: the codec, server and client have not changed |
| 3 | The helper reads and writes through the process that owns the store lease and never opens the store itself | VERIFIED | A grep of `ccache_helper.rs`, `ccache_helper/` and the helper binary for `slicecache_store`, `index_redb`, `ChunkStore`, `StoreFolder` has no match. `config::helper_settings` (`config.rs:254-261`) reads only the config file and computes two socket paths. New helper code opens no store: `open_folder` (`owner.rs:382-402`) reads folder metadata, `server_answers` does a `UnixStream::connect`. The owners serve CRSH on `config::crsh_socket(store)`: `sccache_main.rs:221` and `daemon.rs:170-192`. The socket names now come from a fixed BLAKE3 hash (`config::socket_stem`, PR #106), and the helper and both owners use the same functions (`crsh_socket`, `sccache_socket`); test `socket_names_come_from_a_fixed_hash_of_the_store_path` passed. Behavior tests (all passed in the log): `a_second_compile_gets_a_remote_hit_through_the_helper`, `the_first_compile_after_a_cold_start_starts_the_owner`, `twelve_parallel_compiles_share_one_helper`, `a_get_with_no_owner_starts_the_server_and_then_round_trips`, `a_server_that_binds_late_is_waited_for_and_not_started_again` |
| 4 | After an install from `install.sh` or a release package, `slicecache setup --ccache` configures ccache with `compression = false` | VERIFIED | `setup/ccache.rs:11-14,78-84` writes `CCACHE_REMOTE_STORAGE`, `CCACHE_REMOTE_ONLY=1`, `CCACHE_NOCOMPRESS=1` in one `[ -x helper ]` group. `release.yml:45` packs `ccache-storage-slicecache`, line 54 checks it is executable, and line 84 runs `scripts/try-installation.sh --share --ccache` after it installs ccache 4.14.4. New since the previous verdict: `setup --ccache` now stops when the installed helper does not run, after the copy of the programs (`install`, `setup.rs:211`) and before it writes the env file with the ccache group (`setup.rs:219`) (`check_helper` in `setup.rs`, the helper must exit 2 with no `CRSH_IPC_ENDPOINT`, which `ccache_helper.rs:45-50` does); `setup --ccache --off` removes only the ccache group (`ccache_off`); the version parser accepts `4.13-dev` and `4.14.0~rc1`. Tests (log, `tests/setup.rs` 22 passed): `setup_ccache_gives_remote_hits_and_off_removes_the_lines`, `setup_ccache_asks_for_base_dir_and_the_prefix_map_and_not_hash_dir`, `a_plain_setup_installs_the_helper_too`, `a_plain_setup_keeps_the_ccache_group`, `setup_ccache_refuses_and_changes_nothing`, `setup_ccache_stops_when_the_helper_cannot_start`, `the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start`, `setup_ccache_off_removes_only_the_ccache_group`; unit tests `setup::ccache::tests::the_group_sets_all_three_only_when_the_helper_is_there`, `the_version_comes_from_the_first_line`, `setup::tests::warm_tells_a_helper_that_does_not_start_from_a_slow_one` |
| 5 | With ccache, a C/C++ project gets hits from a second folder and from a peer, and the CMEAS script reports them | VERIFIED | Committed rows, read again by the verifier: `abseil-ccache-macos.jsonl` step `ccache-folder` 439 hits, `valid: true`; `remote_storage_error` and `remote_storage_timeout` are 0 in all 9 ccache rows of the two files (grep of the files); `ccache-warm` three rows of 439 hits; `abseil-ccache-peer.jsonl` three `ccache-peer` rows of 439 hits, `bad_chunks` 0, `valid: true`. `cmake-front.md` renders them. The script changes since then (PR #105) make pipes safe under `pipefail` and add guards; the ccache arm and its counters (`cmake-front.sh:23-26,757-785,1260-1294,1331`) are still there. The rows are older than PRs #97-#121; those PRs change start timing, socket names and setup checks, not the get and put path. On this HEAD the real-ccache tests show remote hits and a correct object from a second folder: `a_second_compile_gets_a_remote_hit_through_the_helper`, `base_dir_and_the_prefix_map_share_across_folders_with_the_right_object` (`tests/ccache.rs`, 11 passed) |

**Score:** 5/5 truths verified (0 present, behavior-unverified). One plan-level must-have of 09-06 (the `hash_dir` value) is carried by the override in the frontmatter; it is not a roadmap criterion.

### Changes since the previous verdict (regression check)

| Change | Behavior claim | Evidence | Status |
|--------|----------------|----------|--------|
| PR #106 (review WR-01, WR-02, IN-01, IN-03): late owner | A server that answers but never binds the owner socket costs one deadline, then 30 s of fast `err` with a message that names it; while the server answers, no new `sccache --start-server`; if the server ends during the wait, one new start | `owner.rs`: `LATE_OWNER_MEMORY`, `Sockets`, `connect` checks `server_answers` before `start`, check every 20 steps. Unit tests passed: `a_server_that_never_binds_is_remembered_for_long_and_named`, `requests_while_a_server_binds_late_start_nothing`, `a_server_that_ends_during_the_wait_is_started_again`, `an_owner_that_binds_late_and_hangs_is_a_slow_owner`, `after_a_start_of_this_request_the_fault_memory_is_short`, `a_failed_start_waits_for_a_server_that_runs_and_binds_late`; integration test `a_server_that_binds_late_is_waited_for_and_not_started_again` | VERIFIED |
| PR #106: socket names from BLAKE3 | The helper, `slicecache` and `sccache` find the same socket names, also from other builds | `config::socket_stem`; `old_sccache_socket` only for `--stop-server` of an old server (`sccache_main.rs:152-170`); tests `socket_names_come_from_a_fixed_hash_of_the_store_path`, and every real-ccache test that reaches the owner | VERIFIED |
| PR #106: `EarlyMisses` | The open must give a counted cache | `late_cache.rs`: `Counted` is made only by `EarlyMisses::add_to`; `LateCache::start` takes `Result<Counted>`; `sccache_main::open` gives it (`sccache_main.rs:193-217`). Test `a_get_before_a_slow_open_ends_is_counted_as_a_miss` passed | VERIFIED |
| PR #107 (WR-03, IN-02): setup | Real reason when the helper cannot start; `--ccache` stops before it writes the env file; the new `sccache` is also run once | `Warm` enum (`Ended`, `TimedOut`, `CannotStart`), `check_helper`, `HelperUse`; tests above | VERIFIED |
| PR #118: helper bind and owner folder | A failed bind keeps the file at the endpoint (it can be another helper's socket); only a failed `chmod` after our own bind removes it. The helper does not talk to an owner socket in a folder that another user owns or can open, checked before and after the connect | `ccache_helper.rs:56-69`; `owner.rs` `try_connect` and `open_folder`. Tests passed: `a_failed_bind_keeps_a_file_that_is_not_a_socket`, `a_failed_bind_keeps_the_socket_of_a_helper_that_runs`, `a_failed_bind_exits_1`, `an_owner_socket_in_a_folder_that_others_can_open_gets_no_request`. The owners make the folder `0700` (`PrivateSocket::bind`; `sccache_main::own_private_dir`, PR #121), so a normal setup passes this check, as the real-ccache hit tests show | VERIFIED |
| PR #110, #109, #103, #119, #120 | Setup test lock, test and doc debt, path defines, compiler-version floor for `-ffile-prefix-map` | `compiler_version.rs` is used only by the sccache launcher path (`cpp_paths.rs`, `sccache_main.rs`), not by the ccache helper or `setup --ccache`. No phase 9 behavior changes | No status impact |

### Required Artifacts and Key Links

Re-run at this HEAD by the verifier: `verify.artifacts` 4/4, 4/4, 4/4, 2/2, 3/3, 4/4 and `verify.key-links` 3/3, 2/2, 2/2, 3/3, 2/2, 2/2 for plans 09-01 to 09-06; no issue. Manual check of the wiring that the new commits touch:

| From | To | Via | Status |
|------|----|-----|--------|
| `ccache_helper.rs:79-93` | `config::helper_settings` | `Sockets { owner, server }` into `OwnerBackend::new(sockets, ...)` | WIRED |
| `config::helper_settings` | `crsh_socket`, `sccache_socket` | same `socket_stem` as `sccache_main::server_socket` (line 104-106) and `serve_crsh` (line 221) | WIRED |
| `sccache_main::open` | `EarlyMisses::add_to` | returns `Counted`; the CRSH and HTTP sockets serve `counted.cache()` | WIRED |
| `setup::install` | `check_helper` / `warm` | after each helper copy, and also when nothing is copied; before the ccache group is written | WIRED |
| `setup::run` | `ccache_off` | `--ccache --off` | WIRED |
| `bin/ccache-storage-slicecache.rs` | `ccache_helper::main` | binary entry, packed by `release.yml:45` | WIRED |

### Behavioral Spot-Checks (from the gate log of this HEAD)

| Test file | Result |
|-----------|--------|
| `slicecache-crsh/tests/protocol.rs` | 30 passed |
| `slicecache/tests/ccache.rs` (real ccache 4.14.3) | 11 passed |
| `slicecache/tests/ccache_helper.rs` | 11 passed (one more test, `warm_up_waits_while_a_new_program_is_busy`, is Linux only) |
| `slicecache/tests/ccache_faults.rs` (Phase 10 scope, supplementary) | 7 passed |
| `slicecache/tests/setup.rs` | 22 passed |
| `slicecache` unit tests (`owner`, `late_cache`, `setup`, `setup::ccache`, `config`) | 109 passed in the crate |
| Whole workspace | 505 passed, 0 failed, 1 ignored, 1 filtered |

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

REQUIREMENTS.md lines 36-40 mark CCH-01 to CCH-05 `[x]`, and the traceability table (lines 93-97) maps all five to Phase 9, the same five IDs that ROADMAP.md lists for the phase (`roadmap.get-phase 9`: same goal, same five criteria as above). No orphaned IDs.

### Anti-Patterns Found

No `TBD`, `FIXME` or `XXX` in the phase 9 files that changed (`ccache_helper.rs`, `ccache_helper/`, `setup.rs`, `setup/`, `config.rs`, `late_cache.rs`, `sccache_main.rs`, `tests/ccache_helper.rs`, `tests/setup.rs`, `cmake-front.sh`, `cmake-peer.sh`).

### Review and security records

- `09-REVIEW-DISPOSITION.md`: all 7 findings (WR-01 to WR-03, IN-01 to IN-04) are `fixed`, `open: 0`. The code above agrees: WR-01 by `LATE_OWNER_MEMORY`, WR-02 by the `server_answers` check before a start, WR-03 by `Warm::CannotStart`.
- `09-SECURITY.md`: `threats_open: 0`. The fixes it names are in the code: PR #118 (bind and owner folder check), PR #121 (`own_private_dir` in `sccache_main.rs:137-148` with `symlink_metadata`). The accepted item (`open_folder` follows a symbolic link with `metadata`) is as the record says.
- `deferred-items.md`: both items resolved (PR #99, PR #100), and the code agrees.

### Human Verification Required

None. All five criteria have test or committed-measurement evidence. Two points are real-machine timing that no test shows and that have no roadmap criterion: that `warm` removes the first-start wait on a loaded Mac, and the effect of the late-owner wait on a real cold start. Both reduce a single miss; neither can make a build fail.

### Gaps Summary

No gaps and no new warnings. The phase goal holds at 90a535b: `slicecache setup --ccache` installs the helper, checks that it runs, and writes the ccache settings (remote storage through the helper, `remote_only`, compression off); the helper reaches the store only through the lease owner, and now also refuses an owner socket folder that another user owns or can open; the committed measurements show 439 of 439 hits in a second folder and on a peer with an empty store. Each change since the previous verdict has a named test that passed in the gate log, and the real-ccache tests ran on this machine.

---

_Verified: 2026-12-25T05:32:17Z_
_Verifier: Claude (gsd-verifier)_
