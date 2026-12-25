# Roadmap: slicecache

## Milestones

- ✅ **v1.0 Measurement Spike** — Phases 1-5 (shipped 2026-12-21) — [archive](milestones/v1.0-ROADMAP.md)
- 🚧 **v1.1 C/C++ Support** — Phases 6-10 (in progress)

## Phases

<details>
<summary>✅ v1.0 Measurement Spike (Phases 1-5) — SHIPPED 2026-12-21</summary>

- [x] Phase 1: Aged-Cache Dedup Measurement (5/5 plans) — completed 2026-12-18
- [x] Phase 01.1: Target Folder Sharing Test (INSERTED) — completed 2026-12-18
- [x] Phase 2: Local Cache Daemon (4/4 plans) — completed 2026-12-19
- [x] Phase 02.1: Share Target Command (INSERTED, 1/1 plan) — completed 2026-12-19
- [x] Phase 3: Single-Machine sccache Cache — completed 2026-12-21
- [x] Phase 03.1: Cache Test Programs (INSERTED, 1/1 plan) — completed 2026-12-19
- [x] Phase 03.2: Size Limit (INSERTED, 1/1 plan) — completed 2026-12-19
- [x] Phase 03.3: Share Across Folders (INSERTED, 2/2 plans) — completed 2026-12-21
- [x] Phase 4: libp2p Peer Exchange (1/1 plan) — completed 2026-12-19
- [x] Phase 04.1: Simple Setup (INSERTED, 1/1 plan) — completed 2026-12-19
- [x] Phase 5: Two-Machine LAN Spike (1/1 plan) — completed 2026-12-19

Audit: [v1.0-MILESTONE-AUDIT.md](milestones/v1.0-MILESTONE-AUDIT.md) (tech_debt: 32/38 met, 6 partial, no blocker).

</details>

### 🚧 v1.1 C/C++ Support (In Progress)

**Milestone Goal:** C and C++ builds (CMake, Make) use slicecache and share their compiles across folders and peers, as Rust builds do today (GitHub issue #33, FRONT-01). There are two paths: the linked sccache as the compiler launcher, and a helper for the ccache storage-helper protocol (ccache 4.13 and later). CUDA is deferred (CUDA-01, decision of 2026-12-21).

- [x] **Phase 6: C/C++ Through the Linked sccache** - Isolated tests; C/C++ compiles get hits, also from a second folder, with paths relative to the project root and correct dependency files (completed 2026-12-21)
- [x] **Phase 7: C/C++ Launcher Setup** - `slicecache setup` sets the CMake compiler launcher, `--off` removes it, and setup warns about conflicts (completed 2026-12-21)
- [x] **Phase 8: Real CMake Project Measurement** - Hit rate, disk use, time and peer bytes on abseil-cpp, on macOS with Apple clang and on Linux with GCC (completed 2026-12-23)
- [x] **Phase 8.1: C/C++ Path Defines Across Folders** (INSERTED) - A `-D` path value that does not reach the compiler output no longer splits the key per folder (rule K); the opt-in swap (P) was built and then removed by owner decision
- [x] **Phase 9: ccache Storage Helper** - Spike with real ccache, the protocol, store access through the lease owner, setup and install, hits from a second folder and a peer (completed 2026-12-23)
- [x] **Phase 10: Faults and Documentation** - A stopped, slow or full slicecache is a miss on both paths; the docs tell how to use C/C++ caching and its limits (completed 2026-12-23)

## Phase Details

### Phase 6: C/C++ Through the Linked sccache
**Goal**: A C or C++ compile through the linked sccache is stored in slicecache, and a second clone in another folder gets it from the cache, with objects that hold no path of the first clone and with correct dependency files. Each test for this work uses its own store, config, socket and sccache folder.
**Depends on**: Phase 5 (v1.0: the linked sccache fork, the store, share across folders by D-09 and D-10)
**Requirements**: HARN-01, HARN-02, CPP-01, CPP-02, CPP-03, CPP-04, CPP-05
**Success Criteria** (what must be TRUE):
  1. Each C/C++ and ccache test uses its own store, `SLICECACHE_CONFIG` file, socket and `SCCACHE_DIR`, and the linked `sccache` binary; no test reaches port 4226, the user's config or `~/Library/Caches`; after a test, no sccache server or ccache storage helper that the test started still runs
  2. A C or C++ compile launched as `sccache cc ...` (clang or gcc) is stored in slicecache, and a second compile of the same input is a hit in `sccache --show-stats`
  3. A second clone in another folder gets its C/C++ compiles from the cache, with an in-tree build folder and with an out-of-tree build folder; the basedir is the project root, not the build folder, and in a tree with no `.git` an override variable gives the same result
  4. In the second clone, the objects, the `__FILE__` text and the debug info hold paths relative to the project root and no path of the first clone (`strings -a` finds none), also when the root has two spellings (for example `/tmp` and `/private/tmp`)
  5. After a hit from another folder, `ninja -n` and `make -q` report no work
**Plans**: TBD
**Notes**: Owner decision of 2026-12-21: debug info is relative and shared. slicecache adds `-ffile-prefix-map=<root>=.` for both spellings of the root and uses the project root as the basedir (same rule as D-10). Open for planning: the root detection is a function in the slicecache client, or it comes from a merge of upstream sccache v0.22.0 (`SCCACHE_BASEDIRS_GIT_ROOT`). Both routes must read the path of the source file, not only the cwd. The ccache part of HARN-01 and HARN-02 is built here and is first used by the ccache tests of Phase 9.

### Phase 7: C/C++ Launcher Setup
**Goal**: A user switches the C/C++ launcher on and off with one command, and setup tells the user about conflicts before a build uses the wrong tool.
**Depends on**: Phase 6
**Requirements**: CSET-01, CSET-02, CSET-03
**Success Criteria** (what must be TRUE):
  1. `slicecache setup` writes an environment file that sets `CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER` to the linked `sccache`, and prints the one line to source it; after the user sources that line, a new CMake configure and build use slicecache, and a rebuild after a wipe gets hits
  2. `slicecache setup --off` removes what setup wrote for C/C++, and the `sccache` binary stays on disk, so a build tree that keeps the launcher path in its CMake cache still builds
  3. When `CC`, `CXX`, a `CCACHE_*` variable or another launcher conflicts, setup prints a warning that names it, and says that an existing build tree needs a new configure
**Plans**: TBD

### Phase 8: Real CMake Project Measurement
**Goal**: Numbers from a real CMake project show if C/C++ builds get the store-once gain and the peer gain that Rust builds get. Until this phase, chunk dedup for C/C++ entries is a hypothesis.
**Depends on**: Phase 7
**Requirements**: CMEAS-01, CMEAS-02, CMEAS-03
**Success Criteria** (what must be TRUE):
  1. One script measures abseil-cpp cold, warm, in a second folder and over a series of 3 or more commits, and reports the hit rate, the reasons for non-cacheable compiles, the disk use against plain entries, and the time
  2. The same measurement between two machines reports the bytes that the second machine received from its peer
  3. The script runs on macOS with Apple clang and on Linux with GCC, and the report gives the results of both
**Plans**: 3/3 plans complete
- [x] 08-01-PLAN.md
- [x] 08-02-PLAN.md
- [x] 08-03-PLAN.md
**Notes**: The result tells how much the ccache path of Phase 9 is worth. If C/C++ entries give little chunk dedup, record this before Phase 9 starts.

### Phase 8.1: C/C++ Path Defines Across Folders (INSERTED)
**Goal**: A C/C++ compile whose `-D` path value does not reach its output is shared between folders and machines. A compile whose output holds the path stays per folder. No option may give a wrong object.
**Depends on**: Phase 8 (the two-folder measurement found that path defines split the key)
**Requirements**: CPATH-01, CPATH-02, CPATH-04, CPATH-05 (CPATH-03 dropped by owner decision 2026-12-23; CPATH-06 deferred)
**Success Criteria** (what must be TRUE):
  1. A two-folder test shows that a compile with an unused `-DX="<root>/a"` misses before the change
  2. With the change, that compile hits in the second clone, and its object is byte-identical to a build without the cache there
  3. Each wrong-hit case misses in the second clone: the macro used as a string, only in a `#pragma`, as `"-I" ROOT`, as a wide string, as `sizeof(ROOT)`; `-g3`; `-grecord-command-line`; PCH; `-Wp,-D`; `rewrite_includes_only` mode with a used macro; `-fmodule-file`
  4. A two-worktree build of a real CMake project reports the test-compile hits in the second worktree before and after the change
  5. `tests/sccache.rs` and `tests/cpp.rs` pass
**Plans**: 3/3 plans complete

Plans:
- [x] 08.1-01-PLAN.md - Rule K in the fork with its guards, tests first, measurement and docs
- [x] 08.1-02-PLAN.md - Opt-in path swap P (padded, with a check compile), tests first, measurement and docs (removed 2026-12-23)
- [x] 08.1-03-PLAN.md - Make the opt-in path swap safer: guard on the text, `-O0` only, three check spellings, adversarial suite (removed 2026-12-23)

### Phase 9: ccache Storage Helper
**Goal**: A user of ccache 4.13 or later points ccache at slicecache with one setup command; ccache entries go to the same store with ccache compression off, and other folders and peers get them from the cache.
**Depends on**: Phase 8 (the CMEAS script; the setup of Phase 7 gets a ccache option)
**Requirements**: CCH-01, CCH-02, CCH-03, CCH-04, CCH-05
**Success Criteria** (what must be TRUE):
  1. A written decision, based on runs of real ccache 4.14, states which `remote_storage` URL to use (the `crsh:` URL or a helper binary), what ccache does after an `err` or a timeout, whether a `put` replaces an existing entry, and which process hosts the store when only ccache runs
  2. Tests with no ccache binary show that slicecache answers the greeting and `get`, `put`, `remove`, `stop`, `info` and `exists` as the spec of the ccache storage helper says; keys longer than 255 bytes and entries over the size limit are refused
  3. The helper reads and writes entries through the process that owns the store lease, and never opens the store itself
  4. After an install from `install.sh` or a release package, `slicecache setup --ccache` configures ccache to use slicecache with `compression = false`
  5. With ccache, a C/C++ project gets hits from a second folder and from a peer, and the CMEAS script reports them
**Plans**: 6/6 plans complete

Plans:
- [x] 09-01-PLAN.md - Tracer: a ccache compile gets a remote hit through the helper, the owner's CRSH socket and the store (crate `slicecache-crsh`, helper program, CRSH socket in the sccache server and the daemon)
- [x] 09-02-PLAN.md - The storage helper protocol v1 in full, tests first with no ccache: codec, server, client, all operations and limits
- [x] 09-03-PLAN.md - Helper policy and life: deadlines below the ccache timeout, fault memory, start of the store owner, bind first, idle exit, stop, info, log
- [x] 09-04-PLAN.md - `slicecache setup --ccache`: guarded env-file lines, refusals, install of the helper, release package, `--off`
- [x] 09-05-PLAN.md - Real-ccache regression tests, the ccache 4.13 floor, ccache in CI, `install.sh --ccache` in the release workflow
- [x] 09-06-PLAN.md - CMEAS ccache arm: second folder and peer hits for abseil, and the report section (waits for 08-02 and 08-03)

**Notes**: The spike (CCH-01) is the first plan. Its written decision comes before the protocol code is committed, because the URL and the fault behavior of ccache change the protocol and the setup text. Open questions for the spike: who starts the store owner when only ccache runs; `crsh:` or `helper=`; `err` or `noop` for a fault; which capabilities the greeting lists.

### Phase 10: Faults and Documentation
**Goal**: On both C/C++ paths, a slicecache fault never breaks a build, and a user can read how to set up C/C++ caching and what its limits are.
**Depends on**: Phase 9 (both paths exist)
**Requirements**: CFLT-01, CFLT-02
**Success Criteria** (what must be TRUE):
  1. On the sccache path and on the ccache path, a stopped, slow or full slicecache makes the compile a miss: the build ends with success and gives correct objects
  2. With a slow slicecache, a `get` from ccache gives up before the 10 s data timeout of ccache
  3. The documentation tells how to use the C/C++ launcher and ccache, says that objects and debug info hold paths relative to the project root, says that all peers need the same toolchain, and gives the limits (graphical IDEs that do not read the shell profile, existing build trees)
**Plans**: 3/3 plans complete (10-01 and 10-02 now, in parallel; 10-03 after Phase 9)

Plans:
- [x] 10-01-PLAN.md - sccache-path fault matrix (stopped, slow, full) for C/C++, tests first
- [x] 10-02-PLAN.md - docs/cpp.md and README: launcher setup, paths, toolchain, limits, faults
- [x] 10-03-PLAN.md - after Phase 9: ccache-path fault matrix (get and put before the 10 s timeout), ccache docs, fault texts checked against the tests

## Progress

**Execution Order:**
Phases execute in numeric order: 6 → 7 → 8 → 8.1 → 9 → 10

| Phase | Milestone | Plans Complete | Status | Completed |
|-------|-----------|----------------|--------|-----------|
| 6. C/C++ Through the Linked sccache | v1.1 | 3/3 | Complete    | 2026-12-21 |
| 7. C/C++ Launcher Setup | v1.1 | 2/2 | Complete    | 2026-12-21 |
| 8. Real CMake Project Measurement | v1.1 | 3/3 | Complete    | 2026-12-23 |
| 8.1. C/C++ Path Defines Across Folders | v1.1 | 3/3 | Complete    | 2026-12-23 |
| 9. ccache Storage Helper | v1.1 | 6/6 | Complete    | 2026-12-23 |
| 10. Faults and Documentation | v1.1 | 3/3 | Complete    | 2026-12-23 |
