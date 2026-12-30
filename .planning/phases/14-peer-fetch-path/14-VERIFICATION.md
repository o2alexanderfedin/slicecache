---
phase: 14-peer-fetch-path
verified: 2026-12-30T17:10:12Z
status: passed
score: 3/3 must-haves verified
head: a9a449f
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
overrides_applied: 0
---

# Phase 14: Peer Fetch Path Verification Report

**Phase Goal:** A hit from a peer reaches the compiler fast, and a slow or frozen peer cannot hold up a build.
**Verified:** 2026-12-30T17:10:12Z, at head a9a449f (branch feature/phase-14-peer-fetch-path)
**Status:** passed
**Re-verification:** No. This is the first verification.

Method: I read the code of each criterion (`fetch.rs`, `engine.rs`, `health.rs`, the SliceFS adapter, `node.rs`, `lifetimes.rs`, `sccache_main.rs`, `late_cache.rs`), ran the named tests below at a9a449f, and ran `verify.artifacts` and `verify.key-links` on the 8 plans. I did not run the full suite. The launcher reports the last full run at a9a449f as 871 passed and 0 failed.

## Goal Achievement

### Observable Truths (roadmap success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A peer hit is given to the compiler before the local commit and sync end (PEER-01) | VERIFIED | Lazy mode: `commit_blob(.., Origin::Copy)` returns after `submit_lazy`. Immediate mode: the copy gets a `CopySlot` and a spawned task awaits `GroupCommit::submit` (`engine.rs` 560-594). `get_from_peers` serves the copied `Blob` through `serve_copy`, which reads one window and checks the epoch before and after the open (`engine.rs` 396-427). No `open_checked` full read happens. Tests run: `a_lazy_peer_copy_is_a_hit_before_its_sync`, `an_immediate_peer_copy_is_a_hit_before_its_sync` (it holds the sync, gets the bytes, and checks that the index has 0 entries), `a_copy_is_served_without_a_full_read`, `a_copy_of_an_old_epoch_is_not_served`, `a_failed_background_commit_is_counted`, `a_copy_whose_commit_runs_is_a_local_hit`, `a_copy_whose_commit_runs_is_not_read_after_a_reopen`, `a_put_during_the_commit_of_a_copy_is_found_after_its_ack`. All pass. |
| 2 | A fetched chunk that the store already has is not written again. Each fetched chunk is checked by its hash one time. A bad chunk is still rejected and counted (PEER-02) | VERIFIED (with an accepted residual) | `copy` calls `local_len` once for each new id. A chunk that is here is linked with `push_known` (no hash, no put). Only missing or damaged chunks are fetched (`fetch.rs` 276-374). In the SliceFS adapter, `push_chunk` compares the hash to the id once before the chunk becomes part of the blob (`slicecache-store-slicefs/src/lib.rs` 455-473). A `Damaged` push adds 1 to `bad_chunks`, and the copy goes on with the next peer from the same cursor. Tests run: `a_copy_reads_each_local_chunk_once_and_hashes_each_fetched_chunk_once` (reads, hashes, links) = (local, fetched, local); `only_chunks_that_are_not_here_are_fetched_and_each_one_time`; `a_damaged_local_chunk_is_fetched_in_the_same_get`; `a_wrong_chunk_in_the_first_or_last_batch_is_counted_and_fetched_again`; `wrong_answers_are_not_stored_and_the_next_peer_is_tried`; `a_collection_during_a_copy_is_a_miss_and_no_fault_of_the_peer`. SliceFS tests: `a_known_chunk_is_linked_not_put`, `a_linked_chunk_survives_a_collection_or_the_copy_fails`, `a_collected_chunk_is_fetched_not_linked`, `a_lost_link_does_not_reopen_the_store`, `a_damaged_chunk_is_not_found_by_local_len`, `the_slicefs_store_follows_the_contract`, `a_writer_goes_on_after_a_wrong_chunk_and_a_dropped_one_leaves_its_chunks`. All pass. **Residual:** the one-hash count is measured on MemStore. On SliceFS, `store.put(bytes)` computes the id again inside SliceFS. That is one more hash, but no second check. While a collection runs, `push_known` also reads the chunk and puts it again. The owner accepted both before planning (14-CONTEXT, "Hash once" and "Chunks already here"). The follow-up is slicefs#894, which is open. |
| 3 | A slow or frozen peer adds at most its deadline to any build step. After repeated faults, a circuit breaker skips that peer for a time, and a test on the virtual clock shows it (PEER-03, closes RES-02) | VERIFIED | Each find runs under `find_deadline` (at most `FIND_WAIT` = 1 s). Each fetch runs under `fetch_deadline` (at most `FETCH_CEILING` = 10 s). `COPY_WAIT` = 30 s caps the whole peer stage. `PeerHealth` skips a peer after 3 faults in a row (separate counts for finds and copies). The skip doubles from 30 s up to `REST_CAP` = 10 min. One probe runs after a skip. `Missing` is never a fault (`health.rs`, `fetch.rs`). Failover: the finds are polled during a copy, every offer is kept, and a copy goes on from its cursor with the same writer. Virtual-clock tests run: `peer_health_a_frozen_find_costs_its_deadline_only` (the clock is exactly `FIND_WAIT`, and a good peer gives the hit at t=0), `peer_health_three_faults_skip_the_peer` (the 4th get takes 0 time and sends no find; skipped=1), `peer_health_after_the_skip_one_get_tests_the_peer`, `peer_health_a_success_resets_the_count`, `peer_health_nothing_answers_do_not_hide_copies_that_fail`, `peer_health_a_timeout_makes_the_next_deadline_longer`, `peer_health_a_slow_fetch_is_no_fault`, `peer_health_a_stop_in_a_copy_goes_on_with_the_next_offer`, `peer_health_a_stop_on_the_first_batch_costs_the_ceiling`, `peer_health_a_slow_copy_ends_at_copy_wait`, `a_fetch_with_no_answer_ends_at_its_deadline`, `each_kind_of_peer_fault_is_counted`, `a_get_that_ends_in_local_work_is_no_fault_of_the_peer`, and 17 `health::` unit tests. All pass. "At most its deadline" means one find deadline when the peer freezes in a find, and one fetch deadline before failover when it freezes in a copy. A peer that sends every batch just inside its deadline is capped by `COPY_WAIT` (B4). That is the bound in 14-CONTEXT and docs/setup.md. |

**Score:** 3/3 truths verified (0 present but with behavior not verified)

The plan-level truths of 14-01 to 14-08 support these three criteria. I checked them through the same tests and the artifact and link checks below. The plan truths that the code changed after review:
- 14-02 key link "`Transport::connected` still names dormant members": WR-05 (7c0ea20) split this. `connected` now gives only open connections (the stats count), and the new `askable` gives every member. `AskAllPeers` asks `askable` (`peers.rs:11`), so the intent of the link (dormant members are asked and dialed) holds. Test: `a_member_with_no_connection_is_not_connected` passes.
- 14-04 truth "a member that this machine cannot dial again is not closed by the idle or the LRU rule": in practice every member has a dial-back address (REVIEW IN-01, fixed as a comment in 9ed7fb0). The owner accepted that either side may close an idle connection (14-CONTEXT).

### Required Artifacts

`verify.artifacts`: 31 of 32 pass. 14-01 4/4, 14-02 2/3, 14-03 4/4, 14-04 3/3, 14-05 5/5, 14-06 4/4, 14-07 4/4, 14-08 3/3.

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache-core/src/fetch.rs` | copy loop with failover, per-peer deadlines, counts | VERIFIED | Substantive (591 lines); `get_from_peers` is called from the engine get path |
| `crates/slicecache-core/src/health.rs` | `PeerHealth` breaker and deadlines | VERIFIED | Substantive (576 lines); `Engine.health` is used by `fetch.rs` |
| `crates/slicecache-core/src/engine.rs` | `serve_copy`, background copy commit, `Copies` slots | VERIFIED | Wired from `get_from_peers` and `find` |
| `crates/slicecache-store-slicefs/src/lib.rs` | `local_len`, `push_known`, collection safety | VERIFIED | Contract tests pass on the real store |
| `crates/slicecache-net-libp2p/src/{node,lifetimes}.rs` | ping, dormant members, idle close, LRU, hard limit | VERIFIED | Node tests pass |
| `crates/slicecache-net-libp2p/Cargo.toml` | "libp2p feature ping" (pattern `"ping"`) | VERIFIED (the tool reported a missing pattern) | The tool flags a missing pattern. The plan's `"ping"` feature was replaced by a direct dependency `libp2p-ping = "0.48"` (owner decision "direct", 14-02 SUMMARY). Ping is in the code and tested (`a_ping_timeout_or_error_closes_and_an_unknown_ping_does_not` is in the 7 passing `--lib ping lifetimes` tests). This is a different way to do the same thing, not a stub. REVIEW IN-08 is the open note about keeping the version in step with libp2p. |
| `third_party/sccache` (fork) | `--show-stats` peer lines | VERIFIED | Submodule at 5c9481ef, which is on `origin/slicecache-linked` |

### Key Link Verification

`verify.key-links`: 18 of 18 verified on all 8 plans. Manual checks:

| From | To | Via | Status |
|------|----|-----|--------|
| `sccache_main.rs::storage` | `daemon::engine` and `SccacheStorage::new` | one `PeerCounters::default()` (line 346); a clone goes to the opens closure, and the original goes to the storage | WIRED (one handle, so `--show-stats` and `slicecache stats` read the same counts) |
| `daemon.rs` serve path | `Parts.peer_counters` | `PeerCounters::default()` at line 294 | WIRED |
| `fetch.rs` | `PeerCounters` | `add_timeout`, `add_fault`, `add_skipped`, `add_switch` | WIRED |
| `fetch.rs::get_from_peers` | `Engine::serve_copy` | the copied `Blob`, with no new index lookup | WIRED |
| `engine.rs::find` | `Copies` slot | read before the index, and used only when the index has no entry | WIRED (1143a8c) |
| `LocalDirect::candidates` | `AskAllPeers` | the `sccache-direct` namespace gives no candidates | WIRED (`a_direct_miss_sends_no_find_to_a_peer`, `direct_entries_stay_local`) |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| `slicecache stats` peer lines | `Stats.peer_*` | `Engine::stats` reads `parts.peer_counters`, which `fetch.rs` increments | yes | FLOWING (`--test stats` 4/4, `peer_stats_read_the_shared_counters`) |
| `sccache --show-stats` peer lines | `PeerStats` | `SccacheStorage::peer_stats` reads the same handle | yes | FLOWING |
| Peer hit body | `Hit.body` | `serve_copy` opens the root of the copied blob | yes | FLOWING |

### Behavioral Spot-Checks (targeted, at a9a449f)

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Peer path, core | `cargo test -p slicecache-core --test engine -- peer copy fetch wrong_ collection_during each_kind ...` | 42 passed, 0 failed | PASS |
| Background commit fault counted | `... --test engine a_failed_background_commit_is_counted` | 1 passed | PASS |
| Breaker unit | `cargo test -p slicecache-core --lib health::` | 17 passed | PASS |
| SliceFS links and collection | `cargo test -p slicecache-store-slicefs -- linked collected lost_link known_chunk damaged_chunk follows_the_contract goes_on_after_a_wrong` | 8 passed | PASS |
| Connections | `cargo test -p slicecache-net-libp2p --test node -- one_connection idle_member member_with_no_connection`; `--lib -- ping lifetimes` | 3 passed; 7 passed | PASS |
| Direct namespace stays local | `cargo test -p slicecache --lib a_direct_miss_sends_no_find_to_a_peer` | 1 passed | PASS |
| Two real daemons (libp2p on loopback) | `cargo test -p slicecache --test peers` | 7 passed (36 s) | PASS |
| Stats lines | `cargo test -p slicecache --test stats`; `-p slicecache-sccache peer_stats` | 4 passed; 1 passed | PASS |
| #159 eviction (outside the phase) | `... --test engine over_a_lower_limit`; `-p slicecache-store-slicefs --lib with_no_room` | 4 passed; 1 passed | PASS |

### Probe Execution

Step 7c: SKIPPED. The phase declares no `scripts/*/tests/probe-*.sh` probe.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| PEER-01 | 14-06 | Peer hit served before the local commit and sync end | SATISFIED | Truth 1 |
| PEER-02 | 14-05 | Fetched chunk already here is not written again; one hash check | SATISFIED (residual: slicefs#894) | Truth 2 |
| PEER-03 | 14-01, 02, 03, 04, 07, 08 | Deadline and circuit breaker per peer (closes RES-02) | SATISFIED | Truth 3 |

No orphaned requirements. REQUIREMENTS.md maps only PEER-01 to PEER-03 to Phase 14. PEER-04 is in Phase 17.

### Two-machine checkpoint (14-08 Task 3, manual)

The owner approved it. Steps 1-5 passed after fixes 3075aab and 935bd8d (`.planning/debug/phase14-restart-stale-and-lock.md`, evidence at line 116). Results: step 2 gave b 13/14 hits while 14 puts on a waited for their sync; step 3 took 3.96 s with 5 timeouts; step 4 took 3.65 s with skips going from 9 to 23; step 5 gave 13/14 hits after a restarted, and the reverse direction also gave 13/14. **These results are from head 935bd8d.** Later changes to the peer path (WR-02 to WR-05, 1143a8c, 00c956d) and the bounded stop (e11d700, fe4ae8c, 28aadaa) rest on the named tests above and on `--test peers` (real libp2p daemons), which all pass at a9a449f. The bounded stop and `GET_BUDGET` were measured on `slicecache-a` alone (stop-measure and quiet-measure runs in the same debug note). The two-machine steps were not run again at a9a449f.

### Post-execution fixes and doc consistency

| Change | Code | Docs | Consistent |
|--------|------|------|------------|
| WR-01: wait also when the stop run fails | `sccache_main.rs` waits whenever it found the PID | n/a | yes (`a_failed_stop_run_still_waits_for_the_end_of_the_server`) |
| WR-02: a "nothing" answer does not reset copy faults | `health.rs` `nothing`, `copy_skip` | setup.md: "After 3 faults in a row ..." | yes |
| WR-03: a timeout makes the deadline longer | `health.rs` `waited` | setup.md: "A slow answer that comes in time is no fault" | yes |
| WR-04: a local cancel is no peer fault | `FetchInFlight` in `fetch.rs` | cpp.md fault table | yes |
| WR-05: "connected" counts open connections only | `connected` and `askable` | setup.md lines 83 and 220 | yes |
| Bounded stop | `END_OF_SERVER` = 2 s, `END_LIMIT` = 4.5 s | setup.md line 36, durability.md line 56: "at most 2 seconds", "4.5 seconds ... at most 5 seconds" | yes |
| Store open budget | `GET_BUDGET` = 3 s, `BUSY_RETRIES` = 0.25 s, `LATER_RETRIES` = 10 s | cpp.md line 320, durability.md line 101, setup.md line 35 | yes |
| In-flight copy (1143a8c) | `Copies` slot read by `find` | durability.md line 118: "read by local gets only"; `offer` does not offer it | yes |
| Deadlines and breaker | 1 s, 10 s, 30 s, 0.25 s, 1 s floors, ×4, 3 faults, 30 s doubling to 10 min | setup.md line 57, cpp.md line 320 | yes |
| Connections | `IDLE_CLOSE` = 15 min, ping 15 s / 10 s, 64 / 256 | setup.md line 58 | yes |
| #159 eviction | `is_well_over` = 5% over, `CHECK_EVERY` = 60 s | setup.md: "more than 5% over ... within about one minute" | yes |

### Anti-Patterns Found

No `TBD`, `FIXME`, `XXX`, `TODO`, `HACK`, `todo!` or `unimplemented!` in the 48 changed files outside `.planning`.

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `.planning/phases/14-peer-fetch-path/14-08-SUMMARY.md` | deviation 6, checkpoint table | says the stop waits "at most 30 minutes" | Info | The text is out of date. The code is 4.5 s (e11d700, fe4ae8c). The debug note and the docs give the current value. |
| `.planning/phases/14-peer-fetch-path/14-REVIEW.md` | IN-02, IN-03 | built on the 30-minute `END_LIMIT` | Info | Their effect is now at most 5 s. IN-02 to IN-08 stay open as info. |
| `.planning/REQUIREMENTS.md` DUR-02 and Phase 12 SC3 | — | "a graceful ... stop syncs every acknowledged put first" | Info | This still holds for the slicecache daemon. For the sccache server, the owner decision of 2026-12-30 ("the total stop must take at most 5 s; a lost pending put is only a miss") bounds the end sync to 2 s, so `--stop-server` can lose lazy puts as misses. docs/durability.md says this. I suggest a note on DUR-02 that names the decision. |
| `.planning/debug/phase14-restart-stale-and-lock.md` | frontmatter | `status: verifying` | Info | The owner approved the checkpoint (14-08 SUMMARY). The note can be closed. |

### Human Verification Required

None. The two-machine checkpoint was manual and is already approved (see above). None of the 8 plans has a `<human-check>` block or `prohibitions`.

Recommended, not required: run 14-08 steps 2-5 again on `slicecache-a` and `slicecache-b` with a build of a9a449f. The breaker and connected-count fixes (WR-02 to WR-05) and the bounded stop came after the approved run.

### Gaps Summary

No gaps. Each roadmap criterion is in the code, wired, and shown by passing behavior tests on the virtual clock and on real daemons:
- Peer hits are served from the copied root before the commit and sync, in both modes.
- Local chunks are read once and linked. Fetched chunks are hash-checked once before they become part of a blob, and bad chunks are counted.
- Per-peer deadlines, a 3-fault breaker with a doubling skip, and failover bound what a slow or frozen peer can cost.

One residual is accepted, not a gap: SliceFS `put` computes the id a second time (slicefs#894). The info items above are stale planning text and a requirement note, and none of them affects the goal.

Outside this phase but on the branch: the #159 eviction fixes (763e1b3, af67fc5, 42a07b4). Their tests pass and docs/setup.md matches the code. The owner's check on a real large store is still open (`.planning/debug/evict-over-limit.md`, `status: awaiting_human_verify`), and issues #159, #160 and #161 are open.

---

_Verified: 2026-12-30T17:10:12Z_
_Verifier: Claude (gsd-verifier)_
