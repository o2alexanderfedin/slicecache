---
phase: 13-local-direct-mode
plan: 10
subsystem: cpp-direct-mode
status: complete
tags: [sccache, direct-mode, verify-mode, stats, settings]

requires:
  - phase: 13-local-direct-mode
    plan: 01
    provides: "SccacheStorage direct entries, the pending map and the ordered writer, DirectCounters, direct_sandbox and counting_compiler"
  - phase: 13-local-direct-mode
    plan: 06
    provides: "DirectOutcome and record_direct, one lookup outcome per compile"
  - phase: 13-local-direct-mode
    plan: 09
    provides: "the fork at 3b198261 (FORMAT_VERSION 5, probes, -dI)"
provides:
  - "Setting verify_direct (SLICECACHE_VERIFY_DIRECT, key verify_direct, default false, no flag); it does nothing without direct_mode"
  - "Fork: PreprocessorCacheModeConfig.verify; generate_hash_key verifies each found entry (the compile uses K, a mismatch removes the entry, logs and counts); DirectOutcome::{VerifyOk, VerifyMismatch}; DirectCacheType::Verified { mismatch }; PreprocessorCacheStorage::remove_preprocessor_cache_entry; PreprocessorCacheEntry::explain"
  - "Fork server: ServerStats.direct_verify_checks and direct_verify_mismatches in --show-stats"
  - "SccacheStorage: tombstone remove through the ordered writer; a get of a tombstone is no entry; a remove drops pending entries of its key"
  - "Stats.verify_checks and Stats.verify_mismatches; slicecache stats lines 'direct verify checks' and 'direct verify mismatches'"
  - "crates/slicecache/tests/direct_verify.rs (3 tests); verify_sandbox, marking_compiler, sccache_count in tests/common/cpp.rs"
affects: [16, 17]

actuals:
  tokens: 19300
  tasks: 3
  commits: 2
plan_head_before: 8265380727b52de2f0fd7bebc4adec6272de456c
plan_head_after: ba2064f9bc7e2777e92926e0466b67f62c523868

tech-stack:
  added: []
  patterns:
    - "Verify mode keeps the found entry's result key and falls through to the preprocessor; the compile always uses the key of the output (ccache rule)"
    - "A removal on a store with no delete is a one-byte tombstone on the same ordered writer as the entries, so a later put of the key wins"

key-files:
  created:
    - crates/slicecache/tests/direct_verify.rs
  modified:
    - "third_party/sccache (fork 3b198261..956c5cbf; src/compiler/{c,compiler,preprocessor_cache}.rs, src/cache/{storage,multilevel,readonly}.rs, src/config.rs, src/server.rs, src/test/mock_storage.rs)"
    - crates/slicecache/src/config.rs
    - crates/slicecache/src/sccache_main.rs
    - crates/slicecache-sccache/src/lib.rs
    - crates/slicecache-api/src/lib.rs
    - crates/slicecache/src/late_cache.rs
    - crates/slicecache/src/lib.rs
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache/tests/stats.rs
    - crates/slicecache/tests/common/cpp.rs
    - docs/setup.md
    - docs/cpp.md

key-decisions:
  - "Every found entry is verified (D-02), no sample fraction; verify_direct is passed to the fork only with direct_mode on"
  - "DirectCacheType::Verified { mismatch } carries the mismatch to the server; a verified compile is neither a direct hit nor a direct miss in --show-stats"
  - "A preprocessor that fails (ProcessError) for a found entry is a mismatch: the entry would have given an object for a compile that fails"
  - "PreprocessorCacheEntry::explain takes the tree root and the working folder, because the entry stores paths relative to the tree root and the fresh include map is absolute"
  - "The tombstone byte is 0, never a FORMAT_VERSION; it is not counted in direct_puts"

requirements-completed: [DIR-05]

duration: about 65 min
completed: 2026-12-29
---

# Phase 13 Plan 10: Verify mode Summary

**With `SLICECACHE_DIRECT_MODE=true` and `SLICECACHE_VERIFY_DIRECT=true`, each direct entry that a compile finds is checked: the preprocessor runs, the compile uses the key of its output, and an entry with another result is removed (a tombstone on the ordered writer, before the new entry), logged with the source, both keys and the likely reason, and counted in `slicecache stats` and `sccache --show-stats`.**

## Accomplishments

- **Fork, verify path (Task 1, D-02, D-03).** `PreprocessorCacheModeConfig.verify` (default false). In `generate_hash_key`, a found entry with verify on keeps its result key R in `VerifyAgainst` (with the direct key and the entry, so a later `refuse_entry` cannot lose the key) and goes on to the preprocessor; no lookup outcome is recorded there. After the key K of the output is known:
  - K equal to R: `DirectOutcome::VerifyOk`; `preprocessor_key` is cleared, so there is no `-E -v` probe and no new entry.
  - K not equal to R: `DirectOutcome::VerifyMismatch`, `remove_preprocessor_cache_entry(direct key)`, and a warning `Direct mode verify: <source>: the entry gives the result R, the preprocessor gives K; the entry is removed. Likely reason: ...`. The normal entry write for K stays, after the removal.
  - A preprocessor that fails for a found entry: `VerifyMismatch`, the removal and a warning.
  - In each case the hash result uses K, `is_locally_preprocessed: true` (the `.d` of the preprocessor run stays), and `direct_cache_type: Verified { mismatch }`.
- **`PreprocessorCacheEntry::explain`** compares the entry's includes for R (re-rooted at the tree root) with the fresh include map: new files, files not read, changed files, files that now shadow an include, and probes with another answer; at most 10 items; none gives "no input difference found (an input that the entry does not model)".
- **`remove_preprocessor_cache_entry`**: a default no-op trait method; `MultiLevelStorage` removes from every level (a get reads every level); `ReadOnlyStorage` removes nothing; `MockStorage` records puts (with bytes) and removes in one ordered log.
- **Setting (Task 2).** `verify_direct` as `direct_mode` was added: `FileConfig`, `Config`, a `NO_FLAG` entry, `SERVER_SETTINGS`, the docs/setup.md row. `sccache_main::storage` sets `DirectMode.verify` only with direct mode on.
- **Tombstone remove.** `SccacheStorage::remove_preprocessor_cache_entry` drops the pending entries of the key (their result would bring the wrong entry back) and sends the one-byte tombstone `[0]` to the ordered writer; the writer does not count it in `direct_puts`; a get of a tombstone is no entry.
- **Counters (Task 3, D-04).** `DirectCounters.verify_checks` and `verify_mismatches` (a mismatch adds to both); `Stats` fields with `#[serde(default)]`; `Counted` fills them; `slicecache stats` prints `direct verify checks` and `direct verify mismatches`. Fork `ServerStats.direct_verify_checks` and `direct_verify_mismatches` (also in `AddAssign`), shown as `Direct verify checks` and `Direct verify mismatches`; a verified compile is not counted as a direct hit or a direct miss.
- **Docs.** docs/cpp.md `### Verify mode` (the setting, no speed gain while on, the build uses the preprocessed result, the removal, the warning and how to keep it with `SCCACHE_LOG=warn` and `SCCACHE_ERROR_LOG`, the counters, a test mode before direct mode goes on by default).

## Task Commits

| # | Commit | Repo | Message |
|---|--------|------|---------|
| 1 | `d38e03f0` | fork | Direct mode: verify mode checks each found entry against the preprocessor |
| 2 | `2e7c87f` | slicecache | feat(13-10): the verify_direct setting and the tombstone remove; move the sccache fork to d38e03f0 |
| 3 | `956c5cbf` | fork | Server stats: direct verify checks and mismatches |
| 4 | `ba2064f` | slicecache | feat(13-10): verify checks and mismatches in both stats, verify-mode tests; move the sccache fork to 956c5cbf |

The fork commits are on `origin/slicecache-linked`, pushed fast-forward from `3b198261` (the precondition held: the submodule HEAD was the tip of `origin/slicecache-linked`). The pointer is at `956c5cbf`. The `commits: 2` of the frontmatter counts the slicecache commits from the ledger (`8265380..ba2064f`, before this SUMMARY), as in 13-05 to 13-11; the fork commits are listed here.

## TDD Gate Compliance (red results)

| Test | When run red | Red result (actual) | Assessment |
|------|--------------|---------------------|------------|
| fork `verify_uses_the_preprocessed_key`, `verify_catches_a_wrong_entry`, `verify_off_keeps_the_direct_hit`, `verify_counts_a_failed_preprocessor_as_a_mismatch` (compiler.rs), `explain_names_the_changed_input` (preprocessor_cache.rs) | at fork `3b198261` with the config field, the outcomes and the mock | compile error: `no variant named Verified found for enum DirectCacheType` (2), `no method named explain found for struct PreprocessorCacheEntry` (3) | Red by a compile error, as the plan says (each names new API) |
| `explain_names_the_changed_input` (first green run) | after the code | FAILED: the probe folder was shown as `.../inc/` | A display fix in `explain` (the folder with no `/` at the end) |
| slicecache-sccache `a_removed_direct_entry_reads_as_no_entry` | at `d38e03f0` with the `verify` field and the counters, before the remove and the config | FAILED: `a removed entry must read as no entry` | Valid red: the trait default removes nothing |
| `the_remove_comes_before_the_new_entry` | same run | FAILED: `the tombstone and the new entry`: one direct put | Valid red (the first version waited on 3 puts and hung; it now waits for the new entry and asserts the count) |
| `a_remove_drops_a_pending_entry_of_its_key` | same run | FAILED: `the old pending entry must not come back` | Valid red |
| `the_config_carries_verify` | same run | FAILED at the first assertion (verify not passed) | Valid red |
| `record_direct_counts_verify_checks_and_mismatches`, config tests `config_verify_direct_*` | written with the code | not run red: the counters and the setting fields did not exist, so a red run is only a compile error | No valid red |
| `verify_mode_counts_each_hit` | at `2e7c87f` (fork `d38e03f0`) | FAILED: `verify_checks is not 2` | Valid red: the stats field did not exist |
| `verify_mode_catches_a_wrong_entry` | same run | FAILED: `verify_mismatches is not 1` | Valid red |
| `verify_without_direct_mode_does_nothing` | same run | FAILED: `left: Null, right: 0` for `verify_checks` | Red only by the missing field; with the field it is a guard (plan check W3) |
| `verify_mode_catches_a_wrong_entry` (first green run) | at `ba2064f` before the fix | FAILED: `the preprocessed key is new`, `left: 1, right: 0` for the store `hits` | Test fix: the store counts the get of the direct entry as a hit; the test now expects `hits + 1` and `misses + 1` after the mismatch, and `hits + 3` after the next compile |

## Test results

- Fork `cargo test --no-default-features --lib`: macOS 805 passed (800 at 13-09, 5 new), Linux 807 passed; 0 failed. `cargo check --no-default-features --benches`: exit 0. Fork `cargo fmt --check`: clean.
- `cargo test -p slicecache-sccache`: 15 passed. `cargo test -p slicecache --lib config`: 29 passed. `--test help` 1, `--test config` 13.
- `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (the fork's 11 old warnings in cache.rs, storage.rs, rust.rs and lru_disk_cache, none in a changed line).
- Suites (macOS, Apple clang; Linux, GCC 13.3 in `alexs-ci/rust:latest`): direct_verify 3, direct 2, direct_key 5 (Linux 4: one Clang-only case skips), direct_depfile 8, direct_rules 7, direct_text 6, direct_shadow 17, direct_probe 15, cpp 28, cpp_faults 9, stats 4, help 1, config 13, peers 5: all pass on both.
- Full workspace `cargo test --workspace`: macOS 61 result lines, 768 passed, 0 failed, 1 ignored; Linux (`--no-fail-fast`) 61 result lines, 754 passed, 0 failed, 1 ignored. The ignored test is the old `#[ignore]` in slicecache-net-libp2p tests/node.rs. No test server of the runs was left.
- **Linux container note.** The first Linux run started the container with `--entrypoint sleep` and no init. Then `cpp_faults::a_server_killed_during_a_parallel_build_does_not_stop_it` failed ("the compiles do not end after 60s"): the test kills the server with `kill -9`, its compiles become orphans of PID 1, and `sleep` as PID 1 does not reap them, so `ps -p` still listed them as zombies (`ZN sccache`, `ZN sleep` in the container). Root cause: the test environment, not the code. With `docker run --init` (PID 1 `docker-init`, which reaps orphans as the init of a real system does) the test passes, and the full Linux run above is that run.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] `explain` needs the tree root and the working folder**
- **Issue:** the plan gives `explain(&self, result_key, fresh)`. The entry stores the paths of project headers relative to the tree root, and the folders of the shadow and probe checks relative to the tree root or the working folder; the fresh include map is absolute. Without both, each project header reads as new and gone.
- **Fix:** `explain(&self, result_key, fresh, tree_root, cwd)`; the unit test uses a basedir so the entry stores relative paths.
- **Commit:** fork `d38e03f0`

**2. [Rule 2 - Correctness] A failed preprocessor for a found entry is a mismatch**
- **Issue:** with verify on, a found entry whose preprocessor run fails (a `ProcessError`) records no outcome, and the wrong entry would stay.
- **Fix:** `VerifyMismatch`, the removal and a warning. A spawn failure (no `ProcessError`) is not counted.
- **For the owner (phase 16 waits for zero mismatches):** a preprocessor that fails for a reason other than the entry (for example a killed compiler process) also counts as a mismatch. This path returns no hash result, so it counts in `slicecache stats` only, not in `sccache --show-stats`; the same holds for a verified compile that ends with no cache result (compile failed, not cached). So the verify counts of `sccache --show-stats` can be lower than those of `slicecache stats`, which are the ones to read.
- **Test:** fork `verify_counts_a_failed_preprocessor_as_a_mismatch`.

**3. [Rule 2 - Correctness] A remove drops the pending entries of its key**
- **Issue:** a pending entry of the same direct key, put before the remove, would be flushed after the tombstone when its result is stored, and bring the wrong entry back.
- **Fix:** `remove_preprocessor_cache_entry` takes them from the pending map (counted in `direct_dropped`). The new entry of the compile is put after the remove, so it stays.
- **Test:** `a_remove_drops_a_pending_entry_of_its_key`.

**4. [Rule 2 - Correctness] Multi-level and read-only storage**
- `MultiLevelStorage` removes from every level, because its get reads from every level; `ReadOnlyStorage` removes nothing, as it puts nothing (the same treatment as `record_direct` in 13-06).

**5. [Rule 3 - Blocking] Stats literals and exact stats tests outside the plan's file list**
- `slicecache-core/src/engine.rs`, `slicecache-core/tests/engine.rs` and `tests/stats.rs` name every `Stats` field or line (as in 13-01 and 13-06).

**6. [Test] The warning is checked**
- The plan's integration tests do not read the log. `verify_mode_catches_a_wrong_entry` sets `SCCACHE_LOG=warn` and `SCCACHE_ERROR_LOG` for its server and checks that the warning names the source, both keys and "no input difference found" (the marker changes the text and no header: an input that the entry does not model).

### Process notes

- **Pointer commits:** each pointer move is in the feat commit that needs it (as 13-06 did), not in a separate `chore` commit: the slicecache crates do not build at a pointer whose new `DirectOutcome` variants they do not handle yet.
- **The test commits** hold the tests together with the code; the red runs above were made before the code.
- **A tombstone that a full writer queue drops** is a warning only. The wrong entry stays until the next verify of it, which counts another mismatch, so the signal is not lost.
- **The warning** is a `warn!` of the server; sccache writes logs only with `SCCACHE_LOG` set (docs/cpp.md says so).
- **Acceptance grep `fn explain` in preprocessor_cache.rs gives 2, not 1:** the plan's own test name `explain_names_the_changed_input` starts with the same text. The method is defined once. The test keeps the plan's name; 13-01 moved its test for the same kind of grep, but here the test needs the private helpers of the preprocessor_cache test module, and a move would only serve the grep.
- **Found, not fixed (out of scope):** the fork's `impl AddAssign for ServerStats` does not add `direct_cache_hits` and `direct_cache_misses` (upstream code). Added to deferred-items.md.

## Known Stubs

None.

## Threat Flags

None. T-13-29 (the compile uses K, never R; integration test with a forced mismatch and a right object), T-13-30 (each mismatch logged with source, both keys and the likely reason, and counted in both stats), T-13-31 (ordered tombstone before the new entry, unit tests of the order) are mitigated as planned. No new package (T-13-SC), no new network or file surface.

## Self-Check: PASSED

- Files: `crates/slicecache/tests/direct_verify.rs` and this SUMMARY: found.
- Commits `2e7c87f` and `ba2064f` are ancestors of HEAD; fork `d38e03f0` and `956c5cbf` are on `origin/slicecache-linked`, and the pointer names `956c5cbf`.
- Acceptance greps: `fn remove_preprocessor_cache_entry` once in fork storage.rs; `verify` in fork config.rs; `SLICECACHE_VERIFY_DIRECT` twice in config.rs and once in docs/setup.md; `verify_mismatches` in slicecache-api; `direct_verify_mismatches` in fork server.rs; `fn verify_mode_catches_a_wrong_entry` once; `### Verify mode` once in docs/cpp.md; `fn explain` twice (see the process notes).
