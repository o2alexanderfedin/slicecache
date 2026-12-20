# slicecache

## What This Is

slicecache is a build cache that keeps each piece of data one time (content-defined chunks on the SliceFS chunk store) and shares it peer to peer. It serves many languages and build tools — C/C++, Rust, Go, JVM, JS/TS, .NET, Scala, CUDA and Docker builds — through the cache hooks those tools already have, and later through the Remote Execution API. It needs no cache service and is meant for groups of any size: one developer with several machines, a team, a large organisation, and open-source projects whose contributors and CI runners help each other.

## Core Value

The same bytes are stored and sent one time across builds, versions and machines, with no cache service to run: a machine gets what it lacks from its peers, and every chunk is checked by its hash.

## Requirements

### Validated

(None yet — ship to validate)

### Active

Milestone 1 is a measurement spike; the rest are hypotheses for later milestones.

- [ ] Spike: two machines on one LAN share one sccache cache through chunk exchange; measure data moved and the warm-build time on the second machine (no fixed pass bar — decide from the numbers)
- [ ] Spike: aged-cache measurement — one cache filled from about 20 commits in a row; plain size against SliceFS store size
- [ ] Peers first: LAN discovery plus a static list of peers; exchange chunks by content ID; ask peers first, then the optional backend
- [ ] Works on one machine: with no peer and no backend it is a local cache that keeps each chunk one time
- [ ] Offline: a machine works from its local cache with no network
- [ ] Integrity: a chunk from any peer is checked against its BLAKE3 ID
- [ ] Trust: action-cache entries (build inputs to a result) are signed; each machine keeps a list of trusted signers
- [ ] Eviction: a size limit and least-recently-used order per machine
- [ ] Optional backend: S3-compatible object store as an always-on copy
- [ ] Front ends through native cache hooks: sccache and ccache (C/C++, Rust, CUDA), Go GOCACHEPROG, Gradle HTTP build cache and Maven build cache (JVM), Turborepo/Nx remote cache (JS/TS), BuildKit cache for Docker builds
- [ ] Front end: Remote Execution API cache (CAS and action cache) for Bazel, Buck2, Pants and other clients
- [ ] Languages with no native hook (for example C#/F# MSBuild, Scala): path chosen per language — REAPI-based build rules or a hook of our own

### Out of Scope

- A FUSE mount on the hot path — measured about 11% slower than direct disk; slicecache uses the chunk store as a library
- Replacing build tools or inventing new cache protocols where one exists — reuse sccache, REAPI, Gradle, Turborepo/Nx, BuildKit protocols
- Copying SliceFS code — use its crates as dependencies; generic missing parts go into SliceFS
- A hosted cache service — slicecache must work with no service to run or pay for

## Context

- Design: GitHub issue #1 (o2alexanderfedin/slicecache). Background and measurements: SliceFS issue #705 and PR #707.
- Measured on one macOS machine, SliceFS workspace: cold compile 125 s wall / 794 s CPU; full-cache compile 38 s / 153 s CPU; full cache set 296 objects, about 240 MiB.
- Dedup: an old sccache folder 8.4 GiB plain → 3.2 GiB in a SliceFS store; one `target/debug` 11.6 GiB → 3.7 GiB; one fresh cache of one build gives no gain (239 → 238 MiB). The gain comes from many builds, versions and machines.
- Chunking as in SliceFS: FastCDC 4/8/32 KiB, zstd, BLAKE3 IDs.
- Open questions:
  - sccache storage backend (OpenDAL) versus a local cache server; how sccache handles a slow backend
  - Tools that compress their entries (sccache, BuildKit layers in gzip/zstd) defeat chunk dedup — the cache may need the raw bytes
  - Peers on other networks: NAT traversal or a relay
  - Signing keys for action-cache entries (Ed25519?) and how a team adds a machine
  - Per-language path for tools with no native cache hook

## Constraints

- **Language**: Rust — SliceFS crates are reused as dependencies
- **Architecture**: each part is a trait (`ChunkStore`, `Chunker`, `Transport`, `Discovery`, `PeerLookup`, `Backend`, `ActionCache`, `TrustPolicy`, `EvictionPolicy`, `Frontend`, `Clock`) with implementations that one composition root injects from config (flags, env, TOML); no globals, no static state — so parts are swappable and testable
- **Testing**: in-memory parts and a virtual clock
- **Reuse**: parts other projects can use (content-addressed chunk exchange, signed action-cache entries, eviction policy) go into small crates with stable traits
- **Process**: git-flow — feature/bugfix into `develop`, release/hotfix into `main`, all by PR (enforced on GitHub)

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| P2P is the main transport; S3 optional | No cache service to run or pay for | — Pending |
| Chunk store used as a library, not a FUSE mount | FUSE measured about 11% slower | — Pending |
| Support a wide range of languages, Docker builds included | User goal: one cache for every build a group runs | — Pending |
| Reach languages through native hooks first, REAPI later, in phases | Reuse what tools already speak; REAPI then covers Bazel/Buck2/Pants languages | — Pending |
| Path for languages with no native hook decided per language | Effort and fit differ by ecosystem | — Pending |
| Milestone 1 is the LAN spike plus the aged-cache measurement, with no fixed pass bar | Decide the full design from real numbers | — Pending |
| libp2p is the peer layer from v1, with mDNS, rendezvous and Kademlia discovery, each behind the `Discovery` trait | User choice: node registration and discovery from the start; libp2p covers all three (research had proposed TCP, then iroh) | — Pending |
| No group size limit; the lookup of entries among peers is a part of its own (`PeerLookup`) | User choice. The first version asks all peers; a DHT lookup can replace it for large groups | — Pending |
| Milestone 1 finds peers by mDNS and a fixed list; DHT and rendezvous come later | User choice: all machines are on one network now | — Pending |
| Dogfooding starts in Phase 3 | User choice | — Pending |
| Never share or copy a `target/` folder between worktrees; share equal disk blocks instead | Cargo ran the code of the other worktree with no warning | — Pending |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-12-17 after initialization*
