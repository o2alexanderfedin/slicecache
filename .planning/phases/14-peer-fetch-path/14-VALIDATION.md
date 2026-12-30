---
phase: "14"
slug: "peer-fetch-path"
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-29"
---

# Phase 14 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Source: `14-RESEARCH.md` "Validation Architecture".

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust built-in tests (`#[test]`, `#[tokio::test]`), virtual clock |
| **Config file** | none |
| **Quick run command** | `export PATH=$HOME/.cargo/bin:$PATH; RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/target nice -n 15 cargo test -p <crate of the task>` |
| **Full suite command** | same prefix, `cargo test --workspace --locked -j 4`; fork: `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo test --manifest-path third_party/sccache/Cargo.toml --no-default-features --lib` (never the fork's `tests/` folder) |
| **Estimated runtime** | ~600 seconds (workspace, under load) |

---

## Sampling Rate

- **After every task commit:** the crate of the task (`-p slicecache-core`, `-p slicecache-store-slicefs`, `-p slicecache-net-libp2p`, `-p slicecache`)
- **After every plan wave:** full workspace suite under `nice -n 15`
- **Before `/gsd-verify-work`:** full suite green, clippy clean (`cargo clippy --workspace --all-targets --locked --no-deps -- -D warnings`), Linux run in Docker or on `slicecache-a`
- **Max feedback latency:** 600 seconds

---

## Per-Requirement Verification Map

| Req ID | Plan / Task | Behavior | Test Type | Automated Command | File Exists? |
|--------|-------------|----------|-----------|-------------------|-------------|
| PEER-03 | 14-01 T1 (tracer) | a frozen fetch ends at `FETCH_CEILING` and counts a peer timeout | integration (mem, virtual clock) | `cargo test -p slicecache-core --test engine a_fetch_with_no_answer_ends_at_its_deadline` | ❌ |
| PEER-03 | 14-01 T1 | stats lines present in `slicecache stats` text and JSON | integration | `cargo test -p slicecache --test stats` | ✅ extend |
| PEER-03 | 14-01 T2 | each kind of peer fault is counted (timeout, fault, skipped, switch; `Missing` never) | integration (mem) | `... --test engine each_kind_of_peer_fault_is_counted` | ❌ |
| PEER-01 | 14-06 T2 | lazy copy is a hit before its sync | integration (mem) | `cargo test -p slicecache-core --test engine a_lazy_peer_copy_is_a_hit_before_its_sync` | ✅ |
| PEER-01 | 14-06 T2 | immediate copy is a hit before its sync; index entry after release; a failed background commit is counted | integration (mem) | `... --test engine an_immediate_peer_copy_is_a_hit_before_its_sync`, `... a_failed_background_commit_is_counted` | ❌ |
| PEER-01 | 14-06 T1 | copy served with one window (MemStore `read_bytes` ≤ WINDOW before first body poll) | integration (mem) | `... --test engine a_copy_is_served_without_a_full_read` | ❌ |
| PEER-01 | 14-06 T1 | epoch change between copy and serve → miss, never broken body | integration (mem) | `... --test engine a_copy_of_an_old_epoch_is_not_served` | ❌ |
| PEER-02 | 14-05 T1 | contract: `local_len` / `push_known` on MemStore and SliceStore | integration | `cargo test -p slicecache-core --test contract`, `cargo test -p slicecache-store-slicefs --test store the_slicefs_store_follows_the_contract` | ✅ extend |
| PEER-02 | 14-05 T3 | per copy: local chunks 1 read 0 hash 0 put; fetched 1 hash | integration (mem counters) | `... --test engine a_copy_reads_each_local_chunk_once_and_hashes_each_fetched_chunk_once` | ❌ |
| PEER-02 | 14-05 T3, 14-08 T1 | bad chunk still rejected and counted on the new path (damaged local; first and last batch) | integration (mem) | `... --test engine a_damaged_local_chunk_is_fetched_in_the_same_get`, `... a_wrong_chunk_in_the_first_or_last_batch_is_counted_and_fetched_again`, `... wrong_answers_are_not_stored_and_the_next_peer_is_tried` | ❌ / ✅ |
| PEER-02 | 14-05 T2 | SliceFS: link by id kept by a running collection, or the copy fails | unit (adapter, tempdir) | `cargo test -p slicecache-store-slicefs a_linked_chunk_survives_a_collection_or_the_copy_fails` | ❌ |
| PEER-02 | 14-05 T2 | SliceFS: a chunk that a collection removed is not linked; `local_len` gives `None` | unit (adapter) | `cargo test -p slicecache-store-slicefs a_collected_chunk_is_fetched_not_linked` | ❌ |
| PEER-02 | 14-05 T2 | SliceFS: a failed link (`Missing` at a node put) does not make the handle stale (no reopen, lazy puts kept) | unit (adapter) | `cargo test -p slicecache-store-slicefs a_lost_link_does_not_reopen_the_store` | ❌ |
| PEER-02 | 14-05 T2 | SliceFS: put counts do not grow for linked chunks; a damaged chunk is not found | unit (adapter) | `cargo test -p slicecache-store-slicefs a_known_chunk_is_linked_not_put`, `... a_damaged_chunk_is_not_found_by_local_len` | ❌ |
| PEER-03 | 14-07 T2 | B1, B3, B5, B6, B7 bound sentences (B8: existing test) | integration (virtual clock) | `... --test engine peer_health` (group by name prefix) | ❌ |
| PEER-03 | 14-08 T1 | B2 (both variants) and B4 bound sentences; offers kept; new writer for another chunk list | integration (virtual clock) | `... --test engine peer_health_a_stop`, `... peer_health_a_slow_copy_ends_at_copy_wait`, `... an_offer_` | ❌ |
| PEER-03 | 14-07 T1 | PeerHealth unit: average, clamp, trip, doubling, cap, probe | unit | `cargo test -p slicecache-core --lib health::` | ❌ |
| PEER-03 | 14-03 T1 | `--show-stats` lines and zero baseline; storage reads the shared counters | unit (fork, slicecache-sccache) | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo test --manifest-path third_party/sccache/Cargo.toml --no-default-features --lib peer_stats`; `cargo test -p slicecache-sccache peer_stats_read_the_shared_counters` | ❌ |
| PEER-03 | 14-08 T2 | direct namespace: no find | unit (daemon tests) | `cargo test -p slicecache --lib a_direct_miss_sends_no_find_to_a_peer` | ❌ |
| Owner (a)(b) | 14-02 T1 | one connection, both directions; ping close rule | integration (loopback), unit | `cargo test -p slicecache-net-libp2p --test node one_connection_carries_requests_both_ways`; `cargo test -p slicecache-net-libp2p --lib a_ping_timeout_or_error_closes` | ❌ |
| Owner (c) | 14-02 T2 | dormant member dialed on demand; a failed dial removes it | integration (loopback) | `... --test node a_member_that_cannot_be_dialed_again_is_removed`, `... a_peer_that_restarts_is_connected_again_and_has_the_same_id` | ❌ / ✅ change |
| Owner idle | 14-04 T2 | idle close keeps member; next find dials once | integration (loopback + VirtualClock) | `... --test node an_idle_member_is_closed_and_dialed_again_on_use` | ❌ |
| Owner LRU | 14-04 T1 | LRU picks oldest idle, never in-flight | unit | `cargo test -p slicecache-net-libp2p --lib lifetimes::` | ❌ |


*Task IDs are filled in by the planner; status per row: ⬜ pending · ✅ green · ❌ red.*

---

## Wave 0 Requirements

- [ ] `mem.rs`: `MemTransport::finds_of`, `fetched_of`; `MemStore` counters `chunk_reads`, `hashes`, `links`; `MemStore` `local_len`/`push_known`
- [ ] `tests/engine.rs`: `ScriptedPeer` (answer / freeze / delay on the clock / fail / freeze from call N)
- [ ] `tests/node.rs`: test-only `connections()` hook on `Node` and a `VirtualClock` machine helper
- [ ] `Engine::settled()` test hook and its calls in the immediate-mode peer tests (research Q3 5a)

(The owner checkpoint of research Open Questions 1 and 6 is answered in `14-CONTEXT.md`: read path; either side may idle-close.)

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Two real machines exchange a hit over QUIC/TCP with ping and idle close (14-08 Task 2 `<human-check>`) | PEER-03 / owner additions | needs two hosts | on `slicecache-a` and `slicecache-b`: share a group key, put on A, get on B, stop A's network, see B's get end within the deadline as a miss and the breaker after 3 faults in `slicecache stats` |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 600s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
