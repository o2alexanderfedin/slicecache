---
phase: 14-peer-fetch-path
verified: 2026-12-31T02:49:39Z
status: passed
score: 49/49 must-haves verified (3/3 roadmap criteria, 46/46 plan truths; the 14-02 resend through an accepted override; 1 artifact override)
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
  - crates/slicecache-net-libp2p/src/wire.rs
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
covered_digest: "v4:sha256:511dbd9cf46b12dfaeb2014bada1d9856923f320e2cbb5322050f58ba3aef595"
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
re_verification:
  previous_status: human_needed
  previous_score: 49/49
  gaps_closed:
    - "Human item: the ping dependency of 14-02 (now an accepted override in this frontmatter)"
    - "Human item: the 14-02 resend (now shown by tests that exist and pass at 994bc27)"
  gaps_remaining: []
  regressions: []
behavior_unverified_items: []
---

# Phase 14: Peer Fetch Path Verification Report

**Phase Goal:** A hit from a peer reaches the compiler fast, and a slow or frozen peer cannot hold up a build.
**Verified:** 2026-12-31T02:49:39Z, at head 994bc27 (branch feature/phase-14-peer-fetch-path)
**Status:** passed
**Re-verification:** Yes. The report of a9a449f became stale, because the source changed after it: the hello rule (50b7fe0, 07bc23a), the bye at a clean stop and the resend of a broken stream (4ecb3b4), and the stop hook of the sccache server (3cadc53).

Method:
- I read the source diff a9a449f..994bc27 of `node.rs`, `wire.rs`, `daemon.rs`, `sccache_main.rs`, `late_cache.rs` and `slicecache-sccache/src/lib.rs`, and the new tests. `engine.rs`, `fetch.rs`, `health.rs`, the SliceFS adapter and `docs/` did not change after a9a449f, so their evidence from the last report still applies. I checked it again by the named tests below.
- I ran `verify.artifacts` and `verify.key-links` on the 8 plans again.
- I ran targeted tests at 994bc27 (list below). I did not run the full suite. The launcher reports the last full run, at 3cadc53 or later, as 886 passed, 0 failed and 1 ignored.

## Goal Achievement

### Observable Truths: roadmap success criteria

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A peer hit is given to the compiler before the local commit and sync end (PEER-01) | VERIFIED | No change after a9a449f. **Lazy mode:** `commit_blob(.., Origin::Copy)` (`engine.rs:525`) returns after `submit_lazy`. **Immediate mode:** the copy gets a `CopySlot`, and a spawned task awaits `GroupCommit::submit`. **Serve:** `get_from_peers` serves the copied `Blob` through `serve_copy` (`engine.rs:396`): one window, with an epoch check before and after the open. **Tests (pass at 994bc27, in the core `--test engine` filter of 40):** `a_lazy_peer_copy_is_a_hit_before_its_sync`, `an_immediate_peer_copy_is_a_hit_before_its_sync`, `a_copy_is_served_without_a_full_read`, `a_copy_of_an_old_epoch_is_not_served`, `a_failed_background_commit_is_counted`, `a_copy_whose_commit_runs_is_a_local_hit`. On real daemons: `a_lazy_put_goes_to_the_peers_before_its_sync` (`--test peers`). On two machines at 3cadc53: b got 13 of 14 hits in 1.27 s while a's puts waited for their sync (14-08-SUMMARY, last re-check, step 2). |
| 2 | A fetched chunk that the store already has is not written again. Each fetched chunk is checked by its hash one time. A bad chunk is still rejected and counted (PEER-02) | VERIFIED (with an accepted residual) | No change after a9a449f. `copy` calls `local_len` once for each new id, and links a chunk that is here with `push_known`, with no hash and no put. `push_chunk` of the SliceFS adapter compares the hash to the id once. A `Damaged` push adds 1 to `bad_chunks`, and the copy goes on with the next peer. **Tests (pass at 994bc27):** `a_copy_reads_each_local_chunk_once_and_hashes_each_fetched_chunk_once`, `only_chunks_that_are_not_here_are_fetched_and_each_one_time`, `a_damaged_local_chunk_is_fetched_in_the_same_get`, `a_wrong_chunk_in_the_first_or_last_batch_is_counted_and_fetched_again`, `wrong_answers_are_not_stored_and_the_next_peer_is_tried`, `a_collection_during_a_copy_is_a_miss_and_no_fault_of_the_peer`; SliceFS: `a_known_chunk_is_linked_not_put`, `a_linked_chunk_survives_a_collection_or_the_copy_fails`, `a_collected_chunk_is_fetched_not_linked`, `a_lost_link_does_not_reopen_the_store`, `a_damaged_chunk_is_not_found_by_local_len`, `the_slicefs_store_follows_the_contract`, `a_writer_goes_on_after_a_wrong_chunk_and_a_dropped_one_leaves_its_chunks` (8 in all). **Residual:** on SliceFS, `store.put(bytes)` computes the id again inside SliceFS (one more hash, no second check), and `push_known` reads and puts again while a collection runs. The owner accepted both (14-CONTEXT "Hash once" and "Chunks already here"). Follow-up slicefs#894 is open. |
| 3 | A slow or frozen peer adds at most its deadline to any build step. After repeated faults, a circuit breaker skips that peer for a time, and a test on the virtual clock shows it (PEER-03, closes RES-02) | VERIFIED | **Deadlines wrap the whole transport call:** `fetch.rs:168-169` puts `transport.find` inside `within(find_deadline)` (at most `FIND_WAIT` = 1 s), and `fetch.rs:385-391` puts `transport.fetch` inside `within(fetch_deadline)` (at most `FETCH_CEILING` = 10 s). `COPY_WAIT` = 30 s caps the peer stage. So the new waits inside the node (a resend parked for up to `RESEND_WAIT` = 100 ms, `node.rs:72`, or the about 5 s wait for QUIC stream credit of #165) stay inside the deadline of the engine; at the worst they become a timeout. **Breaker:** `PeerHealth` skips a peer after 3 faults in a row, the skip doubles from 30 s to 10 min, and one probe follows each skip. **Virtual-clock tests (pass at 994bc27):** `peer_health_a_frozen_find_costs_its_deadline_only`, `peer_health_three_faults_skip_the_peer`, `peer_health_after_the_skip_one_get_tests_the_peer`, `peer_health_a_success_resets_the_count`, `peer_health_a_stop_in_a_copy_goes_on_with_the_next_offer`, `peer_health_a_stop_on_the_first_batch_costs_the_ceiling`, `peer_health_a_slow_copy_ends_at_copy_wait`, `a_fetch_with_no_answer_ends_at_its_deadline`, `each_kind_of_peer_fault_is_counted`, and the 17 `health::` unit tests. **New code makes the bound smaller in practice, not larger:** a peer that restarts with no close is asked on its new connection at once (`a_peer_that_restarts_with_no_close_is_asked_on_its_new_connection`, `..._after_b_dialed_it_is_asked_at_once`), and a peer that stops cleanly costs no find timeout (`a_peer_that_stops_costs_no_find_timeout`, `a_peer_that_stops_while_a_find_waits_there_ends_the_find_at_once`, `a_daemon_that_stops_costs_its_peer_no_find_timeout`, `a_server_that_stops_is_no_peer_of_the_other_server_at_once`, `a_server_that_ends_when_idle_is_no_peer_of_the_other_server_at_once`). Two machines: at a9a449f a paused peer cost 4.64 s with 5 timeouts and then skips (steps 3-4). Steps 3-5a were not run again after `node.rs` changed; at head the frozen-peer path rests on the virtual-clock tests above, on `fetch.rs` and `health.rs` (unchanged since a9a449f), on the deadline wrap, and on `a_paused_peer_holds_a_compile_for_a_short_time` (`cpp_faults.rs:646`, in the 886/0 run). At 3cadc53 a clean stop, and a stop with a restart, gave 13 of 14 hits with 0 timeouts and 0 skips (steps "new" and 5b). |

### Observable Truths: PLAN frontmatter (46 truths)

| Plan | Truths | Status | Evidence (tests run at 994bc27 unless marked) |
|------|--------|--------|-----------------------------------------------|
| 14-01 | 4: FETCH_CEILING tracer; 4 stats keys and lines; counting rules; one PeerCounters handle at the composition root | 4 VERIFIED | `a_fetch_with_no_answer_ends_at_its_deadline`, `each_kind_of_peer_fault_is_counted`, `the_counters_of_the_parts_are_the_ones_counted`, `--test stats` 4/4, `slicecache-sccache peer_stats` 1/1. One `PeerCounters::default()` at `sccache_main.rs:347` goes to `daemon::engine` and to `SccacheStorage::new`; the daemon makes its own at `daemon.rs:310`. No static state. |
| 14-02 | 5: one duplex connection; ping close rule; dormant member dialed on demand, failed dial removes it; one resend on a closed connection; rounds do not dial dormant members | 5 VERIFIED (the resend through override 2) | `one_connection_carries_requests_both_ways`, `a_ping_timeout_or_error_closes_and_an_unknown_ping_does_not`, `a_member_that_cannot_be_dialed_again_is_removed`, `a_peer_that_restarts_is_connected_again_and_has_the_same_id`. **Resend:** the four tests named in override 2 exist (`tests/node.rs` 708-771 and the unit test at the end of `node.rs`) and pass at 994bc27. `sent_again` (`node.rs`) sends a `ConnectionClosed` or a stream `Io` error again one time, but not a message that the protocol refused (`wire::is_refused`), a timeout or a dial failure. **New: a bye.** A peer that says bye is forgotten (`forget`), not kept as dormant. The truth speaks of a close, and a close with no bye still keeps the member dormant (`a_peer_that_restarts_is_connected_again_and_has_the_same_id` passes). The bye is an explicit word that the peer stops, so this is a new rule beside the truth, not against it. |
| 14-03 | 5: `--show-stats` peer lines from the same handle; `--zero-stats` baseline; no lines for other storages; docs mapping table; fork commit on origin and pointer | 5 VERIFIED | The fork pointer is still 5c9481ef (`git ls-tree HEAD third_party/sccache`), the same as at a9a449f, so the fork `--lib peer_stats` 4/4 result of the last report applies (not run again). `peer_stats_read_the_shared_counters` passes. The table is in docs/cpp.md 170-176. |
| 14-04 | 5: idle close at 15 min, member stays dormant; LRU at 64; in-flight never closed; no-dial-back member not closed; hard limit 256 | 5 VERIFIED | `an_idle_member_is_closed_and_dialed_again_on_use`, `a_held_request_keeps_an_idle_connection_open`, `a_new_member_evicts_the_least_recently_used_idle_one`, the 6 `lifetimes::` unit tests, `with_max_established(Some(MAX_ESTABLISHED))` at `node.rs:178` (256). **New close paths:** `close_older` (a hello closes the connections of that peer that opened more than 2 s before) and `Node::stop` close connections that can have requests in flight. The truth is "never closed by the idle or the LRU rule", and these are neither. A request in flight on a closed connection is sent again one time (the resend above). `a_second_connection_of_a_live_peer_closes_nothing` and `connections_of_a_dial_at_the_same_moment_both_stay` show that a live peer loses no connection by the hello rule. |
| 14-05 | 7: read once and link; fetched chunk hashed once and put once; damaged local chunk fetched; collection is a miss and no fault; SliceFS link kept or copy fails; lost link does not reopen; follow-up issue filed | 7 VERIFIED | The tests of truth 2. slicefs#894 is open. |
| 14-06 | 6: served after one window; hit while the sync is held (both modes); background commit, failure counted, client put still waits; reopen means a miss; served root is the copied one; comment on `serve_copy` | 6 VERIFIED | The tests of truth 1. `engine.rs` did not change after a9a449f. |
| 14-07 | 7: B1, B3, B5, B6, B7, B8 and docs | 7 VERIFIED | The `peer_health_*` tests, `a_peer_that_has_just_removed_the_entry_does_not_rest` (B8), docs/setup.md line 57 and docs/cpp.md line 320. |
| 14-08 | 7: B2; B4; offers kept; wrong chunk keeps the writer and is counted; another chunk list starts a new writer; direct namespace sends no find; docs | 7 VERIFIED | `peer_health_a_stop_in_a_copy_goes_on_with_the_next_offer`, `peer_health_a_stop_on_the_first_batch_costs_the_ceiling`, `peer_health_a_slow_copy_ends_at_copy_wait`, `an_offer_that_comes_during_a_copy_is_kept`, `a_wrong_chunk_in_the_first_or_last_batch_is_counted_and_fetched_again`, `an_offer_with_other_chunks_starts_a_new_writer` (run by name with `an_offer_that_comes_during_a_copy_is_kept`, B8 and `the_counters_of_the_parts_are_the_ones_counted`: 4 passed), `a_direct_miss_sends_no_find_to_a_peer`, `direct_entries_stay_local`. The two-machine checkpoint passed again at 3cadc53 (see below). |

Notes from the last report that still hold: WR-05 split `connected` (open connections only, for the stats) from `askable` (every member; `AskAllPeers` asks it), and WR-02/WR-03 narrowed the B6 reset rule; `peer_health_a_success_resets_the_count` and `peer_health_nothing_answers_do_not_hide_copies_that_fail` cover both rules.

**Score:** 49/49 must-haves verified (3/3 roadmap criteria, 46/46 plan truths). One truth passes through an accepted override: the 14-02 resend, whose override names four tests that exist and pass. The other override is for an artifact pattern, not a truth: the ping dependency of 14-02.

### Required Artifacts

`verify.artifacts` at 994bc27: 29 of 30 pass. By plan: 14-01 4/4, 14-02 2/3, 14-03 4/4, 14-04 3/3, 14-05 5/5, 14-06 4/4, 14-07 4/4, 14-08 3/3.

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache-core/src/fetch.rs` | copy loop with failover, per-peer deadlines, counts | VERIFIED | unchanged since a9a449f; called by the engine get path |
| `crates/slicecache-core/src/health.rs` | `PeerHealth` breaker and deadlines | VERIFIED | unchanged; used by `fetch.rs` |
| `crates/slicecache-core/src/engine.rs` | `serve_copy`, background copy commit, `Copies` slots | VERIFIED | unchanged |
| `crates/slicecache-store-slicefs/src/lib.rs` | `local_len`, `push_known`, collection safety | VERIFIED | contract tests pass on the real store |
| `crates/slicecache-net-libp2p/src/{node,lifetimes,wire}.rs` | ping, dormant members, idle close, LRU, hard limit; now also the hello rule, the bye, the resend of a broken stream | VERIFIED | `--test node` 26 passed, 1 ignored (mDNS, needs multicast); `--lib` 15 passed |
| `crates/slicecache-net-libp2p/Cargo.toml` | "libp2p feature ping" (pattern `"ping"`) | PASSED (override 1) | `libp2p-ping = "0.48"` is a direct dependency. The tool still says "Missing pattern"; the override accepts it |
| `third_party/sccache` (fork) | `--show-stats` peer lines | VERIFIED | pointer 5c9481ef, unchanged since a9a449f |

### Key Link Verification

`verify.key-links` at 994bc27: 18 of 18 verified across the 8 plans. Manual checks, with line numbers at 994bc27:

| From | To | Via | Status |
|------|----|-----|--------|
| `sccache_main.rs::storage` | `daemon::engine` and `SccacheStorage::new` | one `PeerCounters` (line 347) | WIRED |
| `daemon.rs::serve` | `Parts.peer_counters` | `PeerCounters::default()` at line 310 | WIRED |
| `fetch.rs` | `PeerCounters` | `add_timeout`, `add_fault`, `add_skipped`, `add_switch` | WIRED |
| `fetch.rs::get_from_peers` | `Engine::serve_copy` | the copied `Blob`, with no new index lookup | WIRED |
| `daemon.rs::serve` (SIGTERM, SIGINT) | `Node::stop` | `stop_network` (line 195), awaited at line 356 before the engine stop, at most `NETWORK_STOP_WAIT` = 500 ms | WIRED (new) |
| `SccacheStorage` drop | `Node::stop` | `at_end` hook (`slicecache-sccache/src/lib.rs` 342 and 398) set in `sccache_main.rs::storage`; it starts `end_within(END_OF_SERVER, ..)` and then `stop_network_now` (line 386 and 490) | WIRED (new; moved from `LateCache` in 3cadc53) |
| `Task::on_request` Hello | `Task::close_older` | a hello closes the older connections of that peer | WIRED (new) |
| `Task::on_request` Bye | `Task::forget` | the peer is no longer a member, so `askable` does not list it | WIRED (new) |
| `rr::Event::OutboundFailure` | `Task::again` | `sent_again(&error)`; parked until the close event or `RESEND_WAIT` | WIRED (new) |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| `slicecache stats` peer lines | `Stats.peer_*` | `Engine::stats` reads `parts.peer_counters`, which `fetch.rs` increments | yes | FLOWING |
| `sccache --show-stats` peer lines | `PeerStats` | `SccacheStorage::peer_stats` reads the same handle | yes | FLOWING |
| Peer hit body | `Hit.body` | `serve_copy` opens the root of the copied blob | yes | FLOWING |

### Behavioral Spot-Checks (targeted, at 994bc27)

All with `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo test --locked`.

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Connections, hello rule, bye, resend | `-p slicecache-net-libp2p --test node` | 26 passed, 1 ignored (mDNS) | PASS |
| Ping, lifetimes, resend choice, bye wire format | `-p slicecache-net-libp2p --lib` | 15 passed | PASS |
| Peer path, core | `-p slicecache-core --test engine -- peer copy fetch wrong_ collection_during each_kind counters_of_the_parts lazy_put_is_offered get_that_ends failed_background` | 40 passed | PASS |
| Breaker unit tests | `-p slicecache-core --lib health::` | 17 passed | PASS |
| SliceFS links and collection | `-p slicecache-store-slicefs -- linked collected lost_link known_chunk damaged_chunk follows_the_contract goes_on_after_a_wrong` | 8 passed (1 + 4 + 3) | PASS |
| Direct namespace, bounded stop, open budget | `-p slicecache --lib -- a_direct_miss_sends_no_find_to_a_peer late_cache sccache_main` | 14 passed | PASS |
| Two real daemons (libp2p on loopback) | `-p slicecache --test peers` | 8 passed (40 s), including the new `a_daemon_that_stops_costs_its_peer_no_find_timeout` | PASS |
| sccache server stop and idle end tell the peer | `-p slicecache --test sccache -- is_no_peer_of_the_other_server` | 2 passed | PASS |
| Stats lines | `-p slicecache --test stats`; `-p slicecache-sccache peer_stats` | 4; 1 passed | PASS |

The four tests of override 2 are in the first two rows by name: `a_find_whose_quic_connection_the_other_end_closes_gets_its_answer`, `a_find_whose_tcp_connection_the_other_end_closes_gets_its_answer`, `a_request_with_no_room_on_an_open_connection_is_sent_again_after_a_short_wait` and `node::tests::a_close_or_a_broken_stream_sends_again_and_a_refused_message_does_not`. All pass.

### Probe Execution

Step 7c: SKIPPED. The phase declares no `scripts/*/tests/probe-*.sh` probe.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| PEER-01 | 14-06 | Peer hit served before the local commit and sync end | SATISFIED | Truth 1 |
| PEER-02 | 14-05 | A fetched chunk that is here already is not written again; one hash check | SATISFIED (residual: slicefs#894) | Truth 2 |
| PEER-03 | 14-01, 02, 03, 04, 07, 08 | Deadline and circuit breaker per peer (closes RES-02) | SATISFIED | Truth 3 |

No orphaned requirements. REQUIREMENTS.md maps only PEER-01 to PEER-03 to Phase 14. DUR-02 now carries the note on the 2 s end of the sccache server.

### Two-machine checkpoint (14-08 Task 3, manual)

Run again at 3cadc53 on `slicecache-a` and `slicecache-b` (14-08-SUMMARY, section "A clean stop tells the peers, and a broken stream is sent again"). Both release builds gave the same bytes. Results:
- Step 2: b 13 of 14 hits in 1.27 s.
- A clean `sccache --stop-server` on a with no restart: b had `connected 0` before its build and built locally, with 0 new timeouts and 0 new skips. Both logs show the bye.
- Step 5b (stop, restart, build on a, then at once on b), two times: 13 of 14 hits in 1.12 s and 1.06 s, with 0 timeouts and 0 skips.

`git diff --stat 3cadc53..HEAD -- ':!.planning'` is empty: the commits after 3cadc53 (6e37851, 994bc27) change only planning files, so this run covers the code at 994bc27. Steps 3, 4 and 5a (paused peer, breaker, `kill -9`) were not part of this run; they last ran at a9a449f, before `node.rs` changed (see truth 3 for what covers them at head).

### Docs against the new code

No file under `docs/` changed after a9a449f. I checked that no sentence became false:

| Doc text | New code | Consistent |
|----------|----------|------------|
| setup.md line 36 and durability.md line 56: the server syncs for at most 2 s at its end, and the whole stop takes at most 5 s | `at_end` starts `end_within(END_OF_SERVER, ..)` first and then the network stop (at most 500 ms) inside that limit | yes. The 500 ms can come out of the 2 s of the sync; a put that is not synced is a miss, as the docs say |
| setup.md line 58: connections stay open while used, idle close at 15 min, ping every 15 s | unchanged rules; the hello rule and the bye only add closes | yes (the new closes are not described: Info below) |
| cpp.md 165-176: a closed connection or an error of the peer is a fault | a find in flight when the peer stops fails with `Unavailable`, which `charge` counts as a fault (`fetch.rs` 414-415, `PeerFault::Answer` → `add_fault`); a peer that said bye is forgotten and not asked: `a_daemon_that_stops_costs_its_peer_no_find_timeout` and `a_peer_that_stops_costs_no_find_timeout` show no timeout | yes |

### Anti-Patterns Found

Debt-marker scan (`git diff --name-only -z develop...HEAD -- ':!.planning' ':!third_party/sccache' | xargs -0 grep -nE '\b(TBD|FIXME|XXX|TODO|HACK)\b|todo!\(|unimplemented!'`, 49 files): no matches.

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `docs/setup.md` | 58 | The "Connections to peers" item does not say that a clean stop tells the peers (bye), or that a peer that restarts has its older connections closed at its hello | Info | New behavior with no user text; nothing in the docs is false |
| `.planning/phases/14-peer-fetch-path/14-08-SUMMARY.md` | deviation 6 and the first checkpoint table | "at most 30 minutes" | Info | Out of date text (the code waits 4.5 s); the last report noted it too |
| `.planning/phases/14-peer-fetch-path/14-REVIEW.md` | IN-03 to IN-08 | open info notes | Info | IN-02 is now marked fixed; the others stay info |

### Advisory (New Scope, Unevidenced)

None.

### Known follow-ups (not phase gaps)

| Issue | What | Why it is not a phase gap |
|-------|------|---------------------------|
| #164 (open) | SIGTERM to the sccache server is not a clean stop: no bye to the peers, and the pending puts are not synced | The phase criteria do not ask for a bye. With no bye, a peer pays what it paid before the fix: each find waits at most its find deadline (1 s), and the breaker then skips the peer (criterion 3 holds). A restart is still found at its hello. `--stop-server` and the idle end send the bye. |
| #165 (open) | More than 256 requests in flight on one QUIC connection: some wait about 5 s for stream credit | A delay of the transport, not a failure. Each find and fetch is inside its deadline of the engine (`fetch.rs:168-169`, `385-391`), so such a request becomes a timeout at 1 s or 10 s, and the build step pays at most the deadline. `MAX_STREAMS` = 256 is from before a9a449f. |
| slicefs#894 (open) | SliceFS `put` computes the id a second time | The residual of criterion 2 that the owner accepted. |

Also open and named in 14-08-SUMMARY: a sccache end after its 10 s wait for its clients runs the hook only in the drop of the runtime, so the peers are probably not told (a warning says so); a `kill -9` sends no bye, and the hello rule and the QUIC idle time apply. Both cost at most the find deadline per find, then the breaker.

### Human Verification Required

None. The two items of the last report are closed: the ping dependency by override 1, and the resend by the tests of override 2. No PLAN of this phase has a `<human-check>` block.

Outside this phase but on the branch: the #159 eviction fixes. The owner's check on a real large store is still open (`.planning/debug/evict-over-limit.md`). It is not a Phase 14 criterion.

### Gaps Summary

No gaps. The phase goal is met:
- Peer hits are served from the copied root before the commit and sync, in both modes.
- Local chunks are read once and linked. Fetched chunks are hash-checked once before they become part of a blob, and bad chunks are counted.
- Per-peer deadlines that wrap the whole transport call, a 3-fault breaker with a doubling skip, and failover bound what a slow or frozen peer can cost. Virtual-clock tests show each bound.
- The new code (hello rule, bye, resend of a broken stream) removes timeouts after a restart or a clean stop, and adds no wait outside the deadlines. Two machines confirmed it at 3cadc53.

Accepted residual: SliceFS `put` computes the id a second time (slicefs#894). Known follow-ups: #164 and #165.

---

_Verified: 2026-12-31T02:49:39Z_
_Verifier: Claude (gsd-verifier)_
