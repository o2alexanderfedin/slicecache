---
phase: 14-peer-fetch-path
plan: 06
subsystem: core
tags: [peer, copy, durability, serve-before-sync, PEER-01]

requires:
  - "14-05: each chunk of a copy is checked by its hash during the copy (local: verified read; fetched: one hash in push_chunk)"
provides:
  - "Engine::serve_copy: serves the copied Blob from its own root after one window, with the epoch checked before and after the open"
  - "copy_from_any gives Option<Blob>; get_from_peers serves it with no second index lookup"
  - "Engine::hit: one private Hit builder for find and serve_copy; find has no is_copy parameter"
  - "Immediate mode: commit_blob(.., Origin::Copy) checks the epoch, queues the submit and awaits it in a tokio task (warn + errors + 1 on a failure)"
  - "Engine::settled (#[doc(hidden)] test hook) over a watch count of background commits; the count goes down from a drop guard"
  - "MemStore test hooks: reopen_at_next_open, hold_chunk_reads, release_chunk_reads, chunk_read_started"
affects: [14-07, 14-08]

actuals:
  tokens: 6300     # chars/4 over the realized diff (25,123 chars)
  tasks: 2
  commits: 4      # git rev-list --count plan_head_before..plan_head_after: 2 task commits, the summary, a doc fix
plan_head_before: e3bebe4fa02464f8b6caa048d9d6227cf2138fd2
plan_head_after: bdeaafa96820dcf61693b2c523e0d8c5d831ca20

tech-stack:
  added: []
  patterns:
    - "A get serves the blob that it copied (its root), not the entry that the index has for the key at that time"
    - "Background work that tests must wait for is counted in a watch channel, and the count goes down in a Drop guard"
    - "A wall-clock guard in a test (unless_hung) is the only allowed tokio::time::timeout, with a local clippy allow"

key-files:
  created: []
  modified:
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/src/fetch.rs
    - crates/slicecache-core/src/mem.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache-core/tests/timings.rs
    - crates/slicecache-api/src/lib.rs
    - docs/durability.md

key-decisions:
  - "serve_copy checks the epoch again before it returns an error of the open: a reopen drops an unsynced blob, so the open gives Missing, and that must be a miss, not an error"
  - "The first-window read of serve_copy goes to the read stage of the tally; the peer stage stays the time of the copy"
  - "An immediate-mode copy uses the same epoch check as a lazy one before its commit is queued"
  - "No pending map for immediate copies: a second get of the key during the background commit copies again (reads and links only)"

requirements-completed: [PEER-01]

coverage:
  - id: D1
    description: "A peer copy is served from its own root after one window, not after a full read (lazy and immediate)"
    requirement: PEER-01
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_copy_is_served_without_a_full_read"
        status: pass
    human_judgment: false
  - id: D2
    description: "A reopen between the copy and the open of its root makes the get a miss, never a broken body (lazy and immediate)"
    requirement: PEER-01
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_copy_of_an_old_epoch_is_not_served"
        status: pass
    human_judgment: false
  - id: D3
    description: "In immediate mode a peer hit reaches the client while the sync of the copy is held; after the sync the entry is in the index"
    requirement: PEER-01
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#an_immediate_peer_copy_is_a_hit_before_its_sync"
        status: pass
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_lazy_peer_copy_is_a_hit_before_its_sync"
        status: pass
    human_judgment: false
  - id: D4
    description: "A failed background commit of a copy is a warn line and errors + 1, and writes no index entry"
    requirement: PEER-01
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/engine.rs#a_failed_background_commit_is_counted"
        status: pass
    human_judgment: false
  - id: D5
    description: "The peer stage of a get is the time of the copy (a held chunk read of the serving store), not of the local sync"
    requirement: PEER-01
    verification:
      - kind: integration
        ref: "crates/slicecache-core/tests/timings.rs#timings_a_get_that_a_peer_serves_has_its_copy_in_the_peer_stage"
        status: pass
    human_judgment: false

duration: 30min   # 02:37 UTC to about 03:07 UTC on 2026-12-30
completed: 2026-12-30
status: complete
---

# Phase 14 Plan 06: Serve a peer hit before the local sync Summary

**A peer copy is now served from the root that the copy wrote, after one window of reading, in both durability modes. In immediate mode the commit of a copy runs in a background task: the client gets the hit while the sync is still held. A failed background commit is a warning and adds 1 to `errors`. A client put still waits for its sync.**

## Performance

- Duration: about 30 min (02:37 UTC to about 03:07 UTC on 2026-12-30)
- Tasks: 2 of 2
- Files modified: 7

## Accomplishments

- `copy_from_any` gives the committed `Blob` (`Result<Option<Blob>>`). `get_from_peers` serves it with `Engine::serve_copy` and does no second index lookup, so the served root is the one that this get copied.
- `Engine::serve_copy` runs one `blocking` call: it checks the epoch, opens the root, checks the epoch again (also before it returns an error of the open), checks the length, and reads the first window. An epoch change is `Ok(None)`, a miss. Its doc comment says why no full read is needed, and why an immediate-mode copy may be served before it is in the pending map or the index.
- `find` and `serve_copy` build the `Hit` in one private function (`Engine::hit`). `find` lost its `is_copy` parameter (`get` is its only caller now).
- `commit_blob` with `Origin::Copy` in immediate mode: the epoch check that lazy mode does, then `submit` (the item is in the queue when it returns, so `stop` answers it), then a `tokio::spawn` task that awaits it. On success the space is marked stored. On an error: a warn line and `errors` + 1. `Origin::Put` still awaits its submit.
- `Engine::settled` waits for a `watch` count of background commits. The count goes up before the spawn and down in the `Drop` of a guard in the task, so an aborted task cannot hang `settled`.
- MemStore: `reopen_at_next_open` (the next `open` opens the store again first), and a gate on `read_chunk` (`hold_chunk_reads`, `release_chunk_reads`, `chunk_read_started`).
- `Stats::errors` doc names failed background commits of copies from peers. docs/durability.md, section "Other machines", tells the rule for a copy from a peer in both modes.

## Task Commits

1. **Task 1: serve a copy from its root after one window, with the epoch checked** - `a4f8901` (feat)
2. **Task 2: immediate mode commits a copy in the background; tests wait with settled()** - `832116b` (feat)
3. Summary - `fe15b83` (docs)
4. Doc fix: the `get_from_peers` doc says that the peer stage does not wait for the sync of a copy, and the warn line of a failed background commit no longer says "served" (an old-epoch copy is a miss) - `bdeaafa` (docs)

## Test-first results (red)

- `a_copy_is_served_without_a_full_read`: failed with `read before the body: 3145728` (the full read of `open_checked`).
- `a_copy_of_an_old_epoch_is_not_served`: first a compile error (`no method named reopen_at_next_open found for struct MemStore`); with the hook only, it failed with `left: Some(102400), right: None` (immediate mode: the durable copy was found through the index after the reopen).
- `an_immediate_peer_copy_is_a_hit_before_its_sync` and `a_failed_background_commit_is_counted`: first a compile error (`no method named settled`); with `settled` only, both failed after the 10 s guard with "the get waits for the sync".
- `timings_a_get_that_a_peer_serves_has_its_copy_in_the_peer_stage` (reworked): compile error (`no method named hold_chunk_reads`) until the gate was added.

## Verification

- `cargo test -p slicecache-api -p slicecache-core -p slicecache-store-slicefs`: all pass (core: 55 unit, 3 contract, 75 engine, 12 timings; slicefs: 10 unit, 13 collect, 1 engine, 6 folder, 8 reopen, 13 store).
- The core engine and timings targets ran 5 more times in a row: all pass.
- `cargo test -p slicecache --test peers`: 5 passed (two daemons, immediate mode as the harness pins it).
- `cargo clippy -p slicecache-api -p slicecache-core --all-targets --locked --no-deps -- -D warnings`: clean.
- `cargo fmt --all -- --check`: clean.

## Decisions Made

- `serve_copy` checks the epoch after the open also when the open failed. In lazy mode (and in immediate mode now) the blob has no sync yet, so a reopen drops it and the open gives `Missing`. Without this check that was an error (`errors` + 1, `Outcome::Error`) and not the miss that the plan asks for.
- The time of the first-window read of `serve_copy` goes to the `read` stage. The `peer` stage stays the time of the copy and its commit call.
- The epoch-check error of a copy keeps the text "the store was opened again during the put"; it is a miss of the get, as before.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `tokio::time::timeout` is a disallowed method (clippy.toml)**
- **Found during:** Task 2 (clippy with -D warnings)
- **Issue:** The plan allows a wall-clock `tokio::time::timeout` guard in tests, but the workspace `clippy.toml` bans the method.
- **Fix:** One test helper `unless_hung` with a local `#[allow(clippy::disallowed_methods)]` and a comment that it is only a guard. Both new immediate-mode tests use it. When the guard ends the get, `a_failed_background_commit_is_counted` releases the held syncs first, so a red run fails and does not hang the end of the runtime.
- **Files modified:** crates/slicecache-core/tests/engine.rs
- **Commit:** 832116b

**2. [Rule 2 - Correctness] `serve_copy` checks the epoch before it returns an open error**
- **Found during:** Task 1
- **Issue:** The plan order (epoch, open, length, epoch) with a plain `?` after the open makes a reopen that dropped the unsynced blob an error, not a miss.
- **Fix:** The second epoch check runs before the result of the open is used.
- **Files modified:** crates/slicecache-core/src/engine.rs
- **Commit:** a4f8901

### Notes

- The required safety comment of 5a (the words "pending map or the index") went in with Task 1, because `serve_copy` came in Task 1. It is true from Task 2 on, when an immediate copy is served before its commit.
- `a_damaged_entry_comes_again_from_a_peer` now also checks, after `settled()`, that the next get is a local hit with no new find.
- The daemon tests (`crates/slicecache/tests`) run in immediate mode (the harness pins it). Checked: `peers.rs`, `sccache.rs` and `cpp_faults.rs` get each key one time on the second machine and read no index entry right after the get; `timings.rs`, `stats.rs` and `ccache.rs` have no get on a second machine. They need no change.

## Known Stubs

None.

## Threat Flags

None. No new network surface; T-14-13 to T-14-15 are covered by the tests above, and no package or Cargo.lock change (T-14-SC).

## Self-Check: PASSED
