---
phase: 15-rust-and-cold-build
plan: 04
subsystem: measurement
tags: [cold-02, sqlite, ccache-helper, pair, profile]
status: complete
requires:
  - "15-01: pair_run, pair_copy and pair_verdict (profile.sh mode cold-ccache)"
  - "15-02: bin.env and the release programs at BIN_COMMIT 89b2258"
  - "15-03: the record check and the helper object in the ccache-helper row"
provides:
  - "docs/measurements/profile/sqlite-ccache-15.jsonl: the rows of SQLite ccache cold pair 1"
  - "docs/measurements/profile.md: Results: SQLite ccache cold (COLD-02)"
  - "docs/measurements/matrix/c-cpp.md: one pointer sentence to the new result"
affects: [15-05, 15-06]
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - docs/measurements/profile/sqlite-ccache-15.jsonl
    - .planning/phases/15-rust-and-cold-build/15-04-SUMMARY.md
  modified:
    - docs/measurements/profile.md
    - docs/measurements/matrix/c-cpp.md
decisions:
  - "COLD-02: the SQLite ccache cold gap was noise (pair 1, G wall +1.9%); no cause remains; the 2026-12-24 gap came from the immediate put, which DUR-01 removed"
  - "The pending-log append inside the 'sync' stage is not a cause of a COLD-02 gap: all puts took 0.60 s, at most 0.15 s of wall over 4 jobs (0.47%)"
metrics:
  duration: "about 25 minutes (22:06 to 22:31 local)"
  completed: 2026-12-30
actuals:
  tokens: 3200
  tasks: 2
  commits: 2
plan_head_before: c6129980e7bc6fcef215e16348a57abafe91f6d4
plan_head_after: 28bdc80e4dae6a30d342b81131ac25bfc5dc7abb
---

# Phase 15 Plan 04: SQLite ccache cold pairs (COLD-02) Summary

**One A/B pair of the SQLite ccache cold build with lazy puts decided COLD-02: ccache + slicecache 31.59 s wall against 31.0 s for stock ccache (G wall +1.9%, G cpu -0.4%), so `pair_verdict` says "the gap was noise" and stops. No cause remains: the 59.1 s against 29.6 s gap of 2026-12-24 came from the immediate put, which DUR-01 removed.**

## The pair

- Command: `bash -c 'set -a; . $HOME/slicecache-measure/profile-15/bin.env; set +a; export PROFILE_ROOT=$HOME/slicecache-measure/profile-15; . scripts/measure/lib.sh; measure_gate 15 --no-wait || exit 9; bash scripts/measure/profile.sh cold-ccache'`, as a background command, log in `$PROFILE_ROOT/cold-ccache/driver-pair1.log`.
- Before it: `measure_gate 15 --no-wait` returned 0 (load 34.75, no wait); a dry run named pair 1 ORDER=ab.
- Time: 2026-12-31T06:07:29Z to 06:09:18Z (22:07 to 22:09 local), exit 0. Each arm passed the gate (load 44.29 and 39.88).
- Programs: slicecache 0.7.0 at BIN_COMMIT `89b2258` (`git diff --quiet $BIN_COMMIT HEAD -- crates third_party Cargo.toml Cargo.lock` passed), ccache 4.14.3. Both rows have `jobs` 4, `nice` 15, `load_before` and `load`, `valid` true, no pair flag.

| Arm | Wall s | CPU s | Helper CPU s | Server own s | Load before / after | Puts | Errors / timeouts | Sync p50 / p90 / max ms |
|---|---|---|---|---|---|---|---|---|
| ccache + slicecache (first) | 31.59 | 65.20 | 0.13 | 0.38 | 44.29 / 41.12 | 204 stored | 0 / 0 | 0.15 / 7.35 / 36.98 |
| stock ccache | 31.00 | 65.57 | – | – | 39.88 / 53.68 | – | – | – |

### verdict-pair1.txt (as it is)

```text
pair 1 ORDER=ab: G cpu -0.4% (noise), G wall +1.9% (noise)
combined (1 usable, one): G cpu -0.4% (noise), G wall +1.9% (noise)
verdict: the gap was noise
next: stop
```

The verdict line in profile.md is the same line, `verdict: the gap was noise`. No second pair ran, because pair_verdict said stop.

## The pending-log append (orchestrator check from 15-03)

The "sync" stage counts all of `commit_blob`; in lazy mode that includes `FilePendingLog::append`. I checked it against the raw records of the slicecache arm (`timings.jsonl`, interval = `at_us` to `at_us + total_us`) and its sample:

| Number | Value |
|---|---|
| Sync p50 / p90 / max | 0.15 / 7.35 / 36.98 ms (n 204) |
| Puts with sync above 1 ms / above 10 ms | 31 / 16 |
| Puts that overlap another put | 17 of 204 (at most 2 at the same time) |
| Sync of overlapping puts: p50 / p90 / max | 0.123 / 8.86 / 20.3 ms |
| Sync of puts that ran alone: p50 / p90 / max | 0.153 / 7.35 / 36.98 ms |
| Sum of put total / sum of sync | 0.600 s / 0.419 s |
| Wall time with at least one put running | 0.586 s |
| Upper limit of wall that puts hold compiles (put total sum / 4 jobs) | 0.150 s = 0.47% of the 31.59 s wall |
| `sync` sample region | 42 of 545 busy samples (7.7% of 0.38 s server own CPU, about 0.03 s = 0.05% of the row CPU) |

- A ccache put holds its compile, so the puts can hold at most 0.15 s of wall over 4 jobs. That is below the stage limit (5% of the wall), and the sync CPU is below 2% of the row CPU. So it is not a cause. The stage rule applies to COLD-02 only when the gap remains, and it does not.
- This row does not show the burst queueing of the 15-03 smoke run: few puts overlap, and the slowest syncs are in puts that ran alone. The sample shows that most samples of the append are in its `write()` call (109 and 74 samples on two threads), and few wait on its mutex (5 and 13). The rows do not show why one `write()` of the log can take tens of ms at a load of about 43.

## Hypotheses H1 to H7

The table in profile.md: H1 confirmed (sync p50 0.15 ms, G wall +1.9%); H2 refuted (0 errors, 0 timeouts, 0 fault lines, maximum write 15.3 ms); H3 refuted (1 helper start); H4 refuted because no gap remains (time in the engine outside write and sync 0.06 s for 204 puts; no hop time recorded); H5 refuted (write p90 1.56 ms); H6 refuted (helper CPU 0.13 s; no sample of the helper itself); H7 refuted with the note that the order was not tested (one pair, mean loads 42.7 and 46.8).

## Tasks

| Task | Commit | What |
|---|---|---|
| 1 | 0ecac32 | `docs/measurements/profile/sqlite-ccache-15.jsonl`: the two rows of pair 1 |
| 2 | 28bdc80 | profile.md "Results: SQLite ccache cold (COLD-02)"; the pointer sentence in matrix/c-cpp.md |

## Verification

- `pair_verdict ... | tail -1 | grep -c "^next: stop$"`: 1.
- The rows file: 2 rows, pair_n 1, slicecache row first, both `jobs` 4 and `nice` 15.
- `grep -c "^Phase 15: not measured yet\.$" docs/measurements/profile.md`: 3.
- `grep -c "results-sqlite-ccache-cold-cold-02" docs/measurements/matrix/c-cpp.md`: 1.
- `grep -c "sqlite-ccache-15.jsonl" docs/measurements/profile.md`: 1.
- `grep -c /Users/ docs/measurements/profile/sqlite-ccache-15.jsonl`: 0.
- "No cause remains." is in the COLD-02 section of profile.md, so no "Gaps" section is needed.

## Deviations from Plan

None - plan executed exactly as written. One note: the reference row has the label `step` "cold" and `arm` "ccache" (the names of cmake-front.sh for the stock arm); `pair_arm` "reference" marks it.

## Known Stubs

None.

## Threat Flags

None. Each arm ran in its own sandbox under `$PROFILE_ROOT/cold-ccache` with programs from bin.env; the owner's slicecache and port 4226 were not used.

## Self-Check: PASSED

- FOUND: docs/measurements/profile/sqlite-ccache-15.jsonl, docs/measurements/profile.md section, this SUMMARY
- FOUND: commits 0ecac32, 28bdc80
