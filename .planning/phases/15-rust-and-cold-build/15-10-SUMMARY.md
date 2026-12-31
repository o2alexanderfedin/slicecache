---
phase: 15-rust-and-cold-build
plan: 10
subsystem: measurement
tags: [rust-02, jobserver, sliceFS, gap-closure, edit-loop]
status: complete
requires:
  - "15-07: fork commit cedc5c97 (per-rustc jobserver with no free token)"
  - "15-08: release programs of BIN_COMMIT 67d63c8 in profile-15b"
  - "15-09: COLD_RUST_ROWS, profile.sh edit-rust and the 'Gap closure of RUST-02' rules"
provides:
  - "docs/measurements/profile/slicefs-15b.jsonl: the gap-closure pair (slicecache cold row first)"
  - "docs/measurements/profile/slicefs-15b-edit.jsonl: edit, nocache-base, nocache-edit"
  - "profile.md subsection 'RUST-02 after the jobserver fix'"
affects: [RUST-02]
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - docs/measurements/profile/slicefs-15b.jsonl
    - docs/measurements/profile/slicefs-15b-edit.jsonl
  modified:
    - docs/measurements/profile.md
    - docs/measurements/matrix/rust.md
    - .planning/REQUIREMENTS.md
decisions:
  - "15-10: RUST-02 stays Pending after the jobserver fix: condition 1 holds (J = 2.68), condition 2 fails (cache write 2.13% of the cold CPU) and condition 3 fails (G wall rest +8.08%)"
metrics:
  duration: "about 50 minutes (14:16Z to 15:06Z)"
  completed: 2026-12-31
estimate:
  tokens: 90000
  tasks: 3
actuals:
  tokens: 7100
  tasks: 3
  commits: 3
plan_head_before: 9079069137f99eb230b7da9b88ecc4cb3ccaaa79
plan_head_after: 68c749831b4970c9015c95188b96227baaac7feb
---

# Phase 15 Plan 10: SliceFS pair and edit loop after the jobserver fix Summary

**The jobserver fix holds: the cold arm now uses 3.14 CPU s per wall s (before 5.60), and J = 2.68 is below 4.2. But RUST-02 stays Pending. Cache write shows a cause (2.13% of the cold CPU, by the sample), and G wall rest is +8.08%, above +5%. That is the wall cost of the one-job rule.**

## Runs

| Run | Time (UTC) | Result |
|---|---|---|
| `profile.sh pair-smoke` (harness test, tiny projects) | 14:17Z to 14:19Z | exit 0; rust edit rows: `edit` compiled_units 1, hits 0, misses 2; `nocache-edit` compiled_units 1, no `hits` field; `nocache-base` 2; `<run>/rust/store` exists; the source is clean |
| `PROFILE_DRY_RUN=1 profile.sh cold-rust` | 14:19Z | pair 1 ORDER=ba, nocache then cold (20 + 30 min), rows to slicefs-15b.jsonl |
| `measure_gate 55 --no-wait` | 14:19:55Z (06:19 local) | 0 (load 277.98, no wait) |
| `profile.sh cold-rust` (the pair) | 14:20Z to 14:41Z | exit 0; 2 rows, slicecache first, BIN_COMMIT 67d63c8 |
| `PROFILE_DRY_RUN=1 profile.sh edit-rust` and `measure_gate 35 --no-wait` | 14:44Z | edit then nocache-edit, work folder `cold-rust/rust`, rows to slicefs-15b-edit.jsonl; gate 0 (load 141.92) |
| `profile.sh edit-rust` | 14:44Z to 15:00Z | exit 0; rows edit, nocache-base, nocache-edit |

Each step ran one time. No step was refused, failed or run again. No FORCE=1. All builds used 4 jobs at nice 15 in the profile-15b sandbox.

## Numbers

| Item | Value |
|---|---|
| No cache: wall, CPU, CPU s per wall s, mean load | 578.82 s, 1,828.30 s, 3.16, 189.82 |
| slicecache cold: wall, CPU, CPU s per wall s, mean load | 662.63 s, 2,082.16 s, 3.14, 104.64 |
| Pair load difference | 85.18 (flag; the cold arm had the lower load) |
| Raw G wall / G cpu (`pair_verdict`) | +14.5% / +13.9% |
| Condition 1: J = (1,918.84 − 106.21 − 38.48) / 662.63 | 2.68 (limit 4.2; first pair 4.76): holds |
| Extra rustc CPU | 120.32 s (5.78%); dep-info estimate 88.32 s, file-names estimate 32.00 s |
| File-names run | 32.00 s, 1.54% of the CPU; 1.45% of the wall: no |
| Dep-info run | 88.32 s, 4.24%; 4.01%: yes (reported only, RUST-03 deferred) |
| Cache write | 44.33 s, 2.13%; 1.18%: yes |
| Other stages | all no (largest: put write and the `store_write` region, 40.75 s, 1.96%) |
| Condition 2 | fails (cache write) |
| Condition 3: E = (116.85 + 31.41) / 4 | 37.06 s, 6.40% of the no-cache wall |
| G wall rest = (662.63 − 578.82 − 37.06) / 578.82 | +8.08% (limit +5%): fails |
| Edit loop: edit (slicecache) | 146.75 s wall, 459.14 s CPU, 3 packages, 0 hits / 109 misses, mean load 185.95 |
| Edit loop: nocache-edit | 110.92 s wall, 394.44 s CPU, 3 packages, mean load 173.87 |
| Edit loop: G wall / G cpu | +32.3% / +16.4% (reported, not rated) |
| Edit loop: nocache-base (setup row) | 619.08 s wall, 1,858.06 s CPU, 261 packages |

The 3 compiled units of both rebuilds are the packages `slicefs`, `slicefs-cli` and `prolly-bench`. With `--all-targets` they gave 112 compile requests in the slicecache arm: 109 misses and 3 not cacheable (`slicefs-cli` has 82 test files).

RUST-02 status: Pending. Conditions: 1 holds, 2 fails, 3 fails.

## Remaining gap of RUST-02

- **Condition 2, cache write shows a cause.** The estimated CPU is 44.33 s, 2.13% of the 2,082.16 s cold CPU: the `store_write` (40.75 s), `sync` (3.50 s) and `index` (0.08 s) regions of the server own CPU (96.04 s). Its elapsed sum is 31.41 s (1.18% of the wall). The CPU estimate comes from a 30 s sample with 1,235 busy samples (4,774 in the first pair); the `store_write` share went from 16% to 42%. That is a note only; the rating stays. The gap-closure rules name no change for this stage. It needs its own analysis (lazy puts already apply: median put sync 0.24 ms).
- **Condition 3, G wall rest +8.08%.** The rest is 46.75 s of the 578.82 s no-cache wall. The cold arm was slower although its mean load was lower (104.64 against 189.82). The compile stage elapsed sum doubled (2,055.81 s against 1,036.63 s in the first pair): each rustc of the server now runs on one job. The rules name the fallback design: give each rustc of the server a share of cargo's jobserver, by (a) SCM_RIGHTS over the Unix socket, or (b) a token proxy in the client. The edit loop shows the same cost more clearly: G wall +32.3%.
- No fix is made in this plan.

## The `try_acquire` text of the fallback

profile.md says that the jobserver crate cannot take a token without a block from inherited pipe descriptors (`try_acquire` returns Unsupported). That is correct. 15-07 found that `try_acquire` also returns Unsupported on a client made by `Client::new` in jobserver 0.1.35, but that does not make the text wrong, so the report does not change it.

## Deviations from Plan

None. The plan was executed as written. The sentence about the sample size in the new subsection is a note, as the rules allow; it changes no rating.

## Safety

- The programs came only from `$HOME/slicecache-measure/profile-15b/bin.env` (BIN_COMMIT 67d63c8). The diff check against HEAD for crates, third_party, Cargo.toml and Cargo.lock passed.
- Nothing ran between 00:00 and 06:00 local time (the first gate at 06:19 local).
- The owner's slicecache, store, config and port 4226 were not used. No change to crates/ or third_party.
- slicefs-15.jsonl is unchanged (`git diff --quiet 69e6de9 HEAD` passes). The rows files contain no `/Users/` text.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: docs/measurements/profile/slicefs-15b.jsonl, docs/measurements/profile/slicefs-15b-edit.jsonl
- FOUND commits: b92e5ca, 6fbdbce, 68c7498 (ancestors of HEAD)
- Task 1, 2 and 3 automated checks: pass
