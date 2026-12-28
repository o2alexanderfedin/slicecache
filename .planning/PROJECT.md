# slicecache

## What This Is

slicecache is a build cache that keeps each piece of data one time (content-defined chunks on the SliceFS chunk store) and shares it peer to peer. It serves many languages and build tools — C/C++, Rust, Go, JVM, JS/TS, .NET, Scala, CUDA and Docker builds — through the cache hooks those tools already have, and later through the Remote Execution API. It needs no cache service and is meant for groups of any size: one developer with several machines, a team, a large organisation, and open-source projects whose contributors and CI runners help each other.

Since v1.0 it works for Rust builds through sccache: a fork of sccache 0.21.0 runs in one process with slicecache and stores its entries through the sccache `Storage` trait. One command installs it for all cargo projects of a user. Machines with the same group key find each other over libp2p and get from a peer only the chunks that they do not have. The other front ends are still plans.

## Core Value

The same bytes are stored and sent one time across builds, versions and machines, with no cache service to run: a machine gets what it lacks from its peers, and every chunk is checked by its hash.

v1.0 supports this value. On an aged sccache cache the store needs 30% of the space that sccache uses. In the two-machine spike (two virtual machines on one Mac), machine B used entries of 1,417 MB and received 243 MB (17%) from machine A. The 17% comes from dedup and zstd together; the run does not separate them.

## Current State

v1.1 C/C++ Support shipped on 2026-12-25 as release 0.5.0 (archive: `milestones/v1.1-ROADMAP.md`, audit passed). C and C++ builds use slicecache through the linked sccache as the CMake compiler launcher, or through ccache with the `ccache-storage-slicecache` helper. abseil in a second worktree got 439 of 439 hits with no settings (stock sccache 6, stock ccache 2).

## Current Milestone: v1.2 Speed

**Goal:** Make slicecache much faster on cache hits and on misses, for C/C++ and Rust. To find how, study what ccache and sccache do and where slicecache spends its time.

**Target features (scope set after research):**
- A C/C++ hit that does not run the preprocessor (direct mode, as in ccache and sccache), and keeps sharing across folders and peers (CPP-06, #92)
- Lower cost on each hit and miss: fewer round trips to the daemon, and less cost for hashing, compression and chunking
- ~~Faster ways to write the output files (clone or hard link)~~: deferred (owner, 2026-12-25), see REQUIREMENTS OUT-01
- Less cost on a cold build: what slicecache adds to a compile that is not in the cache
- Faster fetches from peers
- A repeatable speed matrix (CPU and wall time) against stock ccache and sccache, at default settings

**Baseline:** abseil with a full cache uses 273 s of CPU in slicecache, 135 s in sccache and 133 s in ccache (144 s of the slicecache total is the preprocessor). On the clang2rust warm build, slicecache took 793 s and ccache 691 s. Rust (SliceFS) is already faster than sccache: 233 s against 1,214 s.

## Requirements

### Validated

- ✓ Aged-cache measurement: one sccache cache from 20 SliceFS commits, plus an aged cache of 8,604.8 MiB, stored in SliceFS; the report separates whole-entry duplicates, chunk dedup and compression (MEAS-01 to MEAS-04) — v1.0
- ✓ Worktree disk report and `slicecache share-target`: shared equal disk blocks give back 13.8 of 25.9 GiB on four SliceFS worktrees, with no change to contents, dates or links (MEAS-05, MEAS-06, DISK-01 to DISK-03) — v1.0
- ✓ Works on one machine: with no peer it is a local cache that keeps each chunk one time; 1,246 MB of entries use 321 MB of disk (CORE-01 to CORE-07, SCC-04) — v1.0
- ✓ sccache front end in one process through the sccache `Storage` trait, with no HTTP and no mount; sccache gives plain entries; a fault or timeout is a miss, never a build error (SCC-01 to SCC-03) — v1.0
- ✓ Daily use: slicecache and SliceFS build through slicecache; SliceFS warm build 334 of 334 hits, 103 s to 20 to 34 s (SCC-05) — v1.0
- ✓ Linked programs and test programs come from the cache while every file that the linker read is the same (SCC-06) — v1.0, **partial: macOS only**, the tests are `cfg`-gated
- ✓ Share across folders: a second clone gets its libraries and programs from the cache; a crate that reads its folder with `env!` stays per folder; a crate that keeps its `OUT_DIR` as data gets a key per folder (SHARE-01 to SHARE-03); a second SliceFS clone got 529 of 564 compiles from the cache — v1.0
- ✓ Eviction: a size limit (default 10 GiB) with least-recently-used order, and collection of chunks that no live entry needs (EVICT-01, EVICT-02) — v1.0
- ✓ Peers first: libp2p with QUIC and a TCP fallback, a persistent peer ID, mDNS and a fixed list behind `Discovery`; on a local miss a node asks its peers and copies only the chunks that it lacks (NET-01, NET-05, NET-08) — v1.0
- ✓ Integrity: each chunk from a peer is checked against its BLAKE3 ID; a bad chunk is rejected, counted and not stored (NET-07) — v1.0; the check is tested on the in-memory store only
- ✓ mDNS discovery on one LAN (NET-02) — v1.0, **partial:** the two machines of phase 5 found each other by mDNS, but `mdns_finds_the_peer` is `#[ignore]` (needs multicast), so CI does not run it
- ✓ Deadline on peer fetches (NET-06) — v1.0, **partial:** `FIND_WAIT` is 1 s per peer, but `COPY_WAIT` (30 s) is one deadline for the whole get, not one per peer
- ✓ One command installs slicecache for all cargo projects; one option shares the cache with other machines; one command switches it off (OPS-05) — v1.0, **partial:** the install URL (`releases/latest`) works only from release 0.2.0, and `install.sh` was tested on local files only
- ✓ C/C++ through the linked sccache: C and C++ compiles are cached with paths relative to the project root and correct dependency files; a second folder gets hits with no settings (HARN-01, HARN-02, CPP-01 to CPP-05) — v1.1
- ✓ C/C++ setup: `slicecache setup` sets the CMake compiler launcher, `--off` removes it, and setup warns about conflicts (CSET-01 to CSET-03) — v1.1
- ✓ C/C++ path defines: a `-D`/`-U` path value that the output does not use does not split the key per folder (rule K); extra roots (CPATH-01, CPATH-02, CPATH-04, CPATH-05) — v1.1
- ✓ ccache storage helper for ccache 4.13+, through the process that owns the store; `setup --ccache` (CCH-01 to CCH-05) — v1.1
- ✓ Measurement on real CMake projects on macOS and Linux and between two machines (CMEAS-01 to CMEAS-03) — v1.1
- ✓ A stopped, slow or full slicecache is a miss on both C/C++ paths; docs for both paths and their limits (CFLT-01, CFLT-02) — v1.1
- ✓ Two-machine spike: machine A builds, machine B builds the same commit; bytes moved and times recorded (SPIKE-01 to SPIKE-04) — v1.0, **partial:** two OrbStack Linux machines on one Mac and a virtual network (owner's choice), not two machines on one LAN; no cold page cache and no wired LAN against Wi-Fi run (SPIKE-01, SPIKE-04)

### Active

Next milestone candidates (v2 requirements in the archived `milestones/v1.0-REQUIREMENTS.md`). These are still hypotheses.

- [ ] Trust: action-cache entries are signed (Ed25519); each machine keeps a list of trusted signers; signer tiers; read-only roles; a short flow to add a machine (TRUST-01 to TRUST-05). Today each machine with the group key is trusted
- [ ] Offline: no network call on the hot path when no peer is reachable (RES-01)
- [ ] A circuit breaker per peer, so a slow peer never slows a build past a short deadline (RES-02); this also closes the NET-06 gap
- [ ] Peers on other networks: rendezvous, Kademlia DHT, and NAT traversal or a relay (NET-03, NET-04, RES-03). Today the transport is IPv4 only
- [ ] Optional backend: S3-compatible object store as an always-on copy, asked after peers, only after trust ships; then Azure Blob Storage and Google Cloud Storage (BACK-01, BACK-02)
- [ ] C/C++ preprocessor cache (direct mode) on the slicecache store, so a hit skips the preprocessor as with ccache (CPP-06, issue #92). On the clang2rust warm build slicecache took 793 s against 691 s for ccache
- [ ] Rust: share crates that use `env!("CARGO_MANIFEST_DIR")` only as a file path (CPATH-06, issue #67; GitHub milestone v1.3)
- [ ] CUDA through nvcc (CUDA-01, deferred from v1.1 by decision of 2026-12-21; issue #33 stays open for it)
- [ ] Front ends through native cache hooks: Go GOCACHEPROG, Gradle and Maven build caches, Turborepo/Nx remote cache, BuildKit cache for Docker builds (FRONT-02 to FRONT-04, FRONT-06; issues #34 to #36, #38)
- [ ] Front end: Remote Execution API cache (CAS and action cache) for Bazel, Buck2, Pants and other clients (FRONT-05)
- [ ] Languages with no native hook (for example C#/F# MSBuild, Scala): path chosen per language — REAPI-based build rules or a hook of our own (FRONT-07)
- [ ] Operations: CI recipe, `slicecache doctor`, a bytes-saved report, and Windows support (OPS-01 to OPS-04)
- [ ] Linked programs cached on Linux too (closes the SCC-06 gap); the phase 5 machines linked their programs themselves

### Out of Scope

- A FUSE mount on the hot path — measured about 11% slower than direct disk; slicecache uses the chunk store as a library
- Replacement of build tools, or a new cache protocol where one exists — reuse sccache, REAPI, Gradle, Turborepo/Nx, BuildKit protocols
- A copy of SliceFS code — use its crates as dependencies; generic parts that SliceFS does not have go into SliceFS
- A hosted cache service — slicecache must work with no service to run or pay for
- Redis backend — it is a service to run, and memory is expensive for build results. Peers, or one slicecache peer that is always on, do the same job
- Opt-in swap of path defines in the compiler output (CPATH-03, the "P" swap of phase 8.1) — dropped by owner decision on 2026-12-23: identical binaries must come from relative paths in the project, not from patched output
- Outputs with no absolute path of the project or target folder (SHARE-04) — dropped by D-09: outputs keep the paths of the folder that built them, as between machines
- A shared or copied `target/` folder between worktrees — cargo ran the code of the other worktree with no warning; slicecache shares equal disk blocks instead

## Context

- Design: GitHub issue #1 (o2alexanderfedin/slicecache). Background and measurements: SliceFS issue #705 and PR #707.
- Measured on one macOS machine, SliceFS workspace: cold compile 125 s wall / 794 s CPU; full-cache compile 38 s / 153 s CPU; full cache set 296 objects, about 240 MiB.
- Dedup: an old sccache folder 8.4 GiB plain → 3.2 GiB in a SliceFS store; one `target/debug` 11.6 GiB → 3.7 GiB; one fresh cache of one build gives no gain (239 → 238 MiB). The gain comes from many builds, versions and machines.
- Chunks as in SliceFS: FastCDC 4/8/32 KiB, zstd, BLAKE3 IDs.
- **State after v1.0 (2026-12-21):**
  - 8 crates: `slicecache`, `slicecache-api`, `slicecache-core`, `slicecache-index-redb`, `slicecache-measure`, `slicecache-net-libp2p`, `slicecache-sccache`, `slicecache-store-slicefs`. About 16,600 lines of Rust (a `wc -l` of `crates/**/*.rs`), not counted: the sccache fork in `third_party/sccache` (branch `slicecache-linked`).
  - Stack: SliceFS v2.7.0 crates, redb index, rust-libp2p 0.57 (QUIC, TCP, mDNS), tokio. Release branches 0.1.1 and 0.2.0 were merged.
  - Phase 1 numbers: the aged cache (7,413 files, 8,604.8 MiB) stores at 0.377 of its size as sccache wrote it and at 0.305 with the zstd members decoded. Whole-entry duplicates are only 3.3 MiB; chunk dedup gives the gain. 4/8/32 KiB is within 1.2% of the best chunk profile in all four cases.
  - Two builds of one commit do not give byte-identical sccache entries (138 of 387 differ), but only the zip member order differs.
  - SliceFS clean build with a full cache: 31 to 36 s with linked programs cached, against 64 to 71 s with them not cached (macOS). With no cache at all, a SliceFS build of `ad4351ad` took 103 s.
  - Two-machine spike (two OrbStack Linux machines on one Intel Mac, virtual network, slicecache debug build): no cache 47.5 s; empty cache with peer A 23.6 s; at 100 Mbit/s 36.9 s; full local cache 11.8 s. 804 of 809 hits, 0 wrong chunks. These numbers are not comparable with the 125 s and 38 s above.
- **State after v1.1 (2026-12-25):**
  - 9 crates (new: `slicecache-crsh`, the ccache storage-helper protocol). About 28,900 lines of Rust in `crates/` (a `wc -l` of all `.rs` files), not counted: the sccache fork in `third_party/sccache` (branch `slicecache-linked`).
  - Release 0.5.0 (C/C++ support). The owner's C++ project clang2rust builds through slicecache since 2026-12-25 (dogfood).
  - Measured (4 jobs, one Mac): a second folder got 439 of 439 hits for abseil and 102 of 102 for SQLite; an empty Linux VM built abseil from a peer in 45 s against 349 s with no cache, with 16% of the entries received.
  - Gap: on a C/C++ hit slicecache runs the preprocessor; sccache and ccache skip it (#92).
  - ccache bug found in the work: `-Xarch_<arch>` options are dropped when no `-arch` is given (ccache#1896); the owner submitted the fix as ccache#1897.
- **Open questions that v1.0 answered:**
  - sccache storage: no OpenDAL backend and no HTTP server. slicecache implements the sccache `Storage` trait in one process (decision of 2026-12-19).
  - Tools that compress their entries: for sccache the fork gives plain entries, and SliceFS compresses each new chunk one time. BuildKit layers are still open.
  - Slow backend: a fault or timeout is a miss. A put that does not end can hold a build up to `PUT_LIMIT` (60 s) before it is a miss.
- **Open questions still open:**
  - Peers on other networks: NAT traversal or a relay
  - Keys to sign action-cache entries (Ed25519?) and how a team adds a machine
  - Per-language path for tools with no native cache hook
- **Known technical debt (from the v1.0 audit):**
  - Near the size limit, new entries are not stored and space comes back slowly.
  - The review fixes W4, W5 and I1 of phase 4 have no test; at most 256 announced peers.
  - `setup` stops the server, so machine A serves peers only after its next build starts a server (W-1).
  - The sccache integration tests set `RUSTC_WRAPPER` themselves; only `tests/setup.rs` covers the installed path (W-2).
  - `Chunkers.by_namespace` is always empty in production (W-4).
  - Share across folders: a value that rustc computes from the `OUT_DIR` path at compile time is not found; a proc macro that reads its folder with `std::env::var` is shared; a relative `-L` or `..` link path can miss.
  - Only phase 4 has a compliant VALIDATION.md.

## Constraints

- **Language**: Rust — SliceFS crates are reused as dependencies
- **Architecture**: each part is a trait (`ChunkStore`, `Chunker`, `Transport`, `Discovery`, `PeerLookup`, `Backend`, `ActionCache`, `TrustPolicy`, `EvictionPolicy`, `Frontend`, `Clock`) with implementations that one composition root injects from config (flags, env, TOML); no globals, no static state — so parts are swappable and testable. After v1.0, `TrustPolicy` and `Backend` do not exist yet (v2 work)
- **Testing**: in-memory parts and a virtual clock
- **Reuse**: parts other projects can use (content-addressed chunk exchange, signed action-cache entries, eviction policy) go into small crates with stable traits
- **Process**: git-flow — feature/bugfix into `develop`, release/hotfix into `main`, all by PR (enforced on GitHub)
- **sccache fork**: the sccache front end needs our fork (`third_party/sccache`, branch `slicecache-linked`). Changes that upstream can take go to upstream too (for example upstream PR #3208 for the `OUT_DIR` scan)

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| P2P is the main transport; S3 optional | No cache service to run or pay for | ✓ Good — v1.0 shares entries between two machines with no service; S3 is still v2 |
| Chunk store used as a library, not a FUSE mount | FUSE measured about 11% slower | ✓ Good — the SliceFS crates work as a library; no change in SliceFS was necessary for the peer exchange |
| Support a wide range of languages, Docker builds included | User goal: one cache for every build a group runs | — Pending: Rust (v1.0) and C/C++ (v1.1) are done |
| Reach languages through native hooks first, REAPI later, in phases | Reuse what tools already speak; REAPI then covers Bazel/Buck2/Pants languages | ✓ Good so far — v1.1 added C/C++ through the sccache launcher and the ccache storage helper; the other hooks are still to come |
| Path for languages with no native hook decided per language | Effort and fit differ by ecosystem | — Pending |
| Milestone 1 is the LAN spike plus the aged-cache measurement, with no fixed pass bar | Decide the full design from real numbers | ✓ Good — the numbers gave clear answers: decode before chunks, chunk dedup is necessary, a peer is faster than the compiler |
| libp2p is the peer layer from v1, with mDNS, rendezvous and Kademlia discovery, each behind the `Discovery` trait | User choice: node registration and discovery from the start; libp2p covers all three (research proposed TCP, then iroh) | ✓ Good — phase 4 confirmed rust-libp2p, not iroh (the iroh text in `.claude/CLAUDE.md` is old). rust-libp2p 0.57 with QUIC, TCP fallback and mDNS in `slicecache-net-libp2p`; rendezvous and Kademlia are v2. It added `aws-lc-sys` (C code) to the build |
| No group size limit; the lookup of entries among peers is a part of its own (`PeerLookup`) | User choice. The first version asks all peers; a DHT lookup can replace it for large groups | — Pending: the first version asks all peers; at most 256 announced peers |
| Milestone 1 finds peers by mDNS and a fixed list; DHT and rendezvous come later | User choice: all machines are on one network now | ✓ Good — the phase 5 machines found each other by mDNS only; the fixed list is for networks that block mDNS |
| Daily use of slicecache on own builds (dogfood) starts in Phase 3 | User choice | ✓ Good — slicecache builds through slicecache since 2026-12-19, SliceFS since 2026-12-21; daily use found real bugs (for example in the size limit) |
| Never share or copy a `target/` folder between worktrees; share equal disk blocks instead | Cargo ran the code of the other worktree with no warning | ✓ Good — `slicecache share-target` gives back 10.0 of 14.7 GiB of two `target/` copies, all 87,179 files equal |
| sccache uses slicecache through its own `Storage` trait in one process, not a WebDAV route (2026-12-19) | No HTTP, no mount, no second daemon | ✓ Good — a fault is a miss; the fork is pinned as a submodule |
| sccache does not compress what it gives to slicecache (SCC-02) | sccache entries hold zstd frames that defeat chunk dedup; decoded mode was 19.1% smaller on the aged cache | ✓ Good — SliceFS compresses each new chunk one time; daily use: 1,246 MB of entries in 321 MB |
| Redis backend is out of scope | A service to run; memory is expensive for build results | ✓ Good — peers do the same job |
| Share between machines stays off until a group key is set (phase 4) | User choice (2026-12-19): one random 32-byte key in the config of each machine; with no key there is no socket and no mDNS; each request carries a keyed BLAKE3 proof | ✓ Good — without a key nothing listens; ⚠️ Revisit with signed entries (TRUST-01), because each machine with the key is trusted |
| D-09: a worktree or folder is another machine; slicecache sets `SCCACHE_BASEDIRS` to the folder of each compile and keeps every `env!` value in the key except `OUT_DIR` (2026-12-20) | Reuse the sccache mechanism for other machines, with nothing of our own | ✓ Good — a second SliceFS clone got 529 of 564 compiles from the cache (290 before); replaces the remap and store-guard design of plans 03.3-01/02 (tag `attempt/remap-folders`); SHARE-04 dropped |
| D-10: a proc macro is compiled with `--remap-path-prefix` for its cwd and the Cargo build root when basedirs are set (2026-12-21) | Proc macros are not cached, so no key changes, but the crates that use them get the same key in each folder | ✓ Good — measured 529 of 564 |
| A crate that keeps its `OUT_DIR` as data gets a key per checkout; rustc gets `--remap-path-prefix` for `OUT_DIR`, the outputs are scanned for it, and for `-C linker-plugin-lto` the bitcode is scanned bit by bit; `SCCACHE_RECACHE` stays per checkout (quick tasks 261221-fcy, 261221-lto) | A crate that reads its `OUT_DIR` at run time must not get the folder of another build | ✓ Good — still 529 of 564; ⚠️ Revisit: a value that rustc computes from the path at compile time is not found |
| C/C++ first through the linked sccache; the ccache storage helper second (2026-12-21) | One cache path for Rust and C/C++; ccache users keep ccache | ✓ Good — both paths shipped in 0.5.0 |
| Rule K: a `-D` path value keeps a key per folder only when the code uses it (phase 8.1) | Path defines split CMake projects per folder; most are not used by the output | ✓ Good — abseil and clang2rust share across worktrees; a used path still stays per folder |
| No patching of compiler output (opt-in swap P removed, 2026-12-23) | Identical builds must come from relative paths, not from patched binaries | ✓ Good — the swap code was removed; the docs give the CMake pattern for relative paths |
| A fault, timeout or full store is a miss on every C/C++ path, never a build error | A cache must never stop a build | ✓ Good — fault matrices for the sccache and ccache paths |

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
*Last updated: 2026-12-25 after start of milestone v1.2*
