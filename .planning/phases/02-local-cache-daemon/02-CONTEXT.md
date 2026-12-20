# Phase 2: Local Cache Daemon - Context

**Gathered:** 2026-12-18
**Status:** Ready for planning
**Mode:** auto (the user approved the phase; the choices below are defaults, checked against a spike)

<domain>
## Phase Boundary

A daemon on one machine that stores an entry under an opaque tool key and returns it byte-identical, also after a kill and a restart. Parts are injected traits with in-memory versions. `slicecache stats` reports hits, misses and bytes.

Not in this phase: the sccache front end and the decode step (Phase 3), any real network (Phase 4), signatures, eviction, `share-target` (Phase 2.1).

</domain>

<decisions>
## Implementation Decisions

### Crates and binary
- Few crates: `slicecache-api` (traits and plain types), `slicecache-core` (engine, in-memory parts, virtual clock for tests), `slicecache-store-slicefs` (SliceFS adapter), `slicecache-index-redb` (action cache), `slicecache` (the one binary: composition root, config, CLI). Split further only when a second user of a part exists. — **Reversibility:** reversible
- `slicecache-core` must not depend on SliceFS, redb, axum or libp2p. CI checks it with `cargo tree`.
- One binary with subcommands: `slicecache daemon`, `stats`, `put`, `get`. `put` and `get` exist to test and debug by hand.

### Config
- Order: flags, then environment (`SLICECACHE_*`), then TOML, then defaults. Only the binary reads the environment.
- The default store is in the cache folder of the user. Tests and measurements always set their own folder.

### Local API
- HTTP with axum over a Unix socket that only the user can open (mode 0600). It is a `Frontend`. Phase 3 adds the sccache route to the same stack. — **Reversibility:** reversible
- Keys are opaque bytes in a namespace (for example `sccache`). Put and get stream the body; memory use must not grow with the entry size.

### Store and durability
- Order of a put: write chunks and manifest, `ChunkStore::sync()`, commit the index entry to redb, then answer success. An entry in the index must never point to data that is not durable.
- **Group commit.** One `sync()` takes about 130 ms, so puts that arrive together share one sync and one index commit. Each put still waits for its own data to be durable.
- The daemon takes its own lock on the store folder. SliceFS lets two processes open one store, so it does not protect us. A second daemon stops with a clear message.
- The daemon renews the SliceFS lease on the clock (`Tuning::renew_every`). A lost lease (for example after the laptop slept) stops all later writes in SliceFS, so the daemon must open the store again and go on.
- No collector runs in this phase, so nothing is deleted.
- If the root or a chunk of an entry is missing or damaged, the get is a miss and the index entry is removed. It is never an error for the tool.
- The store folder has a small header file: format version, hash, and zstd level. A folder with another version is refused, not changed.

### Chunk size for each format
- The `Chunker` is chosen by namespace and passed to the store with each put. The default is 4/8/32 KiB. The spike shows that one SliceFS store holds data cut with different sizes and reads it back.
- The largest chunk of every profile must stay at or under the store maximum (32 KiB now).

### Traits for the network
- `Transport`, `Discovery` and `PeerLookup` are traits with in-memory versions now, and the engine asks `PeerLookup` after a local miss. With no peers the code path is the same and does no network call. Phase 4 may change these three traits; mark them as unstable.
- `PeerLookup` answers "which peers have this entry". The first real version (Phase 4) asks all connected peers.

### Clock and tests
- Our own small `Clock` trait in `slicecache-api`. One virtual clock for tests drives both our `Clock` and the SliceFS `Clock`.
- clippy `disallowed-methods` and `disallowed-types` block direct time, sleep, environment and global state outside the binary and the system clock.
- The durability test kills a real daemon process (SIGKILL) right after a put returns, starts it again and gets the same bytes.

### Stats
- Hits, misses, puts, errors, bytes served from the local store and from peers (0 for now), entry bytes against bytes on disk. Counted since the daemon started. Text and JSON.

### Claude's Discretion
- Names of types and modules, HTTP paths, the size of the blocking pool, the longest time that a group commit waits.

</decisions>

<spike_facts>
## Facts from a spike (SliceFS v2.7.0, macOS, 2026-12-18)

- Four files put with `FileWriter` and `sync()`, then `abort()` with no `close()`: a new process reopened the store in about 50 ms and read all four back correctly.
- The same after `kill -9` of a process that held the store open.
- A second process could open and read the store while the first held it.
- `put` + `sync()`: 127 ms for 500 bytes, 132 ms for 40 KB, 155 ms for 3 MB. Read: 13 ms for 3 MB.
- Chunks cut by the caller with 2/4/16 KiB (`ChunkProfile::ranges`, `ChunkStore::put`, `FileWriter::push_chunk`) read back correctly from a 4/8/32 store. `ChunkProfile::first_len` allows a streaming cut.
- Tag `v2.7.0` is commit `223f7a6683e9b4049b92f84efdd6920f4154e3c0`. The hash `0bb4071…` in STACK.md is the tag object.

</spike_facts>

<canonical_refs>
## Canonical References

- `.planning/ROADMAP.md` Phase 2, `.planning/REQUIREMENTS.md` CORE-01..07
- `docs/why.md` — the reasons and the rules (a miss is never an error)
- `.planning/research/ARCHITECTURE.md` — data flow, patterns 3 to 5, anti-patterns. It names iroh and many small crates; the decisions above win.
- `crates/slicecache-measure/src/store.rs` — working use of the SliceFS store

</canonical_refs>

<code_context>
## Existing Code Insights

- `slicecache-measure` already opens a SliceFS store, stores files and reads them back. Keep it working.
- CI has the `rust` job and the `branch-policy` check.

</code_context>

<deferred>
## Deferred Ideas

- Stats that survive a restart
- Start the daemon on demand, launchd and systemd units (look at it in Phase 3 for dogfooding)

</deferred>
