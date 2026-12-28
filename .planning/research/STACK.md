# Stack Research

**Domain:** v1.2 Speed: what ccache 4.14 and sccache 0.21 do to be fast, and what slicecache can reuse (build cache for C/C++ and Rust on the slicecache store and the linked sccache fork)
**Researched:** 2026-12-25
**Mode:** ecosystem (source reading) with one small probe
**Confidence:** HIGH for what the code does; MEDIUM for the size of each gain (one machine, no profile yet)

## How to read the evidence tags

| Tag | Meaning |
|-----|---------|
| SRC | Source read at a named tag. Format `file:line`. HIGH for what the code does |
| DOC | Official doc text of that tag. MEDIUM |
| MEASURED | A number from `docs/measurements/matrix/*.md` (from the repo) or from the probe of this research. MEDIUM, because of load and one run |
| MEM | Not re-checked. LOW |

Trees read (all in `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/research-stack/`):

- upstream sccache `v0.21.0` (commit `3d067ceb`, the base of our fork), and `v0.22.0` and `v0.23.0` for newer commits: `sccache-up/`
- our fork `third_party/sccache` at `2c5d2d4d` (branch `slicecache-linked`, v0.21.0 plus 17 changed files)
- ccache `v4.14.4`: `ccache-v4.14.4/`. The tree in `../ccache-src` is the owner's fix branch (`f6947b0`). It was not used for line numbers.

## Recommended Stack

This milestone adds no new crate. The "stack" is a set of mechanisms from upstream sccache and ccache. Read this table first.

| # | Mechanism | Decision | Size | Why in one line |
|---|-----------|----------|------|-----------------|
| 1 | sccache preprocessor cache mode ("direct mode") on the slicecache store | **ADOPT. This is the milestone.** | M | It is nearly the whole C/C++ hit gap: 144 s against 8 s of server CPU on abseil, with equal build-side CPU |
| 2 | Cherry-pick upstream `1287db4b` (`.d` file stored without the tree root, v0.22.0) | **ADOPT, prerequisite of 1** | M | Without it a direct hit restores the `.d` of another folder |
| 3 | Rewrite the target of a restored `.d` file (ccache does it; sccache does not) | **ADOPT as a test first, code if red** | S | `-MT` and `-o` are not in the key, so the stored target can be wrong |
| 4 | ccache's "record whether `-I` directories exist" in the direct key | **ADOPT** | S | Cheap guard against a stale direct hit. sccache has none |
| 5 | Non-durable, detached put and fault-proof get for the new entry kind | **REQUIRED by 1** | S | A durable put waits for a sync (about 100 ms). A get error is a build error |
| 6 | sccache in-process file digest cache (`FILE_DIGESTS`) | **KEEP, no work** | 0 | The daemon is one long process, so it works already. Do not persist it |
| 7 | Same digest cache for Rust `--extern` rlibs, sources and link inputs | **MEASURE, then ADOPT if hashing shows** | S to M | Upstream does not cache these digests. The code to copy exists |
| 8 | Persist or share the Rust dep-info memo | **DEFER** | L | It is process memory and its key holds the absolute cwd and the whole environment |
| 9 | ccache depend mode (`-MD`, no preprocessor) | **DO NOT ADOPT** | - | Lower hit rate. sccache has no equivalent. Gain only on misses |
| 10 | ccache raw files, `file_clone`, `hard_link` | **DO NOT ADOPT** | - | ccache turns them off with remote storage. A copy is a second uncompressed file |
| 11 | ccache `hash_dir`, `inode_cache`, `base_dir` relative-to-cwd paths | **DO NOT COPY** | - | Rule K, basedirs and the in-process cache already do the job, in a better way |
| 12 | sccache client-side mode (`SCCACHE_CLIENT_SIDE`) | **DO NOT ADOPT now. Watch it** | - | It sends zstd bytes to the store (breaks dedup). Upstream says it will become the only mode |

## Where the time goes (numbers that size the work)

| Fact | Number | Tag |
|------|--------|-----|
| abseil warm, server CPU: slicecache against stock sccache | 144.0 s against 8.0 s | MEASURED (`c-cpp.md`, abseil table) |
| abseil warm, build-side CPU (total minus server): slicecache against stock sccache | 129.3 s against 126.5 s | MEASURED (derived from the same table) |
| abseil folder step, server CPU | 181.3 s against 7.5 s | MEASURED |
| SQLite warm, server CPU | 9.8 s against 1.2 s | MEASURED |
| abseil, ccache path (direct mode in ccache) with slicecache as its only storage, against stock ccache | 159.4 s against 133.1 s CPU; server 8.3 s | MEASURED |
| abseil on a Linux peer: slicecache path against ccache path | 158.7 s against 104.3 s CPU | MEASURED |

**Sizing sentence.** On abseil the build-side CPU is about the same (129 s against 127 s). The gap is in the server: 144 s against 8 s. So direct mode is nearly the whole gap on the C/C++ hit path. The 144 s is the server total (preprocessor plus store plus hashing). It is not the isolated preprocessor. The probe below gives the split.

**Probe of this research** (MEASURED, n=20 warm hits per row, one synthetic C++ file with about 10 standard headers, release builds, macOS, load not controlled; one run of each; the fork and stock rows are the mean of 20; the scripts are in `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/research-stack/probe-scripts/`):

| Setup | Time of one hit (wall, with process start) |
|-------|--------------------------------------------|
| our fork (direct mode off) | 385 ms |
| stock sccache 0.21.0 (direct mode on, `SCCACHE_BASEDIRS` set) | 65 ms |
| ccache 4.14.3 (direct mode, local storage, `CCACHE_BASEDIR` set) | 58 ms |
| `clang++ -E -P` alone | 365 to 447 ms (9 runs) |
| process start of `sccache --version` | 18 to 20 ms (a bare `true` is 8 ms) |

So a hit of the fork costs about the same as one `clang++ -E -P` run (385 ms against 365 to 447 ms in nine raw runs). A direct hit costs about 60 ms (stock sccache 65.3 ms; ccache 57.7 ms; n=20). Of this, 8 to 20 ms is the start of a process, and the rest is the entry read, one `stat` and hash check per header, and the object write. The split of the rest was not measured.

On a first compile (a miss) the fork was not worse than stock sccache (2.64 s against 2.59 s, and 2.47 to 2.65 s in three earlier runs of the fork; the raw compile is 1.5 to 2.1 s). Both run the preprocessor, and then the compiler runs it again (SRC: ccache `to_cache`, `ccache.cpp:1343`, compiles the original file; sccache also compiles the original file). So a miss pays two preprocessor runs in all three tools. The abseil cold gap (1,790 s against 1,492 s CPU) is **not explained by this research**. The load was 29 to 42 in that build (`c-cpp.md` Notes). Treat it as an open measurement (see Gaps).

## 1. sccache preprocessor cache mode (direct mode)

### What it does (SRC, upstream v0.21.0)

Per compile, in `generate_hash_key` (`src/compiler/c.rs:407`):

1. **Gate** (`c.rs:443-490`). The mode is used only if the storage's `preprocessor_cache_mode_config().use_preprocessor_cache_mode` is true, the language needs C preprocessing, and no flag is "too hard" (`-Xpreprocessor`, `-Wp,`; `gcc.rs:543`). `SCCACHE_DIRECT=false` can turn it off. It can never turn it on.
2. **Direct key** (`preprocessor_cache.rs:441`, `preprocessor_cache_entry_hash_key`). A BLAKE3 digest of: compiler digest, `plusplus`, `FORMAT_VERSION`, language, all preprocessor, arch and common arguments (basedirs stripped), extra hash files, assembler digest, the env vars `CPATH`, `C_INCLUDE_PATH`, `CPLUS_INCLUDE_PATH`, `OBJC_INCLUDE_PATH`, `OBJCPLUS_INCLUDE_PATH`, `SCCACHE_C_CUSTOM_CACHE_BUSTER`, the input path (basedirs stripped), and the digest of the input file. If the input has `__TIME__`, there is no key and no direct mode.
3. **Lookup** (`c.rs:520-575`). It reads the entry for this key from storage (`get_preprocessor_cache_entry`), decodes it (bincode, 1 version byte), and tries each stored result, newest first (`preprocessor_cache.rs:244`). A result matches when every recorded include file still exists, has the same size and has the same BLAKE3 digest (`result_matches`, `preprocessor_cache.rs:270`). A match returns the **object key** directly. No preprocessor runs. The code then does the normal `storage.get(&key)` for the object.
4. **On a miss** (`c.rs:578-710`). It runs `-E` **without `-P`** (`gcc.rs:83-87`: the ignorable-whitespace flag is empty in this mode), because the line markers name the include files. `process_preprocessed_file` (`c.rs:787`) reads the markers, and `remember_include_file` (`c.rs:1116`) records each file with its digest. A file that is too new (`include_is_too_new`, `c.rs:1245`: mtime or ctime not older than the compile start) disables the mode for this compile. The code then builds a **fresh** one-result entry (`c.rs:690`) and calls `put_preprocessor_cache_entry` (`c.rs:704-706`). It awaits this call **before** the object lookup and the compile.

What each part saves: the preprocessor process (about 375 ms of 385 ms in the probe), and, with the digest cache, the read and hash of every header.

### Format and size of the entry (SRC)

`PreprocessorCacheEntry` (`preprocessor_cache.rs:55`): `number_of_entries` and a map `result key -> ResultEntry { valid_for, includes: Vec<IncludeEntry { path, digest, file_size, mtime, ctime }> }`. Format version 2 (`:50`). Limits: 100 results and 10,000 include entries per entry (`:51-52`). The whole entry is read and decoded on **each** compile, so its size is on the hot path. For a heavy C++ file with about 300 includes it is about 30 to 40 KB (MEM, from field sizes; not measured).

### Sharing across folders and machines (SRC)

- Includes under the tree root are stored **relative to it**. Includes elsewhere are stored absolute (`relativize_include`, `:782`).
- If a file is under **another** basedir, the result is pinned to one tree (`ValidFor::Tree`, `:79`). Then `lookup_result_digest` skips it for any other tree root.
- A compile that uses `SLICECACHE_EXTRA_ROOTS` (a header in an extra root plus a header in the project root) is therefore pinned to the folder that wrote it. A second folder gets no direct hit. It falls back to the preprocessor path, which is correct and as slow as today. Because the put is a blind overwrite, two folders that build in turn overwrite each other's pinned entry. **MEDIUM**: read from code, not run. DOC says the same: "A single translation unit uses at most one base directory" (`docs/Local.md`).
- The check is on content (BLAKE3), not on path or time. So an entry from a peer cannot give a hit when the local headers differ. `file_stat_matches` is off by default (`config.rs:262-300`).

### The digest cache (SRC)

`digest_cache` (`preprocessor_cache.rs:538`). A static `FILE_DIGESTS` map `path -> (len, mtime, ctime, dev, ino) + digest + time-macro flags`, at most 100,000 entries (then cleared), and only for files older than 2 s (`MIN_CACHED_FILE_AGE`). It saves the read and hash of each unchanged header. ccache has the same idea as a **file** (`inode-cache-64.v4`: an mmap with 32,768 buckets of 4 entries, key = dev, ino, mode, mtime, ctime, size, `inodecache.cpp:79-84,230-263`, min age 2 s `:321`). ccache needs a file because each compile is a new process. Our daemon is one process, so the map is enough. **Do not persist it**: the first read of about 2,000 headers at BLAKE3 speed costs tens of milliseconds, and the stock sccache server needed 8.0 s for all 439 abseil compiles with a fresh server (MEASURED).

### What the fork has today

- The whole machinery is in the fork and compiled. `preprocessor_cache.rs` is **unchanged** from v0.21.0. `c.rs` has the rule K guards around it (fork `c.rs:497` `as_written_before_text`, `:682` `path_defines::decide`, `:700` `holds_basedir`) and tests that run direct mode on a `DiskCache` (`compiler.rs`, test `direct_mode_does_not_share_a_path_define_that_reaches_the_object`, with `#[test_case]` rows). SRC, HIGH.
- It is **off only because of the storage**. `crates/slicecache-sccache/src/lib.rs:138` is `impl PreprocessorCacheStorage for SccacheStorage {}`. The trait defaults (`src/cache/storage.rs:152-175` in the fork; `:145-175` upstream) return `PreprocessorCacheModeConfig::default()` (`use_preprocessor_cache_mode: false`, `config.rs:286-296`), `Ok(None)` for a get and `Ok(())` for a put. The comment in `lib.rs:137` says why: "sccache keeps these entries of C and C++ only on a local disk".
- Upstream says the same: DOC `docs/Local.md` lists "Not using local storage for the cache" as a reason to disable the mode, and `storage.rs:145` says "Not all storage supports preprocessor cache, since this requires the underlying file system supports random read/write".
- A test pins it off: `crates/slicecache/tests/cpp.rs:649` `direct_mode_stays_off` sets `SCCACHE_DIRECT=true` and expects 0 direct hits. It must be rewritten when the mode is on.
- `PreprocessorCacheEntry` and `ReadSeek` are public in the fork (`src/lib.rs:55`, `src/lru_disk_cache/mod.rs:148`), so `SccacheStorage` can implement the two methods with no change in the fork.

### What the storage layer must provide

| Need | Detail | Tag |
|------|--------|-----|
| A second kind of entry | A separate namespace (for example `sccache-pp`), so a mix-up is a miss. Key = 64 hex characters. Value = bytes of `serialize_to`, about 1 to 100 KB | SRC `disk.rs:239-276`; `lib.rs:11-17` pattern |
| Whole-value read | `get_preprocessor_cache_entry` returns `Box<dyn ReadSeek>`. A `Cursor<Vec<u8>>` is enough | SRC `storage.rs:156` |
| Overwrite | Upstream writes a fresh entry (`c.rs:690`) and the disk store replaces the file. No merge, no read-modify-write. The redb index replaces a row on insert (`slicecache-index-redb/src/lib.rs:128-140`). **Recommended contract for v1.2: blind overwrite, as upstream.** ccache merges results (`ccache.cpp:1025-1041`, `manifest.cpp:192`). Add a merge only if the second-folder direct-miss count shows ping-pong | SRC |
| **No durability wait** | `put_preprocessor_cache_entry` is awaited inside `generate_hash_key` (upstream `c.rs:704-706`; fork `c.rs:769-771`), before the lookup and the compile. A `Cache::put` ends only after the group-commit sync (about 100 ms, `slicecache-core/src/commit.rs` header). So a durable put adds that wait to **every** direct miss. The entry is only a hint: losing it costs one later direct miss. **Queue it and return at once** (a detached task, or a put with no sync wait) | SRC, HIGH |
| **A get that cannot fail the build** | `get_preprocessor_cache_entry(...).await?` (upstream `c.rs:526-528`; fork `c.rs:543-545`) propagates an `Err` out of `generate_hash_key`. The server has a branch that answers with `retcode = -2` and a "fatal error" text (`server.rs:1795-1801`), and the client returns that code: a **build error**. I read that branch and the `?`, not the full path between them, so this is MEDIUM. The `Ok(None)` rule is right either way. The read timeout wraps only `storage.get(&key)` (`compiler.rs:643-651`), not this call. So the impl must return `Ok(None)` for **every** fault and keep its own deadline. This is the project rule "a fault is a miss". The put side is safe: its error is only logged (`c.rs:704-708`) | SRC, HIGH |
| Peer lookup choice | `Engine::get` asks peers on a local miss (`engine.rs:266`; 1 s per peer, `FIND_WAIT`, `fetch.rs:16`). So every first-seen file pays one peer round trip for its entry, then a second for the object. **Recommended: share the entries with peers** with a short deadline for this namespace. The ccache path already does this through the helper, and a peer build on Linux used 104 s of CPU against 159 s for the sccache path (MEASURED). Keep a switch to make the namespace local-only | SRC + MEASURED, MEDIUM |
| Size and eviction | Upstream counts these entries as size 0 (`disk.rs:267`, `prepare_add(key, 0)`). Ours go into the same limit and the same LRU. They are small, so this is fine. Make sure an evicted object does not leave a hot entry that always misses (it costs one extra read) | SRC |

### Changes this brings (not storage)

- **All C/C++ keys change once.** In this mode the preprocessed text has line markers (no `-P`), and the text is part of the object key. Existing C/C++ entries are not reachable. One cold build per project. A file with `__TIME__` or a "too hard" flag keeps the old form. SRC `gcc.rs:83-87`, HIGH.
- **The `.d` file** (see section 2).
- Bump `FORMAT_VERSION` of the entry when the direct key changes (the file says so, `preprocessor_cache.rs:446`).
- The server stat `Direct cache hits` becomes the first proof that it works.

## 2. The `.d` file on a direct hit (prerequisite)

On a direct hit no local preprocessor runs, so the `.d` file is not written. v0.21.0 then **restores it from the entry** (`compiler.rs:678-697`: the "d" output is filtered only when `is_locally_preprocessed()`). The stored `.d` names the headers of the folder that built the entry. The v1.1 research already marked this as the reason to keep direct mode off (`.planning/milestones/v1.1-research/PITFALLS.md:55-58`).

- **Upstream fixed it in `1287db4b`** (2026-12-17, in v0.22.0 and v0.23.0; SRC `git tag --contains`). It stores the `.d` with the tree root replaced by a marker (`mangle_depfile`, `preprocessor_cache.rs:792` at v0.23.0) and puts the root of the restoring compile back (`unmangle_depfile`, `:805`). A compile outside every basedir gets a miss. It also bumps the C cache version.
- **Size of the port** (SRC, `git merge-tree` in `sccache-up/` against the fork):
  - cherry-pick of `1287db4b` alone: **1 conflicted file**, `src/compiler/compiler.rs` (the fork changed 205 lines there for link and `OUT_DIR` checks). It also touches `cache_io.rs` (fork +69 lines: `from_plain`, `plain_entries`), `c.rs`, `util.rs`, `preprocessor_cache.rs`, `tests/system.rs`. The new `outputs_to_cache_entry` and `extract_outputs` must be fitted to plain entries.
  - merge of `v0.22.0`: 4 conflicted files (`c.rs`, `compiler.rs`, `rust.rs`, `server.rs`).
  - merge of `v0.23.0`: 6 conflicted files (those four, `commands.rs`, `docs/Rust.md`).
  - **Recommendation: cherry-pick `1287db4b` only.** The four upstream commits before it that touch the same files are a lint rule, `unwrap()` clean-ups and one assembler colour fix (`git log v0.21.0..1287db4b^ -- <files>`); none looked like a code dependency. This was not built, so the size of WP B is an estimate. A full merge is a separate task. It also gains `ac807247` (rejects a result key from an entry that is not a BLAKE3 digest, which matters once entries come from peers).
- **Gap that upstream does not close: the target inside the `.d`.** ccache rewrites the target of the restored `.d` to the current `-MT` or object (`resultretriever.cpp:~230-275`, `write_dependency_file`). sccache does not: `-MT`, `-MQ`, `-MF` and `-MD` are sorted into `dependency_args` (`gcc.rs:552`, `:645`, `:747-752`), and only `preprocessor_args`, `arch_args` and `common_args` go into the keys (`c.rs:430-433`, `:666-672`). `dependency_args` are used only to build the local command (`gcc.rs:904`). So they are in neither key (SRC, HIGH). The default target is the object path. v0.23.0 `mangle_depfile` handles only the root, not the target. Two compiles of one file with different object paths or `-MT` can share a key. **Test first** (ninja and make, a second folder, a different `-MT`). If red, copy the ccache rule. MEDIUM: read from code, not run.

## 3. ccache direct mode and manifests (reference; what differs from sccache)

All SRC, ccache v4.14.4.

| Part | What ccache does | Where | Difference from sccache |
|------|------------------|-------|-------------------------|
| Flow | direct lookup, then (on miss) preprocessor mode, then the compiler. The manifest is updated after a preprocessor-mode hit or a compile | `ccache.cpp:3292-3399` (`do_cache_compilation`) | Same shape |
| Manifest key | common hash + args (not the `-I`/`-D` values that only affect the preprocessor) + env include vars + **input file path** + **digest of the input file** | `get_manifest_key`, `ccache.cpp:2485-2538` | sccache adds the compiler digest and more args to the key |
| **Include dirs exist** | for each path-taking option it hashes "path exists 0/1" | `ccache.cpp:2297-2316` | **sccache has none.** Its own doc lists this as a source of silent stale hits (`docs/Local.md`). **Adopt** |
| Manifest content | file paths, file infos (digest, size, mtime, ctime), results (list of file info indexes + result key). Up to 100 results and 10,000 file infos. Big-endian | `manifest.cpp:28-60`, `:59-60` | sccache: bincode, same limits, plus `ValidFor` |
| Match test | stat each file, compare size, then (only with `file_stat_matches`) mtime/ctime, else the digest from `hash_source_code_file` (inode cache first) | `Manifest::result_matches`, `manifest.cpp:~330-420` | same idea |
| Merge | `update_manifest` adds the result to the manifest it **read earlier** and writes it back (`Overwrite::yes`). So several results accumulate | `ccache.cpp:1004-1045`, `Manifest::add_result` | sccache writes a one-result entry |
| Wrong manifest | if the manifest result differs from the preprocessor result it **removes the manifest** | `ccache.cpp:3345-3370` | sccache does not |
| Include paths | with `base_dir` set, include paths are made relative to the **current directory** (`make_relative_path`) | `ccache.cpp:709-716`, `core/common.cpp:378-396` | **Do not copy.** It works only when the build folders have the same depth. sccache uses the tree root |
| `.d` file | paths under `base_dir` are rewritten relative before the store (`make_paths_relative_in_output_dep`), and the target is rewritten on retrieval | `ccache.cpp:1449`, `depfile.cpp:97-113`, `resultretriever.cpp:~230-275` | see section 2 |
| `__TIME__`, `#embed`, `.incbin` | scanned with AVX2 in the input and each header; `__TIME__` disables direct mode; `time_macros` sloppiness ignores `__DATE__`/`__TIMESTAMP__`/`__TIME__` | `hashutil.cpp:208` (`do_hash_file`), `:358` (`hash_source_code_file`) | sccache: `TimeMacroFinder` in the same pass as the hash |
| Too-new file | a header with mtime or ctime not older than the start disables caching. `include_file_mtime` and `include_file_ctime` sloppiness turn it off | `ccache.cpp:1295`, manual "Handling of newly created source files" | sccache has no switch (`c.rs:1245`) |
| Compiler check | default `mtime`: hash size and mtime of the compiler binary | `ccache.cpp:1605-1625` | sccache hashes the compiler once per server and compiler (`server.rs:844-1480`, map keyed by path and mtime) |

**sloppiness** options, in the order of value for us: `file_stat_matches` (+`_ctime`) uses mtime and ctime instead of the digest. sccache has the same (`PreprocessorCacheModeConfig.file_stat_matches`, `use_ctime_for_stat`). **Do not turn it on:** the digest cache already removes the read, and stat-only checks lose a change with equal times. `system_headers` (ccache) and `skip_system_headers` (sccache) leave out the content of system headers (`c.rs:1133-1137`). **Do not turn it on:** a change of the SDK with the same compiler would give a wrong hit on another machine. `time_macros` and `ignore_time_macros` give stale `__DATE__`. **No.** `include_file_*`: not needed.

`hash_dir` (ccache): hashes the current directory when debug info is on, unless a prefix map applies (`ccache.cpp:1890-1902`). **Do not copy.** The fork injects `-ffile-prefix-map=<root>=.` and basedirs. In sccache the matching option `hash_working_directory` is a **no-op in v0.21.0**: it only feeds a local `digest` in `process_preprocessed_file` that nothing reads (`c.rs:804`, `:1158`; `grep` shows no other use). SRC, HIGH.

**ccache's own preprocessor mode** (`get_result_key_from_cpp`, `ccache.cpp:1520-1604`) also runs `-E` **with** line markers, "so that we can pick up which files were included (needed for direct mode)". It hashes the text, the include paths, and the preprocessor stderr. sccache does the same (`c.rs:578-740`).

## 4. Depend mode (ccache): not adopted

SRC `ccache.cpp:809-852` (`result_key_from_depfile`), `:3189-3195`. DOC `manual.adoc` "The depend mode" (lines 1840-1875). ccache runs the **compiler only**, with `-MD`, and builds the result key from the compiler arguments plus the digests of the files in the `.d` file. It never runs the preprocessor, so a miss is cheaper. Costs: a lower hit rate (any change of an option or of the source gives a new key), and with `-MD` the system headers go into the key. It needs `-MD` or `-MMD` in the build (CMake gives it). sccache has no such mode. Adding one means a new key scheme in the fork. The gain is only on misses: in the probe the preprocessor was about 375 ms of a 2.6 s miss (about 15%). **Not for v1.2.** Revisit only after the cold-build measurement (Gaps).

## 5. Hit materialization

| Question | ccache 4.14.4 | sccache 0.21.0 | Tag |
|----------|---------------|----------------|-----|
| Does a hit decompress? | **Yes by default.** The `CacheEntry` constructor zstd-decodes the whole payload into memory (`core/cacheentry.cpp:204-239`, the constructor). Default level 1 (`cacheentry.hpp:69`). `verify_checksum` is XXH3-128 over the header and the stored payload (`:241-255`). With `compression=false` there is no decode | The zip members hold zstd frames. Each output is decoded with `zstd::stream::copy_decode` (`cache_io.rs:109-118`). **Our fork gives plain members** (`from_plain`), so no decode here. SliceFS decodes per chunk | SRC |
| How is an output written? | Embedded files: written from the decoded bytes (`ResultRetriever::on_embedded_file`). Raw files: `clone_hard_link_or_copy_file` (`ResultRetriever::on_raw_file`, `localstorage.cpp`) | temp file in the same folder + `rename` + set mode (`cache_io.rs:138-208`) | SRC |
| `file_clone`, `hard_link` | **Default off** (`config.hpp:210-211`). Turn raw files on (`should_store_raw_file`, `result.cpp:83`, used at `:257`). Only `.o` and `.dwo` (`result.cpp:83-107`). The file is **uncompressed**. **Turned off when `remote_storage` is set** (`ccache.cpp:3205-3215`) | none | SRC + DOC (`manual.adoc:809-852`) |
| Layout | `<dir>/<hex1>/<hex2>/<rest>`, 2 to 4 levels by file count (`localstorage.cpp`, MEM); 256 stats files; a lookup tries levels 2, 3, 4 with a `stat` each (MEM, not re-read) | one file per key, `a/b/c/<key>` | SRC |
| Per-process end work | one locked read-modify-write of one stats file chosen by `pid % 256` (`localstorage.cpp:465-506`); an LRU time touch of the entry on read (MEM, not re-read); cleanup only when data was stored | stats go into the server memory | SRC |

**Decision: do not adopt clone, hard link or raw files.** The default ccache hit copies bytes and still takes 133 s on abseil, so writing the object is not the gap (MEASURED, MEDIUM: the write was not timed alone). With slicecache as the only storage ccache turns these off by itself. For sccache to use a clone, the object would need a second, uncompressed, materialized copy on disk. That doubles the space and defeats "store once". The GOCACHEPROG path has the same trade-off and the v1.0 research accepted it only there, because Go needs a path.

## 6. Client and server cost per compile

| Item | sccache (SRC v0.21.0) | ccache (SRC v4.14.4) |
|------|-----------------------|----------------------|
| Process per compile | A client process with a current-thread tokio runtime (`util.rs:405-411` `new_client_runtime`). It loads config, connects to the Unix socket, sends one `Compile{exe, cwd, args, **all env vars**}` (`commands.rs:419-445`), reads `CompileStarted` and `CompileFinished`. The server does all hashing, preprocessing, lookup and file writes. | One process does everything. It reads up to 3 config files, finds the compiler on `PATH`, hashes the compiler by mtime and size, and writes one stats file at exit. |
| Measured start | `sccache --version` 18 to 20 ms; a hit through a warm server 65 ms (stock, direct) | 58 ms for a direct hit with local storage |
| Server state that lives between compiles | compiler map (path + mtime, `server.rs:844`), `FILE_DIGESTS`, `REMEMBERED_DEP_INFO`, stats mutex | none; the inode cache and stats are files |
| Client-side mode | `SCCACHE_CLIENT_SIDE=1`: the whole pipeline runs in the client, and the daemon only gets storage calls (`StorageHandshake`, `StorageGetPath`, `StorageGetRaw`, `StoragePutRaw`, `StorageGetPreprocessorEntry`, `StoragePutPreprocessorEntry`, `RecordStats`; `protocol.rs`, `commands.rs:755-815`). DOC `docs/Architecture.md:103-190` calls it "recommended" and "expected to become the only mode". It is ignored with `SCCACHE_LOG` or dist | - |

Round trips to the daemon per compile in our fork today: one `Compile` request from the client. Inside the server: one `storage.get` (and peers on a miss). With direct mode: plus one entry get (and one entry put on a miss). There is no obvious round trip to remove on the client side. The cost to cut is the **preprocessor**, then the **entry read**.

**Client-side mode: do not adopt now.** It would spread hashing over many client processes, which helps only if the server CPU is the limit at a high `-j`. It sends `get_raw`/`put_raw` bytes, which are finished zstd zips. Our fork keeps these in a separate namespace (`lib.rs:11-17`) and they defeat chunk dedup. Also, upstream plans to make it the only mode, so a fork that depends on server-side mode with plain entries will drift. **Record this as a risk for the next upstream merge.** MEDIUM.

## 7. Rust: how a compile is hashed and what it costs

SRC, upstream v0.21.0, `src/compiler/rust.rs`. The fork changed 403 lines of this file: in `parse_arguments`, and in `generate_hash_key` the `OUT_DIR` check and the link report. The dep-info runs, the memo and the extern hashing are unchanged.

Per compile, `generate_hash_key` (`rust.rs:1995`):

1. Builds the arguments with `--emit` and `--out-dir` removed.
2. Starts, in parallel: `rustc --emit=dep-info` on the whole crate (`get_source_files_and_env_deps`, `:431`) and `rustc --print file-names` (`get_compiler_outputs`, `:791`).
3. Hashes every `--extern` file (`hash_all_externs`, `util.rs:471`: a dylib is hashed by its `.rustc` section only), every static library, and the target json.
4. Parses the dep-info (source files, env-deps), and hashes every source file (`hash_all`, `util.rs:392`: BLAKE3 of the whole file, no stat cache).
5. Builds the key from: `CACHE_VERSION`, compiler shlib digests, the arguments (without `-L`, `--extern`, `--out-dir`, `--diagnostic-width`, `--check-cfg`; `--cfg` sorted; basedirs stripped), the digests above, the env-deps, all `CARGO_*` variables except a few, the cwd (basedirs stripped) and the compiler version.
6. Writes the dep-info file itself from the stored text, and does not restore it from the cache (`:2300-2330`).

On a hit, each output is decoded (or, in the fork, copied) into a temp file and renamed (`cache_io.rs:138-208`).

**What it costs.** The upstream comment says it: the dep-info run "parses and expands the whole crate, and was most of the work of a cache hit" (`rust.rs:491-494`). Upstream added a memo for it in `c72ff6c8` (2026-10-24): `REMEMBERED_DEP_INFO`, a **process-memory** map keyed by `dep_info_key` (compiler digests, version, arguments, **cwd**, the **whole environment** without the jobserver variables, `:534`). It is valid while the extern, staticlib and target-json hashes and all source digests are unchanged (`is_current`, `:510`). The fork keeps the dep-info and memo code unchanged (`REMEMBERED_DEP_INFO` has 6 uses in both trees; the fork's diff of `rust.rs` has no hunk between lines 423 and 1694). The fork does change `generate_hash_key` itself (about 75 added lines: the `OUT_DIR` check and the link report at the key), but not the dep-info runs.

Consequences for v1.2:

- **The matrix measured the build with no memo.** Each build starts a fresh server (`rust.md`, "Setups"). So the 233 s warm figure (188 s in the server) is the full cost of two `rustc` runs per crate plus hashing. MEASURED.
- A **persisted** memo would save these two runs for a fresh daemon. But its key holds the absolute cwd and the whole environment (`CARGO_MANIFEST_DIR`, `OUT_DIR`, `PATH`, ...). So it would help the same folder only. A shared memo needs basedirs stripping of the key, of the source file list and of the stored dep-info text (it has absolute paths and is written into the `.d`). That is the Rust copy of section 2. **L, defer.**
- **Cheaper first step (S to M):** the digest cache of section 1 exists but is private to the C module and is used only for headers. `Digest::file` (`util.rs:83-91`) has no stat cache, so each compile hashes every extern (rlib) and every source file again. Every dependent crate hashes the same rlibs. The memo path does the same in `is_current`. A stat-keyed digest cache for `hash_all`, `hash_all_externs` and the fork's link inputs would remove this. **MEASURE first** (run a warm build with `SCCACHE_LOG=trace` and add the "Hashed N files in T" lines, which the code already prints, `util.rs:395-401`). Without that number the gain is a guess. LOW to MEDIUM.
- Newer upstream: `46129f57` bounds the memo in bytes (64 MiB, LRU); `9889982c` (v0.23.0) leaves `-C extra-filename` out of the dep-info run; `debf6820` hashes the memo cwd as length-prefixed bytes. Take them with the next merge.

## 8. ccache path: cost of slicecache as remote storage

All from the v1.1 research and the matrix. Not re-read.

- ccache turns on direct mode by itself, so a hit is: manifest get, then result get, both through the helper to the server (`crates/slicecache-crsh`). With `remote_only` there is no local copy, so each is a socket round trip (v1.1 `STACK.md:160`).
- The measured extra CPU against stock ccache is 26 s on abseil (159.4 s against 133.1 s) and 3 s on SQLite (14.9 s against 11.8 s). The helper CPU is **not counted** in these figures (`c-cpp.md` Notes), so the true extra is larger. The abseil Linux peer run is better: 104.3 s.
- Manifests are **mutable**: ccache puts the same key again with `Overwrite::yes` (`ccache.cpp:1040`). The helper path already handles it (`crates/slicecache/tests/ccache.rs:257-261` shows a direct hit after a second compile wrote a manifest).
- ccache disables `file_clone` and `hard_link` here (`ccache.cpp:3205-3215`), and the setup sets `compression=false`. So an uncompressed result entry goes into SliceFS, which chunks and compresses it.
- **Where a gain is likely** (not measured): the read of a 1.5 MB result as many small chunks and the helper hop. Profile the daemon on a warm ccache-path build before any change. This is a store question, not a ccache question.

## 9. Work packages for the roadmap

Size: S = about 1 day, M = 2 to 4 days, L = more than a week. These are estimates (MEM), not measured.

| WP | Content | Size | Needs from the store | Risk |
|----|---------|------|----------------------|------|
| A | `SccacheStorage`: implement `preprocessor_cache_mode_config` (activated), `get_/put_preprocessor_cache_entry`; namespace `sccache-pp`; every fault is `Ok(None)` with an own deadline; detached non-durable put; stat counters | M | second namespace, small whole-value get, replace-on-put, a put with no sync wait | the `?` on the get is a build error (section 1) |
| B | Cherry-pick `1287db4b` into the fork; fit to `plain_entries`; keep the C cache version bump | M | none | 1 conflicted file; plain entries |
| C | Tests: rewrite `direct_mode_stays_off` to "direct hit in a second folder"; `ninja -n` "no work" and `make -q` clean after a direct hit; different `-MT`; fault matrix (stopped, slow, full, paused peer) for the entry get and put; `__TIME__` file; pinned entry with an extra root | M | none | the `.d` target gap |
| D | Direct key: add "path exists" for `-I`, `-isystem`, `-iquote`, `-F` paths (ccache `ccache.cpp:2297-2316`); bump `FORMAT_VERSION` | S | none | none |
| E | Peers and entries: decide shared or local; short deadline for the namespace; measure the second-folder and peer builds | S | per-namespace deadline in `Engine::get` | dead peer = up to 1 s per lookup |
| F | Measure Rust hashing (`SCCACHE_LOG=trace`), then a stat-keyed digest cache for externs, sources and link inputs | S to M | none | gain unknown |
| G | Profile the daemon on warm builds of both paths: store read of 1.5 MB objects, entry decode, redb, `spawn_blocking` hops | S (measure) | - | finds the next gap |
| H | Matrix: add the direct-mode rows (CPU and wall against stock sccache and ccache, default settings) | S | none | load noise: run one tool at a time |
| I | Next upstream merge: `ac807247`, `46129f57`, `9889982c`, the Rust basedirs commits | M to L | none | 4 to 6 conflicted files |

Order: A and B together (neither is useful alone), then C, D, H. E after the first numbers. F and G in parallel as measurements. Defer the Rust memo, depend mode, client-side mode.

## Alternatives Considered

| Recommended | Alternative | When to use the alternative |
|-------------|-------------|-----------------------------|
| Cherry-pick `1287db4b` into the fork | Merge upstream v0.22.0 or v0.23.0 | When the fork is ready to take the Rust basedir commits and the memo fixes too. It has 4 (v0.22.0) or 6 (v0.23.0) conflicted files, against 1 for the cherry-pick (`git merge-tree`, not built) |
| Blind overwrite of the direct entry (as upstream) | Merge of results in one entry (ccache) | When the count of direct misses in the second folder shows that two folders overwrite each other (pinned entries, extra roots) |
| Entries shared with peers, short deadline | Entries local only | When a dead peer makes the first lookup of each file slow (up to 1 s per peer, `FIND_WAIT`), or when the peers do not share the same header set |
| Direct mode (sccache style) | Depend mode (ccache style) | Only if the miss cost (a second preprocessor run, about 15% of a miss in the probe) becomes the main goal, and the build gives `-MD` |
| Server-side mode with plain entries | Client-side mode (`SCCACHE_CLIENT_SIDE`) | If the server CPU limits a high `-j`, and the store can take raw bytes without zstd |
| In-process digest cache | ccache style persistent inode cache | Never for the daemon. Only for a tool that starts a new process for each compile |
| Detached, non-durable entry put | Durable put through group commit | Never on the compile path: it adds about 100 ms to each direct miss |

## What NOT to Use

| Avoid | Why | Use Instead |
|-------|-----|-------------|
| ccache `base_dir` relative-to-cwd paths in entries | Wrong when two build folders have a different depth | sccache tree-root relative paths (`ValidFor`) |
| ccache `hash_dir` and sccache `hash_working_directory` | One is replaced by the prefix map and basedirs. The other has no effect in v0.21.0 | `-ffile-prefix-map=<root>=.` (already injected) |
| ccache `file_stat_matches`, `system_headers`, `time_macros`, `include_file_*` sloppiness | Each one trades a wrong hit on another machine for little CPU, because the digest cache already avoids the reads | defaults |
| Persisting `FILE_DIGESTS` or an inode-cache file | The daemon is one process. The first read of the headers is cheap | the in-process map |
| ccache manifest merge across local and remote tiers | We have one tier | blind overwrite first |
| Raw files, `file_clone`, `hard_link` | Disabled by ccache with remote storage. A second uncompressed copy breaks "store once" | normal write of the object |
| Depend mode | Lower hit rate, and a new key scheme | direct mode |
| Direct mode with a store that waits for a sync on each entry put | Adds about 100 ms to every direct miss | detached put |
| An entry get that returns `Err` | A build error, not a miss (`c.rs:526-528`, `server.rs:1800`) | `Ok(None)` on all faults |
| Client-side mode | Breaks dedup (zstd bytes) and upstream may remove the other mode | server-side mode with plain entries |

## 11. Gaps (not resolved here)

| Gap | Why it matters | How to close |
|-----|----------------|--------------|
| Cause of the abseil cold CPU gap (1,790 s against 1,492 s and 1,419 s) | One v1.2 goal is "less cost on a cold build". The probe shows no big difference per miss (2.64 s against 2.59 s, one run each) | A cold run at equal load with the daemon profiled; compare the store put cost of about 1 GB of objects |
| Real size of the entry for a C++ file, and its dedup | Decides the read cost and the namespace chunker (4 KiB minimum chunk) | Write one with WP A and look at the bytes |
| Rust hashing share of the 188 s server CPU | Decides WP F and whether a shared memo is worth L | `SCCACHE_LOG=trace` on a warm build |
| `.d` target and `-MT` behavior of sccache on a direct hit | Make or Ninja may rebuild | WP C test |
| Pinned entries with `SLICECACHE_EXTRA_ROOTS` | Second folder gets no direct hit and entries ping-pong | Count direct misses in the second folder for googletest in abseil |
| Stale hit when a header appears earlier in the include path | Upstream DOC lists it. Basedirs widen it. WP D covers only a new directory | Accept and document, as ccache does ("not 100% waterproof", `ccache.cpp:2301`) |
| Probe is one file and one machine | Numbers of section "Where the time goes" are indicative | Matrix rows (WP H) |

## Version Compatibility

| Item | Compatible with | Note |
|------|-----------------|------|
| Fork `2c5d2d4d` | exactly upstream v0.21.0 (`3d067ceb`) plus 17 files | `git diff v0.21.0 --stat` |
| `1287db4b` | v0.22.0, v0.23.0 | bumps the C cache version, so older sccache never reads a marked `.d` |
| `PreprocessorCacheEntry` format | `FORMAT_VERSION = 2` (`preprocessor_cache.rs:50`) | unknown version = miss (`read_preprocessor_cache_entry`, `c.rs:767`) |
| ccache helper path | ccache 4.13 or later | direct mode and manifests are inside ccache |

## Sources

- sccache v0.21.0 (`3d067ceb`): `src/compiler/c.rs`, `preprocessor_cache.rs`, `gcc.rs`, `compiler.rs`, `rust.rs`, `src/cache/{storage,disk,cache_io}.rs`, `src/util.rs`, `src/server.rs`, `src/commands.rs`, `src/config.rs`, `docs/Local.md`, `docs/Architecture.md`. HIGH.
- sccache v0.22.0 and v0.23.0: commits `1287db4b`, `ac807247`, `46129f57`, `9889982c`, `fc358bfb` (`git log v0.21.0..v0.23.0`, `git show`). HIGH for what they change.
- Fork `2c5d2d4d`: `src/compiler/{c,compiler}.rs`, `src/cache/{storage,readonly}.rs`; repo files `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache-core/src/{engine,commit,fetch}.rs`, `crates/slicecache-index-redb/src/lib.rs`, `crates/slicecache/tests/{cpp,ccache}.rs`. HIGH.
- ccache v4.14.4: `src/ccache/{ccache,hashutil,inodecache,depfile,config}.cpp`, `core/{manifest,result,resultretriever,cacheentry}.cpp`, `storage/{storage,local/localstorage}.cpp`, `doc/manual.adoc`. HIGH.
- Repo: `docs/measurements/matrix/{c-cpp,rust}.md`, `docs/cpp.md`, `.planning/PROJECT.md`, `.planning/milestones/v1.1-research/{STACK,PITFALLS,SUMMARY}.md`. MEASURED figures are the repo's own; the probe is this research's.
- No web search and no library docs were needed: all evidence is in source trees that are local. The research-store seam was not used.
- Probe scripts (kept apart from the data): `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/research-stack/probe-scripts/`. Stores were in a sandbox, sockets in `/tmp/rsp-*` (removed), no use of port 4226 or of the user's cache folders.

---
*Stack research for: slicecache v1.2 Speed*
*Researched: 2026-12-25*
