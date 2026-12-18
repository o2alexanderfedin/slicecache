# Architecture Research

**Domain:** P2P, content-deduplicated, multi-language build cache (Rust), built on the SliceFS chunk store as a library
**Researched:** 2026-12-17
**Confidence:** MEDIUM (SliceFS facts are read from local source and are solid. External facts are tagged by the research seam, which rates the tool path and not the source. The P2P lookup design is our own reasoning: no verified precedent for a P2P-native build cache was found.)

Confidence tags: **[HIGH]** local source or project documents read directly (SliceFS repo, PROJECT.md, issue #1). External claims carry the tier from the seam (`classify-confidence`): a page read with `webfetch` alone is **[LOW]**, and a claim cross-checked through `websearch` is **[MED]**. The seam rates the tool path, not the source. A tag `[LOW, primary]` means the official text was read directly and is probably right, but one provider path backs it. Treat LOW as "verify before it drives a decision". The seam routed every research question to `websearch`; follow-up reads used `webfetch` and local `curl` of the REAPI proto.

## Executive position

1. **One two-level core.** Every front end maps onto: (a) a content-addressed object store (SliceFS chunks plus manifest trees) and (b) a signed key-to-outputs table (the action cache, "AC"). Tools whose protocol is "key to one blob" (sccache, ccache, Gradle, Turborepo, Nx) become an AC entry with one output. Tools with two levels (REAPI, GOCACHEPROG, BuildKit) map one to one.
2. **One daemon per machine, library-first.** The core is a library. The daemon is its composition root. Front ends are servers inside the daemon or thin shims that talk to it. The daemon owns the one writer on the local store.
3. **Entry-first fetch, no "who has this chunk" search.** A peer that gives a signed entry is the oracle for its chunks. Ask for the entry, then pull the missing objects from that peer in batches. No DHT, no bloom filters, no per-chunk probes at this scale.
4. **The backend is a special always-on peer.** It has the same read/write shape as a peer. The fetcher walks an ordered list of sources: local, peers, backend.
5. **Eviction is by reachability, not by chunk.** SliceFS has no delete-by-ID. To evict, drop the root that keeps an entry alive, then let the SliceFS collector run. This shapes the whole local metadata design.
6. **Tool-side compression is the unknown that decides dedup.** sccache entries are a zip of zstd-compressed members, and the sccache disk cache stores those same bytes. PROJECT.md still measured 8.4 GiB plain to 3.2 GiB in a SliceFS store (about 62% saved) on an old sccache folder, so compressed entries already dedup well in at least that case. What is not known is how much more a decode-on-put transform would add, and what it costs. Measure both in milestone 1.

## Standard Architecture

### How the reference systems are structured

| System | Structure | What slicecache takes from it |
|--------|-----------|-------------------------------|
| bazel-remote, BuildBuddy cache, Buildbarn (bb-storage) | A server with a CAS and an AC, a local disk store with LRU, and optional proxy to S3/GCS/HTTP. Buildbarn splits a CAS into chunk storage plus a chunk-mapping storage that records how blobs decompose [LOW] | CAS plus AC as the two core tables. A local store in front of a slower one. |
| NativeLink (Rust) | Stores are decorators composed by config: `fast_slow` (fast first, copy hits into fast, uploads go to both), `dedup` (FastCDC chunks in one store, an index in another), `existence_cache`, `verify`, `completeness_checking` (AC only: all outputs must exist in the CAS), `compression`, `shard`, `size_partitioning` [MED, primary + search] | The decorator idea, the `fast_slow` read-through, and `completeness_checking`. Our source chain is a `fast_slow` chain with peers in the middle. |
| REAPI v2.13 | `ActionCache` (Get/UpdateActionResult), `ContentAddressableStorage` (FindMissingBlobs, BatchUpdate/ReadBlobs, `GetChunkMapping`, `RegisterChunkMapping`), ByteStream for big blobs, `Capabilities`. Chunking enum has `FAST_CDC_2020` and `REP_MAX_CDC` [LOW, primary] | Chunked blobs are already in the protocol. The upload rule is "upload chunks first, then register the mapping", the same order SliceFS needs (links before parents). |
| casync / desync | Chunks are plain files named by hash. An index file lists the chunks of a file. Stores chain behind a local cache. The chunk server is a static file host. Extract uses local "seeds" and fetches only missing chunks [LOW, primary] | The "index first, then only missing chunks" shape. Our manifest root plays the index file. |
| Nix binary caches | A `narinfo` is a small signed pointer to content. The signature covers a fingerprint `1;storePath;narHash;narSize;refs`, uses ed25519, and a client trusts a list of public keys, needing at least one valid signature [LOW] | The exact model for signed AC entries and `TrustPolicy`. The signature is on the entry, so any peer or the backend can relay it. |
| IPFS Bitswap | Want-lists, with want-have / want-block and have / dont-have (v1.2.0). Peers are the connected set. Blocks up to 2 MiB, messages up to 4 MiB [LOW, primary] | The batched have/want idea. We do not need its DHT-backed discovery. |
| iroh / iroh-blobs | QUIC dialed by public key, hole punching, relay fallback. Blobs named by BLAKE3 root hash, verified streaming, hash sequences, a `Downloader` over many peers. mDNS lookup is an opt-in crate in iroh 1.x. Current: iroh 1.7.0 (docs.rs, 2026-12-10) [MED] | Use iroh as the transport substrate. Do not use iroh-blobs (see below). |
| sccache | A client plus a per-user server that talks to a storage backend. Backends include disk, S3, redis, memcached, GCS, Azure, gha, webdav, oss, cos, plus a `SCCACHE_MULTILEVEL_CHAIN` [LOW, primary] | Our sccache front end is a server that sccache sees as WebDAV (or redis, or S3). |

No verified precedent for a P2P-native build cache turned up in this research. That is a gap, not a reason to stop. The design below reuses proven parts (CAS, signed pointers, chunk exchange) and adds only the glue.

### System overview

```
 build tools                       ONE DAEMON PER MACHINE (slicecached)
 ───────────                       ─────────────────────────────────────────────────────────
 sccache ──WebDAV/redis──┐   ┌── Frontends (trait Frontend) ──────────────────────────────┐
 ccache  ──HTTP─────────┤   │ sccache | http(gradle,turbo,nx,ccache) | reapi | oci | local│
 gradle/turbo/nx ─HTTP──┤   └───────────────────────┬────────────────────────────────────┘
 bazel/buck2 ───gRPC────┤                           │  CacheApi (get_entry, open_blob,
 buildkit ──registry────┤                           │           put_blob, put_entry)
 go ──GOCACHEPROG──► slicecache-goprog (shim) ─UDS──┘
                                                    ▼
   ┌────────────────────────────── slicecache-core: Engine ──────────────────────────────┐
   │ singleflight · deadline budgets · stats (Meter) · source chain · completeness check   │
   │                                                                                      │
   │  local-first ─► peers (Transport+Discovery) ─► backend (optional)                    │
   └──┬─────────────┬──────────────┬───────────────┬──────────────┬───────────────┬──────┘
      ▼             ▼              ▼               ▼              ▼               ▼
  ChunkStore    ActionCache    TrustPolicy    EvictionPolicy   Transport/       Backend
  (+Chunker)    (signed        (signers,      (LRU, size       Discovery        (S3 SliceFS
  SliceFS lib   entries +      peer admit)    limit)           (QUIC/iroh,      store or none)
  + manifests   meta DB)                                       mDNS, static)
      │             │                                                │
  local SliceFS   redb file                                     other machines
  store dir       (index, LRU stats, alias map)                 (same daemon, same protocol)

  Clock is injected into everything above that waits, expires or stamps time.
```

### Component responsibilities

| Component | Responsibility | Typical implementation here |
|-----------|----------------|-----------------------------|
| `Engine` (core logic, not one of the ten traits) | Orchestrates get and put across sources. Owns singleflight, deadlines, completeness check, stats. The only thing front ends call. | Plain struct, holds `Arc<dyn Trait>` for each part |
| `ChunkStore` + `Chunker` | Objects by ID (chunks and manifest nodes), blob put/open, link parsing, reachability pin/unpin, collect. | Adapter over SliceFS `chunk-store` (blocking), mem variant for tests |
| `ActionCache` | Local table of signed entries: key to outputs, plus last-used stats. | redb file, entries in the canonical signed form |
| `TrustPolicy` | Who may sign (signers) and who may talk to us (peer admission). | Static key list; "own machines only"; "allow all" for the spike only |
| `EvictionPolicy` | Pure function: given entry infos and a byte budget, choose entries to drop. | LRU by entry |
| `Transport` | Open sessions to peers. A session answers entry, have, and fetch requests, and serves ours. | QUIC (iroh endpoint); in-memory network for tests; TCP for the spike |
| `Discovery` | Produce a stream of known peers. Proposes only. Admission is `TrustPolicy`. | static list, mDNS; later rendezvous/relay |
| `Backend` | Always-on copy, same read/write shape as a peer. | SliceFS store on S3 via `storage-s3` |
| `Frontend` | Speak a tool's protocol, translate to `CacheApi`. | One crate per protocol |
| `Clock` | Time and sleeping. | System clock; virtual clock for tests |
| `Meter` (struct, not a trait) | Counters: bytes per direction and per source, hit tiers, timings. Injected, snapshot-able. | Atomic counters in the Engine; needed from milestone 1 |

## Recommended Project Structure

One Cargo workspace. Small crates. `slicecache-api` holds only traits and plain types.

```
slicecache/
├── crates/
│   ├── slicecache-api/            # the ten traits, CacheApi, plain types. Deps: object-core (ObjectId), bytes, thiserror
│   ├── slicecache-core/           # Engine, source chain, singleflight, deadlines, Meter. Deps: api ONLY
│   ├── slicecache-wire/           # peer protocol messages + handshake. REUSABLE (cas exchange)
│   ├── slicecache-ac/             # signed entry format, sign/verify, canonical bytes. REUSABLE
│   ├── slicecache-meta/           # redb: ActionCache impl, LRU stats, alias map
│   ├── slicecache-evict/          # LRU policy. REUSABLE
│   ├── slicecache-trust/          # key-list TrustPolicy, key files
│   ├── slicecache-store-slicefs/  # ChunkStore adapter over chunk-store, blocking boundary, SliceFS Clock adapter
│   ├── slicecache-store-mem/      # HashMap ChunkStore for pure unit tests
│   ├── slicecache-transport-tcp/  # spike transport
│   ├── slicecache-transport-quic/ # iroh endpoint transport (milestone 2)
│   ├── slicecache-transport-mem/  # in-memory network, with fault injection
│   ├── slicecache-discovery/      # static + mDNS impls
│   ├── slicecache-backend-s3/     # wraps storage-s3
│   ├── slicecache-fe-sccache/     # WebDAV (first) / redis server for sccache + zip transform
│   ├── slicecache-fe-http/        # gradle, turbo, nx, ccache routes on one HTTP stack
│   ├── slicecache-fe-local/       # UDS API for the shim and the CLI
│   ├── slicecache-fe-reapi/       # tonic gRPC (later)
│   ├── slicecache-fe-oci/         # registry API for BuildKit (last)
│   ├── slicecache-config/         # flags/env/TOML to a Config struct (no IO beyond reading)
│   └── slicecache-testkit/        # VirtualClock, fakes, conformance suites, scenario harness
└── bins/
    ├── slicecached/               # THE composition root; the only crate that depends on impl crates
    ├── slicecache/                # CLI: stats, peers, trust, gc, measure
    └── slicecache-goprog/         # shim: stdio JSON <-> UDS. No logic.
```

### Structure rationale

- **`api` has no impls.** Reusable crates (`wire`, `ac`, `evict`) depend on `api` or nothing, never on SliceFS. That is the "small crates with stable traits" rule.
- **`core` depends on `api` only.** CI check with `cargo tree -p slicecache-core` that no impl crate appears. SliceFS does the same for its library (its `cargo tree -p slicefs` shows no `clap`/`toml`) [HIGH, its `composition-root.md`].
- **Only `bins/slicecached` knows all impls.** It reads `Config`, builds the parts, builds the `Engine`, starts the front ends. Tests build the same `Engine` with fakes from `testkit`.
- **Conformance suites in `testkit`** (one per trait, run against every impl). SliceFS does this with a `conformance` feature on `storage` and `storage-engine` [HIGH]. It is how "swappable" stays true.
- **Enforce "no globals" with lints, not review.** `clippy.toml` `disallowed-methods`: `std::time::Instant::now`, `SystemTime::now`, `std::thread::sleep`, `tokio::time::sleep`, `std::env::var` outside `config`/`main`. `disallowed-types`: `OnceLock`, `LazyLock`, `lazy_static`, `once_cell::sync::Lazy`. Allow only inside the system `Clock` impl and `main`.

## What SliceFS gives, and what it forces [HIGH, read from `/slicefs` source and docs]

These are facts about the library that the design must answer.

| SliceFS fact | Consequence for slicecache |
|--------------|----------------------------|
| `ChunkStore` is a concrete, **blocking** struct. SliceFS rule D9: all its traits are sync. | Our `ChunkStore` trait is sync. The adapter lives behind a **blocking boundary**: a dedicated thread pool, called with `spawn_blocking`. Network, front ends and the engine are async. Never call the store directly from an async task. |
| Objects are named by a tagged hash: 1 tag byte + 32 bytes (`ObjectId`, 33 bytes). One hash and one chunk profile per store, fixed at creation. Default BLAKE3, FastCDC 4/8/32 KiB. | Peers must agree on the **hash tag** in the handshake (different tag means different IDs, no sharing). A **profile** mismatch is not an error but kills dedup, so warn. |
| `put_kind` requires every link to be **in the store already**. Chunks are kind 0; manifest nodes are kind 1 (SFM) and carry links. | The fetcher must store **chunks first, manifest nodes bottom-up**. Wire messages carry the `kind` byte. The core stays manifest-agnostic: the store gives `links(kind, bytes)` (SliceFS has `sfm_refs`). |
| `FileWriter` cuts a stream into chunks and builds a manifest tree. A file key is the root `ObjectId`. | `put_blob(reader)` is the put primitive. The `Chunker` trait is, with the SliceFS adapter, a descriptor (profile id for the handshake) plus the seam for the mem fake and for transforms. Do not expect two real chunkers. |
| **No delete-by-ID.** Only the engine collector deletes. It keeps what is reachable from tags, branch heads and holds, and works in condemn/doom rounds over packs. | Eviction means dropping a root and running a collector round. See "Reachability and eviction". |
| A **tag** is create-once. A deleted tag leaves a tombstone; the name is not free again until a collector has seen it for a grace time (default 24 h) and the writer leases are gone. | Do not name tags by entry key and expect evict-then-reput to work. Either put a generation in the name or use a branch (below). |
| Many writers on many hosts can share one store (leases, `Values` compare-and-swap, packs by writer). `storage-s3` is the reference S3 backend and has a stub clock for paused-time tests. | An S3 `Backend` can be a shared SliceFS store with each daemon as one writer. No per-chunk S3 objects. |
| `storage_engine::Clock` (`now`, `sleep`, `slice`, `track`) exists, with `SystemClock` and `ManualClock`. | Do not run two unrelated clocks. See "Clock". |
| `ChunkStore::in_memory()` and `on_mem` exist. | The high-fidelity test store is SliceFS's own memory mode through the same adapter. The `slicecache-store-mem` HashMap fake is only for pure engine tests. |

## The ten traits, plus what is missing

The ten traits stay. Sketches below show shape and ownership, not final signatures.

```rust
// ---- slicecache-api ----------------------------------------------------
pub use object_core::ObjectId;                       // 33 bytes: tag + hash. One ID type everywhere.

pub struct Object { pub id: ObjectId, pub kind: u8, pub bytes: bytes::Bytes }

/// Blocking. Call through the store handle (spawn_blocking), never from an async task.
pub trait ChunkStore: Send + Sync {
    fn has_many(&self, ids: &[ObjectId]) -> Result<Vec<bool>>;
    fn get(&self, id: &ObjectId) -> Result<Option<Object>>;
    /// Rehashes `obj.bytes`. Error if it does not equal `obj.id`. Links must already exist.
    fn put_verified(&self, obj: &Object) -> Result<()>;
    fn links(&self, kind: u8, bytes: &[u8]) -> Result<Vec<ObjectId>>;
    fn put_blob(&self, src: &mut dyn std::io::Read) -> Result<BlobRef>;   // chunk + manifest tree
    fn open_blob(&self, root: &ObjectId) -> Result<Box<dyn BlobReader>>;
    fn missing_under(&self, root: &ObjectId) -> Result<Vec<ObjectId>>;    // walk local manifest, list absent
    fn hold(&self, roots: &[ObjectId]) -> Result<()>;                      // reachability, see below
    fn release(&self, roots: &[ObjectId]) -> Result<()>;
    fn collect(&self) -> Result<CollectReport>;
    fn physical_bytes(&self) -> Result<u64>;
    fn profile(&self) -> ChunkProfileId;                                   // for the handshake
}

pub trait Chunker: Send + Sync { fn profile(&self) -> ChunkProfileId; fn cut(&self, data: &[u8]) -> Vec<std::ops::Range<usize>>; }

pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;              // our own monotonic type, not std
    fn unix(&self) -> UnixSecs;
    fn sleep(&self, d: Duration) -> BoxFuture<'static, ()>;
}

#[async_trait]
pub trait Transport: Send + Sync {
    async fn connect(&self, peer: &PeerAddr) -> Result<Box<dyn PeerSession>>;
    async fn accept(&self) -> Result<(PeerId, Box<dyn PeerSession>)>;       // inbound, served by the Engine
}

/// What both a peer and the backend look like to the Engine.
#[async_trait]
pub trait Source: Send + Sync {
    fn id(&self) -> SourceId;
    async fn get_entry(&self, ns: &Namespace, key: &[u8]) -> Result<Option<SignedEntry>>;
    async fn have(&self, ids: &[ObjectId]) -> Result<Vec<bool>>;
    async fn fetch(&self, ids: &[ObjectId]) -> Result<BoxStream<'static, Result<Object>>>;
}
pub trait PeerSession: Source { fn peer(&self) -> &PeerId; fn hello(&self) -> &Hello; }

#[async_trait]
pub trait Backend: Source {               // a Source that can also be written
    async fn put_objects(&self, objs: Vec<Object>) -> Result<()>;
    async fn put_entry(&self, e: &SignedEntry) -> Result<()>;
}

#[async_trait] pub trait Discovery: Send + Sync { fn peers(&self) -> BoxStream<'static, PeerEvent>; }

pub trait ActionCache: Send + Sync {      // LOCAL table, sync, redb
    fn get(&self, ns: &Namespace, key: &[u8]) -> Result<Option<SignedEntry>>;
    fn put(&self, e: &SignedEntry) -> Result<PutOutcome>;           // caller verified trust already
    fn touch(&self, ns: &Namespace, key: &[u8], at: UnixSecs);      // buffered; flushed on clock ticks
    fn infos(&self) -> Box<dyn Iterator<Item = EntryInfo> + '_>;
    fn remove(&self, ns: &Namespace, key: &[u8]) -> Result<()>;
}

pub trait TrustPolicy: Send + Sync {
    fn signer_ok(&self, signer: &SignerId, ns: &Namespace) -> bool; // may this key vouch for entries?
    fn admit_peer(&self, peer: &PeerId) -> bool;                     // may this peer fetch from us / serve us?
}

pub trait EvictionPolicy: Send + Sync {
    fn choose(&self, infos: &[EntryInfo], over_by: u64, now: UnixSecs) -> Vec<EntryKey>; // pure
}

#[async_trait]
pub trait Frontend: Send + Sync {
    async fn serve(&self, api: Arc<dyn CacheApi>, shutdown: Shutdown) -> Result<()>;
}

/// The only surface front ends see.
#[async_trait]
pub trait CacheApi: Send + Sync {
    async fn get_entry(&self, ns: &Namespace, key: &[u8], budget: Budget) -> Result<Option<Entry>>;
    async fn open_blob(&self, root: &ObjectId, budget: Budget) -> Result<BlobStream>;
    async fn put_blob(&self, src: BlobSource) -> Result<BlobRef>;
    async fn put_entry(&self, ns: &Namespace, key: &[u8], outputs: Vec<Output>, meta: Meta) -> Result<()>; // signs
}
```

Notes on the design choices:

- **`Source` is the unifying idea.** A `PeerSession` and a `Backend` both serve entries and objects. The Engine holds an ordered list of sources and does not care which is which. This is NativeLink's `fast_slow` and desync's store chain, with peers in the middle. It also makes the in-memory network trivial to test.
- **`ActionCache` is local and sync.** Remote lookup is the Engine's job (`Source::get_entry`), not the table's. Putting "ask peers" inside `ActionCache` would hide network latency inside a table trait.
- **`TrustPolicy` answers two questions**, not one: "does this signer count" and "may this peer connect". Discovery proposes peers; the policy decides. On an mDNS network any machine can show up, so discovery alone must never grant access.
- **Async only where it waits on the network.** `ChunkStore`, `ActionCache`, `TrustPolicy`, `EvictionPolicy`, `Chunker` are sync. `Transport`, `Source`, `Backend`, `Discovery`, `Frontend`, `CacheApi` are async. Use `Arc<dyn Trait>` with `async_trait` (config-driven composition needs dyn; native `async fn` in traits is not dyn-compatible).
- **Add one trait later: `BlobIndex`** (foreign digest such as REAPI/OCI SHA-256 to manifest root). It is not needed for milestone 1 (sccache keys go through `ActionCache`). It is needed for REAPI and OCI, where a client names a blob by SHA-256 and SliceFS names it by BLAKE3 root. It lives in `slicecache-meta` next to `ActionCache` (same redb file). Its content can be rebuilt by claims inside signed entries (below).

### Clock: one virtual time, two traits

`storage_engine::Clock` exists and SliceFS's lease and grace logic reads it. Our `Clock` must move in step with it in tests, or a virtual-time test would see SliceFS leases expire on real time. Rule: `slicecache-api` defines its own small `Clock` (so `wire`, `ac`, `evict` do not depend on SliceFS). `slicecache-store-slicefs` provides the adapter, and `slicecache-testkit` provides one `VirtualClock` that implements **both** our `Clock` and `storage_engine::Clock`, advanced by one `advance(d)`. In production `SystemClock` implements both. Tokio paused time is not used for engine logic, so there is one source of time.

## Data Flow

### Local data model

```
ActionCache entry (signed)                        SliceFS store
─────────────────────────                         ─────────────
ns        "sccache" | "go" | "reapi/<inst>" ...   chunk  (kind 0)   ObjectId = tag+BLAKE3(bytes)
key       tool key bytes (action digest, hash…)   manifest node (kind 1, links to chunks / nodes)
outputs[] { name, root: ObjectId, len, mode,      root = top manifest node ObjectId (one per output blob)
            alias?: foreign digest (sha256/size) }
meta      small tool data (exit code, output_id…)
created   unix secs
signer    ed25519 public key
sig       over canonical bytes of all above
```

### GET (a tool asks for key K)

```
tool ──K──► Frontend ──get_entry(ns,K,budget)──► Engine
   1. singleflight on (ns,K)
   2. LOCAL   ActionCache.get(ns,K)
        hit ─► verify sig + TrustPolicy.signer_ok ─► completeness: ChunkStore.missing_under(each root)
                 none missing ─► touch(K) ─► return           (zero network, works offline)
                 some missing ─► treat as "entry known, objects missing", go to step 4 with the entry in hand
        miss ─► step 3
   3. PEERS   fan out Source::get_entry(ns,K) to all admitted connected peers, in parallel
        first reply with a valid signature from a trusted signer wins; cancel the rest
        all say no / deadline ─► step 5
   4. FETCH   (entry in hand, from source S)   — DAG sync, post-order store:
        a. fetch each output root object from S           (entry reply may inline small manifest nodes: saves 1 RTT)
        b. parse links via ChunkStore.links(); ask ChunkStore.has_many(links); keep only the missing
        c. fetch missing in batches (e.g. 256-1024 IDs per request, streamed)
        d. each object: rehash, compare to the ID, else drop it and penalise S
        e. store chunks first, then manifest nodes bottom-up (put_verified)
        f. if S says NotFound for some IDs, try the next source that holds the entry; else miss
        g. ActionCache.put(entry); ChunkStore.hold(roots); return
   5. BACKEND (if configured and budget left): same as 3+4 with the backend as source
   6. MISS ─► tool builds, then PUTs
```

Rules that keep this safe and fast:

- **Budget.** Every get has a deadline (default: lookups in the low hundreds of ms on a LAN; chunk fetch bounded by one overall number). On expiry the Engine returns a miss. A cache must never be slower than no cache. sccache waits up to `SCCACHE_CACHE_READ_TIMEOUT_SECS` (default 60) [LOW, primary], so the daemon must enforce its own budget and the docs should tell users to lower the sccache value too.
- **Completeness before hit.** An AC hit is valid only if its objects exist locally (or were just fetched). This is NativeLink's `completeness_checking`. For REAPI it is mandatory, or Bazel fails when the CAS lost a blob the AC still names.
- **Untrusted until verified.** Entries are checked for signature and signer before any write. Objects are checked by hash before `put`. A hostile peer can waste time, not poison the cache.
- **Local before network, always.** Offline is not a mode. It is the same path with no sources.

### PUT (a tool stores result R under key K)

```
tool ──K,R──► Frontend ──► [transform: decode to raw members, see "dedup defeat"] ──► Engine
   1. ChunkStore.put_blob(stream)     FastCDC + zstd + BLAKE3 → manifest root(s); dedup against local store
        (Frontend also verifies any foreign digest the tool sent, e.g. REAPI sha256, while streaming)
   2. build entry {ns,K,outputs,meta,created}; sign with this machine's key
   3. ActionCache.put(entry); ChunkStore.hold(roots)   ← local durable. THE TOOL IS ANSWERED HERE.
   4. enqueue, never block the tool:
        - Backend.put_objects(new objects) + put_entry     (batched, retried)
        - optional best-effort "I have K" notice to peers   (prefetch hint, not required for correctness)
```

"Announce" is therefore **lazy by default**: peers learn about K when they ask. Push notices are an optimization for warm-up (a CI runner finishing a build tells the team's laptops), and can ship after the pull path works. The backend upload is the one step that must be queued reliably.

### Peer protocol (slicecache-wire), small and request/response

| Message | Purpose |
|---------|---------|
| `Hello { proto, hash_tag, chunk_profile, peer_id }` | Handshake. `hash_tag` mismatch: no object sharing, close. `chunk_profile` mismatch: warn, dedup is poor. |
| `GetEntry { ns, key }` → `Entry? + inline manifest nodes` | The lookup. One RTT. |
| `Have { ids[] }` → bitmap | Only for fan-out across several peers or for a backend. Not used on the main path. |
| `Fetch { ids[] }` → stream of `Object { id, kind, bytes }` / `NotFound` | Batched pull. Responses can be big; stream them. **Wire form:** `bytes` are the raw object bytes (the bytes the ID hashes). The response stream may be wrapped in one zstd frame per message, negotiated in `Hello`. M1 turns wire zstd on at level 3 and counts both sizes. |
| `PushEntry { entry }` (later) | Warm-up notice or push to a peer or backend. |

Limits on every message (max IDs per request, max bytes in flight per peer) so one peer cannot starve the daemon. Reuse Bitswap's lesson: 2 MiB blocks and 4 MiB messages work; ours are at most 32 KiB per chunk, so batch by count and bytes.

### Why no DHT, no bloom filters, no per-chunk search

Test of the claim against the precedents:

- **DHTs and Bitswap's broadcast exist because the holder is unknown** and the peer set is large and open. Here the peer set is small (one developer's machines, a team, a project's contributors and runners), connected, and mostly known by key.
- **The entry is the oracle.** A signed entry comes from a peer that built or fetched the blob, so it very likely holds all objects. The question "who has chunk X" mostly never arises. REAPI's `FindMissingBlobs` and desync's index-then-missing-chunks have the same shape: the receiver computes the missing set from the index and asks.
- **Size check.** The measured full cache is 296 objects, 240 MiB, about 30,000 chunks at 8 KiB. About 100 chunks per entry. Per-chunk round trips are out. One entry RTT plus one or two batched fetch RTTs is the cost. The aged-cache case (several GiB) is hundreds of thousands of chunks across many entries; still per entry the numbers above hold.
- **If "who has chunk X" ever matters** (a backend-less swarm download of one big blob from several peers), a full-mesh `Have` batch is enough up to dozens of peers. A full inventory of 400,000 chunks at 33 bytes is about 13 MB, so even "send me your whole ID set" is feasible at small scale, which is another reason no bloom filter is needed.
- **Gossip** is optional, only for membership and entry notices. Start with static list plus mDNS. Add a rendezvous or relay only when a real group needs peers across networks.

| Peer count | Approach |
|-----------|----------|
| 1 (local only) | No sources. Same code path. |
| 2 to ~20 | Full mesh of persistent connections. Fan-out `GetEntry`. |
| ~20 to ~100 | Still full mesh. Cap fan-out (ask the N most recently useful peers first, then the rest). Per-peer scoring. |
| 100+ or open membership | Out of scope. This is where a DHT or a tracker earns its place. Revisit then. |

### Transport choice

- **Use an iroh `Endpoint` as the QUIC substrate (milestone 2), with our own protocol on a custom ALPN.** It gives key-based dialing, hole punching and relay fallback, which answers the open question on NAT. The endpoint ID is an ed25519-style public key (the docs list `ed25519-dalek`; naming ed25519 is MED), so **one machine key can be both transport identity and entry signer**. Pairing a machine is then "add its ID to the trust list", like `authorized_keys` or Nix `trusted-public-keys`.
- **Do not use iroh-blobs.** It is built for large blobs with BLAKE3 verified streaming (bao trees). Our objects are at most 32 KiB, so a whole-object rehash is simpler and cheap. It also brings its own store, a second copy of the data next to SliceFS. The one useful fact: our chunk IDs hold a raw BLAKE3 digest, the same hash iroh-blobs uses, so interop is possible later if wanted.
- **Milestone 1 uses plain TCP with length-prefixed frames** behind the same `Transport` trait, on a trusted LAN, so the spike measures the cache and not a network stack. iroh released 1.0.0 on 2026-06-15 and 1.7.0 on 2026-12-10, so it still moves fast within 1.x. Keep it behind the trait and pin the version [MED].
- mDNS in iroh 1.x is an opt-in crate (`iroh-mdns-address-lookup`) [MED]. It works on one local network only.

### Reachability and eviction (the design hole to close early)

SliceFS keeps an object while a tag, a branch head, or a reader hold reaches it. Nothing deletes one object. So "evict an entry" means "stop reaching its roots, then collect". Two options:

| Option | How | Problem |
|--------|-----|---------|
| **A. One tag per live blob root** | Tag name `b/<root-hex>/<gen>`; evict = delete tag. | Tags are create-once and tombstones hold the name for ~24 h. A re-put of the same blob after eviction needs a new generation in the name. Many small tags: one small value per tag in the store's `name/` space, and the collector reads all pointers each round. |
| **B. One branch `live` with a root object that lists all live roots** (recommended) | The daemon is the single branch writer. Admit/evict changes the root list and does a group commit every N seconds or M entries. New objects are protected by the writer's live lease until the next commit. | Needs a list object format (a SliceFS node kind, or a prolly map; SliceFS already ships `prolly` and `metadata` crates for maps). Needs a quick spike on collector cost with a large live set. |

Recommendation: **B**, because eviction and re-admission are cheap and have no name reuse problem, and the daemon is the only writer anyway. This is the first thing to prove against SliceFS after milestone 1. If it blocks, fall back to A with generation names.

Size accounting: shared chunks mean dropping one entry frees only its unique chunks, and a refcount table would duplicate what the collector knows. Enforce the limit on **physical store size**: when `physical_bytes()` exceeds the limit, ask `EvictionPolicy` for a batch (LRU, oldest first), drop those roots, run `collect()`, measure again, repeat to a low-water mark (for example 90%). `EvictionPolicy` stays a pure function, easy to test with the virtual clock.

### Signed entries and trust

- **Format.** Canonical byte encoding of `{version, ns, key, outputs[], meta, created, signer}` plus an ed25519 signature. Model: the Nix `narinfo` fingerprint (sign a fixed-order string or canonical bytes, trust a key list, accept if at least one trusted signature verifies) [LOW].
- **Signed by the machine key when a tool puts.** Tools such as sccache send no signature, so the daemon signs on their behalf. Trust is "this machine's daemon vouches".
- **Relay-safe.** The signature is on the entry, so a peer or the backend can pass it on. A peer does not have to be a trusted signer to relay a trusted entry, and a trusted peer cannot forge a signer.
- **Alias claims inside the entry.** For REAPI/OCI, outputs carry `(sha256, size) → root` claims. A receiver verifies a claim by hashing the assembled blob while it reads it, so a wrong claim is caught.
- **Chunks need no trust.** The ID proves the bytes.
- **Replay.** Latest `created` wins for the same key from the same signer. Non-reproducible builds may give different values per signer; first valid trusted entry wins on a fetch. Rollback is not a security issue for a build cache, but do not hide it either: log it.
- **Key distribution.** First version: a key file per machine and `slicecache trust add <peer-id>` by hand. Pairing codes or tickets later. A team CI key is just a long-lived signer in the list.

## Front ends onto one core

Two kinds of protocol, one core:

| Front end | Wire protocol | Shape | Maps to |
|-----------|---------------|-------|---------|
| sccache | WebDAV (`SCCACHE_WEBDAV_ENDPOINT`), or redis, or an S3-style endpoint. WebDAV makes `PROPFIND`/`MKCOL` calls before writes unless `SCCACHE_WEBDAV_DISABLE_CREATE_DIR=true` [LOW, primary] | key to blob (a zip) | AC entry with 1 output, ns `sccache` |
| ccache | `remote_storage` over http/redis via a helper program (`ccache-storage-http`); only compilation results and manifests go remote [MED on the helper; wire details LOW] | key to blob | AC entry, ns `ccache`. Likely shares the HTTP crate. |
| Gradle | HTTP: GET 200/404, PUT any 2xx, 413 allowed, 307/308 on redirect [LOW, primary] | key to blob | AC entry, ns `gradle` |
| Turborepo | HTTP `/v8/artifacts/{hash}` GET/PUT (HEAD in older docs), optional `x-artifact-tag` [LOW] | key to blob | AC entry, ns `turbo` |
| Nx | Self-hosted cache OpenAPI spec (Nx 20.8+) [LOW] | key to blob | AC entry, ns `nx` |
| Go | GOCACHEPROG: child process, JSON lines on stdin/stdout, `get`/`put`/`close`, handshake with `KnownCommands`, bodies as **disk paths**, put body arrives base64 on the next line [LOW, primary] | two level: ActionID to (OutputID, file) | AC entry `{output_id, root}`; shim talks UDS to the daemon |
| Bazel, Buck2, Pants | REAPI: `ActionCache`, `ContentAddressableStorage`, ByteStream, Capabilities [LOW, primary] | two level | AC entry keyed by action digest with many outputs; blobs through `BlobIndex` |
| BuildKit | Registry cache (OCI image of cache layers), also local, gha, s3 [LOW, primary]. Layers may be gzip or zstd; `mode=max` caches all layers | two level, blobs bound to compressed digests | Last. See below. |

How the mapping works:

- **Key-to-blob tools** get one AC entry per key with one output. The `Frontend` does not need a second level, so the core stays two-level without forcing a fake one. Every tool PUT becomes a signed AC write (step 3 of PUT).
- **GOCACHEPROG** is the cleanest fit. `get`/`put` is already action to output. Objects are raw (compiled outputs), which should dedup well. The cost is **materialization**: on `get` the daemon must write the blob to a file and return its path, valid until `close`. Put the files in a materialization directory (reflink where the file system supports it), and count the copy in the `Meter`.
- **REAPI** gets `ActionResult` stored as entry `meta` plus outputs, with `completeness_checking` before any hit. REAPI v2.13 defines `GetChunkMapping`/`RegisterChunkMapping` with `FAST_CDC_2020` [LOW, primary], which matches our chunking, but chunk digests are in the client's digest function (SHA-256 by default), not BLAKE3. Whether a client can use BLAKE3 end to end is unverified [LOW]. Plan on `BlobIndex` and treat the v2.13 chunk RPCs as an optimization to check later.
- **BuildKit** needs the OCI registry API, with layer blobs named by the digest of their compressed bytes. That digest binds the exact bytes, so we cannot decode and re-encode. It has the weakest dedup and the most protocol work. Put it last, and compare against its `local` and `s3` backends before building a registry [MED].

### Compressed entries: how much dedup do we already get (milestone-1 critical)

- **sccache entry = a zip archive; each member is zstd-compressed** (zip method declared `Stored`, payload is `zstd::stream::copy_encode` at `SCCACHE_CACHE_ZSTD_LEVEL`, default 3). On read, sccache rejects any member whose zip method is not `Stored`, then zstd-decodes it [MED, primary source read in 0.15.0, confirmed by a search]. The disk cache writes the same `CacheWrite::finish()` bytes to its files [LOW, primary, `disk.rs` 0.15.0].
- **So the project's own number is a measurement of compressed entries.** 8.4 GiB to 3.2 GiB means chunking already finds shared bytes in zip-of-zstd entries [HIGH, PROJECT.md]. A likely reason: a zstd stream restarts per member, and members of related builds (and the zip headers, stdout/stderr members and names) repeat. This research did not find out why, so do not assume the saving carries to every workload.
- **Do not claim the transform helps until measured.** The transform is: on PUT, unzip and zstd-decode the members and store the raw members (name and mode in the entry); on GET, rebuild a zip with `Stored` members holding a **cheap** valid zstd frame (low level or raw blocks). sccache checks only that members decode, and the hop is on localhost, so size there does not matter. Equality is semantic, not byte exact. It could raise dedup a lot (raw `.o` and rlib bytes of nearby builds share long runs) or little. It costs CPU and a re-encode on every GET.
- **The transform must pass other things through untouched.** sccache also writes a `.sccache_check` probe file to test read/write mode, and the preprocessor cache writes entries in its own serialized format, not a zip [LOW, primary]. Detect "is this a zip with `Stored` zstd members" and pass everything else through as an opaque blob.
- **Versions.** Config facts above come from sccache `main` docs. The entry format was read in 0.15.0. A 0.17.0 exists. Re-read both for the version the spike pins.
- **Spike measurement:** run the aged-cache test twice, `--transform=none` and `--transform=unzip`, and report plain size, store size and CPU per put and per get for both. That result decides whether the transform is part of the product. Keep it an internal step of `slicecache-fe-sccache`, not a new trait, until a second front end needs it.
- **Other tools:** Go stores raw outputs (good). REAPI blobs are raw bytes (good; wire compression is separate). Gradle, Turborepo and Nx send archives (tar, often compressed) [LOW on exact formats], so each needs the same check before promising dedup. ccache compresses results with zstd locally; remote entry format unverified [LOW]. BuildKit layers: exact bytes are bound by digest, no transform.

## One daemon per machine, library-first

| Reason | Detail |
|--------|--------|
| A listener must exist | Peers fetch from this machine when no build runs. Only a long-lived process can serve. |
| One writer on the local store | SliceFS supports many writers, but each writer costs a lease, a journal and its own packs, and the local branch has one writer. One daemon as the single local writer is simpler and cheaper. Several tool processes should not each open the store. |
| Tools are separate processes | sccache has its own per-user server, Gradle and Turbo are separate runtimes, Go starts a child per build. All need one rendezvous point. |
| HTTP/gRPC front ends are servers anyway | Gradle, Turbo, Nx, ccache, REAPI, sccache-WebDAV all point at a localhost URL. |
| Go forces a shim | GOCACHEPROG is a child process on stdio. `slicecache-goprog` is a few hundred lines: JSON in, UDS call, JSON out, no logic. |
| Shared state | Singleflight, deadlines, connection reuse and `Meter` need one owner. |

How to keep the library benefit: the core is a library (`slicecache-core` plus the impl crates), the daemon is only a composition root, and tests, the spike benchmark tool and any future embedding build the same `Engine`. Do **not** let the shim open the store itself as a fallback. That creates a second writer.

Daemon lifecycle: start on demand like the sccache server does, or run under launchd/systemd. The shim and the CLI auto-start it if the socket is missing. Offline works, because the daemon with zero sources is the local cache.

## Architectural Patterns

### Pattern 1: Ordered source chain (read-through)

**What:** `Engine` holds `local → peers → backend`. A hit in a later source fills the earlier one.
**When to use:** Always. It is the whole get path.
**Trade-offs:** Simple and testable. Fan-out across peers needs a cancel-on-first-valid rule and a per-peer score to avoid hammering a slow peer.

```rust
for tier in [Tier::Local, Tier::Peers, Tier::Backend] {
    if let Some(entry) = engine.lookup(tier, ns, key, &budget).await? {
        engine.complete(&entry, tier, &budget).await?;   // DAG fetch, store post-order
        return Ok(Some(entry));
    }
    if budget.expired() { break }
}
Ok(None)
```

### Pattern 2: DAG sync, store post-order

**What:** Fetch the root, parse links with the store, ask only for what `has_many` says is missing, store leaves first.
**When to use:** Every object fetch. It is the SliceFS `put_kind` rule made into an algorithm, and the same shape as REAPI's "upload chunks, then register the mapping".
**Trade-offs:** Memory is bounded by manifest depth (a 4096-entry node is under 200 KB; depth is 2 or 3 for GB-size blobs). Needs batching to avoid one RTT per level.

### Pattern 3: Verify then trust, at every boundary

**What:** Entry: signature and signer before write. Object: rehash before `put`. Foreign digest: hash while streaming.
**When to use:** Always. It is why chunks from any peer are safe, as the core value says.

### Pattern 4: Blocking boundary around the store

**What:** One `StoreHandle` owns the SliceFS store and a bounded blocking pool. Async code calls `handle.run(|s| s.get(id)).await`.
**When to use:** Every `ChunkStore` call. SliceFS is sync by rule (D9).
**Trade-offs:** One more hop. Without it, a slow disk read stalls the async runtime and every peer connection with it. Bound the pool, so a burst of fetches cannot exhaust threads.

### Pattern 5: Singleflight and budgets

**What:** Concurrent gets for the same `(ns,key)` share one fetch. Every get carries a `Budget` (deadline plus bytes). Expiry returns a miss.
**When to use:** Always. Builds ask for the same keys at the same time (parallel jobs), and a slow peer must not slow the build.

### Pattern 6: Decorators for cross-cutting concerns

**What:** `MeteredSource`, `DeadlineSource`, `ScoredSource` wrap a `Source`. This is NativeLink's decorator style.
**When to use:** Keep timing, scoring and metrics out of the real impls so fakes get them too.

## Anti-Patterns

### Anti-Pattern 1: Front ends talking to the store directly

**What people do:** A new front end calls `ChunkStore` and `ActionCache` to "go faster".
**Why it's wrong:** It bypasses signing, completeness check, accounting and peers. Each front end then needs its own bugs fixed.
**Do this instead:** Front ends see only `CacheApi`. Enforce by crate dependency: `fe-*` depends on `api`, not on `store-*`.

### Anti-Pattern 2: Per-chunk network work

**What people do:** `Have`/`Get` one chunk at a time, or a DHT lookup per chunk.
**Why it's wrong:** About 100 chunks per entry and thousands per build. Latency adds up faster than any dedup gain.
**Do this instead:** Entry-first, then batched fetch of the missing set.

### Anti-Pattern 3: Blocking the tool on peers or the backend

**What people do:** Wait for upload or announce before answering PUT; wait indefinitely on a dead peer for GET.
**Why it's wrong:** A cache that slows builds gets turned off.
**Do this instead:** Answer PUT after local durable. Queue the rest. Budget every GET.

### Anti-Pattern 4: Assuming tool bytes dedup (or do not) without measuring

**What people do:** Chunk a zip/tar.gz/zstd blob as it arrives.
**Why it's wrong:** Compression can destroy shared bytes, so dedup can shrink. How much depends on the format (sccache's zip-of-zstd still saved about 62% in the project's measurement).
**Do this instead:** Measure each front end's real bytes first. Add a transform only where the tool accepts re-encoded bytes (sccache) and the measured gain pays for the CPU. Rank other front ends by whether their bytes are raw.

### Anti-Pattern 5: Per-object backend (S3) writes

**What people do:** One S3 PUT per 8 KiB chunk.
**Why it's wrong:** Tens of thousands of requests per build. Cost and latency kill it.
**Do this instead:** Backend is a shared SliceFS store on S3 (packs, many writers, its own collector). The Engine hands it batches.

### Anti-Pattern 6: Name tags by entry key

**What people do:** Tag `sccache/<key>` per entry, delete to evict.
**Why it's wrong:** Create-once tags and 24 h tombstones block re-adding the same name.
**Do this instead:** Branch plus root list (recommended), or tags with a generation.

### Anti-Pattern 7: Discovery equals authorization

**What people do:** Trust any machine mDNS finds.
**Why it's wrong:** On a shared network a stranger could fetch our objects or feed us entries.
**Do this instead:** `TrustPolicy::admit_peer` on every connection. Entries are signed independently.

### Anti-Pattern 8: Hidden globals for convenience

**What people do:** A `static` metrics registry, a global clock, `Instant::now()` in a helper.
**Why it's wrong:** The mandated virtual-time and fake-network tests stop working in ways that are hard to see.
**Do this instead:** The clippy lints above, and pass `Clock` and `Meter` explicitly.

## Scaling Considerations

| Scale | Architecture Adjustments |
|-------|--------------------------|
| 1 machine | Engine with no sources. Local dedup only. |
| 2 to 20 machines | Full mesh, fan-out `GetEntry`, no backend needed. Add a backend only for an always-on machine (a CI runner or a small server) so data survives laptops going to sleep. |
| 20 to 100 machines | Limit fan-out, score peers, rate limit per peer. Backend becomes the main fallback. |
| 100+ or open membership | Out of scope. Needs tracker or DHT, and stronger abuse controls. |

Scaling priorities:

1. **First bottleneck: local disk and the collector, not the network.** Physical size and collector rounds (SliceFS rewrites packs) when eviction runs often. Fix: group commits, batched eviction with a low-water mark.
2. **Second bottleneck: CPU in the daemon.** FastCDC, BLAKE3, zstd and SHA-256 (for REAPI digests) per put. Fix: bounded blocking pool, stream instead of buffer. Measured baseline: a full-cache compile still spends 153 s CPU, so cache CPU is small by comparison, but sccache-style parallel jobs (dozens of PUTs at once) need back-pressure.

## Integration Points

### External Services

| Service | Integration Pattern | Notes |
|---------|---------------------|-------|
| S3-compatible store | `slicecache-backend-s3` opens a SliceFS store at `s3://bucket/prefix` via `storage-s3` and acts as a writer | Reference backend sets its own collector and leases. Needs the S3 conditional-write behaviour the SliceFS docs describe. |
| sccache | WebDAV (first), or redis/S3 endpoint | Verify in the spike which is smallest. WebDAV shares the HTTP stack with Gradle/Turbo/Nx. Set `SCCACHE_WEBDAV_DISABLE_CREATE_DIR=true`, lower `SCCACHE_CACHE_READ_TIMEOUT_SECS`, and turn sccache's own disk level off (a multilevel chain with disk would store every entry twice). |
| Go | `GOCACHEPROG=slicecache-goprog` | Needs files on disk for `get`. |
| Bazel/Buck2/Pants | gRPC (tonic) with REAPI protos | Check v2.13 chunk capability and digest function support per client. |
| BuildKit | OCI registry API | Compare to `type=local`/`type=s3` first. |
| iroh | QUIC endpoint, custom ALPN | Pin versions. Keep behind `Transport`. |

### Internal Boundaries

| Boundary | Communication | Notes |
|----------|---------------|-------|
| Frontend ↔ Engine | `CacheApi` (async, in process) | The only door. Budgets travel in the call. |
| Engine ↔ ChunkStore | `StoreHandle` (blocking pool) | The only place that touches SliceFS. |
| Engine ↔ ActionCache | direct sync calls on the blocking pool | redb transactions, batched `touch`. |
| Engine ↔ peers/backend | `Source` trait | Peers and backend are interchangeable here. |
| Shim ↔ daemon | UDS, length-prefixed messages (`slicecache-fe-local`) | Same API the CLI uses. |
| Daemon ↔ daemon | `slicecache-wire` over `Transport` | Same binary on both sides. |

## Build Order

Order is set by dependencies and by the milestone 1 goal: get two numbers (bytes moved and warm build time on machine 2; plain size vs SliceFS size after ~20 commits) with the least code.

**Step 0. Offline aged-cache measurement first (days, no daemon, no network).**
A bench binary that feeds ~20 commits of sccache entries (or a recorded series) through the SliceFS adapter's `put_blob`, with and without the unzip transform, and prints plain vs store size and CPU. It can change the design (is the transform needed, which chunk profile), so it comes before any server code. It already needs the `store-slicefs` adapter.

**Step 0b. Skeleton: the composition root and only the traits M1 uses.**
`slicecache-api`, `core`, `testkit` (`VirtualClock` implementing both clocks, in-memory network), `slicecached` building an Engine from `Config`. Define all ten traits in `api`, but give the ones M1 does not exercise (`TrustPolicy`, `EvictionPolicy`, `Discovery`, `Backend`) a trivial "none" or "allow all" impl, and write conformance suites only when a second impl exists. Keep the clippy lints for globals and time from the first commit: they are cheap now and hard to add later. A full set of fakes for a spike that exists to decide the design is too heavy.

**Step 1. Milestone 1 spike (LAN, two machines).** Needs only:
1. `store-slicefs` adapter with the blocking boundary (and the mem mode for tests). Confirm `put_blob`, `open_blob`, `links`, `has_many`.
2. Local `ActionCache` (redb), **unsigned** entries, `AllowAll` trust, clearly marked as spike only.
3. `fe-sccache`: a WebDAV server on localhost (first pick; redis is the alternative). Run sccache with only this backend. Include the `--transform=none|unzip` switch.
4. `wire` + `transport-tcp` + static peer list. Messages: `Hello`, `GetEntry`, `Fetch`. The post-order DAG fetch.
5. `Meter` and a `slicecache measure` command. Counters keep **wire bytes** (after any wire zstd) and **raw bytes** (the object bytes) **separately**, per direction and per source, plus chunk hit tiers (local, peer, miss), time per get, and plain size vs store size. Without both, "data moved" is not a number: with the transform on, raw chunks can move several times more bytes than sccache's own zstd entries would. Baselines to print next to every run: the 240 MiB of entries (what an S3-style backend would move for the same builds), 38 s warm with a full local cache, 125 s cold.
6. A bench tool that feeds an existing sccache folder or a series of builds through `put_blob` offline for the aged-cache test (no network needed).

Not in M1: signing, eviction, mDNS, backend, other front ends, iroh.

**M1 durability (objects must survive a daemon restart).** Reachability design is deferred to Step 2, but M1 must not lose objects. The SliceFS calls: `ChunkStore::put` is durable only after `sync()` ("after Ok each earlier put is in a durable pack"), and `publish_tag`/`commit_plain` additionally cover the objects this front put, so a collector keeps them [HIGH, `engine.rs` doc comments]. Minimal M1 sequence: `put_blob` → `sync()` → write the entry to redb → answer the tool; `close()` on shutdown; **run no collector** (SliceFS's `NoCollector` runs no round, so nothing is deleted). A startup test must prove it: put, sync, drop the store, reopen, `get` and `open_blob` return the bytes. If reopen cannot find un-committed objects, add a periodic `commit_plain` of a root list (a first step toward option B).

**Step 2. Settle reachability (right after M1 numbers).** Spike option B (branch plus root list) against the SliceFS collector: cost with a large live set, crash behaviour, group commit. Decides the `hold/release/collect` implementation and unblocks eviction.

**Step 3. Peer hardening.** `transport-quic` (iroh), `discovery` (static + mDNS), handshake checks, deadlines, singleflight, per-peer limits, scoring.

**Step 4. Trust.** `slicecache-ac` signed entries, `slicecache-trust`, machine key, `trust add`. Must land before any exposure beyond a trusted LAN.

**Step 5. Eviction.** `slicecache-evict` LRU plus the physical-size loop and collector. Needed before real daily use, because the disk fills.

**Step 6. Backend (research-flagged).** `backend-s3` as a shared SliceFS store, upload queue with retry, read as last source. Open: how a signed entry is found **by key** in a shared SliceFS store (the store has objects, tags and branches, not a key index), and what keeps the entry's roots alive for that store's collector. Candidates: entries as create-once tags named by a hash of `(ns,key,signer)` plus generation, or an entry-index object under a branch. Settle this before building the upload queue.

**Step 7. More front ends, by value and cost:** `fe-local` + `slicecache-goprog` (raw bytes, good dedup) → `fe-http` (Gradle, Turbo, Nx, ccache) → `fe-reapi` plus `BlobIndex` (check v2.13 chunk RPCs and BLAKE3 digests) → `fe-oci` last.

**Step 8. Per-language paths with no native hook** (C#/F# MSBuild, Scala): decided per language after REAPI exists, since "REAPI-based build rules" depends on it.

### Build-order implications for the roadmap

- Steps 0, 0b and 1 are milestone 1. The offline measurement (Step 0) goes first and can change the design; the skeleton (0b) is a small phase of its own, not folded into "spike code", and defines all ten traits but implements only what M1 uses.
- Step 6 (backend) is **research-flagged**: entry lookup by key in a shared SliceFS store is not solved.
- Step 2 is a **research-flagged** phase: it can change the local metadata design.
- Steps 3 and 4 can run in parallel after Step 1 if two people work, but **trust gates any non-LAN use**.
- Front-end order matters for dedup value, not only demand. Go and REAPI hold raw bytes, so they are the best early proof beyond sccache.

## Open questions this research could not close

| Question | Why it matters | When to resolve |
|----------|----------------|-----------------|
| What does the sccache `Transform` (unzip, re-zip with cheap zstd) add over chunking the zip as is, and does it pass sccache's checks in the pinned version? | Whether the transform is worth its CPU and complexity. The plain zip already saved about 62% in the project's old-cache measurement. | M1 spike, first week |
| WebDAV vs redis vs S3 as the sccache front end: which does sccache (OpenDAL) exercise least? Does the preprocessor cache also go remote? | Smallest correct server for the spike. | M1, day one |
| Reachability option A vs B against the SliceFS collector. | Eviction and local metadata. | Step 2 |
| Can Bazel/Buck2/Pants use BLAKE3 digests with v2.13 chunk RPCs? | Whether REAPI needs `BlobIndex` or maps directly. | Before REAPI phase |
| ccache and Gradle/Turbo/Nx entry formats: raw or compressed? Exact ccache HTTP helper wire. | Dedup promise per front end. | Before `fe-http` |
| iroh 1.x API stability and relay story for peers on other networks; do we run a relay? | Cross-network groups. | Step 3 |
| Do two daemons ever need to share one local store dir (SliceFS supports many writers)? | Multi-user machines, CI runners with several agents. | Later; start with one |
| Peer pairing UX (tickets, QR, CI key distribution). | Team adoption. | Step 4 |
| How is a signed entry found by key in a shared SliceFS store on S3, and what keeps its roots alive for that store's collector? | Backend design. | Before Step 6 |
| Does a reopened SliceFS store find objects that were `sync`ed but never committed (M1 restart case)? | M1 durability with no collector. | M1, first week |

## Sources

- SliceFS source and design docs, read locally: `crates/chunk-store/src/{lib,engine,file}.rs`, `docs/design/{chunk-store,storage-many-writers,storage-backends,composition-root,clocks,refs}.md` [HIGH]
- Project design: GitHub issue #1 of `slicecache`, `.planning/PROJECT.md` [HIGH]
- REAPI proto (`remote_execution.proto`, v2.13 features: chunk mapping RPCs, `ChunkingFunction`): https://github.com/bazelbuild/remote-apis [LOW, primary]
- GOCACHEPROG protocol: https://pkg.go.dev/cmd/go/internal/cacheprog [LOW, primary]
- sccache configuration (backends, multilevel, WebDAV, timeouts, zstd level): https://github.com/mozilla/sccache/blob/main/docs/Configuration.md and `docs/Webdav.md` [LOW, primary]
- sccache entry format (zip with `Stored` members holding zstd payloads): https://docs.rs/crate/sccache/0.15.0/source/src/cache/cache_io.rs [MED]
- NativeLink store types: https://github.com/TraceMachina/nativelink (`nativelink-config/src/stores.rs`) [MED]; dedup store description via search results [MED]
- Bitswap spec: https://specs.ipfs.tech/bitswap-protocol/ [LOW, primary]
- iroh: https://docs.rs/crate/iroh/latest (1.7.0), https://docs.iroh.computer/protocols/blobs, https://docs.iroh.computer/connecting/local-address-lookup [MED]
- desync: https://github.com/folbricht/desync [LOW, primary]
- Nix narinfo signing (secondary sources): https://docs.tvix.dev/rust/nix_compat/narinfo/index.html, https://wiki.nixos.org/wiki/Signing_store_paths [LOW]
- ccache remote storage: https://github.com/ccache/ccache/blob/master/doc/manual.adoc [MED on options; wire details not found]
- Gradle HTTP build cache: https://docs.gradle.org/current/javadoc/org/gradle/caching/http/HttpBuildCache.html [LOW, primary]
- Turborepo remote cache spec: https://turborepo.dev/api/remote-cache-spec [LOW]; Nx self-hosted cache: https://nx.dev/docs/guides/tasks--caching/self-hosted-caching [MED]
- BuildKit cache backends: https://docs.docker.com/build/cache/backends/ [LOW, primary]
- bazel-remote, BuildBuddy cache internals: from prior knowledge, not re-verified in this research [LOW]

---
*Architecture research for: P2P content-deduplicated multi-language build cache*
*Researched: 2026-12-17*
