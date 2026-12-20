# Feature Research

**Domain:** P2P, content-deduplicated, multi-language build cache for small groups (solo dev with several machines, small team, OSS project with contributors and CI runners). P2P first, optional S3 backend.
**Researched:** 2026-12-17
**Confidence:** MEDIUM. Per-tool hook facts are cross-checked from docs and search. A few items rest on one source or on memory. They are tagged LOW in the text and listed under "Gaps".

## How to read this file

- "Hook" means the way a tool lets a cache plug in. The hook decides the front end and how hard it is.
- Confidence tags: HIGH = official doc read directly and cross-checked. MEDIUM = two or more sources agree, or one official source. LOW = one source, a third party, or memory.
- Complexity is the cost for slicecache, not for the tool.

## Prior art that changes the picture

These facts move features between "differentiator" and "table stakes".

1. **Chunk dedup is not new on the REAPI side.** The Remote Execution API now has `SplitBlob` and `SpliceBlob` (content-defined chunking). BuildBuddy implements both, and Bazel 8.7 or 9.1+ can use them with `--experimental_remote_cache_chunking`. BuildBuddy reports 40% less data uploaded and a 40% smaller disk cache on its own repo. EngFlow published similar work in July 2026. (MEDIUM: BuildBuddy blog and changelog, EngFlow blog.) So "we dedup" is a differentiator only across the other front ends (sccache, ccache, Go, Gradle, Turborepo, Docker), and only with P2P and no service.
2. **No P2P build cache was found.** P2P exists for Nix (Peerix, LAN, uses Nix signing keys) and for container images (Spegel, Dragonfly, Kraken, Azure peerd). Build-cache products (sccache, ccache, bazel-remote, NativeLink, BuildBuddy, Depot, Turborepo, Nx, Gradle) all assume a server or a bucket. This search was not exhaustive. (LOW to MEDIUM.)
3. **Trust in build caches is mostly a write ACL.** Bazel "blindly trusts" `ActionResult` messages (a maintainer in a bazel-discuss thread). Turned-off upload flags are client behavior, not a security barrier. Real control is at the server. Nix is the exception: every entry is signed and clients keep a `trusted-public-keys` list. (MEDIUM.)
4. **CREEP (CVE-2025-36852) shows the limit of signing.** The poison is made at build time by a legitimate low-privilege writer (anyone who can open a PR). It passes checksums and access control. Nx deprecated its S3, GCS, Azure and file-system cache packages for this reason. Most sources are Nx's own, so treat the severity score as vendor-stated. Lesson: signing proves who wrote an entry. It does not prove the entry is safe. The feature that matters is a trusted-signer list plus rules for who may write for whom. (MEDIUM.)

## Per-tool front end map

One local daemon with several protocol adapters is the likely shape. Many hooks are plain HTTP GET/PUT on a key.

| Ecosystem | Hook (what the tool speaks) | What slicecache must implement | Complexity | Dedup problem | Confidence |
|-----------|-----------------------------|--------------------------------|------------|---------------|------------|
| Rust, C/C++, CUDA via sccache | Storage backends built on OpenDAL: S3, GCS, Azure, Redis, Memcached, GHA, WebDAV, OSS, COS. Local disk is an LRU cache. A multi-level chain (`SCCACHE_MULTILEVEL_CHAIN`, for example disk then remote) with backfill, and a read-only wrapper. Docs warn that a slow first level hurts every request. | A local server that looks like WebDAV, S3 or Redis (pick one, WebDAV is the simplest). Or a native backend if upstream accepts one. | MEDIUM | HIGH: sccache stores compressed entries, so chunks do not repeat. May need raw bytes. This is an open question in PROJECT.md. Measure in Milestone 1. | MEDIUM |
| C/C++ via ccache | Remote storage by URL: `http`, `https`, `redis`, `oci-os`. From ccache 4.13 these run as separate "storage helper" programs over IPC (`crsh:` endpoint). Redis wiki advises a memory cap with LRU. | A small helper that speaks the crsh IPC, or plain HTTP storage. Check both. | MEDIUM | MEDIUM: ccache compresses with zstd by default (memory, unverified). | MEDIUM |
| Go | `GOCACHEPROG` (Go 1.24+). Go starts a helper. They talk JSON lines on stdin/stdout. The helper lists the commands it supports. Read-only helpers are allowed (no `put` means Go skips writes). The protocol needs files on disk, because the compiler reads them. Implementations: S3 (platacard/cacheprog), Redis (yonesko/gocacheprog), HTTP (vearutop/gocacheprog). | One small helper binary. On `get`, rebuild the file from chunks into a disk path. On `put`, chunk the file. | LOW to MEDIUM | LOW: Go outputs are plain files. Good dedup candidate. | MEDIUM |
| JVM: Gradle | HTTP build cache: `GET`/`PUT` on `/cache/<key>`. 200 hit, 404 miss, any 2xx on PUT. Basic auth only. Retries 3 times, then disables the remote cache for the rest of the build. Push and pull are separate settings. Gradle's own node is a Docker image with the same GET/PUT. | A local HTTP route. Return 404 fast on miss. Never return 5xx on peer trouble. | LOW | HIGH (LOW confidence: entries are likely gzip archives, not checked this session). | MEDIUM (protocol), LOW (entry format) |
| JVM: Maven | Build cache extension (Maven 3.9+ and 4). Remote is any Maven Resolver transport, plain HTTP is enough. Only designated CI builds upload (`maven.build.cache.remote.save.enabled=true`). Config in `.mvn/maven-build-cache-config.xml`. | Same HTTP server as Gradle with the Maven route. | LOW | Unknown. | MEDIUM |
| JS/TS: Turborepo | Documented Remote Cache API: `HEAD`/`GET`/`PUT` on `/artifacts/{hash}`, bearer token, optional `x-artifact-tag` for signed artifacts. Any `turbo` is compatible with the `v8` endpoints. Signing is a shared secret (`TURBO_REMOTE_CACHE_SIGNATURE_KEY`). A failed check is a cache miss. | HTTP route plus pass-through of the tag header. | LOW | LOW to MEDIUM (tar of build outputs). | MEDIUM (routes), LOW (HMAC formula is third-party) |
| JS/TS: Nx | Since Nx 20.8, a documented OpenAPI spec for a self-hosted server. Env: `NX_SELF_HOSTED_REMOTE_CACHE_SERVER`, `NX_SELF_HOSTED_REMOTE_CACHE_ACCESS_TOKEN` (bearer). Several community servers exist (Go, Rust, S3). No conformance test suite was found. | HTTP route per the spec. | LOW | LOW to MEDIUM. | MEDIUM |
| .NET: MSBuild | No standard remote build cache. MSBuild has an experimental project cache plugin API. Microsoft/MSBuildCache is preview (Azure Blob, Azure Pipelines backends, a read-only option). It needs `msbuild /graph /m /reportfileaccesses`. An exception in a plugin fails the build. | A C# plugin that talks to the slicecache daemon. Must never throw. | HIGH | Unknown. | MEDIUM |
| Scala: sbt 2.x | Built-in cached tasks. A gRPC client compatible with Bazel REAPI. Config: `Global / remoteCache := Some(uri("grpc://localhost:..."))`. `grpcs://` with headers for auth. sbt 1.x needs a different path (not researched). | Nothing extra once the REAPI front end exists. | LOW after REAPI | LOW to MEDIUM. | MEDIUM |
| Docker builds: BuildKit | Built-in cache exporters and importers: `inline`, `local`, `registry`, `gha`, `s3`, `azblob`. `mode=min` or `mode=max`. Some need a non-default builder driver. No pluggable external protocol was found (negative claim, not verified in docs). | Present one of: an OCI registry endpoint, an S3-compatible endpoint, or the GHA cache API. | HIGH | HIGH: layers are gzip or zstd. Users should set `compression=uncompressed` on export (memory, verify). | MEDIUM (backends), LOW (no plugin point) |
| REAPI (Bazel, Buck2, Pants, NativeLink-style clients) | gRPC: `ContentAddressableStorage` (`FindMissingBlobs`, `BatchUpdateBlobs`, `BatchReadBlobs`), `ByteStream`, `ActionCache`, `Capabilities`. Optional `SplitBlob`/`SpliceBlob` and zstd transfer compression. Bazel flags: `--remote_cache`, `--remote_cache_compression`, `--experimental_remote_cache_chunking`. bazel-remote also serves HTTP `/ac/` and `/cas/`. | A gRPC server. Cache only. No execution. | HIGH | LOW: REAPI blobs are raw. Best dedup case. | MEDIUM |

Side effect: if the REAPI server works, sbt 2.x works at once, and Bazel, Buck2 and Pants languages come with it.

## Feature Landscape

### Table Stakes (Users Expect These)

Missing any of these and the tool feels broken or unsafe.

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| Local cache that works with no peer and no backend | Every product here (sccache disk, ccache, Gradle local, Turbo local) works alone first | LOW | PROJECT.md "Works on one machine". Dedup of chunks still applies. |
| Fail open: never break or slow a build | Gradle disables the remote after errors. MSBuild plugin exceptions fail the build. Spegel gives a mirror 20 ms, then falls back. sccache docs warn that a slow first level hurts every request. | MEDIUM | Short peer deadline. Quick 404 on miss. Circuit breaker per peer. Daemon down means a miss, not an error. |
| Offline mode | A laptop on a train must still build from local entries | LOW | No network call on the hot path when peers are unreachable. Cache a "no peers" state. |
| Integrity check on every chunk | Core Value. Every chunk is checked against its BLAKE3 ID. | LOW | Check before use and before serving on. Reject and mark the peer. |
| Read/write split per machine or per role | Gradle push/pull, Maven save only on CI, MSBuildCache read-only flag, GOCACHEPROG read-only helpers, sccache read-only wrapper | LOW | A machine can be read-only. Needed for CI on fork PRs. |
| Size limit and LRU eviction | bazel-remote `max_size` with LRU. sccache disk LRU. GitHub: 10 GB per repo, 7 days idle, oldest first. Redis LRU advised by ccache. | MEDIUM | With dedup you evict entries, then collect unreferenced chunks. Never break an entry that still points to chunks. |
| Per-tool hook for the main tools (sccache first) | Users will not change their build tool | MEDIUM | See the front end map. Order by Milestone plan below. |
| Hit rate and bytes counters | sccache and ccache have a stats command. BuildBuddy and bazel-remote expose Prometheus counters for hit, miss, upload and download bytes. | LOW | `slicecache stats`: hits, misses, bytes served from local, peer, backend. JSON output. |
| Auth between peers | Bearer or basic auth is standard on every remote cache (Turbo, Nx, Gradle, Bazel, Depot token) | MEDIUM | For slicecache this is the signer or peer key, not a password. See Trust. |
| Signed action-cache entries and a trusted-signer list | Nix does this by default. Bazel does not and users are exposed. Turborepo has a weaker shared-secret form. A P2P cache without it lets any peer poison builds. | MEDIUM to HIGH | Ed25519 is the proposal in PROJECT.md. Unknown signer means a miss, never an error. |
| LAN discovery plus a static peer list | Peerix uses LAN broadcast. Spegel uses a DHT. Static list is the fallback when multicast is blocked. | MEDIUM | mDNS or UDP broadcast, plus config list. |
| One config format: flags, env, TOML | sccache uses env vars. Turbo and Nx use env vars. Gradle and Maven use project files. CI needs env. | LOW | Matches the PROJECT.md composition-root constraint. |
| A CI recipe for GitHub Actions | Most OSS projects and small teams run it. Depot, Turbo and sccache all ship one. | MEDIUM | See the CI section. Hosted runners are ephemeral and behind NAT (reasoned, LOW), so they act as clients, not peers. |
| Safe default for untrusted CI jobs | GitHub gives low-trust triggers (`pull_request_target`, `issue_comment`, `workflow_run`) read-only access to the default branch scope. Fork PRs are separate. | LOW | Default: untrusted runs read, never write. |

### Differentiators (Competitive Advantage)

These match the Core Value: same bytes stored and sent once, no service, every chunk checked.

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| Chunk-level dedup across builds, versions and machines for tools with no dedup (sccache, ccache, Go, Gradle, Turbo, Docker) | Gains come from many builds: 8.4 GiB to 3.2 GiB in the PROJECT.md measurement. REAPI vendors do CDC only for REAPI. | HIGH | Depends on getting raw bytes. Compressed entries may give no gain. Decide from Milestone 1 numbers. |
| P2P first, no service to run | Target groups have no platform team. All competitors need a server or a bucket. | HIGH | Transport, discovery, backend are traits in PROJECT.md. |
| Ask peers first, then the optional S3 backend | Fast on a LAN, still works when peers are asleep. S3 is an always-on copy, not a requirement. | MEDIUM | Peer deadline then backend. Backfill to local. |
| Transfer only missing chunks between peers | After a small code change, send a few KiB, not a whole entry | MEDIUM | Needs a chunk-have query by content ID. |
| Signer trust tiers (who may write for whom) | Answers CREEP, which signing alone does not stop. Example: entries signed by `ci-main` and my laptops are accepted. Entries from a PR runner key are not. | MEDIUM | This is policy on top of signatures. `TrustPolicy` trait. |
| Simple "add a machine" flow | Open question in PROJECT.md. Nix key lists are manual and a common pitfall (key mismatch, "not signed by any trusted key"). A short invite or key-enroll command is a real gain. | MEDIUM | Do not invent a PKI. Keep a list of public keys. |
| Bytes-saved report that separates dedup, peer and backend | Competitors show hit rate. None found show "bytes not stored" or "bytes not sent". | LOW to MEDIUM | Logical size vs stored size. Peer vs backend vs local bytes. Print as a GitHub job summary. |
| Aged-cache dedup gain shown to the user | Proves value over time | LOW | Falls out of the stats. Also the Milestone 1 measurement. |
| One daemon serves many tools | One cache for a mixed repo (Rust, Go, JS, Docker) | HIGH | Shared store means shared chunks across tools. |
| REAPI front end that keeps working with CDC clients | Bazel 8.7/9.1+ can send chunks. Accept them and store them in the same chunk store. | HIGH | Later milestone. |
| Self-hosted runner as a peer | Self-hosted CI runners can join the group as full peers | LOW once P2P works | Hosted runners cannot (see CI section). |
| `slicecache doctor` and per-tool setup snippets | Config UX is a top complaint with remote caches. Print the exact Gradle, Turbo, sccache or BuildKit lines. | LOW | Also warn about known dedup killers (compressed entries). |

### Anti-Features (Commonly Requested, Often Problematic)

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| Remote execution | Bazel users expect it. NativeLink and BuildBuddy sell it. | A scheduler and workers are a service to run. Out of the target groups' reach. | Cache only (CAS and action cache). |
| Hosted cache service or accounts, teams, RBAC | Depot, BuildBuddy, Nx Cloud, Gradle node products all have them | Needs a platform team and money. PROJECT.md Out of Scope. | Signer list and a peer list in a config file. |
| Web dashboard | Hosted products show hit rates in a UI | A web server and UI to maintain. Low value for a group of 2 to 10. | CLI stats, JSON, optional Prometheus text, GitHub job summary. |
| FUSE mount on the hot path | Looks like the natural way to share a store | Measured about 11% slower than direct disk. | Chunk store as a library. |
| New cache protocol | A cleaner design is tempting | Every tool already has a hook. A new protocol needs new client code in each. | Reuse sccache, REAPI, Gradle, Turbo/Nx, BuildKit protocols. |
| Computing cache keys for the tools | Would allow wrapping any command | Key correctness (inputs, env, toolchain) is each tool's job. Getting it wrong gives wrong builds that look fine. | Store what the tool gives. The key is opaque. |
| Wrap-any-command generic cache | "Cache my shell script" | Needs input tracking. Same wrong-build risk as above. | Out of scope. Use tools that track inputs. |
| Trust a shared secret only (Turborepo-style HMAC) | Simple to set up | One leaked secret lets anyone forge entries for everyone. No per-writer identity. | Per-signer Ed25519 keys and a trusted list. Pass Turbo's tag header through when the client uses it. |
| Bucket-only trust, first writer wins | Easy S3 setup | This is the CREEP design. Any PR writer can poison it. | Signed entries, trusted signers, read-only untrusted runs. |
| Trust on first use for new peers | Fewer prompts | A rogue LAN host gets trusted at once. | Explicit add of a public key. |
| Global DHT or public peer network | Spegel uses a DHT inside one cluster | Public peers are untrusted and need NAT, abuse and privacy work. | LAN discovery, static list, later an optional relay. |
| NAT traversal in the first release | Needed for remote contributors | Large cost. Open question in PROJECT.md. | LAN and static peers first. S3 backend for remote people. Relay later. |
| Own compression layer inside the front end | Saves bytes on the wire | Compressed data defeats chunk dedup. | Chunk raw bytes, zstd per chunk (as SliceFS does). Ask tools to export uncompressed where they allow it. |
| Telemetry that phones home | Product analytics | Breaks trust with a group that picks "no service" on purpose. | Local stats only. |
| Predictive warming or prefetch | Faster first build | Needs a model of the build. Not asked for. | Defer. |

## Feature Dependencies

```
Chunk store (SliceFS crates, BLAKE3 IDs)
    ├──requires──> Local-only cache (works with no peer and no backend)
    │                  ├──requires──> Hit rate and bytes counters
    │                  └──requires──> Size limit and LRU eviction (with chunk GC)
    ├──requires──> Chunk exchange by content ID
    │                  ├──requires──> Integrity check on every chunk
    │                  ├──requires──> LAN discovery + static peer list
    │                  └──requires──> Fail open: peer deadline, circuit breaker
    └──requires──> Per-tool front ends
                       ├── sccache (WebDAV/S3/Redis shape)  --needs--> raw-bytes decision (Milestone 1)
                       ├── ccache helper
                       ├── Go GOCACHEPROG                   --needs--> materialize file to disk
                       ├── HTTP family: Gradle, Maven, Turbo, Nx (one HTTP server, many routes)
                       ├── BuildKit (registry or S3 shape)  --needs--> uncompressed export
                       └── REAPI gRPC (CAS + AC)
                                ├──enables──> sbt 2.x, Bazel, Buck2, Pants
                                └──enhanced by──> SplitBlob/SpliceBlob

Signed action-cache entries
    ├──requires──> Key generation and trusted-signer list
    │                  └──requires──> "Add a machine" flow
    └──enhanced by──> Signer trust tiers (CREEP answer)
                           └──requires──> Read/write split (untrusted CI = read only)

Optional S3 backend ──requires──> Signed entries (bucket alone is the CREEP design)
Offline mode ──requires──> Local-only cache
GitHub Actions recipe ──requires──> Read/write split, S3 backend or a reachable self-hosted peer
Bytes-saved report ──requires──> Counters, chunk store dedup stats

Sealed-compression tools (sccache, BuildKit layers) ──conflicts──> Chunk dedup gain
Shared-secret-only trust ──conflicts──> Per-signer trust tiers
```

### Dependency Notes

- **Every front end requires the chunk store and the action-cache record.** Build those before any hook.
- **Eviction requires the chunk reference model.** Decide how entries point to chunks before writing GC. Evict entries in LRU order, then collect chunks no entry points to. If chunks are shared widely, a chunk is kept until its last entry goes.
- **Signed entries require key management first.** The signature format touches the action-cache record. Change it later and every stored entry is invalid. Fix the format in the early milestones.
- **REAPI `ActionResult` has no signature field** (not checked in the proto, LOW). Plan for a side record, for example a signature blob in CAS keyed by the action digest. Check this when the REAPI phase starts.
- **S3 backend requires signed entries.** Without them it repeats the CREEP flaw.
- **sccache and BuildKit conflict with dedup** unless raw bytes are reachable. This is the main risk to the Core Value. Milestone 1 measures it.
- **One HTTP server covers Gradle, Maven, Turborepo and Nx.** Routes differ. Plan one HTTP front end crate with route adapters.

## GitHub Actions (CI integration) facts

From the GitHub dependency-caching reference (read directly, MEDIUM to HIGH):

- 10 GB default per repository. Entries idle for 7 days are removed. Over the limit, oldest by last access go first, which can cause cache thrashing.
- A run reads its own branch and the default branch. A PR run also reads its base branch. Sibling and child branches are not readable.
- `pull_request` caches are scoped to the merge ref. Low-trust triggers get read-only access to the default branch scope.
- Rate limits per repo: 200 uploads and 1,500 downloads per minute.
- The cache service v2 is a Twirp API (`CreateCacheEntry`, `FinalizeCacheEntryUpload`, `GetCacheEntryDownloadURL`). Third-party, MEDIUM. sccache and BuildKit already have a `gha` backend that uses it.

What this means for slicecache:

- **GitHub-hosted runners are ephemeral and behind NAT, so other machines cannot reach them as peers.** This is reasoned, not sourced. Treat it as LOW until tested. So on hosted runners slicecache is a client: it asks a reachable peer, or the S3 backend.
- A setup action should install the binary, set the env for each tool, set read-only for untrusted triggers, and print stats in the job summary.
- A cheap fallback with no service: save and restore the chunk store directory with `actions/cache`. Dedup makes the saved store small. This is a candidate, not a researched fact.
- Self-hosted runners can be full peers.

## Other observability, eviction and config facts

- Observability in the wild: `sccache --show-stats` and `ccache -s` (memory, LOW). BuildBuddy and bazel-remote export Prometheus counters split by action cache vs CAS, and by hit, miss, upload, with sizes and durations. Depot and Gradle products add dashboards. Small groups do not need dashboards.
- Eviction in the wild: bazel-remote deletes least recently used files to stay under `--max_size`, with zstd storage by default. GitHub combines idle time with size. Redis advice is a memory cap with LRU.
- Compression in transfer: bazel-remote accepts `Content-Encoding: zstd` on PUT and `Accept-Encoding: zstd` on GET. Chunk transfer with zstd per chunk is the same idea.
- Depot: a hosted cache with Bazel, Gradle, Maven, Turborepo, sccache (WebDAV env), Go, Pants and moonrepo recipes, token auth and a configurable retention. It shows what "easy setup" means to users: a few lines of config per tool and one token. (MEDIUM, vendor docs.)
- Gradle's official node and Develocity add a UI, access control and replication (LOW, memory).

## MVP Definition

This follows PROJECT.md. Milestone 1 is a measurement spike, not a product.

### Launch With (Milestone 1: spike)

- [ ] Local chunk store used as a library, local-only mode — base for all later work
- [ ] sccache hook (WebDAV, S3 or Redis shape, pick the cheapest) — the tool in the spike
- [ ] Chunk exchange by content ID between two machines on one LAN, BLAKE3 check on every chunk — the spike question
- [ ] Counters: bytes moved, hits, misses, warm-build time on the second machine — the numbers that decide the design
- [ ] Aged-cache measurement: one cache filled from about 20 commits, plain size vs store size — the dedup question
- [ ] A check of whether sccache entries can be stored raw (or whether compression kills the gain) — main design risk

### Add After Validation (Milestone 2 and later, v1.x)

- [ ] Static peer list and LAN discovery as a stable feature — after the spike shows P2P gain
- [ ] Offline mode and fail-open behavior with peer deadline — needed before anyone trusts it on a real build
- [ ] Signed action-cache entries, trusted-signer list, add-a-machine flow — needed before any shared use
- [ ] Size limit and LRU eviction with chunk GC — needed before long-running use
- [ ] Optional S3 backend — after signing, so the bucket is not a CREEP risk
- [ ] Go GOCACHEPROG helper — low cost, good dedup candidate, early second tool
- [ ] HTTP family: Gradle, Maven, Turborepo, Nx — one server, many routes
- [ ] ccache helper
- [ ] `stats` command with bytes-saved split, `doctor`, per-tool setup snippets
- [ ] GitHub Actions setup action, read-only for untrusted triggers
- [ ] Signer trust tiers

### Future Consideration (v2+)

- [ ] REAPI CAS and action cache front end — large surface (gRPC, ByteStream, Capabilities). Brings sbt 2.x, Bazel, Buck2, Pants. Add CDC split/splice later.
- [ ] BuildKit front end — registry or S3 shape, dedup problem with compressed layers
- [ ] MSBuild plugin (C#) — preview API, HIGH complexity, no standard hook
- [ ] NAT traversal or relay for peers on other networks
- [ ] Optional Prometheus endpoint
- [ ] sbt 1.x path, other no-hook languages — decide per language

## Feature Prioritization Matrix

| Feature | User Value | Implementation Cost | Priority |
|---------|------------|---------------------|----------|
| Local-only cache on chunk store | HIGH | LOW | P1 |
| BLAKE3 check per chunk | HIGH | LOW | P1 |
| Chunk exchange by content ID on LAN | HIGH | MEDIUM | P1 |
| sccache hook | HIGH | MEDIUM | P1 |
| Counters (bytes, hits, time) | HIGH | LOW | P1 |
| Aged-cache dedup measurement | HIGH | LOW | P1 |
| Fail open and peer deadline | HIGH | MEDIUM | P1 for Milestone 2 |
| Offline mode | HIGH | LOW | P1 for Milestone 2 |
| Signed entries and trusted signers | HIGH | MEDIUM to HIGH | P1 for Milestone 2 |
| Eviction (LRU, chunk GC) | HIGH | MEDIUM | P1 for Milestone 2 |
| Static peer list and discovery | HIGH | MEDIUM | P1 for Milestone 2 |
| Read/write split | HIGH | LOW | P1 for Milestone 2 |
| Optional S3 backend | MEDIUM | MEDIUM | P2 |
| Go GOCACHEPROG helper | MEDIUM | LOW to MEDIUM | P2 |
| HTTP family (Gradle, Maven, Turbo, Nx) | HIGH | LOW to MEDIUM | P2 |
| ccache helper | MEDIUM | MEDIUM | P2 |
| Bytes-saved report, doctor, snippets | MEDIUM | LOW | P2 |
| GitHub Actions setup action | HIGH | MEDIUM | P2 |
| Signer trust tiers | MEDIUM | MEDIUM | P2 |
| Add-a-machine flow | MEDIUM | MEDIUM | P2 |
| REAPI front end | MEDIUM | HIGH | P3 |
| BuildKit front end | MEDIUM | HIGH | P3 |
| MSBuild plugin | LOW | HIGH | P3 |
| NAT traversal or relay | MEDIUM | HIGH | P3 |
| Prometheus endpoint | LOW | LOW | P3 |

**Priority key:**
- P1: Must have for launch (the spike, then the first usable release)
- P2: Should have, add when possible
- P3: Nice to have, future consideration

## Competitor Feature Analysis

| Feature | sccache / ccache | bazel-remote / NativeLink / BuildBuddy | Turborepo / Nx / Gradle node / Depot | Nix + Peerix, Spegel | Our Approach |
|---------|------------------|----------------------------------------|--------------------------------------|----------------------|--------------|
| Needs a server or bucket | Bucket or Redis or HTTP | Yes | Yes (Depot, Nx Cloud hosted) | No (P2P) | No. P2P first, S3 optional |
| Dedup | None | CDC (BuildBuddy, EngFlow) | None | Whole store paths / image layers | Chunk-level, all front ends |
| Trust of entries | Storage ACL | Write ACL, Bazel trusts results | Bearer token. Turbo has shared-secret tag | Signed, trusted-key list | Signed entries, signer tiers |
| Eviction | Local LRU | LRU by size (bazel-remote) | Retention (Depot), cleanup | None / registry-driven | Size limit plus LRU, chunk GC |
| Offline | Local disk | Client falls back to local | Local cache | Peerix works on a LAN | First-class |
| Observability | Stats command | Prometheus, UI | Dashboards (hosted) | None | CLI stats, bytes saved split |
| CI | GHA backend (sccache) | Self-hosted or SaaS | Setup docs, tokens | n/a | Setup action, read-only untrusted |
| Config UX | Env vars | Flags in `.bazelrc` | Env vars, project files | NixOS module | Flags, env, TOML, `doctor` |

## Gaps

- Gradle and sccache entry formats (compressed or not) were not verified. They decide the dedup gain. Milestone 1 should measure them.
- No source for "GitHub-hosted runners cannot be reached as peers". Test it early.
- BuildKit has no pluggable cache protocol: a negative claim, not checked in BuildKit source. Check before the BuildKit phase.
- Turborepo HMAC formula is third-party only. Read the OpenAPI JSON before relying on it.
- REAPI `ActionResult` signature carriage not checked in the proto.
- ccache 4.13 storage helper details came from one page. Check the helper IPC spec before the ccache phase.
- sbt 1.x remote cache path was not researched.
- Stats command names for sccache and ccache are from memory.
- Dragonfly, Kraken and Peerix details are from project docs, not tested.

## Sources

- [Go cmd/go cacheprog package](https://pkg.go.dev/cmd/go/internal/cacheprog) and Go issue [#59719](https://golang.org/issue/59719). Helpers: [platacard/cacheprog](https://github.com/platacard/cacheprog), [vearutop/gocacheprog](https://pkg.go.dev/github.com/vearutop/gocacheprog), [yonesko/gocacheprog](https://pkg.go.dev/github.com/yonesko/gocacheprog). MEDIUM.
- [sbt 2.x remote cache setup](https://www.scala-sbt.org/2.x/docs/en/reference/remote-cache-setup.html), [eed3si9n: sbt remote cache with Bazel compat](https://eed3si9n.com/sbt-remote-cache-with-bazel-compat), [bazel-remote](https://github.com/buchgr/bazel-remote). MEDIUM.
- [Microsoft/MSBuildCache](https://github.com/microsoft/MSBuildCache), [MSBuild ProjectCachePluginBase source](https://source.dot.net/Microsoft.Build/BackEnd/Components/ProjectCache/ProjectCachePluginBase.cs.html). MEDIUM (search summary, pages not opened).
- [Nx self-hosted caching](https://nx.dev/docs/guides/tasks--caching/self-hosted-caching), [Nx CVE-2025-36852 (CREEP) post](https://nx.dev/blog/cve-2025-36852-critical-cache-poisoning-vulnerability-creep), [NVD CVE-2025-36852](https://nvd.nist.gov/vuln/detail/CVE-2025-36852). MEDIUM (vendor source plus NVD).
- [Apache Maven Build Cache Extension, remote cache](https://maven.apache.org/extensions/maven-build-cache-extension/remote-cache.html). MEDIUM.
- [Docker BuildKit cache backends](https://docs.docker.com/build/cache/backends) and [GitHub Actions cache backend](https://docs.docker.com/build/cache/backends/gha/). MEDIUM.
- [sccache configuration and multi-level docs](https://docs.rs/crate/sccache/0.17.0/source/docs/MultiLevel.md), [ccache storage helpers](https://ccache.dev/storage-helpers.html), [ccache Redis storage](https://github.com/ccache/ccache/wiki/Redis-storage). MEDIUM.
- [Gradle HttpBuildCache](https://docs.gradle.org/current/javadoc/org/gradle/caching/http/HttpBuildCache.html), [Gradle build cache node forum thread](https://discuss.gradle.org/t/own-build-cache-server-backend/24645). MEDIUM.
- [Turborepo Remote Cache spec](https://turborepo.dev/api/remote-cache-spec), [vx remote cache design (third-party HMAC formula)](https://vznjs.github.io/vx/design/remote-cache/). MEDIUM (routes), LOW (formula).
- [BuildBuddy CDC blog](https://buildbuddy.io/blog/content-defined-chunking), [BuildBuddy CDC changelog](https://www.buildbuddy.io/changelog/bazel-remote-cache-cdc/), [EngFlow CDC blog (2026-07-15)](https://blog.engflow.com/2026/07/15/reduce-llvm-build-artifact-storage-costs-by-50-with-content-defined-chunking/), [BuildBuddy Prometheus metrics](https://buildbuddy.io/docs/prometheus-metrics-on-prem). MEDIUM.
- [Bazel remote caching docs](https://bazel.build/remote/caching), [Securing a shared remote cache](https://bazel.virtuslab.com/book/6~2~3/), [bazel-discuss thread on public HTTP cache risk](https://groups.google.com/g/bazel-discuss/c/0005BAB_mlI). MEDIUM (third-party book and mailing list).
- [Peerix](https://codeberg.org/mojamed/peerix), [NixOS wiki: signing store paths](https://wiki.nixos.org/wiki/Signing_store_paths), [Spegel](https://github.com/XenitAB/spegel), [Dragonfly docs](https://d7y.io/docs/next), [Azure peerd design](https://github.com/Azure/peerd/blob/main/docs/design.md). MEDIUM.
- [GitHub dependency caching reference](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching) (read directly). MEDIUM to HIGH.
- [Depot Cache](https://depot.dev/docs/cache/overview). MEDIUM (vendor).

---
*Feature research for: P2P, content-deduplicated, multi-language build cache*
*Researched: 2026-12-17*
