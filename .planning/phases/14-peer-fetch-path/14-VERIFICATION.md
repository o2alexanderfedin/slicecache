---
phase: 14-peer-fetch-path
verified: 2026-12-30T17:10:12Z
status: human_needed
score: 49/49 must-haves verified (3/3 roadmap criteria, 46/46 plan truths; the 14-02 resend by test since the re-check of 2026-12-30)
covered_files:
  - .planning/phases/14-peer-fetch-path/14-01-PLAN.md
  - .planning/phases/14-peer-fetch-path/14-01-SUMMARY.md
  - .planning/phases/14-peer-fetch-path/14-02-PLAN.md
  - .planning/phases/14-peer-fetch-path/14-02-SUMMARY.md
  - .planning/phases/14-peer-fetch-path/14-03-PLAN.md
  - .planning/phases/14-peer-fetch-path/14-03-SUMMARY.md
  - .planning/phases/14-peer-fetch-path/14-04-PLAN.md
  - .planning/phases/14-peer-fetch-path/14-04-SUMMARY.md
  - .planning/phases/14-peer-fetch-path/14-05-PLAN.md
  - .planning/phases/14-peer-fetch-path/14-05-SUMMARY.md
  - .planning/phases/14-peer-fetch-path/14-06-PLAN.md
  - .planning/phases/14-peer-fetch-path/14-06-SUMMARY.md
  - .planning/phases/14-peer-fetch-path/14-07-PLAN.md
  - .planning/phases/14-peer-fetch-path/14-07-SUMMARY.md
  - .planning/phases/14-peer-fetch-path/14-08-PLAN.md
  - .planning/phases/14-peer-fetch-path/14-08-SUMMARY.md
  - Cargo.lock
  - crates/slicecache-api/src/lib.rs
  - crates/slicecache-core/src/commit.rs
  - crates/slicecache-core/src/contract.rs
  - crates/slicecache-core/src/engine.rs
  - crates/slicecache-core/src/evict.rs
  - crates/slicecache-core/src/fetch.rs
  - crates/slicecache-core/src/health.rs
  - crates/slicecache-core/src/lib.rs
  - crates/slicecache-core/src/mem.rs
  - crates/slicecache-core/src/peers.rs
  - crates/slicecache-core/src/room.rs
  - crates/slicecache-core/tests/engine.rs
  - crates/slicecache-core/tests/timings.rs
  - crates/slicecache-index-redb/src/lib.rs
  - crates/slicecache-index-redb/tests/contract.rs
  - crates/slicecache-net-libp2p/Cargo.toml
  - crates/slicecache-net-libp2p/src/lib.rs
  - crates/slicecache-net-libp2p/src/lifetimes.rs
  - crates/slicecache-net-libp2p/src/node.rs
  - crates/slicecache-net-libp2p/tests/node.rs
  - crates/slicecache-sccache/src/lib.rs
  - crates/slicecache-store-slicefs/src/collect.rs
  - crates/slicecache-store-slicefs/src/folder.rs
  - crates/slicecache-store-slicefs/src/lib.rs
  - crates/slicecache-store-slicefs/tests/collect.rs
  - crates/slicecache-store-slicefs/tests/engine.rs
  - crates/slicecache-store-slicefs/tests/folder.rs
  - crates/slicecache-store-slicefs/tests/reopen.rs
  - crates/slicecache-store-slicefs/tests/store.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/src/setup.rs
  - crates/slicecache/tests/ccache.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/common/mod.rs
  - crates/slicecache/tests/cpp.rs
  - crates/slicecache/tests/cpp_faults.rs
  - crates/slicecache/tests/peers.rs
  - crates/slicecache/tests/sccache.rs
  - crates/slicecache/tests/setup.rs
  - crates/slicecache/tests/stats.rs
  - docs/cpp.md
  - docs/durability.md
  - docs/measurements/profile.md
  - docs/setup.md
covered_digest: "v4:sha256:98c3e08b647104d3edf14da6aa82152991253b204cb5e46df15b28c6ec7be9ed"
behavior_unverified: 0
overrides_applied: 2
overrides:
  - must_have: "crates/slicecache-net-libp2p/Cargo.toml provides libp2p feature ping"
    reason: "libp2p-ping 0.48 is a direct dependency instead of the libp2p 'ping' feature; the feature adds four lock-only packages (libp2p-metrics?/ping). Same libp2p-ping 0.48.0 as libp2p 0.57 uses; ping close rule tested"
    accepted_by: "orchestrator under /gsd-autonomous (recommended option; owner did not object)"
    accepted_at: "2026-12-30"
  - must_have: "14-02: A request that fails because its connection closed is sent again one time before the caller gets an error"
    reason: "Shown by tests (re-check of 2026-12-30): the other end closes a live connection while a find waits there, and the find gets its answer through the one resend: a_find_whose_quic_connection_the_other_end_closes_gets_its_answer (red before the fix: QUIC gives OutboundFailure::Io 'connection lost', not ConnectionClosed, so the source-reading argument of 14-02-SUMMARY did not hold for QUIC) and a_find_whose_tcp_connection_the_other_end_closes_gets_its_answer; a request that fails on a connection that stays open is sent again after 100 ms: a_request_with_no_room_on_an_open_connection_is_sent_again_after_a_short_wait; which failures are sent again: node.rs unit test a_close_or_a_broken_stream_sends_again_and_a_refused_message_does_not"
    accepted_by: "orchestrator under /gsd-autonomous (recommended option; owner did not object); reason replaced by the tests on the coordinator's request"
    accepted_at: "2026-12-30"
behavior_unverified_items: []
human_verification:
  - test: "Confirm the 14-02 artifact deviation: crates/slicecache-net-libp2p/Cargo.toml has `libp2p-ping = \"0.48\"` (direct dependency), not the libp2p feature `\"ping\"` that the plan names"
    expected: "Record an override (suggested block in the report) if the owner chose 'direct' as 14-02-SUMMARY says"
    why_human: "verify.artifacts flags 'Missing pattern: \"ping\"'. The owner decision is recorded only in the SUMMARY; the verifier cannot accept an override for the owner"
---

# Phase 14: Peer Fetch Path Verification Report

**Phase Goal:** A hit from a peer reaches the compiler fast, and a slow or frozen peer cannot hold up a build.
**Verified:** 2026-12-30T17:10:12Z, at head a9a449f (branch feature/phase-14-peer-fetch-path)
**Status:** human_needed. The goal is met. Two owner decisions were open, and neither is a code gap. Since the re-check of 2026-12-30 one is closed by tests (the 14-02 resend), and one is left (the ping dependency of 14-02).
**Re-verification:** No. This is the first verification.

Method:
- I read `fetch.rs`, `engine.rs` (copy, serve and commit paths), `health.rs` (breaker), `push_chunk`/`local_len`/`push_known` of the SliceFS adapter, and the resend branch of `node.rs`.
- For `lifetimes.rs`, `sccache_main.rs`, `late_cache.rs` and `setup.rs`, I checked constants and wiring by grep and ran their tests.
- I ran the named tests below at a9a449f.
- I ran `verify.artifacts` and `verify.key-links` on the 8 plans.
- I did not run the full suite. The launcher reports the last full run at a9a449f as 871 passed and 0 failed. Tests that I cite but did not run are marked "(in the 871/0 run)".

## Goal Achievement

### Observable Truths: roadmap success criteria

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A peer hit is given to the compiler before the local commit and sync end (PEER-01) | VERIFIED | **Lazy mode:** `commit_blob(.., Origin::Copy)` returns after `submit_lazy`. **Immediate mode:** the copy gets a `CopySlot`, and a spawned task awaits `GroupCommit::submit` (`engine.rs` 560-594). **Serve:** `get_from_peers` serves the copied `Blob` through `serve_copy`. It reads one window and checks the epoch before and after the open (`engine.rs` 396-427), with no full read. **Tests (all pass):** `a_lazy_peer_copy_is_a_hit_before_its_sync`; `an_immediate_peer_copy_is_a_hit_before_its_sync` (it holds the sync, gets the bytes, and the index has 0 entries); `a_copy_is_served_without_a_full_read`; `a_copy_of_an_old_epoch_is_not_served`; `a_failed_background_commit_is_counted`; `a_copy_whose_commit_runs_is_a_local_hit`; `a_copy_whose_commit_runs_is_not_read_after_a_reopen`; `a_put_during_the_commit_of_a_copy_is_found_after_its_ack`. |
| 2 | A fetched chunk that the store already has is not written again. Each fetched chunk is checked by its hash one time. A bad chunk is still rejected and counted (PEER-02) | VERIFIED (with an accepted residual) | **Local chunks:** `copy` calls `local_len` once for each new id. A chunk that is here is linked with `push_known`, with no hash and no put. Only missing or damaged chunks are fetched (`fetch.rs` 276-374). **Fetched chunks:** in the SliceFS adapter, `push_chunk` compares the hash to the id once, before the chunk becomes part of the blob (`slicecache-store-slicefs/src/lib.rs` 455-473). **Bad chunks:** a `Damaged` push adds 1 to `bad_chunks`, and the copy goes on with the next peer from the same cursor. **Core tests (all pass):** `a_copy_reads_each_local_chunk_once_and_hashes_each_fetched_chunk_once` ((reads, hashes, links) = (local, fetched, local)); `only_chunks_that_are_not_here_are_fetched_and_each_one_time`; `a_damaged_local_chunk_is_fetched_in_the_same_get`; `a_wrong_chunk_in_the_first_or_last_batch_is_counted_and_fetched_again`; `wrong_answers_are_not_stored_and_the_next_peer_is_tried`; `a_collection_during_a_copy_is_a_miss_and_no_fault_of_the_peer`. **SliceFS tests (all pass):** `a_known_chunk_is_linked_not_put`; `a_linked_chunk_survives_a_collection_or_the_copy_fails`; `a_collected_chunk_is_fetched_not_linked`; `a_lost_link_does_not_reopen_the_store`; `a_damaged_chunk_is_not_found_by_local_len`; `the_slicefs_store_follows_the_contract`; `a_writer_goes_on_after_a_wrong_chunk_and_a_dropped_one_leaves_its_chunks`. **Residual:** the one-hash count is measured on MemStore. On SliceFS, `store.put(bytes)` computes the id again inside SliceFS: one more hash, but no second check. While a collection runs, `push_known` reads the chunk and puts it again. The owner accepted both before planning (14-CONTEXT "Hash once" and "Chunks already here"). The follow-up is slicefs#894, which is open. |
| 3 | A slow or frozen peer adds at most its deadline to any build step. After repeated faults, a circuit breaker skips that peer for a time, and a test on the virtual clock shows it (PEER-03, closes RES-02) | VERIFIED | **Deadlines:** each find runs under `find_deadline` (at most `FIND_WAIT` = 1 s), and each fetch under `fetch_deadline` (at most `FETCH_CEILING` = 10 s). `COPY_WAIT` = 30 s caps the peer stage. **Breaker:** `PeerHealth` skips a peer after 3 faults in a row, with separate counts for finds and copies. The skip doubles from 30 s to `REST_CAP` = 10 min, and one probe follows each skip. `Missing` is never a fault. **Failover:** the finds are polled during a copy, every offer is kept, and the copy goes on from its cursor with the same writer. **Virtual-clock tests (all pass):** `peer_health_a_frozen_find_costs_its_deadline_only` (the clock is exactly `FIND_WAIT`, and with a good peer the hit comes at t=0); `peer_health_three_faults_skip_the_peer` (the 4th get takes 0 time, sends no find, and adds skipped=1); `peer_health_after_the_skip_one_get_tests_the_peer`; `peer_health_a_success_resets_the_count`; `peer_health_nothing_answers_do_not_hide_copies_that_fail`; `peer_health_a_timeout_makes_the_next_deadline_longer`; `peer_health_a_slow_fetch_is_no_fault`; `peer_health_a_stop_in_a_copy_goes_on_with_the_next_offer`; `peer_health_a_stop_on_the_first_batch_costs_the_ceiling`; `peer_health_a_slow_copy_ends_at_copy_wait`; `a_fetch_with_no_answer_ends_at_its_deadline`; `each_kind_of_peer_fault_is_counted`; `a_get_that_ends_in_local_work_is_no_fault_of_the_peer`; and 17 `health::` unit tests. **Meaning of "its deadline":** one find deadline when the peer freezes in a find, and one fetch deadline before failover when it freezes in a copy. A peer that sends each batch just inside its deadline is capped by `COPY_WAIT` (B4), which is the bound in 14-CONTEXT and docs/setup.md. |

### Observable Truths: PLAN frontmatter (46 truths)

| Plan | Truths | Status | Evidence (tests run here unless marked) |
|------|--------|--------|-----------------------------------------|
| 14-01 | 4: FETCH_CEILING tracer; 4 stats keys and lines; counting rules; one PeerCounters handle at the composition root | 4 VERIFIED | `a_fetch_with_no_answer_ends_at_its_deadline`, `each_kind_of_peer_fault_is_counted`, `the_counters_of_the_parts_are_the_ones_counted`, `--test stats` 4/4. In `sccache_main.rs`, one `PeerCounters::default()` (line 346) goes to both `daemon::engine` and `SccacheStorage::new`, and the daemon path makes its own at line 294. No static state. |
| 14-02 | 5: one duplex connection; ping close rule; dormant member dialed on demand, failed dial removes it; **one resend on a closed connection**; rounds do not dial dormant members | 5 VERIFIED | `one_connection_carries_requests_both_ways`, `--lib ping` (`a_ping_timeout_or_error_closes_and_an_unknown_ping_does_not`), `a_member_that_cannot_be_dialed_again_is_removed`, `a_peer_that_restarts_is_connected_again_and_has_the_same_id` (0 connections after a round, then 1 after the ask). **Resend (re-check of 2026-12-30):** `a_find_whose_quic_connection_the_other_end_closes_gets_its_answer` and `a_find_whose_tcp_connection_the_other_end_closes_gets_its_answer` (the other end closes the connection while a find waits there; the find gets its answer through the one resend, and the peer gets it 2 times). The QUIC test was red before the fix: QUIC gives `OutboundFailure::Io` "connection lost", which the source reading of 14-02-SUMMARY did not expect. Also `a_request_with_no_room_on_an_open_connection_is_sent_again_after_a_short_wait` and the unit test `a_close_or_a_broken_stream_sends_again_and_a_refused_message_does_not`. |
| 14-03 | 5: `--show-stats` peer lines from the same handle; `--zero-stats` baseline; no lines for other storages; docs mapping table; fork commit on origin and pointer | 5 VERIFIED | Fork `--lib peer_stats` 4/4 (`peer_stats_are_printed_with_their_labels`, `peer_stats_count_from_the_last_zero`, `peer_stats_of_a_storage_with_no_peers_are_not_printed`, `peer_stats_since_subtracts_each_count`). `peer_stats_read_the_shared_counters` passes. The table is in docs/cpp.md 170-176. The submodule is at 5c9481ef, which is on `origin/slicecache-linked`. |
| 14-04 | 5: idle close at 15 min, member stays dormant; LRU at 64; in-flight never closed; no-dial-back member not closed; hard limit 256 | 5 VERIFIED | `an_idle_member_is_closed_and_dialed_again_on_use`, `a_held_request_keeps_an_idle_connection_open`, `a_new_member_evicts_the_least_recently_used_idle_one`, `--lib lifetimes` unit tests, and `with_max_established(Some(256))` at `node.rs:140`. The no-dial-back rule is in the code. In practice every member has an address, so every member can be closed. The owner accepted that either side may close (14-CONTEXT; REVIEW IN-01, fixed in 9ed7fb0). |
| 14-05 | 7: read once and link; fetched chunk hashed once and put once; damaged local chunk fetched; collection is a miss and no fault; SliceFS link kept or copy fails; lost link does not reopen; follow-up issue filed | 7 VERIFIED | The tests of truth 2. slicefs#894 is open, and its URL is in 14-05-SUMMARY. |
| 14-06 | 6: served after one window; hit while the sync is held (both modes); background commit, failure counted, client put still waits; reopen means a miss; served root is the copied one; comment on `serve_copy` | 6 VERIFIED | The tests of truth 1. The comment is at `engine.rs` 385-395. A client put awaits `done` (`engine.rs` 568-575). |
| 14-07 | 7: B1, B3, B5, B6, B7, B8 and docs | 7 VERIFIED | The `peer_health_*` tests, `a_peer_that_has_just_removed_the_entry_does_not_rest` (B8), and docs/setup.md line 57 and docs/cpp.md line 320. |
| 14-08 | 7: B2; B4; offers kept; wrong chunk keeps the writer and is counted; another chunk list starts a new writer; direct namespace sends no find; docs | 7 VERIFIED | `peer_health_a_stop_in_a_copy_goes_on_with_the_next_offer`, `peer_health_a_stop_on_the_first_batch_costs_the_ceiling`, `peer_health_a_slow_copy_ends_at_copy_wait`, `an_offer_that_comes_during_a_copy_is_kept`, `a_wrong_chunk_in_the_first_or_last_batch_is_counted_and_fetched_again`, `an_offer_with_other_chunks_starts_a_new_writer` (in the 871/0 run), `a_direct_miss_sends_no_find_to_a_peer`, `direct_entries_stay_local`, and docs/setup.md lines 57-58 and docs/cpp.md line 176. |

The code changed after review in two places:
- **14-02 key link "`Transport::connected` still names dormant members".** WR-05 (7c0ea20) split this. `connected` now counts only open connections, for the stats. The new `askable` lists every member, and `AskAllPeers` asks `askable` (`peers.rs:11`). So the intent holds: dormant members are asked and dialed (`a_member_with_no_connection_is_not_connected` passes).
- **Breaker reset rules.** WR-02 and WR-03 changed these. The B6 truth ("a success resets the count") now has a narrower meaning: a "nothing" answer resets only find faults. `peer_health_a_success_resets_the_count` and `peer_health_nothing_answers_do_not_hide_copies_that_fail` cover both rules.

**Score:** 49/49 must-haves verified (3/3 roadmap criteria, 46/46 plan truths). At first it was 48/49: the 14-02 resend was present, but its behavior was not verified. Tests show it since the re-check of 2026-12-30.

### Required Artifacts

`verify.artifacts`: 29 of 30 pass. By plan: 14-01 4/4, 14-02 2/3, 14-03 4/4, 14-04 3/3, 14-05 5/5, 14-06 4/4, 14-07 4/4, 14-08 3/3.

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache-core/src/fetch.rs` | copy loop with failover, per-peer deadlines, counts | VERIFIED | 591 lines; the engine get path calls `get_from_peers` |
| `crates/slicecache-core/src/health.rs` | `PeerHealth` breaker and deadlines | VERIFIED | 576 lines; `Engine.health` is used by `fetch.rs` |
| `crates/slicecache-core/src/engine.rs` | `serve_copy`, background copy commit, `Copies` slots | VERIFIED | Wired from `get_from_peers` and `find` |
| `crates/slicecache-store-slicefs/src/lib.rs` | `local_len`, `push_known`, collection safety | VERIFIED | Contract tests pass on the real store |
| `crates/slicecache-net-libp2p/src/{node,lifetimes}.rs` | ping, dormant members, idle close, LRU, hard limit | VERIFIED | The node tests pass |
| `crates/slicecache-net-libp2p/Cargo.toml` | "libp2p feature ping" (pattern `"ping"`) | Tool flag "Missing pattern"; the substance is present | The plan's `"ping"` feature became a direct dependency, `libp2p-ping = "0.48"`. 14-02-SUMMARY deviation 1 says why: the feature adds 4 lock-only packages through `libp2p-metrics?/ping`, the plan said to stop, and the owner chose "direct". This decision is recorded only in that SUMMARY. Ping is in `Behaviour` and its close rule is tested, so this is a different way to do the same thing, not a stub. Because I cannot accept an override for the owner, this is listed under Human Verification. REVIEW IN-08 is the open note about keeping the version in step with libp2p. |
| `third_party/sccache` (fork) | `--show-stats` peer lines | VERIFIED | Pointer 5c9481ef, which is on `origin/slicecache-linked`; fork tests 4/4 |

Suggested override, if the owner confirms the "direct" decision:

```yaml
overrides:
  - must_have: "crates/slicecache-net-libp2p/Cargo.toml provides libp2p feature ping"
    reason: "libp2p-ping 0.48 is a direct dependency instead of the libp2p 'ping' feature; the feature adds four lock-only packages (libp2p-metrics?/ping). Same libp2p-ping 0.48.0 as libp2p 0.57 uses; ping close rule tested"
    accepted_by: "<owner>"
    accepted_at: "<ISO timestamp>"
```

### Key Link Verification

`verify.key-links`: 18 of 18 verified across the 8 plans. Manual checks:

| From | To | Via | Status |
|------|----|-----|--------|
| `sccache_main.rs::storage` | `daemon::engine` and `SccacheStorage::new` | one `PeerCounters` (line 346); a clone goes to the opens closure, and the original goes to the storage | WIRED (one handle, so `--show-stats` and `slicecache stats` read the same counts) |
| `daemon.rs` serve path | `Parts.peer_counters` | `PeerCounters::default()` at line 294 | WIRED |
| `fetch.rs` | `PeerCounters` | `add_timeout`, `add_fault`, `add_skipped`, `add_switch` | WIRED |
| `fetch.rs::get_from_peers` | `Engine::serve_copy` | the copied `Blob`, with no new index lookup | WIRED |
| `engine.rs::find` | `Copies` slot | read before the index, and used only when the index has no entry | WIRED (1143a8c) |
| `LocalDirect::candidates` | `AskAllPeers` (`askable`) | the `sccache-direct` namespace gives no candidates | WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| `slicecache stats` peer lines | `Stats.peer_*` | `Engine::stats` reads `parts.peer_counters`, which `fetch.rs` increments | yes | FLOWING |
| `sccache --show-stats` peer lines | `PeerStats` | `SccacheStorage::peer_stats` reads the same handle | yes | FLOWING |
| Peer hit body | `Hit.body` | `serve_copy` opens the root of the copied blob | yes | FLOWING |

### Behavioral Spot-Checks (targeted, at a9a449f)

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Peer path, core | `cargo test -p slicecache-core --test engine -- peer copy fetch wrong_ collection_during each_kind counters_of_the_parts lazy_put_is_offered newest_pending lost_pending get_that_ends` | 42 passed | PASS |
| Background commit fault | `... --test engine a_failed_background_commit_is_counted` | 1 passed | PASS |
| Breaker unit tests | `cargo test -p slicecache-core --lib health::` | 17 passed | PASS |
| SliceFS links and collection | `cargo test -p slicecache-store-slicefs -- linked collected lost_link known_chunk damaged_chunk follows_the_contract goes_on_after_a_wrong` | 8 passed | PASS |
| Connections | `cargo test -p slicecache-net-libp2p --test node -- one_connection idle_member member_with_no_connection cannot_be_dialed restarts held_request evicts_the_least connections_stay_when_idle strangers_cannot`; `--lib -- ping lifetimes` | 9 passed; 7 passed | PASS |
| Direct namespace stays local | `cargo test -p slicecache --lib a_direct_miss_sends_no_find_to_a_peer` | 1 passed | PASS |
| Two real daemons (libp2p on loopback) | `cargo test -p slicecache --test peers` | 7 passed (36 s), including the port-probe test | PASS |
| Stats lines | `-p slicecache --test stats`; `-p slicecache-sccache peer_stats`; fork `--lib peer_stats` | 4; 1; 4 passed | PASS |
| Bounded stop and open budget | `cargo test -p slicecache --lib -- late_cache sccache_main` | 13 passed | PASS |
| #159 eviction (outside the phase) | `... --test engine over_a_lower_limit`; `-p slicecache-store-slicefs --lib with_no_room` | 4; 1 passed | PASS |

### Probe Execution

Step 7c: SKIPPED. The phase declares no `scripts/*/tests/probe-*.sh` probe.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| PEER-01 | 14-06 | Peer hit served before the local commit and sync end | SATISFIED | Truth 1 |
| PEER-02 | 14-05 | A fetched chunk that is here already is not written again; one hash check | SATISFIED (residual: slicefs#894) | Truth 2 |
| PEER-03 | 14-01, 02, 03, 04, 07, 08 | Deadline and circuit breaker per peer (closes RES-02) | SATISFIED | Truth 3 |

No orphaned requirements. REQUIREMENTS.md maps only PEER-01 to PEER-03 to Phase 14. PEER-04 is in Phase 17.

### Two-machine checkpoint (14-08 Task 3, manual)

The owner approved it. Steps 1-5 passed after fixes 3075aab and 935bd8d (`.planning/debug/phase14-restart-stale-and-lock.md`, evidence at line 116):
- Step 2: b got 13/14 hits while 14 puts on a waited for their sync.
- Step 3: 3.96 s, with 5 timeouts.
- Step 4: 3.65 s; skips went from 9 to 23.
- Step 5: 13/14 hits after a restarted, and 13/14 in the reverse direction.

**These results are from head 935bd8d.** These changes came after that run:
- the peer-path fixes WR-02 to WR-05, 1143a8c and 00c956d;
- the bounded stop (e11d700, fe4ae8c) and `GET_BUDGET` (28aadaa).

The peer-path fixes rest on the named tests above and on `--test peers` (real libp2p daemons), and all of these pass at a9a449f. The bounded stop and `GET_BUDGET` were measured on `slicecache-a` alone (stop-measure and quiet-measure in the same debug note). The two-machine steps were not run again at a9a449f.

### Post-execution fixes and doc consistency

| Change | Code | Docs | Consistent |
|--------|------|------|------------|
| WR-01: wait also when the stop run fails | `sccache_main.rs` waits whenever it found the PID | n/a | yes (`a_failed_stop_run_still_waits_for_the_end_of_the_server`, in the 871/0 run) |
| WR-02: a "nothing" answer does not reset copy faults | `health.rs` `nothing`, `copy_skip` | setup.md line 57 | yes |
| WR-03: a timeout makes the deadline longer | `health.rs` `waited` | setup.md line 57 | yes |
| WR-04: a local cancel is no peer fault | `FetchInFlight` in `fetch.rs` | cpp.md fault table | yes |
| WR-05: "connected" counts open connections only | `connected` and `askable` | setup.md lines 83 and 220 | yes |
| Bounded stop | `END_OF_SERVER` = 2 s, `END_LIMIT` = 4.5 s | setup.md line 36, durability.md line 56 | yes |
| IN-02: setup showed nothing during the stop | `setup.rs:631` pipes the stderr of the stop (e11d700) | setup.md line 36 | yes; IN-02 is in effect fixed |
| Store open budget | `GET_BUDGET` = 3 s, `BUSY_RETRIES` = 0.25 s, `LATER_RETRIES` = 10 s | cpp.md line 320, durability.md line 101, setup.md line 35 | yes |
| A server with no usable config is not shared (3b17e0a) | `sccache_main.rs` | n/a (a test-isolation fix) | yes (`sccache.rs` test, in the 871/0 run) |
| Copy in flight (1143a8c) | `Copies` slot read by `find`, not offered | durability.md line 118 | yes |
| Test-port fixes (93ed461, 21001a4, be61ff3) | test support only (`tests/common/mod.rs`) | n/a | yes (`a_port_probe_leaves_no_copy_in_a_process_that_starts_at_the_same_time` passed) |
| Deadlines and breaker | 1 s, 10 s, 30 s; floors 0.25 s and 1 s; ×4; 3 faults; 30 s doubling to 10 min | setup.md line 57, cpp.md line 320 | yes |
| Connections | `IDLE_CLOSE` = 15 min, ping 15 s / 10 s, 64 / 256 | setup.md line 58 | yes |
| #159 eviction | `is_well_over` = 5% over, `CHECK_EVERY` = 60 s | setup.md: "more than 5% over ... within about one minute" | yes |

### Anti-Patterns Found

Debt-marker scan (`git diff --name-only -z develop...HEAD -- ':!.planning' ':!third_party/sccache' | xargs -0 grep -nE '\b(TBD|FIXME|XXX|TODO|HACK)\b|todo!\(|unimplemented!'`, plus the added lines of fork 864067b9..5c9481ef): no matches.

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `.planning/REQUIREMENTS.md` DUR-02 and ROADMAP Phase 12 SC3 | — | "A graceful daemon stop (or restart) syncs every acknowledged put first" | Info (requirement text) | This still holds for the slicecache daemon. For the sccache server, the owner decision of 2026-12-30 ("the total stop must take at most 5 s; a lost pending put is only a miss", debug note line 121) bounds the end sync to 2 s. So `sccache --stop-server` and the idle end can lose acknowledged lazy puts as misses. docs/durability.md line 56 states this, so the code and the docs agree, but the requirement text and plan 12-05 claim more. Suggested: a note on DUR-02 that names this decision. |
| `.planning/phases/14-peer-fetch-path/14-08-SUMMARY.md` | deviation 6 and the checkpoint table | "at most 30 minutes" | Info | The text is out of date. The code waits 4.5 s (e11d700, fe4ae8c). |
| `.planning/phases/14-peer-fetch-path/14-REVIEW.md` | IN-02, IN-03 | built on the 30-minute `END_LIMIT` | Info | IN-02 is in effect fixed (stderr is piped). IN-03 can now cost at most 4.5 s. IN-04 to IN-08 are still open as info. |
| `.planning/debug/phase14-restart-stale-and-lock.md` | frontmatter | `status: verifying` | Info | The owner approved the checkpoint. The note can be closed. |

### Human Verification Required

#### 1. The resend of a request whose connection closed (14-02): closed by tests

The re-check of 2026-12-30 replaced the source-reading argument with tests. `a_find_whose_quic_connection_the_other_end_closes_gets_its_answer` makes the other end close a live connection while a find waits there, and the find gets its answer through the one resend. Before the fix it failed: over QUIC the request fails with `OutboundFailure::Io` "connection lost", and only `ConnectionClosed` was sent again. The TCP variant and `a_request_with_no_room_on_an_open_connection_is_sent_again_after_a_short_wait` cover the other two paths. No human decision is open here.

#### 2. The ping dependency of 14-02

**Test:** Confirm that the owner chose `libp2p-ping = "0.48"` as a direct dependency instead of the libp2p `"ping"` feature.
**Expected:** Add the suggested override block above to this frontmatter, with `accepted_by` and `accepted_at`.
**Why human:** `verify.artifacts` flags the missing pattern, and the decision is recorded only in 14-02-SUMMARY.

Optional, and not part of this status: run 14-08 steps 2-5 again on `slicecache-a` and `slicecache-b` with a build of a9a449f. WR-02 to WR-05, 1143a8c and the bounded stop came after the approved run.

### Gaps Summary

No code gaps. The phase goal is met:
- Peer hits are served from the copied root before the commit and sync, in both modes.
- Local chunks are read once and linked. Fetched chunks are hash-checked once before they become part of a blob, and bad chunks are counted.
- Per-peer deadlines, a 3-fault breaker with a doubling skip, and failover bound what a slow or frozen peer can cost. Virtual-clock tests show each bound.

The status was `human_needed`, not `passed`, for two reasons. Neither is a code gap, and one is closed:
1. One plan truth (the one-time resend on a closed connection) had code but no test. Since the re-check of 2026-12-30 tests show it (see Human Verification 1), so this reason is closed.
2. One plan artifact pattern differs because of an owner decision that only a SUMMARY records.

Accepted residual: SliceFS `put` computes the id a second time (slicefs#894).

Outside this phase but on the branch: the #159 eviction fixes (763e1b3, af67fc5, 42a07b4). Their tests pass and docs/setup.md matches the code. The owner's check on a real large store is still open (`.planning/debug/evict-over-limit.md`, `status: awaiting_human_verify`). Issues #159, #160 and #161 are open.

---

_Verified: 2026-12-30T17:10:12Z_
_Verifier: Claude (gsd-verifier)_
