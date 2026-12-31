---
phase: 15-rust-and-cold-build
plan: 06
subsystem: measurement
tags: [cold-01, abseil, sccache, pair, profile]
status: complete
requires:
  - "15-01: pair_run, pair_copy and pair_verdict (profile.sh mode cold-abseil)"
  - "15-02: bin.env and the release programs at BIN_COMMIT 89b2258"
  - "15-03: stock sccache 0.21.0 rebuilt with rustc 1.101.0"
  - "15-05: the SliceFS pair ended (no other measurement runs)"
provides:
  - "docs/measurements/profile/abseil-15.jsonl: the rows of abseil cold pair 1"
  - "docs/measurements/profile.md: Results: abseil cold pairs (COLD-01)"
  - "docs/measurements/matrix/c-cpp.md: one pointer sentence to the new result"
affects: []
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - docs/measurements/profile/abseil-15.jsonl
    - .planning/phases/15-rust-and-cold-build/15-06-SUMMARY.md
  modified:
    - docs/measurements/profile.md
    - docs/measurements/matrix/c-cpp.md
decisions:
  - "COLD-01: the abseil cold gap was noise (pair 1, G cpu -3.6%, G wall -4.0%); the MEAS-02 cause, the immediate put sync, left the wall path with DUR-01 (sync sum 0.34 s against 71.8 s)"
  - "The jobserver effect of the Rust cold arm (5.6 CPU s per wall s) does not show in the abseil C/C++ arms: slicecache 3.91, stock sccache 3.89"
metrics:
  duration: "about 20 minutes (22:39 to 22:58 local)"
  completed: 2026-12-30
actuals:
  tokens: 4400
  tasks: 2
  commits: 2
plan_head_before: e93dd057c454891310ab076b812da15cdf393d58
plan_head_after: 21e654ad1892d8e343366c828b5338e51469b0be
---

# Phase 15 Plan 06: abseil cold pairs (COLD-01) Summary

**One A/B pair of the abseil cold build with lazy puts decided COLD-01: slicecache 407.46 s wall and 1,592.39 s CPU against 424.25 s and 1,651.11 s for stock sccache 0.21.0 (G wall -4.0%, G cpu -3.6%), so `pair_verdict` says "the gap was noise" and stops. The put sync that MEAS-02 named (71.8 s in the Phase 11 pair) is now 0.34 s.**

## The pair

Pair 1, ORDER=ab, 2026-12-31 06:39:44Z to 06:54:17Z (22:39 to 22:54 PST): slicecache 0.7.0 at `89b2258` first, then stock sccache 0.21.0. abseil `0421b82` (pin c74b5ee), 4 jobs at nice 15, 439 compiles, 2 hits, 437 misses in each arm, both rows valid, 0 cache errors.

| Arm | Wall s | CPU s | CPU s per wall s | Server own s | Compiler s | Mean load | Median put sync ms |
|---|---|---|---|---|---|---|---|
| slicecache | 407.46 | 1,592.39 | 3.91 | 13.57 | 1,446.47 | 47.51 | 0.194 |
| stock sccache 0.21.0 | 424.25 | 1,651.11 | 3.89 | 47.55 | 1,472.38 | 55.64 | – |

The pair has the load flag (difference 8.13, more than 8). The verdict uses the same G limits; the stock arm ran second at the higher load, which helps slicecache.

### verdict-pair1.txt (as it is)

```text
pair 1 ORDER=ab: G cpu -3.6% (noise), G wall -4.0% (noise)
combined (1 usable, one): G cpu -3.6% (noise), G wall -4.0% (noise)
verdict: the gap was noise
next: stop
```

The verdict line in profile.md is the same line, `verdict: the gap was noise`. No second pair ran, because pair_verdict said stop. The cold arm took 7 min 16 s and the stock arm 7 min 16 s, so the pair took 15 minutes, not the 26 minutes of Phase 11 (the load was 41 to 59, not 157 to 201).

## Jobserver check (orchestrator request from 15-05)

15-05 found that the fork server makes a jobserver with `num_cpus` tokens, and the Rust cold arm used 5.6 CPU seconds per wall second against 3.8 with no cache. In this C/C++ build both arms used about 3.9 CPU seconds per wall second (slicecache 1,592.39 / 407.46 = 3.91, stock 1,651.11 / 424.25 = 3.89). So the C/C++ arms do not show the effect. The rows agree with 4 parallel compiles in each arm: key + compile elapsed is 1,506.7 s with slicecache (/ 4 = 377 s of 407 s wall) and 1,579.2 s with stock (/ 4 = 395 s of 424 s wall). A likely reason is that ninja gives the 4 jobs and each compile runs one compiler process; the rows do not show the mechanism.

## The put path

The `sync` stage (all of `commit_blob`, which in lazy mode includes the pending-log append) sums to 0.34 s over 437 puts, median 0.194 ms, p90 0.632 ms, maximum 36.5 ms. In the Phase 11 pair it was 71.8 s, median 155.7 ms. The cache write sum is 5.32 s (Phase 11: 76.6 s; stock sccache now 0.39 s).

## Phase 15 results (all four result headings are filled)

- COLD-02 (15-04): the gap was noise (G wall +1.9%, G cpu -0.4%, one pair). Met.
- RUST-02 (15-05): measured on SliceFS and split by stage; the file-names run shows a cause (estimated 43.42 s, 2.27% of the cold CPU). Open until a gap-closure plan fixes it.
- RUST-01 (15-05): BLAKE3 share 0.13%, below 2%: "No digest cache is built." Met.
- COLD-01 (15-06): the gap was noise (G cpu -3.6%, G wall -4.0%, one pair). Met.

Gaps for /gsd-plan-phase 15 --gaps, from all plans:

- 15-04: none.
- 15-05: RUST-02, the file-names run (n 496, elapsed sum 39.53 s, estimated CPU 43.42 s = 2.27% of 1,911.69 s, wall share 2.89%). The fix is in `third_party/sccache` (new BIN_COMMIT, new release build) and needs an after-fix `profile.sh cold-rust` row. Also take into account the jobserver of the server (`num_cpus` tokens), a second candidate for the extra rustc CPU.
- 15-06: none.

## Tasks

| Task | Commit | What |
|---|---|---|
| 1 | a53ab3b | `docs/measurements/profile/abseil-15.jsonl`: the two rows of pair 1 |
| 2 | 21e654a | profile.md COLD-01 section; c-cpp.md pointer sentence |

## Verification

- `pair_verdict docs/measurements/profile/abseil-15.jsonl cold-abseil | tail -1`: `next: stop`.
- `grep -c "^Phase 15: not measured yet\.$" docs/measurements/profile.md`: 0.
- `grep -c "results-abseil-cold-pairs-cold-01" docs/measurements/matrix/c-cpp.md`: 1.
- `grep -c "abseil-15.jsonl" docs/measurements/profile.md`: 1.
- The rows file has 2 rows, pair 1, order ab, slicecache first; both have `jobs` 4, `nice` 15, `load_before`, `load`; the reference row has `cache_tool` "sccache 0.21.0 (stock)".
- Before the pair: bin.env programs run, SCCACHE_REF_BIN prints `sccache 0.21.0`, no diff from BIN_COMMIT in crates, third_party, Cargo.toml, Cargo.lock; `measure_gate 55 --no-wait` returned 0.

## Deviations from Plan

None - plan executed exactly as written. No code change; README not changed.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

- FOUND: docs/measurements/profile/abseil-15.jsonl
- FOUND: a53ab3b, 21e654a (ancestors of HEAD)
