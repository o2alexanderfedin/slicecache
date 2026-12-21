# Roadmap: slicecache

## Overview

Milestone 1 is a measurement spike. It first measures, offline, how much an aged sccache cache shrinks in a SliceFS chunk store. Then it builds just enough of slicecache to repeat the question on a real build: a local daemon on the SliceFS store, an sccache storage route on one machine, chunk exchange between peers over libp2p, and a two-machine LAN run. There is no fixed pass bar. Each measurement phase is done when its figures are recorded, and the full design is decided from the numbers.

## Phases

**Phase Numbering:**
- Integer phases (1, 2, 3): Planned milestone work
- Decimal phases (2.1, 2.2): Urgent insertions (marked with INSERTED)

Decimal phases appear between their surrounding integers in numeric order.

- [x] **Phase 1: Aged-Cache Dedup Measurement** - Offline numbers for an aged sccache cache in a SliceFS store, stored as written and with zstd decoded (completed 2026-12-18)
- [x] **Phase 01.1: Target Folder Sharing Test** - Numbers for sharing `target/` between worktrees without a mount, and what that means for the daemon (INSERTED, completed 2026-12-18)
- [x] **Phase 2: Local Cache Daemon** - Daemon from config on the SliceFS store, durable puts, injected parts, in-memory tests, `slicecache stats` (completed 2026-12-19)
- [x] **Phase 02.1: Share Target Command** - `slicecache share-target` shares equal disk blocks between the `target/` folders of worktrees (INSERTED) (completed 2026-12-19)
- [ ] **Phase 3: Single-Machine sccache Cache** - slicecache is the storage layer inside sccache, with no HTTP and no sccache compression; it gets hits, keeps each chunk one time, fails open
- [x] **Phase 03.1: Cache Test Programs** - Test programs and other linked programs come from the cache, when the linker reports all files it read (INSERTED) (completed 2026-12-19)
- [x] **Phase 03.2: Size Limit** - The cache stays near a size that the user sets, and shrinks when the disk is nearly full (INSERTED) (completed 2026-12-19)
- [x] **Phase 03.3: Share Across Folders** - A worktree is another machine: slicecache sets SCCACHE_BASEDIRS itself, so worktrees and clones share libraries and programs, with no setting (INSERTED) (completed 2026-12-21)
- [x] **Phase 4: libp2p Peer Exchange** - Peers found by mDNS or a fixed list; a local miss fetches only missing chunks from peers, each checked by BLAKE3
- [x] **Phase 04.1: Simple Setup** - One command installs slicecache and switches it on for all cargo projects of the user (INSERTED) (completed 2026-12-19)
- [x] **Phase 5: Two-Machine LAN Spike** - Run on two machines: data moved and warm-build time on the second machine, with run controls stated (completed 2026-12-19)

## Phase Details

### Phase 1: Aged-Cache Dedup Measurement
**Goal:** As a developer, I want to measure an aged sccache cache in a SliceFS store, so that real dedup numbers guide the design.
**Mode:** mvp
**Depends on**: Nothing (first phase)
**Requirements**: MEAS-01, MEAS-02, MEAS-03, MEAS-04
**Success Criteria** (what must be TRUE):
  1. Developer can fill one sccache cache from about 20 consecutive commits of one Rust project (one path, one toolchain) and record its plain size
  2. Developer can store that cache in a SliceFS chunk store in two modes, as sccache wrote it (zip + zstd) and with zstd decoded before chunking, and record the stored size for each mode; no daemon is needed
  3. The report shows, for each mode, whole-entry duplicates, chunk dedup and compression as separate figures, plus apparent size, allocated size and index size
  4. The report states whether compiling the same input twice gives byte-identical sccache entries
**Plans**: 5/5 plans complete

Plans:
**Wave 1**
- [x] 01-01-PLAN.md — Walking skeleton: Cargo workspace, `slicecache-measure ingest` raw mode end to end (cache -> SliceFS store -> pack tables -> JSON accounting), guards, CI job
- [x] 01-02-PLAN.md — Fill and determinism scripts; run the 20-commit SliceFS fill (develop ending at 7cc309de) and the same-commit double build; publish their records

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 01-03-PLAN.md — Decoded mode (zstd decoded, re-packed Stored), all three profiles and zstd level in both modes, order-independent duplicates

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 01-04-PLAN.md — `compare` subcommand; member-level MEAS-04 comparison of the two determinism caches

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 01-05-PLAN.md — Matrix runs (fresh and aged snapshot, 13 runs), generated tables, report in docs/measurements/

### Phase 01.1: Target Folder Sharing Test (INSERTED)

**Goal:** As a developer, I want to know how much disk and time worktrees can save on `target/` without a mount, so that the daemon is designed for it or not.
**Mode:** mvp
**Depends on**: Phase 1
**Requirements**: MEAS-05, MEAS-06
**Success Criteria** (what must be TRUE):
  1. A report gives disk use, CPU time and the number of crates compiled for a new SliceFS worktree, with each method tested: normal build, cloned `target/`, one shared `target/`, and replacing equal files with clones
  2. The report compares each method with the chunk store figures (one worktree 4.1 GiB, two at one commit 0.95 GiB)
  3. The report names the method to support, if any, its risks, and what changes in the daemon
**Plans**: none (a measurement spike, run directly)

### Phase 2: Local Cache Daemon
**Goal:** As a developer, I want to run a daemon that stores and returns entries durably on one machine, so that sccache and peers can rely on it.
**Mode:** mvp
**Depends on**: Phase 1
**Requirements**: CORE-01, CORE-02, CORE-03, CORE-04, CORE-05, CORE-06, CORE-07
**Success Criteria** (what must be TRUE):
  1. Developer can start the daemon from flags, environment variables and a TOML file; one composition root builds it, with no globals or static state
  2. An entry put under an opaque tool key comes back byte-identical from a get for that key, and its chunks are in a SliceFS store on disk, used as a library pinned to a git tag (no FUSE mount)
  3. After a put returns success, the daemon can be killed and restarted, and a get for the same key still returns the same bytes
  4. Every part the spike uses (`ChunkStore`, `Chunker`, `Transport`, `Discovery`, `PeerLookup`, `ActionCache`, `Frontend`, `Clock`) is a trait with an injected implementation and an in-memory one, and tests run on a virtual clock
  5. `slicecache stats` prints hits, misses, and bytes served from the local store and from peers, in text and in JSON
**Plans**: 4/4 plans complete

Plans:
**Wave 1**
- [x] 02-01-PLAN.md — Tracer: five crates, real daemon on a SliceFS store, `put` and `get` over a private Unix socket, SIGKILL and restart, one daemon for each store, CI guards

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 02-02-PLAN.md — Engine on in-memory parts and a virtual clock: every fault is a miss, group commit, peers asked after a local miss, counters

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 02-03-PLAN.md — SliceFS adapter: store header, chunk sizes by namespace, lease renewal and reopen, lost and damaged packs, the index opens again after an I/O error, one contract for both implementations of a part

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 02-04-PLAN.md — Config from flags, environment and TOML; `slicecache stats` in text and JSON; README

### Phase 02.1: Share Target Command (INSERTED)
**Goal:** As a developer with several worktrees, I want to share equal disk blocks between their `target/` folders with one command, so that each extra worktree needs much less disk.
**Mode:** mvp
**Depends on**: Phase 2
**Requirements**: DISK-01, DISK-02, DISK-03
**Success Criteria** (what must be TRUE):
  1. A first test reports the disk saved with incremental builds on, and for worktrees at different commits, before the command is built
  2. `slicecache share-target` run on two SliceFS worktrees frees disk space and reports how much; all file contents, dates, permissions and hard links stay the same, and the next `cargo build` compiles nothing
  3. The command refuses to run while a build uses one of the folders, and an interrupted run leaves every file complete
  4. On a file system that cannot share blocks, the command says so and changes nothing
**Plans**: 1/1 plans complete

Plans:
- [x] 02.1-01-PLAN.md — `slicecache share-target`: content matching, cargo locks, clone and compare, tests on APFS and Btrfs

### Phase 3: Single-Machine sccache Cache
**Goal:** As a developer, I want sccache to store its cache in slicecache, so that rebuilds hit and each chunk is kept one time.
**Mode:** mvp
**Depends on**: Phase 2
**Requirements**: SCC-01, SCC-02, SCC-03, SCC-04, SCC-05
**Success Criteria** (what must be TRUE):
  1. One process runs the sccache server with slicecache as its injected storage, and sccache's own disk cache is off; a second clean build of the same commit gets cache hits from slicecache
  2. sccache passes uncompressed entries to slicecache and gets them back uncompressed (its zip is only a container); the time of a warm build is measured before and after this change, and with incremental builds on and off
  3. With no peer and no backend configured, slicecache works as a local cache: putting an entry whose chunks are already stored adds no new chunk data
  4. When slicecache fails or times out during a build, the sccache build still finishes by compiling locally; the failure is a cache miss, never a build error
  5. slicecache and SliceFS are built through slicecache every day on the owner's machine, one setting turns it off, and `slicecache stats` shows the hits and bytes saved
**Plans**: none (built directly, see 03-SUMMARY.md)

### Phase 03.1: Cache Test Programs (INSERTED)
**Goal:** As a developer, I want test programs to come from the cache, so that a clean build with all tests does not link each of them again.
**Mode:** mvp
**Depends on**: Phase 3
**Requirements**: SCC-06
**Success Criteria** (what must be TRUE):
  1. After a clean, `cargo test` gets its test programs from slicecache, and they run and pass
  2. A change of any file that the linker read, or a new file where it looked and found none, gives a new link and never an old program
  3. A failure in a cached test program still shows its line numbers
  4. The time of a clean SliceFS build with a full cache and the size of the store are measured with this on and off
**Plans**: 1 plan

Plans:
- [x] 03.1-01-PLAN.md — The linker's report as part of the cache entry, in our fork of sccache

### Phase 03.2: Size Limit (INSERTED)
**Goal:** As a developer, I want the cache to stay near a size that I set, so that I can use it every day and never clean it by hand.
**Mode:** mvp
**Depends on**: Phase 3
**Requirements**: EVICT-01, EVICT-02
**Success Criteria** (what must be TRUE):
  1. Over the limit, the least recently used entries go, and the disk space of their own chunks is free again
  2. Each entry that stays can be read as a whole, also when other builds read and write meanwhile and when the process is killed in the middle
  3. A removal after a kill does not wait for the dead process
  4. A store of an earlier version works
  5. When other programs fill the disk, the cache gets smaller by itself; there is no setting for this
**Plans**: 1 plan

Plans:
- [x] 03.2-01-PLAN.md — Order of use in the index, an eviction policy, and the collector of SliceFS

### Phase 03.3: Share Across Folders (INSERTED)

**Goal:** As a developer with several worktrees, clones or AI agents, I want a build in a new folder to get its libraries and test programs from the cache, so that the same code compiles one time, not one time per folder.
**Mode:** mvp
**Requirements**: SHARE-01, SHARE-02, SHARE-03, SHARE-04
**Depends on:** Phase 3, Phase 03.1
**Success Criteria** (what must be TRUE):
  1. With no setting, a clean build of SliceFS (`cargo build --workspace --all-targets`) in a second clone at the same commit gets more compiles from the cache than 0.2.0 (290 of 564), through the same mechanism as between machines (D-09). Measured: 529 of 564; the 35 misses all read their folder through `env!`.
  2. A compile whose code reads its folder (`env!`, `option_env!`) keeps that path in its key and never hits in another folder. `env!("OUT_DIR")` is keyed without its folder, as upstream sccache does between machines, but a crate whose outputs keep the `OUT_DIR` gets a key per folder (D-09).
  3. (Dropped by D-09: outputs keep the paths of the folder that built them, as between machines.)
  4. (Dropped by D-09.)
  5. A test proves that worktree B never runs code of worktree A: same crate names, one changed line, B builds and runs its own code.
**Plans:** 2/2 plans executed

Plans:
**Wave 1**
- [x] 03.3-01-PLAN.md — tracer: remap of the project and target folders, key without folders, env-deps as they are; libraries shared between folders

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 03.3-02-PLAN.md — programs: relative debug map, key item 11, moved link record; B never runs code of A; SliceFS two-clone measurement and report
- [x] D-09 rework (after verification): SCCACHE_BASEDIRS set by slicecache; programs through the same basedirs; remap removed

### Phase 4: libp2p Peer Exchange
**Goal:** As a developer, I want nodes to find peers over libp2p and fetch only missing, verified chunks, so that a miss is served by a peer.
**Mode:** mvp
**Depends on**: Phase 3
**Requirements**: NET-01, NET-02, NET-05, NET-06, NET-07, NET-08
**Success Criteria** (what must be TRUE):
  1. Two nodes (two on one host is enough for this phase) connect over libp2p QUIC, and over TCP when QUIC is blocked; each node keeps the same peer ID across restarts
  2. Nodes find each other by mDNS on one LAN and from a fixed list of peers in config (the DHT and rendezvous come in a later milestone); each method is a `Discovery` implementation that config switches on or off
  3. When node B misses an entry that node A has, B asks its peers for the entry first, then fetches only the chunks it lacks, in batches, and `slicecache stats` on B shows the bytes served from peers
  4. A peer that does not answer within the per-peer deadline does not hold B's get past that deadline
  5. A chunk from a peer whose BLAKE3 hash does not match its ID is rejected and counted, the get becomes a miss, and the bad chunk is not stored
**Plans**: 1
- [x] 04-01-PLAN.md — peers over libp2p, chunk exchange, group key

### Phase 04.1: Simple Setup (INSERTED)
**Goal:** As a developer, I want one command that installs slicecache for all my projects, so that I configure nothing in each project.
**Mode:** mvp
**Depends on**: Phase 4
**Requirements**: OPS-05
**Success Criteria** (what must be TRUE):
  1. One command installs the programs and switches the cache on; two projects with no settings of their own then use one cache
  2. The same command with one option makes a group key, or takes one
  3. One command switches it off, and settings of the user are never changed
**Plans**: 1 plan
- [x] 04.1-01-PLAN.md — `slicecache setup` and `install.sh`

### Phase 5: Two-Machine LAN Spike
**Goal:** As a developer, I want measured data moved and build time on a second LAN machine, so that I can decide the full design.
**Mode:** mvp
**Depends on**: Phase 4
**Requirements**: SPIKE-01, SPIKE-02, SPIKE-03, SPIKE-04
**Success Criteria** (what must be TRUE):
  1. Machine A builds a commit with sccache through slicecache, then machine B on the same LAN builds the same commit
  2. The report records the bytes moved between A and B against the raw size of the entries B used
  3. The report records B's build time against a cold build (about 125 s) and a local warm build (about 38 s), with cache-hit counts
  4. The report states how the runs were controlled: cold OS page cache, wired LAN against Wi-Fi, and identical paths through sccache base dirs
**Plans**: 1
- [x] 05-01-PLAN.md — build on A, then on B, at three network speeds

## Progress

**Execution Order:**
Phases execute in numeric order: 1 → 1.1 → 2 → 2.1 → 3 → 3.1 → 3.2 → 3.3 → 4 → 4.1 → 5

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Aged-Cache Dedup Measurement | 5/5 | Complete    | 2026-12-18 |
| 1.1. Target Folder Sharing Test | - | Complete | 2026-12-18 |
| 2. Local Cache Daemon | 4/4 | Complete    | 2026-12-19 |
| 2.1. Share Target Command | 1/1 | Complete    | 2026-12-19 |
| 3. Single-Machine sccache Cache | no plan files | Built; daily use on SliceFS is open | - |
| 3.1. Cache Test Programs | 1/1 | Complete | 2026-12-19 |
| 3.2. Size Limit | 1/1 | Complete | 2026-12-19 |
| 3.3. Share Across Folders | 2/2 (plans of the dropped design; D-09/D-10 rework) | Complete | 2026-12-21 |
| 4. libp2p Peer Exchange | 1/1 | Complete | 2026-12-19 |
| 4.1. Simple Setup | 1/1 | Complete | 2026-12-19 |
| 5. Two-Machine LAN Spike | 1/1 | Complete | 2026-12-19 |
