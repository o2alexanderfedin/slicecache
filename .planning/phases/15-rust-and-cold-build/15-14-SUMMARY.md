---
phase: 15-rust-and-cold-build
plan: 14
subsystem: measurement
tags: [rust-02, slicefs, jobserver, stop-rule, edit-loop, gap-closure]
status: complete
requires:
  - phase: 15-rust-and-cold-build
    provides: "plan 15-12: release programs of a80da4b in profile-15c (fd passing of the jobserver of cargo)"
  - phase: 15-rust-and-cold-build
    provides: "plan 15-13: pair_verdict cold-rust-rest, COLD_RUST_STOP=rest, the round-2 rules in profile.md"
provides:
  - "docs/measurements/profile/slicefs-15c.jsonl: 2 SliceFS pairs (4 rows) with the fd-passing programs"
  - "docs/measurements/profile/slicefs-15c-edit.jsonl: the round-2 edit loop (edit, nocache-base, nocache-edit)"
  - "profile.md subsection 'RUST-02 with the jobserver of cargo'; matrix pointer; RUST-02 complete"
affects: [RUST-02, phase-15-verification]
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - docs/measurements/profile/slicefs-15c.jsonl
    - docs/measurements/profile/slicefs-15c-edit.jsonl
    - .planning/phases/15-rust-and-cold-build/15-14-SUMMARY.md
  modified:
    - docs/measurements/profile.md
    - docs/measurements/matrix/rust.md
    - .planning/REQUIREMENTS.md
decisions:
  - "15-14: RUST-02 is met with 2 SliceFS pairs: J 3.05 and 3.06 (limit 4.2), no rated stage shows a cause, combined G wall rest +3.5% (limit +5%); the one-job rule of 15-07 with the fd passing of 15-11 is the shipped design"
  - "15-14: a sample with fewer than 4,000 busy samples would give no CPU estimate from the sample (hashing, cache write, put rows; wall limit only); fixed before the numbers were read, not needed because both samples had more than 11,000 busy samples"
requirements-completed: [RUST-02]
metrics:
  duration: "about 57 minutes (09:42 to 10:39 local time); the timed runs took 50 minutes"
  completed: 2026-12-31
estimate:
  tokens: 100000
  tasks: 3
actuals:
  tokens: 9500     # chars/4 over the diff of the plan (37,885 characters)
  tasks: 3
  commits: 4       # git rev-list --count 381a46d..1c59724; the SUMMARY commit comes after plan_head_after
plan_head_before: 381a46d565ed641b59276cfe95caed7c81c3d648
plan_head_after: 1c5972429696b68cc0e6146f4aea1207638c3715
---

# Phase 15 Plan 14: SliceFS pairs and edit loop with the jobserver of cargo Summary

**RUST-02 is met. With the jobserver of cargo for the rustc of the server, 2 SliceFS pairs give J = 3.05 and 3.06 (limit 4.2). No rated stage shows a cause. The combined G wall rest is +3.5% (limit +5%), and the stop rule says stop after pair 2. The one-job rule of plan 15-07 with the fd passing of plan 15-11 is the shipped design.**

## Runs

| Run | Time (UTC) | Result |
|---|---|---|
| `profile.sh pair-smoke` (harness test, tiny projects) | 17:43Z to 17:45Z | exit 0; rust edit rows: `edit` compiled_units 1, hits 0, misses 2; `nocache-edit` compiled_units 1, no `hits`; `nocache-base` 2; `<run>/rust/store` exists; the source is clean |
| `PROFILE_DRY_RUN=1 profile.sh cold-rust` | 17:45Z | pair 1 ORDER=ba, nocache then cold (20 + 30 min), rows to slicefs-15c.jsonl |
| `measure_gate 55 --no-wait` | 17:45Z (09:45 local) | 0 (load 75.46, no wait) |
| `profile.sh cold-rust` (pair 1, ba) | 17:45:32Z to 18:03:32Z | exit 0; 2 rows, slicecache first, BIN_COMMIT a80da4b, pair_mode cold-rust-rest; busy samples 11,593 |
| `PROFILE_DRY_RUN=1 profile.sh edit-rust` and `measure_gate 35 --no-wait` | 18:04Z | edit then nocache-edit, work folder `cold-rust/rust`, rows to slicefs-15c-edit.jsonl; gate 0 (load 58.78) |
| `profile.sh edit-rust` | 18:04:21Z to 18:16:42Z | exit 0; rows edit, nocache-base, nocache-edit |
| `pair_verdict` (last line), dry run, `measure_gate 55 --no-wait` | 18:17Z | `next: pair 2 ORDER=ab`; dry run "cold then nocache"; gate 0 (load 66.88) |
| `profile.sh cold-rust` (pair 2, ab) | 18:17:31Z to 18:35:56Z | exit 0; 2 more rows, slicecache first; busy samples 12,428; `next: stop` |

Each step ran one time. No step was refused, failed or run again. No FORCE=1. All builds used 4 jobs at nice 15 in the profile-15c sandbox. No run was in the quiet hours. The BIN_COMMIT diff check passed before pair 1 and before pair 2.

## Numbers

| Item | Pair 1 (ba) | Pair 2 (ab) |
|---|---|---|
| No cache: wall s, CPU s, CPU s per wall s, mean load | 488.47, 1,778.79, 3.64, 99.08 | 524.73, 1,781.32, 3.39, 74.10 |
| slicecache cold: wall s, CPU s, CPU s per wall s, mean load | 565.52, 2,031.19, 3.59, 93.06 | 557.56, 2,013.25, 3.61, 74.44 |
| Raw G wall / G cpu (not used) | +15.8% / +14.2% | +6.3% / +13.0% |
| Condition 1: J | (1,868.08 − 104.42 − 40.17) / 565.52 = 3.05 | (1,850.45 − 107.07 − 39.35) / 557.56 = 3.06 |
| Busy samples | 11,593 | 12,428 |
| E (s, share of the no-cache wall) | 37.46, 7.67% | 38.26, 7.29% |
| G wall rest | +8.11% | −1.03% |
| Pair load difference (flag) | 6.02 (no) | 0.34 (no) |

Verdict lines (`verdict-pair2.txt`):

```text
pair 1 ORDER=ba: G cpu +14.2% (repeats), G wall +15.8% (repeats), G wall rest +8.1% (cannot tell)
pair 2 ORDER=ab: G cpu +13.0% (repeats), G wall +6.3% (cannot tell), G wall rest -1.0% (noise)
combined (2 usable, mean): G wall rest +3.5% (noise)
verdict: condition 3 holds
next: stop
```

Rated stages (the mean of 2 pairs; both samples have at least 4,000 busy samples):

| Stage | Share of the cold CPU | Elapsed sum / 4, share of the cold wall | Shows a cause |
|---|---|---|---|
| File-names run | 1.48% | 1.77% | no |
| Extern hashing | 0.10% | 0.54% | no |
| Source hashing | 0.01% | 0.03% | no |
| Server own `key` region | 1.52% | – | no |
| Server own `other` region | 1.71% | – | no |
| Server own `extract` region | 0.00% | – | no |
| Dep-info run (reported only) | 3.92% | 4.71% | yes, reported only (RUST-03 deferred) |
| Compile, key | – | – | not rated |

SliceFS store work (reported only): cache write 1.48% CPU and 1.52% wall, put write 1.32% and 1.34%, put sync 0.13% and 0.02%, regions `store_write` 1.32%, `sync` 0.13% and `index` 0.02%. None passes the limits, so the zstd-level sentence was not written.

Edit loop (reported, not rated): edit (slicecache) 109.09 s wall, 443.00 s CPU, 3 units, 0 hits / 109 misses; nocache-base 508.50 s, 261 units; nocache-edit 98.29 s, 378.48 s CPU, 3 units. G wall +11.0% and G cpu +17.0% (round 1: +32.3% and +16.4%). The slicecache step ran at the higher mean load (104.44 against 67.55).

Conditions: 1 holds, 2 holds, 3 holds. RUST-02: complete (REQUIREMENTS.md `[x]` and traceability row `Complete`, with the round-2 note line).

## Deviations from Plan

None - plan executed exactly as written.

Notes:
- The rating helper (a script outside the repo, `/tmp/calc15c/calc.py`) was checked against the round-1 rows (it gives the round-1 numbers of profile.md exactly). Its thin-sample and rated-set rules were fixed before the pair-1 numbers were read.
- The edit rows have no `bin_commit` field, as in round 1 (the edit-rust mode does not write it).
- The rows record Rust 1.100.1, the toolchain of SliceFS `v2.8.2`. The programs of slicecache were built with Rust 1.101.0 (plan 15-12).
- `commits: 4` is `git rev-list --count 381a46d..1c59724` at the time of the SUMMARY. The SUMMARY commit comes after `plan_head_after`.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: docs/measurements/profile/slicefs-15c.jsonl (4 rows), docs/measurements/profile/slicefs-15c-edit.jsonl (3 rows), the profile.md subsection, the rust.md pointer, the REQUIREMENTS.md note
- FOUND: 61b52ed, 006557b, f020378, 1c59724 (ancestors of HEAD, pushed to origin/feature/phase-15-rust-cold-build)
- The rows of earlier rounds are unchanged (`git diff --quiet 608c4a4 HEAD -- slicefs-15.jsonl slicefs-15b.jsonl slicefs-15b-edit.jsonl`); profile.md has 0 removed lines against 608c4a4; no `/Users/` text in the rows files
