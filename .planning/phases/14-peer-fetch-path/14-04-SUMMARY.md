---
phase: 14-peer-fetch-path
plan: 04
subsystem: network
tags: [libp2p, connections, idle-close, lru, virtual-clock]
status: complete
requires: [14-02]
provides:
  - "Lifetimes<K>: last use, requests in flight, open state; to_close_idle and to_evict"
  - "IDLE_CLOSE (15 min, exported), MAX_OPEN_PEERS (64), MIN_IDLE_FOR_EVICTION (60 s), MAX_ESTABLISHED (256)"
  - "idle close of members in each round, LRU eviction at a new member connection, on the injected clock"
  - "Node::set_open_peer_cap test hook (not a setting)"
affects: [14-07, 14-08]
actuals:
  tokens: 7441
  tasks: 2
  commits: 2
plan_head_before: c947c6c33bd4cd1b21d202e7bc813b610c9f9ac9
plan_head_after: 7cdcedbb7943506d3f2e0fea1322158765672feb
tech-stack:
  added: []
  patterns:
    - "A time rule that libp2p runs on the real time is own code in Task, on the injected Clock, in a pure helper with unit tests"
    - "A virtual-clock node test knows that a round is done after two more rounds (the rounds channel holds one)"
key-files:
  created:
    - crates/slicecache-net-libp2p/src/lifetimes.rs
  modified:
    - crates/slicecache-net-libp2p/src/lib.rs
    - crates/slicecache-net-libp2p/src/node.rs
    - crates/slicecache-net-libp2p/tests/node.rs
key-decisions:
  - "Outbound in flight is tied to the waiting map: started where ask inserts a Waiting::Call, ended where one is removed. The one resend balances itself, and a call to a peer that is not connected counts nothing"
  - "used is only in on_call (not in the resend) and in on_request after the Hello return; a Hello reply does not go through the answers channel, so it never ends a find"
  - "closed does not reset the in-flight count: a late failure or reply of the old connection still ends its own request"
  - "used does not make an entry for a peer with no connection and nothing in flight, so the map does not keep peers that are gone"
  - "on_hello decides the eviction before it adds the new member, so a test that sees the member sees the decision"
  - "The cap of the hook is a watch that Task reads just before to_evict, so it is in effect when the hook returns"
requirements-completed: [PEER-03]
completed: 2026-12-29
---

# Phase 14 Plan 04: Connection lifetime (idle close and LRU eviction) Summary

A member connection with no find or fetch for 15 minutes on the injected clock, and no request in flight in either direction, now closes at the next discovery round, on either side. The member stays (dormant, from plan 14-02), and its next ask dials it one time. When a new member connection makes more than 64 open member peers, the least recently used member with nothing in flight and no use for 60 s closes; when no member is such a member, the new one stays (soft cap). The swarm has a hard limit of 256 established connections.

## Tasks

| Task | Commit | What |
|------|--------|------|
| 1 | 45a6d53 | `lifetimes.rs`: `Lifetimes<K>` (`opened`, `closed`, `used`, `started`, `ended`, `open_count`, `to_close_idle`, `to_evict`), the three constants, six unit tests |
| 2 | 7cdcedb | `Task` keeps `Lifetimes<PeerId>`; idle close in `on_round`; eviction in `Task::opened` (from `ConnectionEstablished` of a member and from `on_hello`); `MAX_ESTABLISHED` with `with_max_established`; `Reply` carries the peer; `Node::set_open_peer_cap`; `IDLE_CLOSE` exported; three virtual-clock node tests |

## Red results (test first)

- Six `lifetimes::` unit tests: no red run was made. The tests and the module were written together, and the first run was green. At HEAD the module did not exist, so the tests could not compile there.
- `an_idle_member_is_closed_and_dialed_again_on_use`: with `IDLE_CLOSE` exported and the hook in place but no rule in `Task`, it failed after 60 s in `has_connections(0)` (`in time: Elapsed(())`): nothing closed the idle connection.
- `a_held_request_keeps_an_idle_connection_open` and `a_new_member_evicts_the_least_recently_used_idle_one` pass only with the rules, so they had no separate red run. Instead a mutation check: with the in-flight condition removed from `Lifetimes::idle`, both failed (`found` was an error: the close broke the held request). The code was then put back.

## Test results

- `cargo test -p slicecache-net-libp2p`: lib 12 passed (6 new); `tests/node.rs` 16 passed, 1 ignored (mDNS, needs multicast); 3 runs, all green.
- `cargo test -p slicecache --test peers`: 5 passed.
- `cargo clippy -p slicecache-net-libp2p --all-targets --locked --no-deps -- -D warnings`: clean.
- `cargo fmt --all --check`: clean.
- No Cargo.lock change, no new package (T-14-SC).

## How the virtual-clock tests wait

- After `look_at`, the tests wait for `clock.pending(n)` (one discovery sleep per machine) and advance `ROUND`: the first round can run before the target is there.
- One `advance` wakes each discovery loop one time, so `IDLE_CLOSE + ROUND` gives one round on each node.
- "Nothing closed" needs proof that the round was done. The rounds channel holds one round, and `Task` takes a round only after it has done the one before it. So `rounds_done` advances `ROUND` two more times and waits for the sleeps: then the first round is done. In addition, the held find must come back `Ok` with one call to the service (a close would break it or send it again), and the connection-count watch of the other side must not change.

## Deviations from Plan

**1. [Rule 3 - Blocking] `cargo fmt` of `node.rs`**
- **Found during:** Task 2 checks.
- **Issue:** plan 14-02 left `node.rs` not formatted (import order of `ConnectedPoint` and `Protocol`, one long `tracing::info!` line). CI runs `cargo fmt --all -- --check`, so the branch would fail CI.
- **Fix:** `cargo fmt -p slicecache-net-libp2p`, in the Task 2 commit.
- **Commit:** 7cdcedb.

**2. [Design detail] `Lifetimes::used` does not make an entry.** The plan lists `used` without this rule. `on_call` calls `used` after `ask`, and an `ask` to a peer that is not connected returns at once with no request; without the rule, each such call would leave an entry that nothing removes. A use of a peer with no entry is not needed: `opened` sets the last use when its connection opens.

**3. [Test detail] The second part of the eviction test advances the idle time after the held find starts.** With the advance before the find, the find itself would be a use within 60 s, and the test would pass even if the in-flight rule were broken.

## Notes for the verifier

- `MIN_IDLE_FOR_EVICTION` is not exported; the eviction test uses `IDLE_CLOSE / 2` (more than 60 s, less than `IDLE_CLOSE`).
- The truth "a member with no dial-back address is not closed" is the `dial_back.contains_key` guard in `on_round` and in `Task::opened`, with no test. Today the guard cannot be false for a connected member, because `ConnectionEstablished` always calls `remember` before `opened`. It protects against a later change of that order.
- The rules apply only to members. Connections of machines that have not proved the group key are limited by the rules of today (`PROVE_WAIT`, `MAX_UNPROVEN`, the pending limits) and by the new hard limit.
- After an eviction, the closed peer is counted as open until its `ConnectionClosed` arrives. A second new connection in that time names the same peer again (a second close of it is harmless), so the cap can be over by one for a moment. It is a soft cap by design.
- An inbound request whose service task panics never ends its in-flight count, so that peer is not closed by these rules any more. A panic in the service is a bug of its own; the connection then works as before this plan.

## Threat Flags

None. No new network surface. T-14-08 (hard limit of 256, soft cap of 64) and T-14-09 (no close with a request in flight; no eviction of a peer used within 60 s) are in the code and in the tests.

## Self-Check: PASSED

- FOUND: crates/slicecache-net-libp2p/src/lifetimes.rs, crates/slicecache-net-libp2p/src/node.rs, crates/slicecache-net-libp2p/src/lib.rs, crates/slicecache-net-libp2p/tests/node.rs
- FOUND: 45a6d53, 7cdcedb (ancestors of HEAD)
