# Pitfalls Research

**Domain:** C/C++ and CUDA caching for a P2P chunk-dedup build cache (milestone v1.1), through (1) the linked sccache fork as a compiler launcher and (2) a ccache 4.13+ storage helper
**Researched:** 2026-12-21
**Confidence:** MEDIUM-HIGH. The key facts come from the fork source and from runs on this Mac (HIGH for this machine, Apple clang, and the tested versions). Linux/GCC, CUDA, and PCH relocation are untested (LOW).

**Source tags** (the project's table, plus one): SRC = source read (the fork in `third_party/sccache`, or ccache `master`), DOC = official docs page, SEARCH = web search only, MEM = training knowledge, not re-checked. **EXP** = run on this machine on 2026-12-21 with `target/debug/sccache` (the slicecache-linked build), ccache 4.14.3, CMake 4.4.4, Ninja 1.13.2, Apple clang (Command Line Tools), every run with its own `SLICECACHE_STORE`, `SLICECACHE_CONFIG` (an own empty file), and `SCCACHE_DIR`. The `research-plan` and `research-store` seam was not used for this file.

## Experiment record (read first: it changes the plan)

| # | Setup | Result |
|---|-------|--------|
| E1 | Real CMake+Ninja project, 3 files, `-DCMAKE_C_COMPILER_LAUNCHER=<linked sccache>`, out-of-tree, folders `a` and `b` under `/tmp`, **no `__FILE__` in the sources**, default wrapper basedir (= cwd = `build/`) | `b`: 2 of 2 hits, ninja `no work to do` afterwards. Cross-folder sharing works with no basedir help, because sccache preprocesses with `-P` (no line markers) and the preprocessor arguments (`-I...`) are not in the key (SRC `gcc.rs` `ignorable_whitespace_flags`; EXP) |
| E2 | Same, plus `src/w.c` with `return __FILE__;` | Out-of-tree: `b` hit 2, missed `w.c` (per-folder key, safe). In-source build under `/tmp` (the wrapper basedir is the real path `/private/tmp/...`, the literal says `/tmp/...`): `d` hit 2, missed `w.c` (safe by luck of the symlink) |
| E3 | E2 with in-source builds in two folders under `$HOME` (no symlink) | **`d`: 3 of 3 hits, and `w.c.o` holds `/Users/.../c/proj/src/w.c`, the path of folder `c`.** This is the real defect: the wrapper's default basedir strips the folder inside the string literal of `__FILE__`, so two folders share a key and the second gets the first folder's path baked into its code |
| E4 | Hand-written compiles (`-g`, absolute paths, `__FILE__` + `assert`), `SCCACHE_BASEDIRS=<a>:<b>` | 1 hit; object holds `/private/tmp/.../a/build` (comp dir) and `/tmp/.../a/src/m.c` (`__FILE__`). `-ffile-prefix-map=<root>=.` with only the `/tmp/...` spelling still left the comp dir as `/private/tmp/...` (the real cwd). With both spellings the object had only `./build`, `./src/m.c` and still hit |
| E5 | `check_c_source_compiles` during `cmake -S -B` with the launcher set | `Compile requests 0`: the configure-time check did not reach sccache (or is not counted). No cache noise from it |
| E6 | `Direct cache hits` and `Direct cache misses` in all runs | 0 and 0: the preprocessor cache (direct) mode is not used with the slicecache storage (consistent with the "not using local storage" rule in `docs/Local.md`). Dependency files are therefore produced by local preprocessing |
| E7 | PCH: `sccache clang -O1 -c -x c-header p.h -o p.pch`, then `-include-pch`; change the body of an inline function in `p.h`, rebuild the PCH, recompile | Both steps cached (2 misses, then 2 more misses); the second object was **correct** (new value). The PCH content reached the key in this case. Without `-c` the PCH step is not a compile and passes through |
| E8 | ccache 4.14.3, `remote_storage = slicecache://x`, **no** `ccache-storage-slicecache` on PATH | **Exit code 1, no object file:** `ccache: error: unknown remote storage scheme: slicecache`. The build breaks |
| E9 | Same, stub helper that writes its env and exits at once | Compile succeeds (exit 0) but the first miss takes **10 s**. A second different source takes 10 s again (a new ccache process spawns again). With `data-timeout=1s|request-timeout=2s` still 10 s; with `remote_only=true` still 10 s. A source that is already in the local cache is served without the helper (0 s) |
| E10 | The same stub: environment of the helper | `CRSH_IPC_ENDPOINT=/tmp/ccache-tmp-501/storage-slicecache-<40 hex>` (79 characters), `CRSH_URL`, `CRSH_IDLE_TIMEOUT=600`, `CRSH_NUM_ATTR=0` |
| E11 | `remote_storage = slicecache://x|helper=<absolute path>` with the helper not on PATH | Found and used: an absolute `helper=` attribute removes the PATH dependency |

---

## Critical Pitfalls

### Pitfall 1: The wrapper's default basedir makes C/C++ share a key across folders for code that contains its own path (stale `__FILE__`)

**What goes wrong:** `share_between_folders()` (`crates/slicecache/src/sccache_main.rs`) sets `SCCACHE_BASEDIRS` to the cwd of the sccache client when the user set none. For C/C++ built in-tree the cwd is the project root, so `strip_basedirs` removes the root from the preprocessed text, including inside string literals (it strips a path after a space, a quote, or `<`; SRC `util.rs`). A source that uses `__FILE__`, `assert`, `__builtin_FILE`, or logging macros then has the same key in every folder, and the second folder receives code with the first folder's path (E3). For Rust, D-09 accepts that outputs keep the paths of the builder's folder, and it keeps `env!` values in the key; the C analogue (`__FILE__` as data in the code) has no such rule yet.

**Why it happens:** Basedirs came from the Rust design, where the cwd is the workspace root and the path appears only in debug info and in `env!` values. For C/C++ the preprocessed text has the path in string literals, and the option that removes line markers (`-P`) means the line markers (the part that basedirs was made for) are not in the text at all, so for C/C++ the only text that basedirs changes in the hash is the literals (SRC; E1 shows sharing works without it).

**Consequences:** wrong `__FILE__` after a hit; tests that locate data relative to `__FILE__` read another checkout; assertion text names a folder that may not exist on this machine. It is silent.

**How to avoid:** Pick one of three states per project, and make it explicit:
- (a) No basedir and no prefix map. Sources with a path in their text get a per-folder key (safe); other sources share (E1, E2). Debug info keeps the comp dir of the builder (accepted by D-09).
- (b) A basedir **together with** `-ffile-prefix-map=<root>=.` (both spellings, Pitfall 3). Then `__FILE__` is already `./src/x.c` in the preprocessed text and the key is shared **and** correct (E4). The fork strips basedirs from compiler arguments before hashing (SRC `hash_arguments`), so the flag does not make the key per folder.
- (c) A basedir with no prefix map. This is the current default for in-tree builds, and it is the defective state (E3). Do not ship it for C/C++.
- Recommended: for C/C++ the setup sets a basedir only when it also adds the prefix map; otherwise it sets `SCCACHE_BASEDIRS=` (empty turns it off for that compile; SRC `Configuration.md`). A fork change is cleaner: for C/C++ ignore basedirs for the preprocessed text and use them only for arguments.
- `-ffile-prefix-map` needs GCC 8+, Clang 10+ (MEM; Apple clang floor not checked; Clang here accepted it). It also changes the runtime value of `__FILE__`; tests that open files by it break (document and allow an opt-out).

**Warning signs:** `strings -a obj.o | grep <other folder>`; a source with `__FILE__` that hits in a second folder; an `assert` message that names the first folder.

**Phase to address:** Launcher and setup (decide state a/b/c), then the measurement phase (run both folders and compare `strings`). Add a test: two in-tree folders, one source with `__FILE__`, assert that the second folder's object does not contain the first folder's path.

---

### Pitfall 2: Paths in debug info and the dependency file from a hit

**What goes wrong:**
- `DW_AT_comp_dir` and `DW_AT_name` in a cached object are those of the folder that compiled it (E4). Debuggers and coverage tools look in the wrong folder. This is what D-09 already accepts for Rust; for C/C++ it is reduced by `-ffile-prefix-map` (state b of Pitfall 1), which also maps `__FILE__`. `-fdebug-prefix-map` alone fixes debug info only (DOC ccache manual).
- macOS: the linked binary keeps `N_OSO` stabs with the absolute paths of the `.o` files; `dsymutil` reads the objects. Linking of C/C++ is not cached (the link command has no `-c`, so it is `NotCompilation`; `linked.rs` is "programs that rustc links", SRC), so the `.o` paths are the local build folder and are fine. `-oso_prefix` and the `dsymutil` object-prefix maps matter only for relocatable debug builds (MEM, LOW); do not add them by default.
- Dependency files (`-MD -MF`): with local preprocessing sccache keeps the `.d` file that the local preprocessing wrote and does not restore the cached one (SRC `compiler.rs` 712 to 722). Ninja found `no work to do` after a cross-folder hit (E1). In direct (preprocessor cache) mode there is no local preprocessing and the `.d` would be restored from the entry of another folder, naming headers of that folder: GNU Make then stops with "No rule to make target" and Ninja rebuilds on every run (MEM for the Make and Ninja behavior; LOW to MEDIUM). Direct mode is off with the slicecache storage today (E6).
- `-MP` does not turn off direct mode in the code (`NeedDepTarget`, SRC `gcc.rs` 543 to 551); only `-Xpreprocessor` and `-Wp,` do. `docs/Local.md` lists `-MP` and is wrong (follow the code).

**How to avoid:** Keep direct mode off for the slicecache storage and test it (`SCCACHE_DIRECT=false` is the documented override). Regression test for each generator: second-folder hits, then `ninja -n` says "no work to do" and `make -q` is clean. If direct mode is ever wanted, rewrite the stored `.d`.

**Warning signs:** a build that never reaches "no work to do"; "No rule to make target" naming another folder.

**Phase to address:** Cross-folder sharing phase; re-open if anyone enables direct mode.

---

### Pitfall 3: Symlinked folders: the spelling of the root must match what the compiler records

**What goes wrong:** On macOS `/tmp` is `/private/tmp` and `/var` is `/private/var`; many users have symlinked home or source folders. The wrapper sets the basedir from `current_dir()` (the real path), the build tool passes the logical path in `-I` and the source path, and `__FILE__` carries the logical spelling. E2 passed "by luck": basedir `/private/tmp/...` did not match the literal `/tmp/...`, so the key stayed per folder. A prefix map written only with the logical spelling left `/private/tmp/.../build` as the comp dir (E4).

**How to avoid:** Compute the root once and emit both `realpath` and logical spellings (de-duplicated) for the basedirs and for each prefix map. Keep a trailing slash normalized (the fork's test shows a trailing slash in config breaks matching; SRC `c.rs` `test_hash_key_basedirs`). Test with a root under `/tmp` and one under `$HOME`.

**Warning signs:** the same project behaves differently under `/tmp` and under `$HOME`; hits that carry `/private/...`.

**Phase to address:** Launcher and setup.

---

### Pitfall 4: The ccache helper must exist, start fast, and never die at start (E8, E9)

**What goes wrong:** Measured with ccache 4.14.3:
- A `remote_storage` URL whose helper is not found is **a build error** (exit 1, no object): `unknown remote storage scheme` (E8). The DOC page says ccache "exits with an error" in this case. The cause can be a PATH that differs (IDE, Docker, CI, `sudo`), an uninstall of slicecache, or a moved binary.
- A helper that exits at start costs **10 s per ccache process that has a local miss**, and the number is not configurable: the code waits `max(10 s, data-timeout)` while it polls for the socket (SRC `helper.cpp`; E9: `data-timeout=1s` still 10 s). A 3,000-file miss build is 8 hours of waiting.
- After a failure ccache marks the backend failed for the rest of that process and the compile goes on as a miss (SRC `storage.cpp` `mark_backend_as_failed`), so a failure never costs more than one wait per compile, and it is a miss, not an error.
- Empty responses count as errors since 4.13.3 (news.adoc): the helper must not send `ok` with a zero-length value for a missing key.

**How to avoid:**
- Write `remote_storage = slicecache://...|helper=<absolute path>` (E11), so PATH never matters, and have setup check that the file exists and runs. `slicecache unsetup` removes the line. Never leave the line in place when the helper is removed.
- The helper must bind its socket first (within milliseconds) and answer even when the slicecache daemon is down: `err` at once for a dead daemon, `noop` for a miss. It must not exit because the daemon is not up, and it must not do slow work before `bind`.
- A miss is `noop`; never `err` for a miss.
- Test with the real ccache (E8 and E9 as regression tests): helper missing, helper exits at start, helper hangs, daemon down, daemon slow.

**Warning signs:** the first miss of every compile is 10 s; `ccache -s` shows `remote_storage_timeout`; `ps` shows no helper while the log says "Spawned helper process".

**Phase to address:** ccache helper phase. This one decides whether "a fault is a miss" holds for ccache.

---

### Pitfall 5: A cache fault must become a miss on every path, including the paths that are not the store

**What goes wrong:** v1.0 proved this for the sccache `Storage` trait. C/C++ adds paths that bypass it:
- sccache output restore is atomic (temp file in the output folder, then rename; SRC `cache_io.rs`), but an I/O error while restoring (full disk, read-only folder) returns `Err` and fails the compile unless it is a decompression failure (SRC `compiler.rs` 733 to 742). `SCCACHE_IGNORE_SERVER_IO_ERROR=1` (set ON by the wrapper, SRC `SWITCHED_ON`) covers a dead server only.
- A server that cannot start leaves the compile to the client: tested in v1.0 for Rust (`a_build_compiles_when_no_server_can_start`); not yet for C/C++.
- ccache (Pitfall 4).
- `check_c_source_compiles` (E5) is not a problem; the concern is the first call of a build that starts the server inside a Ninja job (Pitfall 12).

**How to avoid:** One fault matrix for both front ends, each case asserting exit code 0 and a correct object: daemon killed during the build; truncated entry; missing chunk; peer slow or silent; output folder read-only; disk full; server unable to start (bad `TMPDIR`); helper missing; helper hung. Reuse the v1.0 harness.

**Phase to address:** Launcher phase (sccache) and ccache helper phase; one shared verification.

---

### Pitfall 6: Tests that reach the user's real sccache (port 4226) or real config

**What goes wrong:** stock sccache listens on `127.0.0.1:4226` and keeps a disk cache in the user's cache folder. A test that starts or reaches it compiles into, or reads from, a foreign cache. The wrapper forces `SCCACHE_SERVER_UDS` to `/tmp/slicecache-<uid>/<hash>.sock` (SRC `server_socket`), and the v1.0 test `the_server_of_another_sccache_is_never_used` proves it for Rust. Two more traps found here:
- `SLICECACHE_STORE` alone does **not** isolate: the config file (group key, peers, `mdns`) is read from the user's `~/.config/slicecache/config.toml` unless `SLICECACHE_CONFIG` points at an own file. A test with a real config may start peer sharing. Set `SLICECACHE_CONFIG` to an own, empty file (a missing file is an error and the stats then say `slicecache: none, because the config file ... does not exist`, which is a silent no-cache run).
- `--show-stats` on the first call starts a server: with the wrong environment the first stats call reported `Local disk` as the cache location (observed once in E1 before the build). Assert the line `Cache location  slicecache: <own store>` after the build.

**How to avoid:** Every test sets its own `SLICECACHE_STORE`, `SLICECACHE_CONFIG`, `SCCACHE_DIR`; the binary is the linked `sccache` from `CARGO_BIN_EXE_sccache`, never `which sccache`; the harness fails if `4226` appears; teardown runs `--stop-server` and (ccache) `--stop-storage-helpers`. Own URL per ccache test (the endpoint name hashes the URL and attributes, SRC `helper.cpp`).

**Warning signs:** hits in a first run; stats from the stock binary; leftover `ccache-storage-*` processes.

**Phase to address:** First phase (test harness before any C/C++ test).

---

## Moderate Pitfalls

### Pitfall 7: What the fork does not cache (and how to see it)

| Case | Behavior (SRC `gcc.rs`, `clang.rs`, `Caching.md`) | Note |
|------|---------------------------------------------------|------|
| No `-c` (compile and link in one command, autoconf `conftest`) | `NotCompilation`, passes through | Keeps configure noise out |
| `-E -M -MM -P -save-temps -fsyntax-only -frepo -fstack-usage` | `CannotCache` | A Makefile that uses `-M` as the compile never hits |
| `-MD -MMD -MF -MT -MQ -MP` | Cacheable | Dependency file from local preprocessing (Pitfall 2) |
| `-fplugin -fcallgraph-info -fmodules -fmodules-ts -index-store-path` | `CannotCache` | C++20 and Clang modules are out |
| `-fprofile-use` (GCC) | `CannotCache` | Clang hashes the profile file instead |
| `-fprofile-generate -fprofile-arcs --coverage` | Cacheable, flagged | `.gcno` output; the object holds the `.gcda` path of the builder's folder (MEM) |
| Several different `-arch` (macOS universal) | **Not cached** unless `SCCACHE_CACHE_MULTIARCH` is set (any value, even `0`) | With it set, the fork preprocesses once per arch (SRC `Caching.md`). Set in setup for macOS and test |
| `@file` response files | Expanded for gcc/clang (SRC `ResponseFiles.md`); the unit test shows `CannotCache("@")` for an unreadable one; `-include@foo` is not expanded | Test a CMake response file under Ninja and Make |
| Multiple inputs, no input, unknown language | `CannotCache` | |
| PCH | Creating (`-c -x c-header`) and using (`-include-pch`) are both cached; the PCH content reached the key in E7 (Apple clang) | Not tested: a PCH moved to another folder, Clang `-Xclang -emit-pch` forms of CMake, GCC `.gch`; a PCH carries absolute paths (MEM) |
| `-gsplit-dwarf` | Cacheable with an optional `.dwo` | Path mapping as in Pitfall 2 |

**How to avoid:** Print the non-cacheable reasons from `--show-stats` next to the hit rate in the measurement, so a low rate is not blamed on slicecache. **Phase:** measurement phase.

### Pitfall 8: Compiler identity in the key

**What goes wrong:** The key holds the digest of the compiler binary and `__VERSION__` (SRC `c.rs` `CCompiler::new`, `compiler.rs` detection), the assembler for GCC, `plusplus`, and a list of variables (`CPATH`, `C_INCLUDE_PATH`, `SDKROOT`, `MACOSX_DEPLOYMENT_TARGET`, `CCC_OVERRIDE_OPTIONS`, `SCCACHE_C_CUSTOM_CACHE_BUSTER`; SRC `CACHED_ENV_VARS`).
- `/usr/bin/clang` on macOS is a stub for the active toolchain. Its digest is the same for every Xcode, but `__VERSION__` and the SDK headers (in the preprocessed text) differ, so another Xcode gives another key. That is correct. Peers on different Xcode or SDK builds share nothing: a group needs one toolchain (MEM for the stub, SRC for the key).
- Apple clang, Homebrew LLVM, and a Homebrew bottle built for another macOS are different binaries; they never share. Do not "unify" them.
- `DEVELOPER_DIR` is not in the variable list; `__VERSION__` and the headers cover it (MEM, LOW).
- A compiler path that is a ccache or sccache symlink (Homebrew `ccache/libexec/clang`) would double-cache; the fork resolves compilers avoiding such wrappers (SRC `compiler.rs` 215). One project: one front end.
- `clang` and `clang++` are one binary; the key holds `plusplus`.

**How to avoid:** Document "same compiler and SDK on all peers"; later, print the compiler digest and `__VERSION__` in a `doctor`. **Phase:** launcher/setup (docs), measurement (two-machine run with equal toolchains).

### Pitfall 9: Time macros

**What goes wrong:** `__DATE__`, `__TIME__`, `__TIMESTAMP__` are expanded in the preprocessed text, so each build has a new key: always a miss and a new entry per build (not wrong, but store growth). `ignore_time_macros` (sccache) and `sloppiness=time_macros` (ccache) would serve a stale value (DOC). In direct mode both tools stop using it for such files.
**How to avoid:** do not set either. Projects that want hits set `SOURCE_DATE_EPOCH` in their build (GCC honors it; Clang: not verified, MEM). Report entries that were put and never hit (a "put, never hit" count) in the measurement. **Warning signs:** a few files that never hit in a warm build; growth with each build. **Phase:** measurement.

### Pitfall 10: ccache helper: socket, lifetime, concurrency

**What goes wrong:**
- ccache builds the endpoint (not the helper): `/tmp/ccache-tmp-<uid>/storage-<scheme>-<40 hex>` (79 characters measured, E10), else `$XDG_RUNTIME_DIR`, else the temp dir (SRC). ccache has no `sun_path` length check; macOS allows 104 bytes, Linux 108 (MEM). The default is safe; an `XDG_RUNTIME_DIR` of 30 characters or a `$TMPDIR` fallback (`/var/folders/xx/yyyy/T/`) can pass the limit. The spec gives no limit.
- ccache spawns the helper detached (new session), with stdin, stdout and stderr on `/dev/null` and all fds from 3 closed (SRC). Logging to stderr is lost: write a log file.
- The default `idle-timeout` is 10 minutes (E10: 600 s); the next ccache respawns the helper after it exits, and the new helper must bind within 10 s. `0` means never exit.
- One helper serves all ccache processes with the same settings, so 16 parallel compiles share one: accept many connections at once; a slow `put` must not block `get`.
- A stale socket after a crash: remove it only if `connect` fails (ccache holds a lock on the endpoint path while it spawns; SRC). 4.14 fixed a startup race and 4.14.1 a lock compatibility issue (news).
- No authentication: any process that reaches the socket has full access. `umask 077` is a MUST in the spec. Never put the endpoint in a shared folder.
- `Stop` (0x03) must end the helper at once.

**How to avoid:** read `CRSH_IPC_ENDPOINT` only (no own default path); check its length before `bind` and exit with a clear message in the log file; one accept loop with a task per connection; the helper holds no store lock (the daemon owns the lease); require ccache 4.14.x (`exists`, `info`, startup race fix, 4.13.5 timeouts); test teardown runs `ccache --stop-storage-helpers` (4.14.2 news). Test with `XDG_RUNTIME_DIR` set to a 100-character path. **Warning signs:** helper processes that outlive the test; "address already in use". **Phase:** ccache helper.

### Pitfall 11: ccache wire format

**What goes wrong:** Keys use a `u8` length (at most 255 bytes) and are **binary**; integers are host byte order; values have a `u64` length with no limit; messages are at most 255 bytes of UTF-8 (SRC spec). Traps: decoding the key as text; big-endian by habit (silent on little-endian hosts); allocating `u64` bytes before checking; mixing ccache keys and sccache keys in one namespace; a put above `max_entry_bytes` (default 1 GiB).
**How to avoid:** prefix the slicecache action key with a front-end tag (`ccache:` + key bytes); reject a declared length above the limit before allocating and answer `noop`; `from_ne_bytes`; property tests for framing (proptest is in the stack); run the helper against the real ccache in CI. **Phase:** ccache helper.

### Pitfall 12: ccache compression and the local copy

**What goes wrong:** ccache compresses with zstd by default (DOC: `compression` true, level 0 = level 1). Compressed entries have no shared chunks, so dedup is lost (the v1.0 sccache case: decoded entries were 19.1% smaller). ccache also keeps its own local cache, so each entry is stored twice; with remote storage set, `file_clone` and `hard_link` are turned off (DOC). In E9 an object already in the local cache never touched the helper.
**How to avoid:** setup writes `compression = false`; decide `remote_only = true` (no second copy; every lookup is a local socket call) versus a small local `max_size`, and measure both. The entry format has headers and checksums, and manifests are rewritten when a variant is added (MEM, LOW): measure dedup on real entries before promising a number. **Warning signs:** the store grows by the size of the ccache entries. **Phase:** ccache helper (config and measurement).

### Pitfall 13: ccache sloppiness is per machine but the cache is shared

**What goes wrong:** `time_macros`, `include_file_mtime`, `include_file_ctime`, `file_stat_matches` (stat instead of content: mtimes differ across machines), `system_headers` (stale after an SDK update), `pch_defines`, `locale`, `random_seed`, `gcno_cwd`, `clang_index_store`, `ivfsoverlay`, `modules` (DOC). I believe the setting is not part of the key (MEM; verify in the ccache source), so one machine with a loose setting hands results to a strict machine over peers.
`hash_dir` (default true) puts the cwd in the key of debug compiles; cross-folder sharing needs `-fdebug-prefix-map` or `-ffile-prefix-map` and `base_dir` set to the real root (DOC; Pitfall 3 and Pitfall 1 apply: ccache `base_dir` also strips literals, check).
**How to avoid:** the setup sets no sloppiness; groups that need different settings use ccache `namespace` (DOC: added to the hash). **Phase:** ccache helper (defaults).

### Pitfall 14: CMake, generators, and the server start

**What goes wrong:**
- `CMAKE_<LANG>_COMPILER_LAUNCHER` works for C, CXX, Fortran, HIP, ISPC, OBJC, OBJCXX, CUDA, SYCL with the Makefile and Ninja generators (DOC). Xcode needs a workaround and a server started outside Xcode, else the build hangs while it waits for the idle server (SRC `docs/Xcode.md`). Visual Studio generators have their own path.
- `CC="sccache cc"` in the CMake compiler variable breaks compiler identification (MEM, LOW): use the launcher variables, or wrap in Meson or Make.
- A launcher stored in `CMakeCache.txt` holds an absolute path of the binary; if the cache is copied to another machine the path is wrong. Use a program name or a preset.
- Setup that writes global `CC`/`CXX` changes every project. Scope per project (preset or `-D`), as v1.0 does for cargo, and make the removal complete.
- If the first sccache call starts the server inside a Ninja or Make job, the server can inherit pipes or the jobserver and the build tool waits (SRC `Xcode.md`). The wrapper sets `SCCACHE_IDLE_TIMEOUT=0` only when sharing is on, so without sharing each build can start the server again.
- Configure-time checks did not produce compile requests (E5); the earlier concern about cache noise from `try_compile` did not show.

**How to avoid:** start the server before the build (a `slicecache` pre-step); test `ninja` and `make -jN` from a state with no server running, with both generators. **Phase:** launcher and setup.

### Pitfall 15: Big entries and slow puts

**What goes wrong:** LTO objects, PCH, unity builds, and CUDA fatbins can pass `max_entry_bytes` (1 GiB default) or hold a build for `PUT_LIMIT` (60 s; PROJECT.md). **How to avoid:** a skipped entry is a miss and is counted; keep puts time-boxed. **Phase:** measurement.

---

## CUDA / nvcc pitfalls (LOW to MEDIUM: no `nvcc` on this machine; source read only)

### Pitfall 16: nvcc is cached in pieces, and no machine here can test it

**What goes wrong:** The fork splits an nvcc compile into sub-commands (`cudafe++`, `cicc`, `ptxas`, `fatbinary`, `nvlink`) and caches the cacheable ones; `fatbinary` and `nvlink` are not cacheable (SRC `nvcc.rs` 664 to 770). Consequences:
- Each CUDA compile starts nvcc once more to learn the sub-commands (`--dryrun`; SRC), so a hit still costs an nvcc start.
- `NVCC_PREPEND_FLAGS` and `NVCC_APPEND_FLAGS` are expanded by the fork (SRC 110 to 186); a flag it does not parse can make a key wrong or the file uncacheable.
- Many architectures (`-gencode`, `--generate-code`, `CMAKE_CUDA_ARCHITECTURES` with many entries) give many `cicc`/`ptxas` runs and large fatbins and puts.
- The host compiler (`-ccbin`) is part of the compile; it must be in the key (Pitfall 8). `-rdc=true` needs a device link with `nvlink`, which is not cached: only the `-dc` objects are.
- A toolkit update changes `cicc`/`ptxas`, so a new key: correct.
- `CMAKE_CUDA_COMPILER_LAUNCHER` is the CMake variable (DOC). Clang as the CUDA compiler goes through the clang path (`--cuda-gpu-arch` in the args, SRC).
- Absolute paths (Pitfall 1 and 2) may reach `.ptx`/`.cubin`/fatbin as `.file` or `#line` text; `-ffile-prefix-map` reaches the host compiler only (MEM, LOW).

**How to avoid:** CUDA goes last, after plain C/C++ works; tests are gated by an environment check so the suite passes without a toolkit (as v1.0 gates macOS-only tests); measure per sub-command hits, not only the nvcc total. **Phase:** CUDA phase, with its own research.

---

## Technical Debt Patterns

| Shortcut | Immediate Benefit | Long-term Cost | When Acceptable |
|----------|-------------------|----------------|-----------------|
| Keep the wrapper's cwd basedir for C/C++ | No new setup code | Stale `__FILE__` after a cross-folder hit (E3) | Never for C/C++ |
| `compression = true` in ccache (the default) | Nothing to configure | No chunk dedup; double storage | Never |
| `remote_storage` with `helper=` by PATH | Shorter config | Build error when PATH differs (E8) | Never; use an absolute `helper=` |
| Helper exits when the daemon is down | Simple helper | 10 s per miss (E9) | Never |
| Turn on direct mode for hit speed | Fewer preprocessor runs | `.d` file of another folder (Pitfall 2) | Only with a `.d` rewrite and a Make/Ninja test |
| `sloppiness=time_macros` / `include_file_mtime` | More hits | Stale objects served to peers | Never in a shared group |
| Skip CUDA tests when no toolkit | Green CI | CUDA never verified | Only with a gated test that runs on a machine that has nvcc |

## Integration Gotchas

| Integration | Common Mistake | Correct Approach |
|-------------|----------------|------------------|
| CMake | `CC="sccache cc"` or a global `CC` | `CMAKE_<LANG>_COMPILER_LAUNCHER` per project |
| CMake Xcode generator | Expect the launcher variable to work | Separate workaround, server started before the build |
| ccache helper | Rely on PATH; own socket path; exit when the daemon is down | Absolute `helper=`; bind `CRSH_IPC_ENDPOINT` first; answer `err` fast |
| sccache server | Let a build job start it | Start it before the build |
| macOS paths | One spelling of the root | Both `realpath` and logical |

## Performance Traps

| Trap | Symptoms | Prevention | When It Breaks |
|------|----------|------------|----------------|
| Helper dead at start | 10 s on each miss | Pitfall 4 | Any build with many misses |
| Per-build entries from time macros | Store growth, no hits | Pitfall 9 | After many builds |
| Preprocessing on every compile (direct mode off) | Hit costs a preprocessor run | Accept it; measure the hit time | Large C++ with heavy headers |
| Large entries and many arch targets | Big puts | Limits and counting | CUDA, LTO, unity builds |

## Security Mistakes

| Mistake | Risk | Prevention |
|---------|------|------------|
| ccache socket reachable by other users | Full access to the cache (the spec has no auth) | `umask 077`, endpoint in a private folder |
| A loose ccache setting on one machine | Poisoned entries for the group | Same settings per group, `namespace` |
| Peers return an object built with a different compiler binary | Wrong code | The compiler digest is in the key; never normalize it away |

## UX Pitfalls

| Pitfall | User Impact | Better Approach |
|---------|-------------|-----------------|
| Low hit rate with no reason | User blames the cache | Print non-cacheable reasons with the hit rate |
| Silent `none` cache location after a bad config | A build with no cache | Say so in the setup check and in `doctor` |
| `__FILE__` changes after the prefix map | Tests that open files fail | Opt-out per project, documented |

## "Looks Done But Isn't" Checklist

- [ ] **Cross-folder sharing:** often counted as done when hits appear — verify with `strings -a` that the second folder's objects hold no path of the first, and with a `__FILE__` source (E3)
- [ ] **Out-of-tree builds:** often tested in-tree only — verify both layouts, under `/tmp` and under `$HOME`
- [ ] **Dependency files:** often not run through the build tool again — verify `ninja -n` and `make -q` after a cross-folder hit
- [ ] **ccache helper:** often tested with a running daemon only — verify missing helper (E8), helper that exits (E9), daemon down, daemon slow, with the real ccache 4.14.x
- [ ] **Isolation:** often reads the user's real config — verify `SLICECACHE_CONFIG`, store, and `SCCACHE_DIR` are test-owned and the stats say `slicecache: <own store>`
- [ ] **No-server start:** often tested with a warm server — verify a build with no server and with a bad `TMPDIR`
- [ ] **Setup removal:** often leaves the launcher or the `remote_storage` line — verify `unsetup` removes both and the build still works
- [ ] **macOS universal build:** often not cached — verify `SCCACHE_CACHE_MULTIARCH`
- [ ] **CUDA:** often claimed from reading code — verify on a machine with nvcc, per sub-command

## Recovery Strategies

| Pitfall | Recovery Cost | Recovery Steps |
|---------|---------------|----------------|
| Stale `__FILE__` already cached (1) | MEDIUM | Bump `SCCACHE_C_CUSTOM_CACHE_BUSTER` (it is in the key, SRC) or the cache version; clear affected entries |
| Helper missing, builds failing (4) | LOW | Remove the `remote_storage` line or restore the helper; `ccache --stop-storage-helpers` |
| `.d` of another folder (2) | LOW | Delete the build's `.ninja_deps` and `.d` files, rebuild with direct mode off |
| Poisoned entries from loose sloppiness (13) | HIGH | New `namespace`; entries of the old one age out |
| Leaked helpers and sockets in tests (6, 10) | LOW | `ccache --stop-storage-helpers`; remove `/tmp/ccache-tmp-<uid>/storage-*` |

## Pitfall-to-Phase Mapping

Phase names are by topic: the v1.1 roadmap does not exist yet and v1.0 already used the numbers 1 to 5.

| Pitfall | Prevention Phase | Verification |
|---------|------------------|--------------|
| 6 Test isolation | Test harness, first | Harness fails if `4226` is used; stats show own store |
| 1 Stale `__FILE__` | Launcher and setup | Two in-tree folders, `__FILE__` source: no path of folder 1 in object 2 |
| 3 Symlinks | Launcher and setup | Root under `/tmp` and under `$HOME` |
| 14 CMake and server start | Launcher and setup | Ninja and Make, no server running, clean state |
| 2 Debug info and `.d` | Cross-folder sharing | `strings`, `ninja -n`, `make -q` after a hit |
| 7 Not cacheable | Measurement | Non-cacheable reasons printed next to the hit rate |
| 8 Compiler identity | Measurement and docs | Two machines with equal toolchains share; unequal do not |
| 9 Time macros, 15 Big entries | Measurement | "Put, never hit" count; skipped-entry count |
| 4, 5 Fault is a miss | ccache helper and launcher | Fault matrix with exit code 0 and correct object |
| 10, 11 Helper protocol | ccache helper | Real ccache 4.14.x in CI; long `XDG_RUNTIME_DIR`; proptest framing |
| 12, 13 Compression, sloppiness | ccache helper | Dedup measured with compression off; no sloppiness in generated config |
| 16 CUDA | CUDA, last | Gated test on a machine with nvcc |

## Gaps (resolve in phase research)

- Clang `SOURCE_DATE_EPOCH` support and the Apple clang version floor for `-ffile-prefix-map` (MEM).
- ccache: whether `sloppiness` and `base_dir` act on string literals; entry format overhead with compression off; direct mode `.d` handling across folders (MEM; read ccache source).
- PCH moved to another folder, CMake's `-Xclang -emit-pch` forms, GCC `.gch`, `.gcda` paths with `--coverage`, `-fsanitize` embedded paths: untested.
- Linux and GCC: all runs were Apple clang on macOS (Intel).
- Whether a fork change "ignore basedirs for the preprocessed text of C/C++" has side effects (needs a prototype and the fork's own `test_hash_key_basedirs`).
- Windows: not researched (out of scope for v1.1).
- CUDA: source read only.

## Sources

- Fork source (SRC, HIGH): `third_party/sccache/src/compiler/{gcc,clang,c,compiler,nvcc,linked,preprocessor_cache}.rs`, `src/util.rs` (`strip_basedirs`, `strip_basedirs_from_arg`), `src/cache/cache_io.rs`, `src/config.rs` (`compile_basedirs`), `docs/{Caching,Local,Configuration,Xcode,ResponseFiles}.md`, `README.md`.
- slicecache source (SRC, HIGH): `crates/slicecache/src/sccache_main.rs` (`share_between_folders`, `server_socket`, `SWITCHED_ON`), `crates/slicecache/src/config.rs`, `crates/slicecache/tests/sccache.rs`.
- ccache (SRC, MEDIUM-HIGH): https://raw.githubusercontent.com/ccache/ccache/master/doc/remote_storage_helper_spec.md; `src/ccache/storage/remote/helper.cpp`; `src/ccache/storage/storage.cpp`; `doc/news.adoc` (read to 4.14.4; the last 69 KB were not read). Manual (DOC, MEDIUM): https://ccache.dev/manual/latest.html.
- CMake (DOC, MEDIUM): https://cmake.org/cmake/help/latest/prop_tgt/LANG_COMPILER_LAUNCHER.html.
- EXP (HIGH for this machine): runs E1 to E11 above, 2026-12-21. Temp folders were removed afterwards.
- SEARCH on sccache with CMake `try_compile` found no direct answer; E5 answers it for this setup.

---
*Pitfalls research for: C/C++ and CUDA caching (slicecache v1.1)*
*Researched: 2026-12-21*
