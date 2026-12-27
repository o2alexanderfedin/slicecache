# Phase 12: Lazy Durability - Research

**Researched:** 2026-12-26
**Domain:** write-behind put path in a Rust cache (group commit, pending map, crash behaviour of SliceFS packs)
**Confidence:** HIGH for the code facts (all read this session); MEDIUM for the defaults (numbers are assumed until Linux is measured)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

**Owner decisions (from milestone setup, 2026-12-25)**
- CORE-05 is relaxed for the index under SIGKILL: an acknowledged put can lose its index entry and is then a miss. A graceful stop still syncs everything (option B of research decision 4)
- redb `Durability::None` is not used for acknowledged puts

**Decided autonomously**
- [Design] Q: "How is the ack moved before the sync?" -> Selected: "design A of the research: the put is acknowledged after its last byte is in the store; the group commit keeps the order data, sync, index entry; only the reply moves earlier" — keeps the existing invariant that an index entry never points to data that is not durable
- [Reads before sync] Q: "How is a new entry a hit before its index entry exists?" -> Selected: "an in-memory pending map from entry key to root, owned by the engine and injected (no static); a get checks the index, then the pending map; the map entry is removed after the index write" — SliceFS serves blobs from open packs before the sync (checked in research), so no SliceFS change is needed for reads in the same handle
- [Sync trigger] Q: "When does a lazy batch sync?" -> Selected: "after a fixed interval since the first pending put, or when the pending count reaches a limit, whichever comes first; both in the config; defaults chosen from the Phase 11 numbers" — reversible numbers; the virtual clock tests the timer
- [Mode setting] Q: "How is the mode named?" -> Selected: "a config value `durability = \"immediate\" | \"lazy\"` with flag and env forms like the other settings; `Immediate` stays the mode for tests and for `slicecache put`" — follows the existing config layering
- [Default per OS] Q: "Which default?" -> Selected: "macOS: lazy (F_FULLFSYNC is about 21 ms per sync and the put wait is 105 to 120 ms). Linux: measure `fsync` on an OrbStack Linux machine (`slicecache-a`) in daytime, then set the default; until measured, Linux stays immediate" — DUR-04 requires the measured number
- [Loss count] Q: "How does the daemon count losses after SIGKILL?" -> Selected: "a small append-only log of pending keys (not synced on its own) is written before the ack; at start the daemon reads it, counts each key with no index entry as a lost put, then clears it; the count is in stats" — the log may itself be lost on power loss, so the count is a lower bound and the docs say so
- [Graceful stop] Q: "What does a stop do?" -> Selected: "the stop path drains the queue, syncs, writes all index entries, and only then exits; a restart is a stop and a start" — DUR-02
- [Power loss] Q: "What about SliceFS after power loss without a sync?" -> Selected: "the phase researcher reads SliceFS `v2.7.0` (pack write, `reopen`, `begin_collect` order) and states the behaviour; if a torn pack could yield bad bytes, the BLAKE3 check on every read already turns it into a miss, and the plan adds a test for it" — research flag from the roadmap
- [Tests] Q: "How is SIGKILL tested?" -> Selected: "an integration test that starts the daemon binary, sends puts, kills it with SIGKILL, restarts it and checks each acknowledged key is a hit with the correct bytes or a miss, and that the loss count matches" — real process kill, no mock

### Claude's Discretion
- Field and type names, the pending log file format, exact default numbers (from Phase 11 data), and how the stats show the loss count

### Deferred Ideas (OUT OF SCOPE)
- Output clone or hard link (OUT-01)
- A synced intent log that keeps CORE-05 under SIGKILL (option A) — rejected for now by the owner's decision
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| DUR-01 | A put answers the compiler before the disk sync. The sync runs later in a batch, and a read of the new entry works before the sync ends | Pending map + `submit` that returns after enqueue (flag 1); SliceFS serves open-pack reads (flag 3) |
| DUR-02 | A graceful daemon stop (or restart) syncs every acknowledged put first, so CORE-05 holds for a restart | Final drain with receiver close (flag 4); sccache-server path has no stop hook today (finding F2) |
| DUR-03 | After SIGKILL, an acknowledged put can be lost only as a whole index entry, which is then a miss. No wrong or partial bytes are ever served. The daemon counts such losses, and the docs state the rule | SliceFS keeps unsynced data in process memory, packs are written whole (flag 2); pending log (flag 5); new `docs/durability.md` |
| DUR-04 | The sync mode is configurable. The default per OS is set from measured numbers (Linux `fsync` is measured before its default is set) | Config layering (`config.rs`), per-OS default function, micro-benchmark and decision rule (flag 6) |
</phase_requirements>

## Summary

The change is smaller than it looks, but it has five traps that the brief did not name. The core move is: `commit_blob` stops awaiting the group commit and instead (1) puts the finished blob in a pending map, (2) appends its key to a pending log, (3) enqueues it and (4) returns. The group commit task keeps the order data, sync, index entry, and removes the map entry only after the index write. A get looks in the map and then in the index, inside `Engine::find`, so peer copies work too.

SliceFS makes this safe. An unsynced object lives in the in-memory open pack of the writer, and a pack reaches the disk only as a whole file (temp file, fsync, rename, folder fsync). So a kill or a power loss without a sync loses whole objects. It cannot leave a torn pack at a final name, and every read checks the hash of the object. A lazy loss is therefore "data and index entry", not only the index entry. That still fits DUR-03, but it corrects the wording in `PITFALLS.md`.

The traps, in order of cost: (F1) acknowledged puts are dropped without any SIGKILL whenever the store reopens (every collection, a stale lease, a failed sync), because dropping a SliceFS handle does not flush; (F2) the sccache server, which is the main C/C++ path, never calls `Engine::stop`, never handles SIGTERM, and exits through `exit()`, so a lazy window is lost at every graceful stop of that server unless a drain hook is added; (F3) the locked order "index, then pending map" has a race (false miss) and a stale read (an older index entry hides a newer pending put); (F4) `GroupCommit::run` sleeps the full wait before it looks at `Stop`, and a put sent after `Stop` would be acknowledged and never committed; (F5) `Cache::put` is shared by every front end, so "Immediate stays for `slicecache put`" needs a per-put mode, which the plan must decide.

**Primary recommendation:** Implement design A with the pending map as the single source of truth for lazy puts (the commit task and a synchronous `drain` both take their batch from the map), read the map before the index, close the queue and drain it on stop, add a drain on `Engine` drop for the sccache server, force a commit before `begin_collect`, log `(key, root)` pairs to a small non-synced file, and make the Linux default depend on one measured number.

## Corrections to the brief (read first)

| # | Brief or older doc says | Code says | Evidence |
|---|---|---|---|
| C1 | SliceFS `v2.7.0` | The lock file pins **v2.8.0** (`39f38ad4648f0058d851a4b3d2459ed128377cf4`). `writer.rs` differs by 1286 diff lines from v2.7.0 (`223f7a6`); `pack.rs` and `chunk-store/src/file.rs` are identical; the `write_pack` function of `shared_dir.rs` is identical. Every behaviour below exists in both; line numbers are for v2.8.0 | `Cargo.lock:491` `source = "git+https://github.com/o2alexanderfedin/slicefs?tag=v2.8.0#39f38ad4648f0058d851a4b3d2459ed128377cf4"`; `crates/slicecache-store-slicefs/Cargo.toml:11` `chunk-store    = { git = "https://github.com/o2alexanderfedin/slicefs", tag = "v2.8.0" }` [VERIFIED] |
| C2 | `PITFALLS.md:373` "Data and index entry written with `write()` into the kernel before the ack. No fsync needed" survives SIGKILL | Not for SliceFS. Unsynced objects are only in the process memory (open pack) until a flush. A lazy SIGKILL loss is the data **and** the entry | `storage-engine/src/writer.rs:1729-1730` and `:1798` (see flag 2) [VERIFIED] |
| C3 | `slicecache-store-slicefs/src/lib.rs:157-158` "Its last drop flushes it" | The drop of a SliceFS front calls `Writer::close`, which does not flush the open pack | `chunk-store/src/engine.rs:954-962` and `storage-engine/src/writer.rs:2948-2949` (see flag 2) [VERIFIED] |
| C4 | `Cache::put` doc: "`Ok` means that the entry is durable" | Not true in lazy mode. The doc must change | `crates/slicecache-api/src/lib.rs:396` `/// Store an entry. `Ok` means that the entry is durable. `len` is the length of the body if` [VERIFIED] |
| C5 | CONTEXT: reuse the Phase 11 `SLICECACHE_TIMINGS` stage records | No such code exists at this commit. `grep -rn "SLICECACHE_TIMINGS\|timings" crates --include=*.rs` found nothing; Phase 11 has plans 01 to 07 and a summary only for 04 | repo grep this session [VERIFIED] |

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Ack before sync, pending map, batch timer | Engine (`slicecache-core`, `commit.rs`, `engine.rs`) | — | It knows only traits; tests use `MemStore`, `MemIndex`, `VirtualClock` |
| What a reader sees before and after a sync | Store (`slicecache-store-slicefs` over SliceFS) | — | SliceFS owns open packs, packs on disk and the hash check |
| Index entry after the sync | Index (`slicecache-index-redb`) | Engine | Unchanged: `put_many` stays after `sync` |
| Pending log (loss count) | A new trait `PendingLog` in `slicecache-api`, `MemPendingLog` in `slicecache-core`, file part in `crates/slicecache/src/` | Composition root | Project rule: each part is a trait injected by the root; path comes from `StoreFolder` |
| Mode, interval, limit, per-OS default | Composition root (`config.rs`, `daemon.rs`) | — | Only `config.rs` reads the environment (its first doc line) |
| Drain on stop | `Engine::stop` (daemon) and a synchronous drain on `Engine` drop (sccache server) | `daemon.rs`, `sccache_main.rs` | Two process shapes build the same engine |
| Loss count in stats | `slicecache-api` `Stats`, CLI `stats_text` | — | Stats is the one public counter surface |
| The docs rule | `docs/durability.md` (new) and README line | — | DUR-03 says "the docs state the rule" |

## Standard Stack

No new external package is needed. Everything below is in the lock file already.

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `tokio` (existing) | in `Cargo.lock` | `Notify` for the count trigger and the stop wake; `mpsc`; `oneshot` | Already used by `commit.rs` (`use tokio::sync::{mpsc, oneshot};`, line 14) |
| `std::sync::Mutex`, `AtomicU64` | std | Pending map and counters | Same style as `IndexWrites` |
| `hex` (existing in `slicecache` crate) | in `Cargo.lock` | Hex of key and root in the log lines | Used in `http.rs:210` `hex::decode(hex_key)` |

### Supporting
| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| `tempfile`, `proptest` (dev, existing) | — | Tests | Only if a property test of the log parser is wanted |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| Text pending log | `postcard` frames with a checksum | Binary is smaller but needs a checksum for torn tails; text with a final newline needs none (a line without `\n` is a torn tail) |
| Log of `(key, root)` | A redb table with `Durability::None` | Owner decision forbids `Durability::None` for acknowledged puts; a second redb table also costs more than one `write(2)` |
| Pending map as truth | Items carry the blob through the channel only | The channel cannot be drained from `Drop` or `stop` without the async task; the map can (finding F2) |

**Installation:** none. **Version verification:** not applicable (no new package).

## Package Legitimacy Audit

No external package is added by this phase, so the legitimacy gate has nothing to check. `hex`, `tokio`, `tempfile` and `proptest` are already in `Cargo.lock`.

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Architecture Patterns

### System Architecture Diagram

```
 client put (HTTP, ccache frames, sccache storage)
        |
        v
 Engine::put -> store(): writer.write()* -> writer.finish()  -> Blob{root,len,epoch}   (data is in the SliceFS OPEN PACK, in memory)
        |
        v
 commit_blob(key, blob, held)
   immediate: submit(); await answer  ------------------------------+
   lazy:  1 pending.insert(key, slot{blob, seq, held})               |
          2 pending_log.append(key, root)      (write(2), no fsync)  |
          3 queue.send(Put)  -- Err => remove slot, return Unavailable|
          4 count >= limit => notify                                  |
          5 return Ok  <== THE ACK                                    |
                                                                      v
 GroupCommit task:  wait(interval since first put | notify | stop)  -> take batch from map (under IndexWrites lock)
        -> store.sync()  -> epoch
        -> keep slots with blob.epoch == epoch ; others: count lost, no entry
        -> index.put_many(entries) ; writes.ended += 1
        -> remove slots whose seq still matches ; rewrite pending log from the map
        -> immediate items: answer oneshot
 get(key): pending.get(key) first (race-free), then index.get(key); both end in open_checked() = full read + hash check
 stop():   close queue, drain every message, one last batch, sync, index, truncate log
 drop(Engine) [sccache server]: same synchronous drain from the map
```

### Recommended Project Structure
```
crates/slicecache-api/src/lib.rs        # + trait PendingLog, + Stats.lost_puts (and pending_puts)
crates/slicecache-core/src/commit.rs    # Pending map, submit_lazy, drain, final drain on stop
crates/slicecache-core/src/engine.rs    # Limits.commit policy, find(): pending first, counters, Drop drain
crates/slicecache-core/src/mem.rs       # MemPendingLog
crates/slicecache/src/pending_log.rs    # FilePendingLog (text lines)
crates/slicecache/src/config.rs         # durability, interval, limit, per-OS default
crates/slicecache/src/daemon.rs         # inject the log and the policy
crates/slicecache-store-slicefs/src/folder.rs  # StoreFolder::pending_log_path()
docs/durability.md                      # the rule, the numbers, how to read the loss count
docs/measurements/durability.md         # Linux and macOS sync numbers (DUR-04)
scripts/measure/fsync-bench.py          # the micro-benchmark below
```

### Pattern 1: Pending map is the truth; the queue only wakes the task
**What:** In lazy mode `Message::Put` carries no blob. The slot (blob, seq, origin, `Held`) is in a `Mutex<HashMap<EntryKey, Slot>>`. The commit task takes its batch from the map, so a synchronous `drain()` on another thread does the same work with the same function.
**When to use:** lazy puts. Immediate mode keeps today's `Item` with a oneshot answer, so the existing unit tests stay valid.
**Why:** `stop`, `Drop` and the evictor can all call one `commit(store, index, writes, batch)`; nothing depends on the async task being alive.

### Pattern 2: Pending first, index second, remove after the index write
Order inside `find` (sketch, not compiled):
```rust
// Source: crates/slicecache-core/src/engine.rs:156-175 (current find), changed
let before = writes.ended();              // as today
if let Some(entry) = pending.get(&key) {  // newest put of this key, not yet in the index
    return open_checked(&*store, &entry).map(Some);   // a fault is a miss; the map is NOT changed here
}
let Some(entry) = index.get(&key)? else { return Ok(None) };
```
The commit task writes the index (`index.put_many`, then `writes.ended.fetch_add`, commit.rs:184-186) **before** it removes the slot. A get that misses the map therefore finds the entry in the index. With the order "index first" a get can miss the index, then the commit writes the index and removes the slot, and the map lookup misses too (a false miss). It also returns an older index entry while a newer put of the same key is pending.

### Pattern 3: One authority removes pending slots
Only the commit/drain code removes a slot: after the index write, on epoch mismatch, on a failed sync, on a failed `put_many`. A get that reads a pending blob and gets `Missing` or `Damaged` returns a miss and leaves the slot. `IndexWrites::remove` (commit.rs:57-69) keeps its job for index entries only. If the commit later writes an index entry for that bad blob, the existing path removes it on the next get (engine.rs:170-173). This gives one place that counts a loss, so nothing is counted twice.

### Anti-Patterns to Avoid
- **Acknowledge, then enqueue.** Enqueue first and check that `send` worked (a closed queue is an error), because an acknowledged put with no queue entry is never synced (F4).
- **A second timer.** Use the injected `Clock` (`clock.sleep`) so the virtual clock tests the interval (commit.rs:138-140 does this today).
- **Writing the index entry before the sync, or `Durability::None`.** Locked out by the owner.
- **Counting losses in the get path.** Count in the commit/drain code only.

## Research Flag Answers (with code evidence)

### Flag 1. Commit and flush order in slicecache

**Where the ack is sent now.** `Engine::commit_blob` awaits the group commit and only then marks the space as stored:
`crates/slicecache-core/src/engine.rs:244` `self.commit.submit(key.clone(), blob).await?;` [VERIFIED]. The oneshot is answered in `run` after the blocking commit: `commit.rs:154` `let synced = blocking(move || commit(&*store, &*index, &writes, blobs)).await;` and `commit.rs:164` `let _ = answer.send(result);` [VERIFIED]. The module doc states the invariant: `commit.rs:3-7` "A sync takes about 100 ms ... The order is: data, sync, index entry, success. ... an index entry never points to data that is not durable." [VERIFIED]. `commit()` itself (commit.rs:171-190) takes `IndexWrites::lock`, calls `store.sync()`, keeps only blobs with `blob.epoch == epoch`, writes `index.put_many(&entries)`, then `writes.ended.fetch_add(1, SeqCst)` [VERIFIED].

**How to move the ack without breaking the invariant.** Only the reply moves. The batch still runs `sync`, then `put_many`. The ack moves to the end of `commit_blob`. The new risk is not ordering but visibility and loss (below).

**Two callers use `commit_blob`:** `engine.rs:231` (client put) and `fetch.rs:103` (peer copy: `self.commit_blob(key, blob, space).await?;`), after which `fetch.rs:69` calls `self.find(key, true)` [VERIFIED]. So the pending lookup must be inside `Engine::find`, not in `Cache::get`, or every lazy peer hit becomes a miss. Recommendation: copies use the lazy path too (this is what removes the 131 ms peer-hit sync, per `ARCHITECTURE.md`), but they are **not** written to the pending log and not counted as lost puts (they are not acknowledged client puts, and a peer has the data).

**How `IndexWrites` and bad-entry removal interact with the map.**
- `IndexWrites::remove` (commit.rs:57-69) removes a bad **index** entry only if `ended` has not moved since the get read it; the lock (commit.rs:31) is held from the sync of a put to the end of its index write (commit.rs:177). Pending slots are not in the index, so this code is unchanged. A pending slot that reads bad is not removed by a get (Pattern 3).
- `between_puts` (commit.rs:50-53) is used by the evictor around `begin_collect` (`evict.rs:275-276`). Its promise ("each blob of an earlier epoch is in the index now, or never gets there") stays true: an unsynced blob of an earlier epoch never reaches the index (epoch filter, commit.rs:179), the window only gets longer.
- Overwrite: the map holds the newest slot per key; each slot has a `seq`. The commit removes a slot only when `seq` still matches, so a newer put that arrived during the sync stays pending for the next batch. An older put of the same key that was replaced is not committed (same "last put wins" as the test `the_last_put_of_a_key_in_a_group_wins`, commit.rs:372).

**The locked order "index, then map" (CONTEXT) has two holes.** [flagged for confirmation, see Open Question 1]
1. Race (false miss): get reads the index (miss) -> commit writes the index and removes the slot -> get reads the map (miss). Closing it with the existing counter: if both miss and `writes.ended()` changed since `before`, read the index again.
2. Stale read: a key that already has an older index entry returns the old root until the sync, although a newer put was acknowledged.
Recommendation: look in the map first. It honours the intent of the decision (a get sees acknowledged puts; the slot is removed after the index write), is race-free without a retry, and returns the newest put. If the owner wants the literal order, add the `ended()` re-read and accept the stale read.

**Failure rules for the batch (the ack is already out):**

| Event | Rule | Evidence for the trigger |
|---|---|---|
| `store.sync()` returns `Err` | Remove the slots of the batch, no index entry, `lost_puts += n`, `errors += 1`, warn. The SliceFS handle is stale after an error and the next call reopens it, which drops the open pack | `lib.rs` (store):71-79 `fn write ... self.make_stale(&e)` [VERIFIED] |
| sync returns a different epoch than `blob.epoch` | Same, per blob | `commit.rs:179` `let durable = blobs.into_iter().filter(\|(_, blob)\| blob.epoch == epoch);` [VERIFIED] |
| `index.put_many` fails | Data is durable but the entry is lost: `lost_puts += n`, remove slots | commit.rs:184-187 [VERIFIED] |
| Store reopened before the sync (collection, stale lease) | Same as epoch mismatch (see F1 in Common Pitfalls) | `lib.rs` (store):312-320 [VERIFIED] |

**`Held` (the disk-space reservation).** `Held.is_stored` documents "The put ended well, so all its data is on the disk." (`room.rs:149-150`) and `Held::drop` sets `has_unwritten |= self.bytes > 0 && !self.is_stored` (room.rs:185) [VERIFIED]; `Room::measure` then calls `self.store.sync()` (room.rs:83) [VERIFIED]. So in lazy mode move the `Held` into the slot, set `is_stored = true` after the sync, then drop it. This keeps the bytes reserved while the put is pending (no over-admission) and avoids a second sync from the measure call.

### Flag 2. SliceFS pack write, reopen, begin_collect, behaviour after kill or power loss

All paths are in `~/.cargo/git/checkouts/slicefs-addde8c13f9e745f/39f38ad/crates/` (v2.8.0, see C1).

- **A put goes to memory.** `Writer::put` -> `store_in` appends to the open pack: `storage-engine/src/writer.rs:1798` `fn store_in(` and the append `open.data.extend_from_slice(stored);` then `open.entries.push((id, loc));` [VERIFIED]. The doc of `Writer::put` says "It is durable after a publish or a commit." (writer.rs:1298) and `ChunkStore::put` says "It is durable after [`ChunkStore::sync`]." (`chunk-store/src/engine.rs:517`) [VERIFIED].
- **Disk write only by `flush` or a full pack.** `flush` (`writer.rs:2147`) seals the open pack of each class and uploads it. A pack that is full is uploaded **on the putting thread**: `store_in` calls `self.upload(j)` when `full`. Defaults: `pack_bytes: 32 << 20`, `small_pack_bytes: 8 << 20`, `small_object_max: 4 << 10`, `large_object_min: 1 << 20`, `seals_in_flight: 2` (`storage-engine/src/store.rs:410,422,426-428`) [VERIFIED]. So a lazy put does not remove every sync from the write stage: each 8 MiB of small chunks or 32 MiB of ordinary chunks pays one pack write and sync inside some put (relevant to success criterion 2 for large entries; measure it).
- **A pack is written whole and synced before it has a name.** `shared_dir.rs:330` `fn write_pack(&self, key: PackKey, data: &[u8])`: write to `temp/<key>.part` -> `self.synced(&file)?;` (line 338) -> `fs::rename(&part, &new)?;` (350) -> `self.sync_dir(&dir)` (351) -> `// Not synced. When it is lost, the pack still is there as `.new`.` then `fs::rename(&new, &last)` (360-361) [VERIFIED]. Existing packs are never appended or truncated (`set_len` appears only in the write-log `journal.rs`, which this store does not use) [VERIFIED by grep `set_len` in `crates/storage/src`].
- **What a new process sees after SIGKILL.** `SliceStore::open` first runs `clean_up_after_a_kill` (store `collect.rs:341`, removes leases of killed processes and ends a half collection), then opens SliceFS, which lists packs and reads each table: `writer.rs:1183` `pub fn refresh`; `writer.rs:1195-1196` `// What is not durable for sure gives no hit, see `SharedDir`.` / `if l.sure {`; `writer.rs:1213` `// A pack that does not read gives no hits.` [VERIFIED]. `sure` is false for a name that ends in the `.new` suffix (`shared_dir.rs:492-494`) [VERIFIED]. So: unsynced objects are simply absent (`Missing`); a pack whose file is cut short fails the table check and gives no hits; a `.new` pack gives no hits until renamed (a power-loss residue that exists in immediate mode too: entries that point there are `Missing` and the existing get path removes them).
- **Table check.** `pack.rs:247-280` `read_table`: `if &tail[..8] != MAGIC || want + u64::from(data) != len { return Err(bad()); }` and the tail hash `if tail_hash(table, &tail[T_ORIGIN..]) != tail[T_HASH..T_ORIGIN] { return Err(bad()); }` [VERIFIED].
- **Can any read return wrong bytes? No, on every path.** `pack.rs:200-202` `fn verified(...) -> bool { data.len() == loc.raw as usize && hasher.id(data) == *id }` is applied by `check_into`; it is called for open-pack reads (`writer.rs:3258`), and for reads from disk (`reader.rs:786`, `:792`, `:894`) [VERIFIED]. slicecache adds its own full read of the entry before the first byte is sent: `engine.rs:347-358` `fn open_checked` and its doc "read all of it one time, because a fault must be a miss" [VERIFIED]. A changed byte inside a pack still gives a miss, never wrong bytes (existing test `a_changed_byte_is_a_miss_and_never_wrong_bytes`, `tests/damage.rs:30`).
- **`reopen` and `begin_collect` drop unsynced data.** `SliceStore::reopen` (store `lib.rs:174-189`) puts a new handle in place; the old `Arc<Handle>` is dropped. `ChunkStore::drop` calls `w.close()` only: `chunk-store/src/engine.rs:954-961` `impl Drop for ChunkStore { fn drop(&mut self) { ... if !self.is_failed() { let _ = w.close(); } }` and `Writer::close` (`writer.rs:2948-2949`) has the doc "Ends the writer. What it did not publish goes." and `Uploads::stop` doc "what no commit has goes with the writer" (writer.rs:409). The explicit `ChunkStore::close` (engine.rs:830-853) does flush first; drop does not [VERIFIED]. `begin_collect` (store `lib.rs:312-328`) calls `self.reopen(&mut current)?` and its doc says "The new epoch has a writer of its own, which never commits." So every collection, every stale-lease reopen and every damaged-read reopen (`Damaged::read_error`, lib.rs:99-112) loses the unsynced objects of the old handle.
- **Reads in the same handle before the sync.** See flag 3.
- **Behaviour summary for the docs:** after SIGKILL or power loss, every put that had no sync is gone as a whole (data and entry). Puts whose sync ended but whose index commit did not are data without an entry (a miss; the next put of the same bytes finds the chunks). Nothing partial or wrong is served.

### Flag 3. Can a read in the same store handle see a blob before the sync?

Yes. `Writer::get_many_with` reads the open packs first: `writer.rs:1729-1730` `let opens = lock(&self.open);` / `copy_stored(&self.store, &[&opens.small, &opens.ordinary], ids)?`, then checks the copies (`check_copied`, writer.rs:3246-3262), then sealed packs in flight, then the disk [VERIFIED]. The front reaches it through `ChunkStore::read` -> `with_writer(|w| w.get(id))` (`chunk-store/src/engine.rs:690-696`) [VERIFIED], and slicecache opens the entry through `self.current()` (store `lib.rs:261-262`) [VERIFIED]. Limit: the read must use the handle that took the blob. After a reopen the new handle does not see the old open pack; the read gives `Missing` (a miss), and the batch records the loss. `MemStore` already models this: `reopen` does `state.blobs.retain(|_, blob| blob.durable)` (mem.rs:91) and `open` works for a blob that is not durable (mem.rs:249-256) [VERIFIED].

### Flag 4. Graceful stop path

Daemon: `daemon.rs:203-214` [VERIFIED]:
```
    let served = tokio::select! {
        served = frontend.serve(engine.clone(), shutdown.boxed()) => served,
        () = too_late => { ... Ok(()) }
    };
    // It removes the socket when it ends.
    ccache.abort();
    let _ = ccache.await;
    engine.stop().await;
    Ok(served?)
```
`Engine::stop` (engine.rs:145-152) aborts the loops and calls `self.commit.stop().await` [VERIFIED]. So the drain goes in `GroupCommit::stop`/`run`. Today it is not enough:
- `run` sleeps the whole `wait` first (commit.rs:138-140) and sees `Stop` only afterwards. With a lazy interval of about 1 s the stop would wait that long. Use `select` between `clock.sleep(wait)` and a `Notify` that `stop()`, the count trigger and a forced flush all use.
- `Stop` is handled only inside `try_recv` (commit.rs:142-150). If `Stop` arrives as the first message, `let Some(Message::Put(first)) = messages.recv().await else { return; };` (commit.rs:135-137) returns and drops everything behind it. In immediate mode a dropped item gives its client an error (commit.rs:113-114 `result.await.unwrap_or_else(|_| Err(stopped()))`). In lazy mode a put whose `send` succeeded after `Stop` was **already acknowledged**: lost, with no SIGKILL, which breaks DUR-02. Fix: on `Stop`, call `messages.close()`, then drain every remaining message with `try_recv`, then run one last batch. After `close()` a later `send` fails, and `submit_lazy` returns `Unavailable` (remove the slot).
- `STOP_WAIT` is 5 s (`daemon.rs:32`); `engine.stop()` has no limit of its own. One sync is about 100 ms on macOS, so the drain fits. launchd and systemd stop timeouts are assumed, not read [ASSUMED].
- `drop(runtime)` and `drop(folder)` follow (daemon.rs:67-68): after the drain, nothing else needs the store.

**The sccache server does none of this (F2).** `sccache_main.rs:193-197` [VERIFIED]:
```
    let engine = daemon::engine(&folder, &config, Arc::new(SystemClock::default()))?;
    let counted = early_misses.add_to(engine);
    let engine = counted.cache();
    // Storage calls can run until the process ends, so only its end may give the lock back.
    std::mem::forget(folder);
```
There is no `engine.stop()` in the file. The fork starts the server with `run(future::pending::<()>())` (`third_party/sccache/src/server.rs:660`), so no signal ends it gracefully; `grep -n "signal" server.rs commands.rs lib.rs` found only exit-status helpers. It ends by `--stop-server` or by idle timeout (`server.rs:810-832`), then `main_with_hooks` calls `exit(...)` (`lib.rs:124-125`). `CacheStorage` has no shutdown method (`cache/storage.rs:43-98` lists `get`, `get_with_raw`, `plain_entries`, `put`, `get_raw`, `put_raw`) [VERIFIED]. Consequence: in lazy mode a `sccache --stop-server` or an idle exit within one interval of the last put loses that window, and SIGTERM to that server loses it too, with no drain at all.
Options, in order of cost: (a) a synchronous drain in `Drop for Engine` (the map is the truth, so `drain()` needs no task); it runs when the runtime drops the tasks that hold `Arc<Engine>`; whether that happens before `exit()` is **not verified here** and needs a spike with the real binary [ASSUMED]; (b) a hook call in the fork after `run(...)` returns (changes the fork and `SccacheStorage`); (c) accept the window and document it. Recommendation: (a), proven by an integration test (`--stop-server` after puts, restart, all hits), and say in the docs that SIGTERM to the sccache server is not a graceful stop.

### Flag 5. The pending-key log

**Simplest safe format.** One text line per put, appended with one `write(2)` (O_APPEND, under a mutex), no fsync:
`<namespace> <hex key> <hex root>\n`. `Namespace` is 1 to 32 chars of `a-z0-9-_` (`api lib.rs:55-58`), a key is 1 to 1024 bytes (api `lib.rs:80-82`), a root is 33 bytes (api `lib.rs:43` `pub struct Root(pub [u8; 33]);`) [VERIFIED]. So a line is at most about 2.2 KB and usually about 250 bytes. A line without a final `\n` is a torn tail and is ignored. A line that does not parse is skipped with a warning. The reader takes the last record per key.
**Where.** `<store>/pending.log` (new `StoreFolder::pending_log_path()` next to `index_path`, `folder.rs:77-79`). `StoreFolder::open` refuses a folder with unknown names only when `store.json` is absent (`folder.rs:50-53`), so a new file is safe. Mode 0600 inside the 0700 folder.
**Behind a trait.** `PendingLog { append(&self, key, root) -> Result<()>; rewrite(&self, pending: &[(EntryKey, Root)]) -> Result<()>; read(&self) -> Result<Vec<(EntryKey, Root)>> }` in `slicecache-api`; `MemPendingLog` in `mem.rs` (project rule: traits, in-memory part for tests); the file part in `crates/slicecache/src/pending_log.rs`.
**Lifecycle.**
1. Before the ack: `append(key, root)` (client puts only). A failed append is logged and counted in `errors`, and the put is still acknowledged (the log is for counting, not for correctness), so stats say "at least".
2. After each batch: `rewrite(map snapshot)` through a temp file and `rename`, so the file holds only still-pending puts. Without this, records of committed puts would pile up, and an evicted key would later look lost.
3. After the last batch of a graceful stop: the map is empty, so the file is truncated.
4. At start (in `Engine::start`, before serving): `read()`; for each key (last record wins) count one lost put when `index.get(key)` is `None` or has a different root; then truncate the file; add the count to `Counters.lost_puts`; warn once with the number.
**Risks.** (a) The count is a lower bound after a power loss (the file is not synced) and may count a put that was logged but never acknowledged (killed in between), so the test must check a range, not equality. (b) An older index entry of the same key hides the loss as a stale hit, not a miss; the root comparison counts it, and the doc says the key may answer with the older bytes. (c) A crash between reading and truncating counts the same puts twice: acceptable, rare. (d) One `write(2)` per put on the put path: a few microseconds, but do it in `blocking` or keep it tiny because the project rule keeps blocking calls off the async threads. (e) Garbage in the file must never panic or allocate without a bound: cap the line length at 4 KiB.

### Flag 6. Measuring Linux `fsync` on OrbStack, cheaply

**Facts.** `slicecache-a` is running (`orbctl list`: `slicecache-a running ubuntu noble amd64`). Its home is on `btrfs` (`df -T ~` printed `/dev/vdb1 btrfs ... /`), python3 is 3.12.3, kernel `7.2.12-orbstack-00394-gbecdd6130068`, `findmnt` is present, `strace` is not [VERIFIED by read-only commands, 2026-12-26 00:29]. `orb -m <machine> <command>` runs a command on a named machine (`orb --help` example: `orb -m ubuntu -u root uname -a`) [CITED: `orb --help`]. SliceFS syncs through `File::sync_all`, which is `fsync(2)` on Linux and `F_FULLFSYNC` on macOS (`storage/src/local.rs:20-25,36-39`: "on macOS a sync is `F_FULLFSYNC`") [VERIFIED].
**Method.** Run the script below on `slicecache-a` in the home folder (not in `/Users/...`, which is a shared mount, and not in tmpfs), through `measure_gate 2 --no-wait` (`scripts/measure/lib.sh:362`), in daytime. It repeats the sync steps of one SliceFS pack write and of one redb-like commit and prints median, p95, min and max in ms. It was only syntax-checked here (`python3 -I -m py_compile`); it was **not run**. Then run it once on the Mac in a quiet hour for the same columns.
```
orb -m slicecache-a python3 /Users/alexanderfedin/projects/slicecache/scripts/measure/fsync-bench.py "$HOME/fsync-bench" 40
```
**Decision rule (assumed, owner to confirm, Open Question 5).** Let `G` be the median of "group (pack 64 KiB + redb)". If `G >= 10 ms`, the Linux default is `lazy`; if `G < 10 ms`, it stays `immediate` (lazy would save less than 10 ms per miss, which is far below a compile). Write the numbers, the file system (`findmnt` line) and the caveat "OrbStack virtual disk, btrfs; not a bare-metal NVMe or a cloud disk" into `docs/measurements/durability.md`. A real daemon check is better when Phase 11 plan 02 has landed (its sync stage record), but the micro-benchmark does not depend on it.
**The script** (`scripts/measure/fsync-bench.py`):
```python
#!/usr/bin/env python3
"""fsync_bench.py DIR [N]: the time of the syncs in one group commit of slicecache.

It repeats the sync steps of one SliceFS pack write (write a file, fsync it, rename it, fsync
the folder, rename it again) and of one redb commit (two writes, each with fdatasync). DIR must
be on the disk of the store. N is the number of runs, 40 by default.
"""
import os
import statistics
import subprocess
import sys
import time


def millis(call):
    start = time.perf_counter()
    call()
    return (time.perf_counter() - start) * 1000.0


def fsync_dir(path):
    fd = os.open(path, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def pack_write(folder, data):
    part, new, last = (os.path.join(folder, name) for name in ("x.part", "x.new", "x.pack"))
    fd = os.open(part, os.O_CREAT | os.O_WRONLY | os.O_TRUNC, 0o600)
    try:
        os.write(fd, data)
        os.fsync(fd)
    finally:
        os.close(fd)
    os.rename(part, new)
    fsync_dir(folder)
    os.rename(new, last)  # not synced, as in SliceFS


def commit_like(fd, offset, page):
    os.pwrite(fd, page, offset)
    os.fdatasync(fd)
    os.pwrite(fd, page, 0)
    os.fdatasync(fd)


def row(label, times):
    times = sorted(times)
    p95 = times[min(len(times) - 1, int(len(times) * 0.95))]
    print(f"{label:<28} median {statistics.median(times):8.2f}  p95 {p95:8.2f}  "
          f"min {times[0]:8.2f}  max {times[-1]:8.2f}  (ms, n={len(times)})")


def main():
    folder = sys.argv[1]
    runs = int(sys.argv[2]) if len(sys.argv) > 2 else 40
    os.makedirs(folder, exist_ok=True)
    print("kernel:", os.uname().release)
    shown = subprocess.run(["findmnt", "-T", folder, "-o", "TARGET,SOURCE,FSTYPE,OPTIONS"],
                           capture_output=True, text=True)
    print(shown.stdout.strip() or "findmnt gave nothing")
    small, large = os.urandom(64 * 1024), os.urandom(1 << 20)
    page = os.urandom(4096)
    db = os.open(os.path.join(folder, "x.db"), os.O_CREAT | os.O_RDWR, 0o600)
    os.ftruncate(db, 8 << 20)
    results = {"pack 64 KiB": [], "pack 1 MiB": [], "redb-like commit": [], "group (pack 64 KiB + redb)": []}
    try:
        for i in range(runs + 3):  # the first 3 runs are not counted
            a = millis(lambda: pack_write(folder, small))
            os.unlink(os.path.join(folder, "x.pack"))
            b = millis(lambda: pack_write(folder, large))
            os.unlink(os.path.join(folder, "x.pack"))
            c = millis(lambda: commit_like(db, (i % 1000) * 4096 + 4096, page))
            if i >= 3:
                results["pack 64 KiB"].append(a)
                results["pack 1 MiB"].append(b)
                results["redb-like commit"].append(c)
                results["group (pack 64 KiB + redb)"].append(a + c)
    finally:
        os.close(db)
        os.unlink(os.path.join(folder, "x.db"))
    for label, times in results.items():
        row(label, times)


main()
```
The "two fdatasync per redb commit" is an approximation [ASSUMED]; redb uses `sync_data` in its backend (`redb-5.0.1/src/db.rs:2641-2643`) and has a two-phase option, but the exact count per default commit was not read. The macOS figure for the same step is 36 ms per index commit in `ARCHITECTURE.md:19` (MEASURED there).

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| A second durability timer | `std::thread::sleep` or `tokio::time` | The injected `Clock` (`clock.sleep`) | The virtual clock must drive the interval in tests (`VirtualClock::pending`, `advance`) |
| Hash check of bytes served from the pending map | A separate check | `open_checked` (engine.rs:347-358) | It already reads and hashes the whole entry before the first byte goes out |
| Epoch bookkeeping | A new epoch scheme | `Blob.epoch` and the filter in `commit()` | Already decides which blob a sync covers (commit.rs:179) |
| Torn-pack handling | A pack validator | SliceFS `read_table` + `check_into` | Already rejects a cut or changed pack; add tests, not code |
| Config layering | Own env parsing | `ConfigArgs` + `FileConfig` + `resolve` | Only `config.rs` reads the environment |
| A page-cache-safe append log | Buffered writer | One `write(2)` per record on an `O_APPEND` file | A `BufWriter` dies with the process and defeats the log |

**Key insight:** every guarantee here already exists in the engine as an invariant (data, sync, index; epoch filter; hash on read). The phase adds a visibility window, so the work is bookkeeping around that window (map, log, drain, count), not new storage logic.

## Common Pitfalls

### Pitfall 1 (F1): Acknowledged puts are dropped without any SIGKILL
**What goes wrong:** Every collection calls `begin_collect`, which reopens the store (`evict.rs:275-276` inside `between_puts`). A lost lease (laptop sleep), a failed sync and a damaged read also reopen it. Each reopen drops the old handle without a flush (flag 2), and `commit()` drops blobs of an older epoch (commit.rs:179). In immediate mode the client gets an error. In lazy mode the ack is already out.
**How to avoid:** (1) Before `begin_collect`, force one commit of the pending batch (a `flush()` message or the same drain function; the evictor runs in `Evictor::run`, which is async, so it can `await` it before it enters `blocking(shrink)`). (2) Whatever is left (a put that arrived in the gap) is counted in `lost_puts` and removed from the map, and the warn line says "store reopened". (3) Test it with `MemStore::reopen`.
**Warning signs:** `lost_puts` grows with no kill; the warn "the store was opened again" in the log (store `lib.rs:179`).

### Pitfall 2 (F2): The sccache server never drains
See flag 4. Warning sign: puts made right before `sccache --stop-server` are misses after the restart.

### Pitfall 3 (F3): Wrong lookup order
See flag 1. Warning sign: a test that puts the same key twice and reads between the batches returns the old bytes.

### Pitfall 4 (F4): A put sent after `Stop` is acknowledged and lost
See flag 4. Test: hold the sync, call `stop()`, submit one more put, release; the put must be committed or refused, never acknowledged and dropped.

### Pitfall 5 (F5): One engine-wide mode, many front ends
`Cache::put` is the one entry point for HTTP (`http.rs:191` `cache.put(&entry_key(&ns, &key)?, len, Box::pin(body)).await`), the ccache frames (`CacheBackend`) and `SccacheStorage`; `Cache` has three more wrappers (`late_cache.rs:64,160` and the engine). `slicecache put` is `client::put` over that HTTP route (`lib.rs:118`). So "Immediate for `slicecache put`" needs a per-put signal: a header on the HTTP route and a new `Cache` method with a default body that calls `put`, forwarded by the two wrappers. That is about five edits and a harness change. See Open Question 2; the recommendation is to skip it.

### Pitfall 6: Unbounded backlog when the disk stalls
`commit.rs` says the queue has no limit (line 16-17). In lazy mode, if `sync` hangs, puts keep being acknowledged and the map grows. SliceFS has its own limits (`seals_in_flight: 2`, writer.rs `wait_slot`), which then block the putting thread, but that is not a designed bound. Recommendation: if the pending count is at least 4 times the count limit, `submit_lazy` waits for the batch like an immediate put. This gives back-pressure with no new setting.

### Pitfall 7: Existing tests assume "acknowledged means durable"
`crates/slicecache/tests/daemon.rs:42-90` (`sigkill_after_put_then_restart_returns_the_same_bytes`, `every_acknowledged_put_survives_sigkill_during_puts`) put through `slicecache put` and demand a hit after `kill9`. With a macOS default of `lazy` they would fail. Set `SLICECACHE_DURABILITY=immediate` in `Sandbox::client()` (`tests/common/mod.rs:73-79`), so tests keep "Immediate" as CONTEXT says; new lazy tests override it with `.env(...)` (later entries win, mod.rs:122-127). Also update the `Limits`/`Parts` literals: `crates/slicecache-core/tests/engine.rs:35,337`, `crates/slicecache-store-slicefs/tests/engine.rs:94`, `tests/reopen.rs:46`, `daemon.rs:130-133`, and the external caller `GroupCommit::start(...)` at `crates/slicecache-store-slicefs/src/lib.rs:566`.

### Pitfall 8: Config lists
A new `SLICECACHE_*` name must be in `SERVER_SETTINGS` (config.rs:103-109) or `NOT_FOR_THE_SERVER` (config.rs:118-127) or the test `each_setting_is_passed_to_the_server_of_the_helper_or_not_on_purpose` (config.rs:592) fails; `FileConfig` has `#[serde(deny_unknown_fields)]` (config.rs:131). The sccache server and the ccache helper's server read the settings from the environment, so the durability names belong in `SERVER_SETTINGS`.

### Pitfall 9: Peers see an entry only after its index write
`PeerService::offer` reads the index only (`fetch.rs:235`). A pending entry is invisible to peers for up to one interval. Phase 14 owns peer changes; document it. Do not add a pending lookup there in this phase.

## Code Examples

Sketches only; they were not compiled. Names that exist today are quoted in the flag answers above. New names are proposals.

### Submit in lazy mode
```rust
// Source: crates/slicecache-core/src/commit.rs (current submit, lines 104-116), changed
pub fn submit_lazy(&self, key: EntryKey, blob: Blob, space: Option<Held>, origin: Origin) -> Result<()> {
    let seq = self.pending.insert(key.clone(), Slot { blob, space, seq: 0, origin });
    if origin == Origin::Put {
        self.log_best_effort(&key, &blob.root);             // write(2), no fsync
    }
    if self.queue.send(Message::Wake).is_err() {              // the queue is closed: no ack
        self.pending.remove_if(&key, seq);
        return Err(Error::Unavailable("the cache has stopped".into()));
    }
    if self.pending.len() >= self.limit { self.notify.notify_one(); }
    Ok(())
}
```
The error text is the one at `commit.rs:113` `Error::Unavailable("the cache has stopped".into())`.

### One batch (shared by the task, `stop` and `Drop`)
```rust
// Source: crates/slicecache-core/src/commit.rs:171-190 (current commit), changed
fn commit_pending(store: &dyn ChunkStore, index: &dyn ActionCache, writes: &IndexWrites, pending: &Pending, lost: &AtomicU64) -> Result<()> {
    let _lock = writes.lock();
    let batch = pending.snapshot();                  // (key, seq, blob), taken inside the lock
    if batch.is_empty() { return Ok(()); }
    let synced = store.sync();
    let epoch = match &synced { Ok(e) => *e, Err(_) => { pending.drop_lost(&batch, lost); return synced.map(|_| ()); } };
    let entries: Vec<_> = batch.iter().filter(|b| b.blob.epoch == epoch)
        .map(|b| (b.key.clone(), Entry { root: b.blob.root, len: b.blob.len })).collect();
    let written = if entries.is_empty() { Ok(()) } else { index.put_many(&entries) };
    writes.ended.fetch_add(1, SeqCst);               // before the removal below
    pending.finish(&batch, epoch, written.is_ok(), lost);   // remove by seq; count the rest as lost
    written
}
```

### Stop: close, drain, last batch
```rust
// Source: crates/slicecache-core/src/commit.rs:125-166 (current run), changed
Message::Stop => { messages.close(); while let Ok(m) = messages.try_recv() { /* collect */ } stopped = true; }
```
`UnboundedReceiver::close` makes later `send` calls fail and keeps the messages already queued [ASSUMED from tokio docs; confirm with the unit test of Pitfall 4].

### Config
```rust
// Source: crates/slicecache/src/config.rs:131-140 (FileConfig), changed
// durability: Option<String>,   // "immediate" | "lazy"; flag --durability, env SLICECACHE_DURABILITY
fn default_durability(os: &str) -> Durability { if os == "macos" { Durability::Lazy } else { Durability::Immediate } }
// call: default_durability(std::env::consts::OS); a pure function so a test checks both rows
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `Cache::put` ok = durable | ok = readable now, durable after the batch or a graceful stop | this phase | Update the doc comment (`api lib.rs:396`), README and `docs/durability.md` |
| One group wait of 10 ms (`daemon.rs:28` `COMMIT_WAIT`) | Lazy interval since the first pending put plus a count limit; the 10 ms wait stays for immediate | this phase | Both numbers in config |

**Deprecated/outdated:** `PITFALLS.md:373-374` (see C2).

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | Default interval 1 s and count limit 256 (and 4x limit for back-pressure) | Config | Too long widens the SIGKILL loss window and the peer-visibility lag; too short raises sync load (a batch costs about 100 ms on macOS). Tune from Phase 11 or the benchmark |
| A2 | Linux threshold: lazy default only if the median group sync is at least 10 ms | Flag 6 | Wrong threshold gives a Linux default the owner would not choose |
| A3 | One OrbStack btrfs VM disk is a fair proxy for Linux machines | Flag 6 | Cloud or NVMe disks can differ a lot; keep the mode configurable, state the caveat in the doc |
| A4 | A redb default commit costs about two `fdatasync` calls | Flag 6 | The benchmark's redb row is off; the macOS 36 ms figure (`ARCHITECTURE.md:19`) is the only measured reference |
| A5 | `Drop for Engine` runs before `exit()` in the sccache server and can sync there | Flag 4 | If not, option (b) or (c) is needed; a spike decides |
| A6 | launchd and systemd give the daemon enough time to drain (about 100 ms) | Flag 4 | A hard kill during the drain falls back to the SIGKILL rule |
| A7 | `tokio` `UnboundedReceiver::close` keeps queued messages and fails later sends | Code Examples | The stop fix needs another gate (an `AtomicBool` checked under the map lock) |
| A8 | Pending map lookup before the index (against the literal CONTEXT wording) is acceptable | Flag 1 | Owner or planner may want the literal order plus the `ended()` re-read |
| A9 | Copies from peers use the lazy path and are not logged or counted | Flag 1 | If counted, `lost_puts` would include data that a peer still has |
| A10 | The per-put mode for `slicecache put` is not needed | Pitfall 5 | If the owner needs it, add about five edits and change the lazy tests to use another client |

## Open Questions (RESOLVED)

All six are answered in 12-CONTEXT.md, section "Revised after research".

1. **Lookup order (A8).** RESOLVED: [Reads before sync, revised] — map first. CONTEXT says "a get checks the index, then the pending map". The research recommends the map first. Needs a yes from the planner (it is a refinement with the same intent).
2. **`slicecache put` mode (A10).** RESOLVED: [Mode scope] — daemon-wide. CONTEXT says "Immediate stays the mode for tests and for `slicecache put`". Engine-wide mode cannot do that for one front end. Recommend: the mode is daemon-wide, `slicecache put` follows the daemon, the docs say so, and tests set `immediate`. The alternative needs a per-put flag through `Cache`.
3. **sccache server drain (F2).** RESOLVED: [sccache-server stop] — option (a) with a spike. Which of options (a) `Drop for Engine`, (b) fork hook, (c) accept and document? Recommend (a) with a spike first, plus a test through the real `sccache --stop-server`.
4. **Count of runtime losses vs SIGKILL losses.** RESOLVED: [Stats] — one `lost_puts` plus `pending_puts`. One counter `lost_puts` or two (`lost_on_restart`, `lost_in_run`)? Recommend one counter plus the warn log lines that say which; add `pending_puts` (now) to stats because the tests need a "batch ended" signal without a sleep.
5. **Linux threshold (A2).** RESOLVED: [Linux default] — 10 ms. Owner to confirm 10 ms or give another number.
6. **Phase 11 timings.** RESOLVED: [Dependency] — Phase 12 code starts after 11-01 and 11-02 merge. Success criterion 2 wants the Phase 11 harness. Its stage records are not in the code yet (C5). The plan should depend on Phase 11 plan 02, or check the criterion with wall time of a miss in the harness and leave the stage view for later.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| `orb` / `slicecache-a` (OrbStack Ubuntu VM) | Linux `fsync` measurement | yes (running) | noble, kernel 7.2.12-orbstack | none needed |
| python3 on the VM | benchmark | yes | 3.12.3 | rewrite as a shell `dd conv=fsync` loop |
| python3 on the Mac | benchmark (Mac column) | yes | 3.9.6 | — |
| `findmnt` on the VM | file system line | yes | `/usr/bin/findmnt` | `df -T` |
| `strace` on the VM | in-situ syscall times | no | — | skip; use the benchmark |
| `rustc`/`cargo` | tests | not on PATH of this shell (not needed for research) | — | the executor's shell has it (CI uses 1.100.0 per project docs) |
| Phase 11 stage records | success criterion 2 | no (C5) | — | wall time of a miss in `scripts/measure` |

**Missing dependencies with no fallback:** none.

## Validation Architecture

> `workflow.nyquist_validation` is `true` in `.planning/config.json`.

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust `cargo test` with `tokio::test`; in-memory parts `MemStore`, `MemIndex`, `VirtualClock`; integration tests start the real binary (`env!("CARGO_BIN_EXE_slicecache")`) |
| Config file | none beyond `Cargo.toml` |
| Quick run command | `nice -n 15 cargo test -j 4 -p slicecache-core` |
| Full suite command | `nice -n 15 cargo test -j 4 -p slicecache-core -p slicecache-store-slicefs -p slicecache` |
| Build limits | `-j 4` (maximum `-j 8` under `nice -n 15`); compile checks only with `RUSTC_WRAPPER= cargo check -j 2`; none between 00:30 and 06:00 local time (timed night run) |

### Phase Requirements -> Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| DUR-01 | Lazy put is acknowledged while `hold_syncs` blocks the sync; `store.syncs()==0`; index empty | unit (virtual clock) | `cargo test -j 4 -p slicecache-core commit::tests::a_lazy_put_is_acknowledged_before_its_sync` | new test in `commit.rs` (Wave 0) |
| DUR-01 | Sync starts at interval minus 1 ns: no; at the interval: yes (same pattern as `the_group_wait_runs_on_the_injected_clock`, commit.rs:358) | unit | `... lazy_sync_starts_on_the_injected_clock` | new |
| DUR-01 | Count limit starts a sync with no clock advance | unit | `... lazy_sync_starts_at_the_pending_limit` | new |
| DUR-01 | A get of a pending key is a hit with the exact bytes; index has 0 entries; after the batch the slot is gone and the get still hits | unit (engine, `tests/engine.rs`) | `cargo test -p slicecache-core --test engine lazy_get` | new |
| DUR-01 | Newest pending put wins over an older index entry; pending removed only after the index write (hold the index commit) | unit | `... the_newest_put_wins_and_the_slot_goes_after_the_index_write` | new; needs `MemIndex` hold hook (Wave 0) |
| DUR-01 | Peer copy in lazy mode is a hit at once (`find` sees the slot) | unit (`fetch.rs` paths via `MemTransport`) | `... a_lazy_peer_copy_is_a_hit_before_its_sync` | new |
| DUR-01 | SliceFS serves a blob before `sync()` | integration (store) | `cargo test -p slicecache-store-slicefs --test store a_blob_reads_before_the_sync` | new |
| DUR-01 | Immediate mode unchanged (all current `commit.rs` tests, esp. `a_put_is_not_acknowledged_before_its_sync_ends`, commit.rs:268) | unit | `cargo test -p slicecache-core commit::` | yes |
| DUR-01 (criterion 2) | No sync wait in the wall time of a miss | measurement (harness) | `scripts/measure/...` after Phase 11 | manual checkpoint, end of phase |
| DUR-02 | `stop()` commits pending puts at once (interval not elapsed) | unit | `... stop_commits_the_pending_puts_without_the_interval` | new |
| DUR-02 | A put sent after `Stop` is committed or refused, never dropped after an ack | unit | `... a_put_after_the_stop_message_is_not_lost` | new |
| DUR-02 | `Engine::stop` syncs every acknowledged lazy put (MemStore `reopen` afterwards still has them) | unit (engine) | `cargo test -p slicecache-core --test engine lazy_stop` | new |
| DUR-02 | SIGTERM after lazy puts with interval 1 h: restart, every key a hit | integration (real daemon) | `cargo test -p slicecache --test durability sigterm_keeps_every_lazy_put` | new file `tests/durability.rs` |
| DUR-02 | `sccache --stop-server` after puts: restart, hits (drain on Engine drop) | integration | `cargo test -p slicecache --test durability stop_server_keeps_every_lazy_put` | new; needs the sccache test setup (`tests/sccache.rs` has the pattern) |
| DUR-02 | A collection forces a commit first; a put in the gap is counted | unit | `... a_collection_commits_the_pending_puts_first` | new |
| DUR-03 | Reopen before the sync: slot removed, no index entry, `lost_puts` counted, key is a miss | unit (`MemStore::reopen`) | `... a_reopen_before_the_sync_loses_and_counts_the_put` | new |
| DUR-03 | Failed sync, failed `put_many`: counted, next batch works (like `check_failed_group`, commit.rs:329) | unit | `... a_failed_lazy_batch_counts_its_puts` | new |
| DUR-03 | Recovery: log with keys A (index has same root), B (no entry), C (older root), torn last line, garbage line, duplicate key: count = B + C; log empty afterwards | unit (`MemPendingLog`, `MemIndex`) and file part with `tempfile` | `cargo test -p slicecache pending_log` | new |
| DUR-03 | A put never synced is `Missing` after the store opens again (drop the `SliceStore`, open the folder again) | integration (store) | `cargo test -p slicecache-store-slicefs --test reopen an_unsynced_put_is_gone_after_a_restart` | new |
| DUR-03 | A pack cut short or with a changed tail: every read is `Missing`/`Damaged`, never different bytes (the plan "adds a test for it", CONTEXT) | integration (store) | `cargo test -p slicecache-store-slicefs --test store a_pack_cut_short_is_a_miss` | new; `tests/damage.rs` (daemon level) has the changed-byte and lost-pack cases |
| DUR-03 | Real SIGKILL, lazy, interval 1 h, 12 small puts (about 1.2 MB, below the 8 MiB pack size so nothing is auto-uploaded): after restart every key is a miss or a hit with exact bytes; `lost_puts` is at least the number of misses among acknowledged keys and at most the number of attempted keys | integration (real daemon + `kill9`) | `cargo test -p slicecache --test durability sigkill_loses_whole_puts_and_counts_them` | new |
| DUR-03 | Real SIGKILL with short interval and 6 parallel putters (copy of `every_acknowledged_put_survives_sigkill_during_puts`, daemon.rs:55) : each acknowledged key is hit-with-exact-bytes or miss; wait for `pending_puts == 0` once before the kill so at least one key is a durable hit | integration | `... sigkill_during_puts_never_serves_wrong_bytes` | new |
| DUR-03 | Docs state the rule | doc check | `grep -q "SIGKILL" docs/durability.md` in the plan's verify step | new doc |
| DUR-04 | Flag beats env beats file beats default; unknown value is refused with the config path in the message | unit (`config.rs` tests) | `cargo test -p slicecache config::` | add to existing module |
| DUR-04 | `default_durability("macos")` is lazy; `("linux")` is immediate until the measurement note exists, then per the doc | unit | `cargo test -p slicecache default_durability` | new |
| DUR-04 | New env names are in `SERVER_SETTINGS` | unit | existing `each_setting_is_passed_to_the_server...` | yes (config.rs:592) |
| DUR-04 | Linux numbers recorded | manual checkpoint | `orb -m slicecache-a python3 ...fsync-bench.py` in daytime via `measure_gate 2 --no-wait` | new doc `docs/measurements/durability.md` |

### Sampling Rate
- **Per task commit:** `nice -n 15 cargo test -j 4 -p slicecache-core`
- **Per wave merge:** the full suite command above
- **Phase gate:** full suite green, the Linux measurement note present, then `/gsd-verify-work`

### Wave 0 Gaps
- [ ] `MemPendingLog` in `mem.rs`; `PendingLog` trait in `slicecache-api`
- [ ] `MemIndex` hook to hold an index commit (for the "slot goes after the index write" test), next to `fail_next_commit` (mem.rs:509)
- [ ] `Stats.lost_puts` and `pending_puts`: update `api lib.rs:354-` struct, `slicecache/src/lib.rs:153` text lines, `tests/stats.rs:62,97`, `core/tests/engine.rs:447`
- [ ] Harness default `SLICECACHE_DURABILITY=immediate` in `Sandbox::client()`
- [ ] New `crates/slicecache/tests/durability.rs`
- [ ] Update every `Limits`/`GroupCommit::start` literal listed in Pitfall 7

## Security Domain

> `security_enforcement` is `true` (ASVS level 1, block on high) in `.planning/config.json`.

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | no new interface; sockets stay private (existing `check_private`) |
| V3 Session Management | no | — |
| V4 Access Control | yes (files) | `pending.log` mode 0600 in the 0700 store folder (`private_dir`, folder.rs:195) |
| V5 Input Validation | yes | The log is read at start: bounded line length, strict hex parse, skip bad lines, never panic; config value `durability` parsed to an enum, unknown value refused |
| V6 Cryptography | no | hash checks already in SliceFS and in `push_chunk` |
| V7 Error handling and logging | yes | A failed log append or a loss is a warn line with counts, no key bytes beyond what the log holds |
| V12 Files | yes | temp file + rename for the log rewrite, same folder, no path from input |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Wrong bytes served from the pending map | Tampering | The map holds only roots; bytes come from `open_checked` (full read + hash) |
| Corrupt or hostile `pending.log` (local file in a 0700 folder) | Tampering | Parse defensively; the worst case is a wrong loss count, never a served byte |
| Unbounded pending backlog (disk stall) | Denial of service | Back-pressure at 4 times the count limit (Pitfall 6) |
| Acknowledged put silently lost | Repudiation | `lost_puts` counter, warn lines, docs rule |
| Stale index entry served instead of the newer acknowledged put | Tampering/Integrity | Map before index (flag 1) |

## Project Constraints (from CLAUDE.md)

- Language Rust; SliceFS crates reused as pinned git dependencies (`tag`, never a bare version string).
- Each part is a trait with implementations injected by one composition root from config (flags, env, TOML); **no globals, no static state**. So: `PendingLog` is a trait, the pending map is owned by the engine, the per-OS default is a pure function called by the root.
- Testing: in-memory parts and a virtual clock. Use `MemStore`, `MemIndex`, `VirtualClock`; do not add a second clock (wrap `Clock`).
- Reusable parts go in small crates with stable traits (the pending log stays internal; no new crate).
- Process: git-flow, feature branches into `develop` by PR; all repo edits go through a GSD workflow.
- Memory notes of the owner that apply: cap build parallelism (`-j 4`, max `-j 8` under `nice -n 15`); run only the builds a plan needs; use `measure_gate` and the quiet hours for measurements; write plain, short English in docs and messages.

## Sources

### Primary (HIGH confidence, read this session)
- `/Users/alexanderfedin/projects/slicecache/crates/slicecache-core/src/{commit.rs,engine.rs,mem.rs,fetch.rs,evict.rs,room.rs,lib.rs}`
- `.../crates/slicecache-store-slicefs/src/{lib.rs,folder.rs}` and `tests/{reopen.rs}` (names)
- `.../crates/slicecache/src/{daemon.rs,config.rs,http.rs,client.rs,sccache_main.rs,late_cache.rs}`, `tests/{daemon.rs,common/mod.rs,damage.rs}`
- `.../crates/slicecache-api/src/lib.rs` (Error, Root, Entry, Blob, Clock, Cache, Stats)
- `.../third_party/sccache/src/{server.rs,lib.rs,cache/storage.rs}`
- SliceFS v2.8.0 at `~/.cargo/git/checkouts/slicefs-addde8c13f9e745f/39f38ad/crates/{storage-engine/src/{writer.rs,pack.rs,reader.rs,store.rs},storage/src/{shared_dir.rs,local.rs},chunk-store/src/{engine.rs,lib.rs}}`; compared with `223f7a6` (v2.7.0)
- `.planning/{phases/12-lazy-durability/12-CONTEXT.md,ROADMAP.md,REQUIREMENTS.md,config.json,research/{SUMMARY,ARCHITECTURE,PITFALLS}.md}`, `scripts/measure/lib.sh`
- Read-only commands on `slicecache-a` (`orbctl list`, `python3 --version`, `findmnt`, `df -T`), `orb --help`

### Secondary (MEDIUM)
- redb-5.0.1 source grep (`db.rs:2641`, `transactions.rs:944-2050`): sync backend and two-phase option exist; exact count per commit not read

### Tertiary (LOW)
- launchd and systemd stop timeouts, tokio `close` semantics (A6, A7): not checked

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH, no new packages
- Architecture: HIGH for the commit order, SliceFS behaviour and the list of traps; MEDIUM for the sccache-server drain (needs a spike)
- Pitfalls: HIGH (each cites code)
- Defaults and Linux decision: LOW to MEDIUM (assumed numbers, one VM)

**Research date:** 2026-12-26
**Valid until:** 2027-01-25 for the code facts (until `commit.rs`, `engine.rs` or the SliceFS pin change); the defaults stay open until the Linux measurement is done
