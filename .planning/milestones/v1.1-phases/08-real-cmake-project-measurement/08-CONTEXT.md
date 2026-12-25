# Phase 8: Real CMake Project Measurement - Context

**Gathered:** 2026-12-21 (smart discuss, autonomous: no owner in the loop)
**Status:** Ready for execution (D-27, D-28 and D-29 accepted by default 2026-12-22, owner may override)

<domain>
## Phase Boundary

One script measures real CMake projects through the linked `sccache` of slicecache: cold, warm, a second folder, and a series of 3 or more commits. It reports the hit rate, the reasons for non-cacheable compiles, the disk use against plain entries, and the time (CMEAS-01). The same measurement between two machines reports the bytes that the second machine received from its peer (CMEAS-02). It runs on macOS with Apple clang and on Linux with GCC, and the report gives both (CMEAS-03).

Two projects:
- **abseil-cpp**: the requirement project. It is the data point for Apple clang (macOS) and for GCC (Linux), and for the two-machine run.
- **clang2rust** (`~/projects/clang2rust`, the owner's project, private, read-only for us): the measurement that the owner cares about most. Its C++ part needs LLVM 22 clang with libc++, so it is never the Apple clang or GCC data point.

The result tells how much the ccache path (Phase 9) is worth. If C/C++ entries give little chunk dedup, the report says so before Phase 9 starts.

Not in this phase: code changes to slicecache or the fork (a finding becomes a todo or a later phase), the ccache helper (Phase 9; the ccache arm here is only stock ccache as a reference), the fault run (Phase 10, CFLT-01), direct mode (CPP-06), CUDA (deferred), network shaping.

</domain>

<decisions>
## Implementation Decisions

### Owner decisions that bind this phase (2026-12-21, not re-asked)
- **D-01:** Order is 6+7 -> release 0.4.0 -> 8 -> 10 (sccache part) -> 9. Phase 8 is also measured on clang2rust. The abseil macOS matrix takes minutes, so it runs first as the tracer project (plan 08-01); clang2rust on macOS follows directly (08-02), before the Linux and peer runs (08-03).
- **D-02:** The two machines are the OrbStack machines `slicecache-a` and `slicecache-b` only. The scripts refuse every other machine name (`lpm-ci-runner` and `lpm-ci-runner-2` run on the same host).
- **D-03:** `~/projects/clang2rust` is read-only. Nothing is built, configured or written in it. The measurement uses `git clone --no-hardlinks ~/projects/clang2rust <WORK>/...`. This is required, not only polite: each configure of clang2rust writes the `compile_commands.json` link into `<source>/..`, so a configure with `-S ~/projects/clang2rust/cpp` writes into the owner's repo.
- **D-04:** Debug paths are relative and shared (Phase 6 rule: project root as basedir, `-ffile-prefix-map` for both spellings). A worktree is another machine (D-09 of v1.0).

### Script shape
- **D-05:** One script `scripts/measure/cmake-front.sh` runs every single-machine step on macOS and on Linux (bash 3.2 compatible, BSD and GNU tools), with a project profile (`PROJECT=tiny|abseil|clang2rust`) and a step list (`count cold warm folder series nocache ccache-ref`). Each step appends one JSON line per build to `$WORK/runs.jsonl`. A second script `scripts/measure/cmake-peer.sh` runs on the Mac and drives `cmake-front.sh` inside `slicecache-a` and `slicecache-b` through `orb -m` (the Phase 5 `all.sh` pattern). A small stdlib-only `scripts/measure/cmake-report.py` (run with `python3 -I`) turns the JSONL rows into the Markdown tables.
- **D-06:** The script reuses the guards of `scripts/measure/lib.sh` (`phys_any`, `path_within`, the data-root rules: not `/`, not `$HOME`, not in the repo) and the `settle()` idea of `share-across-folders.sh` (wait until `puts` stays the same for 5 s before reading the store). `rm -rf` runs only under `$WORK`. `WORK` defaults to `~/slicecache-measure/cmake/<project>`.
- **D-07:** A profile `tiny` generates a small CMake project (a `git init` tree with 3 or 4 C and C++ sources, one with `__FILE__`) so the script has a self-test that runs in about a minute. Each `<verify>` uses it; the long runs are background jobs whose evidence is the committed JSONL and report.

### Isolation (the measurement never touches the owner's caches)
- **D-08:** Each run has its own store, config, socket and sccache folder in `$WORK`: `SLICECACHE_STORE`, `SLICECACHE_SOCKET`, `SLICECACHE_CONFIG` (own file; no group key unless the peer step), `SCCACHE_DIR`, `SCCACHE_CONF` (a file that does not exist), `SCCACHE_IDLE_TIMEOUT=0`, `SLICECACHE_MDNS=false` outside the peer step. The script unsets every other `SCCACHE_*`, `SLICECACHE_PROJECT_ROOT`, `SLICECACHE_GROUP_KEY`, `SLICECACHE_PEERS`, every `CCACHE_*`, and `CMAKE_C_COMPILER_LAUNCHER`/`CMAKE_CXX_COMPILER_LAUNCHER` of the environment (the owner may have sourced `env.sh` of Phase 7).
- **D-09:** Each arm passes an explicit launcher at configure: `-DCMAKE_C_COMPILER_LAUNCHER=<linked sccache> -DCMAKE_CXX_COMPILER_LAUNCHER=<linked sccache>`. An empty launcher is never used: clang2rust's `CMakeLists.txt` then falls back to `ccache`, which is the owner's 60 GB cache. The no-cache arm uses `/usr/bin/env` as the launcher. The ccache reference arm uses `ccache` with `CCACHE_DIR` and `CCACHE_CONFIGPATH` in `$WORK`.
- **D-10:** `RUSTC_WRAPPER=` (empty) for every build. clang2rust builds its Rust part through Corrosion, and `~/.cargo/config.toml` sets `rustc-wrapper` to the owner's live slicecache `sccache`. The Rust part is not cached in the measurement; the report counts only C/C++ compiles and says that wall time includes the Rust part.
- **D-11:** `SLICECACHE_MAX_STORE_BYTES` is set high (200 GiB on macOS; on Linux what the free space allows) and each row records `evicted` and `refused`; a row with either above 0 is marked invalid. The default limit is 10 GiB, and one clang2rust Debug build has about 19 GB of objects, so the default would evict during the measurement. The report states this as a finding for the owner (the default is too small for clang2rust).
- **D-12:** Disk guard: the script refuses a step when the free space of the volume of `$WORK` is below a limit (default 80 GiB for clang2rust, 20 GiB for abseil), and deletes each build folder when its step is done. The OrbStack machines keep their disk inside the Mac's disk, so Linux runs use the same free space as the Mac.

### What a row counts (definitions)
- **D-13:** N is the number of C and C++ entries in the `compile_commands.json` of the build folder (`CMAKE_EXPORT_COMPILE_COMMANDS=ON`). The hit rate of a build is `C/C++ cache hits / N`.
- **D-14:** Only the build step counts: the script runs `sccache --zero-stats` after the configure step (Phase 7 saw that CMake's compiler checks go through the launcher), then builds, then reads `sccache --show-stats --stats-format=json`. Non-cacheable reasons come from its `not_cached` map and are printed next to the hit rate.
- **D-15:** Disk use against plain entries is `disk_bytes / entry_bytes` of `slicecache stats --json` after `settle()`. slicecache stores sccache entries as plain (uncompressed) bytes (`plain_entries() == true`), so `entry_bytes` is what the entries are without dedup or zstd. Each series row also records the disk bytes that the commit added. This ratio mixes zstd and chunk dedup, and the Phase 9 verdict needs dedup alone, so each row also has a **baseline**: a new subcommand `slicecache-measure baseline --state <file> <build folder>` (existing crate, existing `zstd` and `blake3` dependencies, no product code) counts the object files of the build, drops whole-file duplicates by BLAKE3 over all builds so far, and sums their zstd level 1 sizes, cumulative over the series. The chunk-dedup gain is `baseline_zstd_bytes / disk_bytes`. The comparable Rust figure is the Phase 5 `a-fill` row: 271,589,376 / 1,417,136,747 = 0.19 of plain entry bytes (one build). The v1.0 figure 0.30 is NOT comparable: its denominator is sccache entries as written (zstd inside zip), and it is for an aged cache of many builds.
- **D-16:** Time is wall time and CPU time (`/usr/bin/time -p`, user + sys) of the build step, with the load average at the end. Timing rows are taken only after a warm build of that folder has hits equal to N minus the non-cacheable compiles (the hit-count gate before timing). Warm builds run 3 times for abseil and 2 times for clang2rust; cold builds run once (they are expensive).
- **D-17:** Peer bytes are the `bytes_received` of machine B against its `bytes_served_peers` (entry bytes that came from the peer), with `bad_chunks == 0` and B's hits against N. Dedup and zstd are not separated (same as Phase 5).

### Steps
- **D-18:** Cold: empty store, fresh configure, build. Warm: the same folder, `cmake --build <b> --target clean`, build (configure kept). Second folder: `git worktree add` from the measurement clone (the owner's real case; it also tests the root rule for a `.git` file), at the same commit, fresh configure, build. A gate checks that no object of the second folder holds either spelling of the first folder's root (byte search, as Phase 6), and that a second `ninja -n` has no compile step. The worktree lies inside the first folder (`<first root>/.claude/worktrees/m2`, the owner's layout), so its own path starts with the first root: a match that continues with the worktree's own suffix is the worktree's own path (for example a compile kept per folder) and does not count. The `tiny` profile has one source that uses a `-D` string with a path in the build folder, so the self-test covers this case.
- **D-19:** Series: 4 commits in order (cold first, then 3 more), each a clean build in the first folder after `git checkout`. The commits must change C/C++ sources: for clang2rust, the 4 newest first-parent commits of `develop` that change `cpp/src` (from `git log --first-parent develop -- cpp/src`), oldest first; for abseil, 4 consecutive first-parent commits of `master` that change `absl/`, ending at a pinned commit recorded in the report. The newest clang2rust commits are docs and merges, so a series without the path filter would show 100% hits and prove nothing.
- **D-20:** abseil config: `-G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_CXX_STANDARD=17 -DBUILD_TESTING=ON -DABSL_BUILD_TESTING=ON -DABSL_USE_GOOGLETEST_HEAD=OFF -DABSL_LOCAL_GOOGLETEST_DIR=<WORK>/googletest` (googletest pinned to tag `v1.15.2`, cloned once). Gate on a build from the cache: `ctest -j<cores> --timeout 300` passes (tests that fail on the no-cache build too are listed, not counted).
- **D-21:** clang2rust config (macOS): the owner's configuration: `-S <clone>/cpp -B <clone>/cpp/build -G Ninja -DCMAKE_BUILD_TYPE=Debug`, `CC`/`CXX` = `~/.local/opt/llvm-22.1.4/bin/clang`/`clang++`, `Clang_DIR`/`LLVM_DIR` from the same prefix, tests on (`CPP2RUST_BUILD_TESTS=ON`). Tests are about 79% of the compile time in the owner's ninja log (759 of 1169 compile entries). Gate on a build from the cache: the `cpp2rust` program runs `--help` with exit 0; the full ctest suite is not run (too long; the owner's rails cover it).
- **D-22:** clang2rust reference arm (macOS only): stock ccache 4.14 with a sandboxed `CCACHE_DIR` and a `CCACHE_CONFIGPATH` file that is a copy of the owner's whole `ccache.conf` (today: `base_dir`, `hash_dir = false`, `max_size`, `sloppiness = include_file_ctime, include_file_mtime, time_macros`) with only `base_dir` changed to the clone root and `max_size` to 100G; compression and direct mode stay at their defaults. Steps cold, warm (2x), worktree. This is the number that decides if the owner switches: our path has no direct mode, so each hit runs the preprocessor of the LLVM headers.
- **D-23:** No-cache arm: abseil only (cold with launcher `/usr/bin/env`), on macOS and Linux. For clang2rust the cold ccache build stands in as the "today" baseline (another 48 min cold build gives nothing new).

### Platforms
- **D-24:** macOS runs: abseil with Apple clang (the CMEAS-03 macOS data point), all single-machine steps plus no-cache; clang2rust with LLVM 22.1.4, all single-machine steps plus the ccache reference.
- **D-25:** Linux runs (`slicecache-a`, `slicecache-b`; Ubuntu 24.04, 8 cores, 15 GB each, x86_64): first `cargo test -p slicecache --test cpp` with `SLICECACHE_TEST_REQUIRE_TOOLS=ninja` on `slicecache-a`. This closes the open Phase 6 item (GCC never executed) and gates the Linux runs: a red test stops the Linux measurement and becomes a bug, not a number. Then abseil with GCC 13.3 (Ubuntu default) on A, all single-machine steps plus no-cache; then the peer run.
- **D-30:** Preflight before each long run: the `tiny` steps `cold folder` with the same binaries. A stale `target/release/sccache` (from before Phase 6) would give wrong second-folder numbers with no error; the preflight catches it.
- **D-31:** The machines get the recorded SHA by `git fetch` from their `origin`, which is the Mac repo through the OrbStack mount (`~/work/slicecache` has `origin` = `/Users/alexanderfedin/projects/slicecache`), then `git submodule update --init` for the fork (its commits are pushed); nothing is pushed for the measurement.
- **D-32:** No check on port 4226 (the owner's own sccache may run there, and the v1.0 rule is that 4226 is never started, checked or stopped). Isolation is proved by `sccache --show-stats` naming the WORK store.
- **D-26:** Peer run: machine A fills its store with a cold build; machine B, with an empty store and the same group key, builds the same commit in a folder of another length (exercises the root rule across machines), 3 times, with B's store deleted before each run; plus B with no cache (1x) and B with a full local store (1x). Both machines print `gcc --version`, `cmake --version` and the package versions into the row; unequal toolchains give zero peer hits and invalidate the run. Binaries are built in `slicecache-a` from the same git SHA as the macOS runs and copied to B (Phase 5 pattern). The group key lives only in `$WORK` config files (mode 0600) and is never committed.

### Owner questions (accepted by default 2026-12-22, owner may override)
- **D-27 (accepted by default 2026-12-22, owner may override; the recommendation applies): clang2rust data in the public repo.** slicecache is a public GitHub repo; clang2rust is private with a commercial licence. A commit to slicecache is public for good (git history). **Recommendation:** the committed report and JSONL for clang2rust hold only aggregates: counts, byte totals, ratios, times, compiler version, commit labels `c1..c4`. File names, paths, commit SHAs and subjects, miss lists and logs stay in `$WORK` outside git, and the report says where they are on the Mac. — **Reversibility:** one-way (published git history).
- **D-28 (accepted by default 2026-12-22, owner may override; the recommendation applies): clang2rust on Linux.** clang2rust has never built on Linux (no CI), its configure needs clang with libc++ (`-fmodule-header` probe) and finds LLVM only up to `/usr/lib/llvm-21`, and Corrosion needs rust `nightly-2026-02-11` with `rustc-dev`. LLVM 22 for noble exists on apt.llvm.org (HTTP 200, checked 2026-12-21). **Recommendation:** after the abseil Linux runs, a probe of at most 90 minutes on `slicecache-a`: add the apt.llvm.org repository, install `clang-22 libc++-22-dev libc++abi-22-dev llvm-22-dev libclang-22-dev`, rustup `nightly-2026-02-11` with `rustc-dev`, configure with `-DCMAKE_PREFIX_PATH=/usr/lib/llvm-22 -DCPP2RUST_BUILD_TESTS=OFF`. If the configure passes and all objects of the `cpp2rust` target compile (the pass rule is "all objects compile", not a linked program: links are not cached, and a libc++/libstdc++ link fault would not void a peer number), install the same on B and run the peer step on clang2rust (src only). If not, record the reason and keep abseil as the only Linux project. — **Reversibility:** costly (third-party package source and several GB in the owner's VMs; several hours of machine time).
- **D-29 (accepted by default 2026-12-22, owner may override; the recommendation applies): Mac time.** The macOS clang2rust matrix with the ccache reference is about 4 to 5 hours of builds on the Mac that also runs other agents. **Recommendation:** run it in the background as soon as Phase 8 starts; record the load average in each row and keep CPU time as the main time figure, as v1.0 did. Pausing other work for cleaner timings is the owner's choice. — **Reversibility:** reversible (only time), listed because it uses the owner's machine.

### Decided autonomously
- [Script] Q: "One script or one per project?" → Selected: "One `cmake-front.sh` with profiles, plus a peer driver and a report renderer" — files in `scripts/measure`, easy to change.
- [Script] Q: "bash or Rust for the runner?" → Selected: "bash, like the v1.0 measurement scripts; python3 stdlib for JSON" — no new crate or dependency.
- [Script] Q: "How does `<verify>` run without hours of build?" → Selected: "A `tiny` generated project as self-test" — test aid only.
- [Isolation] Q: "Sandbox HOME, or only own variables?" → Selected: "Own variables, real HOME" — a sandbox HOME breaks rustup and the nightly that Corrosion needs; variables give the same isolation (the `share-across-folders.sh` pattern).
- [Isolation] Q: "Cache the Rust part of clang2rust too?" → Selected: "No, `RUSTC_WRAPPER=` empty" — keeps the C/C++ store numbers clean.
- [Counting] Q: "Which N?" → Selected: "C/C++ entries in compile_commands.json" — FEATURES run 0.
- [Counting] Q: "Count configure compiles?" → Selected: "No, zero the stats after configure" — Phase 7 finding.
- [Counting] Q: "Plain entries = what?" → Selected: "`entry_bytes` of slicecache (plain, uncompressed entries), plus a per-file zstd baseline with whole-file dedup (D-15) to split zstd from chunk dedup, plus the ccache reference cache size for clang2rust" — a column can be added later.
- [Steps] Q: "Warm = what?" → Selected: "Clean target, same folder, configure kept" — FEATURES run 2.
- [Steps] Q: "Second folder = clone or worktree?" → Selected: "Worktree of the measurement clone" — the owner's case for clang2rust; for abseil the same, so both use one code path.
- [Steps] Q: "Version series = LTS tags or consecutive commits?" → Selected: "Consecutive first-parent commits that change C/C++ sources" — the daily case; LTS tags are months apart.
- [Steps] Q: "Build type?" → Selected: "Debug for both projects" — the owner's clang2rust config; debug info is where the dedup hypothesis lives.
- [Platform] Q: "Which compiler on Linux for abseil?" → Selected: "GCC 13.3 of Ubuntu 24.04" — CMEAS-03; same package on both machines.
- [Platform] Q: "Network shaping in the peer run?" → Selected: "No, full speed of the virtual network only" — Phase 5 already measured shaping; can be added later.
- [Report] Q: "Where?" → Selected: "`docs/measurements/cmake-front.md`, raw abseil rows in `docs/measurements/cmake-front/`" — the v1.0 layout.
- [Phase 9] Q: "Who decides if Phase 9 is worth it?" → Selected: "The report gives the numbers and a recommendation; a short note goes into `09-CONTEXT.md`; the owner decides" — no gate in code.

### Claude's Discretion
- Exact names of functions and JSON fields in the scripts, the table layout of the report.
- How second-folder misses are split by folder (for clang2rust: `src` against `tests`), for example from the server debug log, if the log names the output; the split is reported as counts only.
- The pinned abseil commit and the googletest tag, if `v1.15.2` does not build with it.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Requirements and decisions
- `.planning/ROADMAP.md` (Phase 8 section) — goal, success criteria 1 to 3, note on Phase 9
- `.planning/REQUIREMENTS.md` — CMEAS-01, CMEAS-02, CMEAS-03
- `.planning/STATE.md` — owner decisions of 2026-12-21, Phase 5 machines, measurement-hygiene note under Roadmap concerns

### Research
- `.planning/research/FEATURES.md` "Definition of done: a measurement on a real CMake project" — runs 0 to 8, gates, proposed bars (second folder at least 90%, warm near all of N)
- `.planning/research/PITFALLS.md` — Pitfall 7 (non-cacheable reasons), 8 (compiler identity), 9 (time macros), 15 (big entries)
- `.planning/research/SUMMARY.md` — Phase A3 and Conflict 14 (C/C++ dedup is a hypothesis)

### Prior phases
- `.planning/phases/06-c-c-through-the-linked-sccache/06-CONTEXT.md` — root rule, `holds_basedir` per-folder rule for path text the map does not cover
- `.planning/phases/06-c-c-through-the-linked-sccache/06-VERIFICATION.md` — open item: Linux GCC never executed
- `.planning/phases/07-c-c-launcher-setup/07-01-SUMMARY.md` — configure compiles go through the launcher
- `.planning/milestones/v1.0-phases/05-two-machine-lan-spike/05-01-SUMMARY.md` and `scripts/` — two-machine pattern (`orb -m`, `fresh.sh`, `build.sh`, `runs.jsonl`)

### Code and scripts
- `scripts/measure/lib.sh` — guards to reuse
- `scripts/measure/share-across-folders.sh` — isolation variables, `settle()`, debug-log miss split
- `scripts/measure/sccache-front.sh` — build/time helpers
- `crates/slicecache-api/src/lib.rs` — `Stats` fields (`entry_bytes`, `disk_bytes`, `bytes_received`, `bytes_served_peers`, `bad_chunks`, `evicted`, `refused`)
- `crates/slicecache/src/config.rs` — `MAX_STORE_BYTES` default 10 GiB, `SLICECACHE_*` variables
- `third_party/sccache/src/server.rs` `ServerStats` — `cache_hits` per language, `not_cached` map; `--stats-format json`

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `scripts/measure/lib.sh`: path guards and data-root rules (bash 3.2, BSD tools).
- `share-across-folders.sh`: the variable set that isolates a measurement server, and `settle()`.
- Phase 5 `scripts/`: `orb -m <machine> bash <script>`, a JSONL row with `slicecache stats --json` before and after, B's store deleted and B waits for `"peers":1`.
- `target/release/sccache` and `target/release/slicecache`: the linked binaries to measure (built from a recorded SHA).

### Established Patterns
- Measurements commit their script and raw rows next to the report (`docs/measurements/<name>.md` and `<name>/`).
- Each report has a Method section (date, machine, load, commit) and a Limits section.
- The default sccache port 4226 is never started, checked or stopped.

### Integration Points
- None in product code. The scripts call `sccache --zero-stats`, `--show-stats --stats-format=json`, `--stop-server`, and `slicecache stats --json`.

### Facts found during this discussion (2026-12-21)
- clang2rust: `cpp/CMakeLists.txt` uses `ccache` as launcher only when `CMAKE_CXX_COMPILER_LAUNCHER` is not set (empty counts as not set); `ClangPathHints.cmake` refuses AppleClang on macOS; `BuildHeaderBmis.cmake` needs clang with `-stdlib=libc++`; Corrosion and rust `nightly-2026-02-11` are always needed; googletest `v1.15.2` is fetched at configure; the owner's build uses `~/.local/opt/llvm-22.1.4` and Ninja, Debug.
- In the owner's worktree build: 1169 compile entries (759 tests, 410 src), all with `-g`; about 19 GB of `.o` files; ninja log sum of compile times 9,353 s, of which tests 7,360 s.
- Test compiles carry `-DCPP2RUST_TEST_SCRATCH_ROOT="<build folder>/test-scratch/..."`. Where a source uses this macro, the preprocessed text holds a path in the build folder, and the Phase 6 `holds_basedir` rule keeps that compile per folder. So a low second-folder hit rate on the tests is expected and is correct behavior; the report must show it as its own count, so it is not read as a fault of slicecache. The ccache reference likely misses the same compiles (ccache `base_dir` does not rewrite a path inside a `-D` string).
- Linux machines: Ubuntu 24.04, GCC 13.3, no cmake and no ninja yet (apt: cmake 3.28.3, ninja-build 1.11.1, g++-14 also available); Ubuntu archive has LLVM 20; apt.llvm.org has noble 21, 22, 23.
- Mac: 32 threads, 328 GiB free on the data volume (2026-12-21), CMake 4.4.4, ccache 4.14.3, `~/.cargo/config.toml` names the live slicecache `sccache` as rustc-wrapper.

</code_context>

<specifics>
## Specific Ideas

- The report opens with one table per project and platform: N, cold/warm/second-folder/series hits, non-cacheable count and top reasons, `disk_bytes/entry_bytes` after cold and after the series, time (wall and CPU), and next to it the v1.0 Rust figures (warm 334/334, second folder 529/564 = 94%, disk 0.19 of plain entry bytes from the Phase 5 fill, peer 17%), and the chunk-dedup gain against the baseline (D-15).
- For clang2rust the second-folder row is split: compiles kept per folder by the path-text rule against real misses.
- A "Phase 9 verdict" paragraph: the chunk-dedup ratio for C/C++ entries over the series, against Rust; if the ratio is weak, say so plainly.
- The default store limit (10 GiB) against one clang2rust build (about 19 GB of plain entries) goes into the report as a finding.

</specifics>

<deferred>
## Deferred Ideas

- Fault run (stop the daemon in the middle of a build): Phase 10 (CFLT-01).
- The ccache helper arm (runs 1 to 3 on the ccache path): Phase 9 (CCH-05) reuses `cmake-front.sh`.
- Stock sccache with its disk cache as a reference for abseil.
- Separate dedup from zstd in the peer bytes (a run with the decode step off).
- "Put, never hit" count (time macros, Pitfall 9).
- Network shaping (1 Gbit, 100 Mbit) in the peer run.
- llama.cpp as a second open project.
- Changing the default store limit, if the finding of D-11 holds: a product decision after the report.

</deferred>

---

*Phase: 08-real-cmake-project-measurement*
*Context gathered: 2026-12-21*
