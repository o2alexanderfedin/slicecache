# Phase 12: Lazy Durability - Context

**Gathered:** 2026-12-26
**Status:** Ready for planning

<domain>
## Phase Boundary

A put answers the client before the disk sync. Data is written to the store first, the reply goes out, and the existing group commit (`crates/slicecache-core/src/commit.rs`) syncs later in a batch and then writes the index entry. A get of a new entry before its sync is a hit with the correct bytes. A graceful stop or restart syncs every acknowledged put. After SIGKILL an acknowledged put can be lost only as a whole index entry, which is then a miss; no wrong or partial bytes are ever served, and the losses are counted. The sync mode is set in the config. The default is `lazy` on every OS (owner decision 2026-12-27); the measured sync times are the reason. Requirements: DUR-01 to DUR-04. Not in scope: direct mode (Phase 13), peer fetch changes (Phase 14), output clone or hard links (OUT-01).

</domain>

<decisions>
## Implementation Decisions

### Owner decisions (from milestone setup, 2026-12-25)
- CORE-05 is relaxed for the index under SIGKILL: an acknowledged put can lose its index entry and is then a miss. A graceful stop still syncs everything (option B of research decision 4)
- redb `Durability::None` is not used for acknowledged puts
- Owner decision 2026-12-27 (plan 12-07): the default durability is `lazy` on both macOS and Linux. Later the same day (quick task `20261227-settings-help-config`) the owner made it `lazy` on every OS, so other systems are lazy too, with no measured number of their own. Reason in the owner's words: "on different hardware it can be quite beneficial, while for cache we do not care that much to store reliably." A lost put is only a miss (counted in `lost_puts`); `durability = "immediate"` / `SLICECACHE_DURABILITY=immediate` keeps the old behavior
- Owner ratified 2026-12-26: [Overwritten key] (a get after a lost newer put may return the older acknowledged entry of the same key) and [Fault reopens] (fault reopens started by SliceFS drop unsynced puts; they are counted in `lost_puts`, always a miss)

### Decided autonomously
- [Design] Q: "How is the ack moved before the sync?" → Selected: "design A of the research: the put is acknowledged after its last byte is in the store; the group commit keeps the order data, sync, index entry; only the reply moves earlier" — keeps the existing invariant that an index entry never points to data that is not durable
- [Reads before sync] Q: "How is a new entry a hit before its index entry exists?" → Selected: "an in-memory pending map from entry key to root, owned by the engine and injected (no static); a get checks the index, then the pending map; the map entry is removed after the index write" — SliceFS serves blobs from open packs before the sync (checked in research), so no SliceFS change is needed for reads in the same handle
- [Sync trigger] Q: "When does a lazy batch sync?" → Selected: "after a fixed interval since the first pending put, or when the pending count reaches a limit, whichever comes first; both in the config; defaults chosen from the Phase 11 numbers" — reversible numbers; the virtual clock tests the timer
- [Mode setting] Q: "How is the mode named?" → Selected: "a config value `durability = \"immediate\" | \"lazy\"` with flag and env forms like the other settings; `Immediate` stays the mode for tests and for `slicecache put`" — follows the existing config layering
- [Default per OS] Q: "Which default?" → Selected: "macOS: lazy (F_FULLFSYNC is about 21 ms per sync and the put wait is 105 to 120 ms). Linux: measure `fsync` on an OrbStack Linux machine (`slicecache-a`) in daytime, then set the default; until measured, Linux stays immediate" — DUR-04 requires the measured number (superseded by the owner decision 2026-12-27: lazy on every OS)
- [Loss count] Q: "How does the daemon count losses after SIGKILL?" → Selected: "a small append-only log of pending keys (not synced on its own) is written before the ack; at start the daemon reads it, counts each key with no index entry as a lost put, then clears it; the count is in stats" — the log may itself be lost on power loss, so the count is a lower bound and the docs say so
- [Graceful stop] Q: "What does a stop do?" → Selected: "the stop path drains the queue, syncs, writes all index entries, and only then exits; a restart is a stop and a start" — DUR-02
- [Power loss] Q: "What about SliceFS after power loss without a sync?" → Selected: "the phase researcher reads SliceFS `v2.7.0` (pack write, `reopen`, `begin_collect` order) and states the behaviour; if a torn pack could yield bad bytes, the BLAKE3 check on every read already turns it into a miss, and the plan adds a test for it" — research flag from the roadmap
- [Tests] Q: "How is SIGKILL tested?" → Selected: "an integration test that starts the daemon binary, sends puts, kills it with SIGKILL, restarts it and checks each acknowledged key is a hit with the correct bytes or a miss, and that the loss count matches" — real process kill, no mock

### Revised after research (2026-12-26, autonomous)
- [Reads before sync, revised] Q: "Index first or pending map first?" → Selected: "pending map first, inside `Engine::find` (so the peer copy path sees it too); a slot is removed only by the commit code after `put_many` and `ended++`; a get never removes a slot; `IndexWrites::remove` stays index-only" — index-first has a false-miss race and can hide a newer pending put
- [Mode scope] Q: "Immediate for `slicecache put`?" → Selected: "no per-put mode: the mode is daemon-wide; tests set `SLICECACHE_DURABILITY=immediate` in the sandbox client where they need it; the existing SIGKILL tests run with immediate" — `Cache::put` is shared by all front ends
- [What a loss is] Q: "What does a SIGKILL lose?" → Selected: "unsynced data lives only in the open pack in memory, so a loss is the blob and the entry together; reads still check BLAKE3, so a loss is always a miss, never wrong bytes; the docs say so" — corrects the research note that only the index is lost
- [Handle drops] Q: "What about `begin_collect` and reopen, which drop unsynced puts?" → Selected: "force a group commit before `begin_collect` and before any reopen; whatever is still lost is counted in `lost_puts` and removed from the pending map"
- [sccache-server stop] Q: "How does the fork server path drain?" → Selected: "a synchronous drain in `Drop for Engine`, proven by an integration test through the real `--stop-server` and idle exit; if a spike shows `Drop` does not run on that exit path, add a small hook in the fork's shutdown and record it" — the fork exits without calling `Engine::stop`
- [Stop race] Q: "Puts after Stop?" → Selected: "close the receiver, drain it, run one last batch; a `Notify` wakes the batch wait so a stop does not sleep the interval"
- [Stats] Q: "Which counters?" → Selected: "`lost_puts` (one counter: start-time log count plus handle-drop losses) and `pending_puts` (current map size)"
- [Pending log] Q: "Format?" → Selected: "as the research proposes: one text line per put, append without fsync, behind a `PendingLog` trait with an in-memory part; rewritten after each batch, truncated on graceful stop; the SIGKILL test checks `misses among acked <= lost_puts <= attempted`"
- [Linux default] Q: "Rule for the Linux default?" → Selected: "lazy if the median group sync on the OrbStack Linux VM is at least 10 ms, else immediate; the doc labels the number as OrbStack btrfs, not bare metal; the benchmark runs in daytime through `measure_gate`" (superseded by the owner decision 2026-12-27: lazy on every OS; the rule and the numbers stay for information)
- [Back-pressure] Q: "Stalled disk?" → Selected: "when pending reaches 4 times the batch count limit, a put waits for the sync (falls back to immediate behaviour)"
- [Overwritten key] Q: "If a newer lazy put of a key is lost, may a get return the older acknowledged entry of that key?" → Selected: "yes: the older entry was an acknowledged put for the same key (the key is the hash of the inputs), so it is a valid hit, not wrong bytes; immediate mode has the same window for a crash before the newer ack; the docs say so and a test covers it" — success criterion 4 is read as "the bytes of an acknowledged put of that key, or a miss"
- [Fault reopens] Q: "Commit before every reopen?" → Selected: "commit before `begin_collect` only; reopens that SliceFS starts by itself after a fault (lost lease, failed write or sync, damaged read) have no hook and cannot keep the old handle's unsynced blobs, so those puts are counted in `lost_puts`; recorded as a deviation from [Handle drops], forced by the store design" — still always a miss, never wrong bytes
- [Measurement load] Q: "Linux fsync run beside builds?" → Selected: "the fsync benchmark runs only when no cargo build of this phase runs (after the wave-1 code plan ends), and `durability.md` records the load and the process count with the number"
- [Dependency] Phase 12 criterion 2 uses the `SLICECACHE_TIMINGS` records from Phase 11 plan 11-02; Phase 12 code work starts after Phase 11 code plans merge

### Claude's Discretion
- Field and type names, the pending log file format, exact default numbers (from Phase 11 data), and how the stats show the loss count

</decisions>

<code_context>
## Existing Code Insights

- `crates/slicecache-core/src/commit.rs`: `GroupCommit` queue and `IndexWrites`; the order data, sync, index, success is documented at the top
- `crates/slicecache-core/src/engine.rs`: `commit_blob`; the get path
- `crates/slicecache-core/src/mem.rs`: in-memory store and index with sync counters for tests
- `crates/slicecache-store-slicefs/src/lib.rs` (`fn sync`) and `folder.rs` (`sync_all`)
- `crates/slicecache/src/daemon.rs`: stop path and composition root
- Phase 11 adds `SLICECACHE_TIMINGS` stage records; the sync stage there shows the gain

</code_context>

<specifics>
## Specific Ideas

- The Phase 11 harness must show no sync wait in the wall time of a miss (success criterion 2); reuse its records instead of a new timer
- Linux `fsync` measurement runs on `slicecache-a` only, in daytime, through `measure_gate`

</specifics>

<deferred>
## Deferred Ideas

- Output clone or hard link (OUT-01)
- A synced intent log that keeps CORE-05 under SIGKILL (option A) — rejected for now by the owner's decision

</deferred>
