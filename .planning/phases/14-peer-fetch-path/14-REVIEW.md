---
phase: 14-peer-fetch-path
reviewed: 2026-12-30T08:17:51Z
depth: standard
files_reviewed: 30
files_reviewed_list:
  - crates/slicecache-api/src/lib.rs
  - crates/slicecache-core/src/contract.rs
  - crates/slicecache-core/src/engine.rs
  - crates/slicecache-core/src/fetch.rs
  - crates/slicecache-core/src/health.rs
  - crates/slicecache-core/src/lib.rs
  - crates/slicecache-core/src/mem.rs
  - crates/slicecache-core/tests/engine.rs
  - crates/slicecache-core/tests/timings.rs
  - crates/slicecache-net-libp2p/Cargo.toml
  - crates/slicecache-net-libp2p/src/lib.rs
  - crates/slicecache-net-libp2p/src/lifetimes.rs
  - crates/slicecache-net-libp2p/src/node.rs
  - crates/slicecache-net-libp2p/tests/node.rs
  - crates/slicecache-sccache/src/lib.rs
  - crates/slicecache-store-slicefs/src/folder.rs
  - crates/slicecache-store-slicefs/src/lib.rs
  - crates/slicecache-store-slicefs/tests/collect.rs
  - crates/slicecache-store-slicefs/tests/engine.rs
  - crates/slicecache-store-slicefs/tests/folder.rs
  - crates/slicecache-store-slicefs/tests/reopen.rs
  - crates/slicecache-store-slicefs/tests/store.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/cpp_faults.rs
  - crates/slicecache/tests/peers.rs
  - crates/slicecache/tests/sccache.rs
  - crates/slicecache/tests/stats.rs
  - third_party/sccache
findings:
  critical: 0
  warning: 5
  info: 8
  total: 13
  necessity: 0
status: issues_found
fixed_at: 2026-12-30
fixed:
  WR-01: 4d5cf38
  WR-02: 939878c
  WR-03: c7e8693
  WR-04: 8256000
  WR-05: 7c0ea20
  IN-01: 9ed7fb0
open: [IN-02, IN-03, IN-04, IN-05, IN-06, IN-07, IN-08]
---

# Phase 14: Code Review Report

**Reviewed:** 2026-12-30T08:17:51Z
**Depth:** standard (per file, with cross-crate checks into SliceFS v2.9.2, libp2p-swarm 0.48 / request-response 0.30, tokio 1.54 and the sccache fork)
**Files Reviewed:** 30 (`third_party/sccache` = fork commits 4ad50265, source, and 5c9481ef, tests only)

Test files:
- Read in full: the diffs of `slicecache-store-slicefs/tests/{collect,store}.rs`, the fork commit 5c9481ef, and the new tests in `slicecache-net-libp2p/tests/node.rs` (skimmed: names, asserts, clock use).
- Scanned only for reliability patterns (real-time sleeps, missing asserts): `slicecache-core/tests/engine.rs` and `timings.rs`, and the `slicecache` and other store test diffs.
**Status:** issues_found; the five warnings and IN-01 are fixed (see the frontmatter), IN-02 to IN-08 are open.

## Summary

The diff `origin/develop...HEAD` (HEAD c0f6c74) was reviewed: the peer fetch path in `fetch.rs`, the `PeerHealth` breaker, the immediate-mode background commit of copies, `local_len`/`push_known` in the SliceFS adapter, the libp2p lifetime rules (dormant members, one resend, ping, idle close, LRU eviction, hard limit), the peer counters and stats, and the late `--stop-server` wait.

These checks found no defect:
- **SliceFS collection safety of `push_known`.** `begin_collect` sets `collecting` before it swaps the handle, under the `current` write lock (`slicecache-store-slicefs/src/lib.rs:338-347`). `put_node` pins every reference and returns `Missing` for a chunk that is gone (`storage-engine/src/writer.rs:1745-1774`). A writer with the old handle gets an old epoch, and `commit_blob` (now also for `Origin::Copy`) and `serve_copy` refuse it.
- **Offer of a pending lazy put.** A reopen that dropped the blob falls back to the index. The peer checks every chunk by its hash.
- **Heal of a damaged local chunk on the real store.** `serve_copy` no longer reads the whole blob, so this was checked. A scratch test against the SliceFS adapter (outside the repo, not committed) changed one byte of a synced chunk's pack and then ran `local_len` → `None`, `push_chunk` of the good bytes, `finish`, a full read, a sync, a reopen and a full read again: every read gave the good 3000 bytes. The put stores a new good copy, so the copy is whole. `tests/store.rs` `a_damaged_chunk_is_not_found_by_local_len` stops at `local_len` and does not show this.
- **Probe release.** Every exit of `copy_from_any` after `admit` (success, `?`, cancel) ends each probe through `Asked::drop`. No stuck `probing` flag was found.
- **Resend order.** libp2p-swarm delivers `SwarmEvent::ConnectionClosed` from `pending_swarm_events` before the behaviour's `OutboundFailure::ConnectionClosed`, so `dormant` is set before the resend.
- **Parallel asks to a dormant member.** request-response ignores `DialPeerConditionFalse` (`libp2p-request-response-0.30.0/src/lib.rs:712`), so N parallel asks do not cause N failures.
- **Stats JSON.** The new `Stats` fields have `serde(default)`, and the expected JSON in `tests/stats.rs` was updated.

The defects are in these areas:
- The `--stop-server` wait depends on the exit status of a stop whose reply a new client cannot decode from a 0.6.0 server.
- The breaker can be reset by "nothing" answers, and its deadline never grows after a timeout.
- A local cancel of a get is charged to the peer.
- The "connected" stat now counts closed (dormant) members.

The necessity reference was read, and there is no necessity finding. The `dial_back.contains_key` guards in `node.rs` are true for every open member in normal operation. One narrow race can make them false:
- `stranger()` (`node.rs:548`) calls `forget`, which removes `dial_back` and the member, before the connection has closed.
- A Hello reply that is still in flight can then make the peer a member again (`on_hello`, `node.rs:738-750`) with no `dial_back` entry.

So the guards are not provably impossible.

## Warnings

### WR-01: `--stop-server` does not wait when its stop run fails, and it fails on the upgrade from 0.6.0

**Status:** fixed in 4d5cf38: the wait runs whenever the PID of the server was found, whatever the exit status of the stop run. Test: `cpp_faults.rs` `a_failed_stop_run_still_waits_for_the_end_of_the_server`.

**File:** `crates/slicecache/src/sccache_main.rs:219` (with `third_party/sccache/src/server.rs:2072-2090`, fork commit 4ad50265)
**Issue:**
- The wait runs only `if status.success()`. The second run gets `Response::ShuttingDown(ServerInfo)` and decodes it with `bincode::deserialize` (`third_party/sccache/src/client.rs:67`). bincode is not self-describing, so `#[serde(default)]` has no effect.
- Commit 4ad50265 inserts five fields (`peers_counted: bool` and four `u64`) in the middle of `ServerStats`, after `cache_timeouts`. The phase-13 `direct_*` fields are also not in v0.6.0 (fork `864067b9`, `ServerStats` at `src/server.rs:1954`).
- So the layout of the reply from a running 0.6.0 server no longer matches the new client. This break is already on `develop` (phase 13). Decoding goes out of step at the first `direct_*` field, before the new `bool`, and is expected to end in an error (`InvalidBoolEncoding`, a length that is too large, or EOF). This was not run. `request_shutdown` then fails, and the run exits with an error.
- The phase-14 defect is that the new wait depends on that exit status.
- The 0.6.0 server has already received `Shutdown`, and it goes on to sync its pending lazy puts while it holds the store lock. `stop_and_wait_for_the_end` sees the failed status, skips `wait_for_the_end` and returns.
- This is the normal upgrade path: `slicecache setup` calls `stop_server` (`setup.rs:229`) with the new binary. Bug 1 of `.planning/debug/phase14-restart-stale-and-lock.md` then comes back on the first build after the upgrade: the new server is Failed after PATIENCE, every compile misses, and the puts are refused, for the minutes of the old server's final sync.

**Fix:** When the PID was found and the stop was sent, wait whatever the exit status is. The loop already ends when the PID is gone or the lock is free:
```rust
let Ok(status) = stop else { return };
// The server can stop also when its reply cannot be decoded (another release).
wait_for_the_end(pid, &config.store);
std::process::exit(status.code().unwrap_or(1));
```
Also add a test that stops a server whose `ShuttingDown` reply has the v0.6.0 layout. If you keep the layout change, note in the release notes that `--show-stats` against a running 0.6.0 server fails until that server is restarted.

### WR-02: A "nothing" find answer resets the breaker, so a peer whose fetches always fail is never skipped

**Status:** fixed in 939878c: two fault counts. A find answer sets the count of find faults back; only a copy that ended well sets the count of copy faults back. A "nothing" answer does not end a skip that a copy fault began (the probe ends with no result). Tests: `health.rs` `a_nothing_answer_does_not_reset_the_copy_faults`, `a_nothing_answer_resets_the_find_faults_and_ends_their_skip`; `tests/engine.rs` `peer_health_nothing_answers_do_not_hide_copies_that_fail`.

**File:** `crates/slicecache-core/src/health.rs:164-171`, `crates/slicecache-core/src/fetch.rs:461-463`
**Issue:**
- `Asked::answer` calls `ok` → `PeerHealth::found` for `Ok(None)`. `found` sets `faults = 0` and `trips = 0`.
- During a build, most finds to a peer get "nothing" (it does not have that key). Take a peer whose index lookups answer fast but whose chunk fetches stall, for example a slow link where small find answers pass but 1 MiB `Fetch` answers do not, or a store whose chunk reads hang. It gets "fault (fetch Late), nothing, nothing, fault, nothing, …" and never reaches 3 faults in a row.
- Each get that copies from it waits for the fetch deadline (`FETCH_CEILING` = 10 s when it never answered a fetch, because `fetched` is only called on success) before the copy fails over or misses.
- The comment on `fetched` (`health.rs:173-175`) says this must not happen ("a peer that sends the first batch of each copy and then stops must still be skipped"), but the reset comes from the "nothing" path, which no test covers.
- A probe that answers "nothing" also ends a skip at once, even when the skip was caused by fetch faults.
- The doc of `found` says this reset is intended. This review disputes that decision because of the effect above, which the `fetched` comment rejects.

**Fix:** Keep the find-time sample for "nothing", but do not reset `faults`/`trips` there. Reset only on a completed copy (`Asked::ok` after `copy` returns `Ok`), or keep separate find and fetch fault counts and trip on either one. Add a virtual-clock test that interleaves "nothing" answers with fetch timeouts and checks that the peer is skipped.

### WR-03: A timeout never makes a deadline longer, so a peer that became slower is skipped for about 15 minutes

**Status:** fixed in c7e8693: a call with no answer in its deadline adds the deadline as a sample to a recent average (no change when there is none: the deadline is the ceiling then). Tests: `health.rs` `a_timeout_makes_the_next_deadline_longer`, `a_peer_that_became_slower_is_used_again_after_one_skip`, `a_timeout_with_no_recent_answer_changes_no_estimate`; `tests/engine.rs` `peer_health_a_timeout_makes_the_next_deadline_longer`.

**File:** `crates/slicecache-core/src/health.rs:87-97`, `crates/slicecache-core/src/fetch.rs:391`, `crates/slicecache-core/src/fetch.rs:458`
**Issue:**
- Averages are only sampled from answers that came within the deadline (`found`, `fetched`). A `Late` adds no sample.
- Take a peer whose find average was 20 ms (deadline: `FIND_FLOOR` = 250 ms) and which now answers in 300-800 ms. The debug session shows this happens: busy btrfs disk, and `MAX_SERVED` = 8 permits shared with 1 MiB fetches during its own build. Every find is `Late` → 3 faults → skip.
- The probe uses the same 250 ms deadline (the average is still "recent"), so each probe fails and the skip doubles: 30 + 60 + 120 + 240 + 480 s.
- Only when `STALE` (15 min after the last good sample) passes does the deadline go back to `FIND_WAIT`, and the peer works again. During those ~15.5 min a healthy peer gives no hits.
- The same holds for fetches: a 50 ms average gives a 1 s floor deadline, and a 1 MiB batch on a busy disk takes 1.5 s.

**Fix:** Let a timeout move the estimate up, for example `Average::add(&mut health.find, deadline * 2, now)` (capped at the ceiling) on `Late`. Give a probe the ceiling deadline (`FIND_WAIT` / `FETCH_CEILING`) so that one slow-but-alive answer ends the skip. Add a virtual-clock test: fast answers, then answers at 2x the floor, and check that the peer is used again within one skip.

### WR-04: A get cancelled for a local reason is charged to the peer of its copy, and can trip the breaker of a healthy peer

**Status:** fixed in 8256000: only a get that ends while a fetch waits for the answer of the peer charges the peer (`FetchInFlight` in `fetch.rs`). Test: `tests/engine.rs` `a_get_that_ends_in_local_work_is_no_fault_of_the_peer`.

**File:** `crates/slicecache-core/src/fetch.rs:205`, `crates/slicecache-core/src/fetch.rs:489-498`
**Issue:**
- `asked.copying` is `Some(peer)` for the whole of `copy()`. That covers the local blocking work too: `local_len` reads of up to 256 chunks, the pushes, and `writer.finish()`.
- Any drop of the get future in that time calls `Asked::drop`, which charges `PeerFault::Answer(Unavailable("a copy did not end"))`. That is `peer_faults += 1` and `health.fault`. Two cases are proven from the source:
  - `COPY_WAIT` (`fetch.rs:105`) ends while the copy does local work on a slow disk (the debug session shows minute-long stalls).
  - `SCCACHE_CACHE_READ_TIMEOUT_SECS` is set lower than a healthy copy takes. `third_party/sccache/src/compiler/compiler.rs:688-690` wraps the lookup, which calls `storage.get`, in `tokio::time::timeout`.
- Other drops of the future by a front end (for example a client that goes away) have the same effect.
- Three such cancels trip the breaker, and the peer is skipped for 30 s or more. The "other peer faults" stat then counts local events as peer faults.
- The docs of `Asked` and `Stats::peer_faults` say a dropped copy is a fault. This review disputes that because of the local causes above.

**Fix:** Charge the peer only when the get was waiting on that peer. Set a flag around the `self.fetch(...)` await in `copy`, or track it in `Copying`. Leave the copy uncharged when the cancel comes during local work or from outside `COPY_WAIT`. The probe must still be released through `probe_ended`. A cancel that happens while a fetch is in flight past the peer's fetch deadline is already a `Late` in `fetch`.

### WR-05: The "connected" stat now counts members with no connection, and a dead peer stays "connected" with no time limit

**Status:** fixed in 7c0ea20: `Transport::connected` gives only members with an open connection (the stats count); the new `Transport::askable` gives all members, which `AskAllPeers` asks. `docs/setup.md` updated (`docs/cpp.md` has no text about this count). Test: `slicecache-net-libp2p/tests/node.rs` `a_member_with_no_connection_is_not_connected`.

**File:** `crates/slicecache-net-libp2p/src/node.rs:306`, `crates/slicecache-net-libp2p/src/node.rs:642-650`, `crates/slicecache-core/src/engine.rs:646`, `crates/slicecache/src/lib.rs:193`
**Issue:**
- `ConnectionClosed` with `num_established == 0` now keeps a member in `members` as dormant (it always has `dial_back`, `node.rs:617`). `Transport::connected()` returns `members`, and `Stats.peers` is shown as "connected" under "Peers".
- A member that is killed (`kill -9`; the ping then closes the connection), or that is closed after `IDLE_CLOSE`, stays in the count until a get dials it and the dial fails. On a machine that makes no gets, that never happens.
- `slicecache stats` then reports a connected peer that does not exist, and the info log "the peer … is gone" (used as the signal in the phase-14 two-machine check) no longer appears at the close.

**Fix:** Report `lifetimes.open_count()` (or a watch of the open member peers) as `peers`, and keep `members()` for `AskAllPeers`. Alternatively, rename the line to "members (connected or dialed on the next ask)" and add a separate "open connections" line. Keep the JSON key stable, or add a new key with `serde(default)`.

## Info

### IN-01: The doc of `opened` says a peer that cannot be dialed again stays, but every inbound `send_back_addr` is remembered

**Status:** fixed in 9ed7fb0: the comment now says that every open member has an address in normal use, so idle close and eviction can close it.

**File:** `crates/slicecache-net-libp2p/src/node.rs:531`, `crates/slicecache-net-libp2p/src/node.rs:613-617`
**Issue:** `remember` runs on every accepted connection. For an inbound connection it stores `send_back_addr`, which can be an ephemeral source port or an address behind NAT. So in normal operation `dial_back.contains_key` is true for every open member (the one exception is the race in the Summary), and idle close and eviction also close peers that this machine cannot dial. The owner accepted that cost; the comment says the opposite.
**Fix:** Correct the comment ("a peer with no address to dial stays"), or remember inbound addresses only when they were seen as listen addresses (targets).

### IN-02: `slicecache setup` can now block for up to 30 minutes with no output

**Status:** fixed later: the stop waits at most 4.5 s, and setup shows its output (commits fe4ae8c, e11d700).

**File:** `crates/slicecache/src/setup.rs:624-631`
**Issue:** `stop_server` runs `--stop-server` with null stdio and no timeout. The new wait (`END_LIMIT` = 30 min) and its "waiting for its end" message go to `/dev/null`, so setup looks frozen on a loaded disk.
**Fix:** Inherit stderr in `stop_server`, or print a line before the call.

### IN-03: `wait_for_the_end` can run to `END_LIMIT` on a zombie or a reused PID

**File:** `crates/slicecache/src/sccache_main.rs:244`
**Issue:** `kill(pid, 0)` succeeds for a zombie. In a container with no reaping PID 1, the server stays a zombie after its end. The free moment of the lock can fall between two 20 ms polls, when a server that a running build started takes the store. Then both conditions stay true, and the stop waits 30 min. A reused PID has the same shape.
**Fix:** Treat a zombie as ended. On Linux, read the state in `/proc/<pid>/stat` (`Z`); on macOS, use `proc_pidinfo` or `sysctl(KERN_PROC_PID)` and check `p_stat == SZOMB`.

### IN-04: `StoreFolder::in_use` takes the store lock for a moment, so a starting server can fail one open

**File:** `crates/slicecache-store-slicefs/src/folder.rs:91-107`
**Issue:** While the old server holds the lock, `try_lock` gets `WouldBlock` and takes nothing. `in_use` takes the lock only on the iteration that ends the wait, for a few microseconds. A server that a running build starts and that calls `try_lock` in exactly that window gets `WouldBlock`, says "another slicecache daemon uses the store folder", and retries only after PATIENCE / 10 s.
**Fix:** Accept the race and say so in the comment. Or end the wait on the PID alone once the server's end is seen, and keep `in_use` only for the case where the PID lookup failed.

### IN-05: A good find whose offer is not used records no success

**File:** `crates/slicecache-core/src/fetch.rs:460`, `crates/slicecache-core/src/fetch.rs:489-498`
**Issue:**
- An offer that stays in `offers` when another peer's copy wins gets no `found`. Its fault count is not reset and its find time is not sampled, so a peer with 2 faults that answered well keeps 2.
- A probe whose offer always loses to a faster peer ends with `probe_ended`, so the peer stays tripped and is probed again by each later get.

**Fix:** In `Asked::drop` (or at the successful return), call `health.found` for the peers whose offer came in time but was not used.

### IN-06: A fault from a get that began before the skip trips the probe again

**File:** `crates/slicecache-core/src/health.rs:189-192`
**Issue:** While `probing` is true, any fault of the peer trips again and doubles the skip. That includes a late fault from an older get, for example a copy that began before the trip and times out at `REST`. The probe then never gets its own answer counted, against the doc "A fault of a peer that is skipped … changes nothing".
**Fix:** Give each probe a token (a generation number) and trip only on the fault of the probing get.

### IN-07: `STALE` and `IDLE_CLOSE` must be equal, but no test ties them

**File:** `crates/slicecache-core/src/health.rs:39-43`, `crates/slicecache-net-libp2p/src/lifetimes.rs:20`
**Issue:** The comment says a change of one must change the other. No check enforces it.
**Fix:** Add a test in `crates/slicecache` (which depends on both crates) that asserts the two constants are equal.

### IN-08: `libp2p-ping` is a separate dependency next to `libp2p` 0.57

**File:** `crates/slicecache-net-libp2p/Cargo.toml:14`
**Issue:** `libp2p-ping = "0.48"` must stay at the version that `libp2p` 0.57 uses (same `libp2p-swarm`), or the `NetworkBehaviour` derive fails after a bump.
**Fix:** Use the `ping` feature of `libp2p` and `libp2p::ping`.

---

_Reviewed: 2026-12-30_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
