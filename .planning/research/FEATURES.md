# Feature Research

**Domain:** C/C++/CUDA compile caching through the linked sccache (CMake, Make, Ninja launcher) and a ccache storage helper, on top of the v1.0 Rust path
**Researched:** 2026-12-21
**Confidence:** MEDIUM (the sccache side is HIGH: source read and own runs; the ccache side is LOW to MEDIUM: docs only, no run)

Evidence tags: **SRC** source or doc file in this repo or upstream, read today. **EXP** own run today (below). **DOC** official docs page fetched or `cmake --help` on this machine. **SEARCH** web search only. **MEM** from memory, not checked.

## What I ran (EXP), and its limits

- Binary: `target/debug/sccache` of this repo (the fork, built 2026-12-21). Compiler: Apple clang 21 on macOS x86_64. Build type Debug (`-g`). New store for each case.
- Case 1, plain C file, two folders, `SCCACHE_BASEDIRS` set to each folder: folder B got a hit, and its object had the `DW_AT_comp_dir` of folder A.
- Case 2, same with `-ffile-prefix-map=<folder>=.`: a hit, and `comp_dir` is `.` in both objects. The map is only right when the basedir is the exact folder of the map. With the parent folder as basedir I got 2 misses.
- Case 3, `-MD -MF` with absolute `-I`: the hit in B wrote a depfile with B's paths. (sccache runs the preprocessor again on each compile, so the depfile is not taken from the cache.)
- Case 4, a small CMake project (C and C++, a sub-folder, an `include/` folder, `__FILE__` in one file, `target_precompile_headers`), two clones, Ninja and Unix Makefiles, launcher set only by the environment variables `CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER`. The launcher worked (`sccache /usr/bin/cc ...` in the command lines). 7 compile requests in each clone, 0 non-cacheable, 0 unsupported.

| Basedirs | Generator | Hits in clone B (of 7) | `__FILE__` file | `comp_dir` of B's hit objects |
|----------|-----------|------------------------|-----------------|-------------------------------|
| Not set: our default, the folder of the compile = the **build** folder | Ninja | 5 | miss (compiled in B) | `A/build` (wrong, from A) |
| Not set | Makefiles | 5 | miss | `A/build` |
| Set by hand to the clone root | Ninja | 6 | hit, object holds `A/src/a.cpp` | `A/build` |
| Set by hand to the clone root | Makefiles | 6 | hit, same | `A/build` |

Limits. One tiny project, one compiler. GCC on Linux is not tested. The 7 requests are not split into compile, PCH and other calls, so I cannot say that the PCH compile was a hit. The test project fails to link (my error: a missing `extern "C"`); it does not change the compile counts. The machine was busy with other jobs, so I took no times. The first plain `-g` run (2 hits, 0 misses) reused entries of an earlier run, so it shows a hit, not "A misses, B hits".

## Feature Landscape

### How the tools look to a user (what "normal" is)

| Tool | Setup the user does | What they see | Paths and debug info | Remote or shared |
|------|---------------------|---------------|----------------------|------------------|
| sccache (upstream 0.21) | `-DCMAKE_C_COMPILER_LAUNCHER=sccache` (and CXX, CUDA), or `sccache cc` prefix (SRC README) | `sccache --show-stats`: hits, misses, per-language lines, non-cacheable and unsupported counts (EXP) | Key is the preprocessed text. `SCCACHE_BASEDIRS` strips folders from text and flags. cwd is **not** in the key outside direct mode (EXP). A hit gives the first builder's `comp_dir` (EXP) | OpenDAL backends; direct mode only with local disk (SRC Local.md) |
| ccache 4.14 | Launcher, prefix, or masquerade symlinks; `ccache.conf` | `ccache -s`, `-v` (reasons), `-x` (compression) (DOC) | `hash_dir` is **on**: the cwd is in the key for `-g` builds, so no cross-folder hit unless `-fdebug-prefix-map` or `-fdebug-compilation-dir` is used. `base_dir` rewrites absolute paths to relative (DOC) | Local first, then remote; `reshare`, `remote_only`, `read-only` (DOC). Built-in HTTP and Redis are deprecated; helpers are the way (DOC news 4.14) |
| buildcache | Wrapper or launcher (MEM) | Not checked | Not checked | Local plus one remote server; direct-style lookup; Lua wrappers; LZ4 or zstd; version 0.x, formats may change (DOC, GitLab README) |

Difference that matters for us: ccache takes the safe road (no cross-folder hit for `-g` unless the user maps the paths). sccache takes the shared road (hit, wrong paths inside). v1.0 Rust took the shared road (Rust.md in the fork says the same).

### Table Stakes (users expect these)

| Feature | Why Expected | Complexity | Notes |
|---------|--------------|------------|-------|
| One-command setup of the C/C++ launcher, and `--off` | v1.0 has it for cargo; `setup` is the promise of the project | MEDIUM | CMake reads `CMAKE_<LANG>_COMPILER_LAUNCHER` from the environment when the variable is not set (DOC, `cmake --help-variable`). Only the Makefile and Ninja generators run a launcher; Xcode and Visual Studio do not (DOC). Cargo has a user-wide file; I know of no equal file for CMake (MEM, LOW), so the switch is an environment file sourced from the shell rc, with a marker line that `--off` removes (as `MARK` in `setup.rs`). A GUI IDE on macOS does not read the shell rc: say it, offer `launchctl setenv`. Plain Make and autotools: `CC="sccache cc"` style, per project, not user-wide. Also set `CMAKE_CUDA_COMPILER_LAUNCHER`. Needs the `sccache` we install; no new binary |
| Find the **project root** for the basedir of a C/C++ compile | Without it, "cross-folder hits" in the milestone goal is only half true. EXP: default basedir = build folder gave 5 of 7, and the `__FILE__` file missed | MEDIUM | `share_between_folders()` sets `SCCACHE_BASEDIRS` to the cwd of the client (SRC `sccache_main.rs`). For cargo the cwd is the workspace. For CMake it is the build folder, often inside or beside the source. Take the root from the input file (git top level, or the nearest `CMakeLists.txt`/`.git` above it), keep the user's own `SCCACHE_BASEDIRS` first, and do not change the Rust behaviour. A TU uses at most one basedir: the one that holds the input file, or the cwd (SRC Local.md), so an out-of-tree build folder needs a test |
| A decision on **debug-info and `__FILE__` paths** on a cross-folder hit | EXP: B gets `comp_dir` of A (debuggers then look in the wrong folder), and `__FILE__`/asserts name A's sources | MEDIUM | Choices: (a) like Rust v1.0: accept, document, give a prefix-map hint; (b) like ccache: put the cwd in the key when the compile has `-g` and no prefix-map, so debug builds do not cross folders, release builds do; (c) inject `-ffile-prefix-map`: shares, but changes what the user's debugger sees. I recommend (b) as the default and (c) as opt-in. This is a product decision, so ask the owner; do not hide it |
| Hit rate and reasons, per language | Users judge a cache by this number; the milestone asks for it | LOW | Already printed by `sccache --show-stats`, with "Cache hits (C/C++)", "Non-cacheable compilations", "Unsupported compiler calls" (EXP). Add the C/C++ lines to the `slicecache` stats text or point to the command. Peer bytes and disk use come from the existing `slicecache stats` |
| Non-cacheable flags are a plain compile, never an error | sccache refuses `-fplugin`, `-fprofile-use`, `-fmodules`, `-fmodules-ts`, `-fcallgraph-info`, `-index-store-path`, multiple inputs (SRC `gcc.rs` tests) | LOW | Comes with sccache. Needs a test that the build still passes and the count shows. Fault or timeout in slicecache = miss: exists from v1.0 (SCC-03); EXP also showed that a store folder that is not mode 700, or a missing config file, gives all misses with the reason only in the log (not on screen). Show that reason in `--show-stats` or `slicecache doctor` later |
| Correct depfiles with Ninja and Make | A wrong `.d` makes Ninja rebuild always, or never | LOW | EXP: correct on a hit, because the preprocessor runs on each compile. This holds only while direct mode is off. Add a regression check: a second `ninja` in the same tree must say "no work to do" |
| Precompiled headers (CMake `target_precompile_headers`) do not break the build | Common in C++ projects | MEDIUM | EXP: the PCH compile was accepted (0 non-cacheable) and the build of B compiled. Not proven: that a cached `.pch` from A is valid in B (clang checks the input files). sccache knows `-emit-pch`, `-include-pch`, `-fno-pch-timestamp` for clang and handles `#pragma GCC pch_preprocess` for gcc (SRC). ccache needs `sloppiness = pch_defines,time_macros` for PCH (DOC). Test on clang and on GCC; if it fails, leave PCH uncached |
| `ccache-storage-slicecache` helper that speaks protocol version 1 | The milestone asks for it; it covers the ccache installed base | MEDIUM | Spec (DOC): ccache starts `ccache-storage-<scheme>`, which listens on the Unix socket in `CRSH_IPC_ENDPOINT`; the greeting has version 1 and capabilities; `get` 0x00, `put` 0x01, `remove` 0x02, `stop` 0x03, `info` 0x04, `exists` 0x05; keys at most 255 bytes; a miss is `noop`, a fault is `err` with a short text; socket umask 077; exit after `CRSH_IDLE_TIMEOUT`. Map to a namespace `ccache` and `EntryKey` (up to 1024 bytes in `slicecache-api`, SRC). Thin client of the daemon socket (`client.rs` has `get` and `put`, SRC). Needs a daemon that runs: if no sccache server is up, the helper must start the daemon or answer `noop` (decision) |
| ccache config that keeps one copy and plain bytes | Chunk dedup needs plain entries; a second local copy doubles disk | LOW | Document and print in setup: `remote_only = true` (no local copy), `compression = false` (default is zstd level 1; DOC). `file_clone` and `hard_link` are off when `remote_storage` is set (DOC), so no clash. Put the helper where ccache looks first: libexec before `PATH` since 4.13.1 (DOC) |
| Helper answers inside the ccache timeouts | A slow helper holds the build | LOW | ccache defaults: data timeout 10 s, request timeout 1 min, backend marked failed on a fault (DOC). Our `COPY_WAIT` is 30 s for the whole get (PROJECT.md): shorter than the request timeout but longer than the data timeout. The helper needs its own deadline of a few seconds. What ccache does after an `err` answer: **not verified** (gap). 4.13.3 counts an empty reply as a storage error (DOC) |
| Measurement on a real CMake project | Milestone goal; the only proof of the claim | MEDIUM | See "Definition of done" |

### Differentiators (competitive advantage)

| Feature | Value Proposition | Complexity | Notes |
|---------|-------------------|------------|-------|
| Peer sharing of C/C++ objects, no service | The core value; sccache needs S3 or Redis, ccache needs a remote server | LOW | The `Storage` impl is the same as for Rust; EXP shows hits and 0 write errors through it. Peer path is v1.0 code. Needs a measured proof on C/C++ (not shown yet) |
| Chunk dedup across versions of C/C++ objects | Debug-info-heavy objects of a project that changes every day may share many chunks | MEDIUM (a measurement, not code) | **Hypothesis.** v1.0 numbers are for Rust entries (0.30 of the size). Nobody has shown it for `.o` files. Measure on 3 or more versions of one project. If it is weak, say so |
| One store and one size limit for Rust, C/C++ and ccache | One disk budget and one peer exchange for all tools | LOW | Free from the design. The same object bytes inside an sccache entry and a ccache entry should dedup by chunks (hypothesis, measure) |
| Direct mode on slicecache storage | Warm builds skip the preprocessor. EXP: "Direct cache hits" is 0, because `impl PreprocessorCacheStorage for SccacheStorage {}` is empty (SRC), so each hit runs the preprocessor | MEDIUM to HIGH | Needs `get/put_preprocessor_cache_entry` in `slicecache-sccache`. Entries are changed in place (mutable keys), list include files with digests, and with basedirs they can miss a new header that appears earlier in the search path (SRC Local.md). ccache has direct mode on by default, so users compare warm times. Not needed for the milestone goal; do after the measurement shows the preprocessor cost |
| Root detection plus opt-in prefix-map injection | Cross-folder hits that are also right for debuggers | MEDIUM | Builds on the two table-stake rows. Opt-in flag, not default |
| Helper brings ccache projects in with no project change | Projects such as llama.cpp turn ccache on by themselves (`GGML_CCACHE` is `ON`, SRC grep) | LOW once the helper exists | Only `ccache.conf` changes |
| CUDA through nvcc | The milestone names it; sccache has `nvcc.rs`, `cudafe.rs`, `cicc.rs`, `ptxas.rs` (SRC) and README support | MEDIUM | Needs a Linux x86_64 host with the CUDA toolkit (no GPU needed to compile; no toolkit on macOS, MEM). The two OrbStack Linux machines of phase 5 can be used. Large fat-binary objects: check `SLICECACHE_MAX_ENTRY_BYTES` (1 GiB default, fine) and the 10 GiB store limit, and the known debt "near the size limit new entries are not stored" |

### Anti-Features (commonly requested, often problematic)

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| Masquerade symlinks (`cc`, `gcc`, `clang` on `PATH`) for all projects | "Works for every build tool" | Hijacks the compiler for the whole user; ccache's own manual warns of conflicts with other tools that do the same (DOC); CMake would record the symlink as the compiler | Launcher variables; `CC="sccache cc"` per project |
| Silently force `-ffile-prefix-map` or `-fdebug-prefix-map` on every compile | Makes cross-folder hits right | Changes debug paths the user did not choose; breakpoints and source view break | Opt-in; the safe default of the table-stake row |
| `ccache` and `sccache` stacked on the same build | A project's CMake turns ccache on, we add sccache | Two launchers, double work, two stores | Detect and warn in setup/doctor; `-DGGML_CCACHE=OFF` for llama.cpp (MEM for the mechanism; the option is in SRC) |
| Cache the link step of C/C++ | Rust links are cached (SCC-06) | Big, often not reproducible, `CMAKE_<LANG>_LINKER_LAUNCHER` is a separate hook; the gain is small next to compiles | Compiles only in v1.1 |
| Loose direct-mode settings by default (`time_macros`, `include_file_mtime`, `skip_system_headers`) | Faster, more hits | Stale objects with no warning (SRC Local.md lists the cases) | Leave sccache defaults |
| ccache built-in `http://` or `redis://` storage | Works today with a server | Deprecated in 4.14, removal announced (DOC); Redis is out of scope in PROJECT.md | The helper |
| Own preprocessor, include scanner or compiler-flag parser | "More control" | A second copy of what sccache does and tests | Use the fork; send fixes upstream as for PR #3208 |
| Distributed compilation (sccache dist, distcc, REAPI execution) | "Faster cold builds" | A different product; REAPI is later in PROJECT.md | Out of scope |
| Windows, MSVC `/Zi` PDB, Xcode and Visual Studio generators | Large user base | Windows is OPS-04 (later); `/Zi` needs `/Z7` (SRC README); the two generators ignore a launcher (DOC) | Say "not supported" in setup output |
| Integrate buildcache | Third tool with a remote layer | Version 0.x, formats may change (DOC); no helper protocol; small base | Skip; revisit only if asked |
| A hit-rate target as a gate before `__FILE__`/PCH cases are known | A clean number | A number from a project with no `__FILE__` and no PCH hides the two main correctness cases | Choose a project and a flag set that has both |

## Feature Dependencies

```
Launcher setup (env file, --off)
    └──requires──> sccache fork binary installed (exists in v1.0 `setup`)
    └──enhances──> stats lines for C/C++ (LOW, mostly text)

Cross-folder hits for C/C++
    └──requires──> project root detection (new, MEDIUM)
    └──requires──> debug-path decision (product decision)
                       └──enhances──> opt-in prefix-map injection

Measurement (cold, warm, second folder, peer, versions)
    └──requires──> launcher setup
    └──requires──> project root detection  (else the "second folder" number is wrong)
    └──requires──> peer path of v1.0 (exists)

ccache helper
    └──requires──> a running daemon with the store (client.rs socket; auto-start decision)
    └──requires──> ccache config guidance (remote_only, compression=false)
    └──enhances──> same store and limit as sccache

Direct mode (differentiator)
    └──requires──> get/put_preprocessor_cache_entry in slicecache-sccache
    └──conflicts──> the depfile check passing "by accident" (re-test depfiles)

CUDA check ──requires──> Linux x86_64 with toolkit; ──requires──> launcher setup for CUDA
```

### Dependency Notes

- **Root detection is the main new work on the sccache path.** `share_between_folders()` is shared with Rust; do not change what cargo sees.
- **Helper depends on the daemon, not on sccache.** sccache hosts the store and the HTTP-on-socket front end inside its server (SRC `open()` in `sccache_main.rs`). With only ccache in use, nothing hosts the store. This is the one open design point of the helper.
- **Direct mode conflicts with the cheap depfile result.** Today the preprocessor always runs, so the depfile is right. Direct mode changes that.
- **ccache manifests (direct mode of ccache) are changed in place** (MEM, LOW). Peers may hold different values for one key. ccache checks the include hashes itself, so a stale manifest should be a miss, not a wrong object, but I did not verify it.

## MVP Definition

### Launch With (v1.1)

- [ ] Launcher setup and `--off` for CMake (C, C++, CUDA variables), with the shell and IDE limits written down
- [ ] Project root as basedir for C/C++ compiles; a test with an out-of-tree build folder
- [ ] The debug-path decision, with `comp_dir` and `__FILE__` checks in the test
- [ ] C/C++ lines in the stats the user reads; reason text when slicecache did not start
- [ ] Measurement on abseil-cpp (macOS and Linux GCC), see below
- [ ] `ccache-storage-slicecache`: protocol v1, miss as `noop`, own deadline, `remote_only`, `compression = false`

### Add After Validation (v1.x)

- [ ] CUDA on Linux with llama.cpp (`-DGGML_CUDA=ON -DGGML_CCACHE=OFF`) - needs a toolkit host
- [ ] PCH proof for GCC and clang across two folders (if the first test is unclear)
- [ ] Direct mode in `slicecache-sccache` - when the measurement shows the preprocessor as the main warm cost
- [ ] Opt-in prefix-map injection
- [ ] ccache `info`/`exists` used for stats and `slicecache doctor` hints

### Future Consideration (v2+)

- [ ] Linked C/C++ outputs (linker launcher)
- [ ] Windows and MSVC; REAPI-based rules for Bazel C++
- [ ] Signed entries (TRUST-01) before groups of strangers share objects

## Definition of done: a measurement on a real CMake project

**Candidates** (project facts from SRC grep and DOC; sizes are not checked, count them first):

1. **abseil-cpp** (latest LTS tag `20260817.0`, 2026-08-18, SEARCH via GitHub API). Pure C++, CMake, no third-party code for a library-only build, no ccache hook in the top `CMakeLists.txt` (SRC grep). Use `-DBUILD_TESTING=OFF`, or tests with a local googletest (`-DABSL_LOCAL_GOOGLETEST_DIR`, DOC) so that the "run the tests on the cached build" gate works. Older LTS tags give the version series.
2. **llama.cpp** (C and C++, CMake, optional CUDA with `-DGGML_CUDA=ON`, DOC `docs/build.md`). Changes every day, so a series of commits is easy; the CUDA case is the only one that needs a toolkit host. It has `GGML_CCACHE` default `ON` (SRC grep): set it to `OFF`.

Why not a tiny project (fmt) or a huge one (LLVM, OpenCV): too small to show dedup, or too slow to run six times.

**Runs** (same machine for 1 to 4; a second machine for 5):

| # | Run | Reading |
|---|-----|---------|
| 0 | Count: `CMAKE_EXPORT_COMPILE_COMMANDS=ON`, take the number of C and C++ entries from `compile_commands.json`. All rates use this number | The number N |
| 1 | Cold: empty store, build | Wall and CPU time; misses = N; store bytes |
| 2 | Warm: same folder, `clean`, build | Hits of N; time |
| 3 | Second folder: a new clone of the same commit, new build folder | Hits of N; `dwarfdump` `comp_dir` and `__FILE__` as in the decision; a second `ninja` says "no work to do" |
| 4 | Versions: build 3 or more tags or commits in order (PROJECT.md: one new build gives no gain) | Store bytes against the sum of entry bytes (raw, from `show-stats` and `slicecache stats`) |
| 5 | Peer: second machine, empty local store, group key set, build | Peer bytes received against entry bytes; wrong chunks = 0; time |
| 6 | Fault: stop the daemon in the middle of a build | The build ends with no error; the rest are misses |
| 7 | Same on the ccache path (helper, `remote_only`, `compression = false`) for runs 1 to 3 | Hits from `ccache -s` |
| 8 | Reference: stock ccache and stock sccache with disk cache, runs 1 to 3 | Warm time and hit rate to compare. We should not be slower in warm time by more than noise; if we are, direct mode moves up |

**Gates (a build fails the check if one is false):**
- Tests (or a smoke program) pass on the build made from the cache in runs 2, 3 and 5.
- 0 non-cacheable compiles on the stock flags of the project; every non-cacheable one has a reason in the output.
- Run 3: `comp_dir` and embedded source paths match the decision (b or c above), and `ninja` has no work after the build.
- Run 5: 0 wrong chunks (the v1.0 check).

**Numbers to report, with bars proposed from v1.0 (these are my proposal, not a requirement; v1.0 had no fixed bar):** warm hits near all of N (v1.0 SliceFS: 334 of 334); second folder at least 90% (v1.0: 529 of 564 = 94%); disk use as a share of raw entries (v1.0 aged cache: 0.30; for C/C++ say what you get, it may be higher); peer bytes as a share of entry bytes (v1.0: 17%, with dedup and zstd not separated; separate them this time by running once with the decode step off if cheap).

**Host limits:** the Mac is also a work machine with other jobs (I saw 400% CPU of others while running the CMake tests), so repeat each timing and keep CPU time too. All my EXP runs are Apple clang; the first real GCC result must come from the Linux machines. CUDA needs the toolkit on Linux x86_64.

## Feature Prioritization Matrix

| Feature | User Value | Implementation Cost | Priority |
|---------|------------|---------------------|----------|
| Launcher setup and `--off` | HIGH | MEDIUM | P1 |
| Project root as basedir | HIGH | MEDIUM | P1 |
| Debug-path decision and test | HIGH | MEDIUM | P1 |
| C/C++ stats lines and "did not start" reason | MEDIUM | LOW | P1 |
| Measurement on abseil-cpp | HIGH | MEDIUM | P1 |
| ccache helper (protocol v1) | HIGH | MEDIUM | P1 (milestone names it) |
| ccache config guidance in setup | MEDIUM | LOW | P1 |
| PCH proof | MEDIUM | MEDIUM | P2 |
| CUDA on Linux (llama.cpp) | MEDIUM | MEDIUM | P2 |
| Opt-in prefix-map injection | MEDIUM | MEDIUM | P2 |
| Direct mode on slicecache storage | MEDIUM | HIGH | P2 |
| Version dedup report for C/C++ | HIGH (it is the core value) | LOW (measure) | P1 inside the measurement |
| Linked C/C++ outputs | LOW | HIGH | P3 |

## Competitor Feature Analysis

| Feature | sccache (upstream) | ccache 4.14 | Our approach |
|---------|--------------------|-------------|--------------|
| Launcher for CMake | Yes (README) | Yes (launcher, prefix, masquerade) | Env file by `setup`, off by `--off` |
| Cross-folder hits | `SCCACHE_BASEDIRS`; first builder's `comp_dir` on a hit (EXP) | `base_dir`; `hash_dir` default keeps debug builds apart (DOC) | Root detection plus a clear debug-path rule |
| Direct mode | Local disk only (SRC) | Default; depend mode too | Off at first; P2 |
| Remote | OpenDAL (S3, Redis, ...) | Helpers (HTTP, Redis, file, ours) | Peers, no service |
| Dedup of stored bytes | None; zstd per entry | None; zstd per entry (level 1) | Chunk store, plain entries: to be measured |
| PCH | clang flags known; GCC pch_preprocess (SRC) | "Limited", needs sloppiness (DOC) | Test, else uncached |
| CUDA | nvcc, clang CUDA, HIP (SRC) | `compiler_type` nvcc; auto depend mode on Windows (DOC) | Through sccache; Linux check |
| Stats | `--show-stats` per language | `-s`, `-v`, `-x` | Reuse both |
| C++20 modules | Partial with clang; GCC and MSVC bypass (SRC README) | Not supported in general; clang module files hashed since 4.14 (DOC) | Whatever sccache does; list in docs |

## Sources

- SRC, this repo: `.planning/PROJECT.md`; `crates/slicecache/src/{setup.rs,sccache_main.rs,client.rs,config.rs}`; `crates/slicecache-sccache/src/lib.rs`; fork `third_party/sccache`: `README.md`, `docs/{Local,Caching,Configuration}.md`, `src/compiler/{gcc,clang,c}.rs`, `src/cache/storage.rs`.
- EXP: the four runs above, with `target/debug/sccache`, CMake 4.4.4, Ninja, Apple clang 21. Scripts and folders were in `/tmp` and are removed.
- DOC: ccache `doc/remote_storage_helper_spec.md`, `doc/news.adoc` (4.13 to 4.14.4) and the manual (ccache.dev/manual/latest.html; raw `manual.adoc`), read 2026-12-21; `cmake --help-variable CMAKE_<LANG>_COMPILER_LAUNCHER` and `--help-property <LANG>_COMPILER_LAUNCHER` on CMake 4.4.4; llama.cpp `docs/build.md`; abseil `CMake/README.md`; buildcache README (gitlab.com/bits-n-bites/buildcache). The seam tier for web fetches is LOW (not cross-checked); the ccache points are listed as MEDIUM only where the local ccache 4.14.3 and the news file agree, and I did not run the helper protocol.
- SEARCH: sccache issue 35 and Mozilla bug 1524662 (prefix maps and `-EP` with sccache); GitHub API for the abseil release tag. LOW.
- MEM, marked in the text: no user-wide CMake config file; ccache manifest behaviour; the exact way `GGML_CCACHE` wraps the compiler.

---
*Feature research for: C/C++/CUDA caching in slicecache v1.1*
*Researched: 2026-12-21*
