---
phase: 15-rust-and-cold-build
plan: 05
subsystem: measurement
tags: [rust-02, rust-01, slicefs, cold, pair, profile]
status: complete
requires:
  - "15-01: profile.sh mode cold-rust, pair_run, pair_copy, pair_verdict, the stage rule"
  - "15-02: bin.env and the release programs at BIN_COMMIT 89b2258"
  - "15-03: the profiled no-cache arm with the same wrapper link"
  - "15-04: the end of the SQLite pair (no other measurement ran)"
provides:
  - "docs/measurements/profile/slicefs-15.jsonl: the two rows of the SliceFS cold pair"
  - "docs/measurements/profile.md: Results: Rust cold build of SliceFS (RUST-02) and Results: Rust input digests (RUST-01)"
  - "docs/measurements/matrix/rust.md: a pointer to the RUST-02 result"
  - ".planning/REQUIREMENTS.md: a note under RUST-02 (measured on SliceFS)"
affects: [15-06, "gap closure of Phase 15"]
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - docs/measurements/profile/slicefs-15.jsonl
    - .planning/phases/15-rust-and-cold-build/15-05-SUMMARY.md
  modified:
    - docs/measurements/profile.md
    - docs/measurements/matrix/rust.md
    - .planning/REQUIREMENTS.md
decisions:
  - "RUST-02: the Rust cold overhead of slicecache over no cache on SliceFS is +272.20 s of CPU (G cpu +16.6%); by the stage rule the dep-info run (5.56%) and the file-names run (2.27%) show a cause"
  - "RUST-02: the dep-info run is reported only (stock sccache does the same run; a persisted memo is RUST-03, deferred); the file-names run is a gap for a gap-closure plan"
  - "RUST-02 stays open in REQUIREMENTS.md: 'reduced where a stage shows a cause' is not done while the file-names gap is open"
  - "RUST-01: no digest cache is built; BLAKE3 in the key of the new cold row is 2.44 s, 0.13% of the cold CPU, below the 2% limit"
metrics:
  duration: "about 18 minutes (22:17 to 22:35 local)"
  completed: 2026-12-30
actuals:
  tokens: 4500
  tasks: 3
  commits: 3
plan_head_before: e04b4a4abaf8207a46baea82e60eb5d4e5d6bea3
plan_head_after: 059a086b62a1aa705e29cdabaef6f495748a70fa
---

# Phase 15 Plan 05: SliceFS cold pair (RUST-02, RUST-01) Summary

**One SliceFS pair (no cache first, then slicecache cold) gave a Rust cold overhead of +272.20 s of CPU (1,911.69 s against 1,639.49 s, G cpu +16.6%). By the stage rule two stages show a cause: the dep-info run (estimated 106.33 s, 5.56% of the CPU; reported only, RUST-03) and the file-names run (estimated 43.42 s, 2.27%; a gap). Put sync is no longer a cost (median 0.243 ms, sum 0.81 s, against 866.8 s in Phase 11). RUST-01: BLAKE3 in the key is 0.13% of the cold CPU, so no digest cache is built.**

## The pair

- Command: `bash -c 'set -a; . $HOME/slicecache-measure/profile-15/bin.env; set +a; export PROFILE_ROOT=$HOME/slicecache-measure/profile-15; . scripts/measure/lib.sh; measure_gate 55 --no-wait || exit 9; EXPECT_SLICEFS_NOCACHE=20 EXPECT_SLICEFS_COLD=30 SAMPLE_AT=120 SAMPLE_SECS=30 bash scripts/measure/profile.sh cold-rust'`, as a background command, log in `$PROFILE_ROOT/cold-rust/driver-pair1.log`.
- Before it: `git diff --quiet $BIN_COMMIT HEAD -- crates third_party Cargo.toml Cargo.lock` passed; `measure_gate 55 --no-wait` returned 0 (load 28.57); a dry run named pair 1 ORDER=ba.
- Time: 22:17:39 to 22:30:54 local (06:17Z to 06:31Z), exit 0. Each arm passed the gate (load 28.96 and 72.57). The pair took 13 minutes, not the 55 that the plan expected.
- Both rows: `jobs` 4, `nice` 15, `pair_n` 1, `pair_order` ba, `valid` true, `profile.valid` true, Rust 1.100.1, `bin_commit` 89b2258. The slicecache row has `profile.stages.all.sync` and `profile.sample.regions`. No `/Users/` text in the rows.

| Arm | Wall s | CPU s | Server own s | Compiler s | Load before / after | Mean load |
|---|---|---|---|---|---|---|
| no cache (first) | 426.58 | 1,639.49 | – | – | 28.96 / 75.58 | 52.27 |
| slicecache cold (565 misses) | 341.55 | 1,911.69 | 88.94 | 1,761.16 | 72.57 / 115.59 | 94.08 |

`verdict-pair1.txt`:

```text
pair 1 ORDER=ba: G cpu +16.6% (repeats), G wall -19.9% (no gap)
combined (1 usable, one): G cpu +16.6% (repeats), G wall -19.9% (no gap)
verdict: not used (RUST-02 uses the stage rule)
next: stop
```

Both rows have the pair load flag (mean loads differ by 41.81). The G wall of −19.9% is not a gain: the cold arm ran at almost twice the load. `rust-matrix.sh` runs itself under nice 15 (`exec nice -n ...` at line 49), so the server and the builds of both arms ran at nice 15. The cold arm used 5.6 CPU seconds per wall second (1,911.69 / 341.55), no cache 3.8 (1,639.49 / 426.58), so `-j 4` did not limit the two arms in the same way: the fork server makes its own jobserver with `num_cpus` tokens (`third_party/sccache/src/jobserver.rs`, `Client::new`, line 85) and gives them to the rustc runs that it starts, while in the no-cache arm rustc gets the 4 tokens of cargo. This is a likely cause of the lower wall and of a part of the extra rustc CPU; the rows do not show how much.

## RUST-02 stage results

| Stage | Estimated CPU s | CPU share | Wall share (sum / 4) | Shows a cause | Conclusion |
|---|---|---|---|---|---|
| Dep-info run | 106.33 | 5.56% | 7.09% | yes | reported only (RUST-03) |
| File-names run | 43.42 | 2.27% | 2.89% | yes | gap (below) |
| Extern hashing | 2.32 | 0.12% | 0.83% | no | – |
| Source hashing | 0.12 | 0.01% | 0.04% | no | – |
| Cache write | 18.35 | 0.96% | 2.34% | no | – |
| Put write | 14.40 | 0.75% | 1.97% | no | – |
| Put sync | 3.76 | 0.20% | 0.06% | no | – |
| `key` region (server own) | 37.30 | 1.95% | – | no | largest stage below the limits |
| `other` region (server own) | 33.29 | 1.74% | – | no | – |
| Compile, key | – | – | – | not rated | – |

Split of the extra 272.20 s of CPU: server own 88.94 s, extra rustc 149.75 s (dep-info 106.33 and file-names 43.42, an estimate in proportion to the elapsed sums), client 30.59 s, build other 2.92 s.

## Gaps for /gsd-plan-phase 15 --gaps

1. **RUST-02: the file-names run.**
   - Numbers: n 496, elapsed sum 39.53 s, mean 79.7 ms, p90 97.1 ms; estimated CPU 43.42 s = 2.27% of the 1,911.69 s cold CPU (limit 2%); wall share 2.89% (limit 5%).
   - Caveat: the estimate splits the extra rustc CPU (149.75 s) by elapsed sums, and that CPU is more than the elapsed sum of the dep-info and file-names runs (136.35 s). If each run uses one thread, part of the extra rustc CPU comes from elsewhere: the higher load of the cold arm (mean 94.08 against 52.27) or the jobserver of the server (next item). By its elapsed sum alone, the file-names run is at most 2.07% of the cold CPU. The rule was set before the run, so the rating stays "yes".
   - A second candidate for the excess: the jobserver of the server has `num_cpus` tokens, not the 4 of cargo, so the rustc runs of the cold arm can use more threads (see "The pair"). An after-fix row must take this into account.
   - Changes that research Q2 names (both not checked): have rustc print the file names in the dep-info run, or let the fork compute the output names itself, so the separate `rustc --print file-names` run goes away.
   - The fix needs an after-fix cold row of the same pair shape (`profile.sh cold-rust`: no cache, then slicecache cold, SliceFS v2.8.2, 4 jobs at nice 15) to show the effect.
   - The fix is in `third_party/sccache` (the fork), so it changes BIN_COMMIT and needs a new release build first.

No RUST-01 gap: the BLAKE3 share is 0.13%, below 2%.

## RUST-01 check

| Number | Value |
|---|---|
| `check` samples in region `key` | 131 |
| Busy samples | 4,774 |
| Server own CPU of the slicecache row | 88.94 s |
| Estimated BLAKE3 CPU in the key | 2.44 s |
| Share of the cold CPU (1,911.69 s) | 0.13% |
| Branch | below 2%: "No digest cache is built.", no revisit |

## Requirements

- RUST-01: marked complete. The report gives the numbers, and the condition of the requirement ("if MEAS-04 shows hashing as a real cost") is not met, so no digest cache is built.
- RUST-02: left open. It was measured on SliceFS and split by stage, but "reduced where a stage shows a cause" is not done while the file-names gap is open. A gap-closure plan closes it.
- The requirement text of RUST-02 is not changed; the note line is under it.

## Tasks

| Task | Commit | What |
|---|---|---|
| 1 | 946e5cf | `docs/measurements/profile/slicefs-15.jsonl`: the two rows of the pair |
| 2 | a0c7641 | profile.md RUST-02 section; matrix/rust.md pointer; REQUIREMENTS.md note |
| 3 | 059a086 | profile.md RUST-01 section |

## Verification

- Task 1 automated check: prints 2, exit 0.
- `grep -c "results-rust-cold-build-of-slicefs-rust-02" docs/measurements/matrix/rust.md`: 1.
- `grep -c "no longer exists" .planning/REQUIREMENTS.md`: 1.
- The RUST-02 requirement line (exact text): 1.
- `grep -c "slicefs-15.jsonl" docs/measurements/profile.md`: 2 (the RUST-02 and RUST-01 sections).
- `grep -c "^Phase 15: not measured yet\.$" docs/measurements/profile.md`: 1 (only COLD-01).
- The RUST-01 section check (`4.8%`, "No digest cache is built.", no "not measured yet"): 1.

## Deviations from Plan

1. **The pair ran in 13 minutes, not 30 to 50.** No cache took about 7 minutes and slicecache cold about 6 minutes. No change to the plan.
2. **The stage table rates the hashing CPU by a split.** The plan gives one estimate for extern and source hashing together (the `check` samples of the `key` region). I split the 2.44 s between them in proportion to their elapsed sums, the same method as the dep-info and file-names split. Both are far below the limit, so the ratings do not depend on it.
3. **Put total is not a row of the stage table.** It is the same work as cache write (sum 32.12 s against 31.97 s) and has no separate CPU estimate.

4. **The metadata commit b9a2794 has no `Co-Authored-By` line.** `gsd-tools query commit` did not add it. It was pushed before I saw it, and a force push of this branch is not allowed, so it stays. The later commit that names the jobserver has the line.

## Known Stubs

None.

## Threat Flags

None. Each arm ran in its own sandbox under `$PROFILE_ROOT/cold-rust` with programs from bin.env; the owner's slicecache, store, config and port 4226 were not used.

## Self-Check: PASSED

- FOUND: docs/measurements/profile/slicefs-15.jsonl, this SUMMARY
- FOUND: commits 946e5cf, a0c7641, 059a086
