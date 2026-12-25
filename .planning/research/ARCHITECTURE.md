# Architecture Research: where slicecache spends its time, and where the v1.2 speed features plug in

**Domain:** a content-addressed build cache behind the sccache `Storage` trait (C/C++ and Rust)
**Milestone:** v1.2 Speed
**Researched:** 2026-12-25
**Confidence:** MEDIUM overall. HIGH for the C/C++ hit path and for where the put time goes (measured and read in the code, SQLite only). MEDIUM for Rust (small toy workspace only). LOW for abseil-size builds, Linux, the ccache path, big Rust artifacts, real LAN peers, and the cold-build CPU gap of the matrix (not measured or not explained).

Tags used in this file:

- **MEASURED**: this session, on the Mac, with the command given. One run each, so treat small differences as noise.
- **MATRIX**: taken from `docs/measurements/matrix/c-cpp.md`. Not repeated here.
- **CODE**: read in the source, with a file and line. Not timed.
- **ESTIMATE**: a guess from the numbers above. Check before you build on it.

## 1. The answer in six lines

1. **A C/C++ hit spends about 95% of its server CPU in the preprocessor** (`cc -E`, 88 to 102 ms CPU per file, SQLite). The cache itself costs 0.2 to 3 ms per hit. Direct mode is the hit speedup. Nothing else on the hit path is worth touching first. MEASURED.
2. **The sccache fork already has a full direct mode.** It is off only because `SccacheStorage` does not enable it and does not store the entries (`crates/slicecache-sccache/src/lib.rs:137`, `third_party/sccache/src/config.rs:286`). The work is mostly in slicecache, not in the fork. CODE.
3. **A miss waits about 105 to 120 ms for a durable put** before the client gets its answer. Almost all of it is `fcntl(F_FULLFSYNC)` on macOS (21 ms each, several per commit): about 80 ms for the pack flush and about 36 ms for the index commit (a put whose chunks are all known takes 36 ms). The server CPU for a put is under 9 ms. MEASURED.
4. **The same sync is the main cost of a peer fetch** (131 ms mean per small entry on loopback; the network is not the cost). MEASURED.
5. **A peer that is configured but not reachable costs nothing on a miss.** A peer that is connected but frozen costs 1 s once, then rests for 30 s. MEASURED.
6. **Cold build, SQLite: CPU parity with stock sccache in one same-session run** (51.3 s against 53.6 s), and +7% wall from the put sync. **The abseil cold gap of the matrix is not explained**: 1,790 s against 1,492 s CPU and 563 s against 370 s wall. 437 puts of 0.11 s cannot make that (about 12 s of wall at `-j4`). Item 0 of the build order must reproduce it before any cold-CPU work is planned. Also, **a miss runs the preprocessor twice** (once for the key, once inside the compile, as in stock sccache): see 4.9. MEASURED and CODE.

Build order that follows: (0) timing harness that also reproduces the abseil cold gap, (1) lazy durability for puts, (2) direct mode, (3) peer fetch path, (4) peer deadline and breaker, (5) server lifetime, (6) matrix arms and a spike on the second preprocessor run, (7) Rust digest cache and output fast path after a big-Rust measurement. See section 6.

## 2. Standard architecture today

### System overview

```
 build tool (make, ninja, cargo)
        |  runs "sccache cc ..." or RUSTC_WRAPPER=sccache rustc ...
        v
┌────────────────────────────────────────────────────────────────────────────┐
│ CLIENT process (one per compile, ~7 ms CPU)          third_party/sccache   │
│  CompileHook::before_compile  crates/slicecache/src/cpp_paths.rs           │
│   (project root, -ffile-prefix-map, SCCACHE_BASEDIRS, extra roots)         │
│  connect to the Unix socket of the server, send the compile request        │
└──────────────────────────────┬─────────────────────────────────────────────┘
                               v
┌────────────────────────────────────────────────────────────────────────────┐
│ SERVER process (one per store; same process holds the store lease)         │
│                                                                            │
│  sccache core          src/server.rs  start_compile_task                   │
│   C/C++: src/compiler/c.rs generate_hash_key                               │
│     1 direct-mode lookup   (OFF today)                                     │
│     2 run the preprocessor (cc -E)       <== 95% of hit CPU                │
│     3 rule K, basedir scan, key hash                                       │
│   Rust:  src/compiler/rust.rs generate_hash_key                            │
│     dep-info run + file-names run (rustc), hash externs and sources        │
│   get_cached_or_compile: storage.get(key)                                  │
│     hit : extract_objects -> write output files                            │
│     miss: run compiler, zip outputs, storage.put(key)  (awaited, see 4)    │
│                                                                            │
│  SccacheStorage        crates/slicecache-sccache/src/lib.rs                │
│   get: load all bytes -> CacheRead::from_plain (zip)                       │
│   put: CacheWrite zip bytes -> 256 KiB pieces                              │
│                                                                            │
│  Engine                crates/slicecache-core/src/engine.rs                │
│   get : index.get -> open_checked (read whole entry) -> body (read again)  │
│   put : chunker + store.write -> GroupCommit.submit -> wait for ack        │
│   miss: fetch.rs get_from_peers (FIND_WAIT 1 s, COPY_WAIT 30 s, REST 30 s) │
│                                                                            │
│  GroupCommit           crates/slicecache-core/src/commit.rs                │
│   wait 10 ms, store.sync(), index.put_many(), then ack                     │
└───────────┬──────────────────────────┬─────────────────────────────┬───────┘
            v                          v                             v
   SliceStore (SliceFS)       RedbIndex                       libp2p Node
   crates/slicecache-         crates/slicecache-index-redb    crates/slicecache-
   store-slicefs              (key -> root, len; uses)        net-libp2p
   FastCDC 4/8/32 KiB,        redb commit = fsync             find / fetch
   zstd level 1, BLAKE3,
   pack flush = F_FULLFSYNC
```

The ccache path is the same engine behind the CRSH socket (`crates/slicecache-crsh`, `crates/slicecache/src/ccache_helper.rs`). It has two more hops (ccache, helper, CRSH, engine) and ccache runs its own direct mode.

### Component responsibilities

| Component | Responsibility | Speed role |
|-----------|----------------|------------|
| `third_party/sccache/src/compiler/c.rs` | Key for C/C++: direct-mode lookup, preprocess, rule K, basedirs | Owns the preprocessor cost |
| `third_party/sccache/src/compiler/preprocessor_cache.rs` | Direct-mode entry (include list with digests), in-memory file digest cache keyed by path, size, mtime, ctime, dev, inode | Already built. Needs a store |
| `crates/slicecache-sccache` | The `CacheStorage` and `PreprocessorCacheStorage` impls | Where direct mode plugs in |
| `crates/slicecache-core` `Engine`, `GroupCommit` | Get, put, peer copy, durability | Where lazy durability plugs in |
| `crates/slicecache-store-slicefs` | `ChunkStore` on SliceFS: chunk, zstd, pack, sync | Owns the fsync cost |
| `crates/slicecache-net-libp2p` | Peer find and fetch, group key proof | Owns the peer cost |

## 3. Cost per step (measured)

Setup for all MEASURED rows, unless said otherwise: Mac, 32 threads, load average 40 to 58 from other jobs, `nice -n 15`, `-j4`, release build of this commit (`c8c186e`), SQLite 3.51.1 with `configure --disable-amalgamation --disable-tcl`, `CFLAGS="-O2 -g"`, 102 compiles, one more call that compiles `shell.c` and links (not cacheable, about 7 to 10 s CPU, the same in every arm). Server in the foreground under `/usr/bin/time -l`, `SCCACHE_LOG=debug`, own store, own socket, own `SCCACHE_DIR`, `SCCACHE_SERVER_PORT=47226` (never 4226). Numbers are means of the 102 compiles unless said otherwise. The log lines used are `generate_hash_key took`, `Cache hit in`, `Cache write finished in` (1 ms resolution).

### 3.1 C/C++ hit (SQLite, 102 of 102 hits)

| Step | Cost per compile | Source |
|------|------------------|--------|
| Client: start, hook, connect, wait | 6 to 9 ms CPU (client wall 146 to 152 ms, almost all of it waiting for the server) | MEASURED `micro` run: 33 sequential hit calls of `alter.c`, `btree.c`, `select.c` through `sccache cc ... -c` under `/usr/bin/time -l` |
| Hook (`cpp_paths.rs`): git root walk, canonicalize, probe file | inside the 6 to 9 ms | MEASURED (same run) |
| Preprocessor `cc -E` | 88 to 102 ms CPU, 104 to 124 ms wall, the same for 76 KB and 400 KB sources (start-up and SDK headers dominate) | MEASURED: `cc -E` five times for each of three files |
| `generate_hash_key` in the server (preprocess + rule K + basedir scan + hash) | 105 ms mean in the first warm run, 75 ms in a second warm run (`warm2`) when the load was lower | MEASURED warm runs. The part that is not the preprocessor is below the noise: 5 ms or less (ESTIMATE) |
| `storage.get`: index read, chunk read and BLAKE3 check, zip parse | 0.2 ms mean, 3 ms max | MEASURED (`Cache hit in`) |
| `extract_objects`: write the object file | not logged. Total server CPU outside children is 0.43 s for 102 hits, start and store open included, so 4 ms or less | MEASURED (`ps` cputime of the server) |
| Server CPU with children | 8.1 s for 102 hits (79 ms each). Stock sccache with direct mode, same session: 1.5 s (15 ms each) | MEASURED; stock binary `sccache 0.21.0` with a local disk cache |
| Whole warm build CPU (make, clients, server) | slicecache 16.8 s, stock sccache 10.8 s | MEASURED, same session |

Conclusion: of the 6.6 s of CPU that slicecache loses to stock sccache on a hit, all of it is the preprocessor (102 times about 65 ms).

Abseil (MATRIX): warm 273.3 s CPU, of which 144.0 s is the server. The stock arms use 133 to 135 s in total. So 273 - 144 = 129 s is the part that every arm pays (links, ctest-free build work, make). Our overhead outside the preprocessor is close to zero there too (INFERRED from the matrix). Expect warm abseil near 135 s with direct mode.

### 3.2 C/C++ miss (cold, SQLite, 102 of 102 misses)

| Step | Cost per compile | Source |
|------|------------------|--------|
| Preprocess | 95 ms mean (`generate_hash_key took`, cold) | MEASURED |
| Compile: the compiler runs on the original source with all flags, so it preprocesses again | 396 ms mean wall, 211 ms median, 2.7 s max | MEASURED (`Compiled in`). CODE: the local command is built in `third_party/sccache/src/compiler/gcc.rs:1076-1110` from the input file; the `-x ...-cpp-output` / `-fpreprocessed` command at `gcc.rs:1137-1192` is only the distributed-compile command |
| Create the zip in memory | 1 ms or less | MEASURED (`Created cache artifact in`) |
| **Put (awaited before the client gets its answer)** | **105 to 120 ms mean, 373 ms max** (stock sccache: 0.1 ms) | MEASURED (`Cache write finished in`); the wait is at `third_party/sccache/src/server.rs:1824` (`cache_write.await` before `Ok(res)`) |
| Server own CPU for all 102 puts (chunk, zstd 1, BLAKE3, redb) | 0.85 to 0.91 s in total (about 8.5 ms each) | MEASURED (`ps` cputime, no children) |
| Where the put wait goes | `fcntl` in `File::sync_all` called from `SliceStore::sync` -> `engine::sync` -> `Writer::flush` -> `SharedPacks::write`, then the redb commit. 3,240 of the thread samples of a 10 s window sit in `fcntl`. `ZSTD_compressBlock_fast` has 16 samples | MEASURED with `sample <pid> 10 -file` during the cold build |
| Cost of one full fsync here | `F_FULLFSYNC` 21 ms median, plain `fsync` 0.12 ms (20 files of 8 KiB each) | MEASURED with a short Python script. Rust `sync_all` on macOS is `F_FULLFSYNC` |
| Put floor when every chunk is already stored (the same objects again, `-DPEERTEST_N=2` after `=1`, 102 of 102 objects byte-equal, store size unchanged at 3,200 KB) | 36 ms mean (33 ms median) against 116 ms (100 ms median) for new data. So the pack flush is about 80 ms and the redb commit with the sync call is about 36 ms | MEASURED (`F` runs: one live server, two builds) |
| Total cold CPU (build + server with children) | slicecache 51.3 s, stock sccache 53.6 s | MEASURED, same period, same load. A no-cache build earlier in the session used 56.1 s CPU at 32.2 s wall, under a higher load, so it is not comparable |
| Cold wall | slicecache 22.1 s, stock sccache 20.6 s (+7%) | MEASURED, same period. 102 puts x 111 ms / 4 slots is about 2.8 s of waiting |

The matrix showed cold SQLite at 59.2 s CPU for slicecache against 55.1 s for stock sccache. This session shows 51.3 s against 53.6 s in one run each. For SQLite the gap did not repeat; load is the likely cause (the matrix notes a load of 20 to 26 and another agent on the Mac). **For abseil the matrix gap is large (+298 s CPU, +193 s wall) and this research did not run abseil.** The put sync does not explain it (437 puts x 0.11 s / 4 slots is about 12 s). Own server CPU is about 0.9 s per 102 puts on SQLite, so the cause is either in the child compiler processes (flags or load) or in work that grows with the size of the preprocessed text and the object (rule K and basedir scans over a 5 to 15 MB text, zip, chunk, zstd). Not timed. Item 0 must run abseil cold with `ps` own-CPU of the server and `sample`, on a quiet machine, in turn with stock sccache.

### 3.3 Miss with peers configured

| Case | Cost | Source |
|------|------|--------|
| Group key and a fixed peer set (`127.0.0.1:47399`), but nobody listens | none: server own CPU 0.96 s (0.88 s without peers), `Cache miss in` 0.0 ms mean, 2 ms max, put 113 ms | MEASURED (`P1r`; the server log shows `this machine is the peer`, so the node was on; `connected 0` was not read from `slicecache stats`). CODE: `AskAllPeers::candidates` returns `transport.connected()` only (`crates/slicecache-core/src/peers.rs`), so a peer that is not connected is never asked |
| One healthy peer, empty store (loopback) | +0.3 ms per miss (`Cache miss in` mean) | MEASURED. On a LAN add one RTT (ESTIMATE 1 to 5 ms) |
| One peer that is connected and frozen (`kill -STOP`) | 4 of 102 compiles waited 1.0 s (the four jobs in flight), then the peer rests for `REST` = 30 s. Mean `Cache miss in` 39 ms | MEASURED. CODE: `fetch.rs:16` `FIND_WAIT`, `fetch.rs:24` `REST`, `rest()` on a timeout |
| Peers asked in parallel | yes (`FuturesUnordered`), so the wait is 1 s once, not 1 s per peer | CODE `fetch.rs:79-86` |

So the "FIND_WAIT 1 s per peer" worry is smaller than it looked: it is 1 s once per rest period, for the jobs that are in flight. The peer cost that is large is the copy (3.4), not the lookup.

### 3.4 Hit from a peer (loopback, 102 small entries, 3.2 MB received)

| Step | Cost | Source |
|------|------|--------|
| `Cache hit in` (lookup, copy, commit, read back) | 131 ms mean, 146 ms median, 269 ms max | MEASURED: machine B filled by a cold build, machine A empty with B as a fixed peer, A builds again |
| Build wall for the 102 hits from a peer | 16.9 s (local warm hits: 10 to 14 s, mostly the `shell.c` compile) | MEASURED |
| Why 131 ms | The copy ends in `commit_blob` (`fetch.rs:103`), which waits for the same group commit sync as a put (105 to 120 ms). The loopback RTT is under 1 ms | MEASURED (match with 3.2) + CODE |
| Extra work in the copy path | `local_chunks` (`fetch.rs:174`) reads each chunk (read, zstd decode, hash check) only to learn that it exists. `chunk_store::ChunkStore::contains` exists (`chunk-store/src/engine.rs:743`) but the `ChunkStore` trait of slicecache has no such method. Then `find(key, true)` reads the whole entry again (`engine.rs:347` `open_checked`, then `body`). Entries over 1 MiB are read twice, and `SccacheStorage::load` copies them a third time | CODE. Cost not timed (ESTIMATE: 1 to 10 ms per MiB) |

### 3.5 Large entries (MEASURED, one 26 MB file through `slicecache put` and `get`)

`put` 0.44 s the first time, 0.17 s when all chunks are known. `get` 0.20 s (three runs), which is about 130 MB/s end to end, process start and the HTTP socket included. For GB-scale Rust hits this is seconds, not milliseconds. This is the only data on big entries. A real Rust measurement is missing (section 8).

### 3.6 Rust (41 small crates, `cargo build -j 4`, `RUSTC_WRAPPER=sccache`, `CARGO_INCREMENTAL=0`)

A toy workspace: 40 library crates of 200 plain functions each, and one binary. Small crates are the worst case for per-compile overhead.

| Step | Cost | Source |
|------|------|--------|
| No cache | 34.6 s CPU (44 `rustc` runs, each wrapped in `time -l`) | MEASURED |
| Cold with slicecache | 43.8 s server CPU (+26%); `generate_hash_key` 89 ms mean; put 145 ms mean | MEASURED. The extra CPU is the dep-info run and the file-names run of `rustc` for each crate (CODE `rust.rs:2115-2260`) |
| Warm | `generate_hash_key` 78 to 81 ms mean, `Cache hit in` 1.7 to 2.1 ms. About 0.13 s CPU per crate hit (10.7 s for 82 hits in two builds) | MEASURED |
| Dep-info memo (`REMEMBERED_DEP_INFO`, `rust.rs:533`) | In memory, in the server, keyed by arguments, cwd and environment. The second build in this test used another target folder, so it could not reuse it. Reuse in a real rebuild is not measured | CODE; not measured |
| Every extern is hashed on every compile (`hash_all_externs`, `util.rs:471`, no stat cache). The linked-program record has one (`linked.rs:399` `file_hash`) | cost grows with the size of the dependency rlibs | CODE; ESTIMATE only |

## 4. Integration points: where each speedup plugs in

Order inside each item: what changes, new or modified files, expected gain, risk.

### Internal boundaries touched

| Boundary | Today | Change in v1.2 |
|----------|-------|----------------|
| sccache core <-> `SccacheStorage` (`CacheStorage`, `PreprocessorCacheStorage`) | direct-mode methods are empty | implement them (4.1) |
| `SccacheStorage` <-> `Engine` (`Cache` trait) | `put` returns when durable | `put` returns when written (4.2) |
| `Engine` <-> `GroupCommit` | ack after sync and index write | ack after the data is written; index entry and sync by timer (4.2) |
| `Engine` <-> `ChunkStore` | no `has_chunk` | add `has_chunk` (4.4) |
| `Engine` <-> `PeerLookup`/`Transport` | ask all connected peers, fixed 1 s | health and adaptive deadline (4.5) |
| fork `compiler/preprocessor_cache.rs` <-> shared store | entries hold mtime and ctime | write them as `None` (4.1) |

### Items

### 4.1 Direct mode on the slicecache store (CPP-06, issue #92)

**What exists.** `PreprocessorCacheStorage` has three methods: `preprocessor_cache_mode_config`, `get_preprocessor_cache_entry` (returns `Box<dyn ReadSeek>`), `put_preprocessor_cache_entry` (`third_party/sccache/src/cache/storage.rs:154`). `c.rs:444-560` does the lookup and `c.rs:755-775` writes the entry. The fork already handles basedirs, tree roots (`ValidFor`), rule K (`no direct mode when the defines go into the key as written`, tests at `compiler.rs:3018`), time macros and an in-memory file digest cache. `SccacheStorage` has the empty impl `impl PreprocessorCacheStorage for SccacheStorage {}` (`crates/slicecache-sccache/src/lib.rs:138`), so the default config applies, and the default has `use_preprocessor_cache_mode: false`.

**Change (modified, `crates/slicecache-sccache/src/lib.rs`):**

- `preprocessor_cache_mode_config()` returns `PreprocessorCacheModeConfig::activated()`.
- New namespace constant `DIRECT = "sccache-direct"` (valid: lower case, digits, `-`, at most 32 chars, `slicecache-api/src/lib.rs:56`).
- `get_preprocessor_cache_entry(key)`: `self.load(DIRECT, key)`, return `Cursor<Bytes>`.
- `put_preprocessor_cache_entry(key, entry)`: `entry.serialize_to(Vec)`, `self.save(DIRECT, key, bytes)`.
- Nothing changes in the index schema. The entry is an ordinary immutable entry; "mutable" only means that a later put with the same key replaces it. Stock sccache does the same: it builds a new one-result entry each time (`c.rs:755`) and overwrites the file.
- Eviction (`LruLimit`, `uses`) and peer sharing work with no change, because both are keyed on `EntryKey` (a peer serves the namespace the same way).

**Three problems to solve in the same item:**

1. **The put of the direct entry is awaited before the compile starts** (`c.rs:770`). With today's put (105 to 120 ms) every miss would gain about 110 ms of wall time before the compiler runs. Solve with 4.2 (lazy durability), or hold the entry in memory until the result entry is stored (a small `HashMap<result key, (pre key, entry)>` in `SccacheStorage`, written after `put` of that result succeeds). The second way also stops a direct entry that points at a result that never gets stored (a failed compile). With a dangling entry each later compile pays direct lookup, then a miss, then a full compile with no `-fpreprocessed` reuse.
2. **Entry bytes differ per machine.** Each include record has mtime and ctime (`preprocessor_cache.rs:662`). They are used only when `file_stat_matches` is true (default false). Set both to `None` on write in the fork (`add_result`, `preprocessor_cache.rs:138`). Then entries of two machines for the same source are byte-equal when the include list is equal, chunk dedup works on them, and no timestamps leave the machine. One small fork change, upstreamable.
3. **One result per entry.** Two clones or machines with different header versions overwrite each other (flip-flop, then both miss direct mode but stay correct). Option: in `put_preprocessor_cache_entry`, read the old entry, add the new result, write the merge. A race only costs speed. Keep this for after the first measurement, but write the test for it now.

**Peers.** A direct hit on a machine that has neither entry costs two sequential peer fetches (direct entry, then result). With lazy durability (4.2, 4.4) that is two RTTs plus two small copies. Prefetch the result key in the same fetch only if the matrix shows it matters.

**Gain.** Warm SQLite server CPU 8.1 s -> about 1.5 s (stock sccache measured 1.5 s); warm build CPU 16.8 s -> about 10.8 s. Abseil warm 273 s -> about 135 s (INFERRED, see 3.1). The off switch `SCCACHE_DIRECT=false` already exists (`c.rs:468`).

**Eligibility is the open number.** The projection assumes that every compile can use direct mode. Stock sccache got 94 of 102 direct hits on SQLite (MEASURED: `Direct cache hits 94`, `Direct cache misses 8`) and 439 of 439 on abseil (MATRIX). The fork drops direct mode for more compiles than stock: when the flags put a path define into the key as written (rule K, `c.rs:494-508`), and when a basedir stays in the preprocessed text (`c.rs` `holds_basedir`). My SQLite logs show no `a basedir is left in the preprocessed text` line in 204 key runs, but the rule K message is printed only when direct mode is on, so the SQLite eligibility of the fork is not known either. Abseil (googletest paths) and clang2rust are not counted. First deliverable of item 2: print the count of `no preprocessor cache:` lines per project.

**Tests.** The fork has `MockStorage` direct-mode tests. Add: a `SccacheStorage` round trip through `MemIndex`/`MemStore` (`slicecache-core/src/mem.rs`), a two-folder test in `crates/slicecache/tests/` next to `cpp_faults.rs`, and a fault test (direct entry present, result entry gone).

### 4.2 Lazy durability for puts (write-behind)

**Problem.** `GroupCommit` acknowledges a put only after `store.sync()` and the redb commit (`commit.rs:171-190`). That is the right rule for a database and the wrong rule for a cache. Every chunk is checked by BLAKE3 on read, and `find` already turns `Missing` and `Damaged` into a miss and removes the entry (`engine.rs:163-173`). A lost entry costs a recompile; it cannot give wrong bytes.

**Checked: a blob is readable before the sync.** SliceFS `Writer::get_many` reads from "the open packs first", then from sealed packs that wait for their upload, then from the index (`storage-engine/src/writer.rs:1694-1734`, SliceFS tag `v2.8.0` checkout). `ChunkStore::contains` on a writer looks at its own objects. So data that was written through the current handle can be read and served before `sync`. No SliceFS change is needed for the same-handle case. This holds only for the handle (epoch) that wrote it.

**Two designs.**

- **A. (recommended) Ack after the write; entry and sync by timer.** `submit` answers when `writer.finish()` has returned. A timer (every 200 ms to 2 s, on stop, and before a handle swap) takes the queued blobs, calls `store.sync()`, then `index.put_many()`, as `commit()` does today. The index never points at data that is not durable, and the epoch rule is unchanged (`commit.rs:179`: a blob of another epoch gets no entry). Cost: an entry is invisible to gets and peers until the next timer tick, and a blob whose handle was replaced before the tick (a `begin_collect` reopen, `lib.rs` `reopen`) is dropped silently. Count such drops in `Stats`. `between_puts` and the collection order stay valid, because the window "blob finished, entry not yet written" exists today too; it only gets longer.
- **B. Ack after the write; entry now with redb `Durability::None`.** redb 5.0.1 has it (`transactions.rs:378`): "not persisted unless followed by a commit with `Immediate`". The entry is visible at once. The index may then point at data that a crash or a reopen loses. This breaks the rule in the first lines of `commit.rs` ("an index entry never points to data that is not durable") and the epoch check. Choose it only if the invisible window of A hurts the matrix.

**Open design risks (decide before coding):** (1) the order of the timer sync against `reopen` and `begin_collect` (sync before the swap, or count the loss); (2) what a same-build get does in the window of A (a miss, then a second compile of the same key; rare in a build that compiles each file once); (3) `stop()` must flush; (4) the sccache `--stop-server` path must wait for the flush; (5) back pressure: a bounded queue, and above the bound a put waits for the sync as today.

**Change (modified).**

- `crates/slicecache-core/src/commit.rs`: a durability mode. `Immediate` is today's behaviour (default for tests and `slicecache put`). `Lazy` is design A. The test `a_put_is_not_acknowledged_before_its_sync_ends` stays for `Immediate`; add tests for `Lazy` with the virtual clock (acknowledged before sync, entry visible after the tick, `stop()` flushes, a reopen drops and counts).
- `crates/slicecache-core/src/engine.rs`: `Limits` gets the mode; `Stats` gets a counter for dropped puts.
- `crates/slicecache/src/daemon.rs:28` area: set it from config. Default `Lazy`.
- With design A, `ActionCache` and `RedbIndex` do not change.

**Gain.** Cold wall: -105 to 120 ms per miss (SQLite 22.1 s -> about 20.6 s, the stock level). Peer fetch: about -100 ms per entry (3.4). Direct-mode entry puts stop costing wall time. The ccache path probably gains too: its cold SQLite step took 59.1 s wall against 29.6 s for stock ccache in the matrix, with the same CPU, and the matrix says the cause is not shown. The sync wait on each put is a likely cause (HYPOTHESIS, not tested).

**Risk.** "Acknowledged means durable" ends. Say so in the docs. On Linux the cost of the sync is unmeasured (plain `fsync` is much cheaper than `F_FULLFSYNC`), so keep the mode configurable and measure Linux before you set the default there.

**Do not** solve this inside the sccache fork by replying to the client before `cache_write.await` (`server.rs:1824`). It would help only the sccache path, it changes upstream code, and `--stop-server` must then wait for those writes.

### 4.3 Output materialization fast path (clone, hard link)

**Measured need for C/C++: none.** Extraction of a 50 KB object costs under 4 ms in total with the zip parse. Reading is 8 ms per MiB at worst (3.5). Nothing in the matrix points at file writes.

**Why a clone or hard link from the store does not fit.** The store keeps chunks, zstd-compressed, inside a zip container. No file in the store has the bytes of the output. A clone needs a whole file on the same APFS volume with the same bytes. Keeping a second whole copy of each object would break "keep each piece one time". `CacheStorage::get_path` (`storage.rs:145`) is only used by the client-mode request in `server.rs:1036`, not by `extract_objects`. There is no existing hook for this.

**Where it could plug in if big Rust artifacts need it** (after the measurement in section 8): a "materialized output cache" keyed by the BLAKE3 of the output file (`SCCACHE`-side `CacheRead::get_object` in `cache_io.rs`), with entries as hard links or `clonefile` copies of files that earlier hits already wrote into a `target/` folder. Check size, mtime and inode before reuse. It is a new component with its own eviction. Decide only with data.

### 4.4 Peer fetch path

**Modified files:** `crates/slicecache-core/src/fetch.rs`, `crates/slicecache-core/src/engine.rs`, `crates/slicecache-api/src/lib.rs` (trait), `crates/slicecache-store-slicefs/src/lib.rs`, optionally `crates/slicecache-net-libp2p/src/wire.rs`.

1. Lazy durability (4.2) removes the 100 ms sync from the copy.
2. New method `ChunkStore::has_chunk(&ChunkId) -> bool` on the trait, implemented with SliceFS `contains`. `local_chunks` uses it instead of `read_chunk`. Expected gain: one read, decode and hash check per known chunk. ESTIMATE 1 to 10 ms per MiB of entry.
3. After a copy, skip the full verify read in `find(key, true)`: the chunks were checked by hash when they came in. Return the bytes from the copy, or read once. Gain: one extra pass over entries over 1 MiB.
4. Optional protocol change in `wire.rs`: send the first batch of chunks with the `find` answer for small entries (one RTT, not two). Only worth it on a real LAN or WAN; loopback shows no RTT cost. Needs a real two-machine measurement first.

### 4.5 Peer deadline and breaker

The frozen-peer cost is 1 s once per 30 s. Reduce it with a per-peer adaptive deadline (for example 4 times the recent find time, floor 100 ms, ceiling `FIND_WAIT`) and a circuit breaker. This is the open item RES-02 in `PROJECT.md`; merge the work. `COPY_WAIT` is still one deadline for the whole get (NET-06 gap). Modified: `fetch.rs`, new small `PeerHealth` part behind the `PeerLookup` trait (`crates/slicecache-core/src/peers.rs`), so `AskAllPeers` can be replaced. Gain is small on a healthy LAN and large only in the rare frozen-peer case. Medium priority.

### 4.6 File-hash cache

**C/C++:** exists in memory (`preprocessor_cache.rs:560-660`, keyed by path, size, mtime, ctime, device, inode; files younger than 2 s are not remembered). It is lost when the server stops. A persistent copy in redb saves the first-build hashing only (BLAKE3 reads of about 300 headers per compile, a few ms, ESTIMATE). Low value.

**Rust:** `hash_all_externs` and `hash_all` of sources have no stat cache. Add one with the same key as the C one (new shared helper in the fork `util.rs`, used by `rust.rs:2167` and `2218`). Gain grows with the size of the dependency rlibs. Not measured (section 8).

### 4.7 Server lifetime

`sccache_main.rs` sets `SCCACHE_IDLE_TIMEOUT=0` only when sharing is on. Otherwise the server stops after 600 s idle and loses the in-memory file digests, dep-info memo and compiler probe results. One line in `crates/slicecache/src/sccache_main.rs:61`: a longer default (or 0) for everyone. Gain: only where builds are more than 10 minutes apart. Cheap, low risk. The speed matrix starts a fresh server for each build, so it will not show this; add a "second build on a live server" step.

### 4.8 Rejected or deferred

| Candidate | Decision | Evidence |
|-----------|----------|----------|
| Skip zstd for incompressible chunks | Reject | zstd level is 1 (`crates/slicecache-store-slicefs/src/folder.rs:12`). 16 samples in a 10 s window; whole server own CPU for 102 puts is 0.9 s |
| Avoid the zip container | Defer | Three copies on put and three on get, all in memory, plus a CRC. Milliseconds for C objects. Revisit after the big-Rust measurement |
| Fewer round trips to the daemon | Reject for sccache | The server is the process that runs the compile; there is no daemon hop. The ccache path has two hops, but its cost is in the sync (4.2), not in the hops (HYPOTHESIS) |
| Batching store writes | Already done | `GroupCommit` batches; the 10 ms wait gives about 2 puts per sync at `-j4`. The fix is to stop waiting for the sync (4.2), not to batch more |
| Client start cost | Reject | 6 to 9 ms CPU per compile |

### 4.9 Cold build: the second preprocessor run

On a miss the key needs `cc -E`, and then the compile runs on the original source and preprocesses again (`gcc.rs:1076-1110`). The cost is about 0.1 s CPU per SQLite file (MEASURED, section 3.1) and about 0.33 s per file on abseil (144 s / 439, MATRIX), so about 9% of abseil cold CPU. Stock sccache and ccache (default `run_second_cpp`) do the same. A compile on the preprocessed text exists only as the distributed-compile command (`gcc.rs:1137-1192`, feature `dist-client`). Reusing it for local misses would change diagnostics (no macro-expansion notes in cached stderr) and the `.d` file handling (`c.rs:700-720`, `is_locally_preprocessed`). **Research flag:** a spike with an opt-in switch and a byte-compare of objects and stderr on SQLite and abseil. Not first in the order; it is the only candidate that reduces the cold CPU of both slicecache and the stock tools.

## 5. Data flow after the change

```
hit  :  client -> server: direct key (hash of args, source path, compiler)
        -> storage.get(DIRECT key)           [local, or 1 peer fetch]
        -> stat + digest each include (in-memory cache by stat)   ~10 ms
        -> storage.get(result key)           [local, or 1 peer fetch]
        -> extract objects, reply
        (no preprocessor, no compiler)

miss :  client -> server: direct miss
        -> cc -E, rule K, key, storage.get(result) miss, ask peers (0 or 1 RTT)
        -> compile from the preprocessed text
        -> storage.put(result)   acknowledged after write (lazy), timer syncs
        -> pending direct entry written after the result is stored
        -> reply to the client
```

## 6. Suggested build order

| # | Item | Depends on | New or modified | Why here |
|---|------|------------|-----------------|----------|
| 0 | Timing harness: per-step times from `SCCACHE_LOG=debug`, server own CPU by `ps`, `sample` recipe; add Linux (fsync cost) and an A/B repeat on a quiet machine | none | `scripts/measure/` (modified) | Settles the cold-CPU question and the Linux default for 4.2 |
| 1 | Lazy durability, design A (4.2) | 0 for the Linux default | `commit.rs`, `engine.rs` (`Limits`, `Stats`), `daemon.rs`, config (modified); no change in `ActionCache` or `RedbIndex` | Needed by 2 and 4; fixes cold wall at once |
| 2 | Direct mode (4.1) | 1 (or the pending-entry map) | `slicecache-sccache/src/lib.rs` (modified); `preprocessor_cache.rs` timestamps off (fork, small) | The largest hit gain; the fork side is built |
| 3 | Peer fetch path (4.4) | 1 | `fetch.rs`, `engine.rs`, `ChunkStore` trait (new method), `slicecache-store-slicefs` (modified) | Cheap once 1 is in; needed so direct mode works well across machines |
| 4 | Peer deadline and breaker (4.5) | none | `peers.rs`, `fetch.rs`; new `PeerHealth` part | Closes RES-02 and the NET-06 gap with this work |
| 5 | Server lifetime (4.7) | none | `sccache_main.rs` | One line; can go in at any time |
| 6 | Speed matrix arms: direct mode on, lazy durability on, second build on a live server | 1, 2 | `scripts/measure/cmake-front.sh` (modified) | Proof for the milestone goal |
| 6b | Spike: compile on the preprocessed text on a miss (4.9) | 0, 2 | fork `gcc.rs`, `c.rs` (modified, opt-in) | Only reduces cold CPU for every tool; needs a byte-compare gate |
| 7 | Big-Rust measurement, then Rust digest cache (4.6) and the output fast path (4.3) if the numbers ask for them | 0 | fork `util.rs`, `rust.rs`; maybe a new materialized output cache | Do not build before the data exists |

Items 1 and 2 can be built by two people at the same time if the pending-entry map is used for the first version of item 2. Item 3 and item 4 touch the same file (`fetch.rs`): do them one after the other.

## 7. Patterns, anti-patterns, scaling

### Patterns to follow

**Inject the durability mode and the peer health policy through the composition root.** Same rule as every other part (`daemon.rs` builds `Parts` and `Limits`). A test can then run `Lazy` and `Immediate` with the virtual clock (`slicecache-core/src/virtual_clock.rs`).

**Trust the read path, not the write path.** Every chunk is checked by BLAKE3 on read. That is why a cache can acknowledge a put before it is on disk. Keep that check on every read, including the read after a peer copy, even if the double read is removed (read once, verify once).

**Entry kinds as namespaces.** A new kind of entry (`sccache-direct`) is a new namespace string, not a new table. The index, eviction, peers and trust (later) then work with no change.

**Write the pointer after the target.** A direct entry points at a result. Write it only after the result is stored.

### Anti-patterns

**Waiting for the fsync inside the build's critical path.** It cost 105 to 120 ms on each miss and 130 ms on each peer hit. Do not add another awaited put (the direct entry) before the compile.

**Reading a chunk to ask if it exists.** `local_chunks` does this today. Add `has_chunk`.

**Tuning from the matrix alone.** The matrix cold CPU gap (+8%) did not repeat in a same-session A/B. Run the baseline and the change in the same session, same load, in turn.

**Putting machine-specific bytes (mtime, ctime) into shared entries.** It breaks dedup and leaks timestamps.

### Scaling

| Concern | 1 machine | Team on a LAN | Large group |
|---------|-----------|---------------|-------------|
| Direct entries | one small entry per source file (about 10 to 200 KB, ESTIMATE) | shared by peers; two fetches per cold hit | `PeerLookup` must stop asking every peer (already an open item) |
| Put sync | lazy removes it | lazy removes it | n/a |
| Frozen peer | 1 s once per 30 s | same | adaptive deadline and breaker (4.5) |

## 8. Not measured, and how to close each gap

| Gap | Why it matters | How |
|-----|----------------|-----|
| Abseil | The 144 s of preprocessing and the cold CPU gap (1,790 s against 1,492 s, wall 563 s against 370 s) are from the matrix, not repeated (time budget) | Item 0: abseil cold and warm, server own CPU by `ps`, `sample`, quiet machine, in turn with stock sccache |
| Direct-mode eligibility of the fork | Rule K and the basedir-in-text rule can drop compiles that stock keeps | Count `no preprocessor cache:` lines per project in the first PR of item 2 (SQLite, abseil, clang2rust) |
| Linux fsync cost | Decides the default of 4.2 on Linux | `fsync` micro test and the cold SQLite step on an OrbStack machine |
| ccache path | Cold wall 59 s against 29.6 s (matrix) is unexplained; the sync is a hypothesis | Time the ccache cold step before and after item 1 |
| Direct mode prototype | The gain is taken from stock sccache and the matrix, not from our code | The first PR of item 2 should print the stock-vs-ours server CPU on SQLite |
| Real LAN peer | Loopback hides the RTT | Two machines, as in `scripts/measure/cmake-peer.sh` |
| Large Rust artifacts | Decides 4.3 and 4.6 | Build a real workspace (for example SliceFS) warm, record entry bytes, `get` times, extern hash time |
| Dep-info memo in a real rebuild | The Rust hit still runs `rustc` twice when the memo misses | Rebuild in the same target folder on a live server and read `generate_hash_key` |
| Quiet-machine cold CPU A/B | On SQLite the matrix gap did not repeat in one run; abseil was not run | Item 0 |

## 9. Method (to repeat)

All inside one sandbox folder with its own `HOME`, `XDG_*`, `SLICECACHE_STORE`, `SCCACHE_DIR`, empty `SCCACHE_CONF`, `SCCACHE_SERVER_PORT=47226`, `SCCACHE_IDLE_TIMEOUT=0`. The slicecache `sccache` always sets its own `SCCACHE_SERVER_UDS` from the store path. The sandbox folder was removed at the end, and so were the socket and lock files that the logs of these servers name in `/tmp/slicecache-<uid>` (that folder is shared; nothing else in it was touched). No change to `~/.local/share/slicecache`, `~/.cargo/config.toml`, shell profiles, the owner's ccache or sccache folders, or `clang2rust`.

- Build: `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo build --release -p slicecache -p slicecache-measure` (2 m 43 s). This rewrote the ignored `target/release` of the repo.
- Cold or warm build through the cache: server `SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 SCCACHE_LOG=debug SCCACHE_ERROR_LOG=<log> /usr/bin/time -l <sccache>`; then `/usr/bin/time -l make -C <builddir> -j4 CC="<sccache> cc" sqlite3d`; then `--show-stats` and `--stop-server`. For a hit run, delete `*.o` and build again.
- Own CPU of the server: `ps -o cputime= -p <server pid>` before `--stop-server` (no children). Total: `/usr/bin/time -l` of the server (with children).
- Per-step times: the lines `generate_hash_key took`, `Cache hit in`, `Cache miss in`, `Compiled in`, `Created cache artifact in`, `Cache write finished in` of the server log.
- Sampling: `sample <server pid> 10 -file <file>` four seconds into the cold build; read the "Sort by top of stack" part.
- Preprocessor and compiler alone: `/usr/bin/time -l cc <flags> -E|-c <file>`, five runs each.
- Peers: two servers on one Mac with a random group key in a private file, `SLICECACHE_MDNS=false`, B on `SLICECACHE_PEER_PORT=47301`, A with `SLICECACHE_PEERS=127.0.0.1:47301`. Check `slicecache stats` shows `connected 1` before the build. Frozen peer: `kill -STOP <B pid>`. Use a changed `-D` define to force misses on a warm store (not a name that SQLite already uses).
- Rust: generated workspace of 41 crates; `RUSTC_WRAPPER=<sccache> CARGO_INCREMENTAL=0 cargo build -j 4` with `RUSTUP_HOME` of the owner and `CARGO_HOME` in the sandbox; no-cache CPU from `RUSTC_WRAPPER` set to a script that runs `/usr/bin/time -l -a -o <file> rustc ...`. (`time -l` on `cargo` alone does not count the `rustc` children on this machine.)
- Stock reference: `sccache 0.21.0` (the stock binary of an earlier job, outside the repo), local disk cache, its own port, same builds.
- Caveats: load average 40 to 58 on 32 threads from other jobs; one run per row; wall times are inflated and noisy; CPU times from `time -l` are the better figure.

## Sources

- Code read: `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache-core/src/{engine,commit,fetch,peers}.rs`, `crates/slicecache-store-slicefs/src/lib.rs`, `crates/slicecache-index-redb/src/lib.rs`, `crates/slicecache/src/{sccache_main,daemon,config,late_cache,cpp_paths}.rs`, `third_party/sccache/src/{server.rs,cache/storage.rs,cache/cache_io.rs,compiler/compiler.rs,compiler/c.rs,compiler/preprocessor_cache.rs,compiler/rust.rs,compiler/linked.rs,util.rs,config.rs}`, SliceFS `chunk-store` (`engine.rs`) in the cargo git checkout, `redb-5.0.1/src/transactions.rs`.
- Project files: `.planning/PROJECT.md`, `docs/cpp.md`, `docs/measurements/matrix/c-cpp.md`.
- Measured this session: see sections 3 and 9. Raw logs were in the sandbox folder, now removed; the numbers above are the record.

---
*Architecture research for: slicecache v1.2 Speed*
*Researched: 2026-12-25*
