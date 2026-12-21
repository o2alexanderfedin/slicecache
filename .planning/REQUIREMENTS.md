# Requirements: slicecache

**Defined:** 2026-12-17
**Core Value:** The same bytes are stored and sent one time across builds, versions and machines, with no cache service to run: a machine gets what it lacks from its peers, and every chunk is checked by its hash.

## v1 Requirements

Milestone 1 is a measurement spike: build just enough to measure dedup and peer exchange, then decide the full design from the numbers. There is no fixed pass bar.

### Measurement (offline)

- [x] **MEAS-01**: Developer can fill one sccache cache from about 20 consecutive commits of one Rust project and record its plain size
- [x] **MEAS-02**: Developer can store that cache in a SliceFS chunk store and record stored size, both as sccache wrote it (zip + zstd) and with the zstd decoded before chunking
- [x] **MEAS-03**: The measurement report separates whole-entry duplicates, chunk dedup and compression, and shows apparent and allocated sizes plus index size
- [x] **MEAS-04**: The measurement checks whether identical compiler outputs give byte-identical sccache entries (compile the same input twice)
- [x] **MEAS-05**: A report says how much disk and build time several SliceFS worktrees can save on `target/` without a file system mount, for each method tested
- [x] **MEAS-06**: The report says which method, if any, slicecache should support, and what that changes in the daemon

### Core

- [x] **CORE-01**: One composition root builds the daemon from flags, environment and a TOML file; no globals or static state
- [x] **CORE-02**: The parts the spike uses are traits with injected implementations: `ChunkStore`, `Chunker`, `Transport`, `Discovery`, `PeerLookup` (which peers have an entry; the first version asks all connected peers), `ActionCache`, `Frontend`, `Clock`
- [x] **CORE-03**: `ChunkStore` is backed by the SliceFS chunk store as a library (git dependency pinned to a tag), not a FUSE mount
- [x] **CORE-04**: An action-cache index maps an opaque tool key to the stored entry's root object
- [x] **CORE-05**: A put that returned success survives a daemon restart (durability test)
- [x] **CORE-06**: Every part has an in-memory implementation, and tests run on a virtual clock
- [x] **CORE-07**: `slicecache stats` reports hits, misses, and bytes served from local store and from peers, in text and JSON

### Disk space of worktrees

- [x] **DISK-01**: `slicecache share-target` shares equal disk blocks between the `target/` folders of worktrees and reports the disk saved
- [x] **DISK-02**: It never changes file contents, dates, permissions or hard links, and cargo compiles nothing again because of it
- [x] **DISK-03**: It refuses to run during a build, is safe to interrupt, and says so when the file system cannot share blocks

### sccache front end

- [x] **SCC-01**: The sccache server runs in one process with slicecache and uses it through sccache's own `Storage` trait. The composition root passes the storage in. No HTTP, no mount, no second daemon
- [x] **SCC-02**: sccache does not compress what it gives to slicecache, and takes entries back uncompressed. Its zip stays as a thin container for the plain files. SliceFS compresses each new chunk one time
- [x] **SCC-03**: Any slicecache failure or timeout is a cache miss for sccache, never a build error (fail open)
- [x] **SCC-04**: With no peers, slicecache works as a local cache that keeps each chunk one time
- [ ] **SCC-05**: slicecache is used for the daily builds of slicecache and SliceFS on the owner's machine (dogfooding), with a one-line way to turn it off and `slicecache stats` as the record
- [x] **SCC-06**: Test programs and other linked programs come from the cache, but only while every file that the linker read is the same

### Share across folders

- [x] **SHARE-01**: The key of a Rust compile does not depend on the project folder or the target folder, with no setting; a second clone at the same commit gets its libraries from the cache
- [x] **SHARE-02**: A compile whose code reads a path (`env!`, `option_env!`) keeps that path in its key and never hits in another folder. `env!("OUT_DIR")` is keyed without its folder, as upstream sccache does between machines, but a crate whose outputs keep the `OUT_DIR` gets a key per folder (D-09, quick task 261221-fcy)
- [x] **SHARE-03**: Programs, test programs included, are shared between folders, and each folder checks its own files before it takes one (debug info clause dropped by D-09)
- [ ] ~~**SHARE-04**: Outputs hold no absolute path of the project or target folder~~ Dropped by D-09: outputs keep the paths of the folder that built them, as between machines

### Network (libp2p)

- [x] **NET-01**: Nodes connect over libp2p (QUIC, TCP fallback) behind the `Transport` trait, each with a persistent peer identity
- [x] **NET-02**: Nodes on one LAN find each other by mDNS
- [x] **NET-05**: Each discovery method is an implementation of the `Discovery` trait and can be switched on or off in config
- [x] **NET-06**: On a local miss, a node asks its peers for the entry first, then fetches only the chunks it lacks, in batches, with a deadline per peer
- [x] **NET-07**: Every chunk received from a peer is checked against its BLAKE3 ID; a bad chunk is rejected and counted, and the get becomes a miss
- [x] **NET-08**: Nodes can be given a fixed list of peer addresses in the config, for networks that block mDNS

### LAN spike

- [x] **SPIKE-01**: Two machines on one LAN run slicecache; machine A builds with sccache, then machine B builds the same commit
- [x] **SPIKE-02**: The report records bytes moved between the machines against the raw size of the entries B used
- [x] **SPIKE-03**: The report records B's build time against a cold build (about 125 s) and a local warm build (about 38 s), with cache-hit counts
- [x] **SPIKE-04**: The report states how the runs were controlled (cold OS page cache, wired LAN vs Wi-Fi, identical paths via sccache base dirs)

## v2 Requirements

Deferred to later milestones, after the spike numbers. Tracked but not in the current roadmap.

### Trust

- **TRUST-01**: Action-cache entries are signed (Ed25519); each machine keeps a list of trusted signers
- **TRUST-02**: Signer tiers: which signers may write entries a machine accepts (for example CI on main and own laptops, not PR runners)
- **TRUST-03**: An entry from an unknown signer is a miss, never an error
- **TRUST-04**: A short "add a machine" flow enrolls a public key; no trust on first use
- **TRUST-05**: A machine or CI role can be read-only (untrusted CI triggers never write)

### Eviction

- [x] **EVICT-01**: Each machine has a size limit and evicts entries by least recent use
- [x] **EVICT-02**: Unreferenced chunks are collected after eviction (SliceFS roots and collector); no entry is left pointing to missing chunks

### Discovery across networks

- **NET-03**: A node can register at a rendezvous point (any slicecache node the group chooses) and discover the nodes registered there
- **NET-04**: Nodes can find peers through a Kademlia DHT seeded from bootstrap peers in the config

### Resilience

- **RES-01**: Offline mode: no network call on the hot path when no peer is reachable
- **RES-02**: Circuit breaker per peer; a slow peer never slows a build past a short deadline
- **RES-03**: Peers on other networks through NAT traversal or a relay

### Backend

- **BACK-01**: Optional S3-compatible backend as an always-on copy, asked after peers (only after trust ships). It stores packs, not single chunks, through the SliceFS traits `SharedPacks` and `Values` (`storage-s3`)
- **BACK-02**: The same for Azure Blob Storage and Google Cloud Storage, after S3. The adapter belongs in SliceFS (o2alexanderfedin/slicefs#727)

### Front ends

- **FRONT-01**: ccache through its storage-helper protocol (C/C++, CUDA)
- **FRONT-02**: Go through a GOCACHEPROG helper
- **FRONT-03**: Gradle and Maven HTTP build caches (JVM, Kotlin, Scala via Gradle)
- **FRONT-04**: Turborepo and Nx remote cache HTTP APIs (JS/TS)
- **FRONT-05**: Remote Execution API cache (CAS + action cache) for Bazel, Buck2, Pants, sbt 2
- **FRONT-06**: BuildKit cache backend for Docker builds
- **FRONT-07**: A path for each language with no native hook (C#/F# MSBuild, others), chosen per language

### Operations

- **OPS-01**: GitHub Actions recipe (read-only for untrusted triggers), with a bytes-saved job summary
- **OPS-02**: `slicecache doctor` prints per-tool setup lines and warns about dedup killers
- **OPS-03**: Bytes-saved report separates dedup, peer and backend savings
- **OPS-04**: slicecache runs on Windows (x86-64 and ARM) and each release has programs for it. SliceFS needs the port first: its file code uses calls that only Unix has
- [x] **OPS-05**: One command installs slicecache and switches it on for all cargo projects of the user. One option shares the cache with other machines, and one command switches it off

## Out of Scope

| Feature | Reason |
|---------|--------|
| Redis backend | It is a service to run, and memory is expensive for build results. Peers, or one slicecache peer that is always on, do the same job. If a team ever needs it: chunks only, optional, in front of a durable store |
| A rewrite of sccache | We replace only its storage layer and its entry format, and reuse the rest |
| Remote execution | A scheduler and workers are a service to run; slicecache must need none |
| Hosted service, accounts, RBAC, web dashboard | Needs a service to run; CLI stats, config files and certificates do the job |
| FUSE mount on the hot path | Measured about 11% slower than direct disk |
| A new cache protocol | Every tool already has a hook; reuse it |
| Computing cache keys for tools, wrap-any-command caching | Key correctness is each tool's job; wrong keys give wrong builds that look fine |
| Shared-secret-only trust, bucket first-writer-wins | One leaked secret or one PR writer can poison everyone (CVE-2025-36852 "CREEP") |
| Public peer network | Public peers are untrusted and need abuse and privacy work |
| Phone-home telemetry | Breaks trust with groups that chose "no service" |
| Copying SliceFS code | Use its crates as dependencies |

## Traceability

Which phases cover which requirements. Updated during roadmap creation.

| Requirement | Phase | Status |
|-------------|-------|--------|
| MEAS-01 | Phase 1 | Complete |
| MEAS-02 | Phase 1 | Complete |
| MEAS-03 | Phase 1 | Complete |
| MEAS-04 | Phase 1 | Complete |
| MEAS-05 | Phase 1.1 | Complete |
| MEAS-06 | Phase 1.1 | Complete |
| CORE-01 | Phase 2 | Complete |
| CORE-02 | Phase 2 | Complete |
| CORE-03 | Phase 2 | Complete |
| CORE-04 | Phase 2 | Complete |
| CORE-05 | Phase 2 | Complete |
| CORE-06 | Phase 2 | Complete |
| CORE-07 | Phase 2 | Complete |
| DISK-01 | Phase 2.1 | Complete |
| DISK-02 | Phase 2.1 | Complete |
| DISK-03 | Phase 2.1 | Complete |
| SCC-01 | Phase 3 | Complete |
| SCC-02 | Phase 3 | Complete |
| SCC-03 | Phase 3 | Complete |
| SCC-04 | Phase 3 | Complete |
| SCC-05 | Phase 3 | Half: slicecache yes, SliceFS not yet |
| SHARE-01 | Phase 03.3 | Complete |
| SHARE-02 | Phase 03.3 | Complete |
| SHARE-03 | Phase 03.3 | Complete |
| SHARE-04 | Phase 03.3 | Dropped (D-09) |
| SCC-06 | Phase 03.1 | Complete |
| EVICT-01 | Phase 03.2 | Complete |
| EVICT-02 | Phase 03.2 | Complete |
| OPS-05 | Phase 04.1 | Complete |
| NET-01 | Phase 4 | Complete |
| NET-02 | Phase 4 | Complete |
| NET-05 | Phase 4 | Complete |
| NET-06 | Phase 4 | Complete |
| NET-07 | Phase 4 | Complete |
| NET-08 | Phase 4 | Complete |
| SPIKE-01 | Phase 5 | Complete |
| SPIKE-02 | Phase 5 | Complete |
| SPIKE-03 | Phase 5 | Complete |
| SPIKE-04 | Phase 5 | Complete |

**Coverage:**
- v1 requirements: 31 total
- Mapped to phases: 31
- Unmapped: 0 ✓

---
*Requirements defined: 2026-12-17*
*Last updated: 2026-12-18: no group size limit; `PeerLookup` added to CORE-02*
