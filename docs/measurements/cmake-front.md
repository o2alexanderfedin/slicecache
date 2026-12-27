# C/C++ through slicecache: real CMake projects

abseil-cpp with Apple clang on macOS: the warm build and the build in a second folder got all 439 compiles from the cache, and used 5.8 times (warm) and 4.9 times (second folder) less CPU than a build with no cache (4 jobs, nice 15). The store keeps the plain entries in 0.23 of their size, but for one build a cache that keeps each object file once with zstd level 1 is about 16% smaller; chunk dedup only pays across versions (after 4 commits: 0.97).

abseil-cpp with GCC 13.3 on Linux (an OrbStack machine): the same hits as on macOS in every step (439 of 439 warm and in a second folder, 0 not cacheable), and warm builds used 11 to 14 times less CPU than a build with no cache. The store is 0.205 of the plain entries, but 32% larger than a per-file zstd cache for one build (0.76), and the gap closes to 0.89 after 4 commits.

Two machines (Linux): machine B, with an empty store, got all 439 compiles of abseil from machine A, in a folder of another length (googletest at the same path on both), in each of 3 runs. It received 162 MiB over the network for 1,008 MiB of entries (0.16; the Rust figure of v1.0 is 0.17), with 0 bad chunks. A build from the peer took 61 s and 212 s of CPU, against 497 s and 1,973 s with no cache.

ccache with slicecache as its remote storage (Phase 9), abseil: a git worktree on macOS got all 439 compiles from the store, and machine B with an empty store got all 439 from machine A in each of 3 runs, with 0 bad chunks and 0 remote errors (see [ccache through slicecache](#ccache-through-slicecache)).

clang2rust (the owner's project, LLVM 22 clang) on macOS: warm builds and a worktree got all or all but 2 compiles from the cache, in slicecache and in stock ccache, with about the same CPU time in both. ccache's direct mode did not help, because the clang headers turn it off. The store kept one build in 11% less disk than ccache and than a per-file zstd cache.

## abseil-cpp on macOS (Apple clang)

These rows come from the C/C++ matrix of 2026-12-24, which ran each build with 4 jobs at nice 15: the Darwin rows of the arms `none` and `slicecache` in [matrix/cpp-abseil.jsonl](matrix/cpp-abseil.jsonl), `time_utc` 2026-12-24T07:33:01Z (no cache) to 07:56:09Z (second folder), slicecache at `61ea9d2`. The setup of the matrix is in [matrix/c-cpp.md](matrix/c-cpp.md). The series c2 to c4 ran on the night of 2026-12-25 (see [Series](#series-night-of-2026-12-25)).

| Build | C/C++ hits of 439 | CPU (s) | Wall (s) |
|---|---|---|---|
| No cache | - | 1584 | 419 |
| Cold (empty store) | 2 | 1790 | 563 |
| Warm | 439 | 273 | 57 |
| Second folder (git worktree) | 439 | 321 | 73 |

Superseded: the plan 08-01 rows of 2026-12-22 (`cmake-front/abseil-macos.jsonl`) ran before the rule of 4 jobs (ninja's default number of jobs, load 41 to 168), and are not used.

The v1.0 figures for Rust (SliceFS through the same `sccache`), for comparison:

| | abseil, C++ (this run) | SliceFS, Rust (v1.0) |
|---|---|---|
| Warm build | 439 of 439 | 334 of 334 |
| Second folder | 439 of 439 (100%) | 529 of 564 (94%) |
| Disk of the store against plain entry bytes, one build | 0.23 | 0.19 (Phase 5 fill) |
| Bytes from a peer against entry bytes | 0.16 (GCC on Linux, see [Two machines](#two-machines)) | 17% |

The older v1.0 figure 0.30 has another denominator (sccache entries as written, zstd inside zip, for an aged cache of many builds), so it is not compared here.

Full table from `scripts/measure/cmake-report.py` (the four rows above, from `matrix/cpp-abseil.jsonl`):

| Arm | Step | Commit | Rep | N | C/C++ hits | Misses | Not cacheable | Hit rate | Cache on disk (MiB) | disk/entry | baseline zstd/disk | Disk added (MiB) | Wall (s) | CPU (s) | of it server (s) | Jobs | Load before, after | Valid |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| none | nocache | c1 | 1 | 439 | - | - | - | - | - | - | - | - | 418.8 | 1584.3 | 0.0 | 4 | 22.7, 64.9 | yes |
| slicecache | cold | c1 | 1 | 439 | 2 | 437 | 0 | 0.5% | 162.9 | 0.227 | 0.836 | - | 563.0 | 1790.5 | 1656.6 | 4 | 28.9, 41.8 | yes |
| slicecache | warm | c1 | 1 | 439 | 439 | 0 | 0 | 100.0% | 162.9 | 0.227 | 0.836 | - | 56.9 | 273.3 | 144.0 | 4 | 37.6, 32.4 | yes |
| slicecache | folder | c1 | 1 | 439 | 439 | 0 | 0 | 100.0% | 162.9 | 0.227 | 0.836 | - | 72.8 | 321.4 | 181.3 | 4 | 27.9, 37.0 | yes |

### Hits and non-cacheable compiles

- N is the number of C and C++ entries in `compile_commands.json`: 439 (abseil with its tests, and googletest).
- **Non-cacheable compiles: 0** in every build. sccache's `not_cached` map was empty in all rows.
- Cold: 2 hits (the 08-01 run: 1; the night series: 2). A few compiles in abseil have the same key (the same source and flags in two targets), so the store has 435 entries for 439 compiles.
- Warm: 439 of 439.
- Second folder: 439 of 439. The second folder is a git worktree of the same commit at another path. The path gate found no object of the second folder with a path of the first folder, and a second `ninja -n` had no compile step. abseil has no path of the build folder in a `-D` string, so no compile stays per folder (the `tiny` self-test covers that case: there exactly that one compile misses).
- ctest on the builds from the cache: 359 of 359 tests passed on the warm build and on the second folder, the same as on the build with no cache (359 of 359).

### Disk use

slicecache stores sccache entries as plain bytes, so `entry_bytes` is the size of the entries with no dedup and no zstd. The baseline is a cache with no chunks: it keeps each distinct object file once (BLAKE3 over the whole file) and compresses it with zstd level 1 (`slicecache-measure baseline`, cumulative over the builds).

| After | Entries | Plain entry bytes (MiB) | Store disk bytes (MiB) | disk/entry | Baseline: distinct files | Baseline zstd-1 (MiB) | baseline/disk |
|---|---|---|---|---|---|---|---|
| Cold (c1) | 435 | 719.0 | 162.9 | 0.227 | 435 | 136.3 | 0.836 |

- One build: the store uses 0.227 of the plain entry bytes. The baseline is smaller still: 136.3 MiB against 162.9 MiB. In one build the objects have few equal chunks, and zstd over a whole file packs better than zstd over chunks of about 8 KiB. **Within one build, chunk dedup gives nothing against per-file zstd; the store is about 20% larger** (the baseline counts only the object files; see Limits).
- No eviction and no refusal in any row.

### Series (night of 2026-12-25)

These rows replace the series of plan 08-01. They ran on 2026-12-25 (`time_utc` 09:49:49Z to 09:56:09Z) with their own store, with 4 jobs at nice 15, slicecache at `2671d71`, the same abseil commits c1 to c4 as the matrix (pin `c74b5eef`). The load of the Mac was 9.4 to 23.4. Rows: the 4 rows with `"run": "night-mac"` in `cmake-front/abseil-macos.jsonl`. A first run of the same night took the newest abseil master by mistake (no pin) and is not used.

| Build | C/C++ hits of 439 | Entries | Plain entry bytes (MiB) | Store disk bytes (MiB) | disk/entry | Baseline: distinct files | Baseline zstd-1 (MiB) | baseline/disk | Wall (s) | CPU (s) |
|---|---|---|---|---|---|---|---|---|---|---|
| Cold c1 (start of the series) | 2 | 435 | 719.3 | 162.9 | 0.226 | 435 | 139.2 | 0.855 | 300.5 | 1,186 |
| c2 (an import of CCTZ: 2 files, 1 of them in the build) | 438 | 436 | 720.2 | 163.1 | 0.226 | 436 | 139.5 | 0.855 | 51.0 | 241 |
| c3 (a change in `absl/strings/cord.h`) | 377 | 498 | 1,037.9 | 184.8 | 0.178 | 472 | 182.1 | 0.986 | 226.3 | 503 |
| c4 (comments in `str_split.h`) | 439 | 498 | 1,037.9 | 184.8 | 0.178 | 472 | 182.1 | 0.986 | 38.4 | 202 |

- c2 imports CCTZ (only `time_zone_info.cc` is in this build: 1 miss), c3 changes `absl/strings/cord.h`, which many sources include (62 misses), and c4 changes only comments, which the preprocessor removes (439 hits). The hits are the same as in plan 08-01.
- A new version: c3 recompiled 62 objects (62 new entries), but only 36 of them were new files; the other 26 had the bytes of an object that the baseline already had (a new key, the same object). The store added 21.7 MiB; the baseline added 42.6 MiB. **For a commit that changes a header, chunk dedup halved the bytes that the commit added.** The gap closes from 0.86 to 0.99 after 4 commits.
- CPU: c2 and c4 cost 241 s and 202 s, about 5 to 6 times less than the cold build; c3, with 62 misses, cost 503 s.
- No eviction and no refusal in any row (`SLICECACHE_MAX_STORE_BYTES` was 200 GiB).

Superseded: the series of plan 08-01 (2026-12-22, the rows with no `run` field in `cmake-front/abseil-macos.jsonl`; ninja's default jobs, load 41 to 168) had the same hits, and 0.84 to 0.97 for baseline/disk.

### Time

CPU time is the main figure: another agent ran the Rust matrix on the Mac at the same time, and the load average was 23 to 65 during these builds, so wall times vary (the cold build took 563 s of wall time, the build with no cache 419 s). CPU time counts the build command and the sccache server, which runs the compiles; the server starts fresh for each build.

- A cold build costs 13% more CPU than a build with no cache (1790 s against 1584 s): the preprocessor runs once more for each key, and the store writes each entry.
- A warm build costs 273 s of CPU, 5.8 times less than no cache. 144 s of it is in the server: each hit still runs the preprocessor (sccache has no direct mode on this path), and reads the entry from the store. The rest is the build command: 439 sccache client calls and the links of the test programs, which are not cached.
- The second folder costs 321 s of CPU (181 s in the server), 4.9 times less than no cache.
- c3 of the series, with 62 misses, cost 503 s (c2: 241 s).

### What this says for Phase 9 (the ccache path)

For C/C++ objects, chunk dedup does not make the store smaller than a plain per-file zstd cache for one build (0.84). It pays only across versions: a commit that changes a header added half the bytes, and the gap closed to 0.99 after 4 commits. The Rust figure is similar in kind (one build: 0.19 of plain entry bytes). So for abseil, the case for Phase 9 rests on sharing (peers, no cache service) and on long series of versions, not on the disk use of one build.

clang2rust changes this: its objects are large (about 25 MiB of plain entry for each compile) and have many equal chunks, so the store is 11% smaller than a per-file zstd cache, and than ccache, for one build (baseline/disk 1.12), and the gap grows over the series (1.13). Its warm builds also show that ccache's direct mode gives no gain on a project that includes the clang headers. So on the owner's main project, the sccache path of slicecache is as fast as ccache on a hit, and uses less disk. For this project, the ccache path (Phase 9) gives no more speed on a hit than the sccache path, because ccache's direct mode is off; its value is for builds that already call ccache.

The ccache path is now measured on abseil, in a second folder and from a peer: see [ccache through slicecache](#ccache-through-slicecache).

## clang2rust on macOS

clang2rust is a private project of the owner. Its C++ part is built with LLVM 22.1.4 clang and libc++, so it is not an Apple clang data point. The rows hold only counts, sizes, ratios, times and the labels c1 to c4.

**Main results (the src part, 377 compiles, without the tests):**

- **Warm builds:** all 377 compiles came from the cache in both arms. slicecache and ccache used about the same CPU time: 714 and 742 s for slicecache, 668 and 847 s for ccache. That is 13 times less than a cold build (9,419 s).
- **ccache did not use its direct mode for most compiles:** only 32 of 377 hits were direct hits. The other 345 ran the preprocessor first, as each hit of slicecache does. In a sample of 10 compiles with the ccache log on, 9 had the line `Found #embed in` a clang header of LLVM 22 (`TokenKinds.def`, `Expr.h`, `Sema.h`), followed by `Disabling direct mode`. Most source files of the project include these headers. So for this project the missing direct mode of slicecache (CPP-06) costs nothing against ccache 4.14.
- **Worktree:** 375 of 377 hits in both arms. The 2 misses are compiles that the path-text rule keeps per folder: the code uses a `-D` value with a path of the build folder. 4 other compiles have such a value but do not use it, and rule K shares them.
- **Disk:** one build is 9,301 MiB of plain entries. The store keeps them in 1,719 MiB (0.185). This is 11% less than ccache (1,929 MiB) and 11% less than the per-file zstd baseline (1,927 MiB). Unlike abseil, chunk dedup pays already within one build.
- **Series:** the 3 newer commits changed few compiles (1, 1 and 2 misses). They added 0.7, 5.0 and 2.6 MiB to the store, against 1.0, 7.2 and 6.5 MiB to the baseline.

### Rows (the src part)

All builds ran with 4 jobs (`cmake --build -j 4`, `CARGO_BUILD_JOBS=4`) at nice 15, on a Mac that other agents and a long test run used at the same time. The load average before the builds was 17 to 25 (one build: 72), on 32 threads. Thus the times compare the arms under the same conditions; they are not absolute figures. CPU time is the main figure.

| Arm | Step | Commit | Rep | N | C/C++ hits | Misses | Not cacheable | Hit rate | Cache on disk (MiB) | disk/entry | baseline zstd/disk | Disk added (MiB) | Wall (s) | CPU (s) | of it server (s) | Jobs | Load before, after | Valid |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| slicecache | cold | c1 | 1 | 377 | 0 | 377 | 0 | 0.0% | 1,719.0 | 0.185 | 1.121 | - | 2844.3 | 9418.6 | 9120.9 | 4 | 17.8, 18.9 | yes |
| slicecache | warm | c1 | 1 | 377 | 377 | 0 | 0 | 100.0% | 1,719.1 | 0.185 | 1.121 | - | 154.5 | 714.1 | 423.3 | 4 | 18.4, 22.4 | yes |
| slicecache | warm | c1 | 2 | 377 | 377 | 0 | 0 | 100.0% | 1,719.1 | 0.185 | 1.121 | - | 160.4 | 741.8 | 423.8 | 4 | 22.9, 24.4 | yes |
| slicecache | folder | c1 | 1 | 377 | 375 | 2 | 0 | 99.5% | 1,721.6 | 0.184 | 1.127 | - | 180.4 | 822.0 | 499.6 | 4 | 17.2, 22.4 | yes |
| slicecache | series | c2 | 1 | 377 | 376 | 1 | 0 | 99.7% | 1,722.3 | 0.184 | 1.127 | 0.7 | 192.8 | 848.8 | 523.3 | 4 | 71.7, 25.1 | yes |
| slicecache | series | c3 | 1 | 377 | 376 | 1 | 0 | 99.7% | 1,727.3 | 0.184 | 1.128 | 5.0 | 220.9 | 830.8 | 509.5 | 4 | 22.9, 22.1 | yes |
| slicecache | series | c4 | 1 | 376 | 374 | 2 | 0 | 99.5% | 1,729.9 | 0.184 | 1.130 | 2.6 | 246.1 | 808.1 | 501.3 | 4 | 18.6, 19.9 | yes |
| ccache | cold | c1 | 1 | 377 | 0 | 377 | 0 | 0.0% | 1,935.5 | - | - | - | 3518.6 | 8983.4 | 0.0 | 4 | 16.7, 19.1 | yes |
| ccache | warm | c1 | 1 | 377 | 377 | 0 | 0 | 100.0% | 1,935.5 | - | - | - | 146.6 | 667.5 | 0.0 | 4 | 18.8, 18.8 | yes |
| ccache | warm | c1 | 2 | 377 | 377 | 0 | 0 | 100.0% | 1,935.5 | - | - | - | 193.9 | 847.4 | 0.0 | 4 | 18.8, 35.3 | yes |
| ccache | folder | c1 | 1 | 377 | 375 | 2 | 0 | 99.5% | 1,942.9 | - | - | - | 249.4 | 1062.1 | 0.0 | 4 | 24.9, 29.1 | yes |

- **CPU of the build command:** with slicecache, about 290 to 325 s of each build are outside the server (links, the Rust part, the launcher calls, ninja). ccache runs in the build command, so its rows have one figure.
- **Cold:** slicecache used 5% more CPU than ccache (9,419 s against 8,983 s). Wall times differ more (2,844 s against 3,519 s), but the load was not the same.
- **Worktree:** the slicecache worktree build ran with a debug log of its server (for the split of the misses), and still used less CPU than the ccache worktree build (822 s against 1,062 s).
- **Not cacheable:** 0 in all rows, in both arms.
- **Checks:** each build from the cache ran the main program with `--help` (exit 0). The path gate found no object of the worktree with a path of the first folder, in both arms. A second `ninja -n` had no compile step.

### Disk use (the src part)

| After | Entries | Entry bytes (MiB) | Disk bytes (MiB) | disk/entry | Baseline files (distinct) | Baseline raw (MiB) | Baseline zstd-1 (MiB) | baseline zstd/disk | Evicted | Refused |
|---|---|---|---|---|---|---|---|---|---|---|
| cold c1 #1 | 377 | 9,301.2 | 1,719.0 | 0.185 | 397 (396) | 9,256.3 | 1,927.3 | 1.121 | 0 | 0 |
| warm c1 #1 | 377 | 9,301.2 | 1,719.1 | 0.185 | 794 (396) | 9,256.3 | 1,927.3 | 1.121 | 0 | 0 |
| warm c1 #2 | 377 | 9,301.2 | 1,719.1 | 0.185 | 1191 (396) | 9,256.3 | 1,927.3 | 1.121 | 0 | 0 |
| folder c1 #1 | 379 | 9,337.0 | 1,721.6 | 0.184 | 1588 (416) | 9,319.8 | 1,940.2 | 1.127 | 0 | 0 |
| series c2 #1 | 380 | 9,341.5 | 1,722.3 | 0.184 | 1985 (417) | 9,324.2 | 1,941.2 | 1.127 | 0 | 0 |
| series c3 #1 | 381 | 9,376.3 | 1,727.3 | 0.184 | 2382 (418) | 9,358.7 | 1,948.4 | 1.128 | 0 | 0 |
| series c4 #1 | 383 | 9,413.0 | 1,729.9 | 0.184 | 2779 (420) | 9,394.9 | 1,954.9 | 1.130 | 0 | 0 |

ccache with its default compression (zstd) kept the same build in 1,929 MiB (its `cache_size_kibibyte`; `du` of its folder: 1,935 MiB). slicecache stores plain entries and compresses the chunks, so `disk/entry` is the result of chunk dedup and zstd together. The baseline is a cache with no chunks: each distinct object file once, zstd level 1 (`baseline zstd/disk` above 1 means that the store is smaller).

### The store limit

The store limit counts the disk bytes of the store, not the plain entry bytes. Its default is 25% of the space that the store can have, at least 10 GiB and at most 200 GiB. One build of the src part needs 1.7 GiB on disk (9.1 GiB of plain entries), so it fits the smallest default limit well. The measurement set the limit to 200 GiB, and no row had an eviction or a refused entry.

### With the tests

The tests (`C2R_TESTS=ON`) were measured on two nights. Each build used 8 jobs at nice 15 and LLVM 22.1.4, and each step ran once.

- **Night of 2026-12-26 (`"run": "night2"`, 6 rows, `time_utc` 09:41:54Z to 11:44:20Z):** the cold build and 2 warm builds of each arm: slicecache, then stock ccache 4.14.3. slicecache was at `c62425f`, with the N rule of `e307d6a`. c1 is the same commit as on the night before (the script took it from develop again). A configure-only `count` before the builds gave N = 1,141. The load of the Mac before the builds was 15.9 to 26.8 (32 threads). These rows supersede the cold and warm rows of the night before.
- **Night of 2026-12-25 (`"run": "night-mac"`, 9 rows, `time_utc` 11:02:01Z to 15:02:49Z):** the slicecache arm cold, warm, second folder and series c2 to c4, then ccache cold, warm and second folder, with slicecache at `2671d71`. The load before the builds was 11 to 39. Its cold and warm rows are superseded by the night2 rows. Its folder and series rows are still the current data.

The commits c1 to c4 are the 4 newest commits of develop that change `cpp/src` on the night of 2026-12-25, so they are not the commits of the src part above.

| Run | Arm | Step | Rep | N | Hits | Misses | Cache on disk (MiB) | Disk added (MiB) | Wall (s) | CPU (s) | of it server (s) | Valid |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| night2 | slicecache | cold c1 | 1 | 1,141 | 0 | 1,141 | 3,256 | - | 3,814 | 21,953 | 19,508 | yes |
| night2 | slicecache | warm c1 | 1 | 1,141 | 1,141 | 0 | 3,256 | - | 852 | 3,860 | 1,272 | yes |
| night2 | slicecache | warm c1 | 2 | 1,141 | 1,141 | 0 | 3,256 | - | 644 | 3,613 | 1,116 | yes |
| night2 | ccache | cold c1 | 1 | 1,141 | 14 | 1,127 | 3,745 | - | 4,452 | 25,458 | - | yes |
| night2 | ccache | warm c1 | 1 | 1,141 | 1,141 (306 direct) | 0 | 3,745 | - | 679 | 3,545 | - | yes |
| night2 | ccache | warm c1 | 2 | 1,141 | 1,141 (306 direct) | 0 | 3,745 | - | 607 | 3,543 | - | yes |
| night-mac | slicecache | folder c1 | 1 | 1,142 | 462 | 679 | 3,866 | 610 | 2,110 | 14,175 | 11,368 | no (N) |
| night-mac | slicecache | series c2 | 1 | 1,142 | 1,139 | 2 | 3,875 | 8.9 | 671 | 3,981 | 1,288 | no (N) |
| night-mac | slicecache | series c3 | 1 | 1,141 | 1,136 | 4 | 3,879 | 3.2 | 678 | 3,970 | 1,299 | no (N) |
| night-mac | slicecache | series c4 | 1 | 1,178 | 0 | 1,177 | 6,228 | 2,349 | 3,481 | 22,387 | 19,836 | no (N) |
| night-mac | ccache | folder c1 | 1 | 1,142 | 462 (35 direct) | 679 | 5,488 | 1,744 | 2,059 | 14,943 | - | no (N) |

- **Valid:** the 6 night2 rows are valid: N = 1,141, hits + misses = N, 0 cache errors, 0 failed compiles, no eviction and no refused entry. The night-mac rows have `valid: false` because their N was counted with the old rule, which was one too high. In each of them hits + misses = N - 1 (1,141 of 1,142, 1,140 of 1,141 at c3, 1,177 of 1,178 at c4). The entry that is not compiled is a test helper program whose target has `EXCLUDE_FROM_ALL`: CMake writes it to `compile_commands.json`, but `ninja` does not build it. So each night-mac row has a hit or a miss for every compile of its build; only its N is wrong. Since `e307d6a`, `cmake-front.sh` counts in N only the entries that the default build compiles.
- **Warm (4 builds, 2 per arm):** all 1,141 compiles came from the cache in each build. slicecache used 3,860 and 3,613 s of CPU, ccache 3,545 and 3,543 s, so ccache used 2% to 8% less. Most of the CPU of a warm build is outside the cache: with slicecache, 2,587 and 2,497 s are outside the server (the links of several hundred test programs, the Rust part, ninja), and the server used 1,272 and 1,116 s. A compiler cache does not make the links faster. 306 of the 1,141 hits of ccache were direct hits. Wall: 852 and 644 s with slicecache, 679 and 607 s with ccache.
- **Cold:** slicecache used 14% less CPU than ccache (21,953 s against 25,458 s), and 3,814 s against 4,452 s of wall time. On the night before, slicecache used 5% more (24,793 s against 23,600 s). The two arms run the same compiles on a cold build, and the difference between the two nights is larger than the difference between the arms. So the cold CPU time follows the load of the Mac more than the arm. In its cold build ccache had 14 hits on both nights.
- **Disk:** after the cold build the store keeps 17,973 MiB of plain entries in 3,256 MiB (0.181). The per-file zstd-1 baseline needs 3,727 MiB and ccache 3,745 MiB, so the store is 13% smaller than both. These figures are the same as on the night before. The warm builds added nothing to the store or to ccache.
- **Second folder (night-mac, 462 of 1,141 hits, the same in both arms):** in this build 767 compiles have a `-D` define whose value is an absolute path inside the build tree (test scratch, fixture and tmp folders). Where the code uses the path, rule K keeps the compile in the key per folder: 679 compiles (all 679 misses). Rule K shares 87 whose code does not use the value. This is the known case in [cpp-relocatable-paths.md](../cpp-relocatable-paths.md) ("a `-D` value with an absolute path of the project, used by the code"), and the fix belongs in the project, not in slicecache. ccache has the same misses for the same reason. The folder added 610 MiB to the store and 1,744 MiB to ccache, against the cold build of night-mac (3,257 and 3,745 MiB): the objects of the 679 per-folder compiles differ from the first folder only in a few bytes, and chunk dedup keeps the rest once.
- **Series (night-mac):** c2 and c3 had 2 and 4 misses. c4 had 0 of 1,177 hits: between c3 and c4 there are 605 commits, and the top CMake file adds one compile option for all targets. So the command line of every compile unit changes, and every key is new. This is a correct miss, not a cache fault. The tests-off series above covered another range of commits, so it does not show this. After c4 the store is 6,228 MiB against 8,694 MiB for the baseline (baseline/disk 1.40).
- **Checks:** the main program ran with `--help` (exit 0) after the last warm build of each arm, and after the night-mac folder builds. The ccache arm used its own `CCACHE_DIR` and `CCACHE_CONFIGPATH` in the work folder (no remote storage). The path gate found no object of the second folder with a path of the first folder, in both arms.

Superseded: the partial tests-ON rows of 2026-12-23 (cold and 2 warm, 4 jobs, N = 1,141), which stopped by owner decision, and the cold and warm rows of night-mac (see above).

### What the owner can do

The worktree misses come from `-D` values with a path of the build folder that the code uses. slicecache cannot share these compiles, and ccache cannot either. To share them, the project must give the path to the program at run time: see [cpp-relocatable-paths.md](../cpp-relocatable-paths.md) and the [path defines measurement](path-defines.md).

## Linux (GCC)

abseil-cpp with GCC 13.3 (Ubuntu 24.04) on `slicecache-a`, an OrbStack machine on the same Mac (8 cores, 15 GB). The same abseil commits (c1 to c4) and googletest tag as on macOS.

Before any Linux number, the C/C++ tests of slicecache ran on this machine with GCC as `cc`: `SLICECACHE_TEST_REQUIRE_TOOLS=ninja cargo test -p slicecache --test cpp` passed (19 of 19). This closes the open item of Phase 6 (GCC never executed).

**Timings:** each build ran with 4 jobs (`cmake --build -j 4`) at nice 15 in the machine. The machine shares the processor of the Mac, and other work ran on the Mac (load average of the Mac 21 to 38 during these builds; the rows record it). So the times compare the builds of this table with each other; they are not absolute figures, and they cannot be compared with the macOS times (other compiler, and a virtual machine with 8 cores).

### macOS and Linux side by side

| | macOS, Apple clang 21 | Linux, GCC 13.3 |
|---|---|---|
| N (C/C++ entries) | 439 | 439 |
| Not cacheable | 0 | 0 |
| Warm hits | 439 (one run) | 439, 439, 439 |
| Second folder (git worktree) | 439 (100%) | 439 (100%) |
| Series hits c2, c3, c4 | 438, 377, 439 (night series) | 438, 377, 439 |
| Plain entry bytes, one build | 719.0 MiB | 1,002.3 MiB |
| Store disk bytes, one build | 162.9 MiB | 205.1 MiB |
| disk/entry: one build, after the series | 0.226, 0.178 (night series) | 0.205, 0.160 |
| baseline zstd/disk: one build, after the series | 0.855, 0.986 (night series) | 0.758, 0.892 |
| Bytes that c3 added: store, baseline | 21.7, 42.6 MiB (night series) | 28.7, 53.0 MiB |
| CPU: no cache, cold, warm (s) | 1,584, 1,790, 273 | 2,168, 2,111, 157 to 206 |
| Warm CPU against no cache | 5.8 times less | 11 to 14 times less |
| ctest on builds from the cache | 359 of 359 | 359 of 359 |

- **Hits:** the same on both platforms, in every step. GCC also gives no non-cacheable compile.
- **Disk:** The plain entries of GCC are 39% larger than those of Apple clang, and they pack a little better (0.205). Against the per-file zstd baseline, the store does worse for one build on Linux (0.76 against 0.84). Across versions it pays in the same way: c3 added about half the bytes of the baseline (28.7 against 53.0 MiB).
- **Time:** a warm build costs less on Linux, compared with no cache, than on macOS. The server CPU of a warm build is 80 to 103 s here; on macOS it was 144 s. Both ran with 4 jobs at nice 15, but on other processors and at other loads, so this is not a compiler comparison.

Full table (raw rows: `cmake-front/abseil-linux.jsonl`; the load is of the machine, and of the Mac in brackets):

| Arm | Step | Commit | Rep | N | C/C++ hits | Misses | Not cacheable | Hit rate | Cache on disk (MiB) | disk/entry | baseline zstd/disk | Disk added (MiB) | Wall (s) | CPU (s) | of it server (s) | Jobs | Load before, after | Valid |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| slicecache | cold | c1 | 1 | 439 | 1 | 438 | 0 | 0.2% | 205.1 | 0.205 | 0.758 | - | 536.9 | 2110.6 | 2022.2 | 4 | 0.4, 4.2 (Mac: 38.3, 31.3) | yes |
| slicecache | warm | c1 | 1 | 439 | 439 | 0 | 0 | 100.0% | 205.1 | 0.205 | 0.758 | - | 42.4 | 167.9 | 83.2 | 4 | 3.6, 3.8 (Mac: 28.8, 25.4) | yes |
| slicecache | warm | c1 | 2 | 439 | 439 | 0 | 0 | 100.0% | 205.1 | 0.205 | 0.758 | - | 39.8 | 157.3 | 79.9 | 4 | 3.5, 4.0 (Mac: 24.7, 21.9) | yes |
| slicecache | warm | c1 | 3 | 439 | 439 | 0 | 0 | 100.0% | 205.1 | 0.205 | 0.758 | - | 51.9 | 205.8 | 102.7 | 4 | 3.5, 4.0 (Mac: 21.0, 23.8) | yes |
| slicecache | folder | c1 | 1 | 439 | 439 | 0 | 0 | 100.0% | 205.1 | 0.205 | 0.758 | - | 58.8 | 233.8 | 117.5 | 4 | 3.4, 4.0 (Mac: 29.9, 32.2) | yes |
| slicecache | series | c2 | 1 | 439 | 438 | 1 | 0 | 99.8% | 205.3 | 0.205 | 0.758 | 0.2 | 61.2 | 243.0 | 124.2 | 4 | 4.0, 4.2 (Mac: 27.2, 33.5) | yes |
| slicecache | series | c3 | 1 | 439 | 377 | 62 | 0 | 85.9% | 234.0 | 0.160 | 0.892 | 28.7 | 212.8 | 845.5 | 746.2 | 4 | 3.8, 4.2 (Mac: 34.4, 24.5) | yes |
| slicecache | series | c4 | 1 | 439 | 439 | 0 | 0 | 100.0% | 234.0 | 0.160 | 0.892 | 0.0 | 51.1 | 202.6 | 102.5 | 4 | 3.6, 3.9 (Mac: 23.9, 25.8) | yes |
| none | nocache | c1 | 1 | 439 | - | - | - | - | - | - | - | - | 546.9 | 2167.8 | 0.0 | 4 | 3.4, 3.8 (Mac: 25.3, 26.5) | yes |

| After | Entries | Entry bytes (MiB) | Disk bytes (MiB) | disk/entry | Baseline files (distinct) | Baseline raw (MiB) | Baseline zstd-1 (MiB) | baseline zstd/disk | Evicted | Refused |
|---|---|---|---|---|---|---|---|---|---|---|
| cold c1 #1 | 435 | 1,002.3 | 205.1 | 0.205 | 439 (435) | 994.3 | 155.5 | 0.758 | 0 | 0 |
| warm c1 #1 | 435 | 1,002.3 | 205.1 | 0.205 | 878 (435) | 994.3 | 155.5 | 0.758 | 0 | 0 |
| warm c1 #2 | 435 | 1,002.3 | 205.1 | 0.205 | 1317 (435) | 994.3 | 155.5 | 0.758 | 0 | 0 |
| warm c1 #3 | 435 | 1,002.3 | 205.1 | 0.205 | 1756 (435) | 994.3 | 155.5 | 0.758 | 0 | 0 |
| folder c1 #1 | 435 | 1,002.3 | 205.1 | 0.205 | 2195 (435) | 994.3 | 155.5 | 0.758 | 0 | 0 |
| series c2 #1 | 436 | 1,003.2 | 205.3 | 0.205 | 2634 (436) | 995.2 | 155.7 | 0.758 | 0 | 0 |
| series c3 #1 | 498 | 1,461.8 | 234.0 | 0.160 | 3073 (474) | 1,360.0 | 208.7 | 0.892 | 0 | 0 |
| series c4 #1 | 498 | 1,461.8 | 234.0 | 0.160 | 3512 (474) | 1,360.0 | 208.7 | 0.892 | 0 | 0 |

- No eviction and no refusal (`SLICECACHE_MAX_STORE_BYTES` 200 GiB; the machine reported 471 GiB free on the disk that it shares with the Mac; the disk guard was 20 GiB).
- The second folder has no miss, so its split is empty. ctest passed 359 of 359 tests on the third warm build, the second folder and the build with no cache.

clang2rust on Linux was not measured in this run (D-28): its time rule allowed only the builds that the success criteria need. The probe ran later and was blocked by the clang2rust source (next section). Linux stays abseil only (`cmake-front/clang2rust-linux.txt`).

### clang2rust on Linux: the probe of 2026-12-25

A later probe on `slicecache-a` (LLVM 22.1.8, slicecache `a6ec89a`, the src part without the tests, 8 jobs at nice 15) tried cold, warm and the second folder once each. It gave no row:

- **The blocker:** the C++ source of clang2rust does not compile on Linux. One source file includes macOS-only system headers (the Mach kernel interface) with no platform guard. The cold build stopped after 333 of 377 compiles. A fix in clang2rust is necessary before a Linux number is possible; this measurement does not change the project.
- **The toolchain worked** after these additions to the machine: CMake 4.4.4 (CMake 3.28 does not know `cxx_std_26`), `libc++-22-dev` and `libc++abi-22-dev` (the configure check for header units uses `-stdlib=libc++`), `libstdc++-14-dev` (the header `<print>`; GCC 13 does not have it), and the Rust toolchain `nightly-2026-02-11` (with `rustc-dev`, `llvm-tools`, `rust-src`). CMake 4.4.4 was in a temporary folder and is removed; the packages and the Rust toolchain stay on the machine.

## Two machines

`scripts/measure/cmake-peer.sh peer abseil` on `slicecache-a` (A) and `slicecache-b` (B), with GCC 13.3 on both. A builds abseil cold with peering on (the fill) and then serves its store. B, with the same group key and an empty store, builds the same commit 3 times; its store is deleted before each run. Then B builds once with no cache and once from its own full store (the store of the third peer run). B's folder has another length than A's (`~/cmeas/abseil-peer-machine-b/src` against `~/cmeas/abseil-peer-a/src`), so the root rule of Phase 6 works across machines. googletest is at the same path on both machines (see Limits). Both machines had the same compiler, cmake and package versions (each row checks this).

| B | Hits of 439 | Bytes received | Entry bytes from the peer | Received/entry | Bad chunks | Wall (s) | CPU (s) |
|---|---|---|---|---|---|---|---|
| From the peer, 3 runs (median; range) | 439, 439, 439 | 162.7 MiB (162.1 to 162.7) | 1,007.6 MiB (1,006.8 to 1,007.6) | 0.161 (0.161 to 0.162) | 0, 0, 0 | 60.8 (57.6 to 62.4) | 212.2 (202.3 to 220.1) |
| No cache | - | - | - | - | - | 497.5 | 1,972.8 |
| Full local store | 439 | 0 | 0 | - | 0 | 45.9 | 179.1 |

- **Bytes:** B received 0.16 of the entry bytes over the network. This is the store's chunk dedup and zstd together: the network carries compressed chunks, and the bytes are less than A's store on disk (205 MiB). The v1.0 figure for Rust was 0.17. A sent 487.4 MiB in all, the sum of what B received in the 3 runs.
- **Hits:** all 439 compiles came from the peer in each run, with 0 bad chunks. ctest passed 359 of 359 tests on the third peer build.
- **Time:** a build from the peer costs about as much as a warm build (CPU 212 s against 179 s from the local store) and 9 times less CPU than no cache. The network of two machines on one Mac is fast; with a slow network the bytes would count more (Phase 5 measured shaping for Rust).
- **googletest at another path on each machine (2026-12-25, rows with `"run": "night-gtest"`):** A ran abseil cold with googletest at `~/cmeas/googletest`; B then built once from the peer with googletest at `~/cmeas/deps-of-machine-b/googletest`. `SLICECACHE_EXTRA_ROOTS` was set to the googletest folder of each machine (1 extra root on each). The build used 4 jobs at nice 15, the load of the Mac was 13.5 to 15.6, and slicecache was at `07f6933`: develop `2671d71` plus the script change for this run (`EXTRA_ROOTS`, `GTEST_DIR_B`). B got **439 of 439 hits**, also the test compiles, with 0 misses and 0 bad chunks. B received 162.5 MiB for 1,008.8 MiB of entries from the peer (0.161). The build took 43.9 s and 145.6 s of CPU; A's cold build took 370.4 s and 1,453.2 s. ctest passed 359 of 359 tests on B. No object of A had a `/home` path in it.
- The two-machine table, with the load of the machine and of the Mac (21 to 34) for each build (raw rows: `cmake-front/abseil-peer.jsonl`):

| Machine | Step | Rep | N | C/C++ hits | Misses | Bytes received (MiB) | Entry bytes from the peer (MiB) | received/from peer | Bad chunks | Peers | Wall (s) | CPU (s) | Load of the machine | Load of the Mac before, after | Toolchains equal | Valid |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| A | cold | 1 | 439 | 1 | 438 | 0.0 | 0.0 | - | 0 | 0 | 440.7 | 1729.8 | 3.7 | 34.1, 23.5 | yes | yes |
| B | peer | 1 | 439 | 439 | 0 | 162.1 | 1,007.6 | 0.161 | 0 | 1 | 60.8 | 212.2 | 3.7 | 21.0, 24.6 | yes | yes |
| B | peer | 2 | 439 | 439 | 0 | 162.7 | 1,006.8 | 0.162 | 0 | 1 | 57.6 | 202.3 | 3.8 | 25.8, 23.4 | yes | yes |
| B | peer | 3 | 439 | 439 | 0 | 162.7 | 1,007.6 | 0.161 | 0 | 1 | 62.4 | 220.1 | 3.8 | 22.7, 25.0 | yes | yes |
| B | nocache | 1 | 439 | - | - | - | - | - | - | - | 497.5 | 1972.8 | 3.8 | 22.8, 28.2 | yes | yes |
| B | local | 1 | 439 | 439 | 0 | 0.0 | 0.0 | - | 0 | 0 | 45.9 | 179.1 | 4.5 | 26.2, 24.2 | yes | yes |

## ccache through slicecache

Plan 09-06 (CCH-05). ccache is the CMake launcher, and its remote storage is slicecache: ccache starts the helper `ccache-storage-slicecache`, and the helper sends each request to the slicecache server of the store. The arm uses the three lines that `slicecache setup --ccache` writes (`CCACHE_REMOTE_STORAGE`, `CCACHE_REMOTE_ONLY=1`, `CCACHE_NOCOMPRESS=1`). The script runs the real `slicecache setup --ccache` with HOME in WORK, and sources the env file that it writes.

The ccache settings of the arm, as `ccache -p` shows them in each row (`ccache_conf`):

- `remote_only = true` and `compression = false`: from setup.
- `base_dir` = the root of the folder that is built, and `-ffile-prefix-map=<root>=.` in `CMAKE_C_FLAGS` and `CMAKE_CXX_FLAGS`. These are the settings of [docs/cpp.md](../cpp.md#ccache) for hits in another folder. They are the user's settings: setup does not write them.
- `hash_dir = true` (the default). The plan named `hash_dir = false`, but docs/cpp.md says not to use it: with the prefix map, ccache gets hits in another folder without it.
- `direct_mode = true` (the default). The ccache config file in WORK is empty.

The rows show ccache's remote counters (`remote_storage_read_hit`, `remote_storage_read_miss`, `remote_storage_write`, `remote_storage_error`, `remote_storage_timeout`) and the slicecache stats. A row is not valid when it has a remote error or timeout, when ccache wrote to its local storage, or when the server or the helper URL names a store outside WORK. Every row of this section is valid. In direct mode, ccache reads or writes two remote entries for each compile: the manifest and the result. So 878 remote read hits are 439 compiles.

All builds ran with 4 jobs at nice 15 on a shared machine (the Mac also ran a long test run of the owner). The load average is in each row. The times compare arms; they are not absolute figures.

### macOS (Apple clang)

| Machine | Step | Rep | N | Remote read hits | Remote read misses | Remote writes | Remote errors | Remote timeouts | Local writes | Hits (direct, preprocessed) | Misses | Wall (s) | CPU (s) | of it server (s) | Store on disk (MiB) | Jobs | Load before, after | Valid |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| - | ccache-cold | 1 | 439 | 3 | 875 | 875 | 0 | 0 | 0 | 2 (1, 1) | 437 | 328.2 | 1189.3 | 7.8 | 179.2 | 4 | 12.1, 16.8 | yes |
| - | ccache-warm | 1 | 439 | 878 | 0 | 0 | 0 | 0 | 0 | 439 (439, 0) | 0 | 21.9 | 136.3 | 6.6 | 179.2 | 4 | 16.3, 19.0 | yes |
| - | ccache-warm | 2 | 439 | 878 | 0 | 0 | 0 | 0 | 0 | 439 (439, 0) | 0 | 21.6 | 136.5 | 6.0 | 179.3 | 4 | 17.6, 17.1 | yes |
| - | ccache-warm | 3 | 439 | 878 | 0 | 0 | 0 | 0 | 0 | 439 (439, 0) | 0 | 20.2 | 125.8 | 5.7 | 179.3 | 4 | 16.8, 19.5 | yes |
| - | ccache-folder | 1 | 439 | 878 | 0 | 0 | 0 | 0 | 0 | 439 (439, 0) | 0 | 19.8 | 125.2 | 5.6 | 179.5 | 4 | 13.2, 15.0 | yes |

- **Second folder:** the git worktree got all 439 compiles from the store that the first folder filled (878 remote read hits, 0 misses). Its path gate found 0 objects with a path of the first folder.
- **Store:** one build is 770 MiB of plain entries (876 entries: a manifest and a result for each compile). The store keeps them in 179 MiB (0.233). The sccache path kept its entries of the same build in 163 MiB (0.227 of 719 MiB; [abseil-cpp on macOS](#abseil-cpp-on-macos-apple-clang)).
- **Smoke test:** 358 of 359 abseil tests passed after the third warm build and after the worktree build. `absl_random_internal_randen_hwaes_test` failed. This comes from ccache, not from the store: abseil compiles `randen_hwaes.cc` with `-Xarch_x86_64 -maes`. A compile of this one file through stock ccache 4.14.3 with local storage only (no slicecache) gives an object with no AES instruction; the same command with no ccache gives an object with one. So ccache does not apply `-Xarch_x86_64 -maes` to this compile. On Linux (GCC, no `-Xarch_*` flags) all 359 tests passed.

### Two machines (GCC on Linux)

`scripts/measure/cmake-peer.sh peer-ccache abseil`. Machine A fills its store with `ccache-cold` and then serves it. Machine B, with the same group key, an empty store and a folder of another length, builds the same commit with the ccache arm 3 times; its store and its ccache folder are deleted before each run. Both machines use ccache 4.14.4 (the musl static file of the ccache release, checked by its SHA-256, unpacked in the work folder).

| Machine | Step | Rep | N | Remote read hits | Hits | Bytes received (MiB) | Entry bytes from the peer (MiB) | received/from peer | Bad chunks | Remote errors, timeouts | Wall (s) | CPU (s) | Load of the Mac before, after | Valid |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| A | ccache-cold | 1 | 439 | 2 | 1 | 0.0 | 0.0 | - | 0 | 0, 0 | 436.5 | 1705.7 | 16.8, 18.8 | yes |
| B | ccache-peer | 1 | 439 | 878 | 439 | 169.2 | 1,022.7 | 0.165 | 0 | 0, 0 | 39.2 | 113.2 | 16.9, 17.3 | yes |
| B | ccache-peer | 2 | 439 | 878 | 439 | 169.2 | 1,026.9 | 0.165 | 0 | 0, 0 | 36.8 | 111.3 | 18.0, 19.2 | yes |
| B | ccache-peer | 3 | 439 | 878 | 439 | 169.3 | 1,021.9 | 0.166 | 0 | 0, 0 | 37.6 | 108.0 | 18.8, 19.0 | yes |

- **Peer:** in each run, B got all 439 compiles from A, with 0 bad chunks and 0 remote errors or timeouts. ctest passed 359 of 359 tests after the third run.
- **Bytes:** B received 0.165 of the entry bytes over the network, about the same as the sccache path (0.161).

### Against the sccache path and stock ccache

| abseil | ccache through slicecache | sccache path of slicecache |
|---|---|---|
| Second folder, macOS: hits of 439 | 439 | 439 |
| Second folder, macOS: CPU (s) | 125 | 321 (*) |
| Warm, macOS: CPU (s) | 126 to 136 | 273 (*) |
| Cold, Linux (machine A): CPU (s) | 1,706 | 1,730 |
| Peer, B, 3 runs: hits of 439 | 439, 439, 439 | 439, 439, 439 |
| Peer, B: CPU (s) | 108 to 113 | 202 to 220 |
| Peer, B: wall (s) | 37 to 39 | 58 to 62 |
| Peer, B: received / entry bytes | 0.165 | 0.161 |
| Store on disk, one build (MiB) | 179 (macOS), 213 (Linux) | 163 (macOS), 205 (Linux) |

(*) The macOS rows of the sccache path are from the matrix of 2026-12-24 (`matrix/cpp-abseil.jsonl`, `time_utc` 07:47:54Z warm and 07:56:09Z folder), with 4 jobs at nice 15, as the ccache rows of this section. They ran in another run (the ccache rows: 04:29:56Z to 04:38:35Z, slicecache `560358d`; these rows: slicecache `61ea9d2`), at a load of 28 to 38 against 13 to 20, so compare the CPU times only roughly. The Linux rows of both paths were taken in the same way (4 jobs, nice 15, the same two machines).

- **A hit costs less CPU with ccache:** all 439 hits were direct hits, so ccache did not run the preprocessor. The sccache path runs the preprocessor for each hit. From the peer, B used about half the CPU of the sccache path. On clang2rust this gain is not there, because the clang headers turn ccache's direct mode off (see [clang2rust](#clang2rust-on-macos)).
- **A miss costs the same:** the cold build on machine A used 1,706 s of CPU with ccache and 1,730 s with the sccache path.
- **Disk:** the ccache entries take 4% (Linux) to 10% (macOS) more disk than the sccache entries of the same build. ccache also stores a manifest for each compile.
- **Stock ccache:** the matrix of 2026-12-24 has abseil rows of stock ccache 4.14.3 on macOS (`matrix/cpp-abseil.jsonl`, arm `ccache`: `base_dir` set and `-ffile-prefix-map` in the flags). Warm: 439 of 439 with 133.1 s of CPU (`time_utc` 08:09:20Z); second folder: 439 of 439 with 150.3 s (08:14:59Z). Out of the box (arm `plain ccache (default)`, no `base_dir`, no prefix map), the second folder got 2 of 439 (20:37:26Z). See [the matrix](matrix/c-cpp.md). On clang2rust (plan 08-02), stock ccache and the sccache path got the same hits with about the same CPU time.

### Limits of the ccache arm

- The CPU time of the helper is not counted. The helper keeps running after the ccache process that started it ends, so the time of the build command does not include it. The CPU time of the server is counted, as for the other arms.
- `base_dir` and `-ffile-prefix-map` are the user's settings. Without them, a second folder misses for reasons of ccache, whatever the storage.
- With `remote_only = true`, ccache keeps no local copy. When slicecache has a fault, each compile is a miss (X9 of Phase 9).
- The owner socket of the helper is in `/tmp/slicecache-<uid>/`, named by a hash of the store path, so it is not in WORK. ccache puts the socket of the helper in its `temporary_dir`: on the Mac in `CCACHE_DIR/tmp` (in WORK); where `XDG_RUNTIME_DIR` is set, below that folder. The store, config, ccache folder, ccache config, helper log (`XDG_STATE_HOME`) and setup's home folder are in WORK.
- The configure runs with `CCACHE_DISABLE=1`, so its compiler checks start no helper and no server before the server of the script.

## Phase 9 verdict

For C/C++ objects the store keeps one build in 0.18 to 0.23 of the plain entry bytes (abseil: 0.227 with Apple clang, 0.205 with GCC; clang2rust: 0.185), about as Rust does (0.19 of plain entry bytes, Phase 5 fill; the v1.0 figure 0.30 has another denominator). But most of this is zstd, not chunk dedup: against a cache that keeps each object file once with zstd level 1, the chunk store is larger for one abseil build (baseline/disk 0.84 on macOS, 0.76 on Linux) and only slightly smaller for clang2rust (1.12). Chunk dedup pays across versions: a commit that changes a header added about half the bytes of the baseline, and after 4 commits the ratio is 0.97 (macOS), 0.89 (Linux) and 1.13 (clang2rust). The second folder (100% for abseil, 375 of 377 for clang2rust) and the peer (all hits, 0.16 of the entry bytes over the network) work for C/C++ as they do for Rust.

Phase 9 did not wait for this result: 5 of its 6 plans are done. So the verdict applies to the last plan (09-06) and to the scope of later work.

**Recommendation:** finish Phase 9 as planned; do not make it larger. The ccache path does not add disk gain or speed (ccache's direct mode is off on clang2rust, and the chunk gain within one build is small). Its value is that users who already call ccache get the second folder and the peer, which these results show work for C/C++. The last plan (09-06, the ccache arm of this measurement) can use abseil only. The decision stays with the owner.

## Method

- abseil on macOS, no cache, cold, warm and second folder: the matrix of 2026-12-24 (UTC), with 4 jobs at nice 15 and slicecache at `61ea9d2`; its setup and commands are in [matrix/c-cpp.md](matrix/c-cpp.md). The rows are the Darwin rows of the arms `none` and `slicecache` in `matrix/cpp-abseil.jsonl` (`time_utc` 07:33:01Z to 07:56:09Z). The series of 2026-12-25 (night) used the same machine, compiler and commits, with 4 jobs at nice 15 and slicecache at `2671d71`. The items below describe plan 08-01, whose rows are now superseded.
- Date: 2026-12-22. macOS 26.2, Intel Xeon W-3245 (32 threads), 192 GiB. Other agents and builds ran on the Mac at the same time (load 41 to 168). Ninja's default number of jobs (the rule of 4 jobs came later).
- Compiler: Apple clang 21.0.0 (clang-2100.1.1.101). CMake 4.4.4, Ninja 1.13.2.
- abseil-cpp: series c1 to c4 are the 4 newest first-parent commits of `master` that change `absl/`, up to the pin `c74b5eef58a62c50fff819c69773e93ef9afd356`: c1 `0421b82f`, c2 `bc9af6a2`, c3 `433d5478`, c4 `c74b5eef`. googletest `v1.18.0` (the version of abseil's CI; `v1.15.2` does not compile the current `absl::optional_ref` tests).
- Configure: `-G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_CXX_STANDARD=17 -DBUILD_TESTING=ON -DABSL_BUILD_TESTING=ON -DABSL_USE_GOOGLETEST_HEAD=OFF -DABSL_LOCAL_GOOGLETEST_DIR=<WORK>/googletest -DCMAKE_EXPORT_COMPILE_COMMANDS=ON`, and the launcher named for C and C++: the linked `sccache` of slicecache, or `/usr/bin/env` for the build with no cache.
- slicecache: the `sccache` and `slicecache` programs built with `cargo build --release` from the commit in each row (`a986c19`; the product code is the same as `develop` at `e8f4e9a`, with the Phase 6 and 7 review fixes and the fix for put errors under load).
- Command: `WORK=<folder> PROJECT=abseil ABSEIL_COMMIT=c74b5eef scripts/measure/cmake-front.sh count cold warm folder series nocache`, then `python3 -I scripts/measure/cmake-report.py <WORK>/runs.jsonl`.
- Isolation: the store, socket, config, sccache folder and logs are in `WORK`; the script removes every inherited `SCCACHE_*`, `CCACHE_*` and `SLICECACHE_*` variable and the CMake launcher variables, sets `RUSTC_WRAPPER=` (empty) and has no group key and no mDNS. Each row checks that the server's cache location is the store in `WORK`. Port 4226 is never used.
- Steps: cold = empty store, fresh configure, build. Warm = `cmake --build <b> --target clean`, build (3 times). Second folder = `git worktree add` inside the first folder at c1, configure, build, the path gate and `ninja -n`. Series = checkout, clean, build, in the first folder. sccache stats start from zero after each configure.
- Self-test: `PROJECT=tiny` makes a small git project (4 sources, one with `__FILE__`, one with a path of the build folder in a `-D` string) and runs all steps in about a minute. It ran before this matrix with the same programs.

clang2rust (plan 08-02):

- Date: 2026-12-23. The same Mac; other agents and a long test run of the owner used it at the same time. Each build ran with 4 jobs (`cmake --build -j 4`, `CARGO_BUILD_JOBS=4`), and the script, the server and the compilers at nice 15. Each row records the jobs, the nice value and the load average before and after its build.
- Compiler: LLVM 22.1.4 clang and clang++ with libc++. CMake 4.4.4, Ninja 1.13.2. ccache 4.14.3.
- Source: a clone of the owner's repository with `git clone --no-hardlinks` into `WORK`, at the 4 newest first-parent commits of `develop` that change `cpp/src` (c1 to c4, oldest first). Nothing was built or written in the owner's repository: the link of its `compile_commands.json` and its `git status` were the same before and after.
- Configure: `-S <clone>/cpp -B <clone>/cpp/build -G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_C_COMPILER=<llvm>/bin/clang -DCMAKE_CXX_COMPILER=<llvm>/bin/clang++ -DClang_DIR=<llvm>/lib/cmake/clang -DLLVM_DIR=<llvm>/lib/cmake/llvm -DCPP2RUST_BUILD_TESTS=OFF` (the src part) or `=ON` (with the tests), and the launcher for C and C++. `RUSTC_WRAPPER=` is empty, so the Rust part of the project is not cached; it is in the wall and CPU time of each build.
- slicecache arm: the linked `sccache` as the launcher, with the store, config and sccache folder in `WORK`. The linked `sccache` takes its server socket from the store, so the measurement server never meets the installed one of the owner.
- ccache arm: `ccache` as the launcher, with `CCACHE_DIR` and `CCACHE_CONFIGPATH` in `WORK`. The config has `base_dir = <clone>`, `max_size = 100G` and the `sloppiness` of the owner's config (`include_file_ctime, include_file_mtime, time_macros`); compression, direct mode and `hash_dir` stay at their defaults. Each build folder adds `-ffile-prefix-map=<its root>=.` to `CMAKE_C_FLAGS` and `CMAKE_CXX_FLAGS`. This is the setup that [docs/cpp.md](../cpp.md#ccache) gives for hits in another folder. The owner's own config has `hash_dir = false` and no prefix map, which gives a worktree the objects of the first folder with its paths; it was not measured.
- Worktree split: the slicecache worktree build ran with a debug log of its server. The split counts the misses whose log has the line of the path-text rule (a basedir is left in the preprocessed text), and of them those whose compile line has a `-D` value with a path of the folder.
- Command: `WORK=<folder> PROJECT=clang2rust C2R_TESTS=OFF scripts/measure/cmake-front.sh count cold warm folder series ccache-ref`, then the same with `C2R_TESTS=ON` in a new `WORK`. The private files (commit SHAs, logs, raw stats) are in `WORK/private` on the Mac, outside git.

Linux and two machines (plan 08-03):

- Date: 2026-12-24 (UTC). Two OrbStack machines on the same Mac: `slicecache-a` and `slicecache-b`, Ubuntu 24.04, x86_64, 8 cores and 15 GB each, one virtual network, no shaping. Each build ran with 4 jobs at nice 15 in the machine; each row records the load of the machine and of the Mac (OrbStack `mac uptime`) before and after its build.
- Compiler: GCC 13.3.0 (`gcc-13`, `g++-13` 13.3.0-6ubuntu2~24.04.2), CMake 3.28.3, Ninja 1.11.1, from the Ubuntu archive; the same on both machines.
- slicecache: built in `slicecache-a` with `cargo build --release --locked -p slicecache -p slicecache-measure` at `58c2260` and copied to B (the same programs on both). The script commit is in each row (`fad4000`; the B rows with no cache and with the local store: `2a5b15c`, a change of the scripts only). The product code differs from the 08-01 macOS rows (`a986c19`): Phase 8.1 rule K, the removal of the path swap, and the Phase 9 and 10 work came in between.
- The committed Linux rows were taken before the script named GCC in the `compiler` field (its first `--version` line is `c++ (Ubuntu ...)`). In the committed copies, `GCC: ` was added in front of that field for the rows whose `toolchain` field shows `gcc-13`; no other value was changed.
- Commands: `MACHINES=slicecache-a,slicecache-b ABSEIL_COMMIT=c74b5eef scripts/measure/cmake-peer.sh provision`, `gate`, `single tiny cold warm folder` (the preflight, D-30), `peer tiny`, `single abseil count cold warm folder series nocache`, `peer abseil`, then `cleanup`. The scripts run from a checkout of the same commit in each machine; the work folders are on the disk of each machine.
- The first `peer abseil` run stopped after the 3 peer runs: A's server needed a moment to exit after its socket closed, and the script did not wait. The rest (B with no cache, B with the local store) ran with `PEER_RESUME=rest`; no build was repeated.
- The group key was made for the run, written only into files of mode 0600 in the machines, and deleted at the end. The committed rows do not hold it.

ccache arm (plan 09-06):

- Date: 2026-12-24 (UTC). macOS: the same Mac, with Apple clang 21.0.0, CMake 4.4.4 and ccache 4.14.3. Linux: the same two OrbStack machines as plan 08-03, with GCC 13.3.0, CMake 3.28.3 and ccache 4.14.4 (`ccache-4.14.4-linux-x86_64-musl-static.tar.xz`, SHA-256 `fd8e69cc...2285b`, checked before it was unpacked into the work folder of each machine).
- slicecache: built with `cargo build --release --locked -p slicecache -p slicecache-measure`. On the Mac at `590e9bc`; the macOS rows name `560358d`, which differs from it only in `scripts/measure`. In `slicecache-a` at `560358d`, the commit of the peer rows, and copied to B.
- Each build ran with 4 jobs (`cmake --build -j 4`) at nice 15, on the Mac and in the machines, which share the processor of the Mac. Each row records the jobs and the load average of the machine (and of the Mac) before and after its build.
- Commands: `WORK=<folder> PROJECT=tiny scripts/measure/cmake-front.sh ccache-cold ccache-warm ccache-folder` (the self-test), `WORK=<folder> PROJECT=abseil ABSEIL_COMMIT=c74b5eef scripts/measure/cmake-front.sh ccache-cold ccache-warm ccache-folder`, then `MACHINES=slicecache-a,slicecache-b ABSEIL_COMMIT=c74b5eef scripts/measure/cmake-peer.sh provision`, `peer-ccache tiny` (the preflight), `peer-ccache abseil` and `cleanup`. Each build ran once.
- Each `ccache-*` step runs `slicecache setup --ccache` under `env -i` with `HOME`, `CARGO_HOME` and `TMPDIR` in WORK and `SLICECACHE_CONFIG` and `SLICECACHE_STORE` of WORK, checks that the env file names the WORK store, and sources it. The script starts the server before each build and stops the helpers (`ccache --stop-storage-helpers`) and the server after each row. The stock ccache steps of plan 08-02 are now `ccache-ref` or `ccache-ref-cold`, `ccache-ref-warm` and `ccache-ref-folder`.

## Limits

- Debug builds only. The macOS runs: one machine, no network.
- Wall times are rough: other work used the Mac at the same time. CPU time is less sensitive to that, but not free of it (cache effects, turbo clock).
- The baseline counts apparent file sizes; the store counts allocated disk space of its chunk files. The difference is small here (the store packs chunks into about 370 files).
- An sccache entry holds the object file and the dependency file of the compile (`-MD`), the baseline counts only the object files. In abseil the entries are 5.1% larger than the distinct objects (719.0 against 683.8 MiB); in a sample of 16 compiles the dependency files were 6.7% of object plus dependency bytes. So the baseline is a few percent too small, and baseline/disk is a few points too low (with the dependency files, 0.84 would be about 0.86 to 0.88). The direction of the result does not change. From the next run on, this is fixed: the baseline also counts the files that a compile writes beside its object and that the entry holds (the dependency file `<object>.d` or `<stem>.d`, and `.dwo`, `.gcno`, `.su`, `.ci`, `.dia` when flags ask for them; a `.d` with no object beside it, as cargo writes, does not count), and the script builds with `ninja -d keepdepfile`, because Ninja removes each dependency file after it reads it. The JSON of the baseline gives them as `side_files` and `side_distinct`. stdout and stderr of the compile are in the entry too, but not in the build folder, so the baseline still leaves them out (they are mostly empty). The rows of the night of 2026-12-25 (the abseil series on macOS and clang2rust with the tests) have this fix: their baseline counts the dependency files too (`side_files`), and the abseil cold build gives baseline/disk 0.855, at the low end of the range above. The other numbers on this page are from runs before the fix.
- 4 commits are a short series. Longer series, and many builds of an aged cache, are not measured here.
- clang2rust: the baseline counts all object files in the build folder, also about 21 objects (62 MiB plain) of the Rust part that are not C/C++ compiles of the project. This makes the baseline about 0.5% too large; the missing dependency files make it a few percent too small.
- clang2rust: the ccache cause (`#embed` turns the direct mode off) comes from the ccache log of 10 compiles run by hand after the matrix, not from the timed builds. The timed builds show the effect: 32 direct hits of 377.
- clang2rust: the times are from a shared machine with 4 jobs. They compare the arms; they do not tell how fast a build is on a free machine.
- Linux and two machines: the two OrbStack machines run on one Mac. They share its processor and disk, and the network between them is virtual and fast, with no shaping. The bytes are exact; the times are relative only.
- Linux: one compiler (GCC 13.3 of Ubuntu 24.04), one distribution. clang2rust has no Linux row: the probe stopped after 333 of 377 compiles on a macOS-only header in its source (see [the probe](#clang2rust-on-linux-the-probe-of-2026-12-25)).
- Headers outside the project root: the root rule maps only the project root, so a header outside it (here googletest, which abseil takes from `ABSL_LOCAL_GOOGLETEST_DIR`) is part of the key with its full path. The first peer runs put googletest at the same path on both machines. `SLICECACHE_EXTRA_ROOTS` gives such a folder the treatment of the project root (see [docs/cpp.md](../cpp.md#a-dependency-outside-the-project)). A run on 2026-12-25 used it, with googletest at another path on each machine: B got 439 of 439 hits from the peer, the test compiles included (see [Two machines](#two-machines)). Without the setting, a header outside the root is part of the key with its full path, the same as a system header.
- The store limit: no row evicted or refused an entry (200 GiB limit). One abseil build needs 205 MiB on disk with GCC, well below the smallest default limit (10 GiB).
