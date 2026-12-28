---
phase: 12-lazy-durability
reviewed: 2026-12-28T18:34:38Z
depth: standard
files_reviewed: 32
files_reviewed_list:
  - crates/slicecache-api/src/lib.rs
  - crates/slicecache-core/src/commit.rs
  - crates/slicecache-core/src/engine.rs
  - crates/slicecache-core/src/evict.rs
  - crates/slicecache-core/src/fetch.rs
  - crates/slicecache-core/src/lib.rs
  - crates/slicecache-core/src/mem.rs
  - crates/slicecache-store-slicefs/src/folder.rs
  - crates/slicecache-store-slicefs/src/lib.rs
  - crates/slicecache-store-slicefs/tests/store.rs
  - crates/slicecache/src/compiler_version.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/cpp_paths.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/pending_log.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/src/setup.rs
  - crates/slicecache/tests/ccache_faults.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/common/mod.rs
  - crates/slicecache/tests/durability.rs
  - crates/slicecache/tests/help.rs
  - crates/slicecache/tests/sccache.rs
  - docs/durability.md
  - docs/setup.md
  - scripts/measure/lazy-miss.py
  - scripts/measure/lib.sh
  - scripts/measure/cmake-front.sh
  - scripts/measure/rust-matrix.sh
  - README.md
findings:
  critical: 0
  warning: 3
  info: 4
  total: 7
  necessity: 0
status: issues_found
---

# Phase 12: Code Review Report

**Reviewed:** 2026-12-28T18:34:38Z
**Depth:** standard
**Files Reviewed:** 32
**Status:** issues_found

## Summary

Scope: `git diff origin/develop...HEAD -- crates scripts docs README.md` on `feature/phase-12-lazy-durability` (HEAD f8123b5). This covers plans 12-01 to 12-07, the quick task `20261227-settings-help-config`, and the merged fixes of `timings-and-put-stall-under-load`.

I traced these paths across files:
- the lazy pending map: `submit_lazy`, `commit_batch`, `finish`, `give_up` and `commit_now`;
- the read before the sync: `Engine::find` reads the pending map first, and then the index;
- the drain at a stop: `GroupCommit::stop`, `run_lazy` with its close and drain, the `Drop for Engine` on the sccache path, and the order of the daemon `serve`;
- the pending log: the order of append and rewrite, and the lock order `writes` > `rewrites` > `files` > `slots`;
- the loss count at the start (`lost_at_start`);
- the setting order flag > env > file > default;
- the `--help` coverage test.

I found no Critical issue. The order data, sync, index entry holds in both modes. A read before the sync always goes through the BLAKE3 check (`open_checked`). The stop closes the queue, drains it, and then runs the last batch. The locks have one order, so I found no deadlock: `Held::drop` takes only the room lock, and the room never takes `writes`. Precedence and `--help` coverage are correct.

There are three Warnings:
- Lazy mode acknowledges a put that is already lost. This happens when the put started before a collection and ended after it. Immediate mode refuses such a put.
- A put that waits at the back-pressure limit gets no answer while the batches keep failing. Immediate mode returns the error at once.
- A peer copy that replaces a pending client put of the same key can make the loss of that client put go uncounted.

For `--help` coverage, I compared the Settings table of docs/setup.md with `ConfigArgs` and `NO_FLAG` in config.rs, and with the test `tests/help.rs`. They name the same settings, keys and defaults.

I did not report the ratified rules as bugs. These are: the older entry of an overwritten key, the losses at fault reopens, SIGTERM to the sccache server, the lower bound after a power loss, and the documented over-counts.

Not read in full (only listed in the diff stat): `docs/cpp.md`, `docs/measurements/*.md`, `scripts/measure/fsync-bench.py`, `crates/slicecache-core/tests/*.rs`, `crates/slicecache/tests/{ccache,config,cpp,setup,share_target,stats,timings}.rs`, and the store tests `engine.rs` and `reopen.rs`. These files are not in `files_reviewed_list`. Of docs/setup.md I read only the Settings section, and of lazy-miss.py lines 1-60 and 120-200.

## Fix Status

Fixed on 2026-12-28 on top of 61cb777, one commit per finding. Each WR fix has a test that failed before the fix. All seven findings are fixed. WR-01 to WR-03 change logic, so they are marked "requires human verification".

| Finding | Status | Commit |
|---|---|---|
| WR-01 | fixed: requires human verification | 9099c66 |
| WR-02 | fixed: requires human verification | 36644a3 |
| WR-03 | fixed: requires human verification | 110b891 |
| IN-01 | fixed | bb8484d |
| IN-02 | fixed (docs) | f71e61a |
| IN-03 | fixed (docs) | a32f9f3 |
| IN-04 | fixed | 9840a4a |

Checks (in this worktree, with a private target folder): `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean. `cargo test --workspace --no-fail-fast` on the final commit: 676 passed, 0 failed (load 77 to 190). A first full run, before the `epoch` read moved into `blocking`, at load 470 to 830: 673 passed, 3 failed. These were sccache.rs `a_killed_server_does_not_stop_a_build` (`kill -9 $(lsof -t daemon.sock)` found no PID), setup.rs `a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects` ("no slicecache daemon listens") and timings.rs `timings_the_sccache_server_writes_a_line_per_get` (`sccache --start-server` failed). All three fail before the code that these fixes change runs. They passed in the second run. The same kinds of failure under load are open in `.planning/debug/sccache-idle-and-self-wrap.md` and `setup-tests-under-load.md`. Their root cause is not found yet.

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: A lazy put that started before a collection is acknowledged, but it is already lost

**Fix status:** fixed: requires human verification (commit 9099c66). The store trait has `epoch()` (MemStore, SliceStore and the test store `SlowToFail`). In lazy mode, `commit_blob` refuses a put when the epoch of its blob is not the epoch of the store, before the ack, for a client put and for a copy. It reads the epoch in `blocking`, because a reopen of `SliceStore` holds the lock of the current handle for the whole open. `find` reads the index when a pending slot gives `Missing`: an older entry is then a hit, and when the index has no entry the get stays an error as before. The text in commit.rs and durability.md now names the remaining short window. Tests that failed before the fix: `a_lazy_put_that_is_open_across_a_reopen_is_refused` (the put gave `Ok(())`) and `a_lost_pending_put_falls_back_to_the_older_index_entry` (the get gave `None`), in crates/slicecache-core/tests/engine.rs.

**File:** `crates/slicecache-core/src/engine.rs:339-350`, `crates/slicecache-core/src/commit.rs:367-401`, `crates/slicecache-store-slicefs/src/lib.rs:232-237,426-436`, `crates/slicecache-core/src/commit.rs:31-33`, `docs/durability.md:59`

**Issue:** `SliceStore::begin` keeps the handle that was current when the put started (`handle: self.writable()?`). `finish` returns that handle's epoch. Suppose a put starts, and then `begin_collect` makes a new epoch before the put ends. A large body or a slow client makes this likely. Then the blob has the old epoch, and no later sync can make it durable.
- In immediate mode, `commit()` filters by epoch, and the client gets `Err(reopened())`. The put is not acknowledged.
- In lazy mode, `commit_blob` calls `submit_lazy`, which inserts the slot without an epoch check and returns `Ok`. The client gets an ack for a put that is lost already.

Failure scenario:
1. A 200 MB put streams for 3 s, and the evictor collects in that time.
2. The put is acknowledged.
3. Each get of the key until the next batch goes the pending-first path in `find` (engine.rs:207-226). `open_checked` on the new handle gives `Missing`, `find` returns `Err`, and `get` logs a warning and counts an error.
4. The get never looks at the index. An older acknowledged entry of the same key is in the index, but the get hides it.
5. The next batch counts the put in `lost_puts`.

The result is always a miss, never wrong bytes, so DUR-03 holds. But this loss is not caused by a crash or a fault. The docs (durability.md:59, commit.rs:31-33) say that only a put that "ends its data in the short time between this sync and the start of the collection" is lost. In fact, every put that is open across `begin_collect` is lost.

**Fix:** Refuse before the ack, as immediate mode does. Add an epoch query to the store trait, and check it in `commit_blob` before `submit_lazy`:
```rust
// slicecache-api ChunkStore
fn epoch(&self) -> u64;

// engine.rs, lazy branch of commit_blob
if blob.epoch != self.parts.store.epoch() {
    return Err(Error::Unavailable("the store was opened again during the put".into()));
}
```
A reopen after this check is still the documented short window. Also make `find` fall back to `index.get` when a pending slot gives `Missing`. Then an older acknowledged entry is still a hit. Then fix the text in durability.md:59 and commit.rs:31-33.

### WR-02: A put that waits at the back-pressure limit hangs while batches keep failing

**Fix status:** fixed: requires human verification (commit 36644a3). `commit_batch` answers the waiters of the slots of the failed batch (same key and sequence number) with the error of the sync or of the index write. The slots stay, so a later batch commits them. Because this is in `commit_batch`, it applies to the loop, to `commit_now` and to the commit before a collection. When the blocking task of a batch fails, the loop answers all waiters. The docs (commit.rs, durability.md) say this, and list the new over-count case: a put that got the error keeps its slot. Tests that failed before the fix: `a_put_that_waits_gets_the_error_of_a_failed_sync`, `a_put_that_waits_gets_the_error_of_a_failed_index_write` and `a_failed_commit_now_answers_the_puts_that_wait` (each waiter gave `None`), in commit.rs.

**File:** `crates/slicecache-core/src/commit.rs:381,396-398,420,660-663,686-690`, `docs/durability.md:22`

**Issue:** When 4 × `sync_max_pending` puts are pending, `submit_lazy` pushes the answer of the put onto its slot and waits (line 420). Only `finish` (after a good index write or a lost epoch) and `give_up` (at the stop) answer the waiters.
- When `store.sync()` fails (line 662) or `index.put_many` fails (line 689), `commit_batch` returns with an empty `Done`. The slots and their waiters stay.
- The loop tries again one interval later.

A failed sync makes the store open again, so the next batch ends it. But some faults do not end:
- The reopen itself fails (`writable()` gives `Err` each time).
- The index write fails each time. Example: redb on a full disk. A cache disk can be full.

In these cases every waiter waits until the daemon stops. Every new put after the limit also waits. The daemon side has no put timeout: `put_entry` in `crates/slicecache/src/http.rs:184-191` and the CRSH server have none. So `slicecache put` hangs. A ccache helper ends the wait only with its own client limit, and then it gets an error, not the real fault. In the sccache server, `LateCache` ends the put after `PUT_LIMIT`.

The docs say that such a put waits "as in immediate mode" (durability.md:22, commit.rs:366). This is not true: in immediate mode, each put gets the sync or index error at once.

**Fix:** In `run_lazy` and `commit_now`, when a batch returns `Err`, answer the waiters of the slots in the failed batch with that error. Keep the slots, so the next batch still commits them. A put that got an error and is committed later does no harm: it is the same key and the same bytes.
```rust
fn fail_waiters(lazy: &Lazy, e: &Error) {
    for slot in lazy.slots().map.values_mut() {
        for w in slot.waiters.drain(..) { let _ = w.send(Err(e.clone())); }
    }
}
```
Alternative: put a time limit on the wait in `submit_lazy`, and return `Err` when it ends.

### WR-03: A peer copy that replaces a pending client put can make that put's loss uncounted

**Fix status:** fixed: requires human verification (commit 110b891). The review fix as written: a slot that replaces a client put keeps `Origin::Put`. Test that failed before the fix: `a_copy_that_replaces_a_pending_client_put_keeps_its_count` (the log was empty after the failed batch); it also checks `lost_puts == 1` after a reopen.

**File:** `crates/slicecache-core/src/commit.rs:383-395`, `crates/slicecache-core/src/commit.rs:210-222,699-705,725-731`

**Issue:** `submit_lazy` gives the new slot its own `origin`. Suppose a get misses and starts a copy from a peer. While the copy runs, a client put of the same key is acknowledged (`Origin::Put`, with a log line). Then the copy replaces that slot with `Origin::Copy`.

When a batch then commits the copy slot, the key is a hit, and nothing is lost. But the loss of the client put has no count in these cases:
- A rewrite of the log runs while the copy slot is still not committed: after a failed batch, or when the copy lands between the batch snapshot and the log snapshot. `rewrite_log` keeps only `Put` slots, so the record of the client put goes out of the log. A SIGKILL after that loses the put, and the next start does not count it.
- The copy slot is lost at a reopen, or in `give_up` at a stop. `finish` and `give_up` count only `Origin::Put`.

The key is then a miss, or the peer gives it again. But the docs say "No acknowledged put is lost without a count, except in the lower-bound cases above" (durability.md:110), and the task names a lost count as a correctness bug.

**Fix:** When the replaced slot was a client put, keep `Origin::Put`:
```rust
if let Some(older) = older.as_mut() {
    slot.waiters.append(&mut older.waiters);
    if older.origin == Origin::Put {
        slot.origin = Origin::Put;
    }
}
```
Then add a unit test: a pending client put, a copy of the same key, a failed batch, and then a check that `log.read()` still has the key.

## Info

### IN-01: The read of the pending log stops at 16 MiB with no warning, and the log can grow without a limit

**Fix status:** fixed (commit bb8484d). `FilePendingLog` keeps the size of the file at the path. An append that would make it larger than 16 MiB is refused (the engine counts it in `errors`), and a good rewrite makes room again. A read of a larger file logs a warning. Tests: `pending_log_an_append_over_the_limit_is_refused`, `pending_log_the_limit_counts_an_old_file`, `pending_log_a_file_over_the_limit_is_cut`. durability.md names the limit in the lower-bound list.

**File:** `crates/slicecache/src/pending_log.rs:18,152`, `crates/slicecache-core/src/commit.rs:224-227`

**Issue:** Only a good rewrite makes the log smaller. Suppose each rewrite fails: the `.new` file cannot be made, or the rename fails each time. Then appends go on, and the file grows with no limit. A large `sync_max_pending` (the tests use 100000, so up to 400000 records) can also pass 16 MiB. `read` then cuts the file at 16 MiB with no message. The records after that point are not counted. The "last root of each key" can also be an older root, which gives a count that is too high. Each failed rewrite counts in `errors`, but the cut is silent.

**Fix:** Log a warning when `bytes.len() as u64 == MAX_FILE`. Also limit the growth, for example: when the file is larger than a limit, skip the append and count an error.

### IN-02: The loss count counts keys, not puts, but the docs say "puts"

**Fix status:** fixed (commit f71e61a). The docs now say what is true: `lost_puts` counts keys whose newest acknowledged lazy put was lost, not each put (docs/durability.md, `Stats::lost_puts`, `GroupCommit::lost_puts`). The code is unchanged.

**File:** `crates/slicecache/src/pending_log.rs:166-187`, `crates/slicecache-core/src/commit.rs:391-400`, `docs/durability.md:106-110`

**Issue:**
- `parse` keeps only the last root of each key.
- `submit_lazy` drops the older slot of the same key with no count.

So two acknowledged lazy puts of one key that a SIGKILL loses give `lost_puts` 1. Also, an older pending put that a newer one replaced is never counted, even when the newer one is lost too. This matches the ratified rule [Overwritten key] for reads, but the counter text says it counts "acknowledged puts".

**Fix:** Write in docs/durability.md that `lost_puts` counts the keys whose newest acknowledged lazy put was lost.

### IN-03: CONTEXT and DUR-04 still say "default per OS from measured numbers", but the code uses lazy on every OS

**Fix status:** fixed (commit a32f9f3). DUR-04 in REQUIREMENTS.md and 12-CONTEXT (phase boundary, the owner decision, [Default per OS] and [Linux default]) now say `lazy` on every OS by the owner decision of 2026-12-27, with the measured times as the reason. 12-07-SUMMARY is a record of that plan and was not changed.

**File:** `crates/slicecache/src/config.rs:30-35`, `.planning/phases/12-lazy-durability/12-CONTEXT.md` (owner decision 2026-12-27), `.planning/REQUIREMENTS.md:25`

**Issue:** The owner asked for "lazy on every OS" in quick task `20261227-settings-help-config` (PLAN.md line 28), and commit 089f08e made it so. So the code follows the owner. But 12-CONTEXT still says "other systems stay `immediate`", 12-07-SUMMARY still describes `default_durability(os)`, and DUR-04 says "the default per OS is set from measured numbers". FreeBSD and other systems now get lazy with no measured number. The test `the_linux_default_follows_the_measurement` checks two doc lines against one constant, so the "per OS" lines no longer decide anything.

**Fix:** Change the text of DUR-04 and 12-CONTEXT to match the owner decision: lazy everywhere, with the measured medians as the reason. Or keep the two doc lines and say that they are only for information.

### IN-04: Dead code: `NoFlag::key` is never `None`

**Fix status:** fixed (commit 9840a4a). `NoFlag::key` is a `&'static str`. The `None` branch and `no_file_key` are removed. `NO_FILE_KEY` is `#[cfg(test)]`, and the test checks that the key of each `NO_FLAG` row is the name of its setting.

**File:** `crates/slicecache/src/config.rs:217,273-275,296-299`

**Issue:** The three `NO_FLAG` rows set `key: Some(..)`, so the branch `None => format!("none, because {}", no_file_key(..))` and the function `no_file_key` never run in `settings_help`. The one entry of `NO_FILE_KEY` (`SLICECACHE_CONFIG`) has a flag, so it is never a `NoFlag` row. No row can reach the `None` branch. If a row reached it, `no_file_key` would give `""` for a name that is not in the list, and the help would say "none, because ]".

**Fix:** Make `key: &'static str`, and remove the `None` branch and `no_file_key` from `settings_help`. The tests can keep `NO_FILE_KEY`. Or keep the `Option`, but make `no_file_key` panic in a test when a name is missing.

---

_Reviewed: 2026-12-28T18:34:38Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
