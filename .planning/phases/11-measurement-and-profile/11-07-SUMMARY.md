---
phase: 11-measurement-and-profile
plan: 07
subsystem: measurement
status: complete
tags: [measurement, profile, clang2rust, slicefs, meas-03, meas-04]
requires:
  - "11-05: profile.sh c2r-hits and rust-warm, hits-fill and hits-warm, NO_TESTS"
  - "11-06: release binaries in w06/bin (built from c710465)"
provides:
  - "docs/measurements/profile/clang2rust.jsonl: hits-fill and hits-warm rows (no private names)"
  - "docs/measurements/profile/slicefs.jsonl: cold (fill) and warm rows"
  - "docs/measurements/profile.md: Results: clang2rust warm hits; Results: Rust warm build of SliceFS"
  - "docs/measurements/matrix/rust.md: a pointer to the split"
affects: []
tech-stack:
  added: []
  patterns:
    - "sandbox HOME with a symlink HOME/projects/clang2rust to the owner's repo, so that cmake-front.sh finds and clones it (read-only)"
    - "partial staging of one section of profile.md per task (git hash-object + update-index)"
key-files:
  created:
    - docs/measurements/profile/clang2rust.jsonl
    - docs/measurements/profile/slicefs.jsonl
  modified:
    - docs/measurements/profile.md
    - docs/measurements/matrix/rust.md
decisions:
  - "Owner (2026-12-27, about 14:20 local): fill choice sampled-fill (written to fill-choice.txt of both modes)"
  - "Executor: the sampled fill took 411 compiles and 2 h, not 64 compiles and 5 to 10 min; I let it run (killing it would burn the run-once marker and leave MEAS-03 open). Needs the owner's confirmation"
  - "No change to profile-build for __fcntl or __psynch_mutexwait: the report names these waits next to the shares (clang2rust: 56 lock waits and 47 fcntl, 4% of busy; SliceFS: 856 lock waits in other, 76 fcntl)"
  - "The 71 fewer Rust calls than the matrix are most likely the C compiles of the cc crate, which uses RUSTC_WRAPPER as a C wrapper only when its file stem is sccache; in profile mode the wrapper is client-time.sh"
metrics:
  duration: "about 2 h 45 min (14:23 to 17:08 local); clang2rust fill 2 h, hit set 1.7 min; SliceFS cold 20.5 min, warm 2 min"
  completed: 2026-12-27
estimate:
  tokens: 80000
  tasks: 3
actuals:
  tokens: 8200    # git diff 60025a7..9a85914 -- docs | wc -c = 32,779, / 4
  tasks: 3
  commits: 5
commits: 5   # git rev-list --count 60025a7..9a85914 (includes the first summary commit e8e9917; this update is not counted)
plan_head_before: 60025a79a3f667515a186e64438daf3fdb9c96b5
plan_head_after: 9a85914e07b8a5d169e5668ec3e0fe6985358b91
---

# Phase 11 Plan 07: clang2rust and SliceFS warm hits Summary

**One clang2rust hit set (64 hits of 16.6 MB mean) and one SliceFS warm build (494 hits) ran once each. A clang2rust hit costs 1.65 s of server time, of which 1.45 s is the preprocessor run of the key; in the server's own CPU the store read is 73%, and in it decode is 38% and check 20%. A Rust hit costs 0.49 s of server time, and the dep-info rustc run is 268 ms of the 273 ms key; the store read is 60 ms.**

## Fill choice and what ran

The owner chose `sampled-fill` (Task 1). Each step ran one time, behind `measure_gate <min> --no-wait`, with 4 jobs at nice 15 and no load wait:

| Mode | Step | Gate (min) | Start (UTC) | Wall (s) | Hits / misses | Load before / after (mean) | Row valid | Profile valid |
|---|---|---|---|---|---|---|---|---|
| c2r-hits | hits-fill | 20 | 22:36 | 7,179.2 | 0 / 411 | 148.1 / 262.2 (205.1) | no: `hits + misses != N - not_cached` (n is 64, 411 compiles) | yes |
| c2r-hits | hits-warm | 10 | 00:36 | 80.3 | 64 / 0 | 303.6 / 322.0 (312.8) | yes | yes |
| rust-warm | cold (fill) | 20 | 00:39 | 1,231.4 | 0 / 494 | 358.6 / 198.2 (278.4) | yes | yes |
| rust-warm | warm (NO_TESTS) | 10 | 01:00 | 123.3 | 494 / 0 | 198.7 / 270.6 (234.7) | yes | yes |

Preflight gates: 30 min before c2r-hits (load 134.4), 60 min before rust-warm (load 360.4). No refusal, no `gate-refused.txt`.

## Result: clang2rust warm hits (MEAS-03)

- K = 64, mean entry 16.6 MB, 90th percentile 36.6 MB (full build: 16.5 MB).
- Server time per hit 1.65 s = 1.45 s children (preprocessor runs of the key) + 0.195 s server own CPU. Matrix: 1.23 s (8 jobs, another run).

| Timed stage, mean per hit | ms |
|---|---|
| Key (`generate_hash_key`, with the preprocessor) | 2,715.8 |
| Lookup | 0.02 |
| Read pass 1 (`read_us`, whole entry before the answer) | 76.0 |
| Read pass 2 (`body_us`, the answer, window by window) | 63.2 |
| Unpack in sccache (`other`) | 0.01 |
| Output write (`extract`) | 13.5 |

| Sampled share (2,476 busy samples) | Of the store read | Of all busy |
|---|---|---|
| Store read region | 100% | 73.2% |
| Decode (zstd) | 37.7% | 27.6% |
| Check (BLAKE3) | 19.6% | 14.4% |
| IO | 11.2% | 8.2% |
| Copy | 4.7% | 3.5% |

Store side of a write, from the fill (411 puts, mean entry 24.9 MB): store write 128.8 ms mean, sync 799.8 ms mean (median 182.8, p90 1,851.9).

Split findings: the key (preprocessor) is the large part; the store reads each entry two times (139 ms together); decode is the largest CPU part of the read, then check. A faster read path can save about 0.15 s of the 1.65 s.

## Result: SliceFS warm Rust build (MEAS-04)

- 494 hits, 0 misses (25 not cacheable). The profile log also has 2 failed build-script probes (proc-macro2, thiserror); sccache counts them as `compile_fails`.
- The matrix row has 565 hits from 597 calls; here 526 calls, with almost the same entry bytes (3,842 MB against 3,845 MB). The 71 missing calls are most likely the C compiles of the `cc` crate: `cc` 1.2.58 uses `RUSTC_WRAPPER` as a C wrapper only when its file stem is `sccache` (`VALID_WRAPPERS`), and profile mode sets `RUSTC_WRAPPER=client-time.sh`. So profile mode changes what is cached in a Rust build with C parts.
- Server time per hit 0.49 s = 0.27 s children + 0.22 s own CPU. The children are the dep-info and file-names runs, and also the rustc runs of the 25 not-cacheable calls (13 proc-macro compiles) and the 2 probes; not split by kind. Matrix: 0.33 s at load about 30, with 71 C hits, so not the same measure. Compiler CPU of the warm build: 132.1 s. Dep-info reused: 0.

| Mean per hit | ms |
|---|---|
| Dep-info run | 268.4 |
| File-names run | 91.6 |
| Extern hashing | 34.3 |
| Source hashing | 0.7 |
| `generate_hash_key` total | 273.1 |
| Lookup | 0.03 |
| Read, both passes (per record, n 494) | 60.1 |
| Unpack (`other`) | 3.2 |
| Output write (`extract`) | 8.6 |

Sampled shares (not timed): `other` 45%, store read 27%, `key` 22%, `extract` 6%. 856 of the 1,378 `other` samples are lock waits (`__psynch_mutexwait`) that the split counts as busy.

Split findings: the dep-info run is the key time (the Rust stages run at the same time, so they do not add up); store time is small (60 ms read, 9 ms write).

## Deviations from Plan

1. **[Owner rules] No load wait; any load.** `MEASURE_NO_LOAD_WAIT=1` (driver default). Loads were 134 to 360. All rows record their loads. The plan text about the 30-minute wait was not followed.
2. **[Rule 3 - Blocking] Sandbox HOME and clang2rust.** `cmake-front.sh` reads `$HOME/projects/clang2rust` (no override) and `$HOME/.local/opt/llvm-22.1.4`. With the sandbox HOME (owner rule), I made the symlink `w07/home/projects/clang2rust` to the owner's repo and exported `LLVM` with the real path. The script only cloned the repo (`--no-hardlinks`). Nothing was written in the owner's repo. No script change.
3. **The sampled fill was much larger than the estimate.** In CMake with Ninja, an object order-depends on the libraries that its target links. So the 64 sampled outputs needed 672 Ninja edges: 411 compiles through the cache (plus links and the Corrosion part), 2 h of wall time at load 148 to 262, 14,221 s of CPU. The plan's option said "about 5 to 10 minutes". I did not stop it: a stop would burn the run-once marker and need a repeat. It ended at 16:36 local, far from the quiet hours. **The owner should confirm this.** A future sampled fill could set `CMAKE_OPTIMIZE_DEPENDENCIES=ON`.
4. **Pre-fetch of SliceFS.** Before the driver, I cloned SliceFS `v2.8.2` from GitHub into the work folder and ran the script's own `cargo fetch --locked` with the sandbox CARGO_HOME (483 MB of crates), so that a network fault could not burn the marker. `~/projects/slicefs` was not used.
5. **SHA stamps.** The clang2rust rows say `slicecache_sha` 60025a7, the SliceFS rows 6c202eb (my first commit, made before that driver started). The binaries are from c710465; `git diff c710465..HEAD -- crates/ scripts/ Cargo.toml Cargo.lock third_party/sccache` is empty.
6. **No change to the sample split.** The plan does not need it. The report names the waits that the split counts as busy: clang2rust 56 lock waits (store read) and 47 `fcntl` (other), 4% of busy, 1 sample in `sync`; SliceFS 856 lock waits and 76 `fcntl` in `other`. A later fix should count `__psynch_mutexwait` and `__fcntl` as waits (both 11-06 and this plan found them).
7. **Not done, as the owner asked:** STATE.md, ROADMAP.md and REQUIREMENTS.md are not updated. Nothing was pushed.

## For the owner to confirm

1. The sampled fill ran 411 compiles in 2 h, not 64 in 5 to 10 min (deviation 3).
2. The two-G reading of 11-06 and the flagged-pair rule of 11-05 are still open from those plans.
3. Harness finding: profile mode (`RUSTC_WRAPPER=client-time.sh`) stops the `cc` crate from using the cache for C files, so a profiled Rust build caches fewer entries than an unprofiled one (494 against 565 for SliceFS). A fix (for example a wrapper file named `sccache`, or `CC` wrappers set by the harness) is not part of this plan.

## Known Stubs

None. `grep -c "Not measured yet" docs/measurements/profile.md` = 0.

## Threat Flags

None.
- Sockets were in the work folders (`SLICECACHE_SOCKET`). Port 4226 was not used.
- HOME and CARGO_HOME were a sandbox. `~/.cargo/config.toml`, the owner's caches, the owner's store, `~/projects/slicefs` and `~/projects/clang2rust` were not changed.
- Privacy scan of clang2rust.jsonl and profile.md: no `/Users/`, no `/home/`, no SHA of the clone, no sampled output name, no `.cpp"`/`.h"`/`.o"` string.

## Commits

- 6c202eb docs(11-07): add the rows of the clang2rust hit set (sampled fill, then 64 hits)
- 9e04e17 docs(11-07): clang2rust warm hits: split of a 16.6 MB hit
- a77d6f7 docs(11-07): SliceFS warm Rust build: split of a hit
- e8e9917 docs(11-07): add the plan summary (fill choice, both splits, deviations)
- 9a85914 docs(11-07): profile results: the 2 failed probes, the cc wrapper effect, waits in the samples
- (this summary update)

## Self-Check: PASSED

- FOUND: docs/measurements/profile/clang2rust.jsonl (2 rows), docs/measurements/profile/slicefs.jsonl (2 rows), docs/measurements/profile.md, docs/measurements/matrix/rust.md.
- FOUND: 6c202eb, 9e04e17, a77d6f7, e8e9917 and 9a85914, all ancestors of HEAD.
- Plan verify (Task 2): True. Plan verify (Task 3): True. `grep -c "Not measured yet" docs/measurements/profile.md` = 0; `grep -c profile.md docs/measurements/matrix/rust.md` = 1; `grep -cE '/Users/|/home/|\.(cpp|cc|hpp|h|o)"' docs/measurements/profile/clang2rust.jsonl` = 0.
