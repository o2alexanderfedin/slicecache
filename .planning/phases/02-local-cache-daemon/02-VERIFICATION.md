---
phase: 02-local-cache-daemon
verified: 2026-12-19T09:21:30Z
status: passed
score: 27/27 must-haves verified
covered_files:
  - ".github/workflows/rust.yml"
  - ".planning/phases/02-local-cache-daemon/02-01-PLAN.md"
  - ".planning/phases/02-local-cache-daemon/02-01-SUMMARY.md"
  - ".planning/phases/02-local-cache-daemon/02-02-PLAN.md"
  - ".planning/phases/02-local-cache-daemon/02-02-SUMMARY.md"
  - ".planning/phases/02-local-cache-daemon/02-03-PLAN.md"
  - ".planning/phases/02-local-cache-daemon/02-03-SUMMARY.md"
  - ".planning/phases/02-local-cache-daemon/02-04-PLAN.md"
  - ".planning/phases/02-local-cache-daemon/02-04-SUMMARY.md"
  - "Cargo.lock"
  - "Cargo.toml"
  - "README.md"
  - "clippy.toml"
  - "crates/slicecache-api/Cargo.toml"
  - "crates/slicecache-api/src/lib.rs"
  - "crates/slicecache-core/Cargo.toml"
  - "crates/slicecache-core/src/clock.rs"
  - "crates/slicecache-core/src/commit.rs"
  - "crates/slicecache-core/src/contract.rs"
  - "crates/slicecache-core/src/engine.rs"
  - "crates/slicecache-core/src/lib.rs"
  - "crates/slicecache-core/src/mem.rs"
  - "crates/slicecache-core/src/peers.rs"
  - "crates/slicecache-core/src/virtual_clock.rs"
  - "crates/slicecache-core/tests/contract.rs"
  - "crates/slicecache-core/tests/engine.rs"
  - "crates/slicecache-index-redb/Cargo.toml"
  - "crates/slicecache-index-redb/src/lib.rs"
  - "crates/slicecache-index-redb/tests/contract.rs"
  - "crates/slicecache-measure/Cargo.toml"
  - "crates/slicecache-store-slicefs/Cargo.toml"
  - "crates/slicecache-store-slicefs/src/chunker.rs"
  - "crates/slicecache-store-slicefs/src/clock.rs"
  - "crates/slicecache-store-slicefs/src/folder.rs"
  - "crates/slicecache-store-slicefs/src/lib.rs"
  - "crates/slicecache-store-slicefs/tests/common/mod.rs"
  - "crates/slicecache-store-slicefs/tests/engine.rs"
  - "crates/slicecache-store-slicefs/tests/folder.rs"
  - "crates/slicecache-store-slicefs/tests/reopen.rs"
  - "crates/slicecache-store-slicefs/tests/store.rs"
  - "crates/slicecache/Cargo.toml"
  - "crates/slicecache/src/client.rs"
  - "crates/slicecache/src/config.rs"
  - "crates/slicecache/src/daemon.rs"
  - "crates/slicecache/src/http.rs"
  - "crates/slicecache/src/main.rs"
  - "crates/slicecache/tests/common/mod.rs"
  - "crates/slicecache/tests/config.rs"
  - "crates/slicecache/tests/daemon.rs"
  - "crates/slicecache/tests/damage.rs"
  - "crates/slicecache/tests/stats.rs"
  - "docs/why.md"
  - "scripts/check-architecture.sh"
covered_digest: "v4:sha256:24d8c41bc9796edbbf87b4de34e7230cab545505b225c99da4b824fdd512c39b"
behavior_unverified: 0
overrides_applied: 0
---

# Phase 2: Local Cache Daemon Verification Report

**Phase Goal:** As a developer, I want to run a daemon that stores and returns entries durably on one machine, so that sccache and peers can rely on it.
**Verified:** 2026-12-19T09:21:30Z, HEAD `0157ff6`, diff base `7e8a8d3`, macOS
**Status:** passed
**Re-verification:** No. The first check was on `b8122ec`; it was brought up to date for `0157ff6` after the fix of W-1

There are no gaps and no open warnings.

**What was run on which commit.** The only code change from `b8122ec` to `0157ff6` is the lock in `crates/slicecache-core/src/commit.rs` and its test. The whole suite, clippy, the format check and the architecture script were run again on `0157ff6`. The user flow, the memory figures and the other probes are from `b8122ec` and were not repeated.

**Goal format.** At the first check `user-story.validate` gave `valid: false`, because the goal said "I want a daemon". The goal in ROADMAP.md now says "I want to run a daemon", and the result is `valid: true`.

## User Flow Coverage

The README commands on the release binary, with no flags and a temporary `HOME`:

| Step | Expected | What happened | Status |
|------|----------|---------------|--------|
| `slicecache daemon` | prints `ready` and the socket path | it did; the store is in `Library/Caches/slicecache` of that `HOME` | ✓ |
| `put my-key README.md` | success | exit code 0 | ✓ |
| `get my-key --output ...` | the same bytes | `cmp`: equal | ✓ |
| `get` of an unknown key | `miss`, exit code 1 | as expected | ✓ |
| `stats`, `stats --json` | the same numbers in both forms | as expected | ✓ |
| Put 5 MB, `kill -9` at once, start again, `get` | the same bytes | `cmp`: equal, for both entries | ✓ |
| Ctrl-C (SIGINT) | the daemon stops and removes its socket | it did | ✓ |
| Outcome: others can rely on it | no acknowledged put is lost, and no wrong bytes | 300 puts at the same time, then `kill -9`: all 300 came back equal | ✓ |

## Goal Achievement

### Observable Truths

Truths 1 to 5 are the success criteria of the roadmap. The others come from the plans; five plan truths that repeat a criterion are merged. Test names are from the run of this check.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | The daemon starts from flags, environment and a TOML file; one composition root; no globals | ✓ VERIFIED | `config.rs` `resolve()`, `daemon.rs` `serve()` builds all parts. `flag_wins_over_environment_over_file_over_default` checks the socket; a probe checked the store and the size limit too. `check-architecture.sh` finds no static item. The log uses the process-wide `tracing` subscriber, set one time in `daemon::run` |
| 2 | An entry comes back byte-identical, and its chunks are in a SliceFS store used as a library with a pinned tag | ✓ VERIFIED | `put_then_get_is_byte_identical_over_the_socket` (0 B, 1 B, 40 KiB, 3 MiB + 1 B); probes up to 1000 MiB. Pack files in `chunks/pack`. `tag = "v2.7.0"`, `Cargo.lock` has commit `223f7a66`. No FUSE crate |
| 3 | After a put returns, kill and restart keep the entry | ✓ VERIFIED | `sigkill_after_put_then_restart_returns_the_same_bytes`, `every_acknowledged_put_survives_sigkill_during_puts`, and the two probes above |
| 4 | Each of the eight parts is a trait with an injected and an in-memory implementation; tests use a virtual clock | ✓ VERIFIED | Eight traits in `slicecache-api`. `ChunkStore`, `Chunker`, `ActionCache`, `Frontend` and `Clock` have a real and an in-memory one. `Transport` and `Discovery` have only the in-memory one, which the daemon injects empty; `PeerLookup` has `AskAllPeers` over them. This is the plan: the network comes in Phase 4 |
| 5 | `slicecache stats` prints hits, misses, and bytes from the local store and from peers, in text and JSON | ✓ VERIFIED | `stats_count_hits_misses_puts_and_bytes`, `the_text_has_the_same_numbers_as_the_json`. Bytes from peers is a fixed 0, because no data can come from a peer before Phase 4 (its criterion 3) |
| 6 | A second daemon on one store is refused, and the first goes on | ✓ VERIFIED | `second_daemon_on_one_store_is_refused_and_the_first_keeps_working` |
| 7 | Only the user can reach the daemon (0600, 0700, open folders refused) | ✓ VERIFIED | `socket_and_folders_are_private`, `a_folder_that_others_can_open_is_refused` |
| 8 | A client that disconnects in a put leaves no entry | ✓ VERIFIED | `a_client_that_disconnects_in_a_put_stores_nothing` |
| 9 | The core does not depend on SliceFS, redb, axum, hyper or libp2p, and CI fails if it does | ✓ VERIFIED | The script runs in `rust.yml`. In a copy, adding `redb` or a `static` gave exit code 1, and clippy refused `Instant::now` |
| 10 | Puts share one sync and one index commit; no early success | ✓ VERIFIED | `puts_submitted_together_share_one_sync_and_one_index_commit`, `a_put_is_not_acknowledged_before_its_sync_ends`; 300 puts at the same time took 0.47 s |
| 11 | A failed sync or index commit fails its group only | ✓ VERIFIED | `a_failed_sync_fails_every_put_in_the_group_and_the_next_group_works`, `a_failed_index_commit_fails_every_put_in_the_group`; for a panic of the index, `a_panic_in_the_index_does_not_stop_later_puts` |
| 12 | A put of an earlier opening of the store is not acknowledged | ✓ VERIFIED | `a_put_from_an_old_epoch_is_not_acknowledged`, `a_put_that_was_open_during_a_reopen_is_not_acknowledged` |
| 13 | A missing or damaged chunk is a miss before the first byte and removes the entry; an I/O error keeps it | ✓ VERIFIED | `a_damaged_chunk_late_in_an_entry_is_a_miss_and_removes_the_entry`, `a_missing_chunk_late_...`, `an_io_error_is_a_miss_and_keeps_the_entry` |
| 14 | Memory of a put or get does not grow with the entry | ✓ VERIFIED | `put_memory_does_not_grow_with_the_entry`, `a_get_reads_one_window_at_a_time`. Measured on the real daemon: see "Memory" below |
| 15 | A local miss asks `PeerLookup`; no peers means no `Transport` call | ✓ VERIFIED | `a_local_miss_asks_the_peers_and_a_hit_does_not`, `no_peers_means_no_transport_call` |
| 16 | Group wait and maintenance run on the injected clock; tests never sleep | ✓ VERIFIED | `the_group_wait_runs_on_the_injected_clock`, `maintenance_runs_on_the_injected_clock`; real time is read only in `slicecache-core/src/clock.rs` |
| 17 | `store.json`; a foreign folder or another version is refused and not changed | ✓ VERIFIED | six tests in `folder.rs` |
| 18 | Entries with different chunk sizes in one store; over 32 KiB is refused | ✓ VERIFIED | `entries_cut_with_different_sizes_live_in_one_store`, `a_chunker_over_the_store_maximum_is_refused` |
| 19 | The lease is renewed every 15 s of the injected clock, which SliceFS uses too | ✓ VERIFIED | `the_lease_is_renewed_every_15_seconds_of_the_injected_clock`, `slicefs_reads_the_injected_clock` |
| 20 | A lost lease or failed sync opens the store again and service goes on | ✓ VERIFIED | `a_lost_lease_opens_the_store_again_and_service_goes_on`, `a_failed_sync_opens_the_store_again`, `a_reopen_during_a_flush_fails_the_put` |
| 21 | The index opens its file again after an I/O error | ✓ VERIFIED | three fault tests in `slicecache-index-redb` |
| 22 | A permanently damaged entry causes at most one reopen | ✓ VERIFIED | `a_lasting_damage_opens_the_store_again_only_one_time` |
| 23 | A lost pack is a miss and a new put heals it; a changed byte never gives wrong bytes | ✓ VERIFIED | three tests in `damage.rs` on the real daemon |
| 24 | Both implementations of the store and of the index pass one contract | ✓ VERIFIED | four `..._follow(s)_the_contract` tests |
| 25 | With no setting, put, get and stats find the same daemon | ✓ VERIFIED | `the_default_store_is_in_the_cache_folder_of_the_user`, and the user flow above |
| 26 | A wrong config file names the file and the key | ✓ VERIFIED | `an_unknown_key_in_the_file_is_an_error`, `a_relative_path_in_the_file_is_an_error` |
| 27 | Counters start at zero; totals describe the store now | ✓ VERIFIED | `counters_start_at_zero_after_a_restart_and_the_store_totals_stay` |

**Score:** 27/27 truths verified (0 present, behavior-unverified)

### Memory

Peak resident memory of the daemon, a new daemon and store for each size:

| Entry (MiB) | 32 | 150 | 300 | 600 | 1000 |
|---|---|---|---|---|---|
| Put (MB) | 57 | 100 | 97 | 108 | 118 |
| Get (MB) | 85 | 140 | 141 | 156 | 169 |

Above 150 MiB there is a slow rise: 850 MiB more gives 18 MB more for a put and 29 MB more for a get. The cause was not isolated, because the store grew together with the entry.

### The five review fixes

The new tests were run on a copy of the code before the fixes (`5bd0082`): all five failed. They pass at `b8122ec` and at HEAD.

| Finding | Fix | Extra probe on the release binary | Status |
|---------|-----|-----------------------------------|--------|
| CR-01 | a thread of its own writes the log | stderr closed, pack cut short, put again: get is a miss, the put is stored, the next get is equal, SIGTERM gives exit code 0. The stored put shows that the store opened again; the log line could not be seen | ✓ |
| WR-01 | the same | covered by the test (1500 log lines that nobody reads) | ✓ |
| WR-02 | `IndexWrites` in `commit.rs` | read: the count goes up after the write and under the lock, and the removal checks it under the same lock, so an acknowledged put is not removed. Its side effect W-1 is fixed too | ✓ |
| WR-03 | lock file beside the socket | 200 starts of two daemons on one old socket: exactly one was ready each time. Before the fix the fault came in 1 of 150 starts, so the lock test is the stronger proof | ✓ |
| WR-04 | higher limit of open files | soft limit 256, 300 idle clients: the next get was answered at once; 300 puts at the same time: all stored | ✓ |

### Required Artifacts

`verify.artifacts`: 24 of 24 pass (8 + 6 + 6 + 4). All are used: `daemon.rs` builds the store, the index, the chunker, the peers, the clock and the front end, and gives them to the engine.

### Key Link Verification

`verify.key-links`: 15 of 15 found (4 + 4 + 4 + 3). The end-to-end runs show that they work.

### Data-Flow Trace (Level 4)

| Output | Source | Real data | Status |
|--------|--------|-----------|--------|
| body of a get | `SliceStore` reader, hash checked by SliceFS | yes | ✓ FLOWING |
| hits, misses, puts, errors, local bytes | counters of the engine | yes | ✓ FLOWING |
| entries, entry bytes, bytes on disk | redb table and file sizes | yes | ✓ FLOWING |
| bytes from peers | fixed 0 | not before Phase 4 | as planned |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Whole suite, new target folder | `cargo test --workspace --locked` | 163 passed, 0 failed, 0 ignored, on `0157ff6` (56 of them are `slicecache-measure` from Phase 1) | ✓ PASS |
| Format, lints, architecture | the three CI commands, on `0157ff6` | all pass | ✓ PASS |
| Same 8 MiB under two keys | `stats` after each put | bytes on disk did not change with the second put | ✓ PASS |

### Probe Execution

Not applicable: the phase declares no `probe-*.sh`.

### Requirements Coverage

| Requirement | Source Plan | Status | Evidence |
|-------------|-------------|--------|----------|
| CORE-01 composition root, settings, no globals | 02-01, 02-04 | ✓ SATISFIED | truths 1, 25, 26 |
| CORE-02 parts are injected traits | 02-01, 02-02 | ✓ SATISFIED | truths 4, 9, 15 |
| CORE-03 SliceFS as a library with a pinned tag | 02-01, 02-03 | ✓ SATISFIED | truths 2, 17, 18 |
| CORE-04 index from an opaque key to the root object | 02-01 | ✓ SATISFIED | truth 2; `RedbIndex`; `equal_keys_in_two_namespaces_are_two_entries` |
| CORE-05 a put survives a restart | 02-01, 02-02, 02-03 | ✓ SATISFIED | truths 3, 10 to 12, 20, 21 |
| CORE-06 in-memory parts, virtual clock | 02-02, 02-03 | ✓ SATISFIED | truths 4, 16, 19, 24 |
| CORE-07 stats in text and JSON | 02-04 | ✓ SATISFIED | truths 5, 27 |

REQUIREMENTS.md maps only CORE-01 to CORE-07 to this phase, and each is in a plan.

### Decision Coverage

No trackable decisions in CONTEXT.md (the gate skipped).

### Test Quality Audit

| Test File | Linked Req | Active | Skipped | Circular | Assertion Level | Verdict |
|-----------|-----------|--------|---------|----------|-----------------|---------|
| `slicecache/tests/` (config, daemon, damage, stats) | CORE-01, 03, 04, 05, 07 | 32 | 0 | no | behavioral | good |
| `slicecache-core` (unit, engine, contract) | CORE-02, 05, 06 | 44 | 0 | no | behavioral | good |
| `slicecache-store-slicefs` | CORE-03, 05, 06 | 26 | 0 | no | behavioral | good |
| `slicecache-index-redb` | CORE-04, 05, 06 | 5 | 0 | no | behavioral | good |

### Anti-Patterns Found

No TBD, FIXME, XXX, TODO or stub in the files of the phase.

| # | File | Finding | Severity | Impact |
|---|------|---------|----------|--------|
| W-1 | `crates/slicecache-core/src/commit.rs`, `IndexWrites` | At `b8122ec` one panic of the index poisoned the lock, and each later put failed until a restart. This came with the WR-02 fix | Fixed in `0157ff6` | Both users of the lock now take it with `unwrap_or_else(PoisonError::into_inner)`, which is safe because the lock guards no data. `a_panic_in_the_index_does_not_stop_later_puts` passes, and it fails when the old `unwrap()` is put back in a copy |
| I-1 | `crates/slicecache/src/http.rs` | 300 connections opened in a tight loop right after the start: in one of two runs macOS refused one (probably the queue of the system, which holds 128). The client then says that no daemon listens | ℹ️ Info | The build would go on without the cache. Look at it again in Phase 3 |

### Human Verification Required

None. The phase has only command-line output, and this check ran all README commands. The plans have no `<human-check>` items.

### Not Tested

- The probes of this check on Linux. The test suite passed there: CI of PR #10 is green for `b8122ec` and for `0157ff6`.
- A real power loss and a real full disk (the index has a test with simulated write errors).
- A real sleep of the laptop; the lost lease is simulated.
- The review notes IN-01 and IN-02, which stay open by decision.

### Gaps Summary

No gaps. W-1 is fixed. I-1 is a note for Phase 3.

---

_Verified: 2026-12-19T09:21:30Z_
_Verifier: Claude (gsd-verifier)_
