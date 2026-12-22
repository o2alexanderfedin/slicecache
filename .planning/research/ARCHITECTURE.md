# Architecture Research

**Domain:** C/C++ (and CUDA) front ends for an existing P2P build cache (milestone v1.1)
**Researched:** 2026-12-21
**Confidence:** HIGH for what the v1.0 code does; MEDIUM for the ccache side (docs only, no real ccache run); LOW for nvcc. Tiers follow the project tag table (SRC/DOC/MEM) in `.claude/CLAUDE.md`, not the `classify-confidence` seam.
**Scope:** only how the two C/C++ paths fit the v1.0 code. Read from the repo at `feature/milestone-v1.1-cpp`.

Confidence tags: SRC = read in this repo or in `third_party/sccache` (HIGH for what the code does today). DOC = official docs page (MEDIUM). MEM = memory, not re-checked (LOW).

## Summary (the decisions)

1. **Path A (sccache as compiler launcher) needs no new process and no new crate.** The installed `~/.local/share/slicecache/bin/sccache` is already "sccache plus slicecache storage" in one process. `sccache gcc -c x.c` talks to the same server over the same Unix socket as `sccache rustc`. Entries go through `SccacheStorage` in `crates/slicecache-sccache`, which already says `plain_entries() == true` for all languages. (SRC)
2. **The one real code gap in path A is the basedir.** `share_between_folders()` in `crates/slicecache/src/sccache_main.rs` sets `SCCACHE_BASEDIRS` to the current directory. For cargo that is the workspace root, which is right. For CMake/Make it is the **build directory**, not the source tree, so the source path stays in the key and a second folder misses. It must choose the project root for non-rustc compiles. (The code that sets `cwd` is SRC; "the second folder misses" is **inferred from reading, not reproduced**. Reproducing the miss is the first task of phase A1.) The root must come from the source-file argument as well as from `cwd`: a build dir outside the repo has no `.git` ancestor, and the fork's `compilation_tree_root` also checks the input file first, then `cwd`.
3. **Path B (ccache helper) is a thin client of the process that already owns the store lease.** The helper never opens the store. It speaks the ccache IPC on its own socket (`CRSH_IPC_ENDPOINT`) and forwards `get`/`put` to the existing HTTP-over-Unix-socket front end (`/entry/{ns}/{key}` on `config.socket`). That route already exists in `crates/slicecache/src/http.rs`, and `client.rs` already speaks it. (SRC)
4. **The lease owner stays the sccache-based server.** Do not make `slicecache daemon` the owner for ccache users: both bind the same store lock and the same `daemon.sock`, so whoever starts second loses, and a lost sccache server means "no cache" for cargo. The helper starts `sccache --start-server` when nobody listens. (SRC for the conflict; the choice is mine)
5. **Setup cannot write a global switch for C/C++ the way it does for cargo.** Cargo has `~/.cargo/config.toml`; CMake and Make have no user-level config file. The switch is environment: `CMAKE_<LANG>_COMPILER_LAUNCHER` (the CMake docs say the variable is initialized from the environment variable of the same name; the variable dates from CMake 3.4, the version of the env initialization is not stated, DOC) for path A, and `CCACHE_REMOTE_STORAGE` / `ccache.conf` for path B. So setup writes an `env.sh` and, optionally, one marked line in the shell profile.
6. **Two paths do not share entries.** sccache keys and ccache keys differ, so each has its own namespace (`sccache-plain` today, `ccache` new). Chunk dedup still works across them, and peers are shared by both, because everything goes through one `Engine`.

## Standard Architecture

### System Overview (v1.0, as read from the code)

```
cargo build
  |  rustc-wrapper = ~/.local/share/slicecache/bin/sccache   (~/.cargo/config.toml, lines marked "# slicecache setup")
  v
[sccache CLIENT]  = crates/slicecache/src/bin/sccache.rs -> slicecache::sccache_main()
  | sets in its own env, before sccache parses argv:
  |   SCCACHE_SERVER_UDS=/tmp/slicecache-<uid>/<hash(store path)>.sock    <- one server per store
  |   SCCACHE_IGNORE_SERVER_IO_ERROR=1, SCCACHE_CACHE_LINKED=1, SCCACHE_BASEDIRS=<cwd>,
  |   SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS=<all env names but OUT_DIR>, SCCACHE_IDLE_TIMEOUT=0 (only if sharing)
  | Request::Compile { exe, cmdline, cwd, env_vars }   <- env_vars includes SCCACHE_BASEDIRS
  v
[sccache SERVER] = same binary re-executed with SCCACHE_START_SERVER=1 (run_server_process)
  |  one process:
  |   - sccache compile pipeline (hash, run compiler, pack entry)
  |   - storage = SccacheStorage (crates/slicecache-sccache)  -> Arc<dyn Cache> = LateCache (opens in background; fault = miss)
  |        Cache = Engine (slicecache-core) with Parts{ SliceStore, RedbIndex, FastCdcChunker, AskAllPeers, libp2p Node, LruLimit }
  |   - HttpFrontend on config.socket (default <store>/daemon.sock): PUT/GET /entry/{ns}/{key}, GET /stats
  |   - owns the store lease: StoreFolder::open(...) then std::mem::forget(folder)
```

Facts that matter for the new work (SRC):

| Fact | File | Consequence for C/C++ |
|------|------|-----------------------|
| One server per store, its socket is derived from the store path | `sccache_main.rs::server_socket` | C/C++ compiles from any folder reach the same server and the same lease. No new daemon. |
| The client sets `SCCACHE_BASEDIRS` in its own env before `main_with_storage`; the request carries `env_vars`; the server calls `compile_basedirs(&env_vars, storage.basedirs())` per compile | `sccache_main.rs`, `third_party/sccache/src/compiler/c.rs:444`, `src/config.rs:1398` | Basedirs are **per compile and set by the client**. The right place to fix C/C++ roots is the client side, in `share_between_folders`. No fork change is needed. |
| Direct (preprocessor-cache) mode is off by default and `SccacheStorage` stores no preprocessor entries | `config.rs:286` (`use_preprocessor_cache_mode: false`), `slicecache-sccache/src/lib.rs:138` | Every C/C++ compile runs the preprocessor, then hashes. Correct, but slower than ccache direct mode. Not a blocker. Leave it. |
| `plain_entries()` is true and the entry is a zip of uncompressed members | `slicecache-sccache/src/lib.rs` | Object files are chunked uncompressed, so dedup works for C/C++ with no new code. |
| Server idle timer is reset only by sccache compile requests; default 600 s; `0` disables | `third_party/sccache/src/server.rs:78,165`; `sccache_main.rs` sets 0 only when `config.network` is set | Traffic on `daemon.sock` does not keep the server alive. This matters for path B (see pitfalls). |
| The store lease and the socket lock are exclusive: a second owner fails with `Unavailable` | `daemon.rs::run`, `http.rs::lock/remove_stale`, `late_cache.rs` | A client must never open the store. `slicecache daemon` and the sccache server exclude each other. |
| `setup` edits `~/.cargo/config.toml` between lines ending in `# slicecache setup`, installs `sccache` and `slicecache` into `~/.local/share/slicecache/bin`, stops the server, warns when variables override the switch | `setup.rs` | Reuse the MARK idea and the install list. The install list has two fixed names; the helper must be added. |
| `config::from_environment()` is the only reader of env/flags/TOML; both the server and any other binary can call it | `config.rs` | The helper finds the same store and socket as the server without new settings, if it inherits `SLICECACHE_*` env. |

### Recommended Architecture for v1.1

```
CMake / Make / Ninja                                  ccache (4.13+)
  |  launcher = .../bin/sccache <cc>                    |  remote_storage = slicecache://local helper=.../ccache-storage-slicecache
  v                                                     v
[sccache CLIENT]  (MODIFIED: basedir = project root)   [ccache-storage-slicecache]  (NEW bin, started by ccache, shared by ccache procs)
  | UDS (sccache protocol)                              |  listens on CRSH_IPC_ENDPOINT   (NEW crate: slicecache-ccache = Frontend impl)
  v                                                     |  forwards to Arc<dyn Cache> = UdsCache  (NEW: client.rs lifted to a Cache impl)
[sccache SERVER] one process, owns the lease  <---------+  HTTP/1 over config.socket   GET|PUT /entry/ccache/{hex}
  SccacheStorage -> LateCache -> Engine -> SliceStore + RedbIndex + libp2p Node
  HttpFrontend (existing, unchanged)
```

### Component Responsibilities

| Component | New / Modified | Responsibility | Talks to |
|-----------|----------------|----------------|----------|
| `crates/slicecache/src/sccache_main.rs` (`share_between_folders`) | **Modified** | Pick basedirs by what is wrapped: keep `cwd` when `argv[1]` is a rustc; for a C/C++/CUDA compiler use the project root plus `cwd`. The root is the nearest ancestor with `.git` (a dir or a file, for worktrees) of the **source file named in argv** (first argument that is an existing `.c/.cc/.cpp/.cu/...` path, absolute or relative to `cwd`), else of `cwd`; fallback `cwd` only. User-set `SCCACHE_BASEDIRS` still wins. Pure function `basedirs_for(argv1, cwd, fs)` so it is unit-testable | sccache client env |
| `crates/slicecache/src/setup.rs` (+ new `setup/launcher.rs`) | **Modified / New file** | Write `~/.local/share/slicecache/env.sh` (launcher variables, and for path B the ccache variables); `--off` removes it; warn when `CMAKE_*_COMPILER_LAUNCHER`, `CC`, `CXX` or `CCACHE_*` already name something else (same idea as `cargo_overrides`); install the helper next to `sccache` | files, `config.rs` |
| `crates/slicecache/src/config.rs` | **Modified (small)** | `programs_folder()` already exists; add `env_file()`. No new settings needed if the helper uses `from_environment()` | - |
| `crates/slicecache-ccache` | **New crate** (lib) | The ccache storage-helper wire protocol and `CcacheFrontend: Frontend`: greeting, `get/put/remove/stop/info/exists`, idle timeout through the `Clock` trait. Depends only on `slicecache-api` (+ tokio, bytes). No hyper, no sccache. Reusable by others (project rule: reusable parts become small crates with stable traits) | `Cache`, `Clock`, `Frontend` traits |
| `crates/slicecache/src/uds_cache.rs` | **New file** (client.rs is **Modified** to use it) | `UdsCache: Cache` over HTTP/1 on `config.socket`. Today `client.rs` has free functions `put/get/stats` for the CLI; lift them to a trait impl so the helper and the CLI share them. Policy lives here: connect/request deadline, **every fault on `get` is a miss**, on `put` a refusal that the frontend maps to "not stored" | `config.socket` |
| `crates/slicecache/src/serverstart.rs` | **New file** | If `daemon.sock` refuses or is absent: spawn `<programs>/sccache --start-server` once (detached, `SCCACHE_IDLE_TIMEOUT=0`, `SCCACHE_SERVER_UDS` as in `server_socket`), wait at most ~1-2 s; until then answer misses | process spawn |
| `crates/slicecache/src/bin/ccache-storage-slicecache.rs` | **New bin** | Second composition root of one screen: `config::from_environment()`, build `UdsCache`, `SystemClock`, `CcacheFrontend`, read `CRSH_*` env, bind the socket with umask 077, serve until Stop or idle | the three above |
| `crates/slicecache-sccache/src/lib.rs` | **Unchanged** (optionally add `preprocessor_cache_mode_config` returning off, to say it out loud) | - | - |
| `crates/slicecache/src/http.rs`, `daemon.rs`, `late_cache.rs`, `slicecache-core`, `-store-slicefs`, `-index-redb`, `-net-libp2p` | **Unchanged** | The `/entry/{ns}/{key}` route is namespace-agnostic. `Namespace::parse("ccache")` is valid | - |
| `third_party/sccache` (fork) | **Unchanged** for the baseline | C/C++ basedir stripping and `-ffile-prefix-map` argument stripping are in the fork (`util.rs`, `c.rs`). nvcc code exists (`compiler/{nvcc,cicc,cudafe,ptxas}.rs`), but nothing here shows that it works with our storage: unverified. `SCCACHE_CACHE_LINKED` and `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS` are read only by `linked.rs` (rustc) and `rust.rs`, so setting them for every invocation is harmless for C/C++. See "fork risks" | - |
| `scripts/check-architecture.sh` | **Modified** | Add `slicecache-ccache` to the `dirs` list of the no-global-state rule | - |
| `.github/workflows/release.yml`, `install.sh`, `crates/slicecache/tests/setup.rs` | **Modified** | Pack and install the helper binary; the "Try the installation" step must check it | - |
| `scripts/measure/` + `docs/measurements/` | **New script** | `cmake-front.sh` modeled on `sccache-front.sh`: cold, warm, second folder, peer | - |

## Data Flow

### Request Flow

**Path A, one compile (new for C/C++, rest is v1.0):**
1. CMake runs `sccache cc -c x.c -o x.o` in the build dir. The launcher is the installed `sccache`, so `sccache_main()` runs.
2. `share_between_folders()` sees `argv[1]` is not a rustc and sets `SCCACHE_BASEDIRS=<project root>:<cwd>`. (new rule)
3. sccache client sends `Compile{exe, cmdline, cwd, env_vars}` to the server. Server preprocesses, hashes with basedirs stripped from the preprocessed text and from path arguments, and asks `SccacheStorage.get`.
4. Hit: `Engine.get` reads the entry from the local store, or from a peer when the local index misses (copies only missing chunks, each verified by BLAKE3). Miss: compile, `put` with chunking and zstd per chunk.

**Path B, one ccache lookup:**
1. ccache starts the helper on first use (or connects to a running one) with `CRSH_IPC_ENDPOINT`, `CRSH_URL`, `CRSH_IDLE_TIMEOUT`, `CRSH_ATTR_*`.
2. Helper binds the socket, sends the greeting (version 1; capabilities 0x00 get/put/remove, 0x02 exists). (DOC)
3. `get(key)`: helper maps the key to `EntryKey{ns:"ccache", key: bytes (<=255)}` and calls `UdsCache.get`. `Some` -> reply ok + value; `None` or any fault -> reply noop. `put(key, flags, value)`: stream the value as the body of `PUT`; success -> ok; `Full` -> noop; other fault -> noop or err (decide by test, see pitfalls). `remove` -> noop (the `Cache` trait has no remove; eviction is the LRU's job). `exists` -> a `get` that drops the body. `stop` -> ok, then the `shutdown` future of `serve` fires.
4. The server's `Engine` does everything else, including peers.

## Architectural Patterns

### Pattern 1: A front end is a `Frontend` over `Arc<dyn Cache>`; the cache can be remote
**What:** `CcacheFrontend` knows only `Cache`. In the daemon the `Cache` is the `Engine`; in the helper it is `UdsCache`. Tests inject the in-memory parts of `slicecache-core`.
**When:** every new tool hook (this is also the shape for Go GOCACHEPROG later).
**Why it fits:** `Frontend::serve(cache, shutdown)` already exists and `HttpFrontend` is the model. The helper is the first front end that runs in a different process from the engine, and the `Cache` trait is already the right seam for that.

### Pattern 2: Fault is a miss, enforced at one place
**What:** `UdsCache` owns the deadline and the downgrade of errors to `None`, as `LateCache` does for the sccache server (`PUT_LIMIT` 60 s, 5 s patience). The helper must not add its own error policy.
**When:** every client of the daemon.

### Pattern 3: One owner of the store lease, everyone else is a client of its socket
**What:** only `daemon::engine` callers open `StoreFolder`. New binaries call `config::from_environment()` and a socket client. If a new tool needs more than get/put/stats, add a route to `http.rs`; do not open the store.

### Pattern 4: Marked lines for anything setup writes
**What:** extend the `# slicecache setup` MARK convention to the shell profile line (and to `ccache.conf` if used), so `setup --off` removes exactly what was added. `with_our_lines`/`without_our_lines` are pure and tested; copy that style for the env file.

## Anti-Patterns

### Anti-Pattern 1: The helper opens `StoreFolder`
**Why bad:** one writer lease. The helper is started by ccache and lives up to `idle-timeout` (default 10 min per the ccache manual, DOC); it would race the sccache server and one of them would have no cache.
**Instead:** `UdsCache` over `config.socket`.

### Anti-Pattern 2: `SCCACHE_BASEDIRS = cwd` for every compiler
**Why bad:** CMake's cwd is the build dir. Source paths such as `/home/a/proj/src/x.c` and `-I/home/a/proj/include` stay in the key; a second checkout never hits.
**Instead:** project root plus cwd, chosen by what `argv[1]` is.

### Anti-Pattern 3: Starting `slicecache daemon` from the helper
**Why bad:** it blocks the sccache server from opening the store (and the reverse). Two flavors of owner in one user session.
**Instead:** always start the sccache-based server; keep `slicecache daemon` for tests and for people who use only the CLI.

### Anti-Pattern 4: Editing compiler arguments to remove paths
**Why bad:** injecting `-ffile-prefix-map` changes semantics (`__FILE__`, debug info) and every user's flags. sccache already strips basedirs from arguments before hashing (`strip_basedirs_from_arg`).
**Instead:** document `-ffile-prefix-map=<root>=.` for debug builds, do not inject it.

### Anti-Pattern 5: Writing into shell rc files by default
**Why bad:** setup today only edits a file that the tool owns by convention (cargo config). A shell profile is the user's.
**Instead:** write `env.sh`, print one line to source it, offer `--profile` to add a marked line.

## Recommended Project Structure

```
crates/
  slicecache/src/
    sccache_main.rs        # MODIFIED: basedirs_for(argv, cwd) pure function
    setup.rs               # MODIFIED: installs 3 programs, calls launcher.rs
    setup/launcher.rs      # NEW: env.sh text, marked profile line, conflict warnings (pure, unit-tested)
    client.rs              # MODIFIED: CLI put/get/stats use UdsCache
    uds_cache.rs           # NEW: Cache over HTTP/1 on config.socket, deadlines, fault = miss
    serverstart.rs         # NEW: start `sccache --start-server` when nobody listens
    bin/ccache-storage-slicecache.rs   # NEW: 1-screen composition root of the helper
  slicecache-ccache/       # NEW lib: wire codec + CcacheFrontend (deps: slicecache-api, tokio, bytes)
scripts/measure/cmake-front.sh         # NEW
scripts/check-architecture.sh          # MODIFIED: add slicecache-ccache to the no-global-state list
```

### Structure Rationale

- **`slicecache-ccache` apart from `slicecache`:** the protocol is reusable and must be testable with no hyper and no sccache in the tree (the architecture script already enforces this style for the core).
- **`UdsCache` inside `slicecache`:** it needs hyper, which that crate already has, and the CLI shares it. A separate client crate is not worth it yet.
- **The helper as a bin of `slicecache`:** same pattern as `bin/sccache.rs`; the release pack and `install()` already copy bins from one folder.

## Setup design (what `slicecache setup` writes)

| Item | Where | Content | Why |
|------|-------|---------|-----|
| Programs | `~/.local/share/slicecache/bin/` | `sccache`, `slicecache`, plus `ccache-storage-slicecache` | `install()` has a two-name list; make it a const array |
| Path A switch | `~/.local/share/slicecache/env.sh` | `export CMAKE_C_COMPILER_LAUNCHER=<sccache>` and the same for `CXX`, `CUDA`, `OBJC`, `OBJCXX` (DOC: CMake initializes the cache variable from the environment when a build tree is created) | No global CMake config file exists. Existing build trees need a reconfigure, because the variable is read once |
| Make / autotools | printed hint only: `CC="sccache cc" CXX="sccache c++"` | - | Setting `CC` globally breaks too many builds |
| Path B switch (opt-in, e.g. `setup --ccache`) | same `env.sh` | `CCACHE_REMOTE_STORAGE='slicecache://local helper=<abs path>'`, `CCACHE_NOCOMPRESS=1` | Compression must be off or chunk dedup is lost (project decision). The exact URL/property syntax is MEDIUM: verify with a real ccache 4.13+ in the first plan of the phase |
| Conflicts | warnings at the end of setup | a launcher var that names another program (ccache, distcc), `CCACHE_*` already set | Two launchers cannot be chained by this mechanism |
| `--off` | removes the marked profile line and `env.sh`; stops the server; keeps programs and cache | - | Same contract as cargo today |

Windows is out of scope (setup is Unix-only: `std::os::unix` throughout).

## Build Order (suggested phases)

Dependencies: A1 before A2/A3. Path B does not depend on path A except that both edit `setup.rs`, so do A first and keep the two setup changes in separate commits. B1 and B2 are independent and can run in parallel.

| Phase | Content | Depends on | Notes |
|-------|---------|-----------|-------|
| **A1. Prove C/C++ through the linked sccache** | First reproduce the cross-folder miss with `cwd`-only basedirs (red test), then fix; also test `__FILE__` and an out-of-tree build dir. Test in `crates/slicecache/tests/` (new `cpp.rs`, modeled on `sccache.rs` and `tests/common`): `sccache cc -c` twice -> second is a hit; entries land in namespace `sccache-plain`; fault in the store = compile still succeeds. Add the project-root basedir rule and its unit tests. Two folders (same sources, different paths) hit each other, with an in-tree and an out-of-tree build dir | none | Smallest slice that shows the value. Needs only `cc` on the test machine |
| **A2. Setup: launcher env** | `env.sh`, `--off`, conflict warnings, optional `--profile`; extend `tests/setup.rs` (home folder sandbox) | A1 | Test with a real CMake if present: configure, build, wipe, rebuild, `stats` shows hits |
| **A3. Measure on a real CMake project** | `scripts/measure/cmake-front.sh`, `docs/measurements/cmake-front.md`: cold, warm, second folder, peer (two machines or the OrbStack pair of v1.0), hit rate, disk, peer bytes | A2 | Pick a project with C++ and a CUDA file if a GPU-free `nvcc` compile is possible; otherwise CUDA is a separate spike |
| **B1. `slicecache-ccache` crate** | Codec + `CcacheFrontend`; tests with an in-memory `Cache` and `VirtualClock`; property test of framing; byte order is host order, key <= 255 bytes, value length u64 | none | Pure; no real ccache needed |
| **B2. `UdsCache` + server start** | Lift `client.rs`; deadlines; start-if-absent; tests against a real `HttpFrontend` on a temp socket; kill the server mid-request -> miss | none | Also makes `slicecache get/put` share the code |
| **B3. Helper binary + install** | `bin/ccache-storage-slicecache.rs`; `install()`, `release.yml`, `install.sh` test, `check-architecture.sh` | B1, B2, A2 | Stop request, idle timeout, umask 077 on the socket |
| **B4. Real ccache test and measurement** | CI job with ccache >= 4.13 (Ubuntu apt may be older: build or use brew on the macOS job); cold/warm/second folder with `base_dir`; compare against sccache path on the same project | B3, A3 | Verify here: remote failure handling, `helper=` property syntax, `request-timeout` |
| **C. Hardening** | Fault injection on both paths (kill the server mid-build, stall a peer, full cache), idle-timeout decision (below), docs | A, B | Closes "a fault or timeout is a miss, never a build error" for C/C++ |

## Integration Points

### Internal Boundaries

| Boundary | Communication | Notes |
|----------|---------------|-------|
| sccache client -> sccache server | sccache's own UDS protocol (`SCCACHE_SERVER_UDS`) | unchanged; carries `cwd` and `env_vars` |
| sccache server -> `SccacheStorage` -> `Engine` | in-process `Cache` trait | unchanged |
| ccache -> helper | ccache storage-helper IPC on `CRSH_IPC_ENDPOINT` | new; host byte order, one request at a time per connection |
| helper -> server | HTTP/1 on `config.socket`, `/entry/ccache/{hex}` | new client of an existing route |
| `setup` -> user environment | files only (`env.sh`, marked profile line, cargo config) | the only place that writes outside the store |

### External Services

| Service | Integration | Notes |
|---------|-------------|-------|
| ccache 4.13+ | spawns the helper by `helper=` property or PATH | version floor from the storage-helper feature (DOC) |
| CMake | launcher variables from env at configure time | build trees made before setup need a reconfigure |

## Fork risks (third_party/sccache, branch `slicecache-linked`)

- No fork change is needed to start. If A1 shows a C/C++ gap, send it upstream first (project rule). Candidates, all unverified: nvcc multi-arch (`-gencode`) handling, depfile (`-MD -MF`) content after a hit from another folder (it holds the paths of the folder that built, so a second folder's ninja may rebuild), and `-ffile-prefix-map` interplay.
- The fork is edition-sensitive and has its own lock file and lints (`exclude = ["third_party"]`): any fork commit needs a submodule bump PR in this repo.

## Scaling Considerations

| Concern | One developer | Team (10-100) | Large org / OSS |
|---------|---------------|---------------|-----------------|
| Entries per build | hundreds to tens of thousands of small objects; each is one HTTP request on a local socket (path B) or one in-process call (path A) | Same; peers answer a miss with `FIND_WAIT` 1 s per peer | Ask-all-peers (max 256 announced) is the limit; DHT is v2 |
| Server count | one per store | one per machine | one per machine |
| ccache manifests (direct mode) | read-modify-write on one key; a lost update is only a lost hit | more writers, more lost updates | same; do not add locking |
| Helper count | one per ccache setting set, shared by all ccache processes | same | same |

## Pitfalls Specific to Integration (full list belongs in PITFALLS.md)

1. **Idle server dies under ccache load.** Only sccache requests reset the idle timer. `slicecache stats` and ccache traffic on `daemon.sock` do not. Mitigation (one choice, no new setting): the helper starts the server with `SCCACHE_IDLE_TIMEOUT=0` in the spawn env (the child inherits it, SRC `run_server_process`). A server that a cargo build started with 600 s can still go away; the helper restarts it, and the window is only misses.
2. **ccache compression is global, and ccache keeps a second local copy.** `compression=false` also turns off compression of the local ccache directory, so the local cache grows, and every entry is stored twice (ccache dir plus slicecache). The manual has `remote_only` (`CCACHE_REMOTE_ONLY`: "only use remote storage", DOC), which removes the local copy and fits "store one time"; but every lookup then costs a socket round trip. Decide in B4 by measuring; default recommendation: `remote_only=true` together with `compression=false`. A transcoding helper (decode the zstd payload, store plain, re-encode on `get`) would avoid it, but the ccache entry format and its checksums were not studied here (MEM, LOW). Treat as a later option, not v1.1.
3. **`remote_storage` and `file_clone`/`hard_link` exclude each other** (DOC). Setup must not suggest `file_clone`.
4. **Env-based switches miss GUI apps.** CLion and VS Code on macOS do not read shell profiles. The doc must show `-DCMAKE_C_COMPILER_LAUNCHER=...` and CMake presets.
5. **Peer trust is unchanged.** ccache entries go through the same group-key rule. Nothing here makes the "each machine with the key is trusted" gap (TRUST-01) worse, but object code is executable input to a linker, so say it in the docs.
6. **Socket path length.** `daemon.sock` has a 103-byte check (`MAX_SOCKET_PATH`); `CRSH_IPC_ENDPOINT` is chosen by ccache and is not ours to check.
7. **Debug info and `__FILE__` carry the folder of the build.** A hit from another folder gives an object with the other folder's paths in DWARF. Worse for `__FILE__` (every `assert`): `strip_basedirs` matches a basedir after a quote, so an absolute `__FILE__` literal probably leaves the key while the object keeps folder A's path (inferred from the fork comment in `util.rs`, **not tested**). This is the C analog of the Rust `env!` case that v1.0 keeps per folder. A1 must test it and make a policy decision: accept (and document `-ffile-prefix-map=<root>=.`) or keep such compiles per folder. ccache has the same problem (its manual lists "input file path changes (affects `__FILE__`)").
8. **Deadlines must nest.** ccache's `data-timeout` defaults to 10 s and `request-timeout` to 1 min (DOC). A peer get can run up to `COPY_WAIT` (30 s) and a put up to `PUT_LIMIT` (60 s). `UdsCache` must answer a `get` miss within about 5 s (below `data-timeout`) and a `put` within about 30 s, whatever the engine does. Set these as constants in `uds_cache.rs`, tested with the virtual clock.
9. **CMake version.** The docs state the env initialization but not the version; the variable is from 3.4. An older CMake ignores `env.sh` silently, so name a minimum (verify in A2; assume 3.17+ until then) and print the detected CMake version in the setup hints.
10. **Make-style builds link through the launcher too** with `CC="sccache cc"`: link steps go to sccache, which treats them as non-cacheable. Harmless, but they show in `--show-stats` as non-cacheable calls.

## Open points to settle in phase research

| Question | Where to settle | Confidence now |
|----------|-----------------|----------------|
| Exact `remote_storage` syntax for the `helper` property and attributes | B4, with a real ccache 4.13+ | MEDIUM (manual says whitespace-separated properties; the example form was not seen) |
| What ccache does after a helper error or timeout (skips remote for that run?) | B4 fault test | LOW (manual does not say) |
| Whether to reply `noop` or `err` to a failed `put` | B4 | LOW |
| Project-root rule: `.git` only, or also `CMakeLists.txt` top, `compile_commands.json`, `SLICECACHE_ROOT` override | A1 | MEDIUM; start with `.git` plus an env override |
| nvcc through the sccache launcher on this fork | A3 spike | LOW |
| Whether a "preprocessor-cache-off" override in `SccacheStorage` is worth a line | A1 | HIGH that default is already off |

## Sources

- Repo (SRC, HIGH): `crates/slicecache/src/{setup,sccache_main,daemon,client,http,late_cache,config,lib}.rs`, `crates/slicecache/src/bin/sccache.rs`, `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache-api/src/lib.rs`, `scripts/check-architecture.sh`, `.github/workflows/{release,rust}.yml`, `install.sh`, `.planning/PROJECT.md`.
- Fork (SRC, HIGH): `third_party/sccache/src/{config.rs (compile_basedirs, PreprocessorCacheModeConfig), compiler/c.rs (hashing, basedirs), util.rs (strip_basedirs_from_arg), commands.rs (run_server_process, request_compile), server.rs (idle timeout)}`.
- ccache storage helper spec: https://github.com/ccache/ccache/blob/master/doc/remote_storage_helper_spec.md (DOC, MEDIUM; wire format, env vars, greeting, request codes).
- ccache manual: https://ccache.dev/manual/latest.html (DOC, MEDIUM; helper lookup order, properties, compression and `file_clone` rules, `base_dir`, `hash_dir`).
- CMake `CMAKE_<LANG>_COMPILER_LAUNCHER`: https://cmake.org/cmake/help/latest/variable/CMAKE_LANG_COMPILER_LAUNCHER.html (DOC, MEDIUM; env initialization, CUDA listed; generator support not stated on the page).
