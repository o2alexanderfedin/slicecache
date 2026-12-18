# Project Research Summary

**Project:** slicecache
**Domain:** Peer-to-peer, content-deduplicated, multi-language build cache in Rust, built on the SliceFS chunk store
**Researched:** 2026-12-17
**Confidence:** MEDIUM overall (crate versions and SliceFS facts HIGH; tool-protocol details MEDIUM to LOW, several items unverified)

## Executive Summary

slicecache is a build cache for small groups with no cache service. One developer with several machines, a small team, or an open-source project with contributors and CI runners should get the same build outputs from each other without running a server. Its distinguishing claim is chunk-level deduplication across many tools (sccache, ccache, Go, Gradle, Turborepo, Docker, REAPI), with the chunks shared peer to peer. Current remote-cache products (bazel-remote, BuildBuddy, Nx Cloud, Depot, Turborepo Remote Cache) all assume a server or a bucket. The only chunk-level dedup found in the field is in REAPI clients (BuildBuddy, EngFlow). The research found no P2P build cache, so the value is the combination, not any one part.

The recommended approach has four parts. First, one daemon per machine, built as a library. The daemon owns the single writer on the SliceFS store and exposes one `CacheApi` to thin front ends. Second, a two-level core: a content-addressed object store (SliceFS chunks and manifest trees) plus a signed action cache that maps a key to outputs. Most tools fit as key-to-one-blob entries. Third, entry-first fetch: ask a peer for the signed entry, then pull only the missing objects in batches. No DHT and no per-chunk lookups. Fourth, the optional S3 backend is just an always-on peer with the same read/write shape. The stack is Rust with the SliceFS crates pinned by git tag `v2.7.0`, iroh 1.7 for transport from milestone 2 onward, redb for the local index, axum for HTTP front ends, and tonic for REAPI.

The key risks are these. (1) Most tool entries are already compressed (sccache stores zstd inside a zip, Gradle gzips its tar, Turborepo uses tar.zst, BuildKit layers are gzip or zstd). Chunking those bytes as they arrive can make dedup close to zero. This is the main risk to the core value, and milestone 1 must measure it. (2) Round trips and slow peers can make a warm build slower than a cold one, so every lookup needs a deadline and any failure must become a miss, never a build error. (3) Signing proves who wrote an entry, not that the entry is safe (the Nx CREEP case). Trust needs signer tiers and a read-time check, and it must land before any use beyond a trusted LAN. (4) SliceFS has no delete-by-ID, so eviction must work through reachability and the collector, not per-chunk refcounts.

## Key Findings

### Recommended Stack

The stack is Rust (stable, at least 1.91 for iroh; 1.100 matches SliceFS CI). The SliceFS crates `chunk-store`, `object-core` and `storage-engine` are git dependencies pinned to tag `v2.7.0`. Never use a bare version string: crates.io's `chunk-store` is an unrelated 2016 crate. Keep trait crates free of any SliceFS import, so the SliceFS adapter is the only crate that depends on them. Keep `zstd` at 0.13, `fastcdc` out of direct use, and `ring` as the only crypto provider.

**Core technologies:**
- **SliceFS `chunk-store` / `object-core` / `storage-engine` (v2.7.0, git):** blocking `ChunkStore`, BLAKE3 object IDs, FastCDC 4/8/32 KiB chunking, zstd, GC. It is the store we are required to reuse.
- **iroh 1.7.x:** QUIC by Ed25519 endpoint ID, hole punching, relay fallback. Use it from milestone 2, behind the `Transport` trait. Use `presets::Minimal` (or the builder with `RelayMode::Disabled`), never `presets::N0`, which publishes IDs to n0 DNS.
- **iroh-mdns-address-lookup 0.6.1:** LAN discovery, paired with a static peer list as fallback.
- **ed25519-dalek 3.0:** entry signatures. Same major as iroh, so one copy in the tree.
- **redb 5.0.1:** local action-cache index, LRU stats, trusted-signer list. SQLite is the fair alternative.
- **axum 0.8.x:** one HTTP stack for the sccache WebDAV route and the Gradle, Turborepo, Nx and ccache routes.
- **tonic 0.14 + bazel-remote-apis 0.31:** REAPI front end (later milestone).
- **tokio 1.54 with `spawn_blocking`:** `ChunkStore` is blocking, so every call goes through a bounded blocking pool.
- **blake3 1.8, sha2 0.11, zstd 0.13, zip 9, flate2 1, tar 0.4:** hashing, OCI and REAPI digests, and the per-front-end normalizers.
- **clap 4, serde, toml 1, thiserror 2, tracing:** composition root and plumbing. Use no `figment`.

**Front-end hooks (the decisions that matter):**
- **sccache:** WebDAV first, with `SCCACHE_WEBDAV_DISABLE_CREATE_DIR=true`, so only GET, PUT and HEAD are needed. Serve it on localhost. Turn sccache's own disk tier off, or it stores every entry twice.
- **ccache:** a storage-helper binary (`ccache-storage-slicecache`) over the crsh IPC. ccache 4.14 deprecates the built-in HTTP and Redis storage and announces its removal. Set `compression = false` so chunk dedup works.
- **Go:** a `GOCACHEPROG` helper binary speaking JSON lines on stdio. `get` must write the body to a file and return its path.
- **Gradle, Maven, Turborepo, Nx:** HTTP GET/PUT routes on the shared axum server. Gradle entries are gzip tar. Turborepo entries are tar.zst, and with `"signature": true` the HMAC covers the exact bytes, so re-encoding turns every hit into a miss.
- **REAPI:** tonic gRPC server on `bazel-remote-apis` stubs. Digests are over uncompressed data. Keep a `digest -> root ObjectId` index, because SliceFS file keys are manifest-tree hashes, not blob digests.
- **BuildKit:** OCI distribution API subset, used as `type=registry`. Layer digests cover the compressed bytes, so dedup needs uncompressed export (unverified).

**Do not use:** `iroh-blobs` as transport (README says not production quality, and it brings a second store); NativeLink as a dependency (FSL license); FUSE on the hot path (measured about 11% slower); `libp2p` just for mDNS; `figment`; a second `aws-sdk-s3` pin (use SliceFS `storage-s3`); a shared team signing key.

### Expected Features

**Must have (table stakes):**
- Local-only cache that works with no peer and no backend. Dedup still applies.
- Fail open. Any slicecache failure is a miss; the tool compiles locally. Short peer deadline, quick 404 on miss, circuit breaker per peer. Gradle disables remote caches after errors, and an MSBuild plugin exception fails the build, so this is a real requirement.
- Offline mode, with no network call on the hot path when peers are unreachable.
- Integrity check on every received chunk against its BLAKE3 ID, plus a miss on failure, never an error.
- Read/write split per machine or role. CI on untrusted triggers (fork PRs) is read-only.
- Size limit with LRU eviction, plus chunk garbage collection.
- Per-tool hook for the main tools, sccache first.
- Hit, miss, and bytes counters (`slicecache stats`, JSON output).
- Signed action-cache entries and a trusted-signer list. Unknown signer means a miss, never an error.
- LAN discovery plus a static peer list.
- One config format: flags, env, and TOML.
- A GitHub Actions recipe, read-only for untrusted triggers.

**Should have (differentiators):**
- Chunk-level dedup across builds, versions and machines for tools that have none (sccache, ccache, Go, Gradle, Turborepo, Docker). This is the core value, and the gain depends on raw-byte access.
- P2P first, with no service to run. Ask peers first, then the optional S3 backend, with backfill to local.
- Transfer only missing chunks between peers.
- Signer trust tiers (for example CI signers and developer signers). This answers the CREEP attack, which signing alone does not stop.
- A simple "add a machine" flow. Keep a list of public keys, and do not invent a PKI.
- A bytes-saved report that separates dedup, peer and backend bytes.
- `slicecache doctor` and per-tool setup snippets. Also warn about known dedup killers (compressed entries).
- One daemon serving many tools, so chunks are shared across languages in a mixed repo.
- Self-hosted CI runners as full peers. Hosted runners are ephemeral and likely behind NAT, so they are clients.

**Defer (v2+):**
- REAPI front end (CAS and action cache). It is large (gRPC, ByteStream, Capabilities), but it brings Bazel, Buck2, Pants and sbt 2.x. Add CDC `SplitBlob` and `SpliceBlob` later.
- BuildKit front end. Compressed digests make dedup weak, and it has the most protocol work.
- MSBuild plugin (preview API, no standard hook, high cost).
- NAT traversal and relay for off-LAN peers.
- Prometheus endpoint.
- sbt 1.x and other languages with no native hook.

**Anti-features (do not build):** remote execution; a hosted service, accounts, or RBAC; a web dashboard; a FUSE mount; a new cache protocol; computing cache keys for tools (the key belongs to the tool); a generic wrap-any-command cache; a shared-secret-only trust model; trust on first use; a global DHT or public peer network; a compression layer inside the front end; telemetry that phones home.

### Architecture Approach

The architecture has one core behind a set of traits. Front ends see only `CacheApi`. The `Engine` owns the source chain, singleflight, deadlines, the completeness check, and stats. Peers and the backend are both `Source` values, so the engine treats them the same. The daemon is the composition root and the only crate that knows every implementation. Dependency rules are enforced by the crate graph: `fe-*` depends on `api`, not on `store-*`, and `cargo tree -p slicecache-core` must not show any implementation crate. Clippy `disallowed-methods` should forbid `Instant::now`, `SystemTime::now`, `thread::sleep` and `env::var` outside the composition root and the system clock. Time is injected through one `Clock` that also drives SliceFS's `storage_engine::Clock` in tests.

**Major components:**
1. **`slicecache-api`:** the traits (`ChunkStore`, `Chunker`, `Clock`, `Transport`, `Source`, `Backend`, `Discovery`, `ActionCache`, `TrustPolicy`, `EvictionPolicy`, `Frontend`, `CacheApi`) and plain types. No implementations.
2. **`slicecache-core` (`Engine`):** get and put orchestration, singleflight, budgets, completeness check, `Meter` counters.
3. **`slicecache-store-slicefs`:** `ChunkStore` adapter over SliceFS, with a blocking pool. `slicecache-store-mem` is a HashMap fake for pure engine tests.
4. **`slicecache-meta` (redb):** the `ActionCache` and the alias map.
5. **`slicecache-wire` and transports:** length-prefixed messages (`Hello`, `GetEntry`, `Have`, `Fetch`). TCP for milestone 1, iroh QUIC from milestone 2.
6. **`slicecache-ac` and `slicecache-trust`:** canonical signed entries, `TrustPolicy`, key files.
7. **`slicecache-evict`:** pure LRU policy, reusable.
8. **Front ends:** `fe-sccache` (WebDAV), `fe-local` (UDS for the CLI and shims), `fe-http` (Gradle, Turborepo, Nx, ccache routes), `fe-reapi` (tonic), `fe-oci` (last). Plus `bins/slicecache-goprog` as a thin stdio-to-UDS shim.

**Key patterns:**
- **Read-through source chain:** local, then peers, then backend. Local is always first, so offline is not a separate mode.
- **Entry-first DAG sync:** fetch the root, parse links through the store, ask `has_many` for what is missing, then fetch in batches of 256 to 1024 IDs. Store chunks first, then manifest nodes bottom-up (SliceFS requires links to exist before a parent).
- **Verify at every boundary:** check the entry signature before writing it, rehash each object before storing it, and hash foreign digests while streaming.
- **Answer PUT after the local write.** Queue the backend upload and peer notices. Budget every GET.
- **Reachability-based eviction:** SliceFS has no delete-by-ID. Drop the roots that keep entries alive, then run the collector. Enforce the size limit on `physical_bytes()`, not on a sum of chunk sizes.

**Peer model:** full mesh for 2 to about 20 machines, with fan-out `GetEntry` and first valid signed reply winning. No DHT, no bloom filters, no per-chunk `Have`. Peers must agree on hash tag and chunk profile in the handshake. A hash mismatch closes the connection; a profile mismatch warns, because dedup silently drops to zero.

**Milestone 1 durability:** `put_blob`, then `sync()`, then write the entry to redb, then answer the tool. Run no collector in milestone 1, so nothing is deleted. A startup test must prove that objects survive a reopen.

### Critical Pitfalls

1. **Chunking compressed bytes defeats dedup.** sccache entries are zip archives of zstd members. Gradle, Turborepo and BuildKit also compress. Chunk the raw bytes, re-encode on GET, and sign the decoded form (chunk IDs, not wire bytes). Prevention: a decode path with a verify-or-fallback rule. Unrecognized formats pass through as opaque blobs. Measure both `--transform=none` and `--transform=unzip` in milestone 1. *Spike: HANDLE.*
2. **Round trips and slow peers stall the build.** Per-chunk fetches at about 8 KiB average chunks cost seconds to minutes. sccache waits up to 60 s by default before it compiles locally. Prevention: manifest-based batched fetch, a short peer deadline below sccache's read timeout (set `SCCACHE_CACHE_READ_TIMEOUT_SECS` low), a circuit breaker, and lazy-versus-eager measurement. *Spike: HANDLE.*
3. **The spike measures zero hits.** Absolute paths, different toolchains, and sccache's local tier all hide the peer path. `SCCACHE_BASEDIRS` is read only at server start. Prevention: identical paths and toolchain, a restart after each env change, a hit count equal to the expected count before any timing, and a separate report for the uncacheable floor (bin, dylib, proc-macro, incremental). *Spike: HANDLE.*
4. **Misreading dedup numbers.** One fresh cache gives no gain (239 MiB to 238 MiB). Prevention: report whole-entry duplicates, chunk dedup and compression gain separately, on both stored and decoded bytes. Count index, journal and allocated size. Use an aged cache of about 20 consecutive commits, with one path and one toolchain. *Spike: HANDLE.*
5. **Hash is not trust (CREEP).** A poisoned result with valid chunk hashes still poisons builds. Prevention: one Ed25519 key per machine, never a shared team key. Trusted-signer lists, with signer checked at read time, not only at ingest. Separate trust labels for CI and developer entries. Write the enrollment and revocation design before the front ends multiply. *Trust phase. Spike: RECORD, and label the spike as unsigned on a trusted LAN.*
6. **Non-hermetic keys.** Keys that are too specific give zero sharing. Keys that are too loose give wrong builds. Prevention: the key belongs to the tool; slicecache only adds a namespace. Count divergent entries (same key, different bytes) and keep the first. *Each front-end phase.*
7. **Discovery and NAT scope creep.** mDNS fails on guest and corporate Wi-Fi and on macOS Local Network permission, and sleeping laptops linger. Prevention: static list first, mDNS as a hint only, health check before chunk requests, no NAT or relay in milestone 1. *Peer phase. Spike: RECORD.*
8. **Eviction leaves entries without data.** Prevention: an entry is served only if all its roots are complete. A missing chunk is a miss, never a partial entry. Test eviction mid-fetch with the virtual clock. *Eviction phase.*
9. **FUSE or double copies.** Prevention: no mount; turn sccache's disk tier off; report disk use of every copy on each machine. *sccache phase. Spike: HANDLE.*
10. **Measurement hygiene.** Prevention: write the metrics and computation before the run. Run each configuration at least 5 times, with median and spread. Name the hardware. Report cold and warm page cache, LAN and Wi-Fi separately, and the same-commit noise floor. Commit the script and raw output. *Spike: HANDLE.*

Also worth remembering (moderate): fsync per chunk and small files (use packfiles and batched fsync); index bloat past about 1 million chunks (keep the index on disk); decode CPU on the hit path; never skip hash verification on local reads silently.

## Implications for Roadmap

The roadmap should start with a measurement milestone that does not need network, then build the minimum core, then add peers and trust before any use beyond a trusted LAN. The order is set by dependencies in the architecture (store before engine, engine before front ends, trust before exposure) and by the rule that milestone 1 exists to produce numbers.

### Suggested phase structure

**Phase 1: Offline aged-cache measurement (no daemon, no network)**
- **Rationale:** It can change the design (is the transform needed, which chunk profile). It needs only the SliceFS adapter and a bench binary. It comes before any server code.
- **Delivers:** Bench that feeds about 20 consecutive commits of sccache entries through `put_blob`, with `--transform=none` and `--transform=unzip`. Prints plain size, store size, allocated size, index size, CPU per put and per get, and the three-way dedup split.
- **Addresses:** dedup measurement (Pitfall 4), codec decision (Pitfall 1), chunk-size sweep.
- **Avoids:** the wrong dedup conclusion; deciding the design before the numbers exist.
- **Research flag:** Needs the exact sccache entry format at the pinned version (read 0.15.0; 0.21.0 is current).

**Phase 2: Skeleton and local store (milestone 1 core, local only)**
- **Rationale:** Every front end and the peer protocol depend on the store adapter, the engine, and the action cache. Build the ten traits now, but implement only what milestone 1 uses. Trivial "allow all" trust and no eviction.
- **Delivers:** `slicecache-api`, `slicecache-core`, `slicecache-testkit` (VirtualClock implementing both clocks, in-memory network), `store-slicefs` with the blocking boundary, `store-mem`, redb action cache with unsigned entries, `slicecached` composition root, `Meter` counters that separate wire bytes from raw bytes. Clippy global-state lints from the first commit.
- **Uses:** SliceFS v2.7.0 (git), tokio, redb, clap, tracing.
- **Implements:** `Engine`, `StoreHandle`, `ActionCache`.
- **Avoids:** front ends calling the store directly (Anti-Pattern 1); hidden globals.
- **Must prove:** a durability test (put, sync, drop, reopen, get returns the bytes), since milestone 1 runs no collector.

**Phase 3: sccache WebDAV front end and single-machine cache (milestone 1)**
- **Rationale:** sccache is the spike tool, and the user's measured numbers come from it. WebDAV is the smallest correct shape (GET, PUT, HEAD only).
- **Delivers:** `fe-sccache` on localhost with `--transform=none|unzip`, `DISABLE_CREATE_DIR`, sccache disk tier off, and a round-trip test that sccache reads the re-encoded entry as a hit. Disk accounting for every copy.
- **Addresses:** the sccache hook, one-machine cache.
- **Avoids:** Pitfall 1 (decode), Pitfall 9 (double copies), Pitfall 3 (zero hits: verify the hit count).
- **Research flag:** Needs phase research on WebDAV versus redis versus S3 for sccache 0.21 (`get_raw`/`put_raw` unverified), and the `.sccache_check` probe.

**Phase 4: Two-machine LAN spike (milestone 1 measurement)**
- **Rationale:** This is the core question: does chunk exchange save data and warm-build time on machine two. Use plain TCP behind the `Transport` trait, so the spike measures the cache, not a network stack.
- **Delivers:** `slicecache-wire` (`Hello` with hash tag and chunk profile, `GetEntry`, `Fetch`), `transport-tcp`, static peer list, post-order DAG fetch with BLAKE3 check per object, lazy and eager modes, the `slicecache measure` command, and the written measurement plan (Pitfall 10) before the run.
- **Addresses:** the two-machine spike, transfer of missing chunks only.
- **Avoids:** Pitfall 2 (batch fetch, deadlines), Pitfall 10 (hygiene), Pitfall 5 (state "unsigned, trusted LAN" in the results).
- **Output:** a go or no-go on the design based on numbers. There is no fixed pass bar (per PROJECT.md).

**Phase 5: Reachability and eviction design spike (research-flagged)**
- **Rationale:** It can change local metadata, and eviction and admission both depend on it. Architecture recommends it right after the milestone 1 numbers.
- **Delivers:** Option B (one `live` branch with a root list, group commit, single writer) tested against the SliceFS collector for cost at a large live set, crash behavior and group-commit timing. Option A (generation-named tags) kept as fallback. Confirmation that `physical_bytes()` drives the limit.
- **Research flag:** Yes. SliceFS has no delete-by-ID and tags leave 24 h tombstones. Upstream SliceFS changes may be needed.

**Phase 6: Peer hardening (QUIC, discovery, fail-open)**
- **Rationale:** Needed before anyone relies on it daily. Can run in parallel with Phase 7 if two people work on it.
- **Delivers:** `transport-quic` on iroh 1.7 (`presets::Minimal`, custom ALPN, batched object transfer), static list plus `iroh-mdns-address-lookup` as a hint, handshake checks, per-lookup deadline and budgets, singleflight, circuit breaker, peer scoring, offline mode as the same path with zero sources, fail-open on every error, and launchd-started daemon testing on macOS.
- **Addresses:** peers first, offline, fail open, LAN discovery.
- **Avoids:** Pitfall 7 (discovery as authorization; mDNS-only), Pitfall 2 (dead peers).
- **Research flag:** Moderate. iroh 1.x API and the n0 relay policy (unverified) need a check before the phase.

**Phase 7: Trust (signed entries, signer tiers, read-only roles)**
- **Rationale:** Trust gates any use beyond a trusted LAN. The signature format is hard to change later (every stored entry becomes invalid), so fix it before more front ends are added.
- **Delivers:** Canonical signed entry format over the decoded chunk IDs, signer ID stored per entry, read-time signer check, trusted-signer lists with CI and developer tiers, read-only role for untrusted triggers, per-machine ed25519 key, `slicecache trust add <id>`, divergent-entry counter, and a forged-entry rejection test.
- **Addresses:** trust, signer tiers, safe default for untrusted CI.
- **Avoids:** Pitfall 5 (CREEP), Pitfall 6 (divergent keys).
- **Research flag:** Moderate. Revocation UX and pairing (`iroh-tickets` fit, unverified) need phase research.

**Phase 8: Eviction and size limit**
- **Rationale:** Needed before long-running use, because the disk fills. Depends on Phase 5.
- **Delivers:** `slicecache-evict` (pure LRU), a physical-size loop with a low-water mark, drop roots, run `collect()`, measure again. Counters for evictions. Virtual-clock tests for eviction mid-fetch.
- **Avoids:** Pitfall 8 (partial entries), Pitfall 12 (index size counted in the limit).

**Phase 9: Go helper and the HTTP family (Gradle, Maven, Turborepo, Nx)**
- **Rationale:** Go (`GOCACHEPROG`) outputs are raw, so it is a strong second proof of dedup at low cost. The HTTP family shares one axum server and one set of route adapters.
- **Delivers:** `slicecache-goprog` (stdio JSON to UDS, with `get` materializing files in a directory). `fe-http` routes for Gradle (gzip tar: decode, chunk, re-gzip), Turborepo (exact bytes when signing is on), and Nx (OpenAPI spec). Read-only roles per tool.
- **Research flags:** Maven payload format (LOW, needs a spike), Nx payload (unverified), Gradle acceptance of different gzip bytes (unverified). Go materialization cost.

**Phase 10: ccache helper, stats, GitHub Actions recipe, and setup UX**
- **Rationale:** ccache needs the storage-helper IPC spec, which was read from one source. Stats and the setup action make the product usable by the target groups.
- **Delivers:** `ccache-storage-slicecache` (about 200 lines, IPC `get`/`put`/`exists`/`info`), `slicecache stats` with the bytes-saved split, `doctor`, per-tool setup snippets, GitHub Actions setup action (read-only for untrusted triggers, stats in job summary), optional `actions/cache` fallback.
- **Research flag:** ccache IPC details (check the spec before the phase). Hosted-runner reachability (unverified; test early).

**Phase 11: Optional S3 backend (research-flagged)**
- **Rationale:** It must come after signing, because a bucket alone is the CREEP design.
- **Delivers:** `backend-s3` as a shared SliceFS store on S3 (one writer per daemon, packs, not per-chunk objects), an upload queue with retry, read as the last source.
- **Research flag:** Yes. How a signed entry is found by key in a shared SliceFS store (it has objects, tags and branches, no key index), and what keeps roots alive for that store's collector. Settle this before building the queue. Choose between `storage-s3` (whole-store) and a thin `Backend` over `object_store` or `opendal`.

**Phase 12: REAPI front end (CAS and action cache)**
- **Rationale:** Covers Bazel, Buck2, Pants, and sbt 2.x. Blobs are raw, so dedup is strong.
- **Delivers:** tonic server with `bazel-remote-apis` stubs, `BlobIndex` (digest to root), completeness check before any hit, advertised SHA-256 and BLAKE3, bazel-remote style REST as a conformance peer.
- **Research flag:** Yes. Whether clients can use BLAKE3 digests, and whether v2.13 chunk RPCs (`GetChunkMapping`, `RegisterChunkMapping`) are usable. Verify before the phase. The `bazel-remote-apis` crate is one author; keep a vendored fallback.

**Phase 13: BuildKit front end**
- **Rationale:** Last among the core hooks. Compressed layer digests make dedup weakest.
- **Delivers:** OCI distribution subset for `type=registry`, `oci-spec`, SHA-256 verify.
- **Research flag:** Yes. Confirm that `compression=uncompressed` works for the cache exporter on current builders (high flag). Compare against `type=local` and `type=s3` first.

**Phase 14+: Languages with no native hook (MSBuild, Scala) and off-LAN relay**
- **Rationale:** Decide per language after REAPI exists (sbt 2.x comes free). Relay for other networks is needed only when real groups need it.
- **Research flag:** Yes. MSBuild plugin API is preview, and a plugin must never throw. Relay usage policy for n0 is unverified; run a self-hosted `iroh-relay` if needed.

### Phase Ordering Rationale

- **Measurement before product:** Phases 1 to 4 exist to answer the core questions (dedup under compression, and warm-build time with peers). They run without signing, eviction, or mDNS, which keeps the spike from growing into a product (Pitfall 7).
- **Store before engine before front ends:** every front end needs `CacheApi`. Front ends never touch the store (Anti-Pattern 1).
- **Reachability before eviction and backend:** SliceFS deletes only through roots, so the local metadata model and the backend design both depend on the reachability decision.
- **Trust before exposure, and before the backend:** the signed entry format is hard to change later, and an unsigned shared store repeats the CREEP design.
- **Raw-byte front ends early:** Go and REAPI hold raw bytes, so they prove dedup beyond sccache. Compressed-byte tools (Gradle, Turborepo, Nx, BuildKit) come after the normalizer rules are proven.

### Research Flags

Phases likely needing `/gsd-plan-phase --research-phase` during planning:
- **Phase 1:** exact sccache entry format at the pinned version, and whether zip writes timestamps (Pitfall 1 gap).
- **Phase 3:** WebDAV versus redis versus S3 for sccache 0.21, and `get_raw`/`put_raw` as a seam.
- **Phase 5:** reachability option B against the SliceFS collector (cost, crash behavior, group commit).
- **Phase 6:** iroh 1.x API stability and the relay story.
- **Phase 7:** revocation and enrollment UX; `iroh-tickets` fit.
- **Phase 9:** Maven and Nx payload formats; Gradle gzip acceptance; Go materialization.
- **Phase 10:** ccache storage-helper IPC spec; hosted-runner reachability.
- **Phase 11:** key lookup in a shared SliceFS store; backend choice.
- **Phase 12:** BLAKE3 digests in REAPI clients; v2.13 chunk RPCs.
- **Phase 13:** `compression=uncompressed` for the BuildKit cache exporter.
- **Phase 14+:** MSBuild plugin API; relay policy.

Phases with standard patterns (skip research-phase):
- **Phase 2:** trait skeleton, composition root, redb, tokio blocking boundary. Well documented in the sources.
- **Phase 4 (transport part):** length-prefixed TCP frames with batched `Have`/`Fetch` is a known pattern.
- **Phase 8:** LRU policy is standard once Phase 5 has settled reachability.
- **Phase 9 (Go part):** GOCACHEPROG protocol read from official package docs.

## Confidence Assessment

| Area | Confidence | Notes |
|------|------------|-------|
| Stack | MEDIUM-HIGH | Crate versions and SliceFS facts are HIGH (registry and source read directly). Fit judgments and some tool protocols rest on docs pages, search, or memory (MEDIUM to LOW). Maven, Nx, and BuildKit payload details are unverified. |
| Features | MEDIUM | Per-tool hook facts are cross-checked for the major tools. Several items are LOW: Gradle and sccache entry formats, sbt 1.x, the MSBuild API, and the claim that hosted runners cannot be peers. Competitor claims rest partly on vendor and search sources. |
| Architecture | MEDIUM | SliceFS facts are HIGH (local source and design docs). External tool and REAPI details are LOW to MEDIUM. The P2P lookup design is our own reasoning, with no verified precedent. |
| Pitfalls | MEDIUM | sccache facts are HIGH (source read at v0.21.0). Turborepo signing is MEDIUM (read on `main`, not a tag). Network and Wi-Fi items are LOW (forum and vendor threads). Dedup hypotheses are unproven. |

**Overall confidence:** MEDIUM. The core question (does chunk dedup survive tool compression, and does it pay back) is open until Phase 1 and Phase 4 produce numbers. The SliceFS parts are solid, so the design risk sits in the tool hooks and the measurement, not in the store.

### Conflicts resolved in this summary

The four research files disagree in places. This summary takes the following positions, so the roadmapper does not have to choose:

- **Milestone 1 transport:** STACK proposes iroh for the spike. ARCHITECTURE and PITFALLS propose plain TCP with a static peer list. **Decision: TCP behind the `Transport` trait for milestone 1; iroh from Phase 6.** The spike measures the cache, not a network stack.
- **sccache front end:** STACK and ARCHITECTURE choose WebDAV first; FEATURES lists WebDAV, S3, or Redis. **Decision: WebDAV first.** Redis is the fallback if WebDAV semantics cause trouble.
- **ccache:** FEATURES allows an HTTP helper or the storage helper. **Decision: storage helper only**, because HTTP and Redis built-ins are deprecated in 4.14.
- **Eviction:** PITFALLS proposes per-chunk reference counts. ARCHITECTURE proposes reachability through roots and the collector. **Decision: reachability (ARCHITECTURE).** SliceFS has no delete-by-ID, so per-chunk refcounts would duplicate the collector's job. PITFALLS' safety rule still applies: an entry is served only when all its roots are complete.
- **Signing scope:** the sign-decoded-form rule (PITFALLS, STACK) is adopted. Signatures cover the key, decoded chunk IDs, signer ID, and a format version.
- **sccache entry format:** STACK notes that the zstd-inside-zip format contradicts SliceFS issue #705's "no compression" claim. Treat issue #705 as stale on this point until the Phase 1 measurement confirms the format at the pinned version.

### Gaps to Address

- **Dedup on decoded versus stored bytes:** the main open risk. Measured only on an old sccache folder (8.4 GiB to 3.2 GiB, about 62%). Resolve in Phase 1 with `--transform=none` and `--transform=unzip`, and report both.
- **Whether sccache entries are byte-identical for identical outputs:** untested. The zip writer may add timestamps. Test by compiling the same file twice. Affects whole-entry dedup.
- **sccache `get_raw`/`put_raw` (v0.21.0):** source shows them; use is untested. Evaluate in Phase 3 as a possible seam.
- **sccache write timeout and slow-backend behavior:** only the 60 s read timeout was found. Resolve with a latency-injecting test peer in Phase 4.
- **SliceFS restart durability:** whether a reopened store finds objects that were synced but never committed. Must be proven in Phase 2 before the spike.
- **SliceFS reachability and collector cost** at a large live set. Phase 5 spike.
- **Maven, Nx, and Gradle payload formats:** Maven and Nx are unverified; Gradle's acceptance of different gzip bytes is unverified. Each needs a spike before its front end is planned.
- **Turborepo HMAC formula:** third-party only (`turborepo-cache` read on `main`). Read the OpenAPI spec before relying on it.
- **BuildKit `compression=uncompressed`:** present in source, absent from docs. Test before the BuildKit phase.
- **REAPI digests and chunk RPCs:** whether clients can use BLAKE3 end to end. Check before the REAPI phase.
- **ccache storage-helper IPC:** from one source. Check the spec before the ccache phase.
- **mDNS on macOS (Local Network permission), Docker, VPN, guest Wi-Fi:** LOW confidence. The M1 static list avoids this. Test a launchd-started daemon in Phase 6.
- **iroh relay policy:** n0 public relay usage policy was not verified (docs returned 404). Do not ship a default relay without confirming it.
- **Peer pairing UX:** `iroh-tickets` fit unknown; pairing and revocation design belong in Phase 7.
- **Hosted GitHub runners as peers:** reasoned, not tested. Test early in Phase 10.
- **Research provenance:** the STACK run logged a shared scratch-file collision that briefly overwrote five research-cache keys with mislabeled digests. The STACK document itself was re-read and its claims are marked by evidence tag. Anyone reading the research cache directly should trust only the document text.

## Sources

Sources are cited in full in the four research files. The main ones are summarized here.

### Primary (HIGH confidence)
- SliceFS repository at tag `v2.7.0`: workspace Cargo.toml, `crates/{chunk-store,object-core,storage-engine,storage-s3}` sources, design docs (`chunk-store`, `storage-many-writers`, `storage-backends`, `composition-root`, `clocks`, `refs`), and issue #705 / PR #707. Read locally and at tag.
- sccache v0.21.0 source (`src/cache/cache_io.rs`, `src/compiler/compiler.rs`, `src/cache/storage.rs`, `src/server.rs`) and `docs/Configuration.md`, `docs/Webdav.md`.
- crates.io registry API (versions and dates read 2026-12-17) for iroh, iroh-mdns-address-lookup, tonic, prost, axum, redb, ed25519-dalek, blake3, zstd, and others.
- Project documents: `.planning/PROJECT.md`, and the measurements it records (125 s cold, 38 s warm, 296 objects, 240 MiB; 8.4 GiB to 3.2 GiB; FUSE about 11% slower; one fresh cache 239 to 238 MiB).
- Bazel remote-apis proto (digest and compressed-blob rules).
- Gradle `GZipBuildCacheEntryPacker.java` (source read directly); Turborepo `turborepo-cache` crate (main branch).
- BuildKit `util/compression/compression.go` (source read directly).

### Secondary (MEDIUM confidence)
- Official docs: Gradle build cache and HttpBuildCache, Turborepo remote cache spec, Nx self-hosted caching, Maven build cache extension, Docker BuildKit cache backends, Go `cmd/go/internal/cacheprog`, ccache storage-helper spec and news, bazel-remote README, NativeLink LICENSE.
- Vendor and prior-art posts: BuildBuddy CDC blog and changelog, EngFlow CDC blog, Nx CREEP (CVE-2025-36852) post and NVD entry, Depot cache docs, Peerix, Spegel, Dragonfly, Azure peerd.
- iroh and noq documentation and blog posts (search-level for the 1.0 stability claims).

### Tertiary (LOW confidence, needs validation)
- Forum and community threads: Mozilla Bugzilla 2059623 (`SCCACHE_BASEDIRS`), Rust forum on worktrees, restic forum on compression before chunking, Cisco and Zyxel threads on Wi-Fi multicast, Apple developer forum threads on macOS Local Network permission.
- Memory-based claims flagged in the research files: stats command names, sccache memory details, GitHub runner network reachability, Gradle node product features.
- Third-party formula: the vx Turborepo HMAC design note.

---
*Research completed: 2026-12-17*
*Ready for roadmap: yes*
