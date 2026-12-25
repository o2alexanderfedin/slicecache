---
phase: 09-ccache-storage-helper
verified: 2026-12-25T15:47:48Z
verified_head: e307d6a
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
covered_digest: "v4:sha256:d2f125e59d51470e5d136f346fc47b37b7941616afc0a3e7e2aa7fe9c05592fb"
behavior_unverified: 0
overrides_applied: 1
overrides:
  - must_have: "The report has a section for the ccache path and names the ccache settings (base_dir = folder root, hash_dir = false, remote_only = true, compression = false)"
    reason: "The project rule in docs/cpp.md says never set hash_dir = false; use base_dir plus -ffile-prefix-map. The 09-06 arm follows that rule (hash_dir = true, prefix map set) and the report names the real settings and the reason. Recorded as a Phase 09 decision in STATE.md. Only the value of one plan-level setting differs; the roadmap criterion does not name hash_dir."
    accepted_by: "project owner (rule in docs/cpp.md, commit dfd80be; STATE.md Phase 09 decision)"
    accepted_at: "2026-12-23T10:31:05Z"
re_verification:
  previous_status: passed
  previous_score: 5/5
  previous_head: 23844ea (97a8722, df2aebd and edb1b19 before it)
  gaps_closed: []
  gaps_remaining: []
  regressions: []
---

# Phase 9: ccache Storage Helper Verification Report

**Phase Goal:** A user of ccache 4.13 or later points ccache at slicecache with one setup command; ccache entries go to the same store with ccache compression off, and other folders and peers get them from the cache.
**Verified:** 2026-12-25T15:47:48Z, delta at HEAD `e307d6a`; before it, deltas at `23844ea` (2026-12-25T15:43:34Z) and `97a8722` (2026-12-25T15:41:45Z) (branch `bugfix/final-reverify`). The full check before it was at `df2aebd` (2026-12-25T15:28:03Z).
**Status:** passed
**Re-verification:** Yes. The previous report (passed, 5/5, at `edb1b19`) had no gaps. It became stale because covered files changed in PRs #126 to #133.

## Delta re-verification at `e307d6a` (2026-12-25T15:47:48Z)

`git diff --stat 23844ea e307d6a` outside `.planning`: `scripts/measure/cmake-front.sh` (+26/-3)
and `docs/measurements/cmake-front.md` (1 line). No code, test or measurement row changed.

- **`count_n` (`cmake-front.sh:463`)**: with Ninja, N now counts only the `compile_commands.json`
  entries whose output is in `ninja -C <build> -t commands`, so a target with `EXCLUDE_FROM_ALL`
  is left out. When the command list is empty (ninja fails), or an entry has no output name, the
  entry counts as before. The make branch (`.compiles`) did not change. `$T` is set globally
  (l.181) before any step runs, and both callers (`row`, l.558, which the ccache arm rows use, and
  `step_count`, l.871) pass a configured build folder. `bash -n` passes. The `-o <file>` search
  finds the output also when a launcher (ccache, `/usr/bin/env`) is first on the command line.
- **Check on abseil** (configure only, no build, no cache, scratch folder under `target/`,
  removed after the check): abseil at `0421b82` (the commit of every `abseil-ccache-*` row),
  googletest v1.18.0, the configure flags of the script (`configure_extra`), launcher
  `/usr/bin/env`, nice 15. The extracted `count_n` gives **N = 439**; the old count (all C/C++
  entries of `compile_commands.json`) gives 439; with `ninja` forced to fail (fallback) it gives
  439. The committed ccache rows have `n: 439`. So the ccache arm gives the same N for abseil as
  before. The only `EXCLUDE_FROM_ALL` in abseil is in `CMake/Googletest/DownloadGTest.cmake`, which
  `ABSL_USE_GOOGLETEST_HEAD=OFF` does not use.
- **`cmake-front.md` l.171**: the bullet about the tests-ON rows of another project now names the
  cause of the 1-entry gap (a test helper target with `EXCLUDE_FROM_ALL`; a configure-only check
  found 1,141 commands for 1,142 entries). Not about ccache; the section "ccache through
  slicecache" (l.277-296) and the override text (l.284-286) did not change.

No cargo test was needed. Result: passed, 5/5.

## Delta re-verification at `23844ea` (2026-12-25T15:43:34Z)

`git diff --stat 97a8722 23844ea` outside `.planning`: only `docs/measurements/cmake-front.md`,
2 lines. No code, test, script or measurement row changed.

- **l.404 (side-file bullet)**: 0.855 is now "at the low end of the range above" (the range is
  "about 0.86 to 0.88"). Exact: 0.8547 is below 0.86 but rounds to it. The value was checked at
  `97a8722` against the `night-mac` cold row of `abseil-macos.jsonl`.
- **l.410 (Linux limit)**: "the probe stopped after 333 of 377 compiles on a macOS-only header in
  its source", with a link to `#clang2rust-on-linux-the-probe-of-2026-12-25`. This agrees with the
  probe section (heading l.245; l.249: "The cold build stopped after 333 of 377 compiles", and the
  source includes macOS-only system headers), and the link matches that heading.
- Neither line is about the ccache path. The section "ccache through slicecache" (l.277-296), the
  settings that the override names (l.284-286) and both `abseil-ccache-*.jsonl` files did not
  change.

No cargo test was needed. Result: passed, 5/5.

## Delta re-verification at `97a8722` (2026-12-25T15:41:45Z)

`git diff --stat 5e7097e 97a8722`: `tests/cpp.rs` (+40, a phase 8.1 test), `docs/cpp.md`
(2 lines) and `docs/measurements/cmake-front.md` (2 lines). No code file of this phase changed.

- **`docs/cpp.md`**: l.135 is about extra roots of the launcher, and l.176 names the two
  socket-folder tests of `cpp_faults.rs`. The ccache section (l.58-108) did not change.
- **`cmake-front.md` l.243**: the clang2rust Linux sentence now says the probe ran later and was
  blocked. Not about ccache.
- **`cmake-front.md` l.404**: says that the night rows of 2026-12-25 have the baseline fix and
  that the abseil cold build gives baseline/disk 0.855. Checked against
  `cmake-front/abseil-macos.jsonl`, row `run: night-mac`, `step: cold`: baseline `zstd_bytes`
  145,999,794 / slicecache `disk_bytes` 170,811,392 = 0.8547, and `side_files` 439. Correct. Not
  about ccache.
- The section "ccache through slicecache" (l.277-296), the settings that the override names
  (l.284-286) and both `abseil-ccache-*.jsonl` files did not change.

No cargo test was needed for this delta: no code or test of this phase changed. Result: passed,
5/5.

## What changed from `edb1b19` to `df2aebd`

`git diff --stat edb1b19 df2aebd` on the covered files:

| Change | Effect on the phase | Evidence | Status |
|--------|---------------------|----------|--------|
| `ccache_helper/owner.rs` `open_folder` (commit `dfdb219`): `symlink_metadata` in place of `metadata`; a symbolic link as the owner socket folder is refused; the owner and mode check moves to the shared `config::own_real_folder` | Closes the advisory of the previous phase 9 and phase 10 reports (the helper followed a link, the sccache front did not). A refused folder is a `Fault` before and after the connect, so the helper sends no request and ccache compiles without the remote cache. The normal folder that the owners make (`0700`, a real folder) still passes | New unit test `a_socket_folder_that_is_a_symbolic_link_is_refused` and the old `an_owner_socket_in_a_folder_that_others_can_open_gets_no_request` passed (local `--lib` run); every real-ccache hit test below passed, so a normal setup is not refused | VERIFIED |
| `config.rs` (commits `a95bf87`, `dfdb219`): `SLICECACHE_EXTRA_ROOTS` added to `NOT_FOR_THE_SERVER`; `own_real_folder` | The helper does not give the extra roots of one compile to the server of all projects (as `SLICECACHE_PROJECT_ROOT`) | `start.rs` test list has `SLICECACHE_EXTRA_ROOTS`; the config test that every name is in one of the two lists passed (`--lib`, 112 passed); `docs/cpp.md` l.83 names it | VERIFIED |
| `crates/slicecache/Cargo.toml`: version 0.4.0 to 0.5.0 | None | Diff is the version line only | No impact |
| `tests/setup.rs`: phase 7 tests only (cmake rebuild waits for the open store; the control project goes through the fake ccache) | None on the ccache helper tests | The ccache setup tests passed (below) | No impact |
| `docs/cpp.md`: CPU sentence, new section "A dependency outside the project" (says the ccache path does not use extra roots, because ccache has one `base_dir`), the server settings list | The ccache section (l.58-108) still says what setup writes, compression off, `remote_only` | Read at HEAD | No impact |
| `scripts/measure/cmake-front.sh`, `cmake-peer.sh` (commits `07f6933`, `600d3a6`): `EXTRA_ROOTS`, `GTEST_DIR_B`, `PEER_EXTRA_ROOTS`, ninja `-d keepdepfile` for the baseline | The ccache arm stays. In `cmake-peer.sh` only `peer()` renamed `gt` to `gta`/`gtb`; `peer_ccache()` keeps its own `local gt` (l.223-224) used at l.244-245, so `set -u` does not fail | `bash -n` on both scripts passes; grep | VERIFIED |
| `docs/measurements/cmake-front.md`: other projects' rows and texts | The section "ccache through slicecache" (l.277) is still there with the settings text that the override names (l.284-286: `base_dir`, `hash_dir = true` and why, `direct_mode`) | `git diff --stat edb1b19 df2aebd` on `abseil-ccache-macos.jsonl` and `abseil-ccache-peer.jsonl` is empty | No impact |

`crates/slicecache-crsh`, `ccache_helper.rs`, `setup/ccache.rs`, `daemon.rs`, `late_cache.rs`, `install.sh`, `release.yml` and `rust.yml` did not change.

## Test evidence

Local run by the verifier at HEAD `df2aebd`, with real ccache 4.14.3 on `PATH`, and
`SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache` as in CI (a missing ccache fails the test instead of a
skip). `RUSTC_WRAPPER=`, `CARGO_BUILD_JOBS=4`. The user's ccache folder and config were not used:
the tests use their own sandbox.

| Command | Result |
|---------|--------|
| `cargo test -p slicecache --locked --lib` | 112 passed (owner, config, setup, setup::ccache, late_cache unit tests) |
| `cargo test -p slicecache --locked --test ccache` | 11 passed |
| `cargo test -p slicecache --locked --test ccache_helper` | 11 passed |
| `cargo test -p slicecache --locked --test ccache_faults` (phase 10 scope, supplementary) | 7 passed |
| `cargo test -p slicecache --locked --test setup -- setup_ccache a_plain_setup` | 9 passed: `setup_ccache_gives_remote_hits_and_off_removes_the_lines`, `setup_ccache_asks_for_base_dir_and_the_prefix_map_and_not_hash_dir`, `a_plain_setup_installs_the_helper_too`, `a_plain_setup_keeps_the_ccache_group`, `setup_ccache_refuses_and_changes_nothing`, `setup_ccache_refuses_a_config_file_that_is_not_there`, `setup_ccache_stops_when_the_helper_cannot_start`, `the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start`, `setup_ccache_off_removes_only_the_ccache_group` |

`slicecache-crsh/tests/protocol.rs` was not run locally (the crate did not change). CI run
51804177451 (PR #133, same Rust code as HEAD except the version number) passed the `rust` and
`macos` jobs; its log has `30 passed` for that test binary.

## Goal Achievement

### Observable Truths (roadmap success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A written decision, from runs of real ccache 4.14, states the URL form, what ccache does after `err` or a timeout, whether `put` replaces, and which process hosts the store when only ccache runs | VERIFIED | `09-SPIKE.md` sections 1, 5, 6 (unchanged). The code still follows it: URL `slicecache://local helper=... @config=... @store=...` (`setup/ccache.rs`, unchanged), `put` with overwrite, the lease owner hosts the store, the helper starts `sccache --start-server` when no owner runs (`owner.rs`) |
| 2 | Tests with no ccache binary show the greeting and `get`, `put`, `remove`, `stop`, `info`, `exists`; keys over 255 bytes and entries over the size limit are refused | VERIFIED | `crates/slicecache-crsh` unchanged since the previous report; `tests/protocol.rs` 30 passed in CI run 51804177451 |
| 3 | The helper reads and writes through the process that owns the store lease and never opens the store itself | VERIFIED | grep of `ccache_helper.rs`, `ccache_helper/` and the helper binary for `slicecache_store`, `index_redb`, `ChunkStore`, `StoreFolder`: no match. The new `open_folder` code reads only folder metadata (`symlink_metadata`). Behavior tests passed locally: `a_second_compile_gets_a_remote_hit_through_the_helper`, `the_first_compile_after_a_cold_start_starts_the_owner`, `twelve_parallel_compiles_share_one_helper` (`tests/ccache.rs`), `a_get_with_no_owner_starts_the_server_and_then_round_trips`, `a_server_that_binds_late_is_waited_for_and_not_started_again` (`tests/ccache_helper.rs`) |
| 4 | After an install from `install.sh` or a release package, `slicecache setup --ccache` configures ccache with `compression = false` | VERIFIED | `setup/ccache.rs` writes `CCACHE_REMOTE_STORAGE`, `CCACHE_REMOTE_ONLY=1`, `CCACHE_NOCOMPRESS=1` in one `[ -x helper ]` group (unchanged). `release.yml` packs and checks `ccache-storage-slicecache` and runs `scripts/try-installation.sh --share --ccache` (unchanged). The 9 setup tests above passed locally, including the installed-helper test |
| 5 | With ccache, a C/C++ project gets hits from a second folder and from a peer, and the CMEAS script reports them | VERIFIED | Committed rows, unchanged since the previous report: `abseil-ccache-macos.jsonl` step `ccache-folder` 439 hits, `valid: true`; `abseil-ccache-peer.jsonl` three `ccache-peer` rows of 439 hits, `bad_chunks` 0, `valid: true`. `cmake-front.md` l.277-296 renders them. The ccache arm of both scripts is intact (`bash -n` ok, `peer_ccache` variables defined). On this HEAD the real-ccache tests show remote hits and a correct object from a second folder: `a_second_compile_gets_a_remote_hit_through_the_helper`, `base_dir_and_the_prefix_map_share_across_folders_with_the_right_object` (`tests/ccache.rs`, 11 passed). The rows are older than the symlink change; that change refuses only a folder that is a link, which the measurement setup does not make |

**Score:** 5/5 truths verified (0 present, behavior-unverified). One plan-level must-have of 09-06 (the `hash_dir` value) is carried by the override in the frontmatter; it is not a roadmap criterion.

### Required Artifacts and Key Links

`verify.artifacts` at this HEAD: 4/4, 4/4, 4/4, 2/2, 3/3, 4/4, and `verify.key-links`: 3/3, 2/2, 2/2, 3/3, 2/2, 2/2, for plans 09-01 to 09-06 (all exit 0). Manual check of the wiring that the new commits touch:

| From | To | Via | Status |
|------|----|-----|--------|
| `ccache_helper.rs` | `config::helper_settings` | `Sockets { owner, server }` into `OwnerBackend::new` | WIRED (unchanged) |
| `owner.rs` `open_folder` | `config::own_real_folder` | direct call after `symlink_metadata` | WIRED |
| `sccache_main::own_private_dir` | `config::own_real_folder` | direct call | WIRED (same check on both paths) |
| `config::helper_settings` | `crsh_socket`, `sccache_socket` | same `socket_stem` as the owners | WIRED (unchanged) |
| `setup::install` | `check_helper` / `warm` | before the ccache group is written | WIRED (unchanged) |
| `bin/ccache-storage-slicecache.rs` | `ccache_helper::main` | binary entry, packed by `release.yml` | WIRED (unchanged) |

### Behavioral Spot-Checks

See "Test evidence". All PASS.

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

REQUIREMENTS.md lines 36-40 and 93-97 mark CCH-01 to CCH-05 complete for Phase 9. The new `requirements-completed` lines of the six SUMMARY files name the same IDs as the PLAN `requirements` lines. No orphaned IDs.

### Anti-Patterns Found

No `TBD`, `FIXME` or `XXX` in the changed files (`owner.rs`, `start.rs`, `config.rs`, `sccache_main.rs`, `tests/setup.rs`, `docs/cpp.md`, `cmake-front.sh`, `cmake-peer.sh`).

### Human Verification Required

None.

### Gaps Summary

No gaps. At `df2aebd`, `slicecache setup --ccache` still writes the remote storage URL, `remote_only` and compression off, the helper reaches the store only through the lease owner, and it now refuses a symbolic link as the owner socket folder, as the sccache front does. The committed measurement rows for the second folder and the peer did not change, and the real-ccache tests show remote hits and correct objects on this HEAD.

---

_Verified: 2026-12-25T15:47:48Z (delta at e307d6a); 2026-12-25T15:43:34Z (delta at 23844ea); 2026-12-25T15:41:45Z (delta at 97a8722); 2026-12-25T15:28:03Z (full, at df2aebd)_
_Verifier: Claude (gsd-verifier)_
