# Phase 13: Local Direct Mode - Research

**Researched:** 2026-12-28
**Domain:** C/C++ direct mode (sccache "preprocessor cache mode") on the slicecache store; correctness rules; `.d` files; owned digest memo
**Confidence:** MEDIUM-HIGH (fork code read at `864067b9`; experiments run on Apple clang 21 on this Mac; GCC and upstream clang not run)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Switch and settings
- **D-01:** One setting turns direct mode on: config key `direct_mode` (bool), env `SLICECACHE_DIRECT_MODE`, default `false`. It follows the settings rule of phase 12: it is in `--help` of every command and in the settings table of `docs/setup.md` (the `tests/help.rs` and config-key tests must pass); a flag only where a `slicecache` command reads it, else the help says why there is none.
- **D-02:** Verify mode is a second setting: config key `verify_direct` (bool), env `SLICECACHE_VERIFY_DIRECT`, default `false`. When on, it checks **every** direct hit (owner decision 2026-12-28: all hits, no sample fraction). It is a test mode for the owner's builds before direct mode goes on by default in phase 16.

#### Verify mode and a mismatch
- **D-03:** On a mismatch, do what ccache does (owner: "check what sccache/ccache do in that case. They were field-tested"). ccache (`src/ccache/ccache.cpp`, after `calculate_result_and_manifest_key`): when the result key from the manifest differs from the key of the preprocessor output, it logs the reason, **removes the manifest entry** as a safety measure, and continues with the preprocessed key, so the compile gets the correct result; the manifest is written again later. Stock sccache has no such check. So in verify mode: the compile uses the result of the preprocessed key (never the direct result), the direct entry is removed, the mismatch is logged (source file, both keys, likely reason) and counted. The build is never wrong because of a mismatch found in verify mode.
- **D-04:** Counters in `slicecache stats` (and sccache `--show-stats` where the fork shows them): direct hits, direct misses by reason (no entry, changed file, not allowed: flag/macro/`#embed`, fault), verify checks, verify mismatches. A mismatch count above zero is the signal for phases 16 and 17.

#### Correctness rules (no wrong object; research already decided these, `.planning/research/SUMMARY.md` and `PITFALLS.md`)
- **D-05:** One decision function decides "direct allowed" for a compile, and its answer is final. Anything not proven safe goes to the normal (preprocessor) path.
- **D-06:** Header shadowing: the entry stores the spelling of each include and the search list; on a hit, each earlier directory of the search list is checked (`stat`) for a new file of that name. The ccache "include directory exists" bit alone is not enough.
- **D-07:** PCH and module flags use an allow list. `-emit-pch`, `-include-pch`, `-fpch-*`, `-fmodules*` and any flag not on the list go to the normal path.
- **D-08:** `#embed`, `__has_include` and `.incbin`: a short experiment on `clang -E` output comes first (research flag). If the preprocessor output does not record the embedded or probed file, the direct path must not be used for that file (or the file must be added to the entry); a test covers each case.
- **D-09:** `__TIME__`, `__DATE__` and `__TIMESTAMP__`: no ccache "sloppiness". A file that uses them is not a direct hit (as ccache by default). Test for each.
- **D-10:** Key environment: the variables that change the preprocessor (`CPATH`, `C_INCLUDE_PATH`, `CPLUS_INCLUDE_PATH`, `OBJC_INCLUDE_PATH`, `SDKROOT`, and what the research finds, for example `MACOSX_DEPLOYMENT_TARGET`) are in the direct key. The research step confirms the list.
- **D-11:** A fault in the direct get or put is a miss and never fails the build (DIR-01).

#### Store and writes
- **D-12:** Direct entries are in their own namespace (`sccache-direct`). The direct entry is written only after its result is stored (a pending-entry map, so a direct hit never points to a result that is not there), detached, with the lazy durability of phase 12 (no sync wait on a miss).
- **D-13:** Entries hold no include timestamps (so entries are byte-equal across machines for phase 17), and the fork's `FORMAT_VERSION` is raised, with a golden key test.
- **D-14:** The fork's `FILE_DIGESTS` static (`third_party/sccache/src/compiler/preprocessor_cache.rs:547`) becomes an owned value that the composition root injects, with a size bound and the injected clock; it is not persisted (DIR-07, project rule: no globals).

#### `.d` files and other folders
- **D-15:** Cherry-pick upstream `1287db4b` (`.d` stored without the tree root). After a direct hit, the `.d` names the headers of the current folder and the correct target, also with a changed `-MT`; `ninja -n` and `make -q` report no work. Write the `.d` before the object. Test the `.d` target rewrite first; add code only if the test fails.
- **D-16:** A direct entry made in one folder is a direct hit in another folder on the same machine (sharing across folders, as in v1.1: relative paths, `project_root`, `extra_roots`).

### Claude's Discretion
- Exact names of the counters and log lines; the shape of the pending-entry map; how the allow list is stored; the test layout. Follow the patterns of phases 11 and 12.

### Deferred Ideas (OUT OF SCOPE)
- Direct mode on by default and the speed matrix: phase 16 (DIR-02, DIR-08).
- Manifests shared with peers: phase 17 (PEER-04).
- A sample fraction for verify mode in daily use: not now; the owner chose all hits.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| DIR-01 | The slicecache store implements the fork's direct-mode storage (manifest get and put in its own namespace). The put is detached and the get returns a miss on every fault, so direct mode never fails a build | "SccacheStorage additions", "Pending-entry map", Pitfalls 2, 3 (a direct hit whose result lacks `d` fails the build today), "Keep direct entries local" |
| DIR-03 | A direct hit writes a `.d` file that names the current folder's headers and the correct target (cherry-pick of `1287db4b`; tests for a second folder, a changed `-MT`, `ninja -n` and `make -q`) | "The `.d` file" section: cherry-pick conflicts, target rewrite (needed: make experiment), `-MD` without `-MF`, dep flags in the direct key |
| DIR-04 | No wrong hit for a shadowing header, `#embed`, `__has_include`, a PCH flag change, `__TIME__`/`__DATE__` | Experiments E1-E6; "Decision function", "Search-list check", "Allow list", "Key environment" |
| DIR-05 | A verify mode preprocesses direct hits, compares the result key, reports every mismatch | "Verify mode in the fork" (note: D-02 checks every hit; the requirement text says "a sample") |
| DIR-06 | Direct entries keep working in another folder on the same machine | "Across folders" section; `extra_roots` and out-of-tree generated headers need result merge (Pitfall 7) |
| DIR-07 | The fork's file digest memo is an owned value injected from the composition root | "FILE_DIGESTS as an owned value" |
</phase_requirements>

## Project Constraints (from CLAUDE.md)

- Rust; SliceFS crates reused as dependencies. [CITED: .claude/CLAUDE.md]
- Each part is a trait; one composition root injects implementations from config (flags, env, TOML). **No globals, no static state.** (This is why D-14 exists, and why the new search-list probe memo below must also be owned and injected.)
- Tests use in-memory parts and a virtual clock.
- Reusable parts go into small crates with stable traits.
- git-flow: feature/bugfix into `develop`, by PR. Fork changes are commits in the `third_party/sccache` submodule (fork `o2alexanderfedin/sccache`), then a pointer bump in the parent (history: `adaafb1`, `13b5e71`, `0524461`). [VERIFIED: git log -- third_party/sccache]
- Work goes through GSD commands (`/gsd-execute-phase`).
- Owner rules from memory: tests wait on state, never on time; no flaky tests (every failing test gets a root-cause fix); at most 32 added `yes` processes; build with `-j 4` (max `-j 8` under `nice 15`); no timed builds outside a plan; never use sccache port 4226; never touch the owner's real stores (`~/.local/share/slicecache`, `~/Library/Caches/slicecache`, `~/Library/Caches/ccache`) or `~/.cargo/config.toml`. Every setting: flag/env/config key, in `--help` and `docs/setup.md`, with tests.

## Summary

The fork already runs a complete direct mode (`generate_hash_key` in `c.rs`: key, entry lookup, preprocess on a miss, entry write). It is off because `SccacheStorage` has an empty `impl PreprocessorCacheStorage for SccacheStorage {}`, so the default config (`use_preprocessor_cache_mode: false`) applies. Wiring the three storage methods is small. The large part of this phase is that **the fork's direct mode, as it is, gives wrong objects or failed builds in several cases that the experiments and code reads below show**. A switch-on without these fixes is not safe even behind the switch, because verify mode would only count the mismatches.

Findings that change the plan (1, 2, 3, 6, 8, 9 are reproduced by experiment or read in code this session; 4, 5, 7 are traced in code and the make experiment, not reproduced end to end through sccache):

1. **Direct key misses environment variables that the normal key has.** The direct key list has 7 names; the normal key list has 13 and adds `MACOSX_DEPLOYMENT_TARGET`, `IPHONEOS_DEPLOYMENT_TARGET`, `TVOS_DEPLOYMENT_TARGET`, `WATCHOS_DEPLOYMENT_TARGET`, `SDKROOT`, `CCC_OVERRIDE_OPTIONS`. A direct hit returns the result key stored in the entry, so a changed deployment target gets the old object. Experiment: `MACOSX_DEPLOYMENT_TARGET=11.0` gives a different object with the same preprocessed text.
2. **`#embed` is invisible in `clang -E` output.** The data is expanded to numbers; no line marker names the file. Only `-MD` lists it. So the include list never has the embedded file: a direct hit after the data file changes is wrong.
3. **`__has_include` probes are invisible** in `-E` output and, for a negative probe, in the `.d` too. Read literally, D-08 turns direct mode off for nearly every file: 2 of 40 headers of a C hello world and 26 of 762 of a C++ one use it, and `absl/base/config.h` (in every abseil file) has `#elif __has_include(<sys/mman.h>)` and `#if __has_include(<source_location>)`. A safe rule that keeps direct mode useful is below (record literal probes like includes; exempt system headers).
4. **The `.d` target is wrong after a direct hit when the object path or `-MT` differs** (`-MT`, `-MQ`, `-MF`, `-MD`, `-MMD`, `-MP` and `-o` go into neither key). The make experiment shows the harm: with a wrong target, `touch h.h; make -q` still reports no work. `1287db4b` does not fix this. The D-15 target test will fail; the code is the ccache rewrite (`resultretriever.cpp:255-259`).
5. **A direct hit can fail the build.** If the result entry has no `d` object but this compile has `-MD -MF`, `extract_objects` returns an error, the server returns retcode `-2`, and the client exits with it. This contradicts D-11.
6. **Line markers give the spelling only together with the search list.** D-06 is implementable: clang writes the marker path as `<search dir as spelled>/<spelling>` (`./inc2/a.h`, `src/../x/xx.h`). Built-in directories need a `-E -v` probe; `/usr/local/include` comes first among them on this Mac.
7. **Relative `-I` from two working directories is a wrong hit on one machine** (sccache #3252 / PITFALLS 4). The direct key has no cwd. Not in D-01..D-16, but it is a DIR-04-class wrong object.
8. **Turning the switch on changes every C/C++ result key once**: with preprocessor cache mode the fork drops `-P` from the preprocess command, so the hashed text has line markers. Also `1287db4b` raises `CACHE_VERSION` from `14` to `15`. Both make all stored C/C++ entries cold once.
9. **Every direct get asks peers on a local miss, and every machine offers every namespace** (`Engine::get` calls `get_from_peers`; `PeerService::offer` has no namespace filter). Phase 13 is local only, so the composition root must wrap `PeerLookup` and `PeerService` to keep `sccache-direct` local.

**Primary recommendation:** Build it in this order: (a) the decision function plus counters and verify mode in the fork, with all "not allowed" rules (allow list, time macros, `#embed`, `.incbin`, non-literal `__has_include`, PCH); (b) the direct-key fixes (environment union, cwd, dependency flags, `FORMAT_VERSION` 3); (c) the search-list check (shadowing and literal `__has_include` probes); (d) `1287db4b` plus the `.d` target rewrite plus "extract error on a direct hit is a miss"; (e) `SccacheStorage` wiring with the pending-entry map, ordered detached writer, local-only namespace, settings; (f) the owned `FileDigests`. Keep the switch off by default.

**Tests and verify mode:** run the DIR-01, DIR-03, DIR-04 and DIR-06 tests with verify mode **off**. With verify on, the fork always preprocesses, uses the preprocessed key and keeps the preprocessor's `.d`, so a "no preprocessor run" test cannot pass and the `.d` and "no wrong hit" tests would pass without the fixes they check. Verify on is only for the DIR-05 tests (and an optional extra pass that asserts 0 mismatches).

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Direct key, decision function, entry format, verify compare | Fork `c.rs` / `preprocessor_cache.rs` (sccache server) | — | Only the compiler hasher sees args, preprocessed text and include files |
| Search-list check, `__has_include` probes | Fork `preprocessor_cache.rs` | Fork `c.rs` (marker parse) | Done at entry write (miss) and at lookup (hit) |
| `.d` re-rooting and target rewrite | Fork `compiler.rs` (`extract_outputs`) | Fork `gcc.rs` (target from args) | The cache-hit extraction writes outputs |
| Direct entry storage, pending map, ordered detached writer | `crates/slicecache-sccache` (`SccacheStorage`) | `slicecache-core` engine (lazy durability) | Storage adapter between fork trait and `Cache` |
| Keep `sccache-direct` local | Composition root (`daemon.rs` peer parts) | — | `PeerLookup`/`PeerService` are injected there |
| Settings `direct_mode`, `verify_direct` | `crates/slicecache/src/config.rs` + `sccache_main.rs` | `docs/setup.md`, `tests/help.rs` | Phase 12 settings rule |
| Counters | Fork (`ServerStats`, via a storage callback) | `slicecache stats` (`Stats` + `Counted` wrapper) | D-04 asks for both |
| File digest memo, search-list probe memo | Owned values built in `sccache_main.rs::storage` | Fork (types) | D-14 / no globals |

## Standard Stack

No new crate. Everything is in the fork, std, and crates already in the tree.

| Part | Version / place | Purpose |
|------|-----------------|---------|
| Fork `sccache` | submodule `third_party/sccache` at `864067b9` (`v0.21.0-65-g864067b9`) [VERIFIED: git submodule status] | Direct-mode engine, the changes below |
| Upstream commit `1287db4b` | present in the fork's object store (`git cat-file -t` = commit), not an ancestor of HEAD [VERIFIED: git] | `.d` stored without the tree root |
| `std::fs::File::set_times` / `FileTimes` | Rust 1.100.1 toolchain [VERIFIED: rustc --version] | Tests that need an old mtime (no sleeps). ctime cannot be set; tests must not depend on a settled ctime except through the injected clock |
| `slicecache_core::VirtualClock` | `slicecache-core/src/virtual_clock.rs` [VERIFIED: grep] | Memo age rule and racy-include rule in tests |
| `slicecache_core` `MemIndex`/`MemStore` (`mem.rs`) | in-tree | `SccacheStorage` unit tests |

**Installation:** none.

## Package Legitimacy Audit

No external package is added in this phase. **Packages removed due to [SLOP] verdict:** none. **Packages flagged as suspicious [SUS]:** none.

## Experiments (run this session, Apple clang 21.0.0, macOS SDK, `/usr/bin/clang` is the xcrun shim)

All in `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/p13exp/`. No timed builds.

| # | Question | Result | Consequence |
|---|----------|--------|-------------|
| E1 | Does `clang -E` record a file read by `#embed`? | No. `-std=c23 -E` and the fork's form `-x c -E -fminimize-whitespace` give `static const unsigned char d[]={65, 66, 67 };` and no line marker for `data.bin` (0 matches). `clang -MD` lists `.../data.bin` in the `.d`. `#embed` also works without `-std=c23` (a warning). With `-frewrite-includes` the directive stays as text (`#embed "data.bin"`). [VERIFIED: experiment] | No direct mode for a file whose text has a live `#embed` or `__has_embed`. Scan the raw text of the source and of each include (not the `-E` output, which has no trace) |
| E2 | Does `-E` record `__has_include` probes? | No line marker for a probe. A probe that finds a file that is not then included (`probe_only.h`) is in `-MD` output but not in `-E`. A negative probe is nowhere. Adding `inc1/opt.h` later flips `with_opt=0` to `with_opt=7` with the same args. [VERIFIED: experiment] | A probe must be recorded and re-checked like an include (spelling + search list), or the file is not allowed |
| E2b | How common is `__has_include`? | 2 of 40 headers of `#include <stdio.h>`; 26 of 762 headers of `<vector>`+`<string>`; 54 files in SDK `c++/v1`; abseil `absl/base/config.h` lines 347 and 479. LLVM 22 headers: 0 directive lines with it. [VERIFIED: grep; abseil fetched from GitHub master] | "Off for any `__has_include`" kills direct mode. Use: system headers exempt; literal probes in other files recorded; non-literal probe = not allowed |
| E3 | `.incbin` | The fork scans the **preprocessed** text for `.incbin` followed by `"`, ` "` or ` \"` only, and then writes no entry (`c.rs:929-943`). A macro operand is expanded in that text, so `.incbin BLOB` with `-DBLOB='"x"'` is caught, but `.incbin<TAB>"x"` or `.incbin  "x"` (two spaces) is not. ccache's rule: `.incbin` followed by anything but `(` (`hashutil.cpp` `check_for_incbin_directive`). `.include` (assembler) is not handled anywhere. [VERIFIED: c.rs read via sed; ccache-src read] | Replace the fork's match with ccache's rule; add a test with a tab. Treat `.include` in assembler text the same way (normal path) |
| E4 | Which variables change preprocessing / the object? | Text changes: `CPATH`, `C_INCLUDE_PATH` (C), `CPLUS_INCLUDE_PATH` (C++), `OBJC_INCLUDE_PATH` (ObjC), `MACOSX_DEPLOYMENT_TARGET`, `IPHONEOS_DEPLOYMENT_TARGET`, `SDKROOT` (to `MacOSX15.4.sdk`: other header paths and macros), `SOURCE_DATE_EPOCH` (`__DATE__` became `"Jan  1 1970"`), `DEVELOPER_DIR` (the xcrun shim reads it: `/nonexistent` gives `xcrun: error: missing DEVELOPER_DIR path`, exit 1). Macros only: `CCC_OVERRIDE_OPTIONS=+-DFOO_OVR=1`. Object only: `MACOSX_DEPLOYMENT_TARGET=11.0` gives a different object with the same text. No change: `TMPDIR`. A nonexistent `SDKROOT` was ignored. [VERIFIED: experiment] | Direct key env = the normal key list ∪ the direct list ∪ `DEVELOPER_DIR` ∪ `SOURCE_DATE_EPOCH`. GCC variables (`GCC_EXEC_PREFIX`, `COMPILER_PATH`) not tested: no GCC here [ASSUMED] |
| E5 | Time macros in system headers | 0 of 40 and 0 of 762 headers contain `__DATE__`, `__TIME__` or `__TIMESTAMP__` as a substring; abseil `config.h`: 0. [VERIFIED: grep] | Strict D-09 (no direct for any of the three) costs nothing for typical code |
| E6 | CMake `target_precompile_headers` flags (CMake 4.4.4, Ninja, clang) | PCH build: `-Winvalid-pch -Xclang -emit-pch -Xclang -include -Xclang <dir>/cmake_pch.hxx -x c++-header -o CMakeFiles/a.dir/cmake_pch.hxx.pch -c <dir>/cmake_pch.hxx.cxx`. Users: `-Winvalid-pch -Xclang -include-pch -Xclang <dir>/cmake_pch.hxx.pch -Xclang -include -Xclang <dir>/cmake_pch.hxx`. C target: same with `-x c-header` and `cmake_pch.h`. `REUSE_FROM` users point at the other target's `.pch`. [VERIFIED: experiment] | Allow list rejects any `-Xclang` value not on the list, `-x *-header`, `-include-pch`, `-emit-pch`, `-fpch-*`, `-fmodules*`. Note: clang `-E` with `-include-pch` re-emits the PCH's source headers with line markers, so the text holds them; still not allowed (D-07) |
| E6b | Owner projects | SQLite (`clang2rust/temp/sqlite-bench/compile_commands.json`, 281 entries): only `-D`, `-I`, `-c`. clang2rust CMake: no `target_precompile_headers`. clang2rust build dir is gone, so its flags were not tallied. LLVM 22 headers: 7 files match ccache's `#\s*embed` (comments such as `/// Stores data related to a single #embed directive.`), 0 files have `#embed` at the start of a line, `__has_embed` only in comments. [VERIFIED: grep] | Scan for a **directive** (`#` first on its line) — ccache's anywhere-scan is why ccache got 32 of 377 direct hits on clang2rust |
| E7 | Line-marker spelling | `-I inc1 -I./inc2`: `# 1 "./inc2/a.h"`, `# 1 "./inc2/sub/b.h"`; quoted relative to includer: `# 1 "src/../x/xx.h"`, `# 1 "src/inner.h"`, `# 1 "src/sib.h"`; system: full path with flag `3`. A duplicate `-I` spelling (`<abs>/../inc2`) was dropped. **Ambiguity:** an angle `#include <inner.h>` found through `-Isrc` gives the same marker `# 1 "src/inner.h" 1` as a quoted include from `src/ang.c`; with absolute `-I` and source, both give `/.../src/inner.h`. [VERIFIED: experiment] | Marker path = search dir as spelled + `/` + spelling, but the dir is not unique: consider **every** (dir, rest) split that prefixes the marker |
| E8 | Built-in search list (`clang++ -x c++ -E -v ... /dev/null`) | Nonexistent `-iquote q -isystem sys -idirafter after` are dropped from the printed list. Order: `inc1`, `/usr/local/include`, `.../MacOSX.sdk/usr/include/c++/v1`, `.../usr/lib/clang/21/include`, `.../MacOSX.sdk/usr/include`, `.../CommandLineTools/usr/include`, two framework directories. [VERIFIED: experiment] | User dirs come from the args (so nonexistent ones are checked too); built-in dirs from a `-v` probe. `/usr/local/include` (Homebrew on Intel macs) can shadow SDK headers |
| E9 | ninja and make with a wrong `.d` target | ninja 1.13.2 `deps = gcc`: accepts `other/a.o: a.c h.h` for output `a.o`, `ninja -n` no work, `ninja -t deps` lists `h.h`. make 3.81 with `-include a.o.d`: after `touch h.h`, `make -q all` exits 0 (no rebuild). [VERIFIED: experiment] | A wrong target is a stale build under make. The target rewrite is required |

## Architecture Patterns

### System Architecture Diagram

```
compile request (client -> server, env with SCCACHE_BASEDIRS from CppPaths hook)
        |
        v
 c.rs generate_hash_key
        |
        +--> decide(args, env, config) ----- NotAllowed(reason) ----------------------+
        |        (allow list, time-macro/embed/incbin scan of source, rule K,          |
        |         SCCACHE_DIRECT=false, cache control)                                  |
        |                                                                              |
        +--> direct key = H(compiler, lang, FORMAT_VERSION, args - basedirs,           |
        |        dep-flag names, cwd - basedirs, env union, input path, source digest) |
        |                                                                              |
        +--> storage.get_preprocessor_cache_entry(key)                                 |
        |        Err / unreadable -> miss(Fault)        None -> miss(NoEntry)          |
        |        entry -> lookup_result_digest(memo, tree_root):                       |
        |            digests (FileDigests memo) + search-list stats + probes           |
        |            none match -> miss(Changed)                                       |
        |            match -> result key R                                             |
        |                 verify off: return HashResult(R, not preprocessed) --> (A)   |
        |                 verify on : remember R, fall through                         |
        v                                                                              v
   preprocess (-E, no -P) ---> parse markers: include list + spellings + system flag;
        |                       scan each include text (time macros, #embed, probes)
        |                       any "no" -> no entry (NotAllowed reason recorded)
        v
   result key K (normal key over text)
        |   verify on and R given: R == K -> VerifyOk ; R != K -> Mismatch:
        |        log(source, R, K, reason), count, storage.remove_preprocessor_cache_entry
        v
   storage.put_preprocessor_cache_entry(key, entry{K, includes, search list, probes})
        |   SccacheStorage: pending[K] += (key, bytes)   (no I/O, never fails)
        v
   HashResult(K, preprocessed) --> (A)
(A) compiler.rs: storage.get(K)
        hit  -> SccacheStorage flushes pending[K] -> ordered writer -> Cache::put("sccache-direct")
             -> extract outputs: .d first (unmangle root, rewrite target), then object
                (extract error on a direct hit -> miss, compile; never retcode -2)
        miss -> compile -> storage.put(K) -> stored? flush pending[K] : drop pending[K]
```

### Recommended file layout of the change

```
third_party/sccache/src/
├── compiler/preprocessor_cache.rs   # FORMAT_VERSION 3, entry: search list, spellings, probes,
│                                     #   results keyed by (key, ValidFor); FileDigests type;
│                                     #   env union; cwd + dep flags in the key
├── compiler/c.rs                     # decision fn, marker spelling, verify, outcome callback
├── compiler/direct_rules.rs (new)    # allow list + directive scanner (#embed, __has_include)
├── compiler/compiler.rs              # 1287db4b + target rewrite + extract error = miss
├── compiler/gcc.rs                   # register "d" output for -MD without -MF; dep target
├── cache/storage.rs                  # trait: file_digests(), record_direct(), remove entry
└── server.rs                         # new ServerStats counters
crates/slicecache-sccache/src/lib.rs  # 3 methods, pending map, ordered writer, counters
crates/slicecache/src/{config.rs, sccache_main.rs, daemon.rs, lib.rs, late_cache.rs}
crates/slicecache-api/src/lib.rs      # Stats: direct fields with #[serde(default)]
crates/slicecache/tests/direct.rs (new), tests/help.rs, tests/config.rs; docs/setup.md, docs/cpp.md
```

### 1. How the fork runs direct mode today (question 1)

**Trait** (`third_party/sccache/src/cache/storage.rs:150-184`, `#[async_trait] pub trait PreprocessorCacheStorage: Send + Sync` at line 154) [VERIFIED: sed of 140-190]: `preprocessor_cache_mode_config()` defaults to `PreprocessorCacheModeConfig::default()`; `get_preprocessor_cache_entry(&self, _key: &str) -> Result<Option<Box<dyn crate::lru_disk_cache::ReadSeek>>>` defaults to `Ok(None)`; `put_preprocessor_cache_entry(&self, _key: &str, _preprocessor_cache_entry: PreprocessorCacheEntry) -> Result<()>` defaults to `Ok(())`. `pub trait Storage: CacheStorage + PreprocessorCacheStorage {}`.

**Config** (`third_party/sccache/src/config.rs:262-307`) [VERIFIED: read]: fields `use_preprocessor_cache_mode`, `file_stat_matches`, `use_ctime_for_stat`, `ignore_time_macros`, `skip_system_headers`, `hash_working_directory`; derive `Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize` with `#[serde(deny_unknown_fields)]` and `#[serde(default)]`. Default: `use_preprocessor_cache_mode: false, file_stat_matches: false, use_ctime_for_stat: true, ignore_time_macros: false, skip_system_headers: false, hash_working_directory: true`. `activated()` sets only `use_preprocessor_cache_mode: true`. Note: `hash_working_directory` only feeds a local digest in `process_preprocessed_file` that is never used for a key, so today **no** cwd is in the direct key.

**DiskCache reference** (`third_party/sccache/src/cache/disk.rs:238-276`) [VERIFIED: read]: returns its stored config; get = `open_entry(...).ok()` (any error is `None`); put refuses read-only, writes `serialize_to` into an LRU file.

**`c.rs::generate_hash_key`** (lines 408-810) [VERIFIED: read]:
1. `start_of_compilation = SystemTime::now()` (a wall clock; inject it too, see 7).
2. `use_preprocessor_cache_mode` = config on, not `too_hard_for_preprocessor_cache_mode` (only `-Xpreprocessor` and `-Wp` set it in `gcc.rs:543`), language needs preprocessing, and env `SCCACHE_DIRECT` not `false/off/0`.
3. Rule K: `path_defines::as_written_before_text` → no key.
4. `preprocessor_cache_entry_hash_key(...)` hashes compiler digest, `plusplus`, `FORMAT_VERSION`, language, `multiarch-per-pass`, `hash_arguments(preprocessor_args + arch_args + common_args, basedirs)`, extra hashes, assembler digest, the env vars in its own `CACHED_ENV_VARS`, the input path with basedirs stripped, and the input digest (returns `None` for `__TIME__`; date/timestamp adjust the digest).
5. `tree_root = compilation_tree_root(input, cwd, basedirs)` (the basedir that holds the input, else the cwd).
6. Lookup: `storage.get_preprocessor_cache_entry(key).await?` (**an `Err` propagates and fails the hash**), `read_preprocessor_cache_entry` (unreadable = `None`), `lookup_result_digest(config, tree_root)`. Hit → returns `HashResult { key, is_locally_preprocessed: false, direct_cache_type: DirectCacheType::Hit }` at once.
7. Miss → `preprocess(..., use_preprocessor_cache_mode)`; with the mode on, clang gets no `-P` (`clang.rs:128-132`: `if preprocessor_cache_mode { vec![] } else { vec!["-P".to_string()] }`), so the text has line markers.
8. `process_preprocessed_file` parses markers, calls `remember_include_file` for each (stat, `include_is_too_new` with `>=` against the start time, read + `Digest::reader_sync_time_macros`, `__TIME__` → stop), and stops on `.incbin` or the clang offload bundle magic. Returns `false` → `preprocessor_key = None`.
9. Rule K on the text, `holds_basedir` → `preprocessor_key = None`.
10. Normal key `HashKeyParams::...compute()`.
11. If key and `!include_files.is_empty()`: a **new** entry with one result (`add_result(start, &key, files, &basedirs, tree_root)`) and `storage.put_preprocessor_cache_entry(...).await` (awaited; errors only logged).

**Entry format** (`preprocessor_cache.rs`) [VERIFIED: read]: `const FORMAT_VERSION: u8 = 2;` (line 50), one version byte + bincode of `PreprocessorCacheEntry { number_of_entries: usize, results: BTreeMap<String, ResultEntry> }`; `ResultEntry { valid_for: ValidFor, includes: Vec<IncludeEntry> }`; `ValidFor { AnyTree, Tree(Vec<u8>), NoTree }`; `IncludeEntry { path: OsString, digest: String, file_size: u64, mtime: Option<Timestamp>, ctime: Option<Timestamp> }`. Limits: `MAX_PREPROCESSOR_CACHE_ENTRIES: usize = 100`, `MAX_PREPROCESSOR_CACHE_FILE_INFO_ENTRIES: usize = 10000`. `add_result` stores mtime/ctime only when both are older than the compile start; `result_matches` uses them only with `file_stat_matches` (default false) — so D-13 (write `None`) changes no behaviour, only bytes.

**`FILE_DIGESTS`** (`preprocessor_cache.rs:545-551`) [VERIFIED: read]: `pub(super) static FILE_DIGESTS: LazyLock<Mutex<HashMap<PathBuf, CachedFileDigest>>> = LazyLock::new(Default::default);`, `const MAX_CACHED_FILE_DIGESTS: usize = 100_000;` (cleared when reached), `const MIN_CACHED_FILE_AGE: Duration = Duration::from_secs(2);`. Key check: `FileStat { len, mtime, ctime, dev, ino }` equal; remembered only if `is_settled(now)` (mtime and ctime older than `now - 2 s`) and the stat did not change during the read. Used by `file_digest` → `file_digest_at(path, lstat, SystemTime::now())`, which the key function (input file) and `result_matches` (includes on lookup) call. `remember_include_file` (write path) reads without the memo.

**Racy-timestamp rule**: two parts. (a) Write: `include_is_too_new` — an include whose mtime or ctime is `>=` the compile start gives no entry. (b) Memo: a digest is only remembered for a file settled for 2 s.

### 2. What `SccacheStorage` must add (DIR-01, D-11, D-12)

```rust
// crates/slicecache-sccache/src/lib.rs  (sketch; "sccache-direct" is the D-12 name)
const DIRECT: &str = "sccache-direct";   // Namespace::parse: 1..=32 of a-z 0-9 '-' '_'

impl PreprocessorCacheStorage for SccacheStorage {
    fn preprocessor_cache_mode_config(&self) -> PreprocessorCacheModeConfig {
        self.direct.config   // default() when direct_mode is off; activated() + verify flag when on
    }
    async fn get_preprocessor_cache_entry(&self, key: &str) -> anyhow::Result<Option<Box<dyn ReadSeek>>> {
        // Err on a fault: the fork (changed) turns Err into miss(Fault) and counts it.
        Ok(self.load(DIRECT, key).await?.map(|b| Box::new(Cursor::new(b)) as Box<dyn ReadSeek>))
    }
    async fn put_preprocessor_cache_entry(&self, key: &str, entry: PreprocessorCacheEntry) -> anyhow::Result<()> {
        // No I/O here: the fork awaits this before the compile starts.
        self.pending.add(entry.result_keys(), key, entry)   // bounded, never fails
    }
    fn remove_preprocessor_cache_entry(&self, key: &str) { self.writer.send(Remove(key)) } // new trait fn
    fn file_digests(&self) -> Option<&FileDigests> { Some(&self.digests) }                   // new trait fn
    fn record_direct(&self, outcome: DirectOutcome) { self.counters.add(outcome) }          // new trait fn
}
```

- **Result key accessor (fork):** `PreprocessorCacheEntry.results` is private. Add `pub fn result_keys(&self) -> impl Iterator<Item = &str>` (the fork entry built in `c.rs:755` has exactly one).
- **Pending map (discretion, recommended shape):** `Mutex<VecDeque<Pending>>` or `HashMap<String /*result key*/, Vec<(String /*direct key*/, Bytes)>>` plus insertion order; bound 1024 entries, drop the oldest, count `direct_pending_dropped`. Serialize the entry at `add` time (`serialize_to(Vec)`), so the map holds bytes.
- **Flush points:** (1) `CacheStorage::put(key, ..)` after `save(PLAIN, ..)` **stored** the entry; (2) `CacheStorage::get(key)` returned a hit (a direct miss followed by a preprocessed hit never calls `put`). On a failed compile nothing flushes; the bound drops it.
- **`save` must report "stored"**: today `Ok(()) | Err(Error::Full) => ()` (lib.rs:73-77) hides a refused put. Return `Stored | Refused`; on `Refused` drop the pending entries for that key (else a direct entry would point at nothing).
- **Ordered detached writer:** one task, owned by `SccacheStorage`, fed by an mpsc channel; it awaits `cache.put(DIRECT, ..)` in order. Ordering matters for verify's remove (an empty entry) followed by the new entry of the same key. Spawn it in `SccacheStorage::new` (called under `runtime.enter()` in `sccache_main.rs::storage`). With lazy durability (phase 12 default) the put acks after the write, before the sync, so no sync is in any compile's path. A full queue drops (counted), never blocks.
- **Remove:** `Cache` has only `async fn get(&self, key: &EntryKey) -> Option<Hit>;`, `async fn put(&self, key: &EntryKey, len: Option<u64>, body: BodyStream) -> Result<()>;`, `async fn stats(&self) -> Result<Stats>;` [VERIFIED: slicecache-api/src/lib.rs:483-494]. Implement remove as a put of a **1-byte tombstone** whose version byte is not `FORMAT_VERSION` (`PreprocessorCacheEntry::read` returns `Err(Error::UnknownFormat(..))` for it, and `read_preprocessor_cache_entry` turns that into `None`) [VERIFIED: preprocessor_cache.rs `read`, c.rs:832-848]. Count a tombstone as miss(NoEntry), not Fault: reserve one byte value for it. Whether the engine accepts a zero-length body was not checked, so do not use an empty body. No API change.
- **Client-side mode** (`server.rs:1118-1147`, `StorageGetPreprocessorEntry` / `StoragePutPreprocessorEntry`): the client stores results with `put_raw`/`get_raw` (namespace `sccache-zstd`), which never flush the pending map. slicecache does not use client-side mode (SUMMARY: rejected); state it as unsupported with direct mode, or flush in `put_raw`/`get_raw` too.
- **Get on a fault:** `load` returns `Err` for a body error; return it as `Err` (the fork maps it to a counted miss). Also cap the length before loading (`hit.len` > 16 MiB → miss) for Pitfall 7 hygiene.

### 2b. The two settings (D-01, D-02)

- Both are read only by the sccache server when it starts (in `sccache_main.rs::storage`, from `config::from_environment()`), never by a `slicecache` command. So follow the `NO_FLAG` pattern of `config.rs` (entries with `name`, `about`, `no_flag`, `key`, `default`): no flag, and the help says why, for example "the sccache server reads it when it starts, from its environment or the config file". Add `direct_mode: Option<bool>` and `verify_direct: Option<bool>` to `FileConfig` (it is `#[serde(deny_unknown_fields)]`), fields to `Config`, rows to the `docs/setup.md` table with `none, because ...` in the flag cell (`tests/help.rs` asserts that form), and both env names to `SERVER_SETTINGS` (a test checks every name is in `SERVER_SETTINGS` or `NOT_FOR_THE_SERVER`). The current `SERVER_SETTINGS` is `[&str; 9]` and `NO_FLAG` is `[NoFlag; 3]` [VERIFIED: grep -n config.rs:181, 226]; both lengths grow.
- `verify_direct` reaches the fork as a **new field of `PreprocessorCacheModeConfig`** (for example `verify: bool`). That struct is `#[serde(deny_unknown_fields)]` and `#[serde(default)]` [VERIFIED: sed of third_party/sccache/src/config.rs:258-262] and is sent to clients in `StorageHandshakeInfo` (`server.rs:1085`), so give the field a default of `false` and keep client and server from the same build (they are one binary here).

### 3. Keep direct entries local (phase 17 shares them)

`Engine::get` asks peers after a local miss (`engine.rs:445-460`), and `impl PeerService for Engine` (`fetch.rs:243-261`) offers any key. In `daemon.rs` the parts are injected: `peers: Arc::new(AskAllPeers(transport.clone())),` (line 129) and `let service: Arc<dyn PeerService> = engine.clone();` (line 147) [VERIFIED: grep -n crates/slicecache/src/daemon.rs]. Wrap both at the composition root: a `LocalOnly` `PeerLookup` that returns no candidates for namespace `sccache-direct`, and a `PeerService` wrapper whose `offer` returns `Ok(None)` for it. No core change. Test: two sandboxes with a group key; machine B's direct get of A's entry is a miss and no traffic.

### 4. Verify mode in the fork (question 2, D-02, D-03, D-04)

Least change, all in `generate_hash_key`:

```rust
// c.rs (sketch)
let mut verify_against: Option<String> = None;
if let Some(r) = hit {
    if !config.verify_direct {
        storage.record_direct(DirectOutcome::Hit);
        return Ok(HashResult { key: r, /* as today */ direct_cache_type: DirectCacheType::Hit, .. });
    }
    verify_against = Some(r);          // fall through to the preprocessor
}
// ... preprocess, include list, key K as today ...
match verify_against {
    Some(r) if r == key => { storage.record_direct(DirectOutcome::VerifyOk);
                             /* do not rewrite the entry */ preprocessor_key = None; }
    Some(r) => { warn!("direct mismatch: {input}: entry {r}, preprocessed {key}: {reason}");
                 storage.record_direct(DirectOutcome::VerifyMismatch);
                 storage.remove_preprocessor_cache_entry(&direct_key);
                 /* keep preprocessor_key: the new entry (K) is written after K is stored */ }
    None => {}
}
// HashResult uses `key` (preprocessed), is_locally_preprocessed: true
```

- The compile always uses `K` when verify is on (ccache rule). `is_locally_preprocessed: true`, so the `.d` written by the preprocessor run stays and is not overwritten from the cache (`compiler.rs` filter of key `d`).
- **Likely reason** for the log: compare the entry's include list for `r` with the fresh include list: new files, missing files, changed digests, and the search-list candidates that now exist. Add `PreprocessorCacheEntry::explain(&self, result_key, fresh: &HashMap<PathBuf, String>) -> String` in the fork.
- **Counters (discretion on names):** one `DirectOutcome` enum reported through a new defaulted trait method `fn record_direct(&self, _: DirectOutcome) {}` on `PreprocessorCacheStorage`: `Hit`, `Miss(NoEntry | Changed | NotAllowed(Reason) | Fault)`, `VerifyOk`, `VerifyMismatch`. `SccacheStorage` adds them to an owned `DirectCounters` (atomics) that the composition root also gives to the `Counted` wrapper in `late_cache.rs` (the same pattern as `EarlyMisses`: `stats.misses += self.early.0.load(Relaxed)`), so `slicecache stats` prints them. Add `#[serde(default)]` fields to `slicecache_api::Stats` (as `lost_puts`/`pending_puts` did) and lines in `crates/slicecache/src/lib.rs` (`line("lost puts", ..)` pattern). For `sccache --show-stats`, add `ServerStats` (`pub struct ServerStats`, server.rs:1954) fields next to `direct_cache_hits`/`direct_cache_misses` (`server.rs:1970-1974`) for verify checks and mismatches; misses-by-reason can stay in `slicecache stats` only.
- REQUIREMENTS DIR-05 says "a sample"; D-02 (newer, owner) says every hit. Follow D-02.

### 5. The decision function and the rules (D-05, D-07, D-08, D-09, D-10)

Make the answer a value that can only go down: `Allowed → NotAllowed(reason)`. Reads need `Allowed` at lookup; the entry write needs `Allowed` at write time; once `NotAllowed`, no read and no write for this compile, and the reason is counted (this is the ccache 4.4 #935 lesson in PITFALLS 2).

Before the lookup (args, env, source text):
- **Allow list (D-07).** Walk the arguments that reach the compiler (after the CppPaths hook). Allow by family, deny inside the family:
  - allowed: `-c`, `-o`, `-I`, `-iquote`, `-isystem`, `-idirafter`, `-D`, `-U`, `-include <hdr>`, `-imacros`, `-std=`, `-O*`, `-g*`, `-W*` (not `-Wp,`), `-w`, `-pedantic*`, `-m*`, `-arch`, `-target`/`--target`, `-isysroot`, `--sysroot`, `-stdlib=`, `-pthread`, `-pipe`, `-MD`, `-MMD`, `-MF`, `-MT`, `-MQ`, `-MP`, `-x c|c++|objective-c|objective-c++|assembler-with-cpp`, `-f*` except the deny list, the prefix-map flags the hook adds;
  - denied (NotAllowed): `-x *-header`, `-emit-pch`, `-include-pch`, `-fpch-*`, `-fmodules*`, `-fmodule-*`, `-fcxx-modules`, `-fimplicit-modules`, `-fprebuilt-module-path*`, `-fbuiltin-module-map`, `-ivfsoverlay`, `--embed-dir*`, `-iprefix`/`-iwithprefix*`/`-iwithsysroot`, `-I*.hmap` (header maps), `-F`/`-iframework` (frameworks not modelled in v1, see 6), `-Xpreprocessor`, `-Wp,*`, `-MG`, `-H`, `-save-temps`, any `-Xclang <v>` (v1 allow list for `-Xclang` values is empty), any `@file`, and **any flag not on the allowed list**.
  - store the list as a sorted static table of `(prefix, kind)` in a new fork module (`direct_rules.rs`); a `const` table is not mutable state.
- **Any argument that contains `__DATE__`, `__TIME__` or `__TIMESTAMP__`** (`-DBUILD=__TIME__`): NotAllowed. The source scan cannot see them.
- **Implicit PCH (PITFALLS 6):** for each `-include F`, if `F.pch` or `F.gch` exists next to `F`, NotAllowed (GCC and clang may use it in place of `F`).
- **Source text scan** (extends `TimeMacroFinder`): `__TIME__`, `__DATE__`, `__TIMESTAMP__` (strict D-09; ccache disables direct only for `__TIME__` and hashes the date/mtime for the other two — see `hashutil.cpp` `hash_source_code_file`; D-09 is stricter and E5 shows it costs nothing), `#embed` as a directive (first non-blank of a logical line is `#`, then blanks, then `embed` followed by a non-identifier char; treat `#` followed by `/*` as found), `__has_embed` on a directive line, `__has_include_next` on a directive line, `__has_include` with a non-literal argument on a directive line. A directive line continues over `\` + newline. Literal `__has_include("x")`/`(<x>)` → a recorded probe (below).
- **Env (D-10):** the direct key must hash the **union** of the normal key's list (`c.rs:1629-1652`, quoted below) and the direct list (`preprocessor_cache.rs:365-382`), plus `DEVELOPER_DIR` and `SOURCE_DATE_EPOCH`. Make it one shared list in the fork so the two cannot drift again; a unit test asserts `direct ⊇ normal`.
  - `c.rs` normal list [VERIFIED: c.rs:1635-1647]: `"SCCACHE_C_CUSTOM_CACHE_BUSTER", "CPATH", "C_INCLUDE_PATH", "CPLUS_INCLUDE_PATH", "OBJC_INCLUDE_PATH", "OBJCPLUS_INCLUDE_PATH", "MACOSX_DEPLOYMENT_TARGET", "IPHONEOS_DEPLOYMENT_TARGET", "TVOS_DEPLOYMENT_TARGET", "WATCHOS_DEPLOYMENT_TARGET", "SDKROOT", "CCC_OVERRIDE_OPTIONS", crate::dtlto::INPUTS_DIGEST_VAR`
  - direct list [VERIFIED: preprocessor_cache.rs:371-377]: `"SCCACHE_C_CUSTOM_CACHE_BUSTER", crate::dtlto::INPUTS_DIGEST_VAR, "CPATH", "C_INCLUDE_PATH", "CPLUS_INCLUDE_PATH", "OBJC_INCLUDE_PATH", "OBJCPLUS_INCLUDE_PATH"`
- **cwd (PITFALLS 4):** hash the cwd with basedirs stripped (so two clones still match) into the direct key. Cheap; closes the relative `-I.` from two cwds wrong hit.
- **Dependency flags:** hash the names `-MD`, `-MMD`, `-MP`, `-MG` and whether `-MF`/`-MT`/`-MQ` are given (not their values), as ccache does (`ccache.cpp` skips only the values of `-MF`, `-MQ`, `-MT`). Today `DepTarget` and `Output` are `continue` and `dependency_args` are hashed in neither key [VERIFIED: gcc.rs:552-557, c.rs:430-434].
- Raise `FORMAT_VERSION` to 3 (D-13) for the key and format changes; golden test for the direct key (same shape as `keys_of_fixed_inputs_do_not_change`, `c.rs:2107`).

On the write path (after preprocessing; reason recorded, no entry):
- an include is too new (existing), `__TIME__`/`__DATE__`/`__TIMESTAMP__` in any include (strict D-09; E5 found none in system headers, so no exemption is needed), a directive `#embed` or `__has_embed` in **any** include, system headers too (an embedded file is never in the include list), `__has_include_next` or a non-literal `__has_include` in a non-system include (only `__has_include` probes get the system-header exemption), `.incbin` (ccache rule: followed by anything but `(`) or `.include` in the text, a line-marker path that cannot be matched to a search dir, rule K, basedir in text, fewer recorded includes than marker files (PITFALLS 3: a partial `-E` output).
- On the lookup path the same scans run on the source; includes are covered by their digests (same digest ⇒ same text ⇒ same scan result as at write time).

### 6. Search-list check for shadowing and probes (question 4, D-06, D-08)

**What sccache #3110 and #2863 say** [VERIFIED: gh issue view]: #3110 (OPEN, sccache 0.21.0, macOS): `-Iinc1 -Iinc2`, `val.h` only in `inc2`; after `inc1/val.h` is created, sccache serves the object built with `inc2/val.h` (prints 11, not 99999). #2863 (CLOSED, fixed by PR #2868, in the fork as `ValidFor`): with `SCCACHE_BASEDIRS`, two checkouts that differ only in a header got each other's object, because the include list was checked against the first checkout's files.

**Design:**
- At write time build the ordered search list for this compile: the includer's directory (quoted includes; known from the marker stack: a `1` flag pushes, a `2` flag pops), `-iquote` dirs, `-I` dirs, `-isystem` dirs, the `CPATH`-family dirs, built-in dirs, `-idirafter` dirs. User dirs come from the **arguments** (nonexistent ones too: clang drops them from `-v`, E8). Built-in dirs come from one `<compiler> <include-relevant args> -x <lang> -E -v /dev/null` probe, memoized in an owned, bounded `SearchListMemo` keyed by (compiler digest, language, include-relevant args, cwd, env union) — injected like `FileDigests`, used only on a miss.
- For each include, take the **raw** marker path (before `normalize_path`) and find **every** dir `D[k]` in the list (includer dir first, then the angle list) such that the marker path is `D[k]` + `/` + rest (E7: clang spells it that way). Each match is one split `(k, spelling = rest)`. A "first match" rule is unsound: E7 shows a quoted include from the source folder and an angle include through `-I<source folder>` give the same marker; with the includer dir at index 0 the first match checks no earlier dir, so a new header in an earlier `-I` would be a wrong hit. This is the normal CMake layout (absolute paths, source folder also on `-I`), and nested `-I` dirs (`-Iinc -Iinc/sub`) have the same problem. If no split matches: NotAllowed("include not modelled").
- For every split `(k, spelling)` and every earlier dir `D[j]`, `j < k`: stat `D[j]/spelling` at write time. Record the `(j, spelling)` pairs where it is **absent** (normally all). This rule handles `#include_next` and an angle include whose includer dir has a same-named file: those candidates existed and were not chosen, so their presence is not a change. Checking all splits only adds false misses (a quoted include read as angle), never a wrong hit.
- For each literal `__has_include` probe in a non-system file: walk the list; record `found at k` or `not found` and the absent candidates before `k` (all dirs if not found). Same rule; a candidate that exists with mtime/ctime `>=` compile start → no entry (race with the preprocessor, same as `include_is_too_new`).
- Store in `ResultEntry`: the search list (dirs under the tree root stored relative, as include paths are) and, per include/probe, `(spelling, k, absent: Vec<u16>)`.
- On a hit (`result_matches`): after the digest checks, stat `D[j]/spelling` for each recorded absent `j`; any existing → miss(Changed, "shadowed by ..."). For a not-found probe: any dir now has it → miss.
- **System headers:** probes inside system headers (marker flag `3`) are exempt (residual risk: a new user header with a probed system name; verify mode counts it). The shadow check still applies to system **includes** against earlier dirs (user dirs and `/usr/local/include` precede the SDK on this Mac).
- **Frameworks:** a marker under a framework dir (`X.framework/Headers/Y`) has spelling `X/Y`. v1: `-F`/`-iframework` are not on the allow list, and an include resolved through an SDK framework dir gets spelling `X/Y` and is checked against earlier non-framework dirs; if this mapping fails → NotAllowed.
- Cost on a hit: stats = includes × earlier dirs. `<vector>`+`<string>` has 762 headers; with ~5 earlier dirs that is ~3,800 `stat` calls, a few ms against the 88-102 ms preprocess (ARCHITECTURE measured). Measure in phase 16.

### 7. The `.d` file (question 5, D-15, DIR-03)

**`1287db4b`** ("Improve basedir support for dependency files (#3087)", Avi Kivity, 2026-12-17): factors `write_output()` out of `CacheRead::extract_objects`; generalizes `strip_basedirs` to `replace_basedirs`; stores the `.d` with the compilation's tree root replaced by the marker `b"\0SCCACHE_BASEDIR\0"` (`mangle_depfile`) and puts this compile's root back on extraction (`unmangle_depfile`; returns `None` — treated as a miss — when the `.d` holds the marker but the compile has no tree root or the root needs make escaping: any of space, tab, `#`, `$`); `CCompilation` gets `tree_root` and `depfile_root()`; the depfile is extracted before the other objects; `CACHE_VERSION` goes from `b"14"` to `b"15"`. Files: `docs/Local.md`, `src/cache/cache_io.rs`, `src/cache/utils.rs`, `src/compiler/{c,compiler,preprocessor_cache}.rs`, `src/util.rs`, `tests/system.rs` (641+, 73-). [VERIFIED: git show]
- The fork's current value [VERIFIED: c.rs:1626]: `pub const CACHE_VERSION: &[u8] = b"14";`.
- **Cherry-pick simulation** (`git merge-tree --write-tree --merge-base=1287db4b^ HEAD 1287db4b`): auto-merges `cache_io.rs`, `c.rs`, `util.rs`; **3 conflict hunks in `compiler.rs`**: (1) the `use` lines (`out_dir::OutDirCheck` vs `mangle_depfile, unmangle_depfile` — keep both); (2) the hit extraction (keep the fork's `extract_start` timing log lines, call `extract_outputs(entry, filtered_outputs, depfile_root.clone(), &pool)`, keep the `Ok(false)` → miss branch); (3) the miss put (keep the fork's `async` block with `link_report` and `out_dir_check`; replace its first call with `outputs_to_cache_entry(outputs, storage.plain_entries(), depfile_root, &pool)`). **Semantic conflict:** upstream's `outputs_to_cache_entry` calls `CacheWrite::from_objects(outputs, pool)`; the fork's is `from_objects(objects, plain: bool, pool)` (`cache_io.rs:272-281`), so add the `plain` parameter. `put_object` already honours `plain` (`cache_io.rs:308-327`). [VERIFIED: merge-tree + grep]
- Then `keys_of_fixed_inputs_do_not_change` must be updated (the version is in the key), and every stored C/C++ entry is cold once.

**Target with a changed `-MT` / object path:** not fixed by `1287db4b`. The fork gives the preprocessor an explicit target when a `-MD`-style flag is present: `dependency_args.push(dep_flag); dependency_args.push(dep_target.unwrap_or_else(|| output.clone().into_os_string()));` (`gcc.rs:746-748`), and `Some(DepTarget(s)) => { dep_flag = ...; dep_target = Some(s.clone()); }` keeps only the last `-MT`/`-MQ` (`gcc.rs:432-435`); `DepTarget`, `Output` are `continue` in the hashed-args loop (`gcc.rs:552-557`) [VERIFIED: sed of gcc.rs 420-445, 530-570, 725-810]. None of it is hashed. Not reproduced through sccache: the D-15 test will show it. Recommended code (expected to be needed; the test goes first per D-15): after `unmangle_depfile`, replace the text before the first `": "` with this compile's target, as ccache does [VERIFIED: ccache-src `src/ccache/core/resultretriever.cpp:254-260`]: `-MT` value raw, `-MQ` value make-quoted, else the `-o` path. Expose it as `Compilation::depfile_target()` next to `depfile_root()`.

**Other `.d` gaps found:**
- `-MD`/`-MMD` without `-MF`: the fork adds `-MF <output>.d` to the preprocess but registers no `"d"` output (`gcc.rs:750-763`: `if let DepArgumentRequirePath::Missing = need_explicit_dep_argument_path { dependency_args.push(OsString::from("-MF")); dependency_args.push(Path::new(&output).with_extension("d").into_os_string()); }` and then `outputs.insert("d", ...)` only `if let Some(path) = dep_path`) [VERIFIED: sed of gcc.rs 725-810], so a direct hit writes no `.d` (sccache #3248). Register `"d"` for the implicit path too.
- **A direct hit whose result entry lacks an output fails the build:** `extract_objects` returns `Err` for a missing non-optional object (`cache_io.rs:203`), `compiler.rs` propagates it (`}?;`), `server.rs` answers `res.retcode = Some(-2)`, and the client exits with it (`commands.rs:543-545`). Hashing the dep-flag names in the direct key is not enough (a result stored by a compile without `-MD` can be reached by a direct entry flushed on a `get` hit). Fix in the fork: on a direct hit, any extraction error is `CacheLookupResult::Miss(MissType::CacheReadError)` and the compile runs; count it as miss(Fault).
- Write order: `extract_outputs` writes the depfile first, then the objects (upstream). Keep it.

### 8. Across folders on one machine (question 6, D-16, DIR-06)

- The CppPaths hook sets `SCCACHE_BASEDIRS` per compile: the project root (two spellings), the cwd when outside the root, each extra root (two spellings); it adds `-ffile-prefix-map=<root>=.` [VERIFIED: cpp_paths.rs:1-31]. `compile_basedirs(env, configured)` takes the compile's value (`config.rs:1400-1425`).
- The direct key strips basedirs from args and the input path, so folder two computes the same key. Include paths under the tree root are stored relative and re-rooted at the lookup's tree root (`relativize_include`, `IncludeEntry::path_in`). System headers stay absolute (same machine: right).
- **Includes under another basedir pin the result** (`ValidFor::Tree(root)`): this is every header under an **extra root** and every header under an **out-of-tree build dir** (generated headers). Folder two then misses, its preprocessed hit flushes a new single-result entry that pins folder two, and folder one misses next time: ping-pong. Recommended: (1) results keyed by `(result key, ValidFor)` and merged on flush (the ordered writer reads the current local entry, adds the result, writes; bounded by the existing 100-result limit); (2) the hook passes extra roots to the fork separately (for example `SCCACHE_SHARED_BASEDIRS`), and an include under a shared basedir is stored absolute and not pinned (on one machine an extra root is the same folder for every clone). Test both.
- The `.d`: `1287db4b` re-roots only the tree root; a `.d` path under an extra root stays absolute (right on one machine).
- `holds_basedir` already drops the entry when a basedir stays in the preprocessed text.

### 9. `FILE_DIGESTS` as an owned value (question 7, D-14, DIR-07)

```rust
// fork: preprocessor_cache.rs (sketch)
pub trait FileClock: Send + Sync { fn now(&self) -> SystemTime; }
pub struct SystemFileClock;                       // production
pub struct FileDigests { map: Mutex<HashMap<PathBuf, CachedFileDigest>>, max: usize,
                         clock: Arc<dyn FileClock> }
impl FileDigests {
    pub fn new(max: usize, clock: Arc<dyn FileClock>) -> Self { .. }
    pub fn file_digest(&self, path: &Path, lstat: Option<&Metadata>) -> anyhow::Result<(String, TimeMacroFinder)>
        { /* body of file_digest_at with now = self.clock.now() */ }
}
// PreprocessorCacheStorage: fn file_digests(&self) -> Option<&FileDigests> { None }  (None = always hash)
```

- Pass it to `preprocessor_cache_entry_hash_key` (input) and `lookup_result_digest` → `result_matches` (includes). `DiskCache` owns one `FileDigests` built where the fork builds `DiskCache` (the fork's own composition), so stock behaviour stays.
- **Clock bridge:** `slicecache_api::Clock::now()` is a `Duration` since the clock was made (`fn now(&self) -> Duration;`, slicecache-api/src/lib.rs:267-276), and `SystemClock` is `pub struct SystemClock(Instant);` with `now()` = `self.0.elapsed()` (slicecache-core/src/clock.rs:10-21) [VERIFIED: grep output of those lines]. `is_settled` compares file mtimes with **wall** time. Do not anchor an `Instant` clock to wall time in production: on macOS Rust's `Instant` is believed not to advance during system sleep [ASSUMED], so after a sleep the anchored time falls behind, recent headers look "too new", and no entries are written. So the fork's injected `FileClock` reads wall time in production (`SystemFileClock` = `SystemTime::now()`), built in `sccache_main.rs::storage` and passed to `SccacheStorage`; tests inject a fake `FileClock` (a `VirtualClock` plus a fixed wall anchor is fine in tests) and move it forward to make a file "settled". Use the same `FileClock` for `start_of_compilation`.
- Bound: keep `max = 100_000` with clear-on-full (existing behaviour) or an LRU; not persisted. Extend `CachedFileDigest` with the new scan flags (`found_embed`, probes) so a memo hit keeps them.
- The fork tests that use `FILE_DIGESTS` directly (`use super::digest_cache::{FILE_DIGESTS, file_digest_at};` in the test module) move to a local `FileDigests` instance; this also removes shared state between parallel tests.

### Anti-Patterns to Avoid

- **Awaiting a store put inside `put_preprocessor_cache_entry`:** the fork awaits it before the compile (`c.rs:770`). Only queue.
- **Flushing a pending entry after a refused (`Full`) put:** gives a direct hit to a missing result.
- **Scanning `-E` output for `#embed`:** it is expanded (E1).
- **`#embed`/`__has_embed` substring scan anywhere:** LLVM comments make it a false "not allowed" on clang2rust (E6b).
- **Treating every `__has_include` as not allowed:** loses abseil and all C++ (E2b).
- **`sleep` in tests to make timestamps differ:** use `File::set_times` for mtime and the injected clock for the memo age.
- **Counting the direct put in existing `puts` waits:** with direct mode on, a miss makes two puts (result + direct). Existing tests that `wait_for("puts", n)` must not run with the switch on, or must wait on a new direct counter.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| `.d` re-rooting | own rewriter | cherry-pick `1287db4b` (`mangle_depfile`/`unmangle_depfile`) | Upstream-reviewed; NUL marker cannot collide; refuses make-escaped roots |
| `.d` target | parse make syntax | ccache's rule: replace text before the first `": "` | Field-tested (`resultretriever.cpp`) |
| Entry storage, eviction, peers | own table | a new namespace in the existing engine (`sccache-direct`) | Index, eviction, durability, BLAKE3 checks already apply |
| Removal | a `remove` API in `Cache` | put an empty entry (reads as "no results") | No API change; ordered writer keeps the order |
| Built-in include dirs | hard-coded SDK paths | `-E -v` probe, memoized | Depends on flags, SDK, toolchain |
| Wall time in tests | `sleep` | `VirtualClock` + anchor, `File::set_times` | Owner rule: wait on state |

**Key insight:** the risky part is not storage; it is every input the preprocessor reads that its output does not name (probes, `#embed`, search-order misses, env, cwd, dependency flags). Each gets either a recorded check or "not allowed".

## Runtime State Inventory

Not a rename phase, but the switch changes stored keys:

| Category | Items Found | Action Required |
|----------|-------------|-----------------|
| Stored data | All `sccache-plain` C/C++ entries in user stores become unreachable once: `CACHE_VERSION` 14→15 (`1287db4b`) and, when direct mode is on, the text without `-P`. Old entries age out by LRU | None (cold once); say it in the release notes |
| Live service config | None — verified: no service config holds these keys | None |
| OS-registered state | A running sccache server keeps its settings until restart (docs/setup.md) | Docs: stop the server to change `direct_mode` |
| Secrets/env vars | New names `SLICECACHE_DIRECT_MODE`, `SLICECACHE_VERIFY_DIRECT` | Add to `SERVER_SETTINGS` (`config.rs`; a test checks every name is in `SERVER_SETTINGS` or `NOT_FOR_THE_SERVER`) |
| Build artifacts | The fork submodule pointer | Bump after the fork branch is pushed |

## Common Pitfalls

### Pitfall 1: Direct key narrower than the normal key
**What goes wrong:** a direct hit hands back a result key computed under other env/flags. **Why:** two env lists drifted (finding 1); dep flags, cwd not hashed. **Avoid:** one shared env list; test `direct ⊇ normal`; cwd and dep-flag names in the key. **Warning sign:** verify mismatch after an SDK or deployment-target change.

### Pitfall 2: Fault turns into a failed build
**What goes wrong:** `get_preprocessor_cache_entry(..).await?` propagates `Err`; a missing `d` object gives retcode `-2`. **Avoid:** fork maps both to a counted miss. **Test:** fake `Cache` that errors on get; a result entry with no `d` and a compile with `-MD -MF`.

### Pitfall 3: Dangling or lost direct entries
**What goes wrong:** a direct entry points at a result that was refused (`Full`) or never stored (failed compile). **Avoid:** flush only on "stored" or on a get hit; bound and drop. Safe anyway (a direct hit with a result miss compiles normally and stores under the direct result key), but wastes a lookup.

### Pitfall 4: Verify mode hides the mismatch it should show
**What goes wrong:** on a mismatch the old entry stays and is hit again, or the new entry is written before the removal. **Avoid:** ordered writer: remove (empty) then the new entry; the compile uses `K`.

### Pitfall 5: Ping-pong between folders
**What goes wrong:** pinned results (extra roots, out-of-tree generated headers) overwrite each other. **Avoid:** merge results by `(key, ValidFor)`; shared basedirs not pinned. **Warning sign:** direct misses with reason Changed/NoEntry in folder two every time.

### Pitfall 6: Test noise from timestamps
**What goes wrong:** a header written right before a compile is "too new" if the clock and file times disagree; a header rewritten with the same size inside one timestamp tick. **Avoid:** APFS has ns timestamps (`Timestamp { seconds: i64, nanoseconds: u32 }`, util.rs:925-929); create inputs before the compile; set old mtimes with `File::set_times` where a test needs them; memo-age tests use the injected clock. No sleeps.

### Pitfall 7: Entry needs at least one header
`c.rs` writes an entry only `if ... && !include_files.is_empty()`. Every positive-control test source must include a header.

### Pitfall 8: Switch-on changes result keys
Without `-P` the text differs, so the normal key differs between direct on and off. A test that compares hit counts across a switch change must expect a miss first.

## Code Examples

### Flush on stored or hit (sketch)
```rust
// crates/slicecache-sccache/src/lib.rs
async fn put(&self, key: &str, entry: CacheWrite) -> anyhow::Result<Duration> {
    let stored = self.save(PLAIN, key, entry.finish()?.into()).await?;   // Stored | Refused
    match stored {
        Saved::Stored => self.pending.flush(key, &self.writer),   // queue sccache-direct puts
        Saved::Refused => self.pending.drop_for(key),
    }
    Ok(Duration::ZERO)
}
async fn get(&self, key: &str) -> anyhow::Result<Lookup> {
    Ok(match self.load(PLAIN, key).await? {
        Some(bytes) => { self.pending.flush(key, &self.writer);
                         Lookup::Hit(CacheRead::from_plain(Cursor::new(bytes))?) }
        None => Lookup::Miss,
    })
}
```
`PLAIN` is `const PLAIN: &str = "sccache-plain";` [VERIFIED: slicecache-sccache/src/lib.rs:15].

### Fork get: fault is a miss (sketch)
```rust
// c.rs, replacing `.get_preprocessor_cache_entry(preprocessor_key).await?`
let entry = match storage.get_preprocessor_cache_entry(preprocessor_key).await {
    Ok(e) => e,
    Err(e) => { debug!("direct entry fault: {e:#}"); storage.record_direct(DirectOutcome::Fault); None }
};
```

### `.d` target rewrite (ccache rule)
```rust
// compiler.rs extract_outputs, after unmangle_depfile
fn with_target(depfile: &[u8], target: &[u8]) -> Cow<'_, [u8]> {
    match memchr::memmem::find(depfile, b": ") {
        Some(colon) if &depfile[..colon] != target =>
            Cow::Owned([target, &depfile[colon..]].concat()),
        _ => Cow::Borrowed(depfile),
    }
}
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `.d` restored as stored (other checkout's paths) | stored without tree root, root put back | upstream `1287db4b`, 2026-12-17 | Needed for D-15/D-16 |
| ccache include-dir-exists bit | still the ccache method (4.10+), "not 100% waterproof" | ccache 4.10 | D-06 goes further (per-file stat) |
| ccache `#embed` | scan for `#\s*embed` anywhere, disable direct | ccache 4.x (`hashutil.cpp`) | Our directive-line scan avoids LLVM comment false positives |
| sccache direct mode | no verify, one result per entry, `.d` target not rewritten | sccache 0.21.0 | This phase adds verify, merge, rewrite |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | GCC's line markers use the same `<dir>/<spelling>` form, and GCC env vars (`GCC_EXEC_PREFIX`, `COMPILER_PATH`) need no key entry | 5, 6 | Spelling match fails on GCC → "not modelled" (safe miss), or a GCC-only wrong hit; no GCC on this Mac |
| A2 | A valid other `DEVELOPER_DIR` selects another toolchain/SDK through the xcrun shim | 5 | Only an over-broad key if wrong |
| A3 | ~3,800 extra `stat` calls per C++ hit cost a few ms | 6 | Phase 16 speed target; measure there |
| A4 | System-header `__has_include` probes rarely change result in practice | 6 | Residual wrong-hit class; verify mode counts it |
| A5 | clang2rust LLVM headers have no directive-line `#embed` (checked on conda LLVM 22.1.4 headers, not on the exact LLVM the build uses) | Experiments E6b | Lower direct-hit rate on clang2rust |
| A6 | abseil `config.h` at GitHub master matches the measured abseil version | E2b | Probe rule still needed either way |
| A7 | Out-of-tree builds with generated headers ping-pong without the result merge | 8 | Lost hits only |
| A8 | Rust's `Instant` on macOS does not advance during system sleep, so an `Instant`-anchored wall clock drifts | 9 | Only matters if an anchored clock were used in production; the recommendation avoids it |
| A9 | The engine may refuse or mishandle a zero-length put body (not checked) | 2 | None if the 1-byte tombstone is used |

## Open Questions

1. **BLOCKING — `__has_include` rule (blocks the D-08 design).** D-08 read literally ("must not be used for that file") turns direct mode off for nearly all C++ and all abseil files. Recommendation: system headers exempt; literal probes in other files recorded and re-checked like includes (section 6); non-literal or `__has_include_next` → not allowed. Needs owner confirmation.
2. **D-09 strictness vs. ccache.** D-09 says "as ccache by default", but ccache only disables direct mode for `__TIME__` and hashes the date/mtime for `__DATE__`/`__TIMESTAMP__`. Recommendation: follow the locked text (strict); E5 shows no cost. Owner may confirm.
3. **Built-in search list source.** Recommendation: a `-E -v` probe per (compiler, include-relevant args), memoized and owned. Alternative: skip built-in dirs in the shadow check (misses `/usr/local/include` shadows). Planner decides; the probe is safer.
4. **Relative `-I` from two cwds (PITFALLS 4) and dependency flags in the key** are outside D-01..D-16 but are wrong-object/failed-build cases. Recommendation: include them (small).
5. **Extra roots / out-of-tree generated headers (D-16):** include the result merge and the shared-basedir signal in this phase, or accept the lost hits and count them? Recommendation: include (the ninja out-of-tree flow is the owner's CMake layout).
6. **Fork `.incbin`/`.include` and PCH in the normal (non-direct) path:** the fork caches a file with `.incbin` in normal mode (ccache refuses: `unsupported_code_directive`), so a changed blob is a wrong normal hit today. Out of this phase's scope; file an issue.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Rust toolchain | build | ✓ | rustc/cargo 1.100.1 (`rust-toolchain.toml` 1.100.1) | — |
| Apple clang | tests, experiments | ✓ | Apple clang 21.0.0 (`/usr/bin/clang` xcrun shim) | — |
| GCC | GCC marker/env checks | ✗ (`/usr/bin/gcc` is clang) | — | Linux CI or `[ASSUMED]` |
| ninja | `.d` tests | ✓ | 1.13.2 (kitware) | `require_tool` skip |
| GNU make | `.d` tests | ✓ | 3.81 | — |
| CMake | PCH test | ✓ | 4.4.4 | skip when missing |
| gh | issue reads | ✓ | — | — |
| cargo-nextest | — | ✗ | — | `cargo test` |

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust `cargo test` (libtest); integration tests in `crates/slicecache/tests/` with `CppSandbox` (`tests/common/cpp.rs`: own store, `SCCACHE_DIR`, `SCCACHE_CONF`, socket, `SLICECACHE_DURABILITY=immediate`) |
| Config file | none (Cargo) |
| Quick run command | `export PATH=$HOME/.cargo/bin:$PATH RUSTC_WRAPPER= CARGO_BUILD_JOBS=4; nice -n 15 cargo test -p slicecache-sccache; nice -n 15 cargo test -p slicecache --test direct` (the exports cover every `cargo` after them; a `VAR= cmd1 && cmd2` prefix covers only `cmd1`) |
| Fork unit tests | `export PATH=$HOME/.cargo/bin:$PATH RUSTC_WRAPPER= CARGO_BUILD_JOBS=4; cd third_party/sccache && nice -n 15 cargo test --no-default-features --lib compiler::` (the fork's `default = ["all"]`, Cargo.toml:205; slicecache uses it with `default-features = false`) |
| Full suite command | same exports; `nice -n 15 cargo test --workspace`, then the fork lib tests |

Waiting: use `CppSandbox::wait_for` / `wait_at_least` (polls stats until a state; bounded) on a new counter such as `direct_puts` or the `slicecache stats` direct fields; never sleep for time.

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| DIR-01 | Switch off by default: `SCCACHE_DIRECT=true` alone gives 0 direct hits (rewrite `direct_mode_stays_off`) | integration | `cargo test -p slicecache --test cpp direct_mode_stays_off` | ✅ (rewrite) |
| DIR-01 | Switch on: second compile of an unchanged file is a direct hit; no preprocessor run (direct hit counter +1 and no `-E` child: use a counting compiler wrapper like `held_compiler`) | integration | `cargo test -p slicecache --test direct a_second_compile_is_a_direct_hit` | ❌ Wave 0 |
| DIR-01 | Get fault (fake `Cache` errors / damaged body) → miss(Fault), compile OK | unit (`slicecache-sccache`) + fork unit | `cargo test -p slicecache-sccache` | ❌ |
| DIR-01 | Put fault / full store → compile OK, no direct entry, no dangling flush | unit | same | ❌ |
| DIR-01 | Result entry without `d` + compile with `-MD -MF` → build succeeds (miss) | integration | `cargo test -p slicecache --test direct a_result_without_a_depfile_is_a_miss` | ❌ |
| DIR-01 | Direct entry written only after result stored; pending map bound; refused put drops | unit (`MemIndex`, `MemStore`: `slicecache-core/src/mem.rs:496`, `:34`) | `cargo test -p slicecache-sccache pending` | ❌ |
| DIR-01 | Direct entry present, result entry gone (dangling) → compile runs, object right, counted as direct miss | integration (or unit with a fake `Cache` that drops the `sccache-plain` entry) | `... --test direct a_dangling_direct_entry_compiles` | ❌ |
| DIR-01 | `sccache-direct` never asked of or offered to peers | integration (two sandboxes, group key) | `cargo test -p slicecache --test direct direct_entries_stay_local` | ❌ |
| DIR-03 | Second folder (ninja out-of-tree): direct hit, `.d` names folder two, `ninja -n` no work | integration | `... --test direct ninja_finds_no_work_after_a_direct_hit_from_another_clone` | ❌ |
| DIR-03 | make in-tree: direct hit in folder two, `make -q` exits 0, `.d` names none of folder one; then `touch` a header → `make -q` exits 1 | integration | `... make_rebuilds_after_a_header_edit_following_a_direct_hit` | ❌ |
| DIR-03 | Same source, same flags, other `-o`/`-MT` → `.d` target is this object (fails before the rewrite) | integration | `... the_depfile_names_this_target_after_a_direct_hit` | ❌ |
| DIR-03 | `-MMD -MP` without `-MF`, fresh tree → `.d` exists after a direct hit | integration | `... an_implicit_depfile_is_written_on_a_direct_hit` | ❌ |
| DIR-03 | `.d` written before the object (mtime order) | integration | same file | ❌ |
| DIR-04 | Shadow: `-Iinc1 -Iinc2`, create `inc1/val.h` after a direct hit → miss, object = plain compile (#3110 repro, no sleep) | integration | `... a_new_header_in_an_earlier_dir_is_a_miss` | ❌ |
| DIR-04 | Shadow: quoted include, new header next to the source | integration | `... a_new_header_beside_the_source_is_a_miss` | ❌ |
| DIR-04 | Shadow when the source folder is also a later `-I` (CMake layout, absolute paths: `-I<abs>/inc1 -I<abs>/src`, `#include <val.h>` found in `src`); create `inc1/val.h` → miss. Catches a "first split" implementation | integration | `... a_shadow_before_the_source_folder_dir_is_a_miss` | ❌ |
| DIR-04 | Nested dirs `-Iinc -Iinc/sub`, `#include "x.h"` found in `inc/sub`; create `inc/x.h` → miss | integration | `... a_shadow_in_a_parent_include_dir_is_a_miss` | ❌ |
| DIR-04 | `-include cfg.h` with a `cfg.h.pch` beside it → not allowed | fork unit | `cargo test --lib compiler::direct_rules` | ❌ |
| DIR-04 | Shadow: folder two has an extra header in an earlier dir (#2863 form) | integration | `... another_folder_with_a_shadowing_header_misses` | ❌ |
| DIR-04 | `#include_next` chain (`<cstdint>`) still direct-hits (no false miss) | integration | `... include_next_still_hits` | ❌ |
| DIR-04 | `#embed`: change `data.bin` → never a direct hit; object = plain compile | integration | `... embed_is_never_a_direct_hit` | ❌ |
| DIR-04 | `__has_include` literal, negative then file created → miss; positive then file removed → miss; non-literal → not allowed | integration | `... a_has_include_probe_change_is_a_miss` | ❌ |
| DIR-04 | `.incbin` with macro operand, and `.incbin<TAB>"blob"`, blob changed same size → miss | integration | `... incbin_is_never_a_direct_hit` | ❌ |
| DIR-04 | PCH: CMake `target_precompile_headers`, `#define`-only edit of the PCH header → right value; direct hits for PCH compile and users = 0 | integration (CMake, skip if missing) | `... a_pch_build_gets_no_direct_hit` | ❌ |
| DIR-04 | `__TIME__`, `__DATE__`, `__TIMESTAMP__` in source, in a header, and in `-D` → reason NotAllowed, 0 direct hits | integration + fork unit | `... time_macros_are_never_direct_hits` | ❌ |
| DIR-04 | Env: `MACOSX_DEPLOYMENT_TARGET`, `SDKROOT`, `CPATH` change → direct miss; unit `direct env ⊇ normal env` | fork unit + integration | `cargo test --lib compiler::preprocessor_cache` | ❌ |
| DIR-04 | Relative `-I.` from two cwds with different `inc.h` → miss | integration | `... relative_include_from_two_cwds_misses` | ❌ |
| DIR-04 | Decision table: each NotAllowed reason → no read and no write (fake storage records calls) | fork unit | `cargo test --lib compiler::c::direct_decision` | ❌ |
| DIR-04/D-13 | Golden direct key with `FORMAT_VERSION` 3; entries have no timestamps (bytes equal for two writes of the same tree at different times) | fork unit | `cargo test --lib preprocessor_cache::golden` | ❌ |
| DIR-05 | Verify on, forced mismatch (fake storage returns an entry with a wrong result key and matching includes) → compile uses `K`, object right, mismatch counted, entry removed then rewritten | fork unit + integration | `... verify_mode_catches_a_wrong_entry` | ❌ |
| DIR-05 | Verify on, normal hits → verify checks = direct hits, mismatches 0 | integration | `... verify_mode_counts_each_hit` | ❌ |
| DIR-05/D-04 | Counters in `slicecache stats` and `sccache --show-stats` | integration | `cargo test -p slicecache --test stats` | ✅ (extend) |
| DIR-06 | Folder two direct hit with relative paths, `project_root`, and an extra root (after the merge/shared-basedir fix); alternate builds in folder one and two stay direct hits (no ping-pong) | integration | `... direct_hits_in_two_folders_do_not_ping_pong` | ❌ |
| DIR-07 | No `static` digest memo: grep test (`FILE_DIGESTS` gone); memo age rule with `VirtualClock`: unsettled file re-hashed, settled reused, changed stat re-hashed; bound clears | fork unit + slicecache unit | `cargo test --lib preprocessor_cache::file_digests` | ✅ (move) |
| D-01/D-02 | `--help` of every command and `docs/setup.md` list both settings; config keys parse; env names in `SERVER_SETTINGS` | integration/unit | `cargo test -p slicecache --test help --test config` and `config.rs` unit tests | ✅ (extend) |

Each "no wrong hit" test first shows a direct hit (positive control), then changes the input, then asserts: direct-hit counter unchanged, object byte-equal to a plain compile with the same flags (`reference()` in `cpp_faults.rs`).

### Sampling Rate
- **Per task commit:** the crate's unit tests + the one new integration test of the task.
- **Per wave merge:** `cargo test -p slicecache --test direct --test cpp --test stats --test help --test config` + fork lib tests.
- **Phase gate:** full suite green before `/gsd-verify-work`. No timed build.

### Wave 0 Gaps
- [ ] `crates/slicecache/tests/direct.rs` — direct-mode integration tests (reuse `common::cpp::CppSandbox`, `ninja_flow`/`make_flow` style helpers; enable with `SLICECACHE_DIRECT_MODE=true` in the server env; `SLICECACHE_VERIFY_DIRECT=true` **only** in the DIR-05 tests and an optional "0 mismatches" pass — with verify on, every hit preprocesses, so the DIR-01/03/04/06 tests would not test the direct path)
- [ ] A counting compiler wrapper (like `held_compiler`) that logs `-E` runs, to prove "no preprocessor run"
- [ ] Fake `Cache` in `slicecache-sccache` tests (get error, damaged body, `Full` on put)
- [ ] Fork: fake storage recording get/put/remove calls for the decision table
- [ ] A new `slicecache stats` counter to wait on for the detached direct put

## Security Domain

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | — |
| V3 Session Management | no | — |
| V4 Access Control | yes (local) | Store and socket folders private (existing `own_private_dir`); direct entries never offered to peers in this phase |
| V5 Input Validation | yes | A stored entry is untrusted bytes: unknown `FORMAT_VERSION` → miss; cap entry length before load; cap results (100) and includes (10,000) (existing); result key must be hex of fixed length; listed paths stat'ed and read only as regular files (existing `is_file` check) |
| V6 Cryptography | no new | BLAKE3 check on every read (engine) |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Wrong object from a stale/forged entry | Tampering | Verify mode; decision function; search-list check; local-only namespace |
| Entry naming `/dev/zero` or a FIFO (hang) | DoS | Regular files only, size from stat; local entries only in this phase (peer case: phase 17) |
| Huge entry | DoS | Length cap before load |

## Sources

### Primary (HIGH)
- Fork `third_party/sccache` at `864067b9`: `src/cache/storage.rs`, `src/cache/disk.rs`, `src/cache/cache_io.rs`, `src/config.rs`, `src/compiler/{c,compiler,gcc,clang,preprocessor_cache}.rs`, `src/server.rs`, `src/commands.rs`, `src/util.rs` (read).
- Upstream commit `1287db4b` (`git show`, `git merge-tree` simulation).
- ccache source (`/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/ccache-src`, `f6947b0`): `src/ccache/ccache.cpp` (arg hashing 2290-2380, incbin 569-761), `src/ccache/hashutil.cpp` (60-420), `src/ccache/core/resultretriever.cpp` (235-262).
- slicecache: `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache/src/{sccache_main,config,cpp_paths,late_cache}.rs`, `crates/slicecache/tests/{cpp.rs,help.rs,common/cpp.rs}`, `crates/slicecache-api/src/lib.rs`, `crates/slicecache-core/src/{engine,fetch}.rs`, `docs/setup.md`.
- Experiments E1-E9 on this Mac.
- sccache issues #3110 (open) and #2863 (closed) via `gh issue view`.

### Secondary (MEDIUM)
- abseil `absl/base/config.h` at GitHub master (fetched with curl).
- `.planning/research/{SUMMARY,PITFALLS,ARCHITECTURE}.md`.

## Metadata

**Confidence breakdown:**
- Fork behaviour and required changes: HIGH (code read, conflicts simulated).
- Experiment results: HIGH for Apple clang 21 on macOS; LOW for GCC and Linux.
- Search-list design: MEDIUM (spelling rule verified on clang; frameworks and GCC not tested).
- Effort: the search-list check and the `.d`/extract fixes are the largest items; the storage wiring is small.

**Research date:** 2026-12-28
**Valid until:** 2027-01-27 (fork and upstream move; re-check `1287db4b` conflicts if the fork changes)
