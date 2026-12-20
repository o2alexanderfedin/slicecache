# Sharing and chunk size: measurements of 2026-12-18

These numbers support [Why slicecache](../why.md). Raw figures: [stores.csv](sharing-and-chunk-size/stores.csv) and [builds.csv](sharing-and-chunk-size/builds.csv).

## Chunk size

Store size in MiB, with zstd level 1 and the index included. The smallest store in each row is bold.

| Data | 1/2/8 | 2/4/16 | 4/8/32 | 8/16/64 | 16/32/128 | 64/256/1024 |
|---|---|---|---|---|---|---|
| Rust, aged sccache cache, decoded | 3,058 | 2,737 | 2,622 | **2,611** | 2,708 | 3,457 |
| Rust, 20 SliceFS commits, decoded | 556 | 499 | 471 | **462** | 464 | 494 |
| C/C++, part of a ccache folder, decoded | 6,104 | 5,675 | **5,537** | 5,589 | 5,728 | 6,388 |
| Go, 20 commits of `cli/cli` | 346 | **341** | 363 | 420 | 493 | 697 |
| Java, 20 commits of Apache Commons Lang, fixed timestamps | 1.43 | 1.14 | 1.00 | **0.98** | 1.24 | 2.87 |
| Java, the same, real timestamps | **8.5** | 9.4 | 10.0 | 10.3 | 10.3 | 10.2 |

Profiles are minimum/average/maximum chunk size in KiB.

New data that 19 more commits add to the store:

| Data | 2/4/16 | 4/8/32 | 8/16/64 |
|---|---|---|---|
| Rust | 255 MiB | 245 MiB | 243 MiB |
| Go | 170 MiB | 200 MiB | 257 MiB |

## Who gets cache hits

A clean build of SliceFS at one commit, `cargo build --workspace --all-targets`, 320 cacheable compiles, sccache 0.20.1. CPU time is the mean of 2 runs.

| Build | Hits | CPU seconds | Against no cache |
|---|---|---|---|
| No cache | - | 1,530 | - |
| Empty cache | 0 | 1,688 | +10% |
| Full cache, same folder | 320 | 1,026 | -33% |
| Full cache, other worktree | 290 | 1,353 | -12% |
| Full cache, other worktree, `SCCACHE_BASEDIRS` set | 309 | 1,241 | -19% |
| Full cache, other home folder | 41 | 1,704 | +11% |
| Full cache, other home folder, `SCCACHE_BASEDIRS` set | 262 | 1,370 | -11% |

Without tests (`cargo build --workspace`, one run, same folder): 623 CPU seconds with no cache, 164 with a full cache (-74%).

## `target/` folders

Complete `target/` folders of clean builds, stored together at 4/8/32.

| Stored together | Plain | In a SliceFS store |
|---|---|---|
| 1 worktree | 4,216 MiB | 957 MiB |
| 2 worktrees, same commit | 8,227 MiB | 972 MiB |
| 2 worktrees, about 10 commits apart | 8,353 MiB | 1,636 MiB |
| 3 worktrees, same commit, the third with another home folder | 12,446 MiB | 1,377 MiB |

## Limits

- One macOS machine under heavy load from other work. For this reason the build table shows CPU time, not wall time.
- The C/C++ data is 8 GiB of the newest ccache entries: 8 hours of work, mostly one project.
- The Java sample is small (2 MB for each commit) and its archives were made by a script, not by Gradle.
- JS/TS, .NET, Scala, CUDA and Docker were not measured. No network transfer was measured.
