---
phase: 15-rust-and-cold-build
plan: 13
subsystem: measurement
tags: [rust-02, stop-rule, profile, measure-scripts, gap-closure]
status: complete
requires:
  - phase: 15-rust-and-cold-build
    provides: "pair_run, pair_verdict, edit-rust and COLD_RUST_ROWS (plans 15-01, 15-03, 15-09)"
provides:
  - "pair_verdict mode cold-rust-rest: stop rule on G wall rest over 1 to 3 pairs (ba, ab, ba)"
  - "profile.sh COLD_RUST_STOP=rest opt-in for mode cold-rust"
  - "stub proof of the round-2 order: pair 1, edit loop, pair 2, pair 3"
  - "profile.md subsection 'Gap closure round 2 of RUST-02', written before any pair of round 2"
affects: [15-14]
tech-stack:
  added: []
  patterns: ["opt-in verdict mode by env var, checked before the work folder"]
key-files:
  created: []
  modified:
    - scripts/measure/lib.sh
    - scripts/measure/profile.sh
    - scripts/measure/test-lib.sh
    - docs/measurements/profile.md
decisions:
  - "cold-rust-rest is a separate early branch in pair_verdict, so the code paths of cold-ccache, cold-abseil and cold-rust do not change"
  - "A slicecache row with jobs missing, not a number or 0 or below makes the pair not usable ('no jobs'), beside 'no stage sums'"
  - "The combined line of cold-rust-rest gives only G wall rest; the pair lines keep the raw G cpu and G wall"
  - "The round-2 order needs no change in mode_edit_rust or rust-matrix.sh: a ba pair 1 ends with the slicecache cold arm"
metrics:
  duration: "about 15 min"
  completed: 2026-12-31
estimate:
  tokens: 70000
  tasks: 3
actuals:
  tokens: 7155
  tasks: 3
  commits: 3
plan_head_before: d2ec31c9e77e6f3ff328987d99694898a48d6558
plan_head_after: fb72524d34b061bafd0349556c37308a82940dc0
---

# Phase 15 Plan 13: Scripts and rules for round 2 of RUST-02 Summary

`profile.sh cold-rust` with COLD_RUST_STOP=rest now runs 1 to 3 SliceFS pairs (ba, ab, ba) by a stop rule on G wall rest. The stub harness proves the order pair 1, edit loop, pair 2, pair 3. profile.md has the rules of round 2 before any of its pairs.

## What was done

- **Task 1 (tracer), `d030448`:** `pair_verdict ROWS cold-rust-rest` computes G wall rest = (slicecache wall - no-cache wall - E) / no-cache wall per pair, with E = (key sum + cache_write sum) / jobs of the slicecache row. It combines one pair, the mean of 2 or the median of 3. At most +5% (noise or no gap) gives "condition 3 holds", +10% or more gives "condition 3 fails", and both stop. Between, it names the next pair (1 ba, 2 ab, 3 ba), and after 3 pairs it stops with "cannot tell". `profile.sh` checks COLD_RUST_STOP (empty or `rest`, else it refuses) for mode cold-rust before the work folder, a marker or a gate, and passes `cold-rust-rest` to `pair_run` only for `rest`. The rows of round 1 as a cold-rust-rest pair give `G wall rest +8.1% (cannot tell)` and `next: pair 2 ORDER=ab`. The old cold-rust verdict of slicefs-15b.jsonl is checked with `cmp` against the text block in profile.md.
- **Task 2, `5ec5f90`:** stub case `round2`. The arm steps are `nocache cold edit nocache-edit cold nocache nocache cold`. The edit loop runs in `<root>/cold-rust/rust` and writes `slicefs-15c-edit.jsonl`. edit-rust refuses after pair 2 ("it has 4"), and the fourth cold-rust call refuses ("the stop rule says stop"). Stub case `badstop`: COLD_RUST_STOP=bad with STUB_GATE_MAX=0 makes no work folder and no gate call. No script change was necessary. Only the header comment of edit-rust now gives its place in round 2.
- **Task 3, `fb72524`:** the profile.md subsection "### Gap closure round 2 of RUST-02" is inserted between "Gap closure of RUST-02" and the COLD-02 results, and no existing line changed. It gives the budget, the pair command and the paths, the sample window (60 s + 200 s) and its bias, the thin-sample rule, conditions 1 to 3, the SliceFS store work as reported only, the zstd-level lever (lib.rs lines 138 to 141, no change), the place of the edit loop, and the RUST-02 text for met and not met. The fork commit is named only through the `third_party/sccache` pointer at the BIN_COMMIT of profile-15c, with no hash.

## Verification

- `bash scripts/measure/test-lib.sh`: 341 ok, 0 not ok (284 at HEAD). The result is the same under `/bin/bash` 3.2.
- `bash -n scripts/measure/profile.sh`: passes.
- Acceptance greps: `cold-rust-rest` in lib.sh outside comments is 6; `COLD_RUST_STOP` in profile.sh outside comments is 2; `cold-rust-rest` in test-lib.sh is 33; `slicefs-15c-edit.jsonl` in test-lib.sh is 3; `COLD_RUST_STOP=bad` is 4.
- The profile.md python verify prints 1. The heading count is 1, the awk order check exits 0, and the diff against 608c4a4 has 0 removed lines.
- No commit of this plan touches crates, third_party, Cargo.toml or Cargo.lock (guard count 0).
- No build and no timed run. Every real (not dry) run used the stub tree with the stub gate.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing check] A pair with no usable `jobs` is not usable**
- **Found during:** Task 1
- **Issue:** the plan names only missing `key` or `cache_write` sums. A `jobs` that is missing, not a number, or 0 or below would divide by zero or give a wrong E.
- **Fix:** such a pair is "not usable: no jobs" and counts toward the 3. A test covers jobs 0.
- **Files modified:** scripts/measure/lib.sh, scripts/measure/test-lib.sh
- **Commit:** d030448

**2. [Process] Amended the metadata commit and pushed it with a lease**
- **Found during:** the final metadata commit
- **Issue:** `gsd_run query commit` made `e92e97d` without the Co-Authored-By line that the task requires, and that commit was already pushed.
- **Fix:** amended only the message to `b8b70c4` (`git diff e92e97d b8b70c4` is empty) and pushed with `--force-with-lease` against `e92e97d`. The lease held, so no commit of another agent was lost. A worktree that fetched `e92e97d` needs only `git pull --rebase`, because the patch is the same. The branch was not rewritten again.

Apart from these items, the plan ran as written.

## Notes

- `commits: 3` is `git rev-list --count d2ec31c..HEAD` at the time of the SUMMARY. All 3 commits are subjects of plan 15-13, because no commit of plan 15-11 was on the branch between them.
- The `actuals.tokens` value is chars/4 over the diff of this plan (28,620 characters). The estimate of 70,000 was high for a scripts-and-docs plan.

- RUST-02 is deliberately not marked complete in REQUIREMENTS.md. The plan lists it in `requirements`, but the rules of round 2 say that it stays Pending until plan 15-14 rates the pairs.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: scripts/measure/lib.sh, scripts/measure/profile.sh, scripts/measure/test-lib.sh, docs/measurements/profile.md
- FOUND: d030448, 5ec5f90, fb72524, b8b70c4 (ancestors of HEAD, on origin/feature/phase-15-rust-cold-build)
