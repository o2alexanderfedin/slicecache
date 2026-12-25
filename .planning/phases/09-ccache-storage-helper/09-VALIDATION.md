---
phase: "09"
slug: "ccache-storage-helper"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-24"
---

# Phase 09 — Validation Strategy

> Retroactive Nyquist audit (State B: no VALIDATION.md, rebuilt from the PLAN, SUMMARY and
> VERIFICATION files). Audit base: `origin/develop` at 9088a6b.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` (built-in harness); real ccache 4.13+ and ninja for the integration tests (`SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache` makes a missing tool a failure, not a skip) |
| **Config file** | none (workspace `Cargo.toml`; CI in `.github/workflows/rust.yml`, which also runs the ccache 4.13 floor) |
| **Quick run command** | `RUSTC_WRAPPER= cargo test --locked -p slicecache-crsh && RUSTC_WRAPPER= cargo test --locked -p slicecache --lib ccache_helper` |
| **Full suite command** | `RUSTC_WRAPPER= SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache cargo test --workspace --locked` |
| **Estimated runtime** | quick ~5 s; phase test files ~3 min (real ccache compiles) |

---

## Sampling Rate

- **After every task commit:** quick run command
- **After every plan wave:** `cargo test --locked -p slicecache-crsh -p slicecache --test ccache --test ccache_helper --test setup --test daemon`
- **Before `/gsd-verify-work`:** full suite must be green
- **Max feedback latency:** ~180 s

---

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 09-01-01 | 01 | 1 | CCH-01, CCH-03 | T-09-01 | helper socket 0600, owner socket in a 0700 folder | integration (real ccache) | `cargo test -p slicecache --test ccache a_second_compile_gets_a_remote_hit_through_the_helper` | ✅ | ✅ green |
| 09-01-02 | 01 | 1 | CCH-03 | T-09-01, T-09-04 | daemon serves CRSH; one bind for both sockets | integration | `cargo test -p slicecache --test daemon` + `scripts/check-architecture.sh` | ✅ | ✅ green |
| 09-02-01 | 02 | 2 | CCH-02 | T-09-06, T-09-07 | over-limit length refused before read; truncated or random frames give errors, no panic | unit/property | `cargo test -p slicecache-crsh` (`a_value_over_the_limit_is_refused_before_it_is_read`, `every_truncated_frame_is_an_error_and_never_a_panic`, `random_frames_survive_encode_then_decode`, `keys_have_1_to_255_bytes`) | ✅ | ✅ green |
| 09-02-02 | 02 | 2 | CCH-02 | T-09-02, T-09-09 | put over the limit: err and close; a held put does not block a get | integration | `cargo test -p slicecache-crsh` | ✅ | ✅ green |
| 09-02-03 | 02 | 2 | CCH-02 | T-09-08 | messages cut to 255 bytes | integration | `cargo test -p slicecache-crsh` (`a_long_message_is_cut_at_a_char_boundary`) | ✅ | ✅ green |
| 09-03-01 | 03 | 3 | CCH-03 | T-09-12 | get 5 s / put 8 s deadline, fault memory, one start | unit (virtual clock) | `cargo test -p slicecache --lib ccache_helper` | ✅ | ✅ green |
| 09-03-02 | 03 | 3 | CCH-03 | T-09-10, T-09-11 | sccache beside the helper, `env_clear`, only the sharing settings pass | unit + integration | `cargo test -p slicecache --lib ccache_helper` + `--test ccache the_server_that_the_helper_starts_gets_the_sharing_settings` | ✅ | ✅ green |
| 09-03-03 | 03 | 3 | CCH-03 | T-09-13, T-09-15 | bind first, idle exit, stop, stale socket only when it refuses | integration (process, no ccache) | `cargo test -p slicecache --test ccache_helper` | ✅ | ✅ green |
| 09-04-01 | 04 | 2 | CCH-04 | T-09-16, T-09-17 | quoting and percent-encoding round-trip through `sh`; `run_for` limit | unit | `cargo test -p slicecache --lib setup` | ✅ | ✅ green (after fix, see below) |
| 09-04-02 | 04 | 2 | CCH-04 | T-09-17, T-09-18 | `setup --ccache` writes the guarded group with compression off; refusals change nothing | integration (real ccache) | `SLICECACHE_TEST_REQUIRE_TOOLS=ccache cargo test -p slicecache --test setup` | ✅ | ✅ green |
| 09-04-03 | 04 | 2 | CCH-04 | T-09-19 | helper in the release tarball and `install.sh` | static check | `grep -c ccache-storage-slicecache .github/workflows/release.yml && sh -n install.sh` | ✅ | ✅ green |
| 09-05-01 | 05 | 4 | CCH-02, CCH-03 | T-09-20 | ccache 4.13 floor, pinned SHA-256 | CI step | `.github/workflows/rust.yml` (4.13 floor job runs `--test ccache`) | ✅ | ✅ green (CI) |
| 09-05-02 | 05 | 4 | CCH-02..04 | T-09-22 | regression tests with real ccache; each test stops its helper | integration | `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache cargo test -p slicecache --test ccache --test ccache_helper` | ✅ | ✅ green |
| 09-05-03 | 05 | 4 | CCH-04 | T-09-20, T-09-21 | CI installs ccache by digest; release try step uses `--ccache` | static check | `ruby -ryaml` parse of both workflows + digest grep | ✅ | ✅ green |
| 09-06-01 | 06 | 4 | CCH-05 | T-09-23 | measurement setup runs in a sandbox HOME | script (measurement) | `WORK=... PROJECT=tiny scripts/measure/cmake-front.sh ccache-cold ccache-warm ccache-folder` | ✅ | manual-only (measurement run) |
| 09-06-02 | 06 | 4 | CCH-05 | T-09-24, T-09-25 | committed rows: folder hits, 3 peer rows, `bad_chunks` 0, no key | data check | python check of `docs/measurements/cmake-front/abseil-ccache-{macos,peer}.jsonl` (09-06 Task 2 verify line) | ✅ | ✅ green |
| 09-06-03 | 06 | 4 | CCH-05 | — | report renders the ccache rows | static check | `python3 -I scripts/measure/cmake-report.py docs/measurements/cmake-front/abseil-ccache-macos.jsonl` | ✅ | ✅ green |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

### Requirement coverage

| Requirement | Automated evidence | Status |
|-------------|--------------------|--------|
| CCH-01 (written decision from real ccache runs) | `09-SPIKE.md`; the decisions it records are exercised by `tests/ccache.rs` (`a_manifest_put_replaces_the_old_one` for put replace, `a_slow_owner_gives_up_before_ccache` and `an_owner_that_cannot_start_is_a_fast_error` for err and timeout, `the_first_compile_after_a_cold_start_starts_the_owner` for the store host) | COVERED |
| CCH-02 (protocol with no ccache binary, key and size limits) | `slicecache-crsh/tests/protocol.rs`, 30 tests | COVERED |
| CCH-03 (helper goes through the lease owner, never opens the store) | `tests/ccache.rs`, `tests/ccache_helper.rs`, `tests/daemon.rs`, `ccache_helper` unit tests, `scripts/check-architecture.sh` | COVERED |
| CCH-04 (`setup --ccache` with compression off after install) | `tests/setup.rs` ccache tests, `setup` unit tests, release workflow try step | COVERED |
| CCH-05 (hits from a second folder and from a peer, reported by CMEAS) | `base_dir_and_the_prefix_map_share_across_folders_with_the_right_object` (second folder, real ccache); committed peer rows checked by the 09-06 data check | COVERED (peer run itself is manual-only) |

### Audit run (2026-12-24)

Run on this Mac with real ccache 4.14.3 and ninja (`SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache`):
`protocol` 30, `ccache` 11, `ccache_helper` 9, `daemon` 19, `setup` 22 passed; `slicecache --lib` 100 passed and 1 failed.

The failed test was `setup::tests::run_for_does_not_wait_for_a_process_that_the_program_leaves`. It failed each time (5 of 5). Cause: macOS holds the first start of a new program for some seconds while it checks the file (4.5 s measured for a new shell script), and the test gave `run_for` only 2 s. This is a test fault, not a product fault: setup calls `run_for` with the real, already-known `ccache` and a 5 s limit. Fix (commit 2705692): the test starts its script once with no limit before it measures. After the fix: `setup::` unit tests 38 passed.

Tests added with the security audit of this phase (each failed before its fix): `a_failed_bind_keeps_a_file_that_is_not_a_socket` and `a_failed_bind_keeps_the_socket_of_a_helper_that_runs` in `tests/ccache_helper.rs` (commit 4733d58), and the unit test `an_owner_socket_in_a_folder_that_others_can_open_gets_no_request` in `ccache_helper/owner.rs` (commit 03ada5b). After both fixes: `slicecache --lib` 102, `ccache` 11, `ccache_helper` 11, `ccache_faults` 7, `daemon` 19, `setup` 22 passed.

---

## Wave 0 Requirements

Existing infrastructure covers all phase requirements.

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| abseil build with ccache through slicecache in a second folder and on a second machine | CCH-05 | Needs a full measurement run and two machines (project rule: no extra measurement runs); the committed rows are checked automatically | `scripts/measure/cmake-front.sh ccache-cold ccache-warm ccache-folder` and `scripts/measure/cmake-peer.sh` as in `09-06-PLAN.md`; check `remote_storage_read_hit > 0` and `bad_chunks == 0` |
| First start of a new helper on a loaded Mac is not slow after `setup` warms it | CCH-04 (mitigation only) | Real-machine timing; the unit tests show only that `warm` runs the helper once with a time limit | Run `slicecache setup --ccache` on a Mac, then time the first ccache compile |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references (none missing)
- [x] No watch-mode flags
- [x] Feedback latency < 180 s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** approved 2026-12-24

## Validation Audit 2026-12-25

| Metric | Count |
|---|---|
| Gaps found | 1 |
| Resolved | 1 |
| Escalated | 0 |
