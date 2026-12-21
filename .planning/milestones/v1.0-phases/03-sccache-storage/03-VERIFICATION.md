---
phase: 03-sccache-storage
verified: 2026-12-21
status: passed
score: 5/5 criteria met
---

# Phase 3: Verification

Checked by the session that built the phase, not by an independent verifier. All 231 tests of the workspace passed on `da092c5`, also with slicecache as their own build cache.

| # | Success criterion | Status | Evidence |
|---|---|---|---|
| 1 | A second clean build gets its hits from slicecache, in one process | Met | `a_second_clean_build_gets_the_libraries_from_slicecache` |
| 2 | Entries are not compressed by sccache; warm builds are measured | Met | `plain_entries()` in `slicecache-sccache`; `docs/measurements/sccache-front.md`, with incremental on and off |
| 3 | A local cache with no peers keeps each chunk one time | Met | Daily use: 1,246 MB of entries in 321 MB of disk |
| 4 | A fault is a miss, never a build error | Met | 10 and more tests in `crates/slicecache/tests/sccache.rs`: killed server, damaged index and data, wrong settings, no server |
| 5 | slicecache and SliceFS are built through slicecache every day | Met | slicecache: yes, 53 s to 14 s. SliceFS: yes, see below |

## SliceFS (SCC-05), 2026-12-21

`slicecache setup` puts the wrapper in `~/.cargo/config.toml`, so every cargo project of the owner uses it; it is there since 2026-12-19. No `.cargo/config.toml` of SliceFS changes it. The owner's SliceFS tree was built through it on 2026-12-21: the debug build at 13:18 stored 128 entries in the updated slicecache (develop `e7238dd`).

Measured the same day on a clone of SliceFS `ad4351ad`, `cargo build --workspace` after `cargo clean` each time, on a machine under load 45 to 51:

| Run | Time | Cache |
|---|---|---|
| No cache (`RUSTC_WRAPPER=` empty) | 103 s | - |
| Warm, 1st | 34 s | 334 hits of 334 (263 Rust), 0 misses |
| Warm, 2nd | 20 s | 334 hits of 334, 0 misses |
| Another folder (a second clone) | 41 s | 334 hits of 334, 0 misses |

The first build of the clone, before its Rust entries were in the store, got 71 C and assembler hits and 266 Rust misses (131 s). Off with one line: `slicecache setup --off`. The record: `slicecache stats`.
