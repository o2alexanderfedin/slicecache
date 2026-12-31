---
phase: 14-peer-fetch-path
plan: 08
subsystem: core
tags: [peer, failover, copy, direct-namespace, PEER-03]

requires:
  - "14-07: PeerHealth (find and fetch deadlines per peer, 3-fault breaker), the Asked drop guard, ScriptedPeer, finds_of and fetched_of"
  - "14-05: local_len and push_known (a local chunk is read one time and linked)"
  - "14-04: IDLE_CLOSE (15 min) and the ping of slicecache-net-libp2p (for the docs)"
provides:
  - "copy_from_any polls the copy and the finds together; each offer is kept in the order it came, also during a copy"
  - "Copying (writer, space, offer, cursor, known lengths): a peer fault in a copy takes the next offer at once; the same chunk list goes on with the same writer from the cursor; another list starts a new writer"
  - "The push step keeps, in order, each chunk that came before a fault or a wrong chunk; the next peer sends the wrong chunk and the rest of its batch"
  - "MemStore keeps the chunks of push_chunk after its writer is dropped, until the store opens again (as SliceFS does)"
  - "Regression test: a get in the sccache-direct namespace sends no find to a peer"
  - "docs/setup.md: failover, and the connection rules (both directions, 15 minute idle close, ping); docs/cpp.md: what 'switched to another peer' counts"
affects: []

actuals:
  tokens: 11300    # chars/4 over the diff of the three plan commits (45,240 chars)
  tasks: 3
  commits: 8       # git rev-list --count plan_head_before..plan_head_after: 3 plan commits and 5 commits of the debug session (3 fixes, 2 docs)
plan_head_before: ec752eab845b8f1b20ca5f4e3eed49becd079e75
plan_head_after: 60f6bdcc89841dc61fbc34f2eaaf85aa2e8c2adb

tech-stack:
  added: []
  patterns:
    - "A copy state that a failed peer gives back, so the next peer goes on from a cursor"
    - "select of a pinned copy future and FuturesUnordered::next, with an is_empty guard so that an empty set does not spin"
    - "Tests sync on what a scripted peer does (Notify: frozen, delayed, offered), not on a count of clock sleeps, when other loops also sleep on the clock"

key-files:
  created:
    - .planning/phases/14-peer-fetch-path/14-08-SUMMARY.md
  modified:
    - crates/slicecache-core/src/fetch.rs
    - crates/slicecache-core/src/mem.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache/src/daemon.rs
    - crates/slicecache-store-slicefs/tests/store.rs
    - docs/setup.md
    - docs/cpp.md
    - .planning/phases/14-peer-fetch-path/14-VALIDATION.md
    - .planning/phases/14-peer-fetch-path/14-08-PLAN.md

key-decisions:
  - "An offer with a wrong length (the chunks are longer or shorter than the entry) drops the copy state: any peer with the same offer would fail the same way. A wrong chunk, a wrong number of chunks, a fetch error or a late batch keeps it"
  - "The length check runs after each push of a verified chunk, so a wrong chunk of a bad peer is never taken for a wrong offer, and at most one chunk goes over the entry length"
  - "A switch is counted when a copy starts after a copy of this get failed with a fault (not after Missing), as in 14-07"
  - "The old copy is dropped before the new one takes its space, so a switch to another chunk list does not get a false Full"

requirements-completed: [PEER-03]

coverage:
  - id: B2
    description: "A peer that stops during a copy adds at most its fetch deadline; then the get goes on at once with another peer that offered the same chunk list, with no new find, and keeps the chunks in the writer"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#peer_health_a_stop_in_a_copy_goes_on_with_the_next_offer"
        status: pass
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#peer_health_a_stop_on_the_first_batch_costs_the_ceiling"
        status: pass
    human_judgment: false
  - id: B4
    description: "No get stays in the peer stage longer than COPY_WAIT, also when each batch of a slow peer ends just inside its deadline; the space comes back"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#peer_health_a_slow_copy_ends_at_copy_wait"
        status: pass
    human_judgment: false
  - id: F1
    description: "Every offer of the parallel finds is kept, also the ones that come during a copy"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#an_offer_that_comes_during_a_copy_is_kept"
        status: pass
    human_judgment: false
  - id: F2
    description: "An offer with another chunk list starts a new writer; the chunks that the failed copy stored are read and linked, not fetched"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#an_offer_with_other_chunks_starts_a_new_writer"
        status: pass
      - kind: integration
        ref: "crates/slicecache-store-slicefs/tests/store.rs#a_writer_goes_on_after_a_wrong_chunk_and_a_dropped_one_leaves_its_chunks"
        status: pass
    human_judgment: false
  - id: F3
    description: "After a wrong chunk the writer keeps the chunks before it; the next peer sends the wrong one and the rest; bad_chunks counts it in the first and in the last batch"
    requirement: PEER-03
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_wrong_chunk_in_the_first_or_last_batch_is_counted_and_fetched_again"
        status: pass
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#wrong_answers_are_not_stored_and_the_next_peer_is_tried"
        status: pass
    human_judgment: false
  - id: D1
    description: "A get in the sccache-direct namespace sends no find to any peer"
    requirement: PEER-03
    verification:
      - kind: unit
        ref: "crates/slicecache/src/daemon.rs#a_direct_miss_sends_no_find_to_a_peer"
        status: pass
    human_judgment: false
  - id: M1
    description: "Two real machines exchange a hit, survive a stopped peer, and connect again"
    requirement: PEER-03
    verification:
      - kind: manual
        ref: "14-08 Task 3 on slicecache-a and slicecache-b"
        status: pass
    human_judgment: true

duration: 75min   # about 03:30 UTC to the checkpoint, then the summary after the owner check
completed: 2026-12-30
status: complete
---

# Phase 14 Plan 08: Failover inside a get Summary

**When a peer stops, fails or sends a wrong chunk in the middle of a copy, the get now goes on at once with the next peer that offered the entry. It keeps the chunks that are already in the writer, so the switch costs only the deadline of the failed peer. Offers that come in during a copy are kept. A get in the sccache-direct namespace still asks no peer (new regression test). The two-machine check passed after two bugs that it found were fixed.**

## Accomplishments

- `fetch.rs`:
  - `copy_from_any` polls the running copy and the open finds together (`select` of the pinned copy future and `asks.next()`; when no find is open, it only awaits the copy). Each offer goes into a queue in the order it came, with the time of its find.
  - `Asked::answer` turns one find answer into an offer, or gives the peer its result (nothing here: a success; an error or a late answer: a fault).
  - `Copying` holds the writer, the known chunk lengths, the space, the offer, the cursor (index of the next chunk) and the bytes before the cursor. `begin_copy` makes one; `copy` goes on with it from the cursor with one peer and gives it back on a fault of the peer.
  - The push step pushes, in order, each chunk that is here or that came, and stops at the first one that did not come. On a wrong chunk the cursor stops before it; the bytes after it are dropped; `bad_chunks` grows by 1.
  - The next offer: the same length and chunk list go on with the same `Copying`; another list drops the old writer (its space goes back first) and starts a new one; no offer kept means the get waits for the finds that still run; no find left means a miss. A local fault still ends the get at once. `COPY_WAIT` still caps the whole stage.
  - `fetch` (one fetch under the per-peer deadline) is a helper of its own.
- `mem.rs`: `MemStore` keeps the chunks of `push_chunk` in a `loose` map after their writer is dropped, until a reopen or a collection, and `good_chunk` finds them. They take no disk space in the model.
- `daemon.rs`: `a_direct_miss_sends_no_find_to_a_peer`.
- `slicecache-store-slicefs/tests/store.rs`: `a_writer_goes_on_after_a_wrong_chunk_and_a_dropped_one_leaves_its_chunks` shows both writer rules on the real store.
- Docs: docs/setup.md (the copy goes on at once with another peer and keeps its chunks; a bullet "Connections to peers": both directions on one connection, idle close after 15 minutes on either side, the next ask opens it again, a ping every 15 seconds finds a dead one); docs/cpp.md (what "switched to another peer" counts).
- 14-VALIDATION.md and 14-08-PLAN.md Task 3, step 3: kill the server by its PID with `kill -9 $(pgrep -x sccache)`, not with `pgrep -f`.

## Task Commits

1. Task 1: a copy goes on with the next offer and keeps its writer: `f190d81`
2. Task 2: a direct miss sends no find; docs for failover and idle close: `b89869e`
3. Extra test: the SliceFS writer goes on after a wrong chunk and keeps the chunks of a dropped writer: `ecd4c1f`
4. Task 3 (checkpoint): approved by the owner. The debug session for step 5 added `3075aab`, `935bd8d`, `3cdeda1` (fixes) and `83b2cd8`, `60f6bdc` (docs).

## Test-first results (red)

The new tests ran against the 14-07 `fetch.rs` (with the new `mem.rs`, which is test support):

- `peer_health_a_stop_in_a_copy_goes_on_with_the_next_offer`, `peer_health_a_stop_on_the_first_batch_costs_the_ceiling`, `an_offer_that_comes_during_a_copy_is_kept`: FAILED with "the find of the second peer has no answer during the copy" (the old loop did not poll the finds during a copy, so their deadlines passed).
- `an_offer_with_other_chunks_starts_a_new_writer`: FAILED, the second peer was asked for all 9 chunks (the old loop dropped the offers).
- `a_wrong_chunk_in_the_first_or_last_batch_is_counted_and_fetched_again`: first green on the old code, because with the new `MemStore` a new writer links the chunks again. The check `(reads, links) == (0, 0)` (the writer was kept) was added; then it FAILED on the old code with `(1, 1)`.
- `peer_health_a_slow_copy_ends_at_copy_wait` (B4): green on the old code too. It guards the `COPY_WAIT` cap of the whole get.

Forced failures:

- `fetch_deadline` replaced by the fixed `FETCH_CEILING` for a moment: `peer_health_a_stop_in_a_copy_goes_on_with_the_next_offer` and `an_offer_that_comes_during_a_copy_is_kept` FAILED ("the get does not end"). So B2 shows that the per-peer deadline is used. Code restored.
- The namespace check of `LocalDirect::candidates` removed for a moment: `a_direct_miss_sends_no_find_to_a_peer` FAILED with `left: 1, right: 0` ("a direct miss asked a peer"). Code restored.

## Test results

- `cargo test -p slicecache-core -p slicecache-store-slicefs`: core lib 67, contract 3, engine 85, timings 12; slicefs lib 10, collect 13, engine 1, folder 6, reopen 8, store 14. All pass. The engine and timings targets ran 3 more times: all pass.
- `cargo test -p slicecache --test peers`: 5 passed.
- `cargo test --workspace --locked` (phase gate): 834 passed in 62 targets, 0 failed (before the rebase onto the debug fixes).
- Fork: `cargo test --manifest-path third_party/sccache/Cargo.toml --no-default-features --lib peer_stats`: 4 passed.
- `cargo clippy --workspace --all-targets --locked --no-deps -- -D warnings`: clean (only the old rustc warnings of the `third_party/sccache` fork). `cargo fmt --all -- --check`: clean. No package and no `Cargo.lock` change (T-14-SC).

## Checkpoint (Task 3): approved

The owner ran the procedure on `slicecache-a` and `slicecache-b` with the package that the executor built on `slicecache-a` from `b89869e` and copied to `slicecache-b` (SHA-256 checked).

| Step | Result |
|------|--------|
| 1. Install on both, same group key, the other machine in `SLICECACHE_PEERS` | pass |
| 2. Build on a, then on b | pass: b got 1.7 MB from a; `connected` 1; the four peer lines 0 |
| 3. `kill -9` the server on a; build on b with a new define | pass: 3.40 s, no stall; 5 peer timeouts, then the breaker skipped a. The first try did not stop a: the kill command of the checkpoint (`pgrep -f "sccache --start-server"`) matched its own shell. The owner killed the server by its PID. The command in 14-VALIDATION.md and in this plan is now `kill -9 $(pgrep -x sccache)` |
| 4. Build on b with another define | pass: 2.52 s, no new timeouts; skips went from 9 to 23 |
| 5. Restart a with a third define; build on b | first FAILED: b missed 14 of 14 with no faults. Two bugs (below). After the fixes: pass, b got 13 of 14 hits after the restart; the other direction also 13 of 14. Owner check: b got 13 of 14 while a had 9 puts waiting for their sync; a stop and then an immediate build gave 0 lock errors and 14 puts |

Details: `.planning/debug/phase14-restart-stale-and-lock.md`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `MemStore` did not keep the chunks of a dropped writer**
- **Found during:** Task 1
- **Issue:** `an_offer_with_other_chunks_starts_a_new_writer` needs the chunks of the failed copy to be in the store. `MemStore` held pushed chunks only in the writer until `finish`. SliceFS stores them at once (`push_chunk` calls `store.put`).
- **Fix:** `MemStore` keeps them in a `loose` map until the store opens again. `mem.rs` was not in the plan's `files_modified`. The SliceFS behavior is checked by `a_writer_goes_on_after_a_wrong_chunk_and_a_dropped_one_leaves_its_chunks`.
- **Files modified:** `crates/slicecache-core/src/mem.rs`, `crates/slicecache-store-slicefs/tests/store.rs`
- **Commits:** `f190d81`, `ecd4c1f`

**2. [Rule 3 - Blocking] `Box<Copying>`**
- **Found during:** Task 1 (clippy `result_large_err`)
- **Fix:** the copy state is boxed in the error of `copy`.
- **Commit:** `f190d81`

**3. [Rule 3 - Blocking] B4 waits on the peer, not on a count of clock sleeps**
- **Found during:** Task 1
- **Issue:** the engine with a size limit has an eviction loop with its own sleeps, so `pending(3)` came true too early and the get never ended.
- **Fix:** `ScriptedPeer` tells when a call begins a delay (`delayed`), freezes (`frozen`) or has its find answer (`offered`), and has `Act::Wrong(i)`. The tests wait for these. A second peer answers its find 1 ms later, so the order of the offers is fixed.
- **Commit:** `f190d81`

**4. [Rule 3] The daemon test builds its own parts**
- **Issue:** `daemon::engine` makes its transport from the network config (libp2p) and its store from a folder, so it cannot take a `MemTransport`.
- **Fix:** the test builds the same peers part (`LocalDirect` around `AskAllPeers`) on a `MemTransport`, with a comment that says why.
- **Commit:** `b89869e`

**5. [Rule 1 - Bug, found by the checkpoint] A peer did not see lazy puts that wait for their sync**
- **Found during:** Task 3, step 5
- **Issue:** `PeerService::offer` read only the synced index. A lazy put is in the index only after the sync of its batch; on the busy disk of the machines that took seconds to minutes. So b missed each entry that a had just stored, with no fault. A local get reads the pending puts first.
- **Fix:** `offer` reads the pending put first, as a local get does; when a reopen dropped the pending blob, it offers the older index entry. The peer checks each chunk by its hash.
- **Tests:** `crates/slicecache-core/tests/engine.rs`: `a_lazy_put_is_offered_to_peers_before_its_sync`, `the_newest_pending_put_is_offered_over_an_older_index_entry`, `a_lost_pending_put_offers_the_older_index_entry`; `crates/slicecache/tests/peers.rs`: `a_lazy_put_goes_to_the_peers_before_its_sync`. All failed before the fix.
- **Commit:** `3075aab`

**6. [Rule 1 - Bug, found by the checkpoint] `sccache --stop-server` returned before the server gave back the store**
- **Found during:** Task 3, step 5
- **Issue:** at its end the server syncs its lazy puts and keeps the store lock until its process ends (45 s to more than 5 minutes on the busy disk). `--stop-server` returned before that, so the server that the next build started had no store: each compile was a miss, and nothing was stored.
- **Fix:** `--stop-server` finds the PID of the server on its socket, sends the stop, and waits until that process has ended or the store lock is free, at most 30 minutes (5 minutes in `935bd8d`, 30 minutes in `3cdeda1` after one end took 5 min 35 s).
- **Tests:** `crates/slicecache/tests/sccache.rs`: `lazy_puts_survive_the_end_of_the_server` (takes the store lock at once after the stop; failed 3 of 3 runs before); `crates/slicecache-store-slicefs/tests/folder.rs`: `a_folder_is_in_use_while_it_is_open`; `crates/slicecache/tests/cpp_faults.rs`: `a_store_that_slicecache_daemon_has_does_not_stop_a_compile` (the stop of a server whose store another daemon has does not wait for that daemon).
- **Commits:** `935bd8d`, `3cdeda1`

**7. Built once, not on both machines**
- The plan says to build on both machines. The executor built on `slicecache-a` and copied the same package to `slicecache-b` (both amd64 Ubuntu 24.04, g++ 13.3.0, cmake 3.28.3; SHA-256 checked).

**8. Wrong kill command in the checkpoint text**
- The checkpoint message gave `pgrep -f "sccache --start-server"`, which matched its own shell. 14-VALIDATION.md and 14-08-PLAN.md Task 3 now give `kill -9 $(pgrep -x sccache)`.

## Known Stubs

None.

## Threat Flags

None. T-14-18 (a wrong chunk is never pushed; the next peer sends it and it is hashed again), T-14-19 (the same writer goes on only for the same length and chunk list) and T-14-20 (per-peer deadlines, skipped peers stay out, `COPY_WAIT` caps the stage) are covered by the tests above. No new network surface.

## Self-Check: PASSED

- Files: all files in `key-files` exist.
- Commits `f190d81`, `b89869e`, `ecd4c1f`, `3075aab`, `935bd8d`, `3cdeda1`, `83b2cd8`, `60f6bdc` are ancestors of HEAD.

## Re-check at a9a449f

Date: 2026-12-30, 17:34 to 17:40 UTC. Machines: `slicecache-a` (192.168.139.42) and `slicecache-b` (192.168.139.100) only.

**Build and install.** On each machine a release build of `a9a449f` (sccache submodule `5c9481e`) with `cargo build --release --locked -j 4` under `nice -n 15` (a: 1 min 46 s, incremental; b: 5 min 39 s, cold). Each machine packed its own three programs into a tarball, unpacked it and ran `slicecache setup` from it. The two builds gave the same bytes (SHA-256 of `slicecache` `a6e16a8c…`, `sccache` `0561ce44…`, `ccache-storage-slicecache` `ecde0c36…`); the installed files match `target/release`. The config file (group key) is the same file on both machines and setup did not change it. Deviation: b had no `~/phase14/src`, so it was cloned there from the same repository; a was fetched and checked out.

**Method.** Each server started with `SCCACHE_LOG=warn,slicecache=info` and its own `SCCACHE_ERROR_LOG`. Each build: a new build folder, `cmake -DCMAKE_CXX_FLAGS=-DPHASE14_CHECK=N`, `cmake --build -j 4` under `nice -n 15`; 14 compiles (13 files and one CMake check). N = 1401 to 1410. Counts are from `slicecache stats`. Times are not a measurement (no A/B, no load record).

| Step | What | Result |
|------|------|--------|
| 1 | Both servers up | pass: both `connected 1`, all four peer lines 0 |
| 2 | N=1401 on a (5.26 s, 14 misses, 14 puts, 4 pending puts at its end), then at once on b | pass: b 13 of 14 hits in 1.40 s; `served from peers` 1,724,187 B; `received from peers` 104,519 B; peer lines 0 |
| 3 | a paused (`kill -STOP` of the server PID, state `T`); N=1402 on b | pass: 4.64 s (no stall); `peer timeouts` 0 to 5, `peers skipped by breaker` 0 to 9 |
| 4a | a still paused; N=1403 on b | pass: 3.98 s; no new timeouts (5); skips 9 to 23; `connected` 0 (the ping found the dead connection) |
| 4b | `kill -CONT` of a; N=1404 on a, then on b at once | as expected: b `connected` 1 again, but 0 hits: a is still in its 30 s breaker skip (skips 23 to 37, no new timeouts) |
| 4c | N=1405 on a; 30 s later on b | pass: b 13 of 14 hits in 1.06 s; no new timeouts |
| 5a | `kill -9` of a's server; a starts again with `SLICECACHE_SYNC_INTERVAL_MS=120000` and builds N=1406 (14 puts, `pending puts` 14); b builds N=1406 at once | pass: b 13 of 14 hits in 1.12 s; a still had 14 pending puts after b's build (lazy pending puts are served); 0 lock errors in a's log |
| 5b | `sccache --stop-server` on a with 14 pending puts, then at once N=1407 on a | stop: pass, 0.069 s, the old PID ended, its log says "14 pending puts were committed at the end". Next build: pass, 14 puts, 0 lock lines in its log |
| 5b | N=1407 on b at once after a's build | **FAIL**: b 1 of 14 hits (4.31 s); `peer timeouts` 5 to 9, skips 37 to 45 |
| 5b again | stop (0.052 s), N=1409 on a, then on b at once | **FAIL**, the same: 1 of 14 hits, timeouts 9 to 13, skips 45 to 53 |
| 5c | stop (0.236 s), N=1410 on a, b waits 20 s, then N=1410 on b | pass: 13 of 14 hits, no new timeouts |

Other `--stop-server` times: 0.073 s (a) and 0.048 s (b) at the end. All are below 5 s. No lock line in any server log of a (5 logs) or b.

**New finding (step 5b, not fixed here).** After a clean `sccache --stop-server` and an immediate restart on a, b keeps the QUIC connection of the old a process: b's log has no "not connected" line for this stop. With `kill -9` b logged "not connected" at the moment of the kill. Its finds go on the old connection, time out (4 times 1 s), and the breaker then skips a. The new a process dials b at once ("is connected" in a's log), but b does not use that connection for these finds. 20 s later (after the 15 s ping) the hits come back. So "a peer that restarts gets hits again with no wait" holds for `kill -9`, but not for a clean stop that is followed by a fast restart. Probable cause: the new process binds the same UDP port before b sees the old connection close, and b keeps the old connection until the ping or the QUIC idle time finds it dead. Not proved: this needs a debug session.

**Clean-up.** a resumed (`kill -CONT`) in step 4b. At the end both servers stopped. No `sccache`, `slicecache`, `cargo` or `cmake` process and no stopped process on either machine. No `orb` process left on the host.

### Step 5b with the fix of the new finding (50b7fe0)

Date: 2026-12-31, 00:09 to 00:11 UTC. Machines: `slicecache-a` and `slicecache-b` only. Debug session: `.planning/debug/resolved/peer-reconnect-old-connection.md`.

**Cause.** After a restart with no close, b kept the dead QUIC connection of the old a process next to the new connection. A clean stop sends no QUIC close: the sccache server drops its runtime, so no task runs after the stop. The new process cannot reset the old connection, because it does not know the old connection ids (quinn drops a packet whose id its own generator did not make, so it sends no stateless reset). So b sees the old connection dead only after the QUIC idle time (10 s) or the ping. libp2p request-response sends each request on connection (request id mod count), so every second request of b went to the dead connection and waited for the find deadline; three such faults opened the breaker. Step 5a passed because that connection was very probably TCP: the kernel closes TCP at a `kill -9`, and b logged "not connected" at 17:36:54, 2 s before the new a started.

**Fix.** `50b7fe0 fix(net): a hello of a peer closes its older connections`. Only a process that does not have this machine as a member says hello: a process that started again, or one that forgot this machine after it lost all its connections to it. So a hello now closes the connections of that peer that opened more than 2 s before the connection of the hello, with the info line "an older connection to the peer … closes: the peer said hello on a new one". A live peer that opens one more connection says no hello, so nothing that it uses closes. Tests in `crates/slicecache-net-libp2p/tests/node.rs`: `a_peer_that_restarts_with_no_close_is_asked_on_its_new_connection` and `a_peer_that_restarts_with_no_close_after_b_dialed_it_is_asked_at_once` (red before the fix: b had 2 connections and its first find timed out after 1 s), `a_second_connection_of_a_live_peer_closes_nothing`, and `connections_of_a_dial_at_the_same_moment_both_stay`.

A first rule (821563f, not pushed: close the older connections at each new connection) also passed step 5b (N=1502 and 1503, 23:32 to 23:34 UTC), but a test showed that it closes a live connection when a connected peer dials a second time; a find on that connection then failed with an I/O error and got no resend. So it was replaced.

**Build and install.** On each machine a release build of `50b7fe0` (sccache submodule `5c9481e`) with `cargo build --release --locked -j 4` under `nice -n 15` (a: 34 s, b: 35 s, both incremental). The two builds gave the same bytes (SHA-256 of `slicecache` `6d380314…`, `sccache` `9bf28b87…`, `ccache-storage-slicecache` `ba0f7878…`); the installed files match. Each machine packed its programs into a tarball, unpacked it and ran `slicecache setup` from it. The cargo build itself uses slicecache (`rustc-wrapper`), so it started a server of the old program; `slicecache setup` stopped it. The method is the same as above; N = 1511 to 1513.

| Step | What | Result |
|------|------|--------|
| 1 | Both servers up | pass: both `connected 1`, all four peer lines 0 |
| 2 | N=1511 on a (4.90 s, 14 misses, 14 puts), then at once on b | pass: b 13 of 14 hits in 1.64 s; peer lines 0 |
| 5b | `sccache --stop-server` on a (0.048 s, the old PID ended), at once N=1512 on a (14 puts), then at once on b | **pass**: b 13 of 14 hits in 1.18 s; `peer timeouts` 0 to 0, skips 0 to 0. b's log at 00:10:10 (the restart of a): two lines "an older connection to the peer … closes: the peer said hello on a new one", and no "not connected" line |
| 5b again | stop (0.047 s), N=1513 on a, then at once on b | **pass**: b 13 of 14 hits in 1.06 s; timeouts 0, skips 0; one close line at 00:10:25; no "not connected" line in b's log |

At the first restart b had two connections to the old a (each machine lists the other, and both dialed at the start), and both closed. After that restart b did not dial a again, so the second restart closed one.

**Not covered.** (1) If b dialed the old a and the new a does not dial b (no static peer and no mDNS for b on a), no hello comes; b's rounds do not dial a, so the dead connection stays until the QUIC idle time. (2) A restart less than 2 s after the old connection opened keeps the old one until the idle time. (3) A clean stop still sends no close, so a stop with no restart still costs finds until the idle time or the breaker; a close of the connections at a clean stop would help there. (4) Observation: when the other end closes a live connection, a request on it fails with an I/O error ("connection lost"), not with a close, so the one resend does not run.

**Clean-up.** At the end both servers stopped (0.053 s on a, 0.051 s on b). No `sccache`, `slicecache`, `cargo` or `cmake` process and no stopped process on either machine. No `orb` process left on the host.

### A clean stop tells the peers, and a broken stream is sent again (4ecb3b4, 3cadc53)

Date: 2026-12-31, 01:42 to 02:26 UTC. Machines: `slicecache-a` and `slicecache-b` only. Debug session: `.planning/debug/resolved/peer-reconnect-old-connection.md`. Items (3) and (4) of "Not covered" above are fixed here.

**Causes.**
1. A clean stop sent no close. The daemon and the sccache server ended with no stop of the network: libp2p-quic's close returns before its packet goes out, and the sccache server drops its runtime. So b saw the end only after the QUIC idle time (10 s) or the ping, and each find in that time waited for its 1 s deadline.
2. When the other end closes a live QUIC connection, a request on it fails with `OutboundFailure::Io` "connection lost", not with `ConnectionClosed`, so the one resend did not run. Over TCP the same close gives `ConnectionClosed`, and the resend ran.
3. Found on the machines with the first build (4ecb3b4, N = 1601 and 1602): the sccache server still sent no bye. Step 5b passed through the hello rule (13 of 14), but a's log had no "the network stops" line and b's log no "stops" line. The stop ran at the drop of the late cache. The writer task of the direct entries keeps that cache until after the last service of the server has gone, and by then the server drops its runtime. A probe showed "the network stops: 1 peers are told", and 1 ms later the reply channel of the node task was dropped. The Mac test had passed one time by chance; it then failed 2 of 2 (12.9 s and 14.2 s).

**Fix.**
- `4ecb3b4 fix(net): a stop tells the peers, and a broken stream is sent again`:
  - `Node::stop` sends a bye to each connected member. A bye is a hello with one more byte, so v0.6.0 and older read it as a hello. The node waits at most 200 ms for the answers, closes all connections, and answers when the last close event has come. It refuses new connections and new asks while it stops.
  - A peer that gets a bye forgets the sender ("the peer … stops: it is not asked any more"), so its next find skips it.
  - The daemon awaits `stop_network` (at most 500 ms) before the engine stop.
  - A request that fails with an I/O error that is not a protocol refusal is sent again one time, as a closed one is. When its connection is still open, the resend waits for the close event of that connection or for 100 ms, so it does not go to the same dying connection.
- `3cadc53 fix(sccache): the end of the server tells the peers before its runtime drops`: the end hook moved to the drop of the sccache storage. The last service drops its storage before the count that the server waits for, so the runtime stays whole until the bye and the close have ended. A stop result that comes back empty now logs a warning.

**Tests** (red before the fix, green after):
- Net crate: `a_find_whose_quic_connection_the_other_end_closes_gets_its_answer` (red 6 of 6), `a_find_whose_tcp_connection_the_other_end_closes_gets_its_answer` (green before: TCP gives a close), `a_request_with_no_room_on_an_open_connection_is_sent_again_after_a_short_wait`, `a_peer_that_stops_costs_no_find_timeout`, `a_peer_that_stops_while_a_find_waits_there_ends_the_find_at_once`, two wire tests of the bye, and the unit test of which failures are sent again.
- Daemon: `a_daemon_that_stops_costs_its_peer_no_find_timeout` (red: 3 peer timeouts, 17 skips).
- sccache: `a_server_that_stops_is_no_peer_of_the_other_server_at_once` (red at 4ecb3b4: 14.2 to 14.9 s, 5 of 5) and `a_server_that_ends_when_idle_is_no_peer_of_the_other_server_at_once`. At 3cadc53 both passed 20 of 20, at a host load of 70 to 96.
- Mutants that the tests kill: no resend of an I/O error; no wait for the close event; no 100 ms timer; a refused message sent again; no bye; no forget; no close; no refusal while it stops; no check of the close count; at the sccache end, no stop call (both tests red) and the hook back on the late cache (stop test red 5 of 5).

**Build and install.** On each machine a release build of `3cadc53` with `cargo build --release --locked -j 4` under `nice -n 15` (a: 40 s, b: 38 s, incremental). The two builds gave the same bytes (SHA-256 of `slicecache` `66d6fd3f…`, `sccache` `62bab9a6…`, `ccache-storage-slicecache` `5ac7c4d8…`); the installed files match. Tarball, unpack and `slicecache setup` as before; N = 1611 to 1614.

| Step | What | Result |
|------|------|--------|
| 1 | Both servers up | pass: both `connected 1`, all four peer lines 0 |
| 2 | N=1611 on a (5.62 s, 14 misses, 14 puts), then at once on b | pass: b 13 of 14 hits in 1.27 s; peer lines 0 |
| new | `sccache --stop-server` on a (0.072 s, the old PID ended), no restart; at once N=1612 on b | **pass**: b had `connected 0` before its build and built locally: 14 misses and 14 puts in 4.78 s (a's local build of N=1611 took 5.62 s); `peer timeouts` 0 to 0, skips 0 to 0. At 02:25:26 a logged "the network stops: 1 peers are told" and b "the peer … stops: it is not asked any more" |
| 5b | a started again and connected (02:25:47); `sccache --stop-server` on a (0.223 s), at once N=1613 on a (14 puts), then at once on b | **pass**: b 13 of 14 hits in 1.12 s; timeouts 0 to 0, skips 0 to 0. At 02:25:56 the bye on both sides, then the new connection of a. No "older connection closes" line: the bye had closed the old connection |
| 5b again | stop (0.049 s), N=1614 on a, then at once on b | **pass**: b 13 of 14 hits in 1.06 s; timeouts 0, skips 0; the bye on both sides at 02:26:17; no "older connection" line |

**Stop paths.** Covered: the daemon at SIGTERM and SIGINT (`serve` awaits the stop), and the sccache server at `--stop-server` and at the idle end (the drop of the storage, inside the 2 s end limit). Not covered:
- SIGTERM to the sccache server: it has no handler, so this is not a clean stop (its pending puts are not synced either).
- A sccache end after its 10 s wait for its clients: a client still has the storage, so the hook runs only in the drop of the runtime. The peers are then probably not told, and the warning "the network ended before the peers were told that it stops" says so.
- A `kill -9` or a crash: no bye. The hello rule and the QUIC idle time apply as before.

**Costs.** A stop takes longer by the round trip of the bye: at most 200 ms for a frozen member, and at most 500 ms in all. At the sccache end the 2 s limit now starts at the drop of the storage, so the drain of the pending puts can get up to 500 ms less of it.

**Observation, not fixed.** With more than 256 requests in flight on one QUIC connection, some requests wait about 5 s for stream credit (seen in a test with 300 parallel finds). This is a delay, not a failure.

**Clean-up.** At the end both servers stopped (0.049 s on a, 0.069 s on b; b logged "the network stops: 0 peers are told", because a had gone). No `sccache`, `slicecache`, `cargo` or `cmake` process and no stopped process on either machine. No `orb` process left on the host. The package of 4ecb3b4 was removed.
