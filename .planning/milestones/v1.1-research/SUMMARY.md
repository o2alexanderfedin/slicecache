# Project Research Summary

**Project:** slicecache
**Milestone:** v1.1 C/C++ Support (GitHub issue #33)
**Domain:** C/C++ and CUDA compile caching: (1) the linked sccache fork as a compiler launcher, (2) a ccache 4.13+ storage helper
**Researched:** 2026-12-21
**Confidence:** MEDIUM-HIGH overall (sccache side HIGH: fork source read and toy runs; ccache side MEDIUM: spec read and ccache 4.14.3 runs, no real project run; CUDA and Windows LOW or not researched)

Source tags used in this file (kept from the four research files): **SRC** source read; **DOC** official docs page; **SEARCH** web search only; **MEM** training knowledge, not re-checked; **EXP / MEAS** run on this Mac on 2026-12-21 (toy CMake+Ninja project, Apple clang, CMake 4.4.4, Ninja 1.13.2, ccache 4.14.3). MEAS and EXP show that a behavior exists; they are not benchmarks.

## Executive Summary

slicecache already serves Rust through one process: the linked sccache fork runs as the client and server, and `SccacheStorage` in `crates/slicecache-sccache` stores entries in the store the daemon owns. C/C++ is mostly a reuse job. The fork's C/C++ code is byte-for-byte upstream 0.21.0 (SRC, `git diff v0.21.0 HEAD` on the compiler files), and `plain_entries()` is true, so object files reach the chunk store uncompressed. A CMake, Make or Ninja build can use the installed `sccache` as a launcher today. The main code gap is the **basedir**: the client sets `SCCACHE_BASEDIRS` to the cwd, which for CMake is the build folder, not the source tree. This gives the wrong result in both layouts: a `__FILE__` source misses across out-of-tree folders (STACK E1, FEATURES) and hits with another folder's path baked in for in-tree builds (PITFALLS E3). Fixing this needs a project-root rule for non-rustc compiles, and a product decision on debug paths.

The ccache path is new work. The recommended shape is a CRSH (ccache storage helper protocol) codec and server with a pass-through `ccache-storage-slicecache` binary. The helper never opens the store (the sccache server holds the single store lease). The research disagrees on who hosts the CRSH server and who starts the store owner when only ccache runs (see Conflicts). The ccache failure modes are measured and sharp: a missing helper behind a bare `slicecache://` URL breaks the build (exit 1, E8); a helper that exits at start costs about 10 s per ccache process that misses (E9). The rule "a fault is a miss, never a build error" holds for ccache only if the helper binds its socket first, answers `noop` for a miss, and is reached by an absolute path or by the `crsh:` URL.

The main risks are silent: wrong `__FILE__` and debug paths after a cross-folder hit, stale `.d` files if direct mode is ever turned on, and tests or setup that reach the user's own sccache (port 4226) or ccache. Each has a test and a phase in Implications. Compression must be off for ccache (`compression = false`) or chunk dedup is lost. Nothing in C/C++ dedup is measured yet: "same bytes, stored once" is a hypothesis until the cold, warm, second-folder and peer runs on a real project exist (abseil-cpp is the proposed first target).

## Key Findings

### Recommended Stack

No new compiler front end and no new runtime. The additions are one library crate, one binary, a fork merge, and setup changes.

- **sccache fork, merge upstream v0.22.0 first (STACK, SRC/MEAS):** v0.22.0 adds `SCCACHE_BASEDIRS_GIT_ROOT` (commit `c4d9248c`), which picks the nearest `.git` ancestor of the **source file's** directory as a basedir. The dry merge conflicts only in `src/compiler/compiler.rs` and `src/compiler/rust.rs` (both from the Rust OUT_DIR/linked work). Fallback: cherry-pick `c4d9248c`. Note the conflict with the architecture view in Conflicts.
- **Launcher (STACK, DOC):** `CMAKE_{C,CXX,CUDA}_COMPILER_LAUNCHER` set in the environment at first configure (CMake 3.17+ seeds the cache variable from the env; the variable itself dates from 3.4). Makefile and Ninja generators honor it. Xcode and Visual Studio: not supported.
- **Make/Autotools (STACK, MEM/SRC):** `CC="sccache cc"` per command, never global. A masquerade symlink directory is opt-in only (it captures every compiler call of the user).
- **`slicecache-crsh` (STACK) or `slicecache-ccache` (ARCHITECTURE), new library crate:** CRSH codec plus `CrshFrontend: Frontend`. No dependency on SliceFS, libp2p or redb. Hand-written codec on `tokio` 1.54.2 and `bytes` 1.12.2 (both already locked). No crates.io crate for the protocol exists (STACK, REG search, absence of evidence). Test with `tokio::io::duplex`, `proptest` 1.12.0, `tempfile`.
- **`ccache-storage-slicecache`, new binary in `crates/slicecache/src/bin/` (STACK, ARCHITECTURE):** pass-through; reads `CRSH_IPC_ENDPOINT` and `CRSH_IDLE_TIMEOUT`; `umask(0o077)` via `rustix` 1.1.6 (locked with `process` feature); binds before anything else.
- **ccache minimum and target (STACK, SRC `doc/news.adoc`):** helpers since 4.13 (2026-03-05); `exists` and `info` plus the capability list in 4.14 (2026-08-23). Latest 4.14.4 (2026-11-30). Dev machine has 4.14.3.
- **ccache settings written by setup (STACK, PITFALLS, DOC):** `compression = false` (default is zstd level 1); `remote_only = true` (no second local copy; decide by measuring); `remote_storage` set to `crsh:<socket>` or to `slicecache://...|helper=<absolute path>`. `file_clone` and `hard_link` are disabled when remote storage is set (DOC), so setup must not suggest them.
- **Not used:** `iroh`, `figment`, `libp2p`-for-mDNS (per the project's own stack notes, unchanged for v1.1); `CC`/`CXX` set globally; `-ffile-prefix-map` injected by default; ccache built-in `http:`/`redis:` storage (deprecated in 4.14).

### Expected Features

**Must have (table stakes) for v1.1:**
- **Launcher setup and `--off` for C, C++ and CUDA variables.** `setup` writes `~/.local/share/slicecache/env.sh`, prints one source line, and removes its own marked lines on `--off`; warns when a launcher or `CC`/`CXX`/`CCACHE_*` already names another program. A GUI IDE on macOS does not read the shell profile: document it, show `-DCMAKE_C_COMPILER_LAUNCHER=...` or a preset.
- **A project root as basedir for C/C++ compiles** (FEATURES, ARCHITECTURE; STACK agrees via the git-root route). A tree with no `.git` (tarball, some CI) gets no sharing unless the user sets `SCCACHE_BASEDIRS`.
- **A written decision on debug-info and `__FILE__` paths on a cross-folder hit** (FEATURES, PITFALLS). This is a product decision, not a code detail (see Conflicts).
- **Non-cacheable flags are a normal compile, never an error** (SRC `gcc.rs`, `clang.rs`, `nvcc.rs`, `msvc.rs`): `-E -M -MM -P -save-temps -fsyntax-only -fstack-usage -frepo -fplugin= -fprofile-use -fmodules -fmodules-ts -fcallgraph-info -index-store-path`, multiple inputs, no input. Multiple `-arch` (macOS universal) is not cached unless `SCCACHE_CACHE_MULTIARCH` is set.
- **C/C++ lines in the stats the user reads, and a visible reason when slicecache did not start** (FEATURES, PITFALLS). `--show-stats` already prints C/C++ hits, non-cacheable and unsupported counts (EXP).
- **Correct depfiles with Ninja and Make** (FEATURES, EXP E1/E5): a second `ninja` in the same tree must print "no work to do". Holds only while direct mode is off.
- **`ccache-storage-slicecache`, protocol v1** (FEATURES, STACK): miss as `noop`, own deadline, `remote_only`, `compression = false`.
- **A measurement on a real CMake project** (FEATURES "definition of done"): candidates abseil-cpp (LTS tag `20260817.0`, SEARCH) and llama.cpp (C and C++, optional CUDA; set `GGML_CCACHE=OFF`). Runs: cold, warm, second folder, version series, peer, fault, ccache path, stock comparison. Proposed bars (the FEATURES author's proposal, not a requirement): warm hits near all of N; second folder at least 90% (v1.0 got 94%); disk and peer bytes separated from dedup and zstd.

**Should have (differentiators), after v1.1 core:**
- PCH proof across two folders for clang and GCC (PITFALLS E7 shows one correct run on Apple clang; see Conflicts).
- CUDA through nvcc on Linux x86_64 with a toolkit (llama.cpp CUDA case).
- Direct mode in `SccacheStorage` (`get/put_preprocessor_cache_entry`), once measurement shows the preprocessor dominates warm builds.
- Opt-in `-ffile-prefix-map=<root>=.` injection.
- ccache `info`/`exists` used for stats and `slicecache doctor` hints.

**Defer (v2+):**
- Linked C/C++ outputs (linker launcher). Link steps are `NotCompilation` today and pass through.
- Windows and MSVC (`/Z7` needed, no shared PDB; named-pipe CRSH; OPS-04).
- Meson (unverified: its `detect.py` looks only for ccache; LOW).
- Signed entries (TRUST-01) before strangers share objects.
- Distributed compilation and REAPI execution (a different product).
- Integrating buildcache (version 0.x, no helper protocol).

### Architecture Approach

The shape is one owner of the store lease and many thin clients. The v1.0 code already has the right seams: one sccache server per store (socket derived from the store path, `sccache_main.rs::server_socket`), `HttpFrontend` on `config.socket` with `/entry/{ns}/{key}`, and `Frontend::serve(cache, shutdown)` over an `Arc<dyn Cache>`. A front end never opens the store; it talks to the owner's socket. The `/entry` route is namespace-agnostic, so `Namespace::parse("ccache")` works without changes (ARCHITECTURE, SRC). The fork is not changed to start.

Path A (sccache launcher): `sccache cc -c x.c` in the build directory runs the same client code as `sccache rustc`, sends `Compile{exe, cmdline, cwd, env_vars}` to the server, and the server calls `SccacheStorage.get/put`. Direct mode is off (`use_preprocessor_cache_mode: false`, `SccacheStorage` takes the trait default). Every hit runs the preprocessor (SRC, MEAS: "Direct cache hits" 0 in all runs).

Path B (ccache helper): ccache starts or reaches the helper; the helper maps the CRSH key to `EntryKey { ns: "ccache", key }` and calls the cache. The store owner is still the sccache-based server.

**Components:**

| Component | New or modified | Responsibility |
|-----------|-----------------|----------------|
| `sccache_main.rs` (`share_between_folders`) | modified | Choose basedirs by what `argv[1]` is: keep cwd for rustc; for C/C++/CUDA use the project root (plus the user's own `SCCACHE_BASEDIRS` first) |
| `setup.rs` + `setup/launcher.rs` | modified, new file | Write `env.sh`, marked profile line (opt-in), conflict warnings, install the helper next to `sccache`; pure functions, unit-tested |
| `slicecache-crsh` (or `slicecache-ccache`) | new library crate | Codec plus `CrshFrontend: Frontend`; `get`, `put`, `remove`, `stop`, `info`/`exists` later; idle timeout via the `Clock` trait |
| `uds_cache.rs` (lifted from `client.rs`) | new file | `UdsCache: Cache` over HTTP/1 on `config.socket`; deadlines; every `get` fault is a miss; used by both the CLI and the helper |
| `serverstart.rs` | new file | Start `<programs>/sccache --start-server` when nobody listens (see Conflicts) |
| `bin/ccache-storage-slicecache.rs` | new binary | One-screen composition root: `from_environment()`, `UdsCache`, `SystemClock`, the frontend |
| `slicecache-sccache`, `http.rs`, `daemon.rs`, `late_cache.rs`, `slicecache-core`, the other stores and transports | unchanged | - |
| `scripts/check-architecture.sh` | modified | Add the new crate to the no-global-state list |
| `scripts/measure/cmake-front.sh`, `docs/measurements/` | new | Cold, warm, second folder, peer, versions, fault |

**Key patterns (ARCHITECTURE):**
- **Fault is a miss, enforced in one place** (`UdsCache`, like `LateCache`'s `PUT_LIMIT` 60 s and 5 s patience). The helper adds no error policy of its own.
- **One owner of the store lease.** `slicecache daemon` and the sccache server exclude each other (`Unavailable` on the second owner, SRC `daemon.rs`, `http.rs`, `late_cache.rs`).
- **Marked lines for anything setup writes**, extending the `# slicecache setup` convention (SRC `setup.rs`).
- **Passing through is not decoding:** both ends speak CRSH, so the helper does not need to parse requests (STACK).

**Wire format (STACK, SRC spec `doc/remote_storage_helper_spec.md`, identical at v4.14.4 and master):** integers in host byte order; `<key>` is a `u8` length plus up to 255 binary bytes; `<value>` is a `u64` length plus bytes; `<msg>` is a `u8` length plus UTF-8; status `<ok>` 0x00, `<noop>` 0x01, `<err>` 0x02 plus msg. Requests: get 0x00, put 0x01 (flags bit 0 = overwrite), remove 0x02, stop 0x03, info 0x04, exists 0x05. Greeting: 0x01 version, count, one capability byte each (0x00 get/put/remove, 0x01 info, 0x02 exists). No authentication: 0600 in a private folder is the whole model. Only self-contained entries are sent to remote storage (`Header.self_contained`, SRC `storage.cpp`).

**Major data-flow facts:**
- Entries go through `SccacheStorage`, which stores plain bytes; the entry is a zip of "Stored" members (ARCHITECTURE, SRC).
- An empty reply for a miss counts as a storage error in ccache 4.13.3+ (DOC news): the helper must answer `noop`, never `ok` with zero bytes.

### Critical Pitfalls

1. **Stale `__FILE__` and debug paths after a cross-folder hit (wrong code, silent).** The cwd basedir strips the root from string literals in the preprocessed text. In-tree, `__FILE__` is shared across folders and the second folder gets the first folder's path (PITFALLS E3, HIGH on this machine: `w.c.o` holds folder c's path after a 3 of 3 hit). Prevent: decide one state per project: (a) no basedir and no prefix map (per-folder key for sources with a path in their text); (b) root basedir **plus** `-ffile-prefix-map=<root>=.` (both spellings); or (c) cwd basedir (defective, do not ship for C/C++). Test: two in-tree folders, one source with `__FILE__`; no path of folder 1 in object 2 (`strings -a`). Warning sign: an `assert` message naming another folder.

2. **Dependency files and debug info after a hit.** `DW_AT_comp_dir` and object paths come from the builder's folder (EXP E4, accepted for Rust under D-09). The `.d` file is written by the local preprocessor, so Ninja reports "no work to do" after a cross-folder hit (EXP E1, E5). If direct mode is ever enabled, the stored `.d` names the other folder's headers and Make stops with "No rule to make target". Prevent: keep direct mode off, and add a regression: second `ninja -n` says no work, `make -q` is clean.

3. **The ccache helper must exist, start fast, and never die at start (MEAS E8, E9, E11).** A `remote_storage` URL whose helper is not found is a build error (`unknown remote storage scheme`, exit 1, no object). A helper that exits at start costs about 10 s per ccache process with a local miss (`max(data-timeout, 10 s)`; `data-timeout=1s` does not change it). After a failure ccache marks the backend failed for that process and the compile goes on as a miss (SRC `storage.cpp`). Prevent: absolute `helper=` (E11, PATH never matters) or `crsh:` URL; the helper binds the socket first and answers in milliseconds even with the daemon down; setup checks that the helper runs; `slicecache unsetup` removes the line.

4. **A cache fault must become a miss on every path, including the non-store paths.** An I/O error while restoring an output (full disk, read-only folder) fails the compile unless it is a decompression failure (SRC `compiler.rs` 733 to 742). `SCCACHE_IGNORE_SERVER_IO_ERROR=1` (set by the wrapper) covers a dead server only. Prevent: one fault matrix for both front ends, each case asserting exit 0 and a correct object: daemon killed mid-build, truncated entry, missing chunk, slow or silent peer, read-only output folder, disk full, no server can start (bad `TMPDIR`), helper missing, helper hung. Reuse the v1.0 harness.

5. **Tests and setup that reach the user's real caches.** Stock sccache listens on `127.0.0.1:4226` with a user disk cache; `SLICECACHE_STORE` alone does not isolate, because the config comes from `~/.config/slicecache/config.toml` unless `SLICECACHE_CONFIG` points at an own file. Prevent: every test sets its own `SLICECACHE_STORE`, `SLICECACHE_CONFIG`, `SCCACHE_DIR`; the binary is `CARGO_BIN_EXE_sccache`; the harness fails if 4226 is used; teardown runs `--stop-server` and `ccache --stop-storage-helpers`. This is the first phase.

Also important, lower severity: macOS symlinked roots (`/tmp` is `/private/tmp`; the root must be emitted in realpath and logical spellings, PITFALLS 3); compiler identity in the key (Xcode, SDK, Homebrew LLVM are different keys, correct but not shared, PITFALLS 8); time macros never hit (PITFALLS 9); ccache sloppiness is not in the key (`time_macros`, `file_stat_matches` would serve stale objects to peers; setup sets none, PITFALLS 13); CUDA is cached per sub-command (`fatbinary` and `nvlink` are not cacheable; a hit still starts nvcc once, PITFALLS 16).

## Implications for Roadmap

The four research files agree on the order: test isolation and the C/C++ sccache path first (no new process, shows value fastest), then setup, then measurement, then the ccache path, then hardening; CUDA last. ARCHITECTURE and FEATURES propose the same A1 to A3, B1 to B4, C split. Phase numbers below are suggestions and continue from the v1.0 numbering only if the roadmapper decides so.

### Phase 0: Test harness and isolation
**Rationale:** PITFALLS says it first: every later test depends on it, and the stock sccache on 4226 must never be reached.
**Delivers:** test helpers that set `SLICECACHE_STORE`, `SLICECACHE_CONFIG`, `SCCACHE_DIR` and use `CARGO_BIN_EXE_sccache`; a port 4226 check; teardown for `--stop-server` and `--stop-storage-helpers`.
**Avoids:** Pitfall 5 (test isolation).

### Phase A1: C/C++ through the linked sccache (project root and debug-path policy)
**Rationale:** The smallest slice that shows value, using only `cc`. The basedir is the one real code gap. Reproduce first (red test: cwd basedir gives a miss in an out-of-tree second folder, and a wrong hit in-tree with `__FILE__`), then fix.
**Delivers:** `basedirs_for(argv1, cwd, fs)` pure function with unit tests; project-root detection (decision on `.git` only versus also `CMakeLists.txt`, plus a `SLICECACHE_ROOT`-style override; see Conflicts); the chosen debug-path state (a, b or c); tests in `crates/slicecache/tests/cpp.rs`: second compile is a hit; entries land in namespace `sccache-plain`; a fault in the store still compiles; out-of-tree and in-tree layouts; `__FILE__` in folder 2 has no path of folder 1 (`strings -a`); `ninja -n` clean after a cross-folder hit; both `/tmp` and `$HOME` roots.
**Uses:** the fork as is (or the v0.22.0 merge if the decision is the git-root route); `SCCACHE_BASEDIRS` per compile (SRC: read from each compile's env).
**Implements:** `share_between_folders` change only; the fork is not changed (ARCHITECTURE).
**Avoids:** Pitfalls 1, 2, 3, 14 (server started before the build, Ninja and Make).
**Needs a decision first:** debug-path state (a, b or c), and whether `-ffile-prefix-map` is injected or only documented. See Conflicts.

### Phase A2: Setup for the C/C++ launcher
**Rationale:** Depends on A1 (the launcher is only useful with the right basedir). Keep it in its own commit; setup is shared with the ccache work.
**Delivers:** `env.sh` (CMake launcher variables for C, CXX, CUDA; OBJC variants optional), a fish variant, `--off` that leaves `bin/sccache` on disk (a cached dangling launcher path breaks CMake builds, STACK), conflict warnings (`CC`, `CXX`, `CCACHE_*`, a launcher naming another tool), printed minimum CMake version (assume 3.17+ until verified), a note that existing build trees need a reconfigure, and that GUI IDEs do not read shell profiles.
**Avoids:** Pitfall 14 (generator and server start), Pitfall 3 (symlinks, the root spelled both ways), and the "setup removes launchers completely" gap (`--off` keeps the binary).
**Tests:** `crates/slicecache/tests/setup.rs` in a sandboxed home; a real CMake configure, build, wipe, rebuild, `stats` shows hits; a build with no server running and a bad `TMPDIR`.

### Phase A3: Measurement on a real CMake project
**Rationale:** The only proof of the milestone claim. Nothing in C/C++ dedup is measured yet.
**Delivers:** `scripts/measure/cmake-front.sh` and `docs/measurements/cmake-front.md`; run 0 to 8 from FEATURES (count N from `compile_commands.json`; cold, warm, second folder with `comp_dir` and `__FILE__` check, a version series of 3 or more commits, peer on a second machine, fault, ccache path, stock comparison); non-cacheable reasons printed next to the hit rate; "put, never hit" count; compiler digest and `__VERSION__` noted for peers.
**Uses:** abseil-cpp (`-DBUILD_TESTING=OFF` or a local googletest) first; llama.cpp (`GGML_CCACHE=OFF`) for the CUDA follow-up.
**Platforms:** macOS (Apple clang) and Linux GCC on the OrbStack pair. Every EXP so far is Apple clang; the first GCC result is still missing.
**Avoids:** Pitfalls 7, 9, 15 (counts and sizes), 8 (compiler identity).

### Phase B0: Spike the ccache path with real ccache 4.14
**Rationale:** Three open points decide the design and cannot be settled by reading: the URL form (`crsh:` versus `slicecache://...|helper=`), what ccache does after an `err` or a timeout (LOW), and whether `put` replaces an existing key (manifests are rewritten; STACK gap). Also the owner question (below).
**Delivers:** a short written decision with the test results: `crsh:` with nothing listening (E-run: `Marking remote storage backend as failed`, compile succeeds in 0.16 s); helper with absolute `helper=`; helper that exits (10 s); ccache behavior on `err` versus `noop`; `put` overwrite behavior.
**Needs research:** yes (see Research Flags).

### Phase B1: CRSH codec and frontend (pure)
**Rationale:** No ccache binary needed; the spec is precise. Can run in parallel with A2 and A3.
**Delivers:** the codec crate; `CrshFrontend: Frontend` over `Arc<dyn Cache>`; tests with an in-memory `Cache` and a virtual `Clock`; `tokio::io::duplex`; proptest on framing; host byte order (`from_ne_bytes`); key at most 255 bytes; `value` length checked against `max_entry_bytes` (default 1 GiB) before allocating; `get` reads the whole body before answering `<ok>`; `put` always overwrites (a test that a second put replaces the first); `remove` answers `noop`; `stop` ends the helper at once; `info` first, `exists` later.
**Avoids:** Pitfalls 10, 11 (framing, socket, concurrency: a slow `put` must not block `get`).

### Phase B2: Store access for the helper (`UdsCache`, server start)
**Rationale:** The helper must reach the store without opening it (one lease). Lifting `client.rs` into `UdsCache` also serves the CLI.
**Delivers:** `uds_cache.rs` with constants: about 5 s for a `get` miss (below ccache `data-timeout` 10 s) and about 30 s for a `put`; tests against a real `HttpFrontend` on a temp socket; kill the server mid-request, which gives a miss; `serverstart.rs` policy (see Conflicts for whether it starts the server at all).
**Avoids:** Pitfall 4 and the deadline nesting (PITFALLS 8).

### Phase B3: Helper binary, install and ccache setup
**Rationale:** Needs B1, B2 and A2.
**Delivers:** `crates/slicecache/src/bin/ccache-storage-slicecache.rs`; the helper installed beside `sccache` (`install()` list becomes a const array); `release.yml` and `install.sh` updated; `setup --ccache` writes `remote_storage`, `compression = false`, `remote_only` (decision from B0 and A3); the socket at `CRSH_IPC_ENDPOINT` with umask 077; the helper binds first; a log file for it (ccache drops its stderr); idle exit from `CRSH_IDLE_TIMEOUT` (0 = never).
**Avoids:** Pitfalls 3, 4, 10, 12, 13 (defaults: no sloppiness, `compression = false`).

### Phase B4: Real ccache test and measurement
**Rationale:** Only real ccache proves the protocol and the fault behavior.
**Delivers:** a CI job with ccache 4.14.x (Ubuntu apt may be older: build from source or use brew on the macOS job); fault matrix (helper missing, helper exits at start, helper hangs, daemon down, daemon slow); the A3 runs on the ccache path (`ccache -s` hits); comparison with the sccache path on the same project. Test `XDG_RUNTIME_DIR` set to a 100-character path (`sun_path` limit).
**Avoids:** Pitfalls 4, 10, 11, 12.

### Phase C: Hardening and documentation
**Rationale:** Closes "a fault is a miss, never a build error" for C/C++ across both paths.
**Delivers:** fault injection on both paths (daemon killed mid-build, stalled peer, full cache); the idle-timeout decision; the docs: launcher variables, `-ffile-prefix-map=<root>=.` for debuggers, shared toolchains needed on all peers, GUI IDE limits, `hash_dir` and `base_dir` behavior.

### CUDA (last, on Linux with a toolkit; its own research)
**Rationale:** nvcc is untested on every machine in this research. Source read only (LOW).
**Delivers:** the llama.cpp CUDA case (`-DGGML_CUDA=ON -DGGML_CCACHE=OFF`) on a Linux x86_64 host with the toolkit; per sub-command hit counts (`cicc`, `cudafe++`, `ptxas`; `fatbinary` and `nvlink` are not cacheable); `-gencode` multi-arch; `-rdc=true`; `NVCC_PREPEND_FLAGS`/`NVCC_APPEND_FLAGS` parsing; gated tests that pass without a toolkit.

### Phase Ordering Rationale

- **A before B:** A adds no process and no protocol, and it has a measurement that can fail. B depends on the setup changes of A2 and on the owner decision.
- **Test isolation first (Phase 0):** the harness must not reach a foreign sccache or a foreign config.
- **Measurement before the ccache path:** A3 tells us whether the C/C++ dedup claim holds at all. If it does not, B's value drops, and the roadmap should say so.
- **B0 before B1 code is committed:** the URL form and the fault behavior of ccache change the protocol surface and the setup text.
- **Pitfall avoidance:** the basedir decision (A1) comes before any measurement, because a measurement with the wrong basedir measures the wrong thing (FEATURES: the "second folder" number is wrong without root detection).

### Research Flags

Phases needing deeper research or a decision during planning:
- **Phase A1:** the debug-path policy (product decision, owner to answer); whether to inject `-ffile-prefix-map`; cross-folder PCH (untested); `-MP` is wrongly listed in `docs/Local.md` (PITFALLS: follow the code).
- **Phase B0:** the exact `remote_storage` syntax for `helper=` properties (MEDIUM); what ccache does after `err` (LOW); `put` replace semantics (inferred from `Storage::put` `Overwrite::yes`, not shown); the owner question for ccache-only users (decision).
- **Phase A3:** Linux GCC behavior (no run); abseil and llama.cpp sizes (not counted).
- **CUDA phase:** everything (LOW). Needs a Linux x86_64 host with the toolkit.

Phases with standard patterns (skip research-phase):
- **Phase 0 (harness):** the v1.0 `tests/common` and `tests/sccache.rs` are the model.
- **Phase A2 (setup text and `--off`):** the cargo MARK convention in `setup.rs` is the model; the CMake launcher variables are documented (DOC).
- **Phase B1 (codec):** the spec gives the framing exactly; proptest covers it.
- **Phase B2 (`UdsCache`):** `client.rs` and `LateCache` are the models; the deadlines are constants with tests.

## Conflicts Between the Research Files

Where the four files disagree, the roadmapper should see both positions and the reason. Each row says which evidence is stronger.

| # | Question | Positions | Assessment |
|---|----------|-----------|------------|
| 1 | **Who hosts the CRSH server when only ccache runs** | STACK: the daemon serves `crsh:<socket>` itself (no helper process needed for the server side); the pass-through helper is optional. ARCHITECTURE: the helper is a thin client of the sccache-based server over HTTP on `config.socket`, and it starts `sccache --start-server` when nobody listens. FEATURES: "nothing hosts the store" with only ccache in use; open point. PITFALLS: the helper answers `err` quickly when the daemon is down, and must not exit. | **Unresolved.** Agreement on the constraint: one lease owner, and the sccache-based server is that owner (all files, SRC). The open point is whether ccache's use may start that server. STACK's "helper does not start it" is the safe default (no second owner, no lock fights); ARCHITECTURE's auto-start with `SCCACHE_IDLE_TIMEOUT=0` removes the idle-death problem (ARCHITECTURE pitfall 1, which STACK does not mention). Decide in B0. |
| 2 | **Default remote_storage form** | STACK: `crsh:<socket>` by default (a missing helper cannot break the build; measured with E-run: no listener = miss in 0.16 s). ARCHITECTURE and PITFALLS: `slicecache://...|helper=<absolute path>` (the helper process is the normal case). | **Prefer STACK's `crsh:` default if the daemon serves CRSH** (safer, measured). The helper form stays for tools that want ccache to spawn it. Decide in B0. |
| 3 | **Where root detection lives** | STACK: upstream v0.22.0 `SCCACHE_BASEDIRS_GIT_ROOT` after merging the fork (conflicts in two files). ARCHITECTURE and FEATURES: a pure function in the slicecache client (`share_between_folders` or `basedirs_for`), no fork change to start, and the fork is "unchanged for the baseline". | **Both work for the git case;** the fork route also finds the root from the source file, which ARCHITECTURE wants too. The fork merge is larger work with a conflict. Either route must read the source file's path (not only the cwd). Decide in A1; the v0.22.0 merge should not block A1 if the client-side function is used. |
| 4 | **The basedir for C/C++ is the project root** | STACK, ARCHITECTURE, FEATURES: a root basedir (STACK: `SCCACHE_BASEDIRS_GIT_ROOT`; ARCHITECTURE: `<root>:<cwd>`). PITFALLS: a root basedir without a prefix map is state (c), which is defective for `__FILE__` in-tree (E3); a basedir is safe only together with `-ffile-prefix-map`, or with no basedir. | **Reconciled by layout:** STACK E1 and FEATURES show that the cwd basedir gives a `__FILE__` **miss** when the build is out of tree (the source is not under the build dir); PITFALLS E3 shows a **wrong hit** when the build is in-tree (the cwd is the root and strips the literal). A root basedir fixes out-of-tree misses; in-tree needs the prefix map or per-folder keys for sources with a path in their text. Phase A1 must test both layouts. |
| 5 | **Inject `-ffile-prefix-map` or not** | STACK: do not inject yet; document it. ARCHITECTURE: do not inject (anti-pattern 4). FEATURES: opt-in injection later (P2), default off. PITFALLS: state (b) is the safe shared state (basedir plus prefix map), which implies injecting it. | **Majority: do not inject by default.** PITFALLS's state (b) is the strongest correctness case and it needs a compiler-version gate (GCC 8+, Clang 10+, MEM) and a `__FILE__` runtime change. Decide with the owner (the debug-path question, below). |
| 6 | **Debug-path state: keep -g builds per folder, or share them** | FEATURES: recommends (b) cwd in the key when the compile has `-g` and no prefix map (ccache's `hash_dir` behavior), so debug builds do not cross folders and release builds do; (c) prefix-map opt-in. STACK and ARCHITECTURE: accept shared objects with the builder's `comp_dir` (as Rust D-09), document the prefix map. PITFALLS: state (a) with per-folder keys for sources with paths in their text. | **Product decision; ask the owner.** The three files give three different defaults. The measurement in A3 (run 3: `comp_dir` and `__FILE__` checks) decides the cost of each. Do not hide this choice in code. |
| 7 | **Is PCH cached correctly** | STACK: text PCH "probably fine, but this was not run" (LOW). PITFALLS E7: both PCH steps cached on Apple clang, and the second object was correct after the PCH body changed (HIGH on this machine). FEATURES: accepted, but a cached PCH from folder A in B is not proven. | **PITFALLS has the only run.** Treat PCH as correct for one case on clang; cross-folder PCH and GCC `.gch` stay untested. STACK's LOW was written before E7 existed. |
| 8 | **Depfile after a cross-folder hit** | ARCHITECTURE (pitfall 7 and fork risks): the depfile "holds the paths of the folder that built, so a second folder's ninja may rebuild" (not tested). STACK E5, FEATURES EXP, PITFALLS E1: correct, `ninja -t deps` names only B's headers, `ninja` says "no work to do". | **Measured results win:** three runs agree. Keep the regression test (second `ninja -n`), and drop ARCHITECTURE's warning as a fork risk. |
| 9 | **Helper error answer: `err` or `noop` on a fault** | PITFALLS: answer `err` at once when the daemon is down, `noop` for a miss. ARCHITECTURE: every fault on `get` is a miss, so `noop`. FEATURES: what ccache does after `err` is not verified. | **Unresolved (LOW).** Use `noop` for every `get` fault until B0 shows what ccache does with `err`. A failed `put` maps to `noop` too, unless B0 says otherwise. |
| 10 | **Capabilities in the greeting** | STACK: only capability 0x00 in v1.1; `info` next, `exists` later. ARCHITECTURE: greeting lists 0x00 and 0x02 (`exists`). PITFALLS: require 4.14.x for `exists` and `info`. | **STACK is more careful** (it reads the spec's rule that clients check a capability before they send an op). Advertise only what the frontend implements. Decide in B1. |
| 11 | **ccache minimum version** | STACK: floor 4.13, test on 4.14.x. ARCHITECTURE: 4.13+. PITFALLS: require 4.14.x (startup race fix, 4.13.5 timeouts). | **Floor 4.13 for the protocol, CI on 4.14.x.** PITFALLS's reasons (startup race, timeouts) are real but are fixes; state them in the docs and in setup's version hint. |
| 12 | **Crate name** | STACK: `slicecache-crsh`. ARCHITECTURE: `slicecache-ccache`. | Naming only. Pick one at B1; this summary uses `slicecache-crsh` for the protocol crate. |
| 13 | **Absolute path in the CMake cache** | STACK: absolute launcher path in `env.sh` (`$HOME/.local/share/slicecache/bin/sccache`). PITFALLS: a launcher stored in `CMakeCache.txt` holds an absolute path; copying the cache to another machine breaks it; prefer a program name or a preset. | **Both true:** the absolute path is needed for CMake to find it reliably; the cache-copy case is a documented limit. Put it in the docs, not in code. |
| 14 | **Measured dedup for C/C++** | FEATURES: chunk dedup across C/C++ versions is a **hypothesis**; the v1.0 numbers (0.30 of the size) are for Rust entries. STACK and ARCHITECTURE assume plain entries share chunks (`plain_entries()` true). PITFALLS: ccache entry headers and checksums may cost dedup (MEM, LOW). | **No measurement exists for C/C++.** Keep dedup as a hypothesis in every document until A3 runs. |

## Confidence Assessment

| Area | Confidence | Notes |
|------|------------|-------|
| Stack | MEDIUM-HIGH | sccache behavior from fork source and MEAS runs; ccache protocol from the spec (SRC, identical at 4.14.4 and master) and runs with ccache 4.14.3; CMake launcher from DOC read through a summarizer (MEDIUM); nvcc not run (LOW); fork merge dry-run only |
| Features | MEDIUM | sccache side HIGH (EXP on one toy project, Apple clang; no GCC, no real project); ccache side LOW to MEDIUM (docs only, no helper run in FEATURES); bars for the measurement are a proposal |
| Architecture | HIGH for v1.0 code, MEDIUM for the ccache side | SRC for every v1.0 seam (`sccache_main.rs`, `http.rs`, `daemon.rs`, `late_cache.rs`, `setup.rs`); ccache helper and `remote_storage` syntax from DOC; the owner question is a choice, not a fact |
| Pitfalls | MEDIUM-HIGH | E1 to E11 run on this machine (HIGH for the machine and versions); Linux, GCC, CUDA, PCH relocation untested (LOW); ccache internals read from `master` (MEDIUM where it matches the 4.14.3 binary) |

**Overall confidence:** MEDIUM-HIGH for the C/C++ sccache path and its basedir problem; MEDIUM for the ccache path; LOW for CUDA and Windows (out of scope).

### Gaps to Address

- **Who hosts the CRSH server and who starts the store owner for ccache-only users** (Conflict 1): decide in B0 with a real run. Until then, setup must not start the daemon silently.
- **Debug-path policy** (Conflicts 5 and 6): product decision for the owner. Phase A1 cannot finish its test without it.
- **`remote_storage` syntax and fault behavior** (Conflicts 2 and 9): B0 with ccache 4.14.x. `err` versus `noop` after a fault is unknown (LOW).
- **`put` replacing an existing key:** manifests are rewritten (direct mode of ccache); the engine's `commit_blob` path is inferred, not shown. Test in B1 and in the engine.
- **Entry header overhead of ccache with compression off:** `compression = false` is necessary, not shown to be sufficient for dedup. Measure with `slicecache stats` after a ccache run in B4.
- **Linux and GCC:** every experiment is Apple clang on macOS (Intel). The first GCC result is in A3. `-ffile-prefix-map` floor for Apple clang and clang's `SOURCE_DATE_EPOCH` support: MEM.
- **PCH across folders, `.gch` on GCC, `-Xclang -emit-pch` forms of CMake:** untested. PCH moved to another folder carries absolute paths (MEM).
- **`SCCACHE_CACHE_MULTIARCH` on macOS universal builds:** the flag makes the fork preprocess once per arch; correct objects not checked.
- **Time macros** (`__DATE__`, `__TIME__`, `__TIMESTAMP__`): every build is a new key; no measurement of the "put, never hit" count.
- **nvcc:** source read only; no toolkit on the dev Mac. Per sub-command hit counts and `-arch` lists are unknown. CUDA is a separate phase with its own research.
- **Meson:** unverified; `detect.py` looks only for ccache; sccache not found (LOW). Spike or drop.
- **Starting the store owner inside a Ninja or Make job:** the server could inherit pipes or the jobserver (SRC `Xcode.md`); test `ninja` and `make -jN` from a state with no server running.
- **Cargo build scripts (`cc-rs`, `RUSTC_WRAPPER` prefix):** C compiles from `build.rs` may already go through the linked server today; check `--show-stats` after a cargo build with a bundled C dependency (STACK, DOC, MEM for the exact rule).
- **Cross-platform sccache C/C++ direct mode:** off; the cost on warm builds is unmeasured (EXP shows 0 direct hits).
- **Owner question for setup:** whether `setup --ccache` starts the daemon or the helper does; whether `unsetup` stops it.

## Sources

### Primary (HIGH confidence)
- `third_party/sccache` fork (branch `slicecache-linked`, v0.21.0 + 32 commits): `src/compiler/{c,gcc,clang,msvc,nvcc,compiler,linked}.rs`, `src/util.rs`, `src/config.rs`, `src/cache/{storage,cache_io}.rs`, `src/cmdline.rs`, `src/server.rs`, `src/commands.rs`, `README.md`, `docs/{Local,Caching,Configuration,Xcode,ResponseFiles,Webdav}.md` (SRC)
- Upstream sccache commits `c4d9248c`, `1287db4b`, `e589c539`, `04854306`, `a3556bce`, `b7f0db94`, and `git log v0.21.0..v0.22.0`; `git merge-tree` dry run (SRC, MEAS)
- slicecache repo: `crates/slicecache/src/{sccache_main,setup,daemon,client,http,late_cache,config,lib}.rs`, `crates/slicecache/src/bin/sccache.rs`, `crates/slicecache/tests/{sccache,setup}.rs`, `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache-api/src/lib.rs`, `crates/slicecache-core/src/engine.rs`, `scripts/check-architecture.sh`, `.github/workflows/{release,rust}.yml`, `install.sh`, `.planning/PROJECT.md`, `Cargo.lock` (SRC)
- ccache `doc/remote_storage_helper_spec.md` (v4.13, v4.14.4, master, diffed), `doc/news.adoc` (read to 4.14.4; the last 69 KB not read), `src/ccache/storage/storage.cpp`, `storage/remote/helper.cpp` (master) (SRC; behavior confirmed by MEAS with ccache 4.14.3)
- Own runs on 2026-12-21: STACK MEAS (toy CMake+Ninja project, fork debug binary, isolated store and socket under `/tmp`); FEATURES EXP cases 1 to 4; PITFALLS EXP E1 to E11 (MEAS/EXP, HIGH for this machine)

### Secondary (MEDIUM confidence)
- ccache manual `ccache.dev/manual/latest.html` (4.14.4): helper lookup order, properties, `compression`, `remote_only`, `base_dir`, `hash_dir`, `file_clone`/`hard_link` rules, timeouts (DOC)
- CMake `envvar/CMAKE_LANG_COMPILER_LAUNCHER`, `variable/CMAKE_LANG_COMPILER_LAUNCHER`, `prop_tgt/LANG_COMPILER_LAUNCHER` (DOC via summarizer, STACK; `cmake --help-variable` on CMake 4.4.4, FEATURES)
- Fork `docs/Xcode.md` and the `Caching.md` multiarch rules (SRC)
- llama.cpp `docs/build.md` (`GGML_CCACHE` default ON, `GGML_CUDA`, DOC); abseil `CMake/README.md` (DOC)
- `cc-rs` `src/lib.rs` env list (RUSTC_WRAPPER rule; partial read, DOC)
- buildcache README (gitlab.com/bits-n-bites/buildcache) (DOC)

### Tertiary (LOW confidence, needs validation)
- abseil-cpp LTS tag `20260817.0` (2026-08-18) via GitHub API (SEARCH)
- sccache issue 35 and Mozilla bug 1524662 on prefix maps and `-EP` with sccache (SEARCH)
- sccache issue 2630 (C++20 modules, cited as the reason `-fmodules` is refused) (SEARCH)
- mesonbuild `mesonbuild/compilers/detect.py` (ccache detection only); Meson docs search for sccache (DOC/SEARCH)
- crates.io searches `ccache-storage`, `crsh`, `ccache storage helper`, `ccache` on 2026-12-21: no protocol crate found (REG, absence of evidence)
- Gradle, Maven, Nx, Turbo, BuildKit, Go GOCACHEPROG: not relevant to v1.1; no claims from them used here

---
*Research completed: 2026-12-21*
*Ready for roadmap: yes, after the decisions in Conflicts 1, 5, 6 and the ccache spike (B0)*
