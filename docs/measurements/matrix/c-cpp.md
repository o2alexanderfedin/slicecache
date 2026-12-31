# C and C++ matrix: SQLite and abseil, five setups

This report compares five setups on two projects: no cache, slicecache, stock sccache, stock ccache, and ccache with slicecache as its remote storage. Each step of each setup ran one time, on one Mac, with the same limits, back to back, on 2026-12-24. The two OrbStack machines `slicecache-a` and `slicecache-b` on the same Mac ran the peer steps after the Mac steps.

- **Projects.** C: SQLite, tag `version-3.51.1` (`a1de06a`), with `configure --disable-amalgamation` and `make sqlite3d`: 102 library compiles, and one call of the compiler that links the shell. C++: abseil-cpp `0421b82` with its tests (439 compiles), the same commit as in [cmake-front.md](../cmake-front.md).
- **Mac.** Intel Xeon W-3245 (16 cores, 32 threads), macOS 26.2, Apple clang 21.0.0, CMake 4.4.4, Ninja 1.13.2, GNU Make 3.81.
- **Linux machines.** Ubuntu 24.04 (x86_64) in OrbStack on the same Mac, GCC 13.3.0, CMake 3.28.3, GNU Make 4.3, ccache 4.14.4. The two machines have the same toolchain (each peer row checks this).
- **Limits.** Each build ran with 4 jobs (`make -j4`, `cmake --build -j 4`, `ctest -j4`) at nice 15. Another agent ran the Rust matrix on the Mac at the same time, so the Mac ran about 8 build jobs. The load average was 20 to 26 during the SQLite steps and 17 to 65 during the abseil steps. Compare the times of the setups in one table only. They are not absolute figures. CPU time is the better figure.
- **Code.** `scripts/measure/cmake-front.sh` (profile `sqlite` and the steps `sccache-ref*` are new) and `scripts/measure/cmake-peer.sh`, at commit `61ea9d2`. The SQLite peer step of slicecache ran at `44cf63b`, which changes only how the script reads tool versions (see [Notes](#notes)). The rows are in [c-sqlite.jsonl](c-sqlite.jsonl) and [cpp-abseil.jsonl](cpp-abseil.jsonl).

## Setup of each arm

Each setup has its own build folders, its own cache folder in the work folder, and its own server. The server runs in the foreground under `/usr/bin/time` and starts again for each build. Thus the CPU time of each build is the build command plus the cache server, which runs the compiles of a cache hit or miss.

| Arm | Program | Setup for a second folder |
|---|---|---|
| No cache | the compiler (`/usr/bin/env` as the launcher) | `-ffile-prefix-map=<root>=.` in the C and C++ flags |
| slicecache | `sccache` 0.21.0 of slicecache, built from this commit, as the launcher (CMake launcher, or `CC="<sccache> cc"` for make) | Its own `SLICECACHE_STORE`, socket and config file. slicecache adds `-ffile-prefix-map=<root>=.` and the base folder itself ([cpp.md](../../cpp.md#paths-in-objects-and-debug-info)), so the flags of the build do not have the map |
| sccache (stock) | stock `sccache` 0.21.0 (the same version as the slicecache fork) as the launcher | Local disk cache: `SCCACHE_DIR` in the work folder, `SCCACHE_CACHE_SIZE=100G`, an empty `SCCACHE_CONF` file, its own `SCCACHE_SERVER_UDS`. `SCCACHE_BASEDIRS` = the root of the folder that is built. `-ffile-prefix-map=<root>=.` in the flags. Its preprocessor cache mode (direct mode) is on, the default for a local disk cache |
| ccache (stock) | ccache 4.14.3 (`~/.local/bin/ccache`) as the launcher | `CCACHE_DIR` and `CCACHE_CONFIGPATH` in the work folder. Config: `base_dir` = the first clone (the second folder is a worktree in it), `max_size = 100G`, `hash_dir` and compression at their defaults (on), direct mode on, and the sloppiness of the owner's config (`include_file_ctime, include_file_mtime, time_macros`). `-ffile-prefix-map=<root>=.` in the flags, as [cpp.md](../../cpp.md#ccache) says |
| ccache + slicecache | ccache 4.14.3 as the launcher, with the lines that `slicecache setup --ccache` writes: slicecache is its only (remote) storage, with no compression | `CCACHE_BASEDIR` = the root of the folder that is built, `-ffile-prefix-map=<root>=.` in the flags. The `sccache` server of slicecache owns the store |

Steps of each arm: **cold** (empty cache), **warm** (the same build again in the same folder, after a clean), **folder** (a git worktree of the same commit at another path, with a new build folder), and for the two slicecache arms **peer**. In the peer step, machine A builds cold and fills its store. Machine B has an empty store and the same group key, builds in a folder of another path, and gets the entries from A. B also builds with no cache, as its base.

- **Hits, misses, not cacheable** are the counters of each tool. "Not cacheable" in SQLite is the one call that links the shell. N is 103 compiler calls for SQLite and 439 compiles for abseil.
- **Cache on disk** is `du -sk` of the cache folders after the server stops: the store (slicecache), `SCCACHE_DIR` (stock sccache), `CCACHE_DIR` (stock ccache), or the store plus `CCACHE_DIR` (ccache + slicecache). A `CCACHE_DIR` also holds stats files and an inode cache: in the ccache + slicecache arm, which keeps no entries there, they use 6.7 MiB on the Mac and 1.1 MiB on Linux.
- **Tests** run after the warm and folder builds, after the no-cache build, and after the peer build. SQLite: the shell runs a fixed SQL script with 12 checks ([sqlite-smoke.sql](../../../scripts/measure/sqlite-smoke.sql)) on a new database file. `make devtest` needs TCL and takes longer, so it is not used. abseil: all 359 tests with `ctest -j4`.
- **Equal objects in two folders.** Before the SQLite steps, a build with no cache in the first folder and in a git worktree, both with the map flag in the flags, gave 102 equal objects of 102. This is the check that a hit in the second folder gives the right object. In each folder step, the path check found no path of the first folder in an object of the second folder. The objects of the two folders were also equal in each folder step (102 of 102, 439 of 439), but with all hits this is expected: the second folder gets the stored objects. For the map that slicecache adds itself, the evidence is the path check and the hits in the second folder.

## SQLite 3.51.1 (C)

| Machine | Arm | Step | Hits | Misses | Not cacheable | Wall (s) | CPU (s) | of it cache server (s) | Cache on disk (MiB) | From peer: received / entry bytes (MiB) | Tests passed | Load before, after |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Mac | No cache | build | - | - | - | 27.7 | 54.5 | - | - | - | 12 of 12 | 20.28, 21.96 |
| Mac | slicecache | cold | 0 | 102 | 1 | 31.8 | 59.2 | 40.8 | 3.2 | - | - | 22.2, 23.14 |
| Mac | slicecache | warm | 102 | 0 | 1 | 14.6 | 23.1 | 9.8 | 3.2 | - | 12 of 12 | 23.77, 24.13 |
| Mac | slicecache | folder | 102 | 0 | 1 | 19.2 | 27.7 | 9.9 | 3.2 | - | 12 of 12 | 24.7, 25.38 |
| Mac | sccache (stock) | cold | 0 | 102 | 1 | 27.1 | 55.1 | 39.4 | 5.7 | - | - | 20.45, 21.9 |
| Mac | sccache (stock) | warm | 102 | 0 | 1 | 11.3 | 12.8 | 1.2 | 5.7 | - | 12 of 12 | 21.9, 21.1 |
| Mac | sccache (stock) | folder | 102 | 0 | 1 | 16.6 | 18.6 | 1.1 | 5.7 | - | 12 of 12 | 20.55, 23.34 |
| Mac | ccache (stock) | cold | 0 | 102 | 1 | 29.6 | 65.0 | - | 11.2 | - | - | 25.37, 24.11 |
| Mac | ccache (stock) | warm | 102 | 0 | 1 | 11.5 | 11.8 | - | 11.2 | - | 12 of 12 | 24.11, 22.78 |
| Mac | ccache (stock) | folder | 102 | 0 | 1 | 16.1 | 16.4 | - | 11.2 | - | 12 of 12 | 22.27, 20.63 |
| Mac | ccache + slicecache | cold | 0 | 102 | 1 | 59.1 | 56.7 | 0.8 | 10.7 | - | - | 20.1, 19.75 |
| Mac | ccache + slicecache | warm | 102 | 0 | 1 | 13.3 | 14.9 | 0.3 | 10.7 | - | 12 of 12 | 19.79, 21.66 |
| Mac | ccache + slicecache | folder | 102 | 0 | 1 | 19.9 | 16.0 | 0.3 | 10.7 | - | 12 of 12 | 25.77, 22.33 |
| Linux VM B | No cache | build | - | - | - | 27.8 | 55.6 | - | - | - | 12 of 12 | 3.54, 2.97 |
| Linux VM B | slicecache | peer | 102 | 0 | 1 | 13.8 | 16.1 | 2.7 | 3.6 | 3.4 / 8.9 | 12 of 12 | 4.58, 3.85 |
| Linux VM B | ccache + slicecache | peer | 102 | 0 | 1 | 15.3 | 16.0 | 0.7 | 5.0 | 3.7 / 9.6 | 12 of 12 | 14.74, 11.7 |

- All four caches got 102 of 102 hits in the warm build and in the second folder. Both slicecache arms got 102 of 102 from the peer. All tests passed in every build.
- A warm build used 12 to 15 s of CPU with ccache, stock sccache and ccache + slicecache, and 23 s with slicecache (54.5 s with no cache). In the second folder: 16 to 19 s, and 28 s with slicecache. For each hit, slicecache runs the preprocessor (9.8 s in its server). Stock sccache got 94 of its 102 hits from its preprocessor cache mode (1.2 s in its server), and ccache got all 102 from its direct mode.
- The cache on disk: 3.2 MiB with slicecache, 5.7 MiB with stock sccache, 10.7 MiB with ccache + slicecache (the store is 4.0 MiB of it), and 11.2 MiB with stock ccache. For a project this small, the fixed files of the ccache folder (6.7 MiB) are most of the ccache figures.
- Machine B got all compiles from A in 13.8 s and 16.1 s of CPU (slicecache), against 27.8 s and 55.6 s with no cache. It received 3.4 MiB over the network for 8.9 MiB of entries, with 0 bad chunks (ccache + slicecache: 3.7 MiB for 9.6 MiB, 0 bad chunks).
- The cold build of ccache + slicecache took 59.1 s of wall time, about two times the other cold builds, with about the same CPU time (56.7 s). This run does not show the cause. Phase 15 measured it again with lazy puts: see [profile.md](../profile.md#results-sqlite-ccache-cold-cold-02).

## abseil-cpp (C++)

| Machine | Arm | Step | Hits | Misses | Not cacheable | Wall (s) | CPU (s) | of it cache server (s) | Cache on disk (MiB) | From peer: received / entry bytes (MiB) | Tests passed | Load before, after |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Mac | No cache | build | - | - | - | 418.8 | 1584.3 | - | - | - | 359 of 359 | 22.66, 64.86 |
| Mac | slicecache | cold | 2 | 437 | 0 | 563.0 | 1790.5 | 1656.6 | 162.9 | - | - | 28.92, 41.79 |
| Mac | slicecache | warm | 439 | 0 | 0 | 56.9 | 273.3 | 144.0 | 162.9 | - | 359 of 359 | 37.59, 32.41 |
| Mac | slicecache | folder | 439 | 0 | 0 | 72.8 | 321.4 | 181.3 | 162.9 | - | 359 of 359 | 27.92, 36.98 |
| Mac | sccache (stock) | cold | 2 | 437 | 0 | 369.6 | 1492.3 | 1359.3 | 206.8 | - | - | 33.06, 25.11 |
| Mac | sccache (stock) | warm | 439 | 0 | 0 | 21.2 | 134.5 | 8.0 | 206.8 | - | 359 of 359 | 25.11, 28.59 |
| Mac | sccache (stock) | folder | 439 | 0 | 0 | 19.1 | 128.8 | 7.5 | 206.8 | - | 359 of 359 | 17.19, 17.09 |
| Mac | ccache (stock) | cold | 2 | 437 | 0 | 373.8 | 1418.9 | - | 162.6 | - | - | 28.42, 20.74 |
| Mac | ccache (stock) | warm | 439 | 0 | 0 | 22.3 | 133.1 | - | 162.6 | - | 358 of 359 (1) | 20.74, 22.47 |
| Mac | ccache (stock) | folder | 439 | 0 | 0 | 26.1 | 150.3 | - | 162.6 | - | 358 of 359 (1) | 20.08, 23.75 |
| Mac | ccache + slicecache | cold | 2 | 437 | 0 | 449.8 | 1608.1 | 10.2 | 186.0 | - | - | 40.83, 30.18 |
| Mac | ccache + slicecache | warm | 439 | 0 | 0 | 29.9 | 159.4 | 8.3 | 186.3 | - | 358 of 359 (1) | 28.38, 27.84 |
| Mac | ccache + slicecache | folder | 439 | 0 | 0 | 21.4 | 135.1 | 5.9 | 186.1 | - | 358 of 359 (1) | 22.49, 23.39 |
| Linux VM B | No cache | build | - | - | - | 348.5 | 1381.6 | - | - | - | 359 of 359 | 3.85, 3.92 |
| Linux VM B | slicecache | peer | 439 | 0 | 0 | 45.3 | 158.7 | 81.4 | 204.9 | 162.8 / 1,006.8 | 359 of 359 | 3.14, 3.87 |
| Linux VM B | ccache + slicecache | peer | 439 | 0 | 0 | 40.8 | 104.3 | 17.0 | 212.7 | 169.3 / 1,022.6 | 359 of 359 | 3.16, 5.24 |

(1) `absl_random_internal_randen_hwaes_test` fails on macOS after a build through ccache. It fails with stock ccache too, so it is not a fault of slicecache. It passes after the builds with no cache, slicecache and stock sccache.

- All four caches got 439 of 439 hits in the warm build and in the second folder, with 0 compiles that are not cacheable. Both slicecache arms got 439 of 439 from the peer. The cold builds got 2 hits: two compiles in abseil have the same key.
- A build from the cache used 129 to 159 s of CPU with stock sccache, ccache and ccache + slicecache, and 273 s (warm) and 321 s (folder) with slicecache, against 1,584 s with no cache. Stock sccache got all 439 hits from its preprocessor cache mode (8 s in its server). slicecache has no direct mode on its path, so its server ran the preprocessor for each hit (144 s). ccache + slicecache uses the direct mode of ccache, and was close to stock ccache (159 s against 133 s).
- The cache on disk: 162.6 MiB with stock ccache, 162.9 MiB with slicecache, 186.0 MiB with ccache + slicecache (the store is 179.3 MiB of it), and 206.8 MiB with stock sccache.
- The cold build of slicecache used 1,790 s of CPU: 13% more than no cache, and more than the other caches (1,419 to 1,608 s). Its wall time (563 s) was also the longest, with a load of 29 to 42. A profile of one more pair is in [profile.md](../profile.md#results-abseil-cold-pair). Phase 15 measured it again with lazy puts: see [profile.md](../profile.md#results-abseil-cold-pairs-cold-01).
- Machine B got all 439 compiles from A in 45.3 s and 158.7 s of CPU (slicecache), against 348.5 s and 1,381.6 s with no cache on B. It received 162.8 MiB over the network for 1,006.8 MiB of entries (0.16), with 0 bad chunks. ccache + slicecache: 40.8 s and 104.3 s of CPU, 169.3 MiB for 1,022.6 MiB (0.17), 0 bad chunks.

## Out of the box

The arms above give stock sccache and stock ccache their best setup for a second folder. These four arms use each tool out of the box: an empty config file, no `base_dir`, no `SCCACHE_BASEDIRS`, no `-ffile-prefix-map` in the flags, and the default cache size, compression, hash_dir and direct (preprocessor cache) mode. Only the cache folder, the config file and the server socket are in the work folder, and the sccache server runs in the foreground as above. The steps are cold and folder (the same git worktree as above), each one time, on the Mac, on 2026-12-24 after the matrix above. The limits are the same (4 jobs, nice 15). Another agent ran on the Mac at the same time; the load average was 30 to 50. Code: `cmake-front.sh` with `REF_DEFAULT=1`, at commit `05ae158`. The rows are the last four of [c-sqlite.jsonl](c-sqlite.jsonl) and [cpp-abseil.jsonl](cpp-abseil.jsonl).

| Project | Arm | Step | Hits | Misses | Not cacheable | Wall (s) | CPU (s) | of it cache server (s) | Cache on disk (MiB) | Tests passed | Objects with a path of the first folder | Objects with the path of their own folder | Load before, after |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| SQLite | plain ccache (default) | cold | 0 | 102 | 1 | 29.3 | 63.6 | - | 11.2 | - | - | - | 34.24, 31.58 |
| SQLite | plain ccache (default) | folder | 0 | 102 | 1 | 31.0 | 65.0 | - | 15.6 | 12 of 12 | 0 of 102 | 70 of 102 | 30.86, 35.49 |
| SQLite | plain sccache (default) | cold | 0 | 102 | 1 | 33.8 | 65.4 | 45.3 | 5.7 | - | - | - | 37.3, 38.01 |
| SQLite | plain sccache (default) | folder | 2 | 100 | 1 | 28.4 | 58.7 | 40.1 | 11.4 | 12 of 12 | 1 of 102 | 69 of 102 | 38.25, 34.68 |
| abseil | plain ccache (default) | cold | 2 | 437 | 0 | 447.3 | 1543.2 | - | 162.7 | - | - | - | 32.24, 32.67 |
| abseil | plain ccache (default) | folder | 2 | 437 | 0 | 434.3 | 1719.2 | - | 318.6 | 358 of 359 (1) | 0 of 439 | 438 of 439 | 31.51, 49.96 |
| abseil | plain sccache (default) | cold | 2 | 437 | 0 | 405.3 | 1637.5 | 1502.4 | 208.0 | - | - | - | 32.31, 39.74 |
| abseil | plain sccache (default) | folder | 6 | 433 | 0 | 409.4 | 1637.0 | 1510.4 | 414.3 | 359 of 359 | 4 of 439 | 434 of 439 | 37.46, 36.01 |

(1) The same macOS test failure as in the abseil table above.

- Out of the box, the second folder got almost no hits from the first folder: ccache 0 of 102 (SQLite) and 2 of 439 (abseil, the two compiles with the same key, as in the cold build), sccache 2 of 102 and 6 of 439. Thus the folder step used about the CPU time of the cold step: SQLite 65.0 s against 63.6 s (ccache) and 58.7 s against 65.4 s (sccache), abseil 1,719 s against 1,543 s and 1,637 s against 1,638 s. With the setup for a second folder (the tables above), the same step got all hits with 16 to 19 s (SQLite) and 129 to 150 s (abseil). slicecache does the path setup itself and also got all hits there.
- Stock sccache gave hits with the paths of the first folder: `opcodes.o` in SQLite (1 of its 2 hits), and the 4 googletest objects in abseil (googletest is outside the two folders). ccache gave no such objects. Its `hash_dir` setting (on by default) puts the current folder in the key when there is debug info.
- Each folder adds its own entries. After the second folder, the cache on disk is 1.4 to 2.0 times the cold figure (1.4 is ccache in SQLite, where the fixed files of the ccache folder are a large part). 69 to 70 of 102 objects (SQLite) and 434 to 438 of 439 (abseil) hold the absolute path of their own folder, so a machine with another path also cannot share them.

## Notes

- **Peer runs.** The work folders of A and B have different paths and lengths (`cmeas/<project>-peer-a` and `cmeas/<project>-peer-machine-b`). googletest is at the same path on both machines, because its headers are outside the abseil root. The Linux load columns are the load of machine B. The load of the Mac during the peer steps was 9 to 21.
- **The helper of ccache.** ccache starts `ccache-storage-slicecache`, and the helper stays after the compile, so `/usr/bin/time` does not count its CPU time. The server of slicecache, which keeps the entries, is counted.
- **ccache versions.** The Mac uses ccache 4.14.3 (the installed one). The Linux machines use the pinned ccache 4.14.4 that `cmake-peer.sh` downloads and checks by its SHA-256.
- **A step that ran two times.** The first SQLite peer step of slicecache stopped after the build on B and gave no row: with `pipefail`, `make --version | head -1` can stop GNU make 4.3 before it writes all its text (25 of 300 tries on B). Commit `44cf63b` reads the versions with `sed -n 1p`. The step then ran again (A cold, B peer, B no cache); those three rows are in the table.
- **Server start.** `cmake-front.sh` now waits until the timed server answers before it zeroes the stats. Before, `--zero-stats` could start a second server first, and then the timed server stopped at once and its CPU time was lost. A dry run before this matrix showed this one time.
- To run again: `WORK=<folder> PROJECT=sqlite|abseil WARM_RUNS=1 SCCACHE_REF_BIN=<stock sccache> scripts/measure/cmake-front.sh ident nocache cold warm folder ccache-ref ccache-cold ccache-warm ccache-folder`, then the same with `sccache-ref` as the only step. For abseil, set `ABSEIL_COMMIT=c74b5eef58a62c50fff819c69773e93ef9afd356` (c1 is then `0421b82`). For the peers: `PEER_RUNS=1 PEER_LOCAL=0 cmake-peer.sh peer <project>` and `PEER_RUNS=1 cmake-peer.sh peer-ccache <project>`. For the arms out of the box, set `REF_DEFAULT=1` and use a new work folder: `cmake-front.sh ccache-ref-cold ccache-ref-folder`, then `cmake-front.sh sccache-ref-cold sccache-ref-folder`.
