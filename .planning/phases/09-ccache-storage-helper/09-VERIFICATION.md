---
phase: 09-ccache-storage-helper
verified: 2026-12-24T05:20:00Z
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
  - "crates/slicecache/src/config.rs"
  - "crates/slicecache/src/daemon.rs"
  - "crates/slicecache/src/sccache_main.rs"
  - "crates/slicecache/src/setup.rs"
  - "crates/slicecache/src/setup/ccache.rs"
  - "crates/slicecache/src/setup/conflicts.rs"
  - "crates/slicecache/tests/ccache.rs"
  - "crates/slicecache/tests/ccache_helper.rs"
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
covered_digest: "v4:sha256:2b7e38d39fb865e69b3ee718383403d12b2d640301efb3fe00b50c1002885552"
behavior_unverified: 0
overrides_applied: 1
overrides:
  - must_have: "The report has a section for the ccache path and names the ccache settings (base_dir = folder root, hash_dir = false, remote_only = true, compression = false)"
    reason: "The project rule in docs/cpp.md (line 92) says never set hash_dir = false; use base_dir plus -ffile-prefix-map. The 09-06 arm follows that rule (hash_dir = true, prefix map set) and the report names the real settings and the reason. Recorded as a Phase 09 decision in STATE.md. Only the value of one plan-level setting differs; the roadmap criterion does not name hash_dir."
    accepted_by: "project owner (rule in docs/cpp.md, commit dfd80be; STATE.md Phase 09 decision)"
    accepted_at: "2026-12-23T10:31:05Z"
human_verification: []
decision_coverage:
  honored: null
  total: null
  not_honored: []
---

# Phase 9: ccache Storage Helper Verification Report

**Phase Goal:** A user of ccache 4.13 or later points ccache at slicecache with one setup command; ccache entries go to the same store with ccache compression off, and other folders and peers get them from the cache.
**Verified:** 2026-12-24T05:20:00Z
**Status:** passed
**Re-verification:** No (initial verification)

**Evidence rule of this run:** the task did not allow new builds or measurements. Test evidence comes from GitHub Actions run 51507053111 (`rust` workflow, develop at 590e9bc, jobs `rust` on Linux and `macos`, both green). `git diff --stat 590e9bc origin/develop -- crates Cargo.toml Cargo.lock .github install.sh scripts/try-installation.sh scripts/check-architecture.sh` is empty, so that run covers the code at develop HEAD (0a63f16). Measurement evidence comes from the committed rows in `docs/measurements/cmake-front/`.

## Goal Achievement

### Observable Truths (roadmap success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A written decision, based on runs of real ccache 4.14, states the `remote_storage` URL, what ccache does after `err` or a timeout, whether `put` replaces, and which process hosts the store when only ccache runs | ✓ VERIFIED | `09-SPIKE.md` section 1 and 5: runs with ccache 4.14.3 (X1 to X11). URL = helper form `slicecache://local helper=... @config=... @store=...`; `err` and timeout mark the backend failed for one ccache process (X2, X3, with log time stamps); `put` must replace (`overwrite=1` on every normal put, X4a); the lease owner (sccache server or `slicecache daemon`) hosts the store, and the helper starts `sccache --start-server` when no owner answers. Owner answer of 2026-12-22 recorded in section 6. ccache 4.13 accepts the greeting `0x00 0x01 0x02` (line 297) |
| 2 | Tests with no ccache binary show the greeting and `get`, `put`, `remove`, `stop`, `info`, `exists` per the spec; keys over 255 bytes and entries over the size limit are refused | ✓ VERIFIED | `crates/slicecache-crsh/tests/protocol.rs` (30 tests, CI: `test result: ok. 30 passed` on Linux and macOS). Named tests: `the_greeting_lists_get_put_remove_info_and_exists`, `get_answers_the_value_a_miss_is_noop_and_a_fault_is_err`, `put_replaces_and_overwrite_0_keeps_a_present_value`, `remove_is_ok_then_noop_...`, `exists_answers_a_bool_or_err`, `info_answers_identity_and_lines_with_no_status_byte`, `stop_ends_a_helper_and_only_the_connection_of_an_owner`, `keys_have_1_to_255_bytes` (256 refused by `Key::new`; the wire length is one byte), `an_empty_key_is_err_...`, `a_value_over_the_limit_is_refused_before_it_is_read`, `a_put_over_the_limit_is_err_and_the_connection_closes`. The tests use a Unix socket and no ccache binary |
| 3 | The helper reads and writes entries through the process that owns the store lease, and never opens the store itself | ✓ VERIFIED | `src/ccache_helper.rs` and `ccache_helper/{owner,start}.rs` import no store, index or engine crate (grep for `slicecache_store`, `index_redb`, `ChunkStore`: no match). `config::helper_settings` reads only the config file and computes `crsh_socket(store)`. `OwnerBackend` sends each request through `slicecache_crsh::Client` to that socket. The owners serve it: `sccache_main.rs:134 serve_crsh(engine, config)` and `daemon.rs:170-193`, both with `config.max_entry_bytes` as the limit. Behavior in CI: `a_second_compile_gets_a_remote_hit_through_the_helper` (owner started first and holds the lease; the helper still gets a hit), `the_daemon_serves_ccache_frames_and_stays_after_stop`, `requests_go_to_the_owner_and_a_noop_stays_a_noop`, `a_get_with_no_owner_starts_the_server_and_then_round_trips`. `scripts/check-architecture.sh` forbids store, index, network and sccache crates in `slicecache-crsh` |
| 4 | After an install from `install.sh` or a release package, `slicecache setup --ccache` configures ccache with `compression = false` | ✓ VERIFIED | `setup/ccache.rs` writes one group guarded by `[ -x <helper> ]` with `CCACHE_REMOTE_STORAGE`, `CCACHE_REMOTE_ONLY=1`, `CCACHE_NOCOMPRESS=1`. `release.yml` packs `ccache-storage-slicecache` and runs `scripts/try-installation.sh --share --ccache` (install.sh, a remote hit with no server started by hand, `--off` keeps the helper): release run at df9f5ba green on all 4 targets. The later `setup.rs` change (df9f5ba to HEAD) only changes the printed advice and adds a `hash_dir` warning; it is covered by `setup_ccache_asks_for_base_dir_and_the_prefix_map_and_not_hash_dir` and `setup_ccache_gives_remote_hits_and_off_removes_the_lines` (green in run 51507053111). Real `ccache -p` in the committed rows shows `compression = false`, `remote_only = true` |
| 5 | With ccache, a C/C++ project gets hits from a second folder and from a peer, and the CMEAS script reports them | ✓ VERIFIED | `abseil-ccache-macos.jsonl`: row `ccache-folder` (git worktree) has 439 of 439 hits, `remote_storage_read_hit` 878, 0 errors, 0 timeouts, 0 local reads, `valid: true`. `abseil-ccache-peer.jsonl`: machine B, 3 `ccache-peer` rows, each 439 of 439 hits, `bytes_received` about 177 MB, `bad_chunks` 0, `valid: true`. Rows come from `scripts/measure/cmake-front.sh` and `cmake-peer.sh`; `cmake-front.md` section "ccache through slicecache" renders them. All rows: 4 jobs, nice 15, shared Mac (load 12 to 20) |

**Score:** 5/5 truths verified (0 present, behavior-unverified)

### Plan-level must-haves (merged)

All plan truths of 09-01 to 09-06 were checked against code and the CI log. The truths about state transitions and order have named tests that passed in CI: deadlines and fault memory (`a_get_ends_at_its_deadline_and_a_put_at_its_own`, `after_a_timeout_requests_answer_err_at_once_for_a_while`, `a_failed_start_is_err_at_once_and_is_remembered`), one start for many requests (`with_no_owner_many_requests_cause_one_start`), bind first and life (`the_helper_binds_first_and_greets`, `a_failed_bind_exits_1`, `stop_ends_the_helper`, `the_helper_ends_after_its_idle_time`, `a_stale_socket_file_is_replaced`), concurrency (`a_held_put_does_not_hold_a_get_on_another_connection`, `twelve_connections_at_once_each_get_their_own_answers`, `twelve_parallel_compiles_share_one_helper`), and the 4.13 floor (CI step `ccache 4.13 floor`, 1 passed).

One plan truth (09-06, truth 5) names `hash_dir = false`; the delivered report names `hash_dir = true` with the prefix map, by the project rule in docs/cpp.md. It is carried as PASSED (override) above.

### Required Artifacts

| Plan | Artifacts (`verify.artifacts`) | Key links (`verify.key-links`) |
|------|--------------------------------|-------------------------------|
| 09-01 | 4/4 passed | 3/3 verified |
| 09-02 | 4/4 passed | 2/2 verified |
| 09-03 | 4/4 passed | 2/2 verified |
| 09-04 | 2/2 passed | 3/3 verified |
| 09-05 | 3/3 passed | 2/2 verified |
| 09-06 | 4/4 passed | 2/2 verified |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| `ccache_helper.rs` | `config.rs` | `config::helper_settings` gives `crsh_socket(store)` | WIRED |
| `ccache_helper/owner.rs` | `slicecache-crsh` `Client` | each request goes to the owner socket | WIRED |
| `sccache_main.rs`, `daemon.rs` | `slicecache-crsh` `Server` + `CacheBackend` | `serve_crsh` on `crsh_socket(store)` with `max_entry_bytes` | WIRED |
| `src/bin/ccache-storage-slicecache.rs` | `ccache_helper::main` | binary entry | WIRED |
| `setup.rs` | `setup/ccache.rs` | `install(&programs, ...)`, guarded group | WIRED |
| `release.yml` | `install.sh`, `try-installation.sh --ccache` | Try the installation step | WIRED (green at df9f5ba) |
| `cmake-front.sh` | `slicecache setup --ccache` | runs setup with HOME in WORK, sources env file | WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| `cmake-front.md` ccache section | hits, remote counters, bytes received | `abseil-ccache-*.jsonl` rows from `ccache --print-stats` and slicecache stats | Yes (9 rows, all `valid: true`, no `/Users/` or `/home/` paths) | FLOWING |

### Behavioral Spot-Checks

No local runs (task rule). CI run 51507053111 results per test file:

| Test file | Linux (`rust`) | macOS |
|-----------|----------------|-------|
| `slicecache-crsh/tests/protocol.rs` | 30 passed | 30 passed |
| `slicecache/tests/ccache.rs` (real ccache 4.14.4 / Homebrew) | 11 passed | 11 passed |
| `slicecache/tests/ccache_helper.rs` | 8 passed | 8 passed |
| `slicecache/tests/setup.rs` | 16 passed | 16 passed |
| `slicecache/tests/ccache.rs` with ccache 4.13 (tracer) | 1 passed | - |
| `slicecache/tests/ccache_faults.rs` (supplementary, Phase 10 scope) | 7 passed | 7 passed |

CI sets `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`, so the real-ccache tests cannot skip silently. The only ignored test in the run is `mdns_finds_the_peer` (network), not in this phase.

### Probe Execution

Step 7c: not applicable (no `scripts/*/tests/probe-*.sh` declared by the phase).

### Requirements Coverage

| Requirement | Source Plan | Status | Evidence |
|-------------|-------------|--------|----------|
| CCH-01 | 09-01 | ✓ SATISFIED | Truth 1 |
| CCH-02 | 09-01, 09-02, 09-05 | ✓ SATISFIED | Truth 2 |
| CCH-03 | 09-01, 09-03, 09-05 | ✓ SATISFIED | Truth 3 |
| CCH-04 | 09-04, 09-05 | ✓ SATISFIED | Truth 4 |
| CCH-05 | 09-06 | ✓ SATISFIED | Truth 5 |

No orphaned requirements: REQUIREMENTS.md maps CCH-01 to CCH-05 to Phase 9, and all are claimed by plans.

### Decision Coverage

Decision coverage verify (warning): could not parse decisions (possible format mismatch). The CONTEXT.md decisions use ids `C9-NN`, which the gate does not read. Spot check by hand: C9-01 (helper URL form), C9-02 (helper never opens the store), C9-04 (miss = noop), C9-05 (put replaces), C9-09 (limits), C9-14 (guarded group), C9-15 (`remote_only = true`), C9-16 (refusals) are in code and tests named above. No status impact.

### Test Quality Audit

| Test file | Linked req | Active | Skipped | Circular | Assertion level | Verdict |
|-----------|-----------|--------|---------|----------|-----------------|---------|
| `slicecache-crsh/tests/protocol.rs` | CCH-02 | 30 | 0 | No (spec bytes are written by hand, `answers_have_the_bytes_of_the_spec`) | Value / behavioral | OK |
| `slicecache/tests/ccache_helper.rs` | CCH-03 | 8 | 0 | No | Behavioral | OK |
| `slicecache/tests/ccache.rs` | CCH-02/03/04 | 11 | 0 | No (real ccache is the oracle) | Behavioral | OK |
| `slicecache/tests/setup.rs` (ccache tests) | CCH-04 | 4 | 0 | No | Behavioral | OK |

Disabled tests on requirements: 0. Circular patterns: 0. Insufficient assertions: 0.

### Anti-Patterns Found

None. No `TBD`, `FIXME`, `XXX`, `TODO`, `HACK`, `todo!` or `unimplemented!` in the phase files.

Info (no status impact):

| Item | Source | Note |
|------|--------|------|
| First start of a newly copied helper on macOS can take longer than the 10 s ccache wait (one miss, no build failure) | `deferred-items.md` (09-04) | Fault behavior; Phase 10 covers ccache-path faults |
| Start race of the owner: helper answers err for its 2 s fault memory | `deferred-items.md` (09-03) | A miss, not a build failure |
| `absl_random_internal_randen_hwaes_test` fails on macOS with ccache | 09-06 summary, `cmake-front.md` | Stock ccache 4.14.3 with local storage gives the same object; not caused by slicecache |
| The owner socket is in `/tmp/slicecache-<uid>/`, outside WORK | 09-06 summary | Holds no data; named as a limit in the report |

### Human Verification Required

None. All five criteria have test or committed-measurement evidence. The two-machine and second-folder runs were real runs, done in plan 09-06.

### Gaps Summary

No gaps. The phase goal is met: `slicecache setup --ccache` writes the ccache settings (remote storage through the helper, `remote_only = true`, `compression = false`), the helper reaches the store only through the lease owner, and abseil got all 439 compiles from the store in a second folder and on a peer machine with an empty store.

---

_Verified: 2026-12-24T05:20:00Z_
_Verifier: Claude (gsd-verifier)_
