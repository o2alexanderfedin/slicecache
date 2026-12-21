# Pitfalls Research

**Domain:** P2P, content-deduplicated, multi-language build cache (chunk exchange under sccache, Gradle, Turborepo, BuildKit, REAPI front ends)
**Researched:** 2026-12-17
**Confidence:** MEDIUM overall. The sccache facts are HIGH (source read directly at tag v0.21.0). The network and Wi-Fi items are LOW (forum reports, no authoritative source).

## How to read this file

- No roadmap exists yet. Phases are named by PROJECT.md topic: **M1 spike**, **sccache front end**, **peer transport and discovery**, **trust and signing**, **eviction**, **BuildKit**, **Gradle/Turborepo**, **REAPI**, **off-LAN peers**.
- Each critical pitfall says **Spike: HANDLE** (the M1 spike must get it right or its numbers are wrong) or **Spike: RECORD** (write it down, do not build it). Building NAT traversal or signing inside the spike is itself a pitfall: it grows a measurement spike into a product.
- Confidence tags: the research seam gave WebSearch = LOW (MEDIUM when cross-checked) and WebFetch = LOW. Facts marked "source read directly" come from `curl` of tagged source files. The seam has no provider for that, so the tag is mine. Forum items stay LOW.

## Facts measured or read that drive this file

| Fact | Where from | Confidence |
|------|-----------|------------|
| A FUSE mount was about 11% slower than direct disk | PROJECT.md (measured, SliceFS issue #705 / PR #707) | HIGH (own measurement) |
| One fresh cache of one build shows no dedup gain: 239 MiB to 238 MiB | PROJECT.md (measured) | HIGH (own measurement) |
| Cold compile 125 s, full-cache compile 38 s, 296 objects, about 240 MiB | PROJECT.md (measured, one macOS machine) | HIGH (own measurement) |
| Old sccache folder 8.4 GiB plain to 3.2 GiB in a SliceFS store; `target/debug` 11.6 GiB to 3.7 GiB | PROJECT.md (measured) | HIGH (own measurement) |
| sccache entry = ZIP archive whose entries are declared `Stored` but hold zstd data; level from `SCCACHE_CACHE_ZSTD_LEVEL`, default 3; the reader rejects any entry that is not `Stored` | `src/cache/cache_io.rs` at v0.21.0, source read directly | HIGH |
| sccache gives up on a cache lookup after `SCCACHE_CACHE_READ_TIMEOUT_SECS`, default 60 s, then compiles locally and counts a "cache timeout" | `src/compiler/compiler.rs` at v0.21.0, source read directly | HIGH |
| sccache v0.21.0 has `get_raw` / `put_raw` on its `Storage` trait and `StorageGetRaw` / `StoragePutRaw` server requests | `src/cache/storage.rs`, `src/server.rs` at v0.21.0, source read directly | HIGH (use not yet tested) |
| Gradle wraps its tar in gzip | `GZipBuildCacheEntryPacker.java`, master, source read directly | HIGH |
| Turborepo archives are tar compressed with zstd (level 3, multithreaded); the HMAC covers hash, team id, body length and the artifact body | `turborepo-cache` crate, main, source read directly | MEDIUM (main branch, not a tag) |
| BuildKit has an internal `Uncompressed` compression type; the Docker docs page lists only gzip, estargz, zstd | `util/compression/compression.go`, master; docs page | MEDIUM. Not tested for the cache exporter. Verify before relying on it. |
| REAPI digests of compressed blobs are over the uncompressed data; servers must verify | `remote_execution.proto`, main | HIGH |

## Critical Pitfalls

### Pitfall 1: Chunking bytes that are already compressed (dedup silently becomes zero)

**What goes wrong:**
The chunk store sees opaque, compressed blobs. A one-byte change early in the input changes everything after it in a gzip or zstd stream, so content-defined chunking finds nothing to share. The store is no smaller than the plain cache, and nothing fails loudly. Every tool in scope compresses:

| Tool | What is on the wire or disk | Addressed by | Consequence for slicecache |
|------|-----------------------------|--------------|----------------------------|
| sccache | ZIP (Stored) holding zstd, level 3 default | Input key (hash of compiler inputs), not by the blob | Safe to decode on put and re-encode on get. The reader only needs a valid zstd stream. |
| Gradle | tar inside gzip, over HTTP PUT/GET | Input key | Same as sccache: decode to tar, chunk the tar, re-gzip on get. |
| Turborepo | tar.zst, and optionally an HMAC tag | Task hash, but the HMAC covers the artifact body | If signature mode is on, the client checks the tag over the bytes it receives. Re-encoded bytes fail the check. Store exact bytes (poor dedup) or keep signature mode off and rely on slicecache's own signing. |
| BuildKit / OCI | Layer blobs in gzip or zstd | Digest of the compressed blob | Recompression must be byte-exact, or the layer must be exported uncompressed. Different gzip implementations give different bytes. |
| REAPI | CAS blobs, optionally zstd on the wire | Digest of the uncompressed data | Best case. Store raw, compress on the wire only. |

**Why it happens:**
Every build tool compresses to save bandwidth to a central server. A P2P chunk store wants the opposite: raw bytes, then compress each chunk. sccache has no raw mode. The docs list only a zstd level (1 to 22). Setting the level does not turn compression off.

**How to avoid:**
- For sccache: decode in slicecache. Unzip, zstd-decode each object, chunk the raw bytes, store chunks (zstd per chunk, as SliceFS does). On get, rebuild the ZIP and re-encode. Budget CPU for this on the hit path. It is part of the "warm build time" the spike measures.
- Sign and address entries over the **decoded** form (list of chunk IDs of raw bytes), never over the wire bytes. See Pitfall 5.
- For BuildKit, decide one of: (a) export layers uncompressed (the source has the type, the docs page does not list it, so test it), (b) store compressed layer blobs as opaque and accept poor dedup, (c) deterministic recompression. Pick (a) if it works.
- Do not claim zstd `--rsyncable` as the fix. A restic user reported it was slow and less efficient than native chunking (anecdotal, LOW). Native chunking of raw bytes is the path.
- Check whether two entries with identical outputs are byte-identical as stored. The ZIP writer sets no explicit modification time in `cache_io.rs`; what the zip crate writes by default was **not verified**. Test by compiling the same file twice and comparing entries.

**Warning signs:**
- Store size is within a few percent of plain size on an aged cache.
- Chunk hit rate between consecutive commits is near zero.
- The chunk size histogram looks like random data (zstd output does not compress again).

**Phase to address:** M1 spike (sccache decode path, **HANDLE**). BuildKit and Gradle/Turborepo phases (**RECORD** now, decide per tool later). REAPI needs no decode.

---

### Pitfall 2: Per-chunk round trips and a slow peer on the build's critical path

**What goes wrong:**
The second machine asks for a missing entry chunk by chunk, one round trip each. Small chunks make this worse. Estimate: 240 MiB at 8 KiB average is at least 30,000 chunks (the 240 MiB is stored size, so raw bytes and chunk count are higher). The cache has only 296 objects. The gap between cold (125 s) and full-cache (38 s) is 87 s. At 1 ms per sequential round trip, 30,000 chunks cost about 30 s. At 5 ms (Wi-Fi) they cost about 150 s, which is worse than compiling. The old 8.4 GiB folder would be over 1 million chunks. These are arithmetic estimates, not measurements.

The second trap is the compiler side. sccache waits up to 60 s (default) for a lookup before it compiles locally. A sleeping or unreachable peer can therefore stall one compile unit for up to a minute while parallel jobs also wait. sccache counts these as "cache timeouts" in `sccache --show-stats`.

**Why it happens:**
Bitswap-style designs fetch each block on its own. Build tools expect an object store answer in a few milliseconds. The default timeout assumes a fast cloud backend, not a P2P lookup that may wait on a dead host.

**How to avoid:**
- Fetch by **entry manifest**: one request returns the chunk list, then ask for missing chunks in large batches over one stream, from one or two peers. Never one request per chunk.
- Ask the local store first (sub-millisecond), then peers in parallel with a short connect timeout (100 to 200 ms on LAN) and a per-lookup deadline well under sccache's timeout.
- Keep a peer health state with a circuit breaker. A peer that missed its deadline is skipped for a while.
- Set `SCCACHE_CACHE_READ_TIMEOUT_SECS` low (a few seconds) in the front-end config, with slicecache's own deadline below it. Large entries need transfer time, so do not set it near zero.
- Measure two modes in the spike: **lazy** (fetch on lookup) and **eager** (pull the whole manifest set before the build). Eager is the lower bound and shows what the network costs alone.
- sccache has `get_raw`/`put_raw` in v0.21.0. Evaluate them against a remote-backend shim (WebDAV, S3-style or HTTP through OpenDAL) for the integration seam. Do not assume they fit until tried.

**Warning signs:**
- `Cache timeouts` or `Cache read errors` above zero in `sccache --show-stats`.
- Warm build on the second machine is slower than a cold build.
- Wall time scales with chunk count, not bytes moved.
- One slow compile unit that blocks for exactly the timeout value.

**Phase to address:** M1 spike (**HANDLE**: batch fetch, deadlines, lazy vs eager). Peer transport and discovery for the circuit breaker.

---

### Pitfall 3: The spike measures nothing because the second machine gets zero hits

**What goes wrong:**
Two machines share chunks, but sccache keys differ, so every lookup misses. Or the second machine hits its own local disk tier and never uses the peer. The result looks like "no benefit" when the test never ran.

**Why it happens:**
- **Absolute paths and environment in keys.** sccache keys depend on source paths unless `SCCACHE_BASEDIRS` (config `basedirs`) strips a base. A Mozilla bug report (Bugzilla 2059623, LOW) says the variable is read only when the sccache server starts, so a server already running ignores it until restarted. A Rust forum thread (LOW) reports a worktree setup reaching 100% hit rate with `basedirs`.
- **Toolchain differences.** Different rustc or compiler versions, targets, flags, or OS give different keys. Debug info embeds the working directory.
- **Uncacheable floor.** sccache cannot cache crates that invoke the linker: `bin`, `dylib`, `cdylib`, `proc-macro`. Incremental crates are not cached by default (`SCCACHE_ALLOW_INCREMENTAL` changes that). So a "full cache" build still compiles and links these. The 38 s warm time already includes that floor. Do not read it as a fetch cost.
- **Local disk tier.** If sccache keeps its own disk cache in front, a second run on the same machine hits it and hides the peer path. It also keeps a full second copy, which cancels dedup (see Pitfall 9).

**How to avoid:**
- Use identical checkout paths and toolchain on both machines first. Add a `basedirs` test (different paths) as a separate, later run.
- Restart the sccache server after any env change. Record `sccache --show-stats` before and after each run.
- Verify the hit count equals the expected count (all cacheable units) before reading any timing.
- Clear sccache's local tier on the second machine before the run, or configure so a peer lookup is the only source.
- Report the uncacheable floor separately: compile the same commit with a fully warm **local** cache and call that the best possible time.

**Warning signs:**
- Hit rate below about 90% of cacheable units on the second machine.
- Hits on the second machine do not appear in the peer's served-chunk log.
- `Compile requests not cacheable` is large.

**Phase to address:** M1 spike (**HANDLE**). Per-language front-end phases repeat this "relocatability" test for each tool.

---

### Pitfall 4: Misreading the dedup numbers (fresh cache, baselines, overhead)

**What goes wrong:**
The team measures one fresh cache and sees no gain, or measures with an unfair baseline and sees a large gain, then decides the design on that. Measured facts: **one fresh cache of one build gives no gain (239 MiB to 238 MiB)**. The gain comes from many builds, versions and machines (8.4 GiB to 3.2 GiB; `target/debug` 11.6 GiB to 3.7 GiB).

**Why it happens:**
- A fresh single-build cache has almost no repeated content. Index and metadata overhead eats the small saving (about 0.4% here).
- sccache entries are already zstd-compressed, so the "plain" size is a compressed size. A chunk store holding raw bytes plus per-chunk zstd is a different thing. The 8.4 GiB figure came from a folder of already compressed entries. Do not rely on any guess about why it shrank. Measure it again with the treatments below.
- Dedup on Rust artifacts may be lower for consecutive commits than the older numbers suggest. This is a **hypothesis, not a finding**: a source change can alter symbol hashes and metadata across a whole object file, scattering small diffs every few hundred bytes, which defeats 8 KiB chunks. Only a measurement can say.

**How to avoid:**
- Report these separately, on both stored (compressed) bytes and decoded bytes:
  1. whole-entry duplicates (same key, same bytes),
  2. sub-entry chunk dedup,
  3. compression gain (zstd per chunk vs zstd per entry).
- Count everything on disk in the store: index, journal, packfiles. Report allocated size (`du`) and apparent size. Many tiny chunk files lose space to filesystem blocks.
- Break the result down by file type (`.rlib`, `.rmeta`, `.o`, `.d`). Run a chunk-size sweep (for example 2/4/16 KiB average) next to the FastCDC 4/8/32 default.
- Say up front that a fresh-cache run is only an overhead check. The aged cache (about 20 consecutive commits) is the one that tests the claim.
- Record how each commit's cache was built: clean target each time, same path, same toolchain.

**Warning signs:**
- A single number "dedup ratio" with no breakdown.
- Store size reported without index size.
- Aged-cache result that shows gain only from whole-entry duplicates (those would dedup in any content-addressed store, with no chunking).

**Phase to address:** M1 spike (**HANDLE**; this is half the spike).

---

### Pitfall 5: Treating "every chunk is checked by its hash" as trust (poisoning, signatures)

**What goes wrong:**
BLAKE3 proves the bytes match the ID. It does not prove the **entry** (input key to result) is right. A bad peer or a bad build can store a poisoned result under a valid key with correct chunk hashes. Every machine that asks for that key then gets the poisoned output.

Evidence:
- Nx's CREEP (CVE-2025-36852, CVSS 9.1 to 9.4): "first-to-cache wins" lets a pull request build poison the cache that protected branches read. The bad artifact is produced during the build, before hashing, so checksums pass. The bucket-based Nx remote cache packages are described as unpatchable by design.
- Bazel: the client trusts the action cache result. `--remote_upload_local_results=false` is a client-side setting, not an authorization boundary (VirtusLab, Julio Merino; LOW to MEDIUM).
- Turborepo's HMAC is a **shared** key. Every reader that can verify can also forge. It authenticates "someone with the team key", not "who".

**Why signing alone is not enough:**
A signature proves **who** produced an entry, not that the build was hermetic. A trusted machine with a non-hermetic build signs a wrong or machine-specific result (Pitfall 6). A compromised or careless laptop with a valid key signs a poisoned one.

**How to avoid (for the trust phase):**
- One Ed25519 key per machine. A trusted-signers list per machine. Never one shared team key.
- Sign the canonical form: key, list of decoded chunk IDs, signer ID, and a format version. Not the wire bytes (Pitfall 1).
- Check the signer at **read** time, not only at ingest, so removing a signer takes effect on entries already in the local store. Store signer ID with each entry.
- Keep trust labels: an entry from a pull request or untrusted source must not be served to a protected build. This is the CREEP lesson. A small group can use two lists (CI signers, developer signers) and let readers pick.
- Specify how a machine joins before building anything: how it enrolls its key, how another machine confirms it, how a key is revoked. Leave this to the trust phase, but write the design decision before the front ends multiply.
- On a cache miss or verification failure, compile locally. Never fail the build.

**Warning signs:**
- A design with one key file copied to every machine.
- Verification only when chunks arrive, never on entry read.
- Any "trust the LAN" default that is still on after the spike.

**Phase to address:** Trust and signing (full design). M1 spike: **RECORD**. Run only on a trusted LAN, say so in the results, and do not build signing there.

---

### Pitfall 6: Non-hermetic builds and unstable keys (correctness, not only hit rate)

**What goes wrong:**
Two failure directions:
1. **Key too specific:** absolute paths, timestamps, hostnames in the key give zero sharing across machines (Pitfall 3).
2. **Key too loose:** a hidden input is not in the key, so a cached result is wrong for a different environment. Examples: toolchain minor version, system library, `apt-get update` in a Docker layer, time macros (`__DATE__`, `__TIME__`), environment variables read by build scripts.

Both appear in every tool: Gradle warns that wrongly declared inputs with volatile data or absolute paths cause misses and that path-sensitivity must be declared. sccache has special handling for time macros and for debug paths. Docker layers record file modification times and non-reproducible package state.

A P2P cache adds a third case: two machines produce **different** bytes for the same key (non-reproducible output). Which entry wins? "First write wins" is the CREEP design. Last write wins makes the store churn and breaks dedup.

**How to avoid:**
- Treat the key as owned by the build tool. slicecache must not widen or narrow it. It can only add a namespace (for example OS and CPU) around the key.
- Add a reproducibility test per front end: build twice at different paths and compare output bytes. Record which tools are not reproducible and tell the user, rather than hiding it.
- On a key collision with different bytes, keep the first and log a "divergent entry" counter, never overwrite silently. This counter doubles as a hermeticity signal.
- Do not add slicecache-specific keys such as hostnames.

**Warning signs:**
- Divergent-entry count above zero.
- "Works on my machine, miss on yours" with the same commit.
- Cache hit gives a binary that differs only on one machine.

**Phase to address:** Each front-end phase (sccache, Gradle/Turborepo, BuildKit, REAPI). M1 spike: **RECORD** divergent entries between the two machines if seen.

---

### Pitfall 7: LAN discovery that fails on real networks, and NAT traversal scope creep

**What goes wrong:**
mDNS works at a desk and fails at the office or on guest Wi-Fi. Peers look reachable but are not. Laptops sleep, so the list holds dead peers. People then add NAT traversal and relays before the core idea is measured.

**Why it happens (and how sure we are):**
- Wi-Fi and managed networks can drop or alter multicast. Sources conflict. Some say client isolation drops unicast and still passes multicast. Others show multicast-to-unicast settings breaking delivery. **Do not assert a mechanism.** The practical rule is the same: do not rely on mDNS alone. (Vendor and community threads, LOW.)
- macOS 15 and later has a Local Network privacy permission. Reports say command-line tools run from Terminal behave differently from tools started by launchd or from an IDE. Failures show as "no route to host" or failing multicast sends (Apple developer forum threads, LOW; behavior varies by point release). A cache daemon started at login is the likely case that breaks.
- mDNS records live until their TTL. A sleeping laptop can stay in the list after it is gone. libp2p-mdns docs say records expire by TTL, not on disconnect (LOW to MEDIUM).
- NAT traversal: the libp2p DCUtR measurement reports about 70% (plus or minus 7.1) hole-punch success, **conditional on** the earlier steps (relay reservation, address discovery) already succeeding. It is not an end-to-end rate. Plan a relay for off-LAN peers rather than expecting direct paths.

**How to avoid:**
- Milestone 1: use a **static peer list** (address and port in config). It removes discovery from the measurement.
- Keep discovery behind the `Discovery` trait. Run mDNS and static list together. Treat mDNS as a hint, never as the only way.
- Verify each peer with a short health check (an authenticated ping with a deadline) before sending chunk requests. Drop a peer on the first timeout. Re-add on next announcement.
- Test on macOS when the daemon is started by launchd and by the Terminal. Record the permission prompt behavior.
- Do not build NAT traversal or a relay in M1. Record "off-LAN peers" as a later phase with its own research.

**Warning signs:**
- Peers appear in discovery but chunk requests time out.
- Works from Terminal, fails from the login-started daemon on macOS.
- Peer count grows when laptops sleep.
- Any M1 task that mentions STUN, TURN, relay or hole punching.

**Phase to address:** Peer transport and discovery (**RECORD** in M1; static list is the M1 choice). Off-LAN peers (full research).

---

### Pitfall 8: Eviction that leaves entries without their data

**What goes wrong:**
Each machine evicts on its own (least recently used, size limit). Chunks are shared between entries. An entry can survive while one of its chunks is gone, or a peer can advertise an entry whose chunks it has evicted. A requester then gets a partial entry. Bazel has the same failure in its action cache and CAS: an HTTP cache without the link between them deletes blobs that an action result still references, and Bazel trusts the result, so builds fail until retried (Bazel issue and commit discussions, LOW to MEDIUM). The REAPI spec says only that the blobs "SHOULD" stay available "for some period of time".

sccache already treats an unreadable (for example evicted) object as a miss that ends in a compile. Rely on that, but do not make it the main plan.

**Why it happens:**
- Eviction by entry with no chunk refcount frees nothing, or frees too much.
- Eviction by chunk breaks entries.
- Two LRU lists (sccache's own disk tier with a default size limit, and the chunk store) fight, and both hold copies.
- Peers evict at the same time, so the last copy is lost.

**How to avoid:**
- Evict by **entry**, with a reference count per chunk. Free a chunk only when the count is zero. This is the only design where "entry present" implies "chunks present".
- Advertise and serve only complete entries. A missing chunk during a fetch means "miss", then compile. Never return a partial entry.
- Peers keep their own limits. Do not try cross-peer coordination in the first version. Serving a chunk to a peer counts as a use for recency.
- Let the optional S3 backend be the last-copy safety net. Document that without it, a chunk can disappear from the group.
- Size limit counts index and metadata, not only chunk bytes.
- Test with the virtual clock and in-memory store: evict mid-fetch, evict on the serving peer, evict on the requester.

**Warning signs:**
- "Entry found, chunk missing" log lines.
- Store size above the configured limit.
- Rising miss rate on the second machine after the first machine cleans up.

**Phase to address:** Eviction. M1 spike: **RECORD** (no eviction, but set the size limit high enough that nothing is evicted, and say so).

---

### Pitfall 9: Putting a filesystem layer back on the hot path, and keeping two full copies

**What goes wrong:**
It is tempting to give a tool "zero integration" by mounting the store as a directory the tool already reads. A FUSE mount was measured about **11% slower** than direct disk. On a build where the cache path is the critical path, that cost lands on every hit. FUSE also needs kernel extension or permission steps on macOS, which small teams will not accept.

The quieter form: sccache's own local disk cache stays on and slicecache sits behind it. Then the machine stores the data twice (compressed entries in sccache's directory, chunks in the store), and dedup saves nothing on disk.

**How to avoid:**
- Keep the chunk store as a library behind the front end. No mount on the hot path (this is already in Out of Scope).
- Configure sccache so slicecache is the only store: either a remote-backend shim with sccache's disk tier off, or a multi-level chain whose L0 is small. Measure disk used by both.
- Report disk use for all copies on each machine in the spike.

**Warning signs:**
- A task proposing a mount "just for compatibility".
- Disk use on a machine that is the sum of sccache's folder and the store.

**Phase to address:** sccache front end. M1 spike: **HANDLE** (disk accounting).

---

### Pitfall 10: A spike that cannot be trusted (measurement hygiene, no pass bar)

**What goes wrong:**
The spike has no fixed pass bar, which is deliberate. That makes a quiet error in measurement more costly: nothing flags a bad number.

Common errors:
- **Warm OS page cache.** The serving peer reads chunks from RAM, not disk, which is faster than real use. The requesting machine may read its own just-written files from RAM. On macOS use `purge` (needs sudo); on Linux drop caches. Report both cold and warm runs.
- **Run-to-run noise.** The same commit built twice gives different times (thermal throttling, background indexing such as Spotlight or backup tools on the store directory, other jobs). Measure a **same-commit-twice noise floor** and report it next to every difference.
- **Non-reproducible builds.** Build scripts, time macros, and incremental mode change outputs between runs, which changes dedup too (Pitfall 6).
- **Link type.** LAN (wired) and Wi-Fi give different answers (Pitfall 2). Report wired as the main result and Wi-Fi as a second line. Do not average them. Check that Wi-Fi power-save or sleep does not affect the run. (No source found on power-save and multicast buffering; unverified.)
- **One machine, one pair.** Existing measurements are on one macOS machine. Use two machines with the same OS and toolchain first, and name the hardware.
- **Moving the goalposts.** With no pass bar, the numbers get a story after the fact.

**How to avoid:**
- Before the run, write down the metrics and how each is computed: bytes moved, chunks moved, number of requests, wall time on machine B (cold chunk store, warm and purged page cache), hit count, store size, allocated size, CPU time of decode and encode.
- Run each configuration at least 5 times. Report median and spread.
- Script the whole run and commit the script and raw output with the result.
- Record machine, OS, rustc version, link speed, sccache version, config, commit hashes.

**Warning signs:**
- A speed-up smaller than the same-commit-twice spread.
- Different configurations measured on different days.
- Results without the hit count.

**Phase to address:** M1 spike (**HANDLE**; write the measurement plan first).

## Moderate Pitfalls

### Pitfall 11: Small-file and fsync overhead in the chunk store

**What goes wrong:** One file per chunk and an fsync per chunk make 30,000 or more writes slow, waste filesystem blocks, and blow up directory sizes.
**Prevention:** Append chunks to packfiles or segments, batch fsync, keep an index. Report allocated and apparent size. Measure write time on the requesting machine separately from network time.

### Pitfall 12: Per-chunk metadata bloat

**What goes wrong:** At about 8 KiB average chunks, index entries (32-byte ID, offset, length, refcount) become large for multi-GiB caches (over 1 million chunks at 8.4 GiB). Memory use and startup time grow, and the metadata can be a visible part of the store size (Pitfall 4).
**Prevention:** Count index size in every size report. Keep the index on disk with a bounded memory cache. Test chunk-size sweeps (larger average if the gain is small).

### Pitfall 13: sccache server lifecycle surprises

**What goes wrong:** The sccache server starts on first use, stays for an idle timeout (default 600 s), and reads env and config once. A changed setting seems ignored. Tests that run back to back share one server state.
**Prevention:** Restart the server in every test script. Set `SCCACHE_IDLE_TIMEOUT` deliberately. Log `--show-stats` per run.

### Pitfall 14: Decoding cost on the hit path

**What goes wrong:** Decode, chunk, hash and re-encode of every entry adds CPU time to each put and get. Large `.rlib` files make this visible.
**Prevention:** Measure CPU time of the codec separately. Use a fast zstd level for re-encoding. Cache the re-encoded form for hot entries if needed.

### Pitfall 15: Unverified or silent downgrade of integrity checks

**What goes wrong:** To "make it fast", chunk hash checks are skipped for chunks that came from the local store, or hash failures are logged and ignored. Disk corruption or a partial write then reaches the compiler.
**Prevention:** Verify chunk bytes on every network receive. Verify on local read at a sampled or startup scrub level. A failed check is a miss, never an error to the build.

## Minor Pitfalls

### Pitfall 16: Clock use in tests and entry expiry

**What goes wrong:** Real time in eviction, signature expiry or peer health makes tests flaky.
**Prevention:** All time goes through the `Clock` trait. Use the virtual clock in tests (already a constraint).

### Pitfall 17: Peers on a VPN or with several network interfaces

**What goes wrong:** A laptop advertises a VPN or Docker bridge address. Peers try an unroutable address first and wait for the timeout.
**Prevention:** Advertise all addresses, try them in parallel with short timeouts, remember the one that worked.

### Pitfall 18: Different CPU architectures sharing keys

**What goes wrong:** x86_64 and arm64 machines share one cache namespace. Hits are wrong or confusing.
**Prevention:** Tools usually put target and compiler in the key. Verify per front end. Add a namespace if needed.

## Technical Debt Patterns

| Shortcut | Immediate Benefit | Long-term Cost | When Acceptable |
|----------|-------------------|----------------|-----------------|
| Chunk the compressed sccache blobs as they are | No decode code | Dedup near zero; wrong conclusion about the whole idea | Only as one labeled control run in the spike. Never as the design. |
| Unsigned entries on the LAN | No key management | Anyone on the network can poison every build | M1 spike on a trusted LAN only, stated in the results. Never default-on after. |
| One shared signing key for the team | Easy setup | Every reader can forge; no revocation | Never |
| mDNS as the only discovery | No config | Fails on corporate and guest Wi-Fi; sleeping laptops linger | Never as the only path. With a static list, fine. |
| Per-chunk requests | Simple protocol | Round-trip cost dominates (Pitfall 2) | Never beyond a first prototype. Do not use it for the reported numbers. |
| Keep sccache's disk tier on | Fast local hits, no change to config | Two full copies, no disk saving, hides the peer path | Only for a labeled comparison run |
| Write an S3 backend before peers work | Familiar | Contradicts the P2P-first decision; adds a service dependency | Optional backend phase only |
| Hard-code a chunk size | Fewer options | Cannot tune after measurement | Fine after the sweep shows the result |

## Integration Gotchas

| Integration | Common Mistake | Correct Approach |
|-------------|----------------|------------------|
| sccache | Assume entries are plain bytes. They are ZIP (Stored) holding zstd. | Decode zstd, chunk raw bytes, rebuild the ZIP and re-encode on get. Test round trip with a real sccache read. |
| sccache | Leave the default 60 s lookup timeout. | Set `SCCACHE_CACHE_READ_TIMEOUT_SECS` low; keep slicecache's own deadline below it. |
| sccache | Rely on `SCCACHE_BASEDIRS` without restarting the server. | Restart the server after env changes. |
| sccache | Expect bin, proc-macro and incremental crates to be cached. | Count them as the uncacheable floor. |
| Gradle HTTP build cache | Ignore that CI should push and developers only read; the default is local push on, remote push off. | Map read/write rights to signer roles. Entries are tar+gzip: decode, chunk, re-gzip. HTTP protocol details beyond GET/PUT/404 not verified. |
| Turborepo | Re-encode artifacts while HMAC signature mode is on. The tag covers the body bytes. | Store exact bytes, or keep Turborepo signature mode off and sign at the slicecache layer. |
| BuildKit | Re-compress layers. Layer digests cover the compressed blob. | Export uncompressed if the cache exporter accepts it (verify), else store blobs as opaque. |
| REAPI | Compress at rest. Digests are over uncompressed data. | Store raw chunks and compress only on the wire. |
| Go GOCACHEPROG | Not researched here. | Research in its own phase before writing any plan. |

## Performance Traps

| Trap | Symptoms | Prevention | When It Breaks |
|------|----------|------------|----------------|
| Per-chunk round trips | Wall time scales with chunk count | Manifest plus batched fetch (Pitfall 2) | About 30,000 chunks (240 MiB cache) on Wi-Fi; earlier on slow links. Estimate. |
| Dead peer on the lookup path | Compile units stall for the timeout | Short deadline, circuit breaker | First sleeping laptop in the peer list |
| Decode and re-encode CPU | Warm build slower than cold on big crates | Measure codec time; fast zstd level | Large `.rlib` and `.o` files |
| Index in memory | High memory, slow start | On-disk index with a bounded cache | Over about 1 million chunks (8.4 GiB cache). Estimate. |
| fsync per chunk | Slow chunk writes | Packfiles, batched fsync | Any large first sync |
| FUSE on the hot path | About 11% slower than direct disk (measured) | Library, no mount | Always |

## Security Mistakes

| Mistake | Risk | Prevention |
|---------|------|------------|
| Trust a chunk because its hash matches, and an entry because its chunks do | A poisoned entry with valid chunks (CREEP class) | Signed entries, signer list, read-time check (Pitfall 5) |
| Shared signing key | Every machine can forge for every other | One Ed25519 key per machine |
| Sign wire bytes | Recompression breaks signatures or lets two forms differ | Sign key, decoded chunk IDs, signer ID, version |
| Pull request builds feed protected builds | Poisoning from untrusted code | Trust labels; separate signer lists for CI and developers |
| Client-only "read-only" flag | Not a security boundary | Enforce at the serving peer and by signer roles |
| Unauthenticated peer port | Anyone on the LAN can read or fill the cache | Authenticate peers by key; reject unknown peers |
| Trust the signer, skip hermeticity | A signed non-hermetic result is still wrong | Divergent-entry counter; reproducibility test per front end |

## UX Pitfalls

| Pitfall | User Impact | Better Approach |
|---------|-------------|-----------------|
| Cache problems fail the build | Developers turn the cache off | Any slicecache failure is a miss; the compile still runs |
| Silent zero hit rate | User thinks it works, sees no speed-up | Show hit, miss, timeout, peer-served counts; one command to print them |
| macOS Local Network prompt appears from a background daemon | User denies it without noticing; peers vanish | Document it; detect "no route to host" and print a clear hint |
| Adding a machine needs manual key copying | Teams skip signing | Simple enrollment flow (design in the trust phase) |
| Sleeping laptop slows everyone | Builds get slow at random | Health state and fast timeouts (Pitfall 2) |

## "Looks Done But Isn't" Checklist

- [ ] **Two-machine share:** Often missing proof that hits came from the peer. Verify served-chunk log on machine A and local-tier-off on machine B.
- [ ] **Warm build time:** Often missing the uncacheable floor. Verify against a fully warm local cache run.
- [ ] **Dedup number:** Often missing index size, allocated size, and the split into whole-entry duplicates, chunk dedup and compression. Verify all three are reported on stored and decoded bytes.
- [ ] **Aged cache:** Often built with a different path or toolchain per commit. Verify one path, one toolchain, 20 consecutive commits, clean target each time.
- [ ] **sccache round trip:** Often tested by chunk equality only. Verify that sccache reads the re-encoded ZIP and counts a hit.
- [ ] **Noise:** Often missing. Verify the same-commit-twice spread is reported.
- [ ] **Wi-Fi vs LAN:** Often one link only. Verify both are named and kept apart.
- [ ] **Timeouts:** Often defaults. Verify `Cache timeouts` and `Cache read errors` are zero in the reported runs.
- [ ] **Integrity:** Often only on the happy path. Verify a corrupted chunk gives a miss and a compile, not an error.
- [ ] **Trusted-LAN statement:** Often forgotten. Verify the spike result says it ran unsigned on a trusted network.

## Recovery Strategies

| Pitfall | Recovery Cost | Recovery Steps |
|---------|---------------|----------------|
| Chunked compressed bytes (1) | MEDIUM | Add the decode path; re-ingest the cache from the source tool; dedup comes back after the next fill |
| Per-chunk protocol (2) | HIGH | Wire format change; add manifest and batch messages; keep old version negotiable |
| Zero-hit spike (3) | LOW | Fix paths or toolchain, restart the server, rerun |
| Wrong dedup conclusion (4) | LOW | Rerun with the split reporting; no code change |
| Poisoned entry reached builds (5) | HIGH | Revoke the signer, purge entries by signer ID, rebuild; needs signer ID stored per entry from the start |
| Non-hermetic key (6) | MEDIUM | Fix the tool's inputs; bump a namespace to invalidate old entries |
| Discovery fails on a network (7) | LOW | Fall back to the static peer list |
| Entry without chunks (8) | MEDIUM | Treat as miss; add refcounted eviction; run a repair scan |
| FUSE or double copy (9) | MEDIUM | Remove the mount or the second tier; migrate the data |
| Untrusted measurement (10) | LOW | Rerun with the written plan |

## Pitfall-to-Phase Mapping

| Pitfall | Prevention Phase | Verification |
|---------|------------------|--------------|
| 1 Compressed bytes defeat dedup | M1 spike (sccache decode); BuildKit; Gradle/Turborepo | Dedup measured on decoded vs stored bytes; sccache reads re-encoded entry as a hit |
| 2 Round trips and slow peer | M1 spike (batch, deadlines); peer transport and discovery | Requests per entry counted; lazy vs eager times; zero cache timeouts |
| 3 Zero hits | M1 spike; every front end | Hit count equals cacheable units on machine B |
| 4 Misread dedup | M1 spike | Three-way split plus index size in the report |
| 5 Hash is not trust | Trust and signing (spike: RECORD) | Unsigned-LAN statement in M1; later: forged entry rejected in a test |
| 6 Non-hermetic keys | Each front end | Build twice at two paths; divergent-entry counter |
| 7 Discovery and NAT | Peer transport and discovery; off-LAN peers (spike: static list) | Works with mDNS off; works from launchd-started daemon on macOS |
| 8 Eviction inconsistency | Eviction | Virtual-clock test: evict mid-fetch gives a miss, not a partial entry |
| 9 FUSE and double copy | sccache front end (spike: disk accounting) | Disk use of all copies reported |
| 10 Measurement hygiene | M1 spike | Written plan, 5 or more runs, noise floor reported |
| 11-15 Moderate | sccache front end, peer transport | Targeted tests; allocated size and CPU time in reports |

## Gaps (not verified)

- Whether the zip crate writes a modification time into sccache entries, and so whether identical outputs give identical stored bytes. Test by compiling twice.
- Whether BuildKit's cache exporter accepts an uncompressed layer type (source has it; docs list only gzip, estargz, zstd).
- Turborepo HMAC coverage was read on `main`, not on a release tag.
- REAPI: only the digest and compressed-blob rules were read. The zstd compressor name was not seen in the portion fetched.
- Gradle HTTP protocol details and Go GOCACHEPROG were not researched.
- Wi-Fi power-save and multicast buffering: no source found.
- Whether `get_raw`/`put_raw` in sccache v0.21.0 are usable as the integration seam.
- Whether dedup on consecutive Rust commits is lower than the old multi-version numbers (hypothesis in Pitfall 4).

## Sources

- sccache v0.21.0 source, read directly: `src/cache/cache_io.rs` (ZIP Stored with zstd, level env), `src/compiler/compiler.rs` (read timeout, default 60 s, timed-out miss), `src/cache/storage.rs` and `src/server.rs` (raw get/put), `README.md` (uncacheable crate types, incremental) - https://github.com/mozilla/sccache (HIGH)
- sccache docs: Configuration.md and MultiLevel.md at docs.rs (0.15.0, 0.17.0) - https://docs.rs/crate/sccache/0.17.0/source/docs/MultiLevel.md (MEDIUM, via WebFetch)
- Mozilla Bugzilla 2059623, `SCCACHE_BASEDIRS` read at server start - https://bugzilla.mozilla.org/show_bug.cgi?id=2059623 (LOW)
- Rust forum, sccache across git worktrees - https://users.rust-lang.org/t/share-build-cache-with-sccache-across-git-worktrees/143761 (LOW)
- Gradle build cache user guide - https://docs.gradle.org/current/userguide/build_cache.html (MEDIUM); `GZipBuildCacheEntryPacker.java` in the Gradle repo (source read directly)
- Turborepo remote caching docs - https://turborepo.dev/docs/core-concepts/remote-caching (MEDIUM); `turborepo-cache` crate, `signature_authentication.rs` (source read directly)
- Docker build cache backends and exporters - https://docs.docker.com/build/cache/backends/ , https://docs.docker.com/build/exporters/ (MEDIUM); BuildKit `util/compression/compression.go` (source read directly)
- Bazel Remote Execution API proto - https://github.com/bazelbuild/remote-apis (HIGH for digest and compressed-blob rules)
- Nx, CVE-2025-36852 (CREEP) - https://nx.dev/blog/cve-2025-36852-critical-cache-poisoning-vulnerability-creep ; NVD https://nvd.nist.gov/vuln/detail/CVE-2025-36852 (MEDIUM; vendor statement on Nx Cloud is vendor-stated)
- Bazel cache trust and read-only flags: https://groups.google.com/g/bazel-discuss/c/0005BAB_mlI , https://bazel.virtuslab.com/book/6~2~3/ , https://jmmv.dev/2025/09/bazel-remote-caching.html (LOW to MEDIUM)
- Bazel eviction and AC/CAS mismatch: https://bazel.virtuslab.com/book/6~2~6/ , https://buildfarm.github.io/buildfarm/docs/execution/builds-without-the-bytes (LOW to MEDIUM)
- libp2p hole punching measurement (conditional 70% +/- 7.1%): https://arxiv.org/html/2510.27500v1 , https://probelab.io/blog/can-libp2p-punch-through-nats/ (MEDIUM)
- libp2p mDNS record TTL: https://docs.rs/crate/libp2p-mdns/latest/source/src/behaviour.rs (LOW to MEDIUM)
- macOS Sequoia local network privacy, Apple developer forum threads (LOW): https://developer.apple.com/forums/thread/764374 , https://developer.apple.com/forums/thread/767391 , https://developer.apple.com/forums/thread/809211
- Wi-Fi multicast and client isolation, vendor and community threads (LOW, results conflict): https://community.cisco.com/t5/wireless/wireless-iosxe-client-ioslation-and-multicast/m-p/5073302 , https://community.zyxel.com/en/discussion/29368/nwa50ax-filtering-blocking-multicast-mdns-traffic/p2
- Compression and dedup: Borg and restic discussions on compressing before chunking (LOW, anecdotal): https://forum.restic.net/t/adventures-in-compression/3725
- Own measurements: PROJECT.md (SliceFS issue #705, PR #707)

---
*Pitfalls research for: P2P content-deduplicated multi-language build cache*
*Researched: 2026-12-17*
