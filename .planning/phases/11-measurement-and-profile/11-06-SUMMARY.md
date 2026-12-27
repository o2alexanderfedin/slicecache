---
phase: 11-measurement-and-profile
plan: 06
subsystem: measurement
status: complete
tags: [measurement, profile, abseil, meas-02]
requires:
  - "11-05: profile.sh abseil-pair, the load flag of a pair, the sample split fix"
provides:
  - "docs/measurements/profile/abseil.jsonl: the two rows of the one abseil cold pair"
  - "docs/measurements/profile.md: Results: abseil cold pair (verdict and cause); the stock binary line in Build budget"
  - "docs/measurements/matrix/c-cpp.md: a pointer to the result"
affects: [11-07]
tech-stack:
  added: []
  patterns:
    - "stock sccache from the crates.io package in the local cargo cache, built offline with strip off"
key-files:
  created:
    - docs/measurements/profile/abseil.jsonl
  modified:
    - docs/measurements/profile.md
    - docs/measurements/matrix/c-cpp.md
decisions:
  - "Executor reading of the MEAS-02 rule (fixed in progress.txt at 13:18, before the run): classify G for CPU and G for wall; same band gives that verdict; different bands give 'one pair cannot tell'. Needs the owner's confirmation."
  - "MEAS-02 verdict for this pair: one pair cannot tell (G CPU +0.65% noise band, G wall +6.16% between the bands), with the load flag (mean loads 161.1 and 184.8)"
metrics:
  duration: "about 65 minutes (13:11 to 14:15 local); release build 2 min 34 s, stock build 22 min 58 s, pair 25 min 31 s"
  completed: 2026-12-27
estimate:
  tokens: 70000
  tasks: 3
actuals:
  tokens: 4400    # git diff c710465..40e76c8 -- docs | wc -c = about 17,750, / 4
  tasks: 3
  commits: 5
commits: 5   # git rev-list --count c710465..40e76c8 (includes the first summary commit ef092c2; this update is not counted)
plan_head_before: c7104657423b4b13e4482257fb52010df3ac9832
plan_head_after: 40e76c8664151a8220045133fe579e7bc5fcd6e2
---

# Phase 11 Plan 06: Abseil cold pair Summary

**One abseil cold pair ran once (slicecache, then stock sccache 0.21.0, 4 jobs at nice 15, load 157 to 201). The verdict by the pre-set rule is "one pair cannot tell": G for CPU is +0.65% and G for wall is +6.16%. The pair has the load flag (mean loads 161.1 and 184.8). The CPU gap of the matrix (+20%) is not in this pair.**

## Result

| Arm | Wall s | CPU s | Build other s | Client s | Server own s | Compiler s | Load before / after | Mean load | Pair load diff | Valid |
|---|---|---|---|---|---|---|---|---|---|---|
| slicecache | 765.37 | 1,740.23 | 152.56 | 0.18 | 14.17 | 1,573.32 | 156.84 / 165.36 | 161.10 | 23.74 (flag) | yes (profile valid) |
| stock sccache 0.21.0 | 720.94 | 1,728.95 | 151.41 | 0.00 | 53.43 | 1,524.11 | 201.12 / 168.57 | 184.84 | 23.74 (flag) | yes (profile valid) |

- Both rows: 439 compiles, 2 hits, 437 misses; `"jobs": 4`, nice 15. Slicecache records: 439 gets and 437 puts, all joined, 0 dropped.
- Times: arm A from 21:44:23Z to 21:57:35Z, arm B from 21:57:36Z to 22:09:53Z.

### Decision rule, as applied

- G CPU = (1,740.23 − 1,728.95) / 1,728.95 = **+0.65%**. This is in the band −5% to +5% ("the gap was noise").
- G wall = (765.37 − 720.94) / 720.94 = **+6.16%**. This is between +5% and +10% ("one pair cannot tell").
- Both rows are valid. `pair_flags`: the mean loads differ by 23.74 (more than 8). The same G limits apply (profile.md).
- The rule does not say what to do when the two G values fall in different bands. My reading, written to progress.txt at 13:18 before the run: different bands give "one pair cannot tell". **Verdict: one pair cannot tell.** The owner should confirm this reading. With CPU alone, the verdict would be "the gap was noise".

### Cause (from the profile)

- CPU difference by part (A − B): compiler +49.21 s, server own −39.26 s, build other +1.15 s, client +0.18 s, total +11.28 s. The largest part is the compiler: child-process CPU, about 3%, at different loads. The profile cannot tie it to slicecache code.
- Server own CPU is lower with slicecache. In the stock sample, 84% of the busy samples are in `key`: `process_preprocessed_file` of the preprocessor cache mode, plus header `open`, `stat` and BLAKE3. The release profile of the stock build (`lto`, `codegen-units = 1`) therefore costs slicecache nothing here.
- Stage sums are elapsed time summed over the 4 jobs, not CPU. In both servers (fork and stock `server.rs`), the cache write is awaited before the compile result returns.
  - `cache_write`: 76.63 s (slicecache, of which `sync` 71.83 s) against 0.53 s (stock).
  - `compile`: 2,598.5 s against 2,483.0 s.
  - `key`: 245.1 s against 266.8 s.
  - The cache write is named as the wall candidate, not as a proven cause.
- Slicecache sample: busy 2,759 (sync 65%, index 18%, other 9%, key 5%, store_write 2%). 2,245 of them (81%) have the leaf `__fcntl` (F_FULLFSYNC), a kernel wait, not CPU: about 1,758 under the store sync (`SharedDir::sync_dir`, `SharedPacks::write`, `File::sync_all`, region `sync`) and 487 under the redb commit (`FileBackend::sync_data`, region `index`).

## Builds run (each behind `measure_gate <min> --no-wait`, each one time)

1. Release build of slicecache and slicecache-measure. Gate 20 (load 136.66). Shared CARGO_TARGET_DIR, 2 min 34 s. The binaries were copied to `w06/bin`, and the driver used them through SCCACHE_BIN, SLICECACHE_BIN and MEASURE_BIN.
2. Stock sccache 0.21.0. Gate 30 (load 92.34). `cargo build --release --locked --offline` with `CARGO_PROFILE_RELEASE_STRIP=false`, in its own target folder, 22 min 58 s, no download. `--version` gives `sccache 0.21.0`, and `nm | grep -c generate_hash_key` gives 44.
3. Preflight `measure_gate 45 --no-wait`: ok (load 170.47).
4. `profile.sh abseil-pair`, one time. Arm A gate 25, arm B gate 20. Exit 0. No retry, no extra build.

## Deviations from Plan

1. **[Rule 3 - Blocking] Stock source.**
   - Tag `v0.21.0` is not in the fork clone of `third_party/sccache` (its only tag is `attempt/remap-folders`). The fork remote has no 0.21 tag.
   - I used the crates.io package `sccache-0.21.0.crate`, which was already in the local cargo cache (sha256 f8c8beac…621f).
   - Its `.cargo_vcs_info.json` names commit `3d067ceb` ("prepare 0.21.0"). That commit is in the fork history, with version 0.21.0. Its `src/` and `build.rs` are the same as `git archive 3d067ceb`.
   - Its `Cargo.lock` lacks only the workspace-only `randomize_readdir` entries and their deps (`ctor`, `simplelog`).
   - I did not check that this commit is where the upstream tag points; profile.md says that the tag was not compared.
   - The existing copy at `.../tmp/stock-sccache/bin/sccache` is a stock `cargo install`, but it is stripped (0 symbols), so I did not use it.
2. **Binary paths.** The plan's verify checks `target/release/...` in the worktree. The build went to the shared target, as the owner allowed. The driver got the copies from `w06/bin` through env, so no other agent could change them during the run.
3. **Abseil and googletest pre-cloned.** I cloned them from GitHub into `p/abseil-pair/src` and `p/abseil-pair/googletest` (v1.18.0) before the driver started, with the same commands the script uses. Then a network failure could not burn the run-once marker. This is the harness's own source fetch, not a crate download.
4. **Load (owner's rule).** There was no load wait (`MEASURE_NO_LOAD_WAIT=1`). The plan text still describes the 30-minute wait and an invalid pair, and I did not follow that text.
5. **Two-G reading.** See "Decision rule, as applied". It needs the owner's confirmation.
6. **Not done, as the owner asked:** STATE.md, ROADMAP.md and REQUIREMENTS.md are not updated.

## Notes for 11-07

- Sample split: in `profile-build`, `__fcntl` (F_FULLFSYNC) counts as busy. It is a kernel wait in both the `sync` region (store) and the `index` region (redb commit): 81% of the busy samples of arm A. A fix must cover both regions (an idle or `io` leaf, as for `semaphore_wait_trap`). This plan did not change the code, and it did not run `profile-build` again.
- Client CPU is 0.18 s against 0.00 s for 439 calls. Most client calls are below the 0.01 s resolution of `/usr/bin/time -p`. Read the client column as "below resolution", not as a measured difference.
- The stock arm's profile path works: no stats, no timings, `profile.valid` true. Its log gives the `key`, `compile`, `cache_write` and `artifact` stages.
- The machine load was 90 to 240 all afternoon. Expect `pair_flags` and wide load ranges in the clang2rust and SliceFS sets too.
- Binaries to reuse: `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/w06/bin/{sccache,slicecache,slicecache-measure}` (built from c710465 code), and the stock binary `.../w06/sccache-0.21.0-src/sccache-0.21.0/target/release/sccache`.
- `PROFILE_ROOT` of this plan: `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/w06/p`. The RAW folders are under `p/abseil-pair/raw/`.

## Commits

- 093bb3e docs(11-06): name how the stock sccache 0.21.0 binary of the pair was built
- 0dcc93e docs(11-06): add the rows of the one abseil cold pair (slicecache, then stock sccache 0.21.0)
- 8aaccc0 docs(11-06): abseil cold pair result: one pair cannot tell, with the load flag
- ef092c2 docs(11-06): add the plan summary
- 40e76c8 docs(11-06): state only what was checked of the stock source; fcntl waits are 81% of busy samples
- (this summary update)

## Known Stubs

None. Two result sections stay "Not measured yet.", and plan 11-07 fills them.

## Threat Flags

None.
- Sockets were in the work folder: SLICECACHE_SOCKET and `sccache-ref.sock`. No port 4226.
- HOME and CARGO_HOME were a sandbox for the pair.
- I did not touch `~/.cargo/config.toml`, the owner's caches or the owner's store.
- No crates were downloaded.

## Self-Check: PASSED

- FOUND: docs/measurements/profile/abseil.jsonl (2 rows), docs/measurements/profile.md, docs/measurements/matrix/c-cpp.md.
- FOUND: 093bb3e, 0dcc93e, 8aaccc0, ef092c2 and 40e76c8, all ancestors of HEAD.
- `grep -c "Not measured yet" docs/measurements/profile.md` = 2; `grep -c profile.md docs/measurements/matrix/c-cpp.md` = 1.
