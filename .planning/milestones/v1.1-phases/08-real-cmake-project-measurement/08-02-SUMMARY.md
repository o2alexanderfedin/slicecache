---
phase: 08-real-cmake-project-measurement
plan: 02
subsystem: measurement
tags: [measurement, cmake, sccache, ccache, clang2rust, macos]
status: complete
provides:
  - scripts/measure/cmake-front.sh profile clang2rust and the ccache reference arm (ccache-ref)
  - docs/measurements/cmake-front/clang2rust-macos.jsonl (totals only)
  - docs/measurements/cmake-front.md section "clang2rust on macOS"
affects: [08-03 Linux and peer run, 09-06 ccache arm]
requirements-completed: [CMEAS-01]
---

# 08-02 Summary: clang2rust on macOS

## Results (src part, 377 compiles, both arms)

| | slicecache | ccache 4.14 |
|---|---|---|
| Warm hits | 377 / 377 (two builds) | 377 / 377 (two builds) |
| Other folder (worktree) | 375 / 377 | 375 / 377 |
| Disk for one build | 1,719 MiB | 1,929 MiB |
| Cold CPU | 9,419 s | 8,983 s |

- Per-file zstd-1 baseline: 1,927 MiB, so the store is 11% smaller.
- The 2 misses in the other folder use a `-D` path of the build folder in the code. Neither cache can share them.
- ccache used direct mode for only 32 of 377 hits: LLVM 22 headers contain `#embed`, and ccache then turns direct mode off.
- Series c2 to c4: 1, 1 and 2 misses.

## Tests pass (1,141 compiles, slicecache only, partial)

- Cold, then two warm builds with 1,140 / 1,140 hits. The store keeps 17,958 MiB of entries in 3,254 MiB (baseline 3,711 MiB).
- A warm build still takes 22 to 24 minutes: links of the test programs.
- The folder, series and ccache steps of this pass were stopped by owner decision (2026-12-23). They needed about 5 more hours at 4 jobs, and they repeat the src results.

## Deviations

- The tests pass is partial (see above). Its rows are marked not valid: one compile was neither a hit nor a miss in the server stats; no build failed.
- All builds: 4 jobs at nice 15 on the shared Mac (load 17 to 72). The times compare the arms; they are not absolute figures.
