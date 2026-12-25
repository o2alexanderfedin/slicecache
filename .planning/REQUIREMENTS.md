# Requirements: slicecache

**Defined:** 2026-12-21
**Milestone:** v1.1 C/C++ Support (GitHub issue #33, FRONT-01)
**Core Value:** The same bytes are stored and sent one time across builds, versions and machines, with no cache service to run: a machine gets what it lacks from its peers, and every chunk is checked by its hash.

## v1.1 Requirements

### Test isolation

- [x] **HARN-01**: Every C/C++ and ccache test uses its own store, config file (`SLICECACHE_CONFIG`), socket and `SCCACHE_DIR`, and the linked `sccache` binary; no test reaches port 4226, the user's config or `~/Library/Caches`
- [x] **HARN-02**: Test teardown stops the sccache server and the ccache storage helpers that the test started

### C/C++ through the linked sccache

- [x] **CPP-01**: A C or C++ compile launched as `sccache cc ...` (clang or gcc) is stored in slicecache and a second compile of the same input is a hit
- [x] **CPP-02**: For a C/C++ compile, slicecache uses the project root (not the build folder) as the basedir, with an override variable for trees with no `.git`
- [x] **CPP-03**: slicecache adds `-ffile-prefix-map=<root>=.` for both spellings of the root (real path and symlink path, for example `/tmp` and `/private/tmp`), so objects, `__FILE__` and debug info hold paths relative to the project root (decision 2026-12-21, same rule as D-10)
- [x] **CPP-04**: A second clone of a project in another folder gets its C/C++ compiles from the cache, for in-tree and out-of-tree build folders, and its objects hold no path of the first clone
- [x] **CPP-05**: After a hit from another folder, `ninja -n` and `make -q` report no work (the dependency files are correct)

### Setup

- [x] **CSET-01**: `slicecache setup` writes an environment file that sets `CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER` to the linked `sccache`, and prints the one line to source it
- [x] **CSET-02**: `slicecache setup --off` removes what setup wrote for C/C++ and leaves the `sccache` binary on disk, so a build tree that cached the launcher path still builds
- [x] **CSET-03**: Setup warns when `CC`, `CXX`, `CCACHE_*` or another launcher conflicts, and says that an existing build tree needs a new configure

### Measurement

- [x] **CMEAS-01**: A script measures a real CMake project (abseil-cpp first): cold, warm, a second folder and a series of 3 or more commits; it reports hit rate, non-cacheable reasons, disk use against plain entries, and time
- [x] **CMEAS-02**: The same measurement between two machines reports bytes received from the peer
- [x] **CMEAS-03**: The measurement runs on macOS (Apple clang) and on Linux (GCC)

### ccache storage helper

- [x] **CCH-01**: A spike with real ccache 4.14 decides the URL form (`crsh:` against a helper binary), what ccache does after an `err` or a timeout, `put` replace semantics, and who hosts the store when only ccache runs; the decision is written down
- [x] **CCH-02**: slicecache speaks the ccache storage-helper protocol (greeting, `get`, `put`, `remove`, `stop`, `info`, `exists`), with keys of at most 255 bytes and entry size limits, tested without a ccache binary
- [x] **CCH-03**: The helper reaches the store through the process that owns the store lease and never opens the store itself
- [x] **CCH-04**: `slicecache setup --ccache` configures ccache to use slicecache with `compression = false`, and the release packages and `install.sh` install what the chosen URL form needs
- [x] **CCH-05**: A C/C++ project built with ccache gets hits from a second folder and from a peer, measured with the CMEAS script

### C/C++ path defines

- [x] **CPATH-01**: A `-D` or `-U` value with a basedir does not split the key when the preprocessed text holds no basedir, except with `-g3` or `-fdebug-macro`, a recorded command line, PCH, `-Wp,-D` or `-Xpreprocessor`, module flags, `rewrite_includes_only` mode, or in the preprocessor-cache key
- [x] **CPATH-02**: A basedir anywhere in the preprocessed text outside line markers (pragma lines included) keeps the `-D` values in the key as written
- [ ] **CPATH-03**: (dropped by owner decision 2026-12-23: identical binaries must come from identical relative paths, not from objects changed after the compile; the code was removed) Opt-in same-length path swap for listed macros, with three check compiles, a count check, a UTF-16/32 search, a guard on the preprocessed text, and refusal for optimized compiles, LTO, `-g3`, ELF `-gz` and long roots
- [x] **CPATH-04**: The gain is measured on a real CMake project in two worktrees, as test-compile hits in the second worktree before and after the change
- [x] **CPATH-05**: The documentation gives the limit and the owner-side CMake pattern (a path at run time, not in a `-D`)
- [ ] **CPATH-06**: (deferred) Rust: `CARGO_MANIFEST_DIR` gets the `OUT_DIR` scan rule

### Faults

- [x] **CFLT-01**: On both paths, a stopped, slow or full slicecache makes the compile a miss, never a build error, and a `get` gives up before ccache's 10 s data timeout
- [x] **CFLT-02**: The documentation says how to use the C/C++ launcher and ccache, the debug-path rule, the need for the same toolchain on all peers, and the limits (GUI IDEs, existing build trees)

## Future Requirements

- **CUDA-01**: nvcc compiles through the linked sccache, measured on llama.cpp with `-DGGML_CUDA=ON` on a Linux x86_64 host with the toolkit (deferred 2026-12-21: no host, nothing shows nvcc works with our storage)
- **CPP-06**: Direct (preprocessor-cache) mode on slicecache storage, so a warm build skips the preprocessor
- **CPP-07**: MSVC, Meson-native and Windows support

## Out of Scope

| Feature | Reason |
|---------|--------|
| A change to how ccache stores its own local entries | ccache is a client; slicecache only serves its remote storage |
| HTTP or Redis ccache backends | Deprecated by ccache 4.14; the storage helper replaces them |
| Transcoding compressed ccache entries | `compression = false` is simpler; revisit only if the measurement shows a cost |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| HARN-01 | Phase 6 | Complete |
| HARN-02 | Phase 6 | Complete |
| CPP-01 | Phase 6 | Complete |
| CPP-02 | Phase 6 | Complete |
| CPP-03 | Phase 6 | Complete |
| CPP-04 | Phase 6 | Complete |
| CPP-05 | Phase 6 | Complete |
| CSET-01 | Phase 7 | Complete |
| CSET-02 | Phase 7 | Complete |
| CSET-03 | Phase 7 | Complete |
| CMEAS-01 | Phase 8 | Complete |
| CMEAS-02 | Phase 8 | Complete |
| CMEAS-03 | Phase 8 | Complete |
| CPATH-01 | Phase 8.1 | Complete |
| CPATH-02 | Phase 8.1 | Complete |
| CPATH-03 | Phase 8.1 | Dropped (owner decision 2026-12-23; removed) |
| CPATH-04 | Phase 8.1 | Complete |
| CPATH-05 | Phase 8.1 | Complete |
| CPATH-06 | Phase 8.1 | Pending (deferred) |
| CCH-01 | Phase 9 | Complete |
| CCH-02 | Phase 9 | Complete |
| CCH-03 | Phase 9 | Complete |
| CCH-04 | Phase 9 | Complete |
| CCH-05 | Phase 9 | Complete |
| CFLT-01 | Phase 10 | Complete |
| CFLT-02 | Phase 10 | Complete |

**Coverage:**
- v1.1 requirements: 26 total
- Mapped to phases: 26
- Unmapped: 0

---
*Requirements defined: 2026-12-21*
*Last updated: 2026-12-23: CPATH-03 dropped by owner decision and removed from the code*
