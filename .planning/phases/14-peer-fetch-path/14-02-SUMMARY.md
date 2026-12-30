---
phase: 14-peer-fetch-path
plan: 02
subsystem: network
tags: [libp2p, ping, request-response, connections]
status: complete
requires: []
provides:
  - "ping on each connection; a ping timeout or I/O error closes the connection, an unknown ping protocol does not"
  - "Node::connections test hook (number of open connections)"
  - "dial-back address book and dormant members in Task; dial on demand with send_request_with_addresses"
  - "one retry of a request whose connection closed"
affects: [14-04]
actuals:
  tokens: 5545
  tasks: 2
  commits: 2
plan_head_before: b6762007b333673b0c3ba2e1b6a40d8e1d174cb4
plan_head_after: 8a0928426377c4a46d69cf7ccabfbd7e6f794c29
tech-stack:
  added: ["libp2p-ping 0.48.0 (direct dependency)"]
  patterns:
    - "A member with no connection stays a member (dormant); the next ask dials it"
    - "Test hooks are watch channels that a test waits on, never a sleep"
key-files:
  created: []
  modified:
    - crates/slicecache-net-libp2p/Cargo.toml
    - Cargo.lock
    - crates/slicecache-net-libp2p/src/node.rs
    - crates/slicecache-net-libp2p/tests/node.rs
key-decisions:
  - "libp2p-ping is a direct dependency, not the libp2p feature ping (owner decision 'direct'): the feature adds four lock-only packages through the weak feature libp2p-metrics?/ping"
  - "A stranger is removed from the members at once (stranger() calls forget), so it never stays as a dormant member"
  - "The connection count goes down after the member change of a close, so a test that sees count 0 also sees the member state"
requirements-completed: [PEER-03]
completed: 2026-12-29
---

# Phase 14 Plan 02: Keep connections, ping, dial on demand Summary

A ping (15 s interval, 10 s timeout) now runs on each connection and closes a dead one. A member whose connection closed stays a member (dormant), and the next find or fetch dials it with its known addresses. A failed dial removes it. A request whose connection closed is sent one more time.

## Tasks

| Task | Commit | What |
|------|--------|------|
| 1 | d97c5b6 | `libp2p-ping` 0.48 dependency, `Behaviour::ping`, the close rule `ping_closes`, `Node::connections`, test `one_connection_carries_requests_both_ways` |
| 2 | 8a09284 | `dial_back` address book, `dormant` set, `Task::ask` (dial on demand with `send_request_with_addresses`), one retry on `OutboundFailure::ConnectionClosed`, removal on `OutboundFailure::DialFailure`, rounds skip dormant members, `stranger()` forgets the peer; tests `a_member_that_cannot_be_dialed_again_is_removed` and the changed restart test |

## Red results (test first)

- `a_ping_timeout_or_error_closes_and_an_unknown_ping_does_not`: compile error (`ping` and `ping_closes` not found).
- `one_connection_carries_requests_both_ways`: compile error (no method `connections` on `Node`).
- `a_member_that_cannot_be_dialed_again_is_removed`: first run passed at the Task 1 state. The cause was a race: the connection count went to 0 before the member was removed in the same handler, so the test sometimes read the members before the removal. The count now goes down after the member change. After that change the test failed every time (`left: []`, `right: [PeerId(..)]`), which is the expected red.
- `a_peer_that_restarts_is_connected_again_and_has_the_same_id` (changed): failed (`left: 1`, `right: 0`). The old code removed A and the next round dialed it again.

## Cargo.lock diff

Only one new package: `libp2p-ping` 0.48.0, which `slicecache-net-libp2p` uses (17 added lines). `cargo fetch` after the Cargo.toml change also rewrote some `windows-sys`/`getrandom` dependency lines of packages that were already in the lock. I did not keep that rewrite: I added the `libp2p-ping` entry to the original lock by hand, and `cargo metadata --locked` accepts it. libp2p 0.57.1 resolves the same `libp2p-ping` 0.48.0 internally, so there is one copy in the graph.

## Test results

- `cargo test -p slicecache-net-libp2p`: lib 6 passed; `tests/node.rs` 13 passed, 1 ignored (mDNS, needs multicast); doc tests 0.
- `cargo test -p slicecache --test peers`: 5 passed (this includes `a_daemon_goes_on_when_its_peer_is_killed_and_finds_it_again`).
- `cargo clippy -p slicecache-net-libp2p --all-targets --locked --no-deps -- -D warnings`: clean.

## Deviations from Plan

**1. [Owner decision] `libp2p-ping` as a direct dependency, not the libp2p feature `ping`**
- **Found during:** Task 1, step 1 (the Cargo.lock check).
- **Issue:** the libp2p feature `ping` is `["dep:libp2p-ping", "libp2p-metrics?/ping"]`. The weak feature puts four packages into Cargo.lock: `libp2p-metrics` 0.18.0, `prometheus-client` 0.25.2, `prometheus-client-derive-encode` 0.5.1 and `dtoa` 1.0.11. Nothing compiles them (`cargo tree --target all -e all -i` prints nothing), but the plan says to stop if the lock gets any package other than `libp2p-ping`. I stopped and returned a checkpoint.
- **Fix (owner decision "direct"):** `libp2p-ping = "0.48"` in `crates/slicecache-net-libp2p/Cargo.toml`, and `libp2p_ping` in the code. The acceptance check `grep -c '"ping"' Cargo.toml == 1` is replaced by `grep -c 'libp2p-ping' crates/slicecache-net-libp2p/Cargo.toml == 1` (result: 1).
- **Commit:** d97c5b6.

**2. [Rule 1 - Bug in the test seam] Connection count order**
- **Found during:** Task 2 red run.
- **Issue:** see "Red results". The test seam could show count 0 before the member state was final.
- **Fix:** in the `ConnectionClosed` arm, the count goes down after the member change.
- **Commit:** 8a09284.

**3. `stranger()` removes the peer from the members and the address book** (owner note). Without this, a member with a bad proof would have stayed dormant and been dialed on demand (T-14-04).

## Notes for the verifier

- No test shows the retry on `OutboundFailure::ConnectionClosed`: on loopback, there is no reliable way to make a request race a close. The order it depends on was read in the libp2p-swarm 0.48.0 source. For `PoolEvent::ConnectionClosed`, the swarm calls `on_swarm_event` (request-response queues the `OutboundFailure` in its own events) and puts `SwarmEvent::ConnectionClosed` in `pending_swarm_events`. `Swarm::poll_next_event` takes `pending_swarm_events` before it polls the behaviour. So `on_event` marks the member dormant before the failure arrives, and the retry dials.
- `slicecache stats` "connected" (the `peers` number) now also counts dormant members, because `Transport::connected` names them by design (the ask dials them). Plan 14-04 and the two-machine check of 14-08 should read it as "members", not "open connections".
- The ping close is tested only as a pure rule (`ping_closes`). A real dead TCP connection needs a real ping interval to find it. RESEARCH Q7 allows this.

## Threat Flags

None. The new dial-back addresses come only from connections and targets. A dial on demand is by peer id (Noise checks the key), and each request still carries the group proof.

## Self-Check: PASSED

- FOUND: crates/slicecache-net-libp2p/src/node.rs, crates/slicecache-net-libp2p/tests/node.rs, crates/slicecache-net-libp2p/Cargo.toml, Cargo.lock
- FOUND: d97c5b6, 8a09284 (ancestors of HEAD)
