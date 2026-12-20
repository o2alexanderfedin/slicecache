---
phase: 03-sccache-storage
verified: 2026-12-20
status: gaps_found
score: 4/5 criteria met, 1 half met
---

# Phase 3: Verification

Checked by the session that built the phase, not by an independent verifier. All 231 tests of the workspace passed on `da092c5`, also with slicecache as their own build cache.

| # | Success criterion | Status | Evidence |
|---|---|---|---|
| 1 | A second clean build gets its hits from slicecache, in one process | Met | `a_second_clean_build_gets_the_libraries_from_slicecache` |
| 2 | Entries are not compressed by sccache; warm builds are measured | Met | `plain_entries()` in `slicecache-sccache`; `docs/measurements/sccache-front.md`, with incremental on and off |
| 3 | A local cache with no peers keeps each chunk one time | Met | Daily use: 1,246 MB of entries in 321 MB of disk |
| 4 | A fault is a miss, never a build error | Met | 10 and more tests in `crates/slicecache/tests/sccache.rs`: killed server, damaged index and data, wrong settings, no server |
| 5 | slicecache and SliceFS are built through slicecache every day | Half met | slicecache: yes, 53 s to 14 s. SliceFS: not yet |

**Open:** the daily use on SliceFS (SCC-05). It blocks no later phase.
