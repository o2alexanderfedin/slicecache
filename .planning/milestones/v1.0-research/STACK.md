# Stack Research

**Domain:** Peer-to-peer, content-deduplicated, multi-language build cache in Rust, on the SliceFS chunk store
**Researched:** 2026-12-17
**Overall confidence:** MEDIUM-HIGH. Crate versions and upstream source were read directly (HIGH). Fit judgments and some tool protocols rest on docs pages or search results (MEDIUM). Unverified items are listed under "Gaps".

**Evidence tags used below**

| Tag | Meaning | Max confidence |
|-----|---------|----------------|
| REG | crates.io registry API (version, date, dependencies) | HIGH for "this version exists and is current" |
| SRC | Upstream source or Cargo.toml read at `main` or a tag | HIGH for what the code does today |
| DOC | Official docs page fetched | MEDIUM |
| SEARCH | Web search result only | LOW to MEDIUM |
| MEM | Training knowledge, not re-checked | LOW |

The research-plan seam rated `websearch` and `webfetch` as LOW (`webfetch` stays LOW even when verified). So no row that rests only on a DOC page is marked HIGH.

---

## Recommended Stack

### Decisions in one table (read this first)

| Question | Decision | Why in one line |
|----------|----------|-----------------|
| P2P transport | **iroh 1.7.x** (QUIC, dial by Ed25519 key) with a **custom ALPN protocol** for chunks | Gives identity, hole punching and relay fallback that bare quinn lacks; ships a stable 1.x API |
| LAN discovery | **iroh-mdns-address-lookup 0.6.1** plus `MemoryLookup` for the static peer list | Same identity model as the transport; static list is the fallback |
| Chunk exchange | **Own small protocol**, not `iroh-blobs` | `iroh-blobs` README says "not yet production quality"; our chunks are at most 32 KiB, so bao streaming is not needed |
| Chunk store, chunker, hash, zstd | **SliceFS crates as git dependencies** (`chunk-store`, `object-core`, `storage-engine`) pinned to tag `v2.7.0` | Project constraint; they already do FastCDC, BLAKE3 IDs and zstd per object |
| Signing | **ed25519-dalek 3.0.0** | Same major that iroh uses, so one copy in the tree; node identity and signer can share a key type |
| HTTP fronts (sccache, Gradle, Maven, Turbo, Nx, ccache-HTTP, bazel-remote style REST) | **axum 0.8.9** on **hyper 1.13 / tokio 1.54** | All of these tools speak plain HTTP GET/PUT/HEAD on a path; one router, many small adapters |
| REAPI front | **tonic 0.14.11 + prost 0.14.6 + bazel-remote-apis 0.31.0** | The crate carries pre-generated server stubs for CAS, ActionCache, Capabilities and ByteStream |
| ccache front | **Storage helper** (`ccache-storage-<scheme>`), not HTTP | ccache 4.14 deprecates built-in HTTP and Redis and announces their removal |
| Go front | **GOCACHEPROG helper binary** (JSON lines over stdio) | Stable since Go 1.24 |
| Docker front | **OCI distribution API subset** served by axum, used as a BuildKit `type=registry` cache | Most mature BuildKit backend; S3 is marked experimental |
| Local metadata index | **redb 5.0.1** | Pure Rust, ACID, single file; matches SliceFS's own intent (it lists redb as a "later phase" dependency) |
| Async runtime | **tokio 1.54**, with `spawn_blocking` around `ChunkStore` | `ChunkStore` is a blocking struct, not async |

### Core Technologies

| Technology | Version | Purpose | Why Recommended | Evidence / Confidence |
|------------|---------|---------|-----------------|-----------------------|
| Rust (stable) | 1.100.x (latest stable tag is 1.100.1) | Language | iroh needs at least 1.91 and edition 2024; SliceFS CI uses 1.100.0 | REG/SRC, HIGH |
| `iroh` | 1.7.0 (2026-12-10) | QUIC endpoint, dial by `EndpointId` (an Ed25519 public key), hole punching, relay fallback | 1.0 shipped 2026-06-15 and has had 7 minor releases since; one identity concept serves transport, trust list and signing; own QUIC stack (`noq`, a Quinn fork with multipath and NAT traversal drafts) | REG/SRC, HIGH for version. MEDIUM for "right fit" (the 1.0 stability claims are the maintainers' own, SEARCH) |
| `iroh-mdns-address-lookup` | 0.6.1 (2026-10-20) | LAN discovery. mDNS moved out of `iroh` core into this separate crate | Built on `swarm-discovery`; depends on `iroh ^1.0.0` | REG/DOC, MEDIUM (pre-1.0 crate) |
| SliceFS `chunk-store` | git tag `v2.7.0` (commit `223f7a6683e9b4049b92f84efdd6920f4154e3c0`) | `ChunkStore` (put/read/contains/sync), `file::FileWriter`/`FileReader` (streaming FastCDC plus manifest tree), `Options` for hash and chunk profile, in-memory store for tests | The store we are required to reuse | SRC, HIGH for what exists. See "SliceFS reuse notes" |
| SliceFS `object-core` | same tag | `ObjectId` (1 tag byte + 32-byte digest = 33 bytes), `ChunkProfile` (default 4/8/32 KiB), hashers (BLAKE3-256 default, SHA-256) | This is how chunk cuts and IDs must be made so they match the store | SRC, HIGH |
| SliceFS `storage-engine` | same tag | `Writer`/`Reader`, tags and branches, leases, `collect` (GC), `Clock`, `SystemClock`, `ManualClock`, `DedupMap` | Provides a virtual clock and GC we can build on | SRC, HIGH |
| `blake3` | 1.8.9 | Whole-blob digests (REAPI BLAKE3, integrity checks of incoming chunks) | Same crate and major SliceFS uses | REG, HIGH |
| `ed25519-dalek` | 3.0.0 (2026-07-06) | Sign and verify action-cache entries | iroh requires `>=3.0.0-rc.0,<4`; using the same major avoids a duplicate | REG/SRC, HIGH for version; MEDIUM for design |
| `tokio` | 1.54.2 | Async runtime | Required by iroh, axum, tonic | REG, HIGH |
| `axum` | 0.8.9 | HTTP fronts | Thin router over hyper 1.x; custom methods are possible | REG, HIGH for version |
| `tonic` + `tonic-prost` | 0.14.11 | gRPC for the REAPI front | `bazel-remote-apis` 0.31.0 depends on tonic ^0.14.2 and prost ^0.14.1, so versions line up | REG, HIGH |
| `bazel-remote-apis` | 0.31.0 (2026-11-13, MIT) | Pre-generated REAPI v2 stubs | Contains `*_server` modules for `Execution`, `ActionCache`, `ContentAddressableStorage`, `Capabilities`, and `google.bytestream` server and client; BLAKE3 is in the digest-function enum. Third-party packaging by one author, so treat it as a replaceable layer (fallback: vendor `bazelbuild/remote-apis` v2.12.0 and run `tonic-prost-build`) | REG/SRC (read the crate source), MEDIUM |
| `redb` | 5.0.1 (2026-12-02) | Index: tool key to root `ObjectId`, last-access order for LRU, trusted-signer list | Pure Rust, no C build. SliceFS lists `redb 3.1` and iroh-blobs uses 4.1, so majors already coexist in this ecosystem | REG, HIGH for version; MEDIUM for choice (SQLite is a fair alternative) |
| `postcard` | 1.2.0 | Wire framing of the peer protocol and canonical bytes for signing | Compact, deterministic, serde-based, already in the iroh ecosystem | REG, MEDIUM |

### Front-end protocol matrix (what each hook needs and how slicecache serves it)

| Tool (front end) | Hook protocol | How to serve it | Payload format and dedup effect | Evidence | Phase hint |
|------------------|---------------|-----------------|--------------------------------|----------|-----------|
| **sccache 0.21.0** | Backends are OpenDAL services. **WebDAV** backend (`SCCACHE_WEBDAV_ENDPOINT`) works with `SCCACHE_WEBDAV_DISABLE_CREATE_DIR=true`, which leaves only GET/PUT (and DELETE). S3 with `SCCACHE_ENDPOINT` and `SCCACHE_S3_NO_CREDENTIALS` is the alternative. Startup `check()` reads then writes `.sccache_check`. Read timeout is `SCCACHE_CACHE_READ_TIMEOUT_SECS`, default 60 s | axum route `GET/PUT/HEAD/DELETE /{*key}` on `127.0.0.1` (or a Unix socket). **Do not** chain it behind sccache's own disk cache in M1 (double storage) | **Entry = ZIP whose members are declared "Stored" but hold zstd frames** (`put_object` writes `zstd::copy_encode`, level from `SCCACHE_CACHE_ZSTD_LEVEL`, default 3; the reader rejects any member that is not "Stored"). So the bytes on disk are zstd-compressed already; this contradicts SliceFS issue #705's "zip archives with no compression". There is no switch to turn it off. | SRC (sccache `main`, `cache_io.rs`, `storage.rs`, `compiler.rs`), HIGH for the format; MEDIUM for the slow-backend behavior (write timeout not found) | **M1** |
| **ccache 4.14.4** | **Storage helper** protocol (added in 4.13): ccache spawns `ccache-storage-<scheme>`; the helper listens on a Unix socket (`CRSH_IPC_ENDPOINT`, `CRSH_URL`, `CRSH_ATTR_*` env). Binary IPC: greeting (version 1 + capabilities), `get` 0x00, `put` 0x01, `remove` 0x02, `stop` 0x03, `info` 0x04, `exists` 0x05; keys at most 255 bytes, integers in host byte order | Small Rust binary `ccache-storage-slicecache` that forwards to the daemon over a local socket (the daemon owns the store lease). ~200 lines, no crate needed | ccache zstd-compresses entries by default; **set `compression = false`** (`CCACHE_NOCOMPRESS`) so chunk dedup works. Not possible together with `file_clone` or `hard_link` | SRC (`doc/remote_storage_helper_spec.md`, `news.adoc`), HIGH for protocol; MEDIUM for dedup effect | M2 (after the spike) |
| **Go (GOCACHEPROG)** | Go spawns the program; **JSON lines on stdin/stdout**; handshake `{ID:0, KnownCommands:[...]}`; commands `get`, `put`, `close`; put body arrives as a separate base64 JSON line; responses carry `DiskPath` (an absolute file path Go reads) | Helper binary `slicecache-gocacheprog` using `serde_json`. `get` must **materialize the body as a file** and return its path, so a small on-disk materialization directory is unavoidable on this path | Go output files are raw (MEM, unverified). Graduated from GOEXPERIMENT in Go 1.24 | DOC (pkg.go.dev, Go 1.24 notes via SEARCH), MEDIUM | M2 |
| **Gradle 9.x** | HTTP: `GET <base>/<cache-key>` (2xx hit, 404 miss), `PUT` (any 2xx ok), basic auth, redirects followed (307/308 keep PUT) | axum route under `/cache/{key}` | **gzip over tar** (`GZipBuildCacheEntryPacker` in Gradle source). Dedup defeated unless transcoded. Gradle does not hash the entry body (MEM, unverified), so a re-gzip with different bytes should be accepted; verify in the phase | DOC + SRC file names, MEDIUM | M2 |
| **Maven build-cache-extension 1.3.0** | Any store that supports HTTP `PUT`, `GET`, `HEAD`; URL layout not documented on the page; uploads need `-Dmaven.build.cache.remote.save.enabled=true`; WebDAV off by default since Maven 3.9.1 | Generic path-keyed blob route (same code as the sccache route) | Payload format not verified (stores `buildinfo.xml`, report XML and artifact archives) | DOC, LOW to MEDIUM; **needs a phase spike** | M3 |
| **Turborepo (API v8)** | `GET/HEAD/PUT /v8/artifacts/{hash}` with `teamId` or `slug` query; Bearer auth; headers `x-artifact-duration`, `x-artifact-tag`; optional `POST /v8/artifacts` and `/v8/artifacts/events`; env `TURBO_API`, `TURBO_TOKEN`, `TURBO_TEAM` (the env names are MEM; the page does not list them) | axum router | **tar + zstd (level 3, multithreaded)** per `turborepo-cache` source. With `"signature": true` Turbo signs artifact bytes with HMAC-SHA256; **a transcoded artifact fails verification and becomes a miss**, so store the exact bytes when signing is on | SRC + DOC, MEDIUM | M3 |
| **Nx 20.8+** | OpenAPI 3.0.0: `PUT/GET /v1/cache/{hash}`, Bearer token, `409` if the hash already exists, `Content-Length` required; env `NX_SELF_HOSTED_REMOTE_CACHE_SERVER` and `NX_SELF_HOSTED_REMOTE_CACHE_ACCESS_TOKEN` | axum router | Payload format **not verified** | DOC, MEDIUM for the API; LOW for payload | M3 |
| **BuildKit v0.35.2 (Docker)** | `--cache-to/--cache-from type=registry,ref=...` talks the **OCI distribution API** (blob upload, `HEAD/GET` blobs, manifests by tag or digest). `type=s3` exists but is labeled experimental. The default `docker` driver needs the containerd image store, else use a `docker-container` builder | axum subset of the distribution API; parse manifests with `oci-spec 0.10.0`; verify uploaded blobs with `sha2` (SHA-256 is the OCI digest) | Layers are gzip by default. **`compression=uncompressed` is listed in the BuildKit README but not on the Docker docs page**; OCI digests are over the stored bytes, so you cannot re-compress later; the exporter must be told to write uncompressed layers | DOC + SRC (README), MEDIUM | M4 |
| **REAPI (Bazel, Buck2, Pants, others)** | gRPC: `ContentAddressableStorage` (`FindMissingBlobs`, `BatchUpdateBlobs`, `BatchReadBlobs`, `GetTree`), `ByteStream` (read/write), `ActionCache` (`GetActionResult`, `UpdateActionResult`), `Capabilities`. Upstream REAPI is v2.12.0 (2026-02-12) | tonic server with the stubs from `bazel-remote-apis`. Digest = (hash, size) over the whole blob, so keep an index `digest -> root ObjectId` (the SliceFS file key is a manifest-tree hash, **not** the blob digest). Advertise SHA-256 and BLAKE3 | Bazel blobs are raw files, so dedup works well. Also add the bazel-remote style REST (`/cas/<sha256>`, `/ac/<key>`) for ccache `layout=bazel`-style clients | DOC + SRC (crate), MEDIUM | M5 |

**Cross-cutting rule: an "entry normalizer" per front end.** Where a tool compresses (sccache zstd in zip, Gradle gzip tar, Turbo tar.zst, BuildKit gzip layers, ccache zstd), decode to the raw payload before chunking, and re-encode on GET. Use **verify-or-fallback**: after decoding, re-encode with the guessed parameters; if the bytes match the original, store the raw payload plus a tiny recipe; if not, store the original bytes. Functional re-encoding without byte equality is acceptable only where the tool never hashes or signs the entry (sccache: the reader just runs `zstd::copy_decode` on a member marked "Stored"; Gradle: unverified). Turbo with signatures and OCI blobs require byte equality. (Design inference from the sources above, MEDIUM.)

### Supporting Libraries

| Library | Version | Purpose | When to Use | Evidence |
|---------|---------|---------|-------------|----------|
| `zstd` | 0.13.6 (SliceFS pins 0.13; 0.14.5 also current) | Decode sccache and Turbo payloads; recompress | Only in entry normalizers. Match SliceFS's major so only one `zstd-sys` is linked (it has `links = "zstd"`) | REG/SRC, HIGH |
| `zip` | 9.10.0 | Parse and write sccache entries | sccache front end only; sccache itself uses zip 9 | REG, MEDIUM |
| `flate2` | 1.1.11 | gzip for Gradle entries and OCI layers | Gradle and BuildKit normalizers | REG, HIGH |
| `tar` | 0.4.47 | Read tar structure of Gradle and Turbo entries | Normalizers that need to look inside, not for dedup (the chunker works on raw tar bytes) | REG, HIGH |
| `sha2` | 0.11.3 | SHA-256 for OCI digests and REAPI default digest | SliceFS also uses 0.11; stores may use SHA-256 as hash | REG/SRC, HIGH |
| `serde` / `serde_json` | 1.0.230 / 1.x | Config, GOCACHEPROG JSON | Always | REG, HIGH |
| `data-encoding` | 2.11.1 | base64 for GOCACHEPROG bodies, hex | Go helper | REG, MEDIUM |
| `bytes` | 1.12.2 | Zero-copy buffers for HTTP, gRPC, QUIC | Always | REG, HIGH |
| `tokio-util` | 0.7.20 | Codecs, stream adapters | Peer protocol framing | REG, HIGH |
| `futures-util` | 0.3.34 | Streams | Always | REG, HIGH |
| `oci-spec` | 0.10.0 | OCI manifest and descriptor types | BuildKit front only | REG, MEDIUM |
| `iroh-tickets` | 1.0.0 | Compact "join this group" tokens (an `EndpointAddr` as a string) | Candidate for "how a team adds a machine"; **evaluate in the trust phase** | REG, LOW (not yet read) |
| `irpc` | 1.0.0 | n0's typed RPC over iroh streams | Optional alternative to hand-framed postcard if request/response plumbing gets large | REG, LOW |
| `clap` | 4.6.10 (`derive`, `env`) | Flags and env | Composition root; SliceFS already uses clap 4 | REG, HIGH |
| `toml` | 1.2.3 | Config file | Composition root; SliceFS uses toml 1 | REG, HIGH |
| `thiserror` | 2.0.21 | Library errors | Every crate; SliceFS uses 2 | REG, HIGH |
| `anyhow` | 1.0.105 | Binary-level errors | Only in binaries | REG, HIGH |
| `tracing` + `tracing-subscriber` | 0.1.45 / 0.3 | Logs and spans | Always (iroh also uses tracing) | REG, HIGH |
| `parking_lot` | 0.12 | Locks | Match SliceFS if you share lock types; otherwise `std` is fine | SRC, MEDIUM |

### Development Tools

| Tool | Purpose | Notes |
|------|---------|-------|
| `cargo-nextest` 0.9.154 | Test runner | Faster, per-test process isolation |
| `proptest` 1.12.0 | Property tests (chunk round trips, protocol framing, entry normalizers byte-exact) | SliceFS also uses proptest |
| `tempfile` 3.27.0 | Temp stores | Same as SliceFS |
| `tokio` `test-util` feature | `start_paused` and `advance` for time-based tests | SliceFS's `storage-s3` tests do this; the project also wants its own `Clock` trait, so wrap `storage_engine::Clock`/`ManualClock` rather than invent a second one |
| In-memory `ChunkStore` (`ChunkStore::in_memory()` / `on_mem`) | Test double for the store | Exists in `chunk-store` |
| iroh test utils (`test-utils` feature, relay test server) and `patchbay` (Linux only) | Network simulation for NAT and relay tests | iroh's own dev dependency; evaluate for the NAT phase |
| A real LAN pair (two machines) | M1 acceptance | mDNS and multicast behave differently on Wi-Fi, VPNs and Docker; do not trust loopback tests |

---

## SliceFS reuse notes (read before designing the `ChunkStore` trait)

1. **Not on crates.io.** `chunk-store` on crates.io is an unrelated 2016 crate and `object-core` does not exist there. Use git dependencies pinned to `tag = "v2.7.0"` (commit `0bb4071...`). Never write a bare version string.
2. **Publishing blocker.** A crate with a git dependency cannot be published to crates.io. PROJECT.md wants reusable small crates. So keep the trait crates (`ChunkStore`, `Transport`, `ActionCache`, `TrustPolicy`, `EvictionPolicy` ...) free of any SliceFS import, and put the SliceFS adapter in its own crate that only the binary depends on. If SliceFS publishes its crates later, the adapter can follow.
3. **`ChunkStore` in SliceFS is a concrete, blocking struct with a writer lease, not a trait.** API seen: `put(&[u8]) -> ObjectId`, `read(&ObjectId) -> Vec<u8>`, `contains`, `read_many_into`, `sync`, `put_kind`, `publish_tag`, plus `file::FileWriter` and `FileReader` for streams. Consequences:
   - Wrap every call in `tokio::task::spawn_blocking` (or a dedicated pool); never call it on a reactor thread.
   - One daemon process owns the writable store (a writer holds a lease that must be renewed with `renew`). Thin clients (GOCACHEPROG helper, ccache helper, sccache pointing at HTTP) talk to the daemon over a local socket. A second writer process on the same store is not supported.
   - The slicecache `ChunkStore` trait is an adapter over this struct, plus an in-memory fake.
4. **No delete or LRU call is exposed.** Space is reclaimed by `storage_engine::collect` after roots (tags, pins, branches) are dropped. So eviction means: keep one root (tag or pin) per cache entry, drop roots in LRU order from our redb index, then run `collect`. This is the "eviction policy must be injected" gap named in SliceFS issue #705; plan a phase to settle it, and push generic parts back to SliceFS as the project rules say.
5. **A file key is a manifest-tree hash.** `FileWriter::finish` returns the root of an `SFM1` manifest tree (nodes are objects too, cut by content). It is not the BLAKE3 of the file. The peer protocol must therefore transfer **objects** (chunks and manifest nodes) by `ObjectId`, root first, children after, and `put_kind` needs links present before a parent is stored. Whole-blob digests (REAPI, OCI) need our own index to the root key.
6. **Peers must agree on hash and chunk profile.** A store fixes both at creation (`store create --hash --chunk-profile`). Exchange them in the protocol handshake and refuse mismatching peers; otherwise chunks never match and dedup silently drops to zero.
7. **Chunking goes through `object_core::ChunkProfile` and `chunk_store::file`, not directly through the `fastcdc` crate.** SliceFS pins `fastcdc 3.2`; crates.io has 5.0.0. Cut points must be identical to the store's, so never add a second chunker version.
8. **S3 backend:** SliceFS has a reference `storage-s3` crate (it pins `aws-sdk-s3 =1.163.0` exactly). For the optional always-on backend, depend on it through git and do not add your own `aws-sdk-s3`; a second pin would conflict. Decide in that phase between reusing `storage-s3` (a whole-store backend) and a thin `Backend` trait over `object_store 0.14.3` or `opendal 0.60.0` (object-per-chunk).

---

## Peer-to-peer details (iroh)

- **Endpoint setup for the spike:** `Endpoint::bind(presets::Minimal)`. `Minimal` sets only the crypto provider: no relay, no address lookup. Do **not** use `presets::N0`: it publishes your endpoint IDs to n0's DNS and turns on n0's public relays (SRC, `presets.rs`). A bare `Endpoint::builder` starts with `RelayMode::Disabled`.
- **Discovery:** add `MdnsAddressLookup::builder().build(endpoint.id())` through `endpoint.address_lookup()`, and subscribe to `DiscoveryEvent::Discovered/Expired` to learn peers. Feed the static peer list into a `MemoryLookup`. mDNS here is `swarm-discovery`, "a variation of mDNS" per the crate docs, so it does not talk to Bonjour or Avahi browsers; `mdns-sd 0.23.0` is the standard DNS-SD option if interoperability ever matters.
- **Anyone on the LAN is discoverable.** mDNS tells you who is nearby, not who is trusted. The `ProtocolHandler::accept` for our ALPN must check `connection.remote_id()` against the `TrustPolicy` allow list and drop the rest.
- **Protocol:** register our own ALPN (for example `/slicecache/chunks/1`) with `Router::builder(endpoint).accept(ALPN, handler)`. Frames: `Have/Want` lists of 33-byte object IDs, batched; reply with objects. Always hash received bytes and compare to the ID before storing. One bidirectional stream per batch, not per chunk (8 KiB average chunks make per-chunk streams a latency trap).
- **Relays for other networks (later phase):** run the `iroh-relay` server yourself (same code n0 runs, Apache-2.0 or MIT) and pass a `RelayMode::Custom` map. The usage policy of n0's public relays was **not verified** (docs page returned 404): treat them as unsuitable for production until confirmed.
- **Default features to review:** `portmapper` (opens router ports through UPnP and similar) and `fast-apple-datapath` (private Apple APIs) are on by default. Both are reasonable to turn off for a LAN-first, privacy-minded tool; decide in the transport phase.
- **Crypto provider:** iroh defaults to `ring` with an ML-KEM hybrid (`tls-ring-ml-kem`). SliceFS `storage-s3` also uses rustls with `ring`. Keep `ring` everywhere to avoid a second provider and the C toolchain that `aws-lc-rs` needs.

---

## Existing open-source projects (prior art, not dependencies)

| Project | What it is | Use for us | License / status | Evidence |
|---------|------------|------------|------------------|----------|
| **bazel-remote** (buchgr) | Go; HTTP/1.1 and gRPC REAPI cache; disk LRU; S3/GCS/Azure proxy backends; zstd over HTTP; v2.6.4 (2026-10-20) | Reference for the REST layout (`/cas/<sha256>`, `/ac/<key>`) and LRU semantics; also a good conformance peer to test our REAPI front against | Apache-2.0 | SRC, MEDIUM |
| **NativeLink** (TraceMachina) | Rust REAPI cache and executor | Read for ideas (store composition). **Do not depend on it**: license is **FSL-1.1-Apache-2.0**, not Apache-2.0 (LICENSE file). Its store types were not studied here | FSL-1.1-Apache-2.0 | SRC, HIGH for license |
| **BuildBuddy**, **Buildbarn** (`bb-storage`) | Go REAPI servers | Reference behavior only | Both published; BuildBuddy shows `NOASSERTION` on GitHub, check before reading code | SRC, LOW |
| **turborepo-remote-cache** (ducktors) | Node Turbo cache server | Executable spec for Turbo API quirks; useful as a test peer | MIT | SRC, MEDIUM |
| **Spegel** | P2P OCI registry mirror (Go) | Prior art for P2P layer sharing for the Docker front | MIT | SRC, LOW (not studied) |
| `tinymold`, `nessie-reapi`, `cuenv-cas`, `hd-cas` | Small crates.io projects that overlap (BLAKE3 CAS, REAPI cache subset) | **Not dependency candidates**: very low download counts, single authors. Skim only to check they do not already cover a niche | various | REG, LOW |

Nothing found combines content-defined dedup, P2P exchange and many build-tool hooks. The value of slicecache is the combination, not any single part.

---

## Installation

```toml
# Cargo.toml of the binary crate (composition root). Trait crates import none of the SliceFS crates.
[dependencies]
# SliceFS: git, pinned. Never a version string (crates.io has an unrelated chunk-store).
chunk-store    = { git = "https://github.com/o2alexanderfedin/slicefs", tag = "v2.7.0" }
object-core    = { git = "https://github.com/o2alexanderfedin/slicefs", tag = "v2.7.0" }
storage-engine = { git = "https://github.com/o2alexanderfedin/slicefs", tag = "v2.7.0" }

# P2P
iroh                      = "1.7"
iroh-mdns-address-lookup  = "0.6.1"

# Crypto and hashing
ed25519-dalek = "3.0"
blake3        = "1"
sha2          = { version = "0.11", default-features = false }

# Async, HTTP, gRPC
tokio             = { version = "1.54", features = ["rt-multi-thread", "net", "time", "macros", "fs", "io-util", "signal"] }
axum              = "0.8"
tonic             = "0.14"
prost             = "0.14"
bazel-remote-apis = "0.31"      # M5 only

# Index, wire, config
redb      = "5"
postcard  = { version = "1.2", features = ["use-std"] }
serde     = { version = "1", features = ["derive"] }
serde_json = "1"
clap      = { version = "4", features = ["derive", "env"] }
toml      = "1"
thiserror = "2"
tracing   = "0.1"

# Entry normalizers (add per front end)
zstd  = "0.13"      # match SliceFS
zip   = "9"
flate2 = "1"
tar   = "0.4"

[dev-dependencies]
proptest = "1"
tempfile = "3"
```

```bash
# Toolchain and test runner
rustup default stable            # needs >= 1.91 (iroh); SliceFS CI uses 1.100.0
cargo install cargo-nextest --locked
```

---

## Alternatives Considered

| Recommended | Alternative | When to Use the Alternative |
|-------------|-------------|------------------------------|
| iroh 1.7 | **quinn 0.11.12 + rustls 0.23.49 + mdns-sd 0.23.0** | LAN-only forever. You must build identity (pinned self-signed certs), discovery and a relay story yourself. No NAT traversal at all, which is open question 4 in PROJECT.md |
| iroh 1.7 | **rust-libp2p 0.57.1** (mDNS, relay v2, DCUtR, Kademlia, QUIC) | You need a DHT or gossip mesh across strangers (the "open-source contributors" group). Larger API (`Swarm`, `NetworkBehaviour`), more moving parts for a small trusted group |
| Custom chunk protocol on iroh | **iroh-blobs 0.105** | Large blobs with range requests and bao verification. Its README says "not yet production quality; use 0.35 for production"; it also brings its own store, which duplicates SliceFS |
| ed25519-dalek 3 | `ed25519-compact`, `ring` Ed25519, `ssh-key`, minisign format | If you want signatures verifiable by existing tooling (ssh-keygen -Y, minisign). Not needed for M1 |
| axum fronts for sccache | **S3 emulation** (`s3s 0.17.0`) | If a tool only speaks S3 (BuildKit `type=s3` is experimental; sccache can use WebDAV instead). Large surface (SigV4, multipart) for little gain |
| sccache via WebDAV/HTTP | sccache **Redis** backend with a tiny RESP server | Only if WebDAV semantics cause trouble; RESP GET/SET is simple, but it adds a second protocol to maintain |
| redb 5 | **rusqlite 0.44** (bundled SQLite) | If you want ad-hoc SQL for debugging eviction and stats. Costs a C build; fine if you accept it |
| `ccache` helper protocol | ccache built-in HTTP (`layout=bazel`) | Not for new work: HTTP and Redis built-ins are deprecated and removal is announced |
| BuildKit `type=registry` | `type=local` OCI directory | Quick prototype with no server, but it writes a materialized directory, which defeats store-once |
| Own HTTP fronts | Run **bazel-remote** or **Nginx** as the HTTP endpoint | Quick spike baseline to compare against (no dedup, no P2P) |

## What NOT to Use

| Avoid | Why | Use Instead |
|-------|-----|-------------|
| A bare version string for `chunk-store` or `object-core` | crates.io `chunk-store` is an unrelated 2016 crate; `object-core` is not published | Git dependency with `tag = "v2.7.0"` |
| `fastcdc` 5.0.0 as a direct dependency | SliceFS pins 3.2; chunk cuts would differ from the store and dedup would silently degrade | `object_core::ChunkProfile` and `chunk_store::file::FileWriter` |
| `zstd` 0.14 as a direct dependency (for now) | SliceFS uses 0.13; same `zstd-sys` `links` key means one version must satisfy both, which usually unifies but adds risk | `zstd = "0.13"`; move when SliceFS moves |
| Own `aws-sdk-s3` pin | `storage-s3` pins `=1.163.0` exactly; a second constraint breaks resolution | Go through SliceFS `storage-s3`, or use `opendal`/`object_store` for the optional backend |
| `presets::N0` in iroh | Publishes endpoint IDs to n0's DNS and uses n0's public relays; wrong default for a private LAN tool | `presets::Minimal`, `RelayMode::Disabled`, add custom relays by choice |
| `iroh-blobs` as the transport | README warns it is not production quality; separate store; per-blob protocol | Own ALPN protocol with batched object transfer |
| A FUSE mount on the hot path | Already ruled out (measured about 11% slower) | `ChunkStore` as a library |
| ccache built-in `http://` or `redis://` storage | Deprecated in 4.14, removal announced for the next non-bug-fix version | `ccache-storage-<scheme>` helper |
| Calling `ChunkStore` from async code directly | It is blocking and takes locks | `spawn_blocking`, or a dedicated store thread with a channel |
| Letting each tool process open the store | One writer lease per store | One daemon; thin clients over a local socket |
| Transcoding Turbo artifacts when `signature: true` | HMAC over the artifact bytes fails and the entry becomes a miss | Store exact bytes; dedup only unsigned entries or use a byte-exact recipe |
| `libp2p` just for mDNS | Pulls a large stack for one feature | `iroh-mdns-address-lookup` (or `mdns-sd` for standard DNS-SD) |
| NativeLink as a code dependency | FSL-1.1-Apache-2.0 restricts competing use for two years | Own tonic server on `bazel-remote-apis` |
| `figment` for config | Last release 2024-05; the project only needs flags, env and TOML | `clap` (with `env`) + `serde` + `toml`, layered by hand in the composition root |

## Stack Patterns by Variant

**If the spike (Milestone 1) is the only goal:**
- Build only: `iroh` (Minimal + mDNS + `MemoryLookup`), the chunk protocol, the SliceFS adapter, and the axum WebDAV-subset route for sccache.
- Skip signing, redb, relays, tonic. A flat in-memory map `key -> root ObjectId` is enough for the action index.
- Measure the aged-cache dedup **twice**: on the sccache entries as stored (zstd inside zip) and on the entries after the normalizer decodes the zstd members. The sccache source shows members are zstd-compressed, which may explain how much of the 8.4 GiB to 3.2 GiB gain is from whole-entry duplicates and how much more a decode would add. Report both numbers.

**If peers sit on different networks:**
- Add a self-hosted `iroh-relay`, then evaluate hole punching with `patchbay`/relay test server. Keep the static peer list and relay URL in config.

**If a front end's tool compresses its entries:**
- Add its normalizer (verify-or-fallback). Prove byte-exact round trip with `proptest` on real entries before trusting it.

**If a language has no native hook (C#/F# MSBuild, Scala):**
- REAPI-based build rules or a wrapper; decide per language in a later phase. Nothing in this stack blocks it.

## Version Compatibility

| Package A | Compatible With | Notes |
|-----------|-----------------|-------|
| `iroh 1.7.0` | `ed25519-dalek >=3.0.0-rc.0,<4`, `rand 0.10`, `rustls >=0.23.46`, `tokio >=1.44`, edition 2024, MSRV 1.91 | Use `ed25519-dalek 3.0` and `rand 0.10` in our crates to avoid duplicates |
| `iroh-mdns-address-lookup 0.6.1` | `iroh ^1.0.0`, `iroh-base ^1.0.0`, `swarm-discovery ^0.6` | Pre-1.0: pin exactly in `Cargo.lock` and read its changelog on each bump |
| `iroh-blobs 0.105` (not used) | `iroh ^1.0.0`, `redb 4.1` | Shown only because it pulls a third redb major |
| SliceFS `v2.7.0` crates | edition 2021 (`chunk-store`, `object-core`, `storage`) and 2024 (`storage-engine`, `pools`, `slicefs-traits`); `blake3 1`, `sha2 0.11`, `zstd 0.13`, `fastcdc 3.2`, `thiserror 2`, `parking_lot 0.12`; CI toolchain 1.100.0 | Our toolchain must be at least what edition 2024 needs |
| SliceFS `storage-s3` | `aws-sdk-s3 =1.163.0`, `aws-smithy-http-client =1.5.3`, `rustls 0.23` with `ring` | Exact pins: do not add another `aws-sdk-s3` |
| `tonic 0.14.11` | `prost 0.14.6`, `tonic-prost 0.14.11`, `bazel-remote-apis 0.31.0` (needs `tonic ^0.14.2`, `prost ^0.14.1`) | All 0.14 line |
| `axum 0.8.9` | `hyper 1.13`, `tokio 1.x` | `tower-http` versions must match the axum minor if used |
| `zstd 0.13.6` / `0.14.5` | `zstd-sys 2.x` (`links = "zstd"`) | One `zstd-sys` in the graph; `zstd-sys 2.2.0+zstd.1.6.0` exists; check `cargo tree -d` |
| `redb 5.0.1` | independent of `redb 3.x`/`4.x` copies | Different majors can coexist, but each DB file is tied to its major |
| `sccache 0.21.0` | `opendal 0.59.4`, `zip 9`, `zstd` | `opendal` is at 0.60.0; irrelevant to us unless we choose it for the optional backend |

## Gaps (not verified; resolve in phase research)

| Gap | Why it matters | Where to resolve |
|-----|----------------|------------------|
| Entry payload formats of **Maven** and **Nx** | Decides whether a normalizer is needed and how much dedup is possible | Spike in the JS/JVM front-end phase |
| Whether **Gradle** accepts an entry with different gzip bytes (no body hash check?) | Needed for a functional transcode | Same spike |
| **sccache write timeout and slow-backend behavior** (only the 60 s read timeout was found; `TimeoutLayer` is applied only for Redis) | PROJECT.md open question; decides whether a miss-fast policy and async writes are needed | M1 measurement; add a latency-injecting test peer |
| **n0 public relay** usage policy and limits (docs page 404) | Decides whether any default relay can be shipped | Transport/NAT phase |
| **Gradle `allowInsecureProtocol`** for `http://localhost` cache URLs (MEM) | Setup docs for the JVM front | JVM front-end phase |
| **Go cache entry bytes** (raw vs compressed) (MEM) | Dedup potential on the Go path | Go front-end phase |
| **BuildKit `compression=uncompressed`** with the registry exporter on a current builder | Docker dedup depends on it | Docker front-end phase (high research flag) |
| How slicecache **drops a root and reclaims space** with `storage_engine::collect` safely while other writers exist | Eviction design | Eviction phase, with an upstream SliceFS change likely |
| `iroh-tickets` fitness for **adding a machine to a team** | Trust enrollment UX | Trust phase |
| mDNS behavior on **macOS, Docker, VPN, guest Wi-Fi** | LAN discovery may silently find nobody | M1 real-LAN test; keep the static list working first |
| NativeLink store design and `bazel-remote` internals | Only prior art; not blocking | Skip unless REAPI phase needs ideas |

## Sources

- crates.io API (versions and dates read 2026-12-17): iroh 1.7.0, iroh-mdns-address-lookup 0.6.1, iroh-blobs 0.105.0, noq 1.7.0, quinn 0.11.12, libp2p 0.57.1, rustls 0.23.49, mdns-sd 0.23.0, ed25519-dalek 3.0.0, blake3 1.8.9, sha2 0.11.3, zstd 0.13.6 and 0.14.5, zip 9.10.0, flate2 1.1.11, tar 0.4.47, tonic 0.14.11, prost 0.14.6, bazel-remote-apis 0.31.0 (with its dependency list and downloaded source), axum 0.8.9, tokio 1.54.2, redb 5.0.1, postcard 1.2.0, clap 4.6.10, toml 1.2.3, oci-spec 0.10.0, s3s 0.17.0, opendal 0.60.0, object_store 0.14.3. HIGH for versions.
- `github.com/o2alexanderfedin/slicefs` at `v2.7.0`: workspace `Cargo.toml`, `crates/{chunk-store,object-core,storage,storage-engine,storage-s3,pools}` (Cargo.toml and lib/engine/file sources), README, issue #705. HIGH for what exists.
- `github.com/n0-computer/iroh` (`iroh/Cargo.toml`, `address_lookup.rs`, `endpoint/presets.rs`, `endpoint.rs`, `protocol.rs`), `n0-computer/noq` README, `n0-computer/iroh-blobs` README and Cargo.toml; `docs.rs/iroh-mdns-address-lookup/0.6.1`; iroh blog posts on 1.0 (SEARCH, MEDIUM).
- `github.com/mozilla/sccache` (`docs/Configuration.md`, `docs/Webdav.md`, `src/cache/{cache_io,storage,redis,webdav}.rs`, `src/compiler/compiler.rs`, `src/config.rs`), release v0.21.0 (2026-12-04). HIGH for source, MEDIUM overall.
- `github.com/ccache/ccache` (`doc/remote_storage_helper_spec.md`, `doc/news.adoc`, release v4.14.4 2026-11-30) and `ccache.dev/manual/latest.html`. HIGH for protocol.
- `pkg.go.dev/cmd/go/internal/cacheprog`; Go 1.24 release notes (SEARCH). MEDIUM.
- `turborepo.dev/api/remote-cache-spec` and `turborepo.dev/docs/core-concepts/remote-caching`; `vercel/turborepo` `crates/turborepo-cache` source (zstd archives). MEDIUM.
- `nx.dev/docs/kb/self-hosted-caching` (custom cache OpenAPI). MEDIUM.
- `docs.gradle.org/current/userguide/build_cache.html`; Gradle source file names `GZipBuildCacheEntryPacker.java`. MEDIUM.
- `maven.apache.org/extensions/maven-build-cache-extension/remote-cache.html` (version 1.3.0). LOW to MEDIUM.
- `docs.docker.com/build/cache/backends/registry/` and `moby/buildkit` README (v0.35.2). MEDIUM.
- `bazelbuild/remote-apis` releases (v2.12.0), `buchgr/bazel-remote` README, `TraceMachina/nativelink` LICENSE (FSL-1.1-Apache-2.0). MEDIUM to HIGH.
- Research cache: ten digests stored with the `research-store` seam under the keys of `slicecache-stack-plan-input.json`. Note: five keys that belong to a parallel researcher's questions were briefly overwritten with mislabeled digests by this run (a shared scratch file name collided) and were then replaced with accurate or "not researched" LOW entries; the parent should know in case another researcher reads them.

---
*Stack research for: P2P content-deduplicated multi-language build cache (Rust, SliceFS chunk store)*
*Researched: 2026-12-17*
