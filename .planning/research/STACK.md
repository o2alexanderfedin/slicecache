# Stack Research: v1.1 C/C++ and CUDA support

**Domain:** build cache front end for C, C++ and CUDA compiles (CMake, Make, Ninja), through the linked sccache fork and through the ccache storage-helper protocol
**Researched:** 2026-12-21
**Overall confidence:** MEDIUM-HIGH (sccache behavior read from the fork source and run on a toy project; ccache protocol read from the spec and run against ccache 4.14.3; nvcc, MSVC and Meson are not run)

Scope: only what is new for v1.1. The v1.0 stack (SliceFS crates, redb, rust-libp2p 0.57, tokio, the sccache `Storage` impl) is not re-researched. `.claude/CLAUDE.md` still says iroh in its tables; ignore that (Phase 4 chose libp2p).

Source tags: **SRC** read from source (fork at `third_party/sccache`, ccache repo, spec file downloaded raw); **DOC** official docs page; **SEARCH** web search only; **MEM** training knowledge, not re-checked; **MEAS** run by me on 2026-12-21 on a 3-file toy CMake+Ninja project with the macOS Command Line Tools clang, the fork's `target/debug/sccache`, ccache 4.14.3, CMake 4.4.4. MEAS shows that a behavior exists. It is not a benchmark. The `classify-confidence` seam gives LOW for every `webfetch` or `websearch` provider, so a DOC claim below is capped at MEDIUM unless I also read the source.

## Decisions in one table

| Question | Decision | Why in one line |
|----------|----------|-----------------|
| C/C++/CUDA compile cache | **Reuse the linked sccache fork. No new compiler front end.** C/C++ code in the fork is byte-for-byte upstream 0.21.0 (`git diff v0.21.0 HEAD` on `c.rs`, `gcc.rs`, `clang.rs`, `nvcc.rs`, `msvc.rs`, `util.rs`, `config.rs` is empty) | SRC, MEAS. The storage layer and `SCCACHE_BASEDIRS` already work for C |
| sccache version | **Merge upstream v0.22.0 (2026-12-19) into the fork before the C/C++ work.** Dry-run merge conflicts only in `src/compiler/compiler.rs` and `src/compiler/rust.rs` | v0.22.0 adds `SCCACHE_BASEDIRS_GIT_ROOT` (commit `c4d9248c`), which is the root detection that C/C++ needs and the fork lacks. SRC, MEAS (`git merge-tree`) |
| Base directory for C/C++ | **Set `SCCACHE_BASEDIRS_GIT_ROOT=1` in the client for non-`rustc` compiles. Stop using `cwd` as the only basedir for them.** | Under CMake the cwd is the build directory, which does not contain the source. MEAS below |
| Direct (preprocessor-cache) mode | **Stay off in v1.1; measure; decide later.** `SccacheStorage` takes the trait default, which is off | Every hit still runs the preprocessor. SRC. Enabling needs a new entry type in the store |
| Launcher for CMake | **`CMAKE_{C,CXX,CUDA}_COMPILER_LAUNCHER` env vars pointing to the absolute path of the installed `sccache`** | CMake 3.17+ seeds the variable from the env on the first configure. DOC |
| ccache integration | **One CRSH (ccache storage helper protocol) server library, two ways to reach it: the `crsh:<socket>` URL (daemon serves it itself, no helper process) and a thin `ccache-storage-slicecache` pass-through helper** | MEAS: with `crsh:` and no listener ccache compiles and misses in 0.16 s. With a missing helper ccache 4.14.3 exits 1 |
| New crates from crates.io | **None.** Hand-written codec on tokio 1.54.2 and bytes 1.12.2, both already in `Cargo.lock` | No Rust crate for the protocol exists (crates.io searches `crsh`, `ccache storage helper`, `ccache-storage` returned nothing relevant). The format is about 10 message shapes |
| Minimum ccache | **4.13** (helper protocol, 2026-03-05). **Test against 4.14.x** (latest 4.14.4, 2026-11-30; adds `exists` and `info`) | SRC `doc/news.adoc` |
| MSVC, Windows, Meson | **Out of v1.1.** Windows needs a named-pipe CRSH and is OPS-04. Meson is unverified | See gaps |

## What sccache 0.21 already does for C/C++/CUDA (SRC unless marked)

| Topic | Fact | Evidence |
|-------|------|----------|
| Compilers | gcc, clang, MSVC `cl`, clang-cl, nvcc, NVC++, hipcc, Wind River diab, and others. Detection is by running the compiler, not by name | README line 167; `src/compiler/{gcc,clang,msvc,nvcc,nvhpc,diab,tasking_vx}.rs` |
| What is cached | One translation unit to one object (`-c`). A call without `-c` (a link) is `NotCompilation` and runs uncached, with no error | `gcc.rs` `parse_arguments`: `if !compilation { return NotCompilation }` |
| Key inputs | Compiler binary digest, `++` flag, language, **common args only** (not `-I`, `-D`, `-U`, `-include`, `-isystem`; those are "preprocessor args"), env vars in `CACHED_ENV_VARS`, input file name (not directory), and the **preprocessed text** | `c.rs` `HashKeyParams::compute`, lines ~1700-1745. MEAS: two checkouts with different `-I` paths hit |
| Preprocessing | Without direct mode: `-E -P` (gcc/clang), so the output has no line markers. With direct mode on: `-E` with markers. MSVC `-EP`, or `-E` in direct mode | `gcc.rs` `ignorable_whitespace_flags`; `docs/Local.md` |
| Direct mode ("preprocessor cache mode") | Default value of `use_preprocessor_cache_mode` is **false** in code; the trait default `preprocessor_cache_mode_config()` returns it; `get_preprocessor_cache_entry` returns `None` and `put_...` is a no-op. `crates/slicecache-sccache/src/lib.rs` ends with `impl PreprocessorCacheStorage for SccacheStorage {}`, so **direct mode is off with the linked storage and every hit runs the preprocessor** (the same as ccache's "preprocessor mode"). Env `SCCACHE_DIRECT=true` cannot turn it on because the config gate is checked first | `storage.rs:154-180`, `config.rs:286-296`, `c.rs:445-500` |
| `SCCACHE_BASEDIRS` for C/C++ | Applies to (1) the preprocessed text (longest matching basedir stripped, so `__FILE__` and `#line` paths match across checkouts), (2) the common args (`-ffile-prefix-map=/root=.` keeps one key per checkout), (3) dependency-file handling in direct mode. Read from the **environment of each compile**, so a client can set it per call. Uses prefix match at a path-component boundary. Case-sensitive except on Windows | `util.rs:1311-1500`, `c.rs:1594`, `config.rs` `compile_basedirs`, README "Normalizing Paths" |
| What basedirs do NOT do | The object that a hit returns **keeps the paths of the checkout that built it** (debug info, `__FILE__` strings). The key does not contain the cwd. See MEAS | `c.rs` key; MEAS |
| nvcc / CUDA | nvcc is run with `--dryrun --keep` and decomposed; the host compile and device steps (cicc, ptxas, cudafe) are cached as the final product of the whole nvcc call. Host compiler gcc, MSVC or NVHPC. `NVCC_PREPEND_FLAGS` and `NVCC_APPEND_FLAGS` are honored. clang-as-CUDA (`-x cuda`) and HIP go through the clang path | `nvcc.rs:100-330, 480-990` |
| Plain entries | `SccacheStorage::plain_entries() == true`, so the C object bytes reach SliceFS uncompressed and chunk dedup sees them | `crates/slicecache-sccache/src/lib.rs` |

### Flags that make sccache refuse to cache (the call runs uncached; stats count "Non-cacheable")

- **gcc and clang (shared table `gcc.rs` ARGS):** `-E`, `-M`, `-MM`, `-P`, `-` (stdin), `-save-temps`, `--save-temps*`, `-fsyntax-only`, `-fstack-usage`, `-frepo`, `-fplugin=`, `-fprofile-use`/`-fno-profile-use`/`-fno-profile-generate`, `-fcallgraph-info`, `-fmodules` and `-fmodules-ts` (C++20 modules, sccache issue 2630), `-index-store-path`, an `@file` that cannot be expanded, more than one input file, no input, unknown `-x` language, and multiple different `-arch` values (macOS universal builds) **unless `SCCACHE_CACHE_MULTIARCH` is set**.
- **clang only (`clang.rs`):** `--analyze`, `--config`, `-fcxx-modules`, `-fimplicit-modules`, `-fmodules-cache-path`, `-fprebuilt-module-path`, `-fmodule-header`, `-fsave-optimization-record`, `-working-directory`, `-MJ`, `-save-stats`, `-dumpdir`, `-fmemory-profile`. Upstream 0.22.0 also refuses `--config-user-dir` and `--config-system-dir` (commit `e589c539`).
- **nvcc (`nvcc.rs`):** the gcc list plus `--time`, `-fdevice-time-trace`. `-t`/`--threads` is removed from the dry run.
- **MSVC (`msvc.rs`):** `/FA*`, `/Fa`, `/Fe`, `/Fi`, `/Fp`, `/Fr`, `/FR`, `/Yc` (PCH is not supported), `/Gm`, `/ifcOnly` and module flags, and a **shared PDB** (`/Zi` without a unique `/Fd`). Use `/Z7`; for CMake 3.25+ set `CMAKE_MSVC_DEBUG_INFORMATION_FORMAT=Embedded` with policy CMP0141 NEW (README lines 195-231, DOC/SRC).
- **PCH under CMake:** `target_precompile_headers` makes CMake emit `-include cmake_pch.hxx`, `-Winvalid-pch` (gcc) or `-Xclang -include-pch` (clang). sccache hashes the preprocessed text, so a text PCH is probably fine, but this was not run. Treat as a spike item, LOW.

### MEAS: what happens across two checkouts (toy project, 3 files, Apple clang, CMake+Ninja, fork debug binary)

| Run | Result | Reading |
|-----|--------|---------|
| E1. Today's client: `SCCACHE_BASEDIRS=cwd` (= build dir). Build A, then build B (a copy in another folder) | B: `main.c` hit, `extra.cpp` hit, **`util.c` miss** (it prints `__FILE__`) | Files whose preprocessed text holds no path hit without any basedir. Files that expand `__FILE__` miss, because the source is not under the build dir |
| E1b. Same, objects of the hits | B's `main.c.o` contains `/tmp/sc-c-exp/a/main.c` and `/private/tmp/sc-c-exp/a/build` | Even the default returns an object with the other checkout's paths in the debug info |
| E2. `SCCACHE_BASEDIRS=<source root>` on both | `util.c` is shared too; all hits | Root basedir fixes the `__FILE__` miss |
| E2b. After E2, A's `util.c.o` | Holds **B's** path as its `__FILE__` string | A basedir hit changes program behavior (the string), not only debug info. This is the same caveat as ccache `base_dir` |
| E3. `-DCMAKE_{C,CXX}_FLAGS=-ffile-prefix-map=<root>=.` plus root basedirs | A cold 0/3, B **3/3 hits**; objects hold `./util.c`; this is the only combination that is both shared and path-clean | Basedirs strip the root in the flag, so the flag does not split the key |
| E4. Same flags, default basedirs (cwd) | **0/3** hits in B | The flag differs per folder and is not stripped. Prefix-map needs a basedir that covers the root |
| E5. Dependency files after a cross-folder hit | `ninja -t deps` in B names only B's headers | Safe: with direct mode off sccache re-runs the preprocessor for `-MD`, so the `.d` file is fresh |
| E6. macOS symlink | `getcwd()` returns `/private/tmp/...`; CMake's compile line uses `/tmp/...`. A prefix-map or basedir written from `current_dir()` does not match the compile line, and `comp_dir` stayed `/private/tmp/.../a/build` | `sccache_main::share_between_folders()` uses `std::env::current_dir()`. For C/C++ prefer the git-root route, which is found from the (logical) input path |

Not measured: speed, a real project, Linux, gcc, nvcc. The milestone's own measurement (cold/warm/second folder/peer on a real CMake project) must produce those.

## Stack changes

### 1. sccache fork: merge upstream v0.22.0

| Item | Value | Why |
|------|-------|-----|
| Base | fork `slicecache-linked` = v0.21.0 + 32 commits. Upstream v0.22.0 = v0.21.0 + 41 commits, tagged 2026-12-19 | `git log` in `third_party/sccache` |
| Merge cost | `git merge-tree --write-tree HEAD v0.22.0`: auto-merges 9 files, **conflicts in `src/compiler/compiler.rs` and `src/compiler/rust.rs`** (both ours, from the Rust OUT_DIR/linked work) | MEAS |
| What we need from it | `c4d9248c` "Git worktree basic": new `src/compiler/basedirs.rs` (moves `compile_basedirs` out of `config.rs`), `src/git.rs`, and **`SCCACHE_BASEDIRS_GIT_ROOT`**: for each C/C++ compile, the nearest ancestor of the **source file's** directory that holds `.git` (found with stats, no `git` process) is added as a basedir, "even when `SCCACHE_BASEDIRS` is empty". A CMake build directory outside the working tree is fine, because the root comes from the source file | SRC (commit diff) |
| Also in 0.22 | `1287db4b` basedirs for dependency files (matters only when direct mode is on, so low value now); `a3556bce` `SCCACHE_CACHE_PROC_MACROS=1`; `b7f0db94` clang assembler detection only for `-fno-integrated-as`; `e589c539` clang `--config-user-dir` refusal; `04854306` `-iwithsysroot` | SRC (`git log v0.21.0..v0.22.0`) |
| Our client change | In `share_between_folders()` (`crates/slicecache/src/sccache_main.rs`): if the compiler is not `rustc`, set `SCCACHE_BASEDIRS_GIT_ROOT=1` (unless the user set it) and **do not** set `SCCACHE_BASEDIRS=cwd`. A tree with no `.git` (tarball, some CI) gets no sharing unless the user sets `SCCACHE_BASEDIRS`; optional fallback: read `CMAKE_HOME_DIRECTORY` from `CMakeCache.txt` in the cwd (LOW, not tried) | The user rule "replace one layer, reuse the rest" |
| Upstream the change? | Keep the C path unmodified in the fork so it keeps merging cleanly. The client-side env is slicecache code, not fork code | Constraint in `.claude/CLAUDE.md` |

Do not patch `c.rs` to inject `-ffile-prefix-map` yet. E3 shows it works when the user passes it, but an injected flag changes keys and needs a compiler-version gate (gcc 8+, clang 10+; MEM). Decide after the real-project measurement. Document the flag as the recommendation for users who debug or print `__FILE__`.

### 2. `slicecache setup`: C/C++ launchers (no new crate)

CMake has no user-wide config file for launchers. The only global switch is the environment (DOC, cmake.org `envvar/CMAKE_LANG_COMPILER_LAUNCHER`: added in 3.17, "used by CMake to initialize the variable on the first configuration", ignored if the CMake variable is already defined; the cache variable then keeps it).

| Variable | Value | Notes |
|----------|-------|-------|
| `CMAKE_C_COMPILER_LAUNCHER`, `CMAKE_CXX_COMPILER_LAUNCHER` | `$HOME/.local/share/slicecache/bin/sccache` (absolute) | Launcher property exists since CMake 3.4; honored by the Makefile and Ninja generators (DOC, `prop_tgt/LANG_COMPILER_LAUNCHER`). The page does not name Xcode or Visual Studio; treat them as unsupported (MEM) |
| `CMAKE_CUDA_COMPILER_LAUNCHER` | same | CUDA is in the language list of the variable page (DOC). Not run: no nvcc on the dev Mac |
| `CMAKE_OBJC_..`, `CMAKE_OBJCXX_..` | same | Optional, same page |

Mechanics and pitfalls to design for:

- **Delivery:** write `~/.local/share/slicecache/env.sh` (and a fish variant) and print one line to source. An opt-in flag may append one marked line to the shell profile, like the marked lines setup writes into `~/.cargo/config.toml`. IDEs started from the Dock do not see shell exports.
- **First configure only:** an existing build tree keeps whatever is in `CMakeCache.txt`. Setup does not change existing trees; the user reconfigures with `-DCMAKE_C_COMPILER_LAUNCHER=...` or deletes the cache.
- **`setup --off` cannot clean cached launchers.** A cache holding a path to a deleted `sccache` makes CMake builds fail. So `--off` must leave `bin/sccache` on disk (it already does for cargo) and `sccache` must keep compiling when the server is missing. The fork does: `SCCACHE_IGNORE_SERVER_IO_ERROR=1` is set by `sccache_main`, and upstream `08f94c42` falls back to a local compile on connection or startup failure (SRC).
- **Make and Autotools:** `make CC="sccache cc" CXX="sccache c++"`, or `./configure CC="sccache cc"`. The masquerade form is a directory of symlinks `gcc`, `g++`, `cc`, `c++`, `clang`, `clang++` to `sccache` placed first in `PATH`: sccache treats a name other than `sccache` as "run `sccache <name>`" and resolves the real compiler past itself (`cmdline.rs:195-235`, SRC; not run here, MEDIUM). Make this opt-in: it captures every compiler call of the user.
- **Meson:** Meson's `detect.py` looks only for `ccache` (`BinaryTable.detect_compiler_cache()`); I found nothing about sccache (DOC read of the source through a summarizer, LOW). Candidate: `CC='sccache cc' CXX='sccache c++' meson setup ...` on the first run. **Not in v1.1 unless a spike proves it.**
- **Cargo build scripts (free side effect):** cc-rs prefixes `RUSTC_WRAPPER` to C compiles when the file name is `sccache`, `cachepot`, `buildcache` or `kache` (DOC, cc-rs `src/lib.rs` env list), and Cargo exports `RUSTC_WRAPPER` to build scripts (DOC, cargo reference). `slicecache setup` already installs a file named `sccache`, so C code built by `build.rs` probably already goes through the linked server. Measure this first: it may already show in `--show-stats` "C/C++" counters. The cwd there is the crate directory, so the root rule above (git root of the source file) also decides the sharing.

### 3. New library crate: `slicecache-crsh` (ccache storage helper protocol, server side)

Put the protocol in its own small crate (project rule: reusable parts go into small crates with stable traits). It holds the codec and a `CrshBackend` trait. No dependency on SliceFS, libp2p or redb.

| Piece | Choice | Why |
|-------|--------|-----|
| Runtime | `tokio` 1.54.2 (`net`, `io-util`, `rt`, `sync`, `time`), already locked | Unix listener, one task per connection |
| Buffers | `bytes` 1.12.2 (locked) | Same as the rest of the workspace |
| Errors | `thiserror` 2 | Same as the other crates |
| Test | `tokio::io::duplex`, `proptest` 1.12.0, `tempfile` 3 | In-memory transport, no sockets, per the testing constraint |
| Not needed | `tokio-util`, `serde`, `postcard`, `hyper` | Frames are fixed-layout; `futures-util` (already a dependency) is enough to turn a socket read into a `BodyStream` |

Frontend and backend mapping:

| Part | Design |
|------|--------|
| `CrshFrontend` | Implements the existing `slicecache_api::Frontend` trait (`serve(cache, shutdown)`), like `HttpFrontend`. The daemon and the sccache server start it beside the HTTP socket, so it runs in the process that owns the store lease. No HTTP hop |
| Key | CRSH key bytes (ccache uses its `Hash::Digest`; `storage.cpp` passes it unchanged) become `EntryKey { ns: "ccache", key }`. One namespace for manifests and results: their digests differ |
| `get` | `Cache::get`. Read the whole body, then answer `<ok> <u64 len> <bytes>`; on a miss answer `<noop>`. Do not write `<ok>` before the body is read: a fault after that cannot become a miss (same rule as `SccacheStorage::load`) |
| `put` | Stream the value into `Cache::put(key, Some(len), body)`. `len` comes from the `u64` prefix; reject above `max_entry_bytes` (default 1 GiB) **before** reading. Always overwrite: ccache rewrites manifests (`Storage::put` uses `Overwrite::yes`; the "no overwrite" flag is only a hint, spec). Needs a test that a second put replaces the first |
| `remove` | `<noop>`. `Cache` has no remove. LRU and size-limit eviction already exist. ccache calls remove for a corrupt entry, then compiles and puts again |
| `exists`, `info` | Not in v1.1. The greeting lists capability `0x00` only (get/put/remove). 4.14 clients check a capability before they send an op (spec). Add `0x01` info first (cheap, shows version in ccache logs), `0x02` exists later (needs a `Cache::contains`) |
| Errors | `<err>` with a short message. Never panic on malformed input; close the connection |
| Socket | New path next to `SLICECACHE_SOCKET`, mode 0600 in a private folder (reuse `private_dir`, `check_private`, `MAX_SOCKET_PATH` 103 from `http.rs`) |

### 4. New binary: `ccache-storage-slicecache` (pass-through helper)

Put it in `crates/slicecache/src/bin/` next to `sccache.rs`. Both ends speak CRSH, so the helper does not decode requests:

1. Read `CRSH_IPC_ENDPOINT`, `CRSH_IDLE_TIMEOUT` (seconds; 0 = never exit), ignore the rest. `CRSH_URL` and `CRSH_ATTR_*` are not needed in v1.1.
2. `umask(0o077)` (use `rustix::process::umask`, rustix 1.1.6 is locked with the `process` feature on), **bind and listen first**, restore umask. Exit non-zero only if the bind fails (spec).
3. Per accepted connection: connect to the daemon's CRSH socket and `tokio::io::copy_bidirectional`. If the daemon is not reachable, serve the greeting and answer every `get` with `<noop>` and every `put`/`remove` with `<noop>` (a local degraded server). Never exit because the daemon is down.
4. Exit after `CRSH_IDLE_TIMEOUT` seconds without a connection or request, and on a `stop` request (spec: exit at once, reply may be lost).
5. Who starts the store owner when none runs: v1.1 decision for the roadmap. Safe default: the helper does **not** start it (no second owner, no lock fights); `setup` already makes the next `sccache` call start the server.

Why the "bind first and never exit early" rule matters (MEAS, ccache 4.14.3):

| Case | Result |
|------|--------|
| `CCACHE_REMOTE_STORAGE='slicecache:/x'` and no helper found | **`ccache: error: unknown remote storage scheme: slicecache`, exit 1, no object file.** A missing helper breaks the build |
| Same with `helper=/nonexistent/...` | Same error, exit 1 |
| Helper found but exits at once | ccache waits `max(data-timeout, 10 s)` for the socket, then compiles. **About 10.3 s lost per ccache process.** Thousands of compiles would make a build unusable |
| `CCACHE_REMOTE_STORAGE='crsh:/tmp/nope.sock'`, nothing listens | `Marking remote storage backend as failed`, compile succeeds, 0.16 s total |

So the `crsh:` URL is the safest default for `slicecache setup --ccache` ("a fault is a miss, never a build error" holds). The helper binary is for users and tools that want ccache to spawn it (scheme form, idle exit, shared by ccache's own tooling). If the setup uses the helper form, it must use `helper=<absolute path>` and must remove the ccache setting on `--off`, because a dangling helper path is a hard error.

## ccache protocol reference (SRC, `doc/remote_storage_helper_spec.md`, identical at tag v4.14.4 and master, diffed)

- **Versions:** helpers added in 4.13 (2026-03-05). `exists` and `info` and the capability list in 4.14 (2026-08-23). The 4.13 spec text allowed only capability `0x00`. HTTP and Redis built-in storage are deprecated in 4.14 and removed in the next non-bug-fix version.
- **Launch:** ccache runs `ccache-storage-<scheme>` for a URL `scheme:...`. Search order: `helper=` property, libexec dirs, next to the ccache executable, `$PATH` (DOC, manual). The helper gets stdin, stdout and stderr on `/dev/null`, a new session, and ccache's environment minus old `CRSH_*`, plus `CRSH_IPC_ENDPOINT` (a path like `/tmp/ccache-tmp-<uid>/storage-<scheme>-<sha1>`, chosen by ccache from the settings), `CRSH_URL`, `CRSH_IDLE_TIMEOUT` (default 10 min), `CRSH_NUM_ATTR`, `CRSH_ATTR_KEY_<i>`, `CRSH_ATTR_VALUE_<i>` (`helper.cpp`). A lock file stops two ccache processes from spawning two helpers; one helper serves all ccache processes with the same settings.
- **Framing:** integers in host byte order. `<u8>` 1 byte; `<u64>` 8 bytes; `<bool>` 0x00/0x01. `<key>` = u8 length + up to 255 bytes. `<value>` = u64 length + bytes. `<msg>` = u8 length + UTF-8. Status: `<ok>` 0x00, `<noop>` 0x01, `<err>` 0x02 + msg.
- **Greeting (server sends on connect):** `0x01` (version), `u8` count, one capability byte each (`0x00` get/put/remove, `0x01` info, `0x02` exists). Client checks it before any request.
- **Requests:** get `0x00 key` -> `ok value | noop | err`. put `0x01 key flags value` (flags bit 0 = overwrite) -> `ok | noop | err`. remove `0x02 key` -> `ok | noop | err`. stop `0x03` -> `ok` (connection may close first). info `0x04` -> `msg(identity) u8(n) msg*n`. exists `0x05 key` -> `ok bool | err`.
- **Timeouts (ccache side):** `data-timeout` 10 s, `request-timeout` 1 min, `idle-timeout` 10 min (DOC). A timeout or error marks the backend failed **for that ccache process**; later calls are skipped (`Not getting from ... since it failed earlier`, MEAS).
- **No authentication.** Anyone who can open the socket has the cache. 0600 in a private folder is the whole model.
- **Only self-contained entries** are sent to remote storage (`Header.self_contained` check in `storage.cpp`). Entries made with `file_clone`/`hard_link` are not.
- **Concurrency:** many ccache processes at once; one task per connection. A client sends one request and waits for its reply, so no pipelining logic is needed (inferred from `helper.cpp`, MEDIUM).

### Recommended ccache settings (written by `slicecache setup --ccache`, through `ccache -o KEY=VALUE`, the public interface in the manual, not by editing files)

| Key | Value | Why |
|-----|-------|-----|
| `remote_storage` | `crsh:<slicecache CRSH socket>` (or `slicecache:... helper=<abs path>`) | Safe failure, see MEAS |
| `compression` | `false` | Project rule "no compression": ccache's default is zstd level 1 (DOC); compressed entries defeat chunk dedup, SliceFS compresses each new chunk once. `CCACHE_NOCOMPRESS` / `compression = false`. Cannot be combined with `file_clone`/`hard_link` benefits, which also do not apply to remote entries |
| `remote_only` | `true` | Otherwise ccache writes each entry to its own local dir and to slicecache (two copies). Cost: every hit is a socket round trip (two in direct mode: manifest, then result); stats stay local (DOC) |
| `base_dir` | a folder that holds the user's projects (for example `$HOME`) | ccache's cross-folder mechanism, like `SCCACHE_BASEDIRS` (DOC). It rewrites paths below it to relative ones |
| `hash_dir` | leave default (true) | With `-g` ccache hashes the cwd; turning it off trades correct debug info for hits (DOC). Revisit after the measurement |

Not verified: how much the ccache entry header (creation time, ccache version, checksum) costs dedup. Measure with `slicecache stats` on a real run.

## Alternatives considered

| Recommended | Alternative | When the alternative is better |
|-------------|-------------|--------------------------------|
| sccache fork for C/C++/CUDA | ccache as the only C/C++ front end | Never as the only one: ccache cannot do CUDA the same way and needs the helper hop. It stays an add-on for users who already run ccache |
| `crsh:` default, helper optional | Helper only (`slicecache:` scheme) | A user or CI image that wants ccache to spawn and reap the process, or tools that expect `ccache-storage-*` on `PATH` |
| Pass-through helper | Helper that links the engine and opens the store | Never: the store has one writer lease and the sccache server already holds it |
| Pass-through helper | Helper that speaks HTTP to the existing `slicecache` socket (`client.rs` style) | Only if the CRSH server cannot live in the daemon. It adds an encode/decode hop and one request per connection |
| Merge v0.22.0 | Cherry-pick `c4d9248c` only | If the two conflicts in `compiler.rs` and `rust.rs` turn out large. Then take `basedirs.rs`, `git.rs`, the `c.rs` hunk and the config constant |
| `SCCACHE_BASEDIRS_GIT_ROOT` | Probe `CMakeCache.txt` for `CMAKE_HOME_DIRECTORY` in the client | Trees without `.git`. LOW, extra code, one more thing to keep right |
| Direct mode off | Implement `get/put_preprocessor_cache_entry` in `SccacheStorage` | After measurement shows the preprocessor dominates warm builds. Needs a `sccache-pp` namespace and per-worktree entry keys (upstream keeps entries per git root for safety, `c4d9248c`) |

## What NOT to use

| Avoid | Why | Use instead |
|-------|-----|-------------|
| `CC="sccache cc"` set globally in the user env | Breaks configure scripts and build tools that run `$CC` as one word; wraps link steps | CMake launcher env vars; Make/Autotools per command; masquerade dir opt-in |
| `SCCACHE_BASEDIRS=<cwd>` for C/C++ | Cwd is the build dir under CMake/Ninja; E1 shows `__FILE__` files miss; on macOS it is the physical path while compile lines are logical (E6) | `SCCACHE_BASEDIRS_GIT_ROOT=1` (needs v0.22.0) |
| `remote_storage=slicecache:...` with no helper installed or a dangling `helper=` | Hard error, exit 1 (MEAS) | `crsh:<socket>`; remove the setting on `setup --off` |
| A helper that exits when the daemon is down | 10 s stall per ccache process (MEAS) | Bind first, answer `noop` when degraded |
| ccache with default compression feeding slicecache | zstd frames hide duplicates | `compression = false` |
| Dependency on a crates.io CRSH crate | None exists | Own crate `slicecache-crsh` |
| `-ffile-prefix-map` injected by us now | Changes keys; compiler-version gate not designed; no measurement | Document it; revisit with data |
| ccache built-in `http:`/`redis:` storage pointing at slicecache | Deprecated in 4.14, removed next | `crsh:` or the helper |

## Stack patterns by variant

**If the project is a git checkout built out of tree (the common CMake case):** `SCCACHE_BASEDIRS_GIT_ROOT=1`, nothing else. Add `-ffile-prefix-map=<root>=.` in the project's own flags if `__FILE__` or debug paths matter.

**If it is a tarball or a CI archive with no `.git`:** set `SCCACHE_BASEDIRS=<root>` (colon list) in the job environment. Roadmap decision: optional `CMakeCache.txt` probe.

**If the user already runs ccache:** `crsh:` with `compression=false` and `remote_only=true`; no change to the build files.

**If a CUDA project builds with nvcc:** same launcher env var; validate on a Linux CUDA machine before claiming support (see gaps).

**If macOS universal binaries (`CMAKE_OSX_ARCHITECTURES="arm64;x86_64"`):** compiles carry two `-arch` flags and are not cached unless `SCCACHE_CACHE_MULTIARCH=1`; set it in `env.sh` on macOS only after checking that the object is correct.

## Version compatibility

| Item | Compatible with | Notes |
|------|-----------------|-------|
| sccache fork (v0.21.0 base) | upstream v0.22.0 | 2 conflicting files (MEAS). `Storage` trait change: none seen in the merge; recheck `CacheStorage`/`PreprocessorCacheStorage` after the merge |
| ccache 4.13 | helper protocol v1, capability `0x00` only | Minimum. No `exists`, no `info` |
| ccache 4.14.x | same protocol plus `info`, `exists` | Dev machine has 4.14.3. Add 4.14.4 to CI |
| CMake 3.17+ | env seeding of `CMAKE_<LANG>_COMPILER_LAUNCHER` | Variable itself from 3.4. Dev machine 4.4.4 |
| `slicecache-crsh` | tokio 1.54.2, bytes 1.12.2, rustix 1.1.6, edition 2024, toolchain 1.100.1 | All already in `Cargo.lock` |
| macOS socket paths | 103 bytes max | ccache picks `/tmp/ccache-tmp-<uid>/storage-<scheme>-<40 hex>` (about 70 bytes); our own CRSH socket must also stay under 103 (reuse `MAX_SOCKET_PATH`) |

## Validation gaps (carry into phase research)

| Gap | Why it matters | Needed |
|-----|----------------|--------|
| **nvcc not run.** No `nvcc` on the dev Mac (`which nvcc` empty). Everything about CUDA is source reading | CUDA is a milestone goal | A Linux machine with the CUDA toolkit; a CMake project with `enable_language(CUDA)`; check hits, `--dryrun` decomposition and `-arch` lists |
| gcc, Linux, a real project not run; no timing | Hit rate and disk numbers are the milestone's success measure | The real CMake project measurement of the milestone |
| Direct mode cost/benefit | Preprocessor runs on every hit | Cold/warm comparison with and without a store-backed direct mode; ccache's own direct mode is the reference |
| `put` replaces an existing key in the engine | ccache rewrites manifests | A test in `slicecache-crsh` plus an engine test (read `commit_blob` path: it submits an index update; replacement is likely but not shown) |
| ccache entry header effect on dedup | `compression=false` is necessary but not shown to be sufficient | `slicecache stats` after a ccache run on the real project |
| Meson | Unverified | Spike or drop |
| MSVC and Windows | `cl` rules differ (`/Z7`, no shared PDB); named-pipe CRSH needed | Separate milestone (OPS-04) |
| C compiles from `build.rs` through cc-rs | Might already be cached today, with a different root rule | Check `--show-stats` after a cargo build with a bundled C dependency |
| Starting the store owner for ccache-only users | Who runs the daemon when no cargo build starts `sccache` | Roadmap decision (daemon via setup, or helper starts `slicecache daemon`) |

## Installation (workspace changes only)

```bash
# new crate and binary, no external dependencies
cargo new --lib crates/slicecache-crsh
# add to [workspace].members; dev-dependencies: proptest 1.12.0, tempfile 3, tokio (test-util)
# crates/slicecache/src/bin/ccache-storage-slicecache.rs  (main calls slicecache::ccache_helper_main())

# fork update (own step, own PR)
git -C third_party/sccache fetch origin tag v0.22.0
git -C third_party/sccache merge v0.22.0   # resolve compiler.rs and rust.rs
```

## Sources

- Fork source at `third_party/sccache` (branch `slicecache-linked`, v0.21.0 + 32 commits): `src/compiler/{c,gcc,clang,msvc,nvcc}.rs`, `src/util.rs`, `src/config.rs`, `src/cache/storage.rs`, `src/cmdline.rs`, `README.md`, `docs/{Local,Configuration,Caching}.md`. SRC, HIGH for what the code does.
- Upstream sccache `git show c4d9248c`, `1287db4b`, `git log v0.21.0..v0.22.0` (in the fork's object store). SRC, HIGH.
- `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache/src/{sccache_main,setup,http,client,config}.rs`, `crates/slicecache-api` (`Cache`, `Frontend`), `crates/slicecache-core/src/engine.rs`, `Cargo.lock`. SRC, HIGH.
- ccache `doc/remote_storage_helper_spec.md` (downloaded raw; v4.13, v4.14.4 and master compared), `doc/news.adoc` (master), `src/ccache/storage/storage.cpp` and `storage/remote/helper.cpp` (master; behavior then confirmed with ccache 4.14.3 on this machine), `ccache.dev/manual/latest.html` (4.14.4), `ccache.dev/storage-helpers.html`. SRC/DOC, HIGH for the protocol, MEDIUM where `master` code is read for a 4.14.3 binary.
- cmake.org `envvar/CMAKE_LANG_COMPILER_LAUNCHER`, `variable/CMAKE_LANG_COMPILER_LAUNCHER`, `prop_tgt/LANG_COMPILER_LAUNCHER`. DOC read through a summarizer, MEDIUM.
- rust-lang/cc-rs `src/lib.rs` env list (RUSTC_WRAPPER rule, partial read: first 100,000 of 282,006 characters); doc.rust-lang.org cargo environment variables (RUSTC_WRAPPER for build scripts). DOC, MEDIUM.
- mesonbuild `mesonbuild/compilers/detect.py` (ccache detection only), Meson docs search for sccache. DOC/SEARCH, LOW.
- crates.io API searches `ccache-storage`, `crsh`, `ccache storage helper`, `ccache` on 2026-12-21. REG, MEDIUM (absence of evidence).
- My own runs on 2026-12-21 (MEAS): toy CMake+Ninja project, fork debug binary, isolated store and socket under `/tmp` (removed afterward), ccache 4.14.3 with a missing helper, a helper that exits, and a `crsh:` URL with no listener; `git merge-tree` dry run.

---
*Stack research for: slicecache v1.1 C/C++ and CUDA support*
*Researched: 2026-12-21*
