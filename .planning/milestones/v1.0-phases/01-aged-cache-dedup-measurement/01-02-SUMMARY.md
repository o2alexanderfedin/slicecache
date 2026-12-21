---
phase: 01-aged-cache-dedup-measurement
plan: 02
subsystem: measurement
tags: [bash, sccache, sliceFS, fill, determinism, cargo]

requires: []
provides:
  - Resumable fill script that builds 20 consecutive SliceFS develop commits into one fresh sccache cache on a dedicated server
  - Fresh cache ~/slicecache-measure/sccache-fill (454 files, 569,744,490 apparent bytes) for the matrix of plan 01-05
  - Determinism script and two caches built from commit 7cc309de at one path (det/cache-a, det/cache-b) for the compare of plan 01-04
  - Published records fill.tsv, fill-summary.json, determinism-builds.json with home paths written as ~
affects: [01-04, 01-05]

actuals:
  tokens: 10600
  tasks: 3
  commits: 3

plan_head_before: 42a097f85ad8ff4b3bdbe24e581715dc1af649fa
plan_head_after: c9bd4ed40360faedef7e6a947f58c29fe3d42962

tech-stack:
  added: []
  patterns:
    - "Every cargo call runs against a dedicated sccache server (ports 4297, 4301, 4302) whose cache_location and max_cache_size are checked before the first build and after every commit"
    - "rm -rf only through safe_rm_under_root: strict descendants of the physical data root, never the aged cache"
    - "Large data (clones, caches, logs) lives in $SLICECACHE_MEASURE_ROOT (default ~/slicecache-measure); only small records are published"

key-files:
  created:
    - scripts/measure/lib.sh
    - scripts/measure/fill-commits.txt
    - scripts/measure/fill-sccache.sh
    - scripts/measure/determinism.sh
    - docs/measurements/phase-01-dedup/fill.tsv
    - docs/measurements/phase-01-dedup/fill-summary.json
    - docs/measurements/phase-01-dedup/determinism-builds.json
  modified: []

key-decisions:
  - "The fill uses a persistent target/ between commits (target_mode persistent in the record), as research F4 recommended; --clean exists but a run may not switch mode"
  - "The commit range is the 20 first-parent commits of SliceFS develop ending at 7cc309de (tree equals tag v2.7.0). CONTEXT said main; develop is used because the local main is stale and jumps one release per merge. The list was cross-checked against git log --first-parent"
  - "Timings are recorded but are not a deliverable: the machine load average was 77 at the start and 116 at the end of the fill"

patterns-established:
  - "Pattern: summary JSON written with jq from a TSV, then scrub_home replaces the HOME value with ~ before publishing"

requirements-completed: [MEAS-01, MEAS-04]

coverage:
  - id: D1
    description: "scripts/measure/fill-sccache.sh fills one fresh sccache cache from 20 consecutive first-parent develop commits at one fixed clone path with toolchain 1.100.1, CARGO_INCREMENTAL=0 and a dedicated server; it is resumable and records the plain size"
    requirement: MEAS-01
    verification:
      - kind: other
        ref: "plan Task 1 verify (bash -n, --dry-run, jq on the 2-commit smoke summary) and Task 2 verify (jq on the published fill-summary.json: 20 steps, all rc 0, last_commit 7cc309de, tree_equals_tag_v2_7_0, target_mode persistent, cache_location_ok, toolchain 1.100.1; fill.tsv has 21 lines)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The fill record is published: 454 files, 569,744,490 apparent bytes, 570,703,872 allocated bytes, du 557,336 KiB, per-step rc and seconds, sccache stats"
    requirement: MEAS-01
    verification:
      - kind: other
        ref: "jq check on docs/measurements/phase-01-dedup/fill-summary.json; grep -c $HOME = 0 in fill-summary.json and fill.tsv"
        status: pass
    human_judgment: false
  - id: D3
    description: "scripts/measure/determinism.sh builds one commit twice from a removed target/ into two empty caches and states key-set equality, the byte-identical count and a verdict; the caches stay under the data root for plan 01-04"
    requirement: MEAS-04
    verification:
      - kind: other
        ref: "plan Task 3 verify (bash -n, jq counts add up) on docs/measurements/phase-01-dedup/determinism-builds.json: both rc 0, 387/387 keys, 387 common, 249 byte-identical + 138 differ = 387, verdict keys_equal_bytes_differ, toolchain 1.100.1; grep -c 4301 and 4302 >= 1; grep -c $HOME = 0"
        status: pass
    human_judgment: false
  - id: D4
    description: "Guards refuse unsafe paths and ports: a data root of /, HOME, inside the repo or inside the aged cache; deletion outside or equal to the data root or through a .. tail; an sccache server on port 4226 or with the aged cache as its directory; stopping port 4226"
    verification:
      - kind: other
        ref: "ad hoc script in the session scratchpad (not committed): 11 cases under /bin/bash 3.2, each exits 1 with the expected message; rm of a real child of the root works"
        status: pass
    human_judgment: true
    rationale: "The refusals were checked by hand with a throwaway harness, not by a committed test; a committed guard test would be a small follow-up"

duration: 29min
completed: 2026-12-18
status: complete
---

# Phase 1 Plan 02: Fill and Determinism Scripts Summary

**Resumable sccache fill (20 SliceFS develop commits to 454 files, 569,744,490 bytes) and a double-build determinism check (387 equal keys, 249 byte-identical, 138 differing in bytes), both on dedicated sccache servers behind path and port guards.**

## Performance

- **Duration:** 29 min (start about 08:37Z, estimated: the start time was not recorded; end 09:06Z)
- **Tasks:** 3
- **Files:** 7 created
- **Machine load:** the fill ran with a load average of 77 at the start and 116 at the end, so the 843 s total (research: 957 s on a busy machine) is a "busy" figure and not a result.

## Accomplishments

- `lib.sh` pins the toolchain (rustc 1.100.1, sccache 0.20.x, PATH with `~/.cargo/bin`), refuses an unsafe data root, deletes only strict descendants of the root, and starts, checks and stops a dedicated sccache server. Port 4226 is named only to be refused.
- `fill-sccache.sh` ran the tracer on 2 commits (smoke), then the real 20-commit fill in one uninterrupted run (exit 0). All 20 steps returned rc 0 and every `server_check` saw the intended directory and the 50G limit. The resume path was written but not exercised by an interruption.
- **Fresh cache (MEAS-01):** 454 files, 569,744,490 apparent bytes (about 543 MiB), 570,703,872 allocated bytes, 557,336 KiB by `du -sk`. This matches the research preview (454 files, 569,775,794 bytes); the 31,304 byte difference is expected because the clone path is a different length and paths are part of entries. Files after step 1: 386; after step 2: 394; steps 3, 5, 11, 12, 15 and 16 add nothing, as research predicted.
- **Determinism (MEAS-04 builds):** commit 7cc309de built twice from a removed `target/` into two empty caches, 156 s and 151 s, both rc 0. Both caches hold 387 files with the same 387 keys (0 only in one). 249 files are byte-identical and 138 differ; all 138 differing files have the same size in both caches. Verdict: `keys_equal_bytes_differ`. Research had 263 identical and 124 differing, so the differing count moves between runs and was not used as a gate. Why the 138 differ (member order only, as research found) is left to the member-level compare of plan 01-04; this plan only shows equal keys and equal sizes.
- The aged cache was never an SCCACHE_DIR. Read-only check before the runs, after the fill and after the determinism runs: 7,413 files, 9,022,796,929 bytes (the research baseline). `git status` of `~/projects/slicefs` is clean.

Tracer verified end-to-end before expansion (Task 1 verify re-run on the smoke summary, then the same checks on the full fill).

## Task Commits

1. **Task 1: Fill script end to end on 2 commits (tracer)** - `a625858` (feat)
2. **Task 2: 20-commit fill and published record** - `f91a113` (docs)
3. **Task 3: Determinism script and published record** - `c9bd4ed` (feat)

**Plan metadata:** the docs commit that adds this SUMMARY, STATE.md, ROADMAP.md and REQUIREMENTS.md follows.

## Files Created/Modified

- `scripts/measure/lib.sh` - shared guards and server helpers (sourced)
- `scripts/measure/fill-commits.txt` - the 20 full SHAs, oldest first
- `scripts/measure/fill-sccache.sh` - MEAS-01 fill (`--name`, `--commits`, `--clean`, `--source`, `--dry-run`)
- `scripts/measure/determinism.sh` - MEAS-04 double build and shell-level comparison (`--commit`, `--fresh`, `--source`, `--dry-run`)
- `docs/measurements/phase-01-dedup/{fill.tsv, fill-summary.json, determinism-builds.json}` - published records
- Outside the repo, under `~/slicecache-measure`: `sccache-fill`, `sccache-smoke`, `slicefs-fill`, `slicefs-det`, `det/cache-a`, `det/cache-b`, `logs/`

## Decisions Made

- Persistent `target/` for the fill, recorded as `target_mode: persistent`.
- `develop` first-parent range instead of `main` (see key-decisions). The report of plan 01-05 must say so.
- `sccache_stats` in the fill summary covers the last server session only, because a resumed run restarts the server. A `stats_scope` field says so. This run had one session.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Path guards failed open when a path could not be resolved**
- **Found during:** Task 1, review of the guard code before the first commit
- **Issue:** `die` inside `$(phys_any ...)` or `$(measure_root)` only exits the command substitution. With `SLICECACHE_MEASURE_ROOT=$HOME/nope/..` the root came back empty, `measure_root` ran `mkdir -p ""`, and `safe_rm_under_root` would have matched `""/*`, which is any absolute path. A first symptom (root `/`) had been fixed on its own.
- **Fix:** every `$(...)` assignment in `in_aged_cache`, `measure_root` and `safe_rm_under_root` now ends in `|| die`, with empty-value checks; `phys_any /` returns `/`. All 11 guard cases were re-run under `/bin/bash` 3.2 and each exits 1 with the right message.
- **Files modified:** `scripts/measure/lib.sh`
- **Commit:** `a625858` (the buggy form was never committed)

**Total deviations:** 1 auto-fixed (1 bug). **Impact:** none on the results; the fix landed before any `rm -rf` ran against real data.

### Notes that are not deviations

- Two orientation commands (`sccache --show-stats`, `sccache --stop-server`) ran without `SCCACHE_SERVER_PORT`, so they addressed the default port 4226. Afterwards no sccache process existed, and the aged cache matched its baseline (7,413 files, 9,022,796,929 bytes) before and after the work.
- The real 20-commit fill and the determinism run were started with `/bin/bash` (3.2), so bash 3.2 compatibility is tested on the real runs. The 2-commit smoke ran through the `env bash` shebang, whose bash version was not checked.
- `--force` was added to the detached `git checkout` inside the data-root clone only, so a build that rewrites a tracked file cannot block the next commit; the source repo is never touched.

## Issues Encountered

None for the runs. A stray empty directory `~/slicecache-measure/a` from a guard test was removed.

## Authentication Gates

None.

## Known Stubs

None.

## Threat Flags

None. The surface (scripts that delete under the data root, local sccache servers on three loopback ports) is covered by T-01-06 to T-01-10 of the plan.

## User Setup Required

None.

## Next Phase Readiness

- Plan 01-05 can read `~/slicecache-measure/sccache-fill` and `docs/measurements/phase-01-dedup/fill-summary.json` (keys as in the plan's interface block, plus `stats_scope`). Do not move `~/slicecache-measure/slicefs-fill`; the path is part of the cache keys.
- Plan 01-04 can compare `~/slicecache-measure/det/cache-a` and `det/cache-b`; the differing keys are listed in `~/slicecache-measure/logs/det/differ.txt`.
- Not yet shown: why the 138 entries differ (member order versus content). That is plan 01-04.

---
*Phase: 01-aged-cache-dedup-measurement*
*Completed: 2026-12-18*

## Self-Check: PASSED

- All 7 files in `key-files.created` exist on disk.
- Commits a625858, f91a113 and c9bd4ed are ancestors of HEAD; `git rev-list --count 42a097f..HEAD` = 3 before this SUMMARY commit.
- Plan verification re-run: `bash -n` on lib.sh, fill-sccache.sh, determinism.sh; both `--dry-run` outputs; jq checks on the two published JSON files and fill.tsv (21 lines); acceptance greps (20 SHA lines ending at 7cc309de, no other non-comment lines, `safe_rm_under_root` and `4226` in lib.sh, 4301 and 4302 in determinism.sh, no home path in any published file, executable bits, fill and det caches present).
