---
phase: 13-local-direct-mode
plan: 03
subsystem: peer-exchange
status: complete
tags: [direct-mode, peers, composition-root, namespace]

requires:
  - phase: 13-local-direct-mode
    plan: 01
    provides: "DIRECT_NAMESPACE (sccache-direct) in slicecache-sccache"
provides:
  - "LocalDirect in daemon.rs: the PeerLookup of the engine and the PeerService of the node; sccache-direct is never asked of peers and never offered to them (D-23)"
  - "Two-daemon test direct_entries_stay_local, with a positive control in the namespace test"
affects: [13-04, 13-05, 13-06, 13-07, 13-08, 13-09, 13-10, 13-11, 17]

actuals:
  tokens: 2890
  tasks: 2
  commits: 3
plan_head_before: 5f59a4040e252066a4229b23889b9e5663980ac2
plan_head_after: f690c74c08af74834e82d9d570ec968d672bfa83

tech-stack:
  added: []
  patterns:
    - "A namespace filter as a wrapper at the composition root: one owned value implements both PeerLookup and PeerService; the engine owns it, it keeps a Weak of the engine (OnceLock<Weak<dyn PeerService>>, set once after Engine::start)"

key-files:
  created: []
  modified:
    - crates/slicecache/src/daemon.rs
    - crates/slicecache/tests/peers.rs

key-decisions:
  - "The engine's Weak is in a OnceLock (set once) and not in a Mutex<Option<..>>: no lock is held across an await, and a second set is a warn line"
  - "The two-daemon test compares B's bytes_received before and after the get, and not with 0: the group proofs (Hello) are counted as received bytes, so the count is above 0 after pair(). The before value is read after pair() and after A's puts and get, so the handshake frames have landed"
  - "chunks() is not filtered by namespace: chunk ids are content hashes, and a peer learns them only from an offer, which is never given for sccache-direct"

requirements-completed: [DIR-01]

coverage:
  - id: L1
    description: "Two daemons of one group: a direct entry only on A is a miss on B, B receives no bytes for it; an entry of the namespace test still comes from A"
    requirement: DIR-01
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/peers.rs#direct_entries_stay_local"
        status: pass
  - id: L2
    description: "No peer candidates for sccache-direct; the inner lookup's peers for other namespaces"
    requirement: DIR-01
    verification:
      - kind: unit
        ref: "crates/slicecache/src/daemon.rs#the_direct_namespace_has_no_peer_candidates"
        status: pass
  - id: L3
    description: "No offer for sccache-direct; the engine's offer and chunks for others"
    requirement: DIR-01
    verification:
      - kind: unit
        ref: "crates/slicecache/src/daemon.rs#the_direct_namespace_is_never_offered"
        status: pass
  - id: L4
    description: "A dropped or unset engine gives a miss and no chunks, never a panic"
    requirement: DIR-01
    verification:
      - kind: unit
        ref: "crates/slicecache/src/daemon.rs#a_dropped_engine_offers_nothing"
        status: pass

duration: 30min
completed: 2026-12-29
---

# Phase 13 Plan 03: Direct entries stay local Summary

**A wrapper `LocalDirect` at the composition root keeps the namespace `sccache-direct` on the machine that made it: a local miss of a direct key asks no peer, and the node offers no direct entry to a peer. Other namespaces go to peers as before. slicecache-core does not change.**

## Performance

- **Started:** 2026-12-29T02:44Z
- **Completed:** 2026-12-29T03:14Z
- **Tasks:** 2 of 2
- **Files modified:** 2

## Accomplishments

- `daemon.rs` has `LocalDirect`. It holds the inner lookup (`AskAllPeers`) and a `OnceLock<Weak<dyn PeerService>>` of the engine.
  - `candidates`: an empty list for a key of `DIRECT_NAMESPACE`, else the inner lookup.
  - `offer`: `Ok(None)` for a key of `DIRECT_NAMESPACE`, or when the engine is not set or gone; else the engine's offer.
  - `chunks`: the engine's chunks, or an empty list when the engine is not set or gone.
- `daemon::engine` makes one `Arc<LocalDirect>`. It is `Parts.peers`, so the engine owns it. After `Engine::start` it gets a Weak of the engine (always, also with no network). `node.serve` gets a Weak of the same wrapper, not of the engine. The doc comment says why there is no cycle.
- `tests/peers.rs` has `put_in` and `get_in` (a namespace argument, temp files in the sandbox) and `direct_entries_stay_local`.
- Three unit tests of the wrapper are in a new tests module of daemon.rs, with fakes `OnePeer` and `OffersAll`.

## Task Commits

1. `8f30be6` test(13-03): add a failing two-daemon test: direct entries stay local (RED)
2. `499a116` feat(13-03): keep the namespace sccache-direct local to the machine (GREEN, Task 1)
3. `f690c74` test(13-03): unit tests of the LocalDirect wrapper (Task 2)

## TDD Gate Compliance (red results)

| Test | Red command | Red result (actual) | Semantic assessment |
|------|-------------|---------------------|---------------------|
| `direct_entries_stay_local` | `cargo test -p slicecache --test peers direct_entries_stay_local` at `5f59a40` plus the test | FAILED: `panicked at crates/slicecache/tests/peers.rs:186:5: B got the direct entry from A` | Valid red: A's put and own get passed; B's get of `k1` in `sccache-direct` was a hit from A |
| `the_direct_namespace_has_no_peer_candidates`, `the_direct_namespace_is_never_offered`, `a_dropped_engine_offers_nothing` | `cargo test -p slicecache --lib daemon` | ok (3 passed) | Guards: Task 1 made the wrapper, so they pass at once. Each doc comment names the change that makes it fail (the namespace check removed, the engine not asked, a panic on a Weak that does not upgrade) |

The two-daemon test passes with B's lookup rule alone, because B never asks. The offer rule (A side) has only the unit test `the_direct_namespace_is_never_offered`. That `node.serve` gets the wrapper and not the engine was checked in the diff by eye (`let service: Arc<dyn PeerService> = local;`).

## Test results

- `cargo test -p slicecache --test peers`: 5 passed, 0 failed (includes `direct_entries_stay_local`).
- `cargo test -p slicecache --lib daemon`: 3 passed.
- `cargo clippy -p slicecache --all-targets -- -D warnings`: exit 0.
- `cargo fmt --all --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0. The 11 old warnings of the fork (sccache lib) are printed as before; none are in files of this plan.
- `cargo test --workspace` at `f690c74`: exit 0, 696 passed, 0 failed, 1 ignored (the old `#[ignore]` in slicecache-net-libp2p tests/node.rs).
- Acceptance greps: `fn direct_entries_stay_local` in peers.rs = 1; `DIRECT_NAMESPACE` in daemon.rs = 5; `fn the_direct_namespace_is_never_offered` = 1; `fn the_direct_namespace_has_no_peer_candidates` = 1; `git diff --quiet origin/feature/phase-13-local-direct-mode -- crates/slicecache-core` exits 0.

## Decisions Made

See `key-decisions` above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the plan's test] `bytes_received` is not 0 after `pair()`**
- **Found during:** Task 1, first green run
- **Issue:** The plan says B's `bytes_received` stays 0. With the wrapper, the test failed on that assertion: the counter of the libp2p node (`wire::Pipe::read`) counts every frame, also the Hello proofs of the group that each daemon reads before it counts the other as a peer.
- **Fix:** The test reads `bytes_received` after `pair()` and before the get, and asserts that it is the same after the get. It also asserts `bytes_served_peers` is 0. `before` is read after `pair()` (both daemons count one peer, so a proof was read on each side) and after A's two puts and A's own get, so the handshake frames have landed. This is weaker than a proof that no Hello is still in flight: both daemons dial each other, and a Hello goes out on each new connection while the peer is not yet a member. The positive control asserts the count goes above the before value.
- **Files modified:** crates/slicecache/tests/peers.rs
- **Commit:** 499a116 (the test comment was corrected in a later commit)

**2. [Discretion] `OnceLock` in place of `Mutex<Option<Weak<..>>>`**
- The plan gives a Mutex as an example. A `OnceLock` matches "set once" and holds no lock across an await.

---

**Total deviations:** 1 auto-fixed (test assertion), 1 discretion choice. **Impact:** none on scope.

## Issues Encountered

None besides the deviation above.

## Known Stubs

None.

## Next Phase Readiness

- Direct entries stay local, so a group-key setup with `direct_mode` on is safe for the later plans of phase 13. Sharing of direct entries is phase 17 (PEER-04): it replaces or changes `LocalDirect`.

## Self-Check: PASSED

- Files: crates/slicecache/src/daemon.rs, crates/slicecache/tests/peers.rs and this SUMMARY are present.
- Commits 8f30be6, 499a116 and f690c74 are ancestors of HEAD.
- All five acceptance checks give the expected values.
