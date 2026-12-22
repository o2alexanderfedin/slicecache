# C/C++ through slicecache: real CMake projects

abseil-cpp with Apple clang on macOS: every warm build and the build in a second folder got all 439 compiles from the cache, and used 4.5 times less CPU than a build with no cache. The store keeps the plain entries in 0.23 of their size, but for one build a cache that keeps each object file once with zstd level 1 is about 15% smaller; chunk dedup only pays across versions (after 4 commits: 0.97).

## abseil-cpp on macOS (Apple clang)

| Build | C/C++ hits of 439 | CPU (s) | Wall (s) |
|---|---|---|---|
| No cache | - | 1567 | 90 |
| Cold (empty store) | 1 | 1726 | 134 |
| Warm, 3 runs | 439, 439, 439 | 335, 356, 352 | 27, 17, 18 |
| Second folder (git worktree) | 439 | 365 | 16 |
| Series c2 (an import of CCTZ: 2 files, 1 of them in the build) | 438 | 350 | 17 |
| Series c3 (a change in `absl/strings/cord.h`) | 377 | 804 | 51 |
| Series c4 (comments in `str_split.h`) | 439 | 361 | 16 |

The v1.0 figures for Rust (SliceFS through the same `sccache`), for comparison:

| | abseil, C++ (this run) | SliceFS, Rust (v1.0) |
|---|---|---|
| Warm build | 439 of 439 | 334 of 334 |
| Second folder | 439 of 439 (100%) | 529 of 564 (94%) |
| Disk of the store against plain entry bytes, one build | 0.23 | 0.19 (Phase 5 fill) |
| Bytes from a peer | measured in plan 08-03 | 17% |

The older v1.0 figure 0.30 has another denominator (sccache entries as written, zstd inside zip, for an aged cache of many builds), so it is not compared here.

Full table from `scripts/measure/cmake-report.py` (raw rows: `cmake-front/abseil-macos.jsonl`):

| Step | Commit | Rep | N | C/C++ hits | Misses | Not cacheable | Hit rate | disk/entry | baseline zstd/disk | Disk added (MiB) | Wall (s) | CPU (s) | of it server (s) | Load | Valid |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| cold | c1 | 1 | 439 | 1 | 438 | 0 | 0.2% | 0.225 | 0.841 | - | 134.1 | 1725.9 | 1586.8 | 40.9 | yes |
| warm | c1 | 1 | 439 | 439 | 0 | 0 | 100.0% | 0.225 | 0.841 | - | 27.4 | 334.6 | 184.6 | 64.0 | yes |
| warm | c1 | 2 | 439 | 439 | 0 | 0 | 100.0% | 0.225 | 0.841 | - | 17.3 | 355.8 | 200.3 | 106.6 | yes |
| warm | c1 | 3 | 439 | 439 | 0 | 0 | 100.0% | 0.225 | 0.841 | - | 17.7 | 352.3 | 201.6 | 132.8 | yes |
| folder | c1 | 1 | 439 | 439 | 0 | 0 | 100.0% | 0.225 | 0.841 | - | 15.9 | 365.2 | 205.5 | 70.3 | yes |
| series | c2 | 1 | 439 | 438 | 1 | 0 | 99.8% | 0.225 | 0.841 | 0.2 | 16.6 | 349.5 | 199.6 | 83.6 | yes |
| series | c3 | 1 | 439 | 377 | 62 | 0 | 85.9% | 0.177 | 0.974 | 21.6 | 51.5 | 803.8 | 655.3 | 87.9 | yes |
| series | c4 | 1 | 439 | 439 | 0 | 0 | 100.0% | 0.177 | 0.974 | 0.0 | 16.2 | 360.7 | 206.4 | 111.8 | yes |
| nocache | c1 | 1 | 439 | - | - | - | - | - | - | - | 89.8 | 1567.1 | 0.0 | 167.6 | yes |

### Hits and non-cacheable compiles

- N is the number of C and C++ entries in `compile_commands.json`: 439 (abseil with its tests, and googletest).
- **Non-cacheable compiles: 0** in every build. sccache's `not_cached` map was empty in all rows.
- Cold: 1 hit. A few compiles in abseil have the same key (the same source and flags in two targets), so the store has 435 entries for 439 compiles.
- Warm: 439 of 439 in each of the 3 runs.
- Second folder: 439 of 439. The worktree lies inside the first folder (`<root>/.claude/worktrees/m2`). The path gate found no object of the second folder with a path of the first folder, and a second `ninja -n` had no compile step. abseil has no path of the build folder in a `-D` string, so no compile stays per folder (the `tiny` self-test covers that case: there exactly that one compile misses).
- Series: c2 imports CCTZ (2 files; only `time_zone_info.cc` is in this build: 1 miss), c3 changes `absl/strings/cord.h`, which many sources include (62 misses), and c4 changes only comments, which the preprocessor removes (439 hits).
- ctest on the builds from the cache: 359 of 359 tests passed on the third warm build and on the second folder, the same as on the build with no cache (359 of 359).

### Disk use

slicecache stores sccache entries as plain bytes, so `entry_bytes` is the size of the entries with no dedup and no zstd. The baseline is a cache with no chunks: it keeps each distinct object file once (BLAKE3 over the whole file) and compresses it with zstd level 1 (`slicecache-measure baseline`, cumulative over the builds).

| After | Entries | Plain entry bytes (MiB) | Store disk bytes (MiB) | disk/entry | Baseline: distinct files | Baseline zstd-1 (MiB) | baseline/disk |
|---|---|---|---|---|---|---|---|
| Cold (c1) | 435 | 719.2 | 162.1 | 0.225 | 435 | 136.3 | 0.841 |
| Series c2 | 436 | 720.1 | 162.3 | 0.225 | 436 | 136.5 | 0.841 |
| Series c3 | 498 | 1,037.7 | 183.9 | 0.177 | 472 | 179.2 | 0.974 |
| Series c4 | 498 | 1,037.7 | 183.9 | 0.177 | 472 | 179.2 | 0.974 |

- One build: the store uses 0.225 of the plain entry bytes. The baseline is smaller still: 136.3 MiB against 162.1 MiB. In one build the objects have few equal chunks, and zstd over a whole file packs better than zstd over chunks of about 8 KiB. **Within one build, chunk dedup gives nothing against per-file zstd; the store is about 15 to 19% larger** (the baseline counts only the object files; see Limits).
- A new version: c3 recompiled 62 objects (62 new entries), but only 36 of them were new files; the other 26 had the bytes of an object that the baseline already had (a new key, the same object). The store added 21.6 MiB; the baseline added 42.7 MiB. **For a commit that changes a header, chunk dedup halved the bytes that the commit added.** The gap closes from 0.84 to 0.97 after 4 commits.
- No eviction and no refusal in any row (`SLICECACHE_MAX_STORE_BYTES` was 200 GiB).

### Time

CPU time is the main figure: other work ran on the Mac, and the load average went from 41 to 168 between builds, so wall times vary (the first run of this matrix gave cold 85 s and no cache 85 s). CPU time counts the build command and the sccache server, which runs the compiles; the server starts fresh for each build.

- A cold build costs 10% more CPU than a build with no cache (1726 s against 1567 s): the preprocessor runs once more for each key, and the store writes each entry.
- A warm build costs 335 to 356 s of CPU, 4.5 times less than no cache. About 200 s of it is in the server: each hit still runs the preprocessor (sccache has no direct mode on this path), and reads the entry from the store. The rest is the build command: 439 sccache client calls and 246 links of test programs, which are not cached.
- The second folder costs as much as a warm build (365 s).
- c3, with 62 misses, costs 804 s.

### What this says for Phase 9 (the ccache path)

For C/C++ objects, chunk dedup does not make the store smaller than a plain per-file zstd cache for one build (0.84). It pays only across versions: a commit that changes a header added half the bytes, and the gap closed to 0.97 after 4 commits. The Rust figure is similar in kind (one build: 0.19 of plain entry bytes). So the case for Phase 9 rests on sharing (peers, no cache service) and on long series of versions, not on the disk use of one build. clang2rust (plan 08-02) has more compiles with debug info and a series of 4 real commits; its numbers decide this better than abseil.

## clang2rust on macOS

Measured in plan 08-02.

## Linux (GCC)

Measured in plan 08-03.

## Two machines

Measured in plan 08-03.

## Method

- Date: 2026-12-22. macOS 26.2, Intel Xeon W-3245 (32 threads), 192 GiB. Other agents and builds ran on the Mac at the same time (load 41 to 168).
- Compiler: Apple clang 21.0.0 (clang-2100.1.1.101). CMake 4.4.4, Ninja 1.13.2.
- abseil-cpp: series c1 to c4 are the 4 newest first-parent commits of `master` that change `absl/`, up to the pin `c74b5eef58a62c50fff819c69773e93ef9afd356`: c1 `0421b82f`, c2 `bc9af6a2`, c3 `433d5478`, c4 `c74b5eef`. googletest `v1.18.0` (the version of abseil's CI; `v1.15.2` does not compile the current `absl::optional_ref` tests).
- Configure: `-G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_CXX_STANDARD=17 -DBUILD_TESTING=ON -DABSL_BUILD_TESTING=ON -DABSL_USE_GOOGLETEST_HEAD=OFF -DABSL_LOCAL_GOOGLETEST_DIR=<WORK>/googletest -DCMAKE_EXPORT_COMPILE_COMMANDS=ON`, and the launcher named for C and C++: the linked `sccache` of slicecache, or `/usr/bin/env` for the build with no cache.
- slicecache: the `sccache` and `slicecache` programs built with `cargo build --release` from the commit in each row (`a986c19`; the product code is the same as `develop` at `e8f4e9a`, with the Phase 6 and 7 review fixes and the fix for put errors under load).
- Command: `WORK=<folder> PROJECT=abseil ABSEIL_COMMIT=c74b5eef scripts/measure/cmake-front.sh count cold warm folder series nocache`, then `python3 -I scripts/measure/cmake-report.py <WORK>/runs.jsonl`.
- Isolation: the store, socket, config, sccache folder and logs are in `WORK`; the script removes every inherited `SCCACHE_*`, `CCACHE_*` and `SLICECACHE_*` variable and the CMake launcher variables, sets `RUSTC_WRAPPER=` (empty) and has no group key and no mDNS. Each row checks that the server's cache location is the store in `WORK`. Port 4226 is never used.
- Steps: cold = empty store, fresh configure, build. Warm = `cmake --build <b> --target clean`, build (3 times). Second folder = `git worktree add` inside the first folder at c1, configure, build, the path gate and `ninja -n`. Series = checkout, clean, build, in the first folder. sccache stats start from zero after each configure.
- Self-test: `PROJECT=tiny` makes a small git project (4 sources, one with `__FILE__`, one with a path of the build folder in a `-D` string) and runs all steps in about a minute. It ran before this matrix with the same programs.

## Limits

- Debug builds only, one machine, no network.
- Wall times are rough: other work used the Mac at the same time. CPU time is less sensitive to that, but not free of it (cache effects, turbo clock).
- The baseline counts apparent file sizes; the store counts allocated disk space of its chunk files. The difference is small here (the store packs chunks into about 370 files).
- An sccache entry holds the object file and the dependency file of the compile (`-MD`), the baseline counts only the object files. In abseil the entries are 4.9% larger than the distinct objects (719.2 against 683.8 MiB); in a sample of 16 compiles the dependency files were 6.7% of object plus dependency bytes. So the baseline is a few percent too small, and baseline/disk is a few points too low (with the dependency files, 0.84 would be about 0.86 to 0.88). The direction of the result does not change.
- 4 commits are a short series. Longer series, and many builds of an aged cache, are not measured here.
