# Feature Research

**Domain:** speed of a build cache (hit path, miss path, peer path) for C/C++ and Rust, compared with stock ccache and stock sccache
**Milestone:** v1.2 Speed
**Researched:** 2026-12-25
**Confidence:** MEDIUM overall. The local numbers and the fork code are HIGH. Most outside gain figures are MEDIUM or LOW. The miss path and the peer path have no per-stage data, so those items are hypotheses.

## How to read this file

Evidence tags (the project scheme):

| Tag | Meaning | Max confidence |
|-----|---------|----------------|
| MEAS | Our own matrix rows in `docs/measurements/matrix/` and issue #92 | HIGH for what the row says. One run each, load 17 to 65, so noise is large (see "Noise") |
| SRC | Code read in this repository, in `third_party/sccache`, or in a clone (`buildcache`) | HIGH for what the code does today |
| DOC | Official page fetched (ccache manual and performance page, distcc man page, zstd README, Mozilla bug) | MEDIUM |
| SEARCH | Web search summary only | LOW |
| MEM | Training knowledge, or my own arithmetic, not checked | LOW |

The `classify-confidence` seam returns LOW for the `websearch` and `webfetch` providers, also with `--verified` (I ran both). The seam tier depends on the provider only. I override it to MEDIUM only when the number comes from an official page that I fetched and quoted. Each row says which tag it has. The `research-plan` and `research-store` seam was not used in this run.

Categories (the task definition):

- **Table stakes:** stock ccache and stock sccache do it at default settings. Users expect it.
- **Differentiator:** would make slicecache faster than both.
- **Anti-feature:** fast, but unsafe, or against project rules (share across folders and machines with relative paths, no patched binaries, a fault is a miss, every chunk is checked by hash).

## Baseline caps (read this first)

Every gain below is capped by what the matrix shows. Do not plan work on a stage that the data does not show.

| Path | What the data shows | Source |
|------|--------------------|--------|
| C/C++ hit, abseil warm | slicecache 273.3 s CPU = 144.0 s server + 129.3 s other. Stock sccache 134.5 s = 8.0 s server + 126.5 s other. Stock ccache 133.1 s. The gap is 138.8 s. The server part of the gap is 136.0 s (98%). | MEAS, HIGH |
| C/C++ hit, SQLite warm | slicecache 23.1 s = 9.8 + 13.3. Stock sccache 12.8 s = 1.2 + 11.6. The server part of the gap is 8.6 s of 10.3 s (83%). The non-server part is 1.7 s more (about 17 ms per compile; could be noise). | MEAS, HIGH |
| C/C++ hit, after direct mode | Stock sccache uses about 18 ms of server time per hit (8.0 s for 439 hits), and 12 ms on SQLite. All other hit techniques together compete for about 8 s of 134 s. | MEAS, HIGH |
| C/C++ floor | After direct mode, a build with all hits still costs about 127 s of "other" CPU on abseil. This is the build tool and the 359 test links (hypothesis, not split yet). This is the part that decides whether slicecache can be much faster than stock tools. | MEAS for the number; the split is a hypothesis |
| clang2rust warm (8 jobs, with tests) | slicecache 4,886 s CPU = 1,405 s server + 3,481 s outside the server (mostly the links of several hundred test programs). Stock ccache 3,886 s. The gap is 1,000 s. ccache got only 306 of 1,141 hits as direct hits. The other 835 ran its preprocessor, so ccache runs the preprocessor too. If the links cost the same in both arms, ccache spent about 405 s on its 1,141 compile steps, and slicecache's server spent 1,405 s (1.23 s per hit, with plain entries of about 16 MiB each). **So the preprocessor alone cannot explain the 1,000 s.** Direct mode skips the preprocessor for only a part of the compiles here. The rest of the gap is probably the read path for large entries (read, check, decode, build the zip bytes, write). This is an inference (MEDIUM), and it is the first thing to profile. | MEAS (`cmake-front.md` "With the tests", `clang2rust-macos.jsonl` run `night-mac`), HIGH for the numbers |
| Rust hit parity | Stock sccache with `SCCACHE_BASEDIRS`: 88 s of server time for 320 hits (275 ms per hit). slicecache: 188 s for 565 hits (333 ms per hit). Both arms had a fresh server for each build. So most of the Rust hit cost is in upstream's own flow (the dep-info run), not in the slicecache store. This supports HIT-D2 and HIT-D5 and not a store-side fix. | MEAS (`rust.md`), HIGH |
| Rust hit, SliceFS warm | 233 s = 45 s build + 188 s server for 565 hits (about 330 ms per hit). No stage split. See the parity row below. | MEAS, HIGH for the number; the cause is a hypothesis |
| Miss path | slicecache cold CPU is +13% (abseil), +8.6% (SQLite), +8% (Rust) over no cache. Stock tools: sccache +1% (SQLite), ccache +19% (SQLite), and both are below no cache on abseil (1,492 s and 1,419 s against 1,584 s). | MEAS |
| Peer path | Abseil on machine B: slicecache 158.7 s CPU, server 81.4 s. ccache + slicecache: 104.3 s CPU, server 17.0 s. 162.8 MiB received for 1,006.8 MiB of entries. No data shows that fetch speed is the bottleneck. | MEAS, HIGH |

**Noise.** Stock ccache and stock sccache cold builds are 6% to 10% cheaper than no cache on abseil. That cannot be true. So the noise is at least plus or minus 10% of CPU on a full build. The cold overhead of slicecache (8% to 13%) cannot be told from noise with this method. A per-stage profile and a one-file micro-benchmark are the first requirement for the miss path, the Rust hit path and the peer path.

## Feature Landscape

Rating columns: **Saves** (what is saved), **Gain** (typical gain and its source), **Cx/Risk** (complexity and risk for slicecache), **Depends on** (existing slicecache parts).

### Table Stakes (stock ccache and sccache do it; users expect it)

#### HIT path

| ID | Technique | Saves | Gain and source | Cx/Risk | Depends on |
|----|-----------|-------|-----------------|---------|------------|
| HIT-T1 | **Direct mode** (preprocessor cache): hash the source and the include files, look up a manifest, skip the preprocessor. ccache: on by default. sccache 0.21: on by default for a local disk cache. | Preprocessor run | ccache 4.14.4 hit time: 84.96 ms to 2.97 ms (`depfile.cpp`), 38.70 ms to 2.22 ms (`includes.cpp`) [DOC, MEDIUM]. buildcache, LLVM build, 2021, against ccache 3.7.7: warm 1 m 38.7 s with preprocessor mode, 32.0 s with direct mode, ccache 36.0 s [SRC of `doc/benchmarks.md`, MEDIUM, old]. Mozilla bug 1863497: wall 69.4 s to 30.5 s with `SCCACHE_DIRECT=true`, but user CPU stayed 276 s against 272 s, so quote it as wall time only [DOC, MEDIUM]. Ours: abseil server 144.0 s to 8.0 s in stock sccache, folder step 181.3 s to 7.5 s, 439 of 439 hits [MEAS, HIGH]. Cap: about 136 s of 273 s on abseil. | **MEDIUM.** The fork already has the engine (`preprocessor_cache.rs`: tree-root re-rooting of includes, `ValidFor`, digest memo, time-macro rule, rule K guard `fcdfbf70`). What is missing is wiring: `impl PreprocessorCacheStorage for SccacheStorage {}` is empty, and its default config has the mode off (`use_preprocessor_cache_mode: false`). Risks are in "Direct mode risks for slicecache" below. | `crates/slicecache-sccache/src/lib.rs`, `Cache` trait and a new `Namespace`, `Engine::put` and `commit.rs`, fork `preprocessor_cache.rs` and `compiler/c.rs`, issue #92 (CPP-06) |
| HIT-T2 | **Stat-keyed file digest memo** (ccache `inode_cache`; fork `FILE_DIGESTS`): hash a header once, and trust the stat of an old, settled file after that. | Hashing, IO | ccache 4.10 notes: "speeds up ccache a lot when many headers are included, both for cache hits and cache misses". No number given [DOC, MEDIUM]. The ccache performance page has no number for it. Gain is part of HIT-T1. | **Exists in the fork** (in memory, server life; racy-time rule `is_settled`). Keep it. Extend it to Rust (HIT-D2). | fork `preprocessor_cache.rs` `digest_cache` |
| HIT-T3 | **Racy-timestamp rule**: do not trust a stat when mtime or ctime is as new as the lookup. ccache, git index, fork. | Wrong hits (safety, not speed) | ccache manual "Handling of newly created source files" [DOC]. Same rule as the git index stat cache and Turborepo (`gix-index`, racy entries re-hashed) [SEARCH, LOW]. | Exists. A header that CMake generates during the build is "too new" for ccache direct mode. This may be one reason for 306 of 1,141 direct hits on clang2rust (hypothesis, find out). | fork `is_settled` |
| HIT-T4 | **Fast decode of stored entries**: ccache zstd level 1 by default. SliceFS: zstd per chunk. | Decompression | zstd 1.5.7 level 1: 510 MB/s compress, 1,550 MB/s decompress [DOC, MEDIUM]. Abseil entries: 1,006.8 MiB. At that rate decode is about 0.7 s of 273 s (my estimate, MEM). Not a bottleneck. | Exists. Do not tune it. | `slicecache-store-slicefs` |
| HIT-T5 | **Plain entries, no recompression** (SCC-02). | Decompression, chunk dedup | Done in v1.0. | Exists | `SccacheStorage::plain_entries` |
| HIT-T6 | **Cheap process start per compile**: `posix_spawn`, fewer IPC syscalls (ccache 4.10, 4.11, 4.14). | Process spawn, IPC | ccache release notes, no number [DOC, MEDIUM]. Ours: non-server CPU on abseil 129.3 s against 126.5 s for stock sccache (6 ms per compile); on SQLite 13.3 s against 11.6 s (17 ms per compile) [MEAS]. | Parity on abseil, maybe not on SQLite. After direct mode, 6 to 17 ms per compile is of the same size as the 12 to 18 ms server time of a stock hit. Profile the client path (`cpp_paths.rs` root search by walking up to `.git`, `compiler_version.rs` state file read). | `crates/slicecache/src/cpp_paths.rs`, `compiler_version.rs`, `sccache_main.rs` |

#### MISS path

| ID | Technique | Saves | Gain and source | Cx/Risk | Depends on |
|----|-----------|-------|-----------------|---------|------------|
| MISS-T1 | **One preprocessor run on a miss**: sccache compiles the preprocessed text (`-fdirectives-only` or `-frewrite-includes` when safe). | Second preprocessor run | ccache: with direct mode off, a miss already costs +6.4% (`depfile.cpp`) and +18.7% (`includes.cpp`) over no cache. Direct mode on makes it +7.2% and +21.8%. So direct mode adds only 0.8 and 3.1 points; most of the miss cost is the preprocessor run and the store of the result [DOC, MEDIUM]. | Exists in the fork [SRC `gcc.rs`]. Direct mode adds to it: hash all includes and write a manifest. Keep that cost small (MISS-D3). | fork `compiler/gcc.rs` |
| MISS-T2 | **Group commit of puts**: puts share one sync. | fsync | `commit.rs`: "A sync takes about 100 ms", so puts that arrive together share one. | Exists. Does not remove the wait (MISS-D1). | `slicecache-core/src/commit.rs` |

#### PEER path

| ID | Technique | Saves | Gain and source | Cx/Risk | Depends on |
|----|-----------|-------|-----------------|---------|------------|
| PEER-T1 | **Send only the chunks the machine lacks**, each checked by BLAKE3. | Network | 162.8 MiB received for 1,006.8 MiB of entries (0.16) on abseil, 227 MB for 1,474 MB on Rust, 0 bad chunks [MEAS, HIGH]. No stock ccache or sccache does this. | Exists (v1.0). | `slicecache-net-libp2p`, `fetch.rs` |
| PEER-T2 | **Ask all peers at once, first answer wins, a failed peer rests 30 s.** | Waiting on a slow peer | `FIND_WAIT` 1 s, `REST` 30 s [SRC `fetch.rs`]. | Exists. `COPY_WAIT` (30 s) is one deadline for the whole get (known gap NET-06). | `fetch.rs` |

### Differentiators (would make slicecache faster than both)

#### HIT path

| ID | Technique | Saves | Gain and source | Cx/Risk | Depends on |
|----|-----------|-------|-----------------|---------|------------|
| HIT-D1 | **Cache C/C++ link steps** (static libraries and test programs) through a linker launcher, as the fork already does for Rust links. | Linker run | Unknown until the "other" 127 s of abseil is split (hypothesis: most of it is the 359 test links and archive steps). Ours for Rust: warm 233 s against 1,214 s for plain sccache, because 245 links come from the cache [MEAS, HIGH]. Neither stock ccache nor stock sccache caches C/C++ links. | **HIGH.** Needs the full list of files the linker read (`linked.rs` does this for Rust, macOS only today, SCC-06 gap on Linux). CMake has linker launcher variables (`CMAKE_<LANG>_LINKER_LAUNCHER`, CMake 3.21 or later, MEM, LOW; check). Risk: a missed input file gives a wrong program. Entries are large (linked programs), so peer cost grows. **Decide only after the `.ninja_log` split.** | fork `compiler/linked.rs`, `SccacheStorage`, `setup` (launcher variable) |
| HIT-D2 | **Persistent dep-info memo for Rust**: keep what `rustc --emit=dep-info` and `--print file-names` found, in the store, so a new server does not run rustc again for a crate whose files did not change. | rustc run (parse and expand the whole crate) | sccache commit `c72ff6c8` (in the fork): the run "was most of the work of a Rust cache hit". Its numbers: all-hits debug build of sccache, 332 crates, server CPU 26.3 s to 4.1 s, wall 5.7 s to 3.9 s [SRC commit message, author's own, MEDIUM]. That memo lives in server memory only ("Entries live for the life of the server; nothing is written to the cache") and is `REMEMBERED_DEP_INFO` (a process-wide map). Ours: Rust warm server 188 s for 565 hits (330 ms per hit) with a fresh server for each build [MEAS]. Stock sccache with a fresh server shows 275 ms per hit, so the dep-info run (not the store) is the likely main cost; hypothesis, no stage split yet. | **MEDIUM to HIGH.** Its key holds the working folder and the whole environment (except jobserver variables), so a second folder or a new shell can miss. A cross-folder version needs re-rooting like the C manifest. It must stay a miss if a proc macro reads a file that dep-info does not list (the memo only checks listed files and env-deps). **Cheapest first step: keep the server alive** (`SCCACHE_IDLE_TIMEOUT`) and measure with a warm server; stock sccache gets the same benefit, so compare equal. | fork `compiler/rust.rs` (`remember_dep_info`), `SccacheStorage`, `Cache` namespace, `Engine` |
| HIT-D3 | **Stat-keyed digest memo for Rust inputs** (source files, extern rlibs) that survives a server restart. | Hashing, IO | No number found. Extern rlibs are large, and sccache hashes them for each compile [MEM, LOW]. Check in the profile. | MEDIUM. A persistent memo needs a file or redb table; an `ino`-keyed memo is wrong on copied trees (key by path + size + mtime + ctime + ino as git does). | fork `rust.rs` `hash_all`, redb index |
| HIT-D4 | **Write-out of hit objects by clone** (reflink or `clonefile`). | Copy of the object bytes | ccache: "file_clone is completely safe to use", but "Files stored by cloning cannot be compressed", it is off by default, and "disabled when remote_storage is set" [DOC, MEDIUM]. Evidence of gain is thin: one 2014 Btrfs patch was slower (SEARCH, LOW); FAST '20 paper measured a 3x to 4x read slowdown on XFS and ZFS after many reflink copies (SEARCH, LOW). My estimate: abseil writes about 1 GB in a build of 273 s, so under 1 s (MEM). Rust writes about 3.8 GB. | **HIGH for a small gain.** The store has chunks with zstd, so there is no plain file to clone. A new part is needed: a "materialized copy" folder that holds plain objects, with its own eviction. It costs extra disk (the entry twice) and defeats store-once for those entries. Only APFS, XFS reflink, Btrfs. **Defer.** Revisit for very large linked programs (clang2rust) if the profile shows write-out time. | `EvictionPolicy`, `ChunkStore`, a new materialize trait |
| HIT-D5 | **Keep the server alive and keep memos hot** (idle timeout longer than 10 min; save memos on stop). | Cold start of a server, memos | Not measured. The matrix starts a fresh server for each build, so it measures the memos cold for both slicecache and stock sccache. | LOW. Only the way of measuring changes. | `daemon.rs`, sccache idle timeout |

| HIT-D6 | **Fast read path for large entries**: read the chunks of an entry in batches (not one blocking call for each chunk), check each chunk once, build the bytes for sccache without an extra copy. | Store read, decode, copy | clang2rust warm: server 1,405 s for 1,141 hits (1.23 s per hit) with plain entries of about 16 MiB (17,974 MiB for 1,141 entries). ccache did the same job in about 405 s if the links cost the same in both arms (inference). Abseil entries are about 2.3 MB and cost about 0.33 s per hit including the preprocessor. At zstd speed (1,550 MB/s) a 16 MiB decode is about 10 ms, so the rest must be IO, checks and copies, or per-chunk overhead (16 MiB is about 2,000 chunks of 8 KiB) [MEAS + MEM arithmetic, MEDIUM to LOW]. `load` in `SccacheStorage` reads all pieces into one `BytesMut` and then the zip is parsed, so each entry is copied more than once [SRC, HIGH]. | **MEDIUM.** Profile first. Likely fixes are inside `Engine::find`, `open_checked` and the reader (batching, one `spawn_blocking` for the whole entry, keep the verified bytes). Risk: low if the chunk hash check stays (ANTI-9). | `engine.rs` `find`, `slicecache-store-slicefs`, `SccacheStorage::load` |

#### MISS path

| ID | Technique | Saves | Gain and source | Cx/Risk | Depends on |
|----|-----------|-------|-----------------|---------|------------|
| MISS-D1 | **Write-behind put**: answer the compiler as soon as the compile is done, and finish the put after that. | Wall time per miss (the wait for the sync) | The server waits: `cache_write.await` at `server.rs:1824` comes before `Ok(res)`, and the put waits for the group sync of about 100 ms plus `COMMIT_WAIT` 10 ms [SRC, HIGH]. So each miss holds its job slot about 110 ms, shared between puts that arrive together. No CPU is saved, only wall. Consistent with SQLite cold wall 31.8 s against 27.1 s for stock sccache (+46 ms per miss), but that row is noisy [MEAS, LOW as proof]. Small crates and small C files gain most (compile time near 0.1 to 1 s). | **LOW to MEDIUM.** Safe: the index entry is written only after the sync, so a lost put is a later miss (the project rule). Needs: read-your-writes for puts in flight (else two jobs compile the same key twice), a flush when the server stops, and a count of lost puts in stats. May belong in `SccacheStorage::put` (spawn) or in the fork. The sync cost on Linux is lower than on macOS (MEM, check). | fork `server.rs`, `SccacheStorage::save`, `commit.rs`, `engine.rs` |
| MISS-D2 | **Per-stage profile of a miss** (not a feature; it is the first task). Stages: client start, root search, compiler check, key (preprocess), include hashing, compile, zip build, chunk, zstd, BLAKE3, sync, index write, manifest write. | Finds the real cost | The matrix cannot find it (see "Noise"). | LOW. | `tracing` spans, `slicecache-measure` |
| MISS-D3 | **Cheap manifest write after a miss**: hash includes with the digest memo, and write one manifest entry through the group commit. | Include hashing, extra sync | In ccache, direct mode adds 0.8 to 3.1 points to the miss cost (6.4% to 7.2%, 18.7% to 21.8%) [DOC]. sccache direct mode must hash every include after a miss. | LOW if the digest memo is warm (the preprocessor just read those files). Write-behind (MISS-D1) hides the sync. | HIT-T1, MISS-D1 |
| MISS-D4 | **Guard the peer lookups of direct mode on a miss.** Today a local miss calls `get_from_peers`. Direct mode adds a manifest lookup before the object lookup, so a true miss can pay two peer lookups, and a silent peer costs up to `FIND_WAIT` (1 s) for each. | Waiting on peers | `fetch.rs` [SRC, HIGH]. In ccache direct mode adds a small amount to a miss (0.8 to 3.1 points) [DOC]; the second peer lookup is our own added cost. | LOW. First release: manifests are local only (no peer lookup). Then add manifest lookup to peers with one combined request. | `fetch.rs`, `PeerLookup` |
| MISS-D5 | **Lazy network start**: do not start libp2p listen and mDNS before the first lookup that needs it. | Server start (first compile) | Not measured. Startup time of the server (store open, peers) is inside every "cold" row, because the server starts again for each build. Hypothesis. | LOW to MEDIUM. Read the daemon start first. | `daemon.rs`, `slicecache-net-libp2p` |

#### PEER path

| ID | Technique | Saves | Gain and source | Cx/Risk | Depends on |
|----|-----------|-------|-----------------|---------|------------|
| PEER-D1 | **Share direct-mode manifests with peers**, so a machine with an empty store skips the preprocessor on its first build. | Preprocessor run on machine B | Abseil on B: server 81.4 s with slicecache against 17.0 s for ccache + slicecache (ccache sends its manifests through the remote store); CPU 158.7 s against 104.3 s; wall 45.3 s against 40.8 s [MEAS, HIGH for the numbers; the cause is an inference]. | **MEDIUM to HIGH.** A manifest is a mutable list of results (sccache keeps at most 100 per manifest), so two machines that write the same manifest lose one update (a miss, safe, but it hurts hits). Choose a merge on write (union) or one immutable entry for each result. Include entries hold `mtime` and `ctime` that mean nothing on a peer, so B must compare content digests (safe, slower for the first hit; the memo helps after that). `ValidFor::Tree` pins a result with includes under another basedir (`SLICECACHE_EXTRA_ROOTS`) to one tree, so it never shares. Trust: any holder of the group key can write a manifest (TRUST-01 is still open). A wrong manifest cannot give a wrong object, because B checks the include digests and each chunk by hash. | HIT-T1, PEER-T1, `PeerLookup`, `Transport`, v2 trust work |
| PEER-D2 | **Serve the hit before the local commit finishes** (write-behind for a copy from a peer). | Wall per peer hit | `copy_from_any` calls `commit_blob` (waits for the group sync, about 100 ms) and then `find` reads the entry again from the store [SRC `fetch.rs`, `engine.rs`, HIGH]. So each peer hit pays at least one sync and one re-read. Gain about 100 ms of wall per peer hit, shared between hits that arrive together (estimate from the sync time). | LOW to MEDIUM. Hand the received bytes to the caller, commit in the background. A hit that is not yet committed may be fetched twice by a parallel job (acceptable). | `fetch.rs`, `commit.rs` |
| PEER-D3 | **Find and first chunks in one answer** for small entries (inline small data). | One round trip per entry | The wire has `Find` then `Fetch` (answers up to 1 MiB) [SRC `wire.rs`]. REAPI and BuildBuddy return small blobs in one response [SEARCH, LOW]. On a LAN one round trip is under 1 ms, so the gain is small. On a WAN with 50 ms it is about 50 ms per entry. | LOW to MEDIUM. Wire version change (`/slicecache/peer/1`). | `wire.rs`, `node.rs` |
| PEER-D4 | **Prefetch for a project**: machine B asks A for the entries that A's last build of the same commit used, and fetches them in the background while the build runs. | Round trips and sync wait, hidden behind the build | Tuist says detached key queries finish sooner for a distant cache [DOC-like, SEARCH, LOW]. No number. The abseil peer row shows no transfer bottleneck (the two machines and loads differ from the Mac rows, so the rows cannot be compared). The gain is for slow or distant links. | MEDIUM to HIGH. Needs a "build set" idea (a list of keys per project root and commit), and a privacy decision (what a peer learns). | `PeerLookup`, `Engine`, `EvictionPolicy` |
| PEER-D5 | **Send stored chunks as they are** (no decode on the sender and no second zstd pass). | CPU on both machines | The answer is zstd level 1 over the whole answer [SRC `wire.rs`]. It is not verified whether the sender decodes each chunk first. Check before you plan. | MEDIUM. Couples the wire to the store's compression. | `wire.rs`, `slicecache-store-slicefs` |
| PEER-D6 | **Fetch chunks of a large entry from several peers at once.** | Network time for large linked programs | No data. Rust peer: 227 MB moved in a 169 s build. | HIGH. Only after PEER-D2 and a profile show that transfer time matters. | `fetch.rs` |

### Anti-Features (fast, but unsafe or against project rules)

| ID | Technique | Who does it | Why requested | Why not for slicecache | What to do instead |
|----|-----------|-------------|---------------|------------------------|--------------------|
| ANTI-1 | **Trust stat only** (`file_stat_matches`, sloppiness `include_file_mtime`/`include_file_ctime`) | ccache, sccache option | Skips hashing | A header that changes with the same size and mtime gives a wrong hit. mtime and ctime are not the same on two machines, so a manifest from a peer cannot use them. The owner's own ccache config sets `include_file_ctime, include_file_mtime` (matrix), but that is a user choice, not our default. | Content digest with the memo (HIT-T2). Use stat only to skip a re-hash of a settled file. |
| ANTI-2 | **Do not hash system headers** (`system_headers` sloppiness, `skip_system_headers`, zccache `--fast`) | ccache, sccache, zccache | Fewer files to hash | After an SDK or compiler header update on one machine, the other machine gets a wrong hit. This breaks the rule "same bytes, checked by hash". `docs/cpp.md` says machines that share need the same toolchain, and the key must hold it. | Hash them (cheap with the memo). |
| ANTI-3 | **Ignore `__DATE__`, `__TIME__`** (`time_macros`, `ignore_time_macros`) | Chromium docs, ccache | More direct hits | A wrong object (an old date inside). The fork already turns direct mode off for a file with time macros. | Keep the fork rule. |
| ANTI-4 | **Ignore paths and line numbers in debug info** (buildcache `DEFAULT` and `SLOPPY` accuracy), **`hash_dir` off without a prefix map** | buildcache, ccache | More hits across folders | The object can hold the path of another folder. `docs/cpp.md` already warns. Project rule: identical builds come from relative paths, not from patched output. | `-ffile-prefix-map` and basedirs (done in v1.1). |
| ANTI-5 | **Hard links to the cache** | ccache, buildcache (off by default) | No copy | "Do not enable this option unless you are aware of these caveats": shared inode and mtime, objects become read-only, and a tool that writes in place (strip, a linker) can damage the cache copy [DOC, MEDIUM]. Also no compression. It cannot work with chunks. | Clone only (HIT-D4), and only after a profile. |
| ANTI-6 | **Compiler CAS and include-tree caching** (Apple clang `-fdepscan`, `-fcas-*`, Xcode 26 compilation caching) | Apple's LLVM fork, Xcode | Skip the preprocessor, key on a CAS tree | Needs one compiler family and flags that stock GCC and stock Clang do not take (whether upstream Clang has them was not verified, LOW). It is a compiler change, and the project wants the hooks that tools already have. The RFC reports `-fdepscan` costs 1% to 2% on a clean build with an empty CAS [SEARCH, LOW]. Vendor reports for Xcode 26 say 19% to 55% shorter clean builds, and one independent test found a slowdown [SEARCH, LOW]. Swift sharing across machines broke on absolute paths (bridging header) [SEARCH, LOW]. | Direct mode gives the same skip with stock compilers. Learn from the idea: key on resolved inputs, and use a prefix map for paths. |
| ANTI-7 | **Include server with static macro analysis** (distcc pump mode) | distcc | Fewer preprocessor runs | Its man page: it can "break builds ... or worse, get wrong results without warning", "reverts to plain distcc mode" for absolute includes, and fails on complex computed includes [DOC, MEDIUM]. Speed claims are 1.5x to 3.2x for distributed builds (distcc.org table) [SEARCH, LOW], which is not our problem. | Record the files that the real preprocessor read (direct mode manifest). It is exact for that run. |
| ANTI-8 | **File-system watcher to skip stat and hash** (watchman, git fsmonitor, zccache `notify`) | git, zccache, Nx daemon | No stat at all | A stat of a few hundred headers costs milliseconds. A missed event gives a wrong hit (FSEvents and inotify drop events and have limits). GitHub's numbers (status under 1 s on 400K files) are for a different problem [SEARCH, LOW]. zccache says about 170 ms for sccache against about 1 ms for itself per hit, but that is the project's own claim and our stock sccache hit costs about 18 ms of server time [SEARCH + MEAS]. | Stat plus content digest (HIT-T2). Revisit only if the profile shows stat time. |
| ANTI-9 | **Skip the chunk hash check on a peer copy, or answer before the check** | any speed hack | Less CPU | Breaks NET-07 (every chunk checked by hash). | Keep the check. |

### Rejected, low gain or no fit (not unsafe, not against a rule)

| ID | Technique | Who does it | Why requested | Why not for slicecache | What to do instead |
|----|-----------|-------------|---------------|------------------------|--------------------|
| REJ-1 | **Multithreaded or memory-mapped BLAKE3** | `b3sum`, BLAKE3 crate | Faster hashing | Our hashed items are small: chunks of 4/8/32 KiB, entries of about 0.4 MB to 7 MB, source files of a few KiB. The `blake3` crate itself skips mmap for files under 16 KiB (SEARCH, LOW). `rayon` threads compete with `-j N` compiles. A file that shrinks during a map can raise SIGBUS (MEM). Hashing is not a measured cost. | Plain single-thread `blake3` (already used). |
| REJ-2 | **Depend mode** (`depend_mode`; off by default in ccache) | ccache, buildcache | No preprocessor on a miss | ccache miss cost +1.0% and +4.0%, against +7.2% and +21.8% for direct mode on, and +6.4% and +18.7% for direct mode off; hits equal to direct mode (2.2 to 3.0 ms) [DOC, MEDIUM]. But "the cache hit rate will likely be lower", because there is no preprocessor fallback. Our miss already preprocesses once (MISS-T1). A machine with an empty store could not hit by the preprocessor key. | Keep the preprocessor fallback. |
| REJ-3 | **Switch to `SCCACHE_CLIENT_SIDE` mode** | sccache 0.21 ("expected to become the only supported configuration") | Compile logic runs in each client process | The file digest memo and the Rust dep-info memo are process-wide in the server. In client mode each short process starts with a cold memo (my reading of the code and of `docs/Architecture.md`, SRC, MEDIUM). `StorageGetPath` (read straight from disk) does not fit a chunk store. | Stay server-side for now. **Risk:** upstream says server mode may be removed later (`docs/Configuration.md`: client-side mode is "expected to become the only supported configuration"). Then the in-memory memos must move into the store or a file. Re-check at each sccache bump. |
| REJ-4 | **`clang-scan-deps`** (stock LLVM) as a faster scan for the include list | Apple, Clang modules | Scan only, no preprocess | The 2018 RFC claims up to 10x faster scanning than a full preprocessor for non-module builds; the 2019 LLVM talk reports 5% to 15% better build time on an 18-core iMac Pro [SEARCH, LOW]. It lists the files, but our key needs the preprocessed text (or, in direct mode, the list from the real run). Run on a hit, it adds a second scan; run on a miss, it adds a step. The output is not the key. | Direct mode gives the skip with no new tool. Keep as an idea only if the preprocessor fallback is proven to dominate after direct mode. |

### Not slicecache's job (project settings that help every cache)

Unity or jumbo builds, precompiled headers with `-fno-pch-timestamp` and ccache `pch_defines`/`time_macros` (Chromium and ccache docs [DOC]), and relative paths in CMake (`docs/cpp-relocatable-paths.md`). Put them in documentation. One open question: do compiles that use a precompiled header get cached at all in the fork? Check on clang2rust, because it may explain the 306 of 1,141 direct hits that ccache got.

## Direct mode risks for slicecache

These risks belong to HIT-T1 and decide its complexity. All are from code that I read, except where marked.

1. **Wiring.** The IPC messages `StorageGetPreprocessorEntry` and `StoragePutPreprocessorEntry` exist in the fork. `SccacheStorage` must map them to a new `Namespace` of the `Cache` trait. The handshake config must turn the mode on. Both are in `crates/slicecache-sccache/src/lib.rs`.
2. **The manifest is a mutable entry.** sccache reads the entry, adds a result, and writes it again. In a store whose put waits for a sync of about 100 ms and that has peers, two writers lose one update. Safe (a miss), but it can hurt hit rate. The entry is small, so rewrite cost is small.
3. **Peer lookups on a true miss** (MISS-D4).
4. **`ValidFor::Tree`.** A result whose includes lie under another basedir is pinned to one tree root. With `SLICECACHE_EXTRA_ROOTS` this can stop sharing across folders for those compiles. Measure the share rate on abseil (googletest is outside the root).
5. **mtime and ctime in include entries** are local facts. On a peer they do not match, so the check falls back to content digests.
6. **The key.** `preprocessor_cache_entry_hash_key` strips basedirs from the input path and the arguments, and the config has `hash_working_directory: true` by default. Check how the working folder enters the key in the fork, or a second folder will miss (stock sccache got 439 of 439 in the folder step with `SCCACHE_BASEDIRS`, so it can work).
7. **Rule K.** A compile whose defines go into the object key as written must skip direct mode (`fcdfbf70`). Count how many compiles of clang2rust skip it.
8. **Eviction.** Manifests are tiny and are used often. Make sure the `EvictionPolicy` does not remove them first or last for the wrong reason.
9. **Direct hit rate may be low, and ccache's reason is a correctness rule.** ccache got 306 of 1,141 direct hits on clang2rust (32 of 377 in the earlier run without tests). `cmake-front.md` (line 407) gives the cause from a ccache log of 10 compiles: ccache logs `Found #embed in` a clang header of LLVM 22, and then turns direct mode off for that compile. So the cap on clang2rust is low and the preprocessor fallback must stay as cheap as it is.
10. **`#embed` is a possible wrong hit in the fork.** A grep of `third_party/sccache/src/compiler/` finds no rule for `#embed` or `__has_embed` (only the `--embed-dir` flag, which is `TooHard`) [SRC, negative search, MEDIUM]. sccache learns the include files from the preprocessor output. A file that `#embed` reads may not be in that list, so a change in it could give a wrong direct hit. Add a rule like the ccache one (no direct mode when the source or a header uses `#embed`) and a test. This may also be an upstream bug to report.

## Map to the v1.2 target features

| Target feature (PROJECT.md) | Items | Verdict |
|-----------------------------|-------|---------|
| C/C++ hit without the preprocessor, keeps sharing across folders and peers (CPP-06, #92) | HIT-T1, MISS-D4, PEER-D1, risks 1 to 10 | **Conflict.** #92 says "a manifest entry from a peer must work in another folder". The plan above puts PEER-D1 after local direct mode, to prove the hit rate first. Decide: either ship local manifests first (and accept that #92's peer line is a second step), or build PEER-D1 in the same phase. My advice: same milestone, second phase. Manifests keyed with basedirs already work across folders on one machine (stock sccache: 439 of 439). |
| Lower cost on each hit and miss: fewer round trips, less hashing, compression and chunking | HIT-T2, HIT-T4, HIT-T6, HIT-D6, MISS-D1, MISS-D2, ANTI-9, REJ-1 | Round trips to the daemon: the sccache client makes one request for each compile already, parity with stock (MEAS). Hashing, zstd and chunking are not measured costs (arithmetic only); do not tune them before the profile. The real candidates are the sync wait (MISS-D1) and the large-entry read path (HIT-D6). |
| Faster ways to write output files (clone or hard link instead of copy) | HIT-D4, ANTI-5 | **Conflict.** The target says "clone or hard link". Research rejects hard links (ANTI-5) and defers clone (HIT-D4: no plain file to clone, extra disk, gain under about 1 s on abseil by estimate). Ask the owner to confirm the change of scope. Revisit clone for very large linked programs if the profile shows write time. |
| Less cost on a cold build | MISS-D1, MISS-D3, MISS-D4, MISS-D5, MISS-T1, MISS-D2 | The overhead is not resolved by the matrix (noise of 10% or more). First a micro-benchmark and a profile. Write-behind is the one measured wait (about 110 ms per miss, shared). |
| Faster fetches from peers | PEER-D2, PEER-D3, PEER-D1, PEER-D4 to D6 | No data shows a transfer bottleneck. The measured costs are the preprocessor on machine B (PEER-D1) and the commit sync before a peer hit (PEER-D2). |
| Repeatable speed matrix against stock ccache and sccache at default settings | "What a good speed measurement must report" | Use the micro-benchmark method and the `.ninja_log` split. Report fresh and warm server state. |

## Coverage of the research list

Researched with sources: ccache, sccache (fork code), buildcache (clone), zccache (self-reported), clang CAS and `-fdepscan`, Xcode 26 compilation caching, `clang-scan-deps`, distcc pump mode, Go build cache, Turborepo, git index and fsmonitor, Bazel digest xattr and zstd and `FindMissingBlobs`, BLAKE3 mmap, Chromium ccache page. **Little or no result:** Nx hashing (no source found), NativeLink and bazel-remote internals (not read), icecream (not researched; it preprocesses locally like our path, so it adds nothing for a cache), BuildBuddy beyond one vendor page, Firefox build tips beyond the Mozilla bug. The buildcache Lua wrappers (`get_input_files`, `get_relevant_direct_mode_arguments`) are an extension point for other tools, not a speed item.

## Feature Dependencies

```
Per-stage profile + micro-benchmark (MISS-D2, measurement)
    └──guides──> every item below

HIT-T1 direct mode, local manifests
    ├──requires──> SccacheStorage preprocessor methods + new Namespace
    ├──enhances──> HIT-T2 digest memo (already in the fork)
    ├──requires──> MISS-D4 (no peer lookup for manifests in the first release)
    └──enables──> PEER-D1 manifests over peers
                      └──requires──> manifest merge rule + include check by content digest

MISS-D1 write-behind put ──enhances──> MISS-D3 manifest write
MISS-D1 write-behind put ──same idea as──> PEER-D2 serve before commit
         (both need read-your-writes for puts in flight and a flush on stop)

HIT-D2 Rust dep-info memo, persistent
    ├──requires──> a server that lives longer (HIT-D5), or a store namespace
    └──conflicts──> SCCACHE_CLIENT_SIDE mode (REJ-3)

HIT-D1 C/C++ link cache
    └──requires──> linked.rs on Linux (SCC-06 gap) + the "other 127 s" split

HIT-D4 clone ──requires──> materialized copy part ──conflicts──> store-once, ANTI-5 hard link
```

### Dependency Notes

- **PEER-D1 requires HIT-T1:** a peer manifest is useless until the local path reads manifests.
- **MISS-D1 and PEER-D2 share one change:** the engine must accept "answered, not yet durable" for a put and for a copy. Design them together.
- **HIT-D2 conflicts with REJ-3:** the memo is process-wide in the server.
- **HIT-D4 conflicts with store-once:** a plain copy of a hot entry is a second copy of its data.

## MVP Definition

### Launch With (v1.2 core)

- [ ] **Measurement protocol and per-stage profile** (see below). It comes first because the matrix cannot resolve the miss path, the Rust hit path or the peer path. Include "explain the clang2rust gap" (1.23 s of server time per hit; plain entries of about 16 MiB) as a named profile item.
- [ ] **HIT-T1 direct mode with local manifests** (CPP-06, #92). Caps at about 136 s of 273 s on abseil. On clang2rust the cap is much lower and unknown: ccache's direct mode skipped the preprocessor for only 306 of 1,141 hits there.
- [ ] **MISS-D1 write-behind put**, with MISS-D4 (no peer lookup for manifests yet). Small, safe, and it removes a measured wait.
- [ ] **HIT-D5 measurement with a warm server**, and the Rust profile that shows whether the dep-info run dominates the 188 s.

### Add After Validation (v1.2 or v1.3)

- [ ] **PEER-D2 serve before commit** — after MISS-D1 proves the pattern.
- [ ] **PEER-D1 peer manifests** — after local direct mode shows its real hit rate.
- [ ] **HIT-D2 persistent Rust dep-info memo** — if the profile shows that the dep-info run dominates.
- [ ] **HIT-D1 C/C++ link cache** — only if the `.ninja_log` split shows that links are most of the 127 s.
- [ ] **MISS-D5 lazy network start** — if the server start shows in the profile.

### Future Consideration

- [ ] PEER-D3, PEER-D4, PEER-D5, PEER-D6: no data shows that transfer is the bottleneck.
- [ ] HIT-D4 clone write-out: small gain, a new part, extra disk.

## Feature Prioritization Matrix

| Feature | User Value | Implementation Cost | Priority |
|---------|------------|---------------------|----------|
| Measurement protocol + per-stage profile | HIGH | LOW | P1 |
| HIT-T1 direct mode, local | HIGH | MEDIUM | P1 |
| MISS-D1 write-behind put | MEDIUM | LOW to MEDIUM | P1 |
| MISS-D4 guard peer lookups for manifests | MEDIUM | LOW | P1 (with HIT-T1) |
| HIT-T6 client path trim | MEDIUM | LOW | P2 (after direct mode, it is as big as the server part) |
| PEER-D2 serve before commit | MEDIUM | LOW to MEDIUM | P2 |
| PEER-D1 peer manifests | HIGH for a new machine | MEDIUM to HIGH | P2 |
| HIT-D2 Rust dep-info persistence | HIGH if the hypothesis holds | MEDIUM to HIGH | P2 (profile first) |
| HIT-D1 C/C++ link cache | HIGH if the hypothesis holds | HIGH | P2 (split first) |
| HIT-D3 Rust digest memo | LOW to MEDIUM | MEDIUM | P3 |
| MISS-D5 lazy network start | LOW | LOW to MEDIUM | P3 |
| PEER-D3, D4, D5, D6 | LOW to MEDIUM | MEDIUM to HIGH | P3 |
| HIT-D4 clone | LOW | HIGH | P3 |

**Priority key:** P1 = must have in v1.2. P2 = should have, depends on a profile result. P3 = later.

## Competitor Feature Analysis

| Feature | ccache | sccache (stock) | buildcache | Others | Our approach |
|---------|--------|-----------------|------------|--------|--------------|
| Skip the preprocessor on a hit | Direct mode, default on | Preprocessor cache mode, default on for a local disk cache | Direct mode, default `true` [SRC `doc/configuration.md`] | zccache: depgraph manifest from `-MMD`/`-H` [SEARCH, LOW]. Clang CAS: include tree [SEARCH, LOW] | HIT-T1 on the store, with relative paths |
| Digest memo | On-disk inode cache (4.10 notes) | In memory in the fork | Not read | zccache: in-memory map with a watcher (ANTI-8) | Keep the stat-keyed memo |
| Miss overhead control | `depend_mode` (+1.0% to +4.0%); direct mode on +7.2% to +21.8%; direct mode off +6.4% to +18.7% [DOC] | One preprocessor run | Cold 0.95x for all modes (LLVM, 2021) [SRC] | Clang CAS: 1% to 2% [SEARCH] | MISS-T1, MISS-D1, MISS-D3 |
| Write-out | Copy, `file_clone`, `hard_link` (off) | Copy | `hard_links` (off) | zccache: hardlink, reflink, copy | Copy now; clone later (HIT-D4) |
| Compression | zstd level 1 (default) | zstd | LZ4 default, zstd option: cache 326.7 MiB, LZ4 134.6, zstd 86.9; speed equal [SRC `doc/benchmarks.md`] | Bazel: zstd, 60% to 70% fewer bytes (BuildBuddy test) [SEARCH, LOW] | Chunk + zstd (done) |
| Link caching | No | No (C/C++); fork: Rust links | No | Bazel caches every action | HIT-D1, research first |
| Rust key cost | n/a | Dep-info memo in server memory (`c72ff6c8`) | n/a | Cargo fingerprints | HIT-D2 |
| Custom tools | n/a | n/a | Lua wrappers (`get_input_files`, `get_relevant_direct_mode_arguments`) | | Not needed: compilers only in v1.2 |
| Peer or remote | Remote storage helpers: "reshare", "keep connections up" [DOC] | S3, Redis, and others | HTTP, S3, Redis | Bazel: batch `FindMissingBlobs`, small blobs inline, zstd [SEARCH, LOW] | Chunk-level peers (PEER-T1), then PEER-D1 to D3 |
| File hash from a build tool | n/a | n/a | n/a | Go: content hash, tool identity from the build ID, mtime only for trimming [SEARCH, LOW]. Bazel: hash in an xattr, no re-read (`--unix_digest_hash_attribute_name`, exact behavior not verified) [SEARCH, LOW]. Turborepo: git index, racy entries re-hashed [SEARCH, LOW] | Same safe pattern (HIT-T2, HIT-T3). Idea to test later: a persisted digest memo (HIT-D3) |

## What a good speed measurement must report

The current matrix has one run for each cell, a load of 17 to 65, a helper CPU that is not counted (the ccache helper), and a server that starts again for each build. It cannot show a gain of under 10%. The owner does not want extra full repeat passes (memory note "Measurement time budget"). So use cheap, repeated micro-tests and one full pass.

**1. Micro-benchmark of one compile (the ccache method).** The ccache performance page uses the median of 30 and 100 trials of one file, with a baseline (no cache), for hit and for miss [DOC]. Do the same for one small C file, one large C++ file (many headers), and one Rust crate. Report: baseline median, miss median and its overhead in %, hit median and its saving in %, and p50 and p95 of 30 or more trials. Run slicecache, stock sccache and stock ccache at default settings, and also at their best setup for a second folder (as the matrix does). Run it on a quiet machine, at the same nice level.

**2. Hit time in stages.** Client start and connect, root search, compiler check, key (direct lookup, or preprocess), include hashing, store get, decode, write of the output, answer. Use `tracing` spans in the server and a timed launcher script for the client.

**3. Full build, one pass.** Report CPU split into build tool, client processes, server (user and system), and helper processes (count the ccache helper). Report wall time, the load before and after, direct hits against preprocessor hits (`direct_cache_hits` counters), misses, and not-cacheable calls.

**4. Per-compile spread from one build.** `.ninja_log` gives the time of each edge (compile and link) without an extra run. Use it for p50 and p95 per compile, and for the split of compile edges against link edges (this tests the "other 127 s" hypothesis).

**5. Server state.** Report both a fresh server and a warm server (memos hot). Stock sccache gets the same benefit, so compare equal states.

**6. Peer path.** Bytes received for entry bytes, round trips for each get (Find, Fetch rounds), latency of a get at p50 and p95, time spent in the commit sync, number of peer lookups on a true miss, and the time a silent peer costs. Test at 0 ms, 5 ms and 50 ms of added delay (the spike used 100 Mbit/s only).

**7. Noise control.** Record the load, the CPU count, and thermal state. Show the no-cache build in each table. Flag any cell where a cached build is cheaper than no cache in a way that cannot be true.

**8. What to publish.** Few small tables, default settings compared, details in `docs/measurements` (memory note "README perf minimal").

## Research flags for phases

- **Direct mode (HIT-T1):** standard pattern, the engine exists. Needs a short read of the key (risk 6) and of the manifest merge rule. No new research needed beyond that.
- **Write-behind (MISS-D1, PEER-D2):** read the commit and flush code first. Check the macOS sync cost against Linux.
- **Rust dep-info memo (HIT-D2):** needs a profile first. Needs deeper research if the memo must cross folders.
- **C/C++ link cache (HIT-D1):** needs deeper research: linker launcher support, the set of inputs, and Linux support for `linked.rs`.
- **Peer manifests (PEER-D1):** needs a design note on merge and trust.
- **Not verified:** whether the sender decodes chunks before it sends (PEER-D5); whether precompiled-header compiles are cached; whether upstream Clang has the CAS flags; the `CMAKE_<LANG>_LINKER_LAUNCHER` details; the Linux sync cost.

## Sources

- Local data: `/Users/alexanderfedin/projects/slicecache/docs/measurements/matrix/c-cpp.md`, `.../matrix/rust.md`, issue #92 and its comment (clang2rust, 306 of 1,141 direct hits) [MEAS, HIGH].
- Local code: `third_party/sccache/src/compiler/preprocessor_cache.rs`, `compiler/rust.rs` (commit `c72ff6c8`), `server.rs` (line 1824), `cache/ipc_storage.rs`, `cache/storage.rs`, `config.rs`, `docs/Architecture.md`; `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache-core/src/{engine,commit,fetch}.rs`, `crates/slicecache-net-libp2p/src/wire.rs`, `docs/cpp.md` [SRC, HIGH].
- ccache manual: https://ccache.dev/manual/latest.html [DOC, MEDIUM]
- ccache performance page (4.14.4, GCC 13.3.0, i5-13600K): https://ccache.dev/performance.html [DOC, MEDIUM]
- ccache release notes (4.7 to 4.14.3): https://ccache.dev/releasenotes.html [DOC, MEDIUM; the first half of the page was not read]
- buildcache (clone at `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/research-features/buildcache`, files `doc/benchmarks.md`, `doc/configuration.md`, `doc/lua.md`): https://gitlab.com/bits-n-bites/buildcache [SRC, MEDIUM; LLVM benchmark of 2021, ccache 3.7.7]
- Mozilla bug 1863497 (sccache direct mode, hyperfine, 10 runs): https://bugzilla.mozilla.org/show_bug.cgi?id=1863497 [DOC, MEDIUM]
- zstd README (lzbench, i7-9700K): https://github.com/facebook/zstd [DOC, MEDIUM]
- distcc man page (pump mode): https://manpages.ubuntu.com/manpages/jammy/man1/distcc.1.html [DOC, MEDIUM]; benchmark table https://distcc.org/benchmark.html [SEARCH, LOW]
- LLVM CAS RFC: https://discourse.llvm.org/t/rfc-add-an-llvm-cas-library-and-experiment-with-fine-grained-caching-for-builds/59864 [DOC-like, LOW to MEDIUM; author's own numbers on an 18-core iMac Pro]
- Swift cache across machines: https://forums.swift.org/t/about-swift-shared-cache-across-machines/81850 [SEARCH, LOW]; Tuist Xcode cache: https://tuist.dev/en/docs/guides/features/cache/xcode-cache [SEARCH, LOW]; Xcode 26 results from Tuist, Bitrise and forum posts [SEARCH, LOW]
- zccache: https://github.com/zackees/zccache (self-reported numbers) [SEARCH, LOW]
- Chromium ccache page: https://chromium.googlesource.com/chromium/src/+/main/docs/ccache_mac.md [DOC, MEDIUM]
- Go build cache source: https://go.dev/src/cmd/go/internal/cache [SEARCH, LOW]
- Turborepo commits on the git index, racy entries and streaming hashes: https://github.com/vercel/turborepo [SEARCH, LOW]
- git fsmonitor and untracked cache: https://github.blog/engineering/infrastructure/improve-git-monorepo-performance-with-a-file-system-monitor [SEARCH, LOW]
- Bazel digest xattr test: https://bazel.googlesource.com/bazel/+/master/src/test/shell/bazel/unix_digest_hash_attribute_name_test.sh [SEARCH, LOW]
- BuildBuddy and Bazel remote cache notes (zstd, `FindMissingBlobs`): https://www.buildbuddy.io/blog/how-bazel-5-0-makes-your-builds-faster/ [SEARCH, LOW]
- BLAKE3 crate `io.rs` (mmap skipped under 16 KiB): https://docs.rs/crate/blake3/1.8.5/source/src/io.rs [SEARCH, LOW]

---
*Feature research for: slicecache v1.2 Speed*
*Researched: 2026-12-25*
