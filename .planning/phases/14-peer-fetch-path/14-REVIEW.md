---
phase: 14-peer-fetch-path
reviewed: 2026-12-30T00:00:00Z
depth: standard
files_reviewed: 33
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
  - third_party/sccache@4ad50265:src/server.rs
  - third_party/sccache@4ad50265:src/cache/storage.rs
  - third_party/sccache@4ad50265:src/cache/multilevel.rs
  - third_party/sccache@4ad50265:src/cache/readonly.rs
findings:
  critical: 0
  warning: 5
  info: 8
  total: 13
  necessity: 0
status: issues_found
---

# Phase 14: Code Review Report

**Reviewed:** 2026-12-30
**Depth:** standard (per file, with cross-crate checks into SliceFS v2.9.2, libp2p-swarm 0.48 / request-response 0.30, tokio 1.54 and the sccache fork)
**Files Reviewed:** 33 (fork commit 5c9481ef has only tests; it was read for test quality)
**Status:** issues_found

## Summary

The diff `origin/develop...HEAD` (HEAD c0f6c74) was reviewed: the peer fetch path in `fetch.rs`, the `PeerHealth` breaker, the immediate-mode background commit of copies, `local_len`/`push_known` in the SliceFS adapter, the libp2p lifetime rules (dormant members, one resend, ping, idle close, LRU eviction, hard limit), the peer counters and stats, and the late `--stop-server` wait.

These checks found no defect:
- **SliceFS collection safety of `push_known`.** `begin_collect` sets `collecting` before it swaps the handle, under the `current` write lock (`slicecache-store-slicefs/src/lib.rs:338-347`). `put_node` pins every reference and returns `Missing` for a chunk that is gone (`storage-engine/src/writer.rs:1745-1774`). A writer with the old handle gets an old epoch, and `commit_blob` (now also for `Origin::Copy`) and `serve_copy` refuse it.
- **Offer of a pending lazy put.** A reopen that dropped the blob falls back to the index. The peer checks every chunk by its hash.
- **Probe release.** Every exit of `copy_from_any` after `admit` (success, `?`, cancel) ends each probe through `Asked::drop`. No stuck `probing` flag was found.
- **Resend order.** libp2p-swarm delivers `SwarmEvent::ConnectionClosed` from `pending_swarm_events` before the behaviour's `OutboundFailure::ConnectionClosed`, so `dormant` is set before the resend.
- **Parallel asks to a dormant member.** request-response ignores `DialPeerConditionFalse` (`libp2p-request-response-0.30.0/src/lib.rs:712`), so N parallel asks do not cause N failures.
- **Stats JSON.** The new `Stats` fields have `serde(default)`, and the expected JSON in `tests/stats.rs` was updated.

The defects are in these areas:
- The `--stop-server` wait depends on the exit status of a stop whose reply a new client cannot decode from a 0.6.0 server.
- The breaker can be reset by "nothing" answers, and its deadline never grows after a timeout.
- A local cancel of a get is charged to the peer.
- The "connected" stat now counts closed (dormant) members.

The necessity reference was read. No necessity finding remains: the `dial_back.contains_key` guards in `node.rs` looked always true, but a `stranger()`/`on_hello` race can reach them, so they are not provably impossible.

## Warnings

### WR-01: `--stop-server` does not wait when its stop run fails, and it fails on the upgrade from 0.6.0

**File:** `crates/slicecache/src/sccache_main.rs:219` (with `third_party/sccache/src/server.rs:2072-2090`, fork commit 4ad50265)
**Issue:**
- The wait runs only `if status.success()`. The second run gets `Response::ShuttingDown(ServerInfo)` and decodes it with `bincode::deserialize` (`third_party/sccache/src/client.rs:67`). bincode is not self-describing, so `#[serde(default)]` has no effect.
- Commit 4ad50265 inserts five fields (`peers_counted: bool` and four `u64`) in the middle of `ServerStats`, after `cache_timeouts`. The phase-13 `direct_*` fields are also not in v0.6.0 (fork `864067b9`, `ServerStats` at `src/server.rs:1954`).
- So a new client that stops a running 0.6.0 server cannot decode the reply. A byte above 1 at the place of the new `bool` is `InvalidBoolEncoding`, or the reply ends early (EOF). `request_shutdown` then fails and the run exits with an error.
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

**File:** `crates/slicecache-core/src/health.rs:164-171`, `crates/slicecache-core/src/fetch.rs:461-463`
**Issue:**
- `Asked::answer` calls `ok` → `PeerHealth::found` for `Ok(None)`. `found` sets `faults = 0` and `trips = 0`.
- During a build, most finds to a peer get "nothing" (it does not have that key). Take a peer whose index lookups answer fast but whose chunk fetches stall, for example a slow link where small find answers pass but 1 MiB `Fetch` answers do not, or a store whose chunk reads hang. It gets "fault (fetch Late), nothing, nothing, fault, nothing, …" and never reaches 3 faults in a row.
- Each get that copies from it waits for the fetch deadline (`FETCH_CEILING` = 10 s when it never answered a fetch, because `fetched` is only called on success) before the copy fails over or misses.
- The comment on `fetched` (`health.rs:173-175`) says this must not happen ("a peer that sends the first batch of each copy and then stops must still be skipped"), but the reset comes from the "nothing" path, which no test covers.
- A probe that answers "nothing" also ends a skip at once, even when the skip was caused by fetch faults.

**Fix:** Keep the find-time sample for "nothing", but do not reset `faults`/`trips` there. Reset only on a completed copy (`Asked::ok` after `copy` returns `Ok`), or keep separate find and fetch fault counts and trip on either one. Add a virtual-clock test that interleaves "nothing" answers with fetch timeouts and checks that the peer is skipped.

### WR-03: A timeout never makes a deadline longer, so a peer that became slower is skipped for about 15 minutes

**File:** `crates/slicecache-core/src/health.rs:87-97`, `crates/slicecache-core/src/fetch.rs:391`, `crates/slicecache-core/src/fetch.rs:458`
**Issue:**
- Averages are only sampled from answers that came within the deadline (`found`, `fetched`). A `Late` adds no sample.
- Take a peer whose find average was 20 ms (deadline: `FIND_FLOOR` = 250 ms) and which now answers in 300-800 ms. The debug session shows this happens: busy btrfs disk, and `MAX_SERVED` = 8 permits shared with 1 MiB fetches during its own build. Every find is `Late` → 3 faults → skip.
- The probe uses the same 250 ms deadline (the average is still "recent"), so each probe fails and the skip doubles: 30 + 60 + 120 + 240 + 480 s.
- Only when `STALE` (15 min after the last good sample) passes does the deadline go back to `FIND_WAIT`, and the peer works again. During those ~15.5 min a healthy peer gives no hits.
- The same holds for fetches: a 50 ms average gives a 1 s floor deadline, and a 1 MiB batch on a busy disk takes 1.5 s.

**Fix:** Let a timeout move the estimate up, for example `Average::add(&mut health.find, deadline * 2, now)` (capped at the ceiling) on `Late`. Give a probe the ceiling deadline (`FIND_WAIT` / `FETCH_CEILING`) so that one slow-but-alive answer ends the skip. Add a virtual-clock test: fast answers, then answers at 2x the floor, and check that the peer is used again within one skip.

### WR-04: A get cancelled for a local reason is charged to the peer of its copy, and can trip the breaker of a healthy peer

**File:** `crates/slicecache-core/src/fetch.rs:205`, `crates/slicecache-core/src/fetch.rs:489-498`
**Issue:**
- `asked.copying` is `Some(peer)` for the whole of `copy()`. That covers the local blocking work too: `local_len` reads of up to 256 chunks, the pushes, and `writer.finish()`.
- Any drop of the get future in that time calls `Asked::drop`, which charges `PeerFault::Answer(Unavailable("a copy did not end"))`. That is `peer_faults += 1` and `health.fault`. The future can be dropped in these cases:
  - `COPY_WAIT` ends while the local disk is slow (the debug session shows minute-long stalls).
  - The HTTP client goes away (hyper drops the handler future).
  - `SCCACHE_CACHE_READ_TIMEOUT_SECS` is set lower than a healthy copy takes (`third_party/sccache/src/compiler/compiler.rs:688-690` wraps the storage get in `tokio::time::timeout`).
  - Ctrl-C of a `-j N` build through an HTTP or helper front end cancels N copies from the same peer at once.
- Three such cancels trip the breaker at once, and the peer is skipped for 30 s or more. The "other peer faults" stat then counts local events as peer faults.

**Fix:** Charge the peer only when the get was waiting on that peer. Set a flag around the `self.fetch(...)` await in `copy`, or track it in `Copying`. Leave the copy uncharged when the cancel comes during local work or from outside `COPY_WAIT`. The probe must still be released through `probe_ended`. A cancel that happens while a fetch is in flight past the peer's fetch deadline is already a `Late` in `fetch`.

### WR-05: The "connected" stat now counts members with no connection, and a dead peer stays "connected" with no time limit

**File:** `crates/slicecache-net-libp2p/src/node.rs:306`, `crates/slicecache-net-libp2p/src/node.rs:642-650`, `crates/slicecache-core/src/engine.rs:646`, `crates/slicecache/src/lib.rs:193`
**Issue:**
- `ConnectionClosed` with `num_established == 0` now keeps a member in `members` as dormant (it always has `dial_back`, `node.rs:617`). `Transport::connected()` returns `members`, and `Stats.peers` is shown as "connected" under "Peers".
- A member that is killed (`kill -9`; the ping then closes the connection), or that is closed after `IDLE_CLOSE`, stays in the count until a get dials it and the dial fails. On a machine that makes no gets, that never happens.
- `slicecache stats` then reports a connected peer that does not exist, and the info log "the peer … is gone" (used as the signal in the phase-14 two-machine check) no longer appears at the close.

**Fix:** Report `lifetimes.open_count()` (or a watch of the open member peers) as `peers`, and keep `members()` for `AskAllPeers`. Alternatively, rename the line to "members (connected or dialed on the next ask)" and add a separate "open connections" line. Keep the JSON key stable, or add a new key with `serde(default)`.

## Info

### IN-01: The doc of `opened` says a peer that cannot be dialed again stays, but every inbound `send_back_addr` is remembered

**File:** `crates/slicecache-net-libp2p/src/node.rs:531`, `crates/slicecache-net-libp2p/src/node.rs:613-617`
**Issue:** `remember` runs on every accepted connection. For an inbound connection it stores `send_back_addr`, which can be an ephemeral source port or an address behind NAT. So `dial_back.contains_key` is true for every open member, and idle close and eviction also close peers that this machine cannot dial. The owner accepted that cost; the comment says the opposite.
**Fix:** Correct the comment ("a peer with no address to dial stays"), or remember inbound addresses only when they were seen as listen addresses (targets).

### IN-02: `slicecache setup` can now block for up to 30 minutes with no output

**File:** `crates/slicecache/src/setup.rs:624-631`
**Issue:** `stop_server` runs `--stop-server` with null stdio and no timeout. The new wait (`END_LIMIT` = 30 min) and its "waiting for its end" message go to `/dev/null`, so setup looks frozen on a loaded disk.
**Fix:** Inherit stderr in `stop_server`, or print a line before the call.

### IN-03: `wait_for_the_end` can run to `END_LIMIT` on a zombie or a reused PID

**File:** `crates/slicecache/src/sccache_main.rs:244`
**Issue:** `kill(pid, 0)` succeeds for a zombie. In a container with no reaping PID 1 the server stays a zombie after its end. If a server that a running build started takes the store inside the 20 ms poll gap, both conditions stay true and the stop waits 30 min. A reused PID has the same shape.
**Fix:** End the wait the first time the lock is seen free (remember it in the loop). On Linux you can also check `/proc/<pid>/stat` state `Z`.

### IN-04: `StoreFolder::in_use` takes the store lock for a moment, so a starting server can fail one open

**File:** `crates/slicecache-store-slicefs/src/folder.rs:91-107`
**Issue:** The check locks and unlocks `daemon.lock` every 20 ms during the wait. A server that tries `try_lock` at that moment gets `WouldBlock`, says "another slicecache daemon uses the store folder", and retries only after PATIENCE / 10 s. The window is a few microseconds.
**Fix:** On Linux, use `F_OFD_GETLK`/`fcntl(F_GETLK)` to test without taking the lock (only if the daemon's lock is the same kind), or accept the race and note it in the comment.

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
