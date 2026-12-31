---
phase: 15-rust-and-cold-build
plan: 01
subsystem: testing
tags: [measurement, bash, stop-rule, profile, ab-pairs]
status: complete

requires:
  - phase: 11
    provides: "profile.sh (call, stop, once, pair_copy, mode_abseil_pair), load_rule, measure_gate, the MEAS-02 decision rule"
provides:
  - "pair_verdict ROWS MODE in scripts/measure/lib.sh: the Phase 15 stop rule as one tested function"
  - "profile.sh pair_run: one shared pair function that runs only the pair the rule names"
  - "profile.sh modes cold-ccache (COLD-02), cold-abseil (COLD-01), cold-rust (RUST-02)"
  - "PROFILE_DOCS and PROFILE_DRY_RUN in profile.sh"
  - "docs/measurements/profile.md section 'Rules for Phase 15' and four empty result headings"
affects: [15-02, 15-03, 15-04, 15-05, 15-06]

actuals:
  tokens: 8100
  tasks: 3
  commits: 5
plan_head_before: 89b225835b14adfbc77e5765c4414f10955aa276
plan_head_after: 025b16402a1dec44b988139a0d9359875749f78d

tech-stack:
  added: []
  patterns:
    - "Stop rule as a function: the driver asks pair_verdict for the next pair and refuses on 'next: stop'"
    - "Dry run before any marker, gate or build (PROFILE_DRY_RUN=1); tests point PROFILE_ROOT and PROFILE_DOCS at mktemp"

key-files:
  created:
    - .planning/phases/15-rust-and-cold-build/15-01-SUMMARY.md
  modified:
    - scripts/measure/lib.sh
    - scripts/measure/profile.sh
    - scripts/measure/test-lib.sh
    - docs/measurements/profile.md

key-decisions:
  - "G below -5% is 'no gap' and counts with the noise band for COLD-01 (orchestrator decision) and COLD-02; it starts no further pair"
  - "Stop rule: pair 1 (slicecache first), pair 2 (reference first, mean G), pair 3 (slicecache first, median G), never more than 3; an incomplete or not-valid pair counts toward the 3"
  - "COLD-02 is decided by the wall G alone; its CPU G adds helper.cpu_s of the slicecache row"
  - "RUST-02 measures SliceFS v2.8.2, one pair, no cache first (ORDER=ba)"
  - "RUST-01 builds no digest cache"
  - "Order of the timed work: SQLite ccache pair, then the Rust pair, then the abseil pairs"
  - "Rules committed in profile.md (025b164) and pushed before any timed build of Phase 15"

patterns-established:
  - "Pair state folder S: pairN.started, pairN-slicecache.json, pairN-reference.json, verdict-pairN.txt"
  - "Pair rows carry pair_mode, pair_n, pair_order, pair_arm, bin_commit; slicecache row first"

requirements-completed: [COLD-01, COLD-02, RUST-02]

coverage:
  - id: D1
    description: "pair_verdict gives bands, combined G (one, mean, median), verdict and next pair"
    requirement: COLD-01
    verification:
      - kind: unit
        ref: "bash scripts/measure/test-lib.sh (pair_verdict cases)"
        status: pass
  - id: D2
    description: "cold-ccache pair mode with dry run and stop refusal"
    requirement: COLD-02
    verification:
      - kind: unit
        ref: "bash scripts/measure/test-lib.sh (profile.sh cold-ccache dry runs)"
        status: pass
  - id: D3
    description: "cold-rust pair mode: one pair, no cache first"
    requirement: RUST-02
    verification:
      - kind: unit
        ref: "bash scripts/measure/test-lib.sh (profile.sh cold-rust dry runs)"
        status: pass

duration: 8min
completed: 2026-12-31
---

# Phase 15 Plan 01: Pair driver and stop rule Summary

The Phase 15 stop rule is now one tested function (`pair_verdict` in lib.sh). The three pair modes of `profile.sh` (`cold-ccache`, `cold-abseil`, `cold-rust`) run only the pair that the function names, in the order that it names. The rules are in `docs/measurements/profile.md` in their own commit, pushed before any timed build.

## Performance

- **Duration:** about 8 min
- **Started:** 2026-12-31T05:04:58Z
- **Completed:** 2026-12-31T05:13Z
- **Tasks:** 3 of 3
- **Files modified:** 4

## Accomplishments

- `pair_verdict ROWS MODE` (one `python3 -I` program). It groups rows by `pair_n` and finds the usable pairs (both arms present, both `valid` true, CPU and wall not 0). It calculates G on unrounded values and gets the bands (repeats, noise, no gap, cannot tell). The combined G is the value of one pair, the mean of two or the median of three. It prints the verdict per mode and, on the last line, `next: stop` or `next: pair N ORDER=ab|ba`.
- `pair_run` in profile.sh: one function for all pair modes. It asks for the verdict, refuses on stop or on an existing `pairN.started` marker, prints the plan in a dry run and exits, or runs the two arms. The first arm runs in the shell and the second in a subshell. It keeps the arm files, copies the rows with `pair_copy` (slicecache row first) and writes `verdict-pairN.txt`.
- `pair_copy` adds `pair_mode`, `pair_n`, `pair_order`, `pair_arm` and `bin_commit` when the pair fields are given. It accepts a pair where only one arm wrote a row. The 3-argument call of `abseil-pair` behaves as before.
- New defaults: `EXPECT_ABSEIL_REF` 25 (was 20), `EXPECT_SLICEFS_COLD` 30 (was 20), new `EXPECT_SLICEFS_NOCACHE` 20, new `EXPECT_SQLITE` 5.
- test-lib.sh: 69 to 121 cases. None calls measure_gate on the real clock or starts a build.
- profile.md: section "Rules for Phase 15" (bands, stop rule, RUST-02, stage rule, RUST-01, lazy check, build budget) and four result headings.

## Task Commits

1. **Task 1 (tracer): pair_verdict and the cold-ccache pair**: `5f207e5` (test, RED), `eeb0eac` (feat, GREEN)
2. **Task 2: cold-abseil, cold-rust, edges of the stop rule**: `7c8b31b` (test, RED), `3c2be7c` (feat, GREEN)
3. **Task 3: Phase 15 rules in profile.md**: `025b164` (docs)

## TDD Gate Compliance

- Task 1 RED (`5f207e5`): `bash scripts/measure/test-lib.sh` exit 1. The 7 pair_verdict cases failed with status 127 because the function did not exist yet. The 6 cold-ccache dry-run cases failed on the usage refusal of profile.sh (no such mode). Semantic assessment: the target cases failed because the planned behavior was missing, not because of a fixture or syntax fault. The harness prints TAP-style lines with no plan line, so the `tdd-red-evidence` classifier was not used.
- Task 1 GREEN (`eeb0eac`): 84 ok, 0 not ok. Tracer gate: the verify ran again and passed before Task 2.
- Task 2 RED (`7c8b31b`): 8 new dry-run cases of cold-abseil and cold-rust failed (no such mode). The new pair_verdict edge cases passed at once, because Task 1 had written the complete function as the plan specified (all three modes and all bands). They are kept as regression cases.
- Task 2 GREEN (`3c2be7c`): 121 ok, 0 not ok.

## Decisions Made

These are the orchestrator decisions that the plan records. This plan did not make new decisions.
- G below -5% means "no gap" for COLD-01, and also for COLD-02. It starts no further pair.
- Stop rule: pair 1, then pair 2 in the other order (mean G), then pair 3 (median G). Never more than 3 pairs.
- RUST-02 measures SliceFS. RUST-01 builds no digest cache.
- The order of the timed work: the SQLite ccache pair, then the Rust pair, then the abseil pairs.
- A pair with no `pair_n` rows is reported as `verdict: no pair yet` (one more line of the rule; it is not a verdict).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Correctness] A dry run does not create the work folder**
- **Found during:** Task 1
- **Issue:** profile.sh made the work folder (`mkdir -p`, `chmod 700`) before the mode code, so a dry run wrote a folder. The verification says that a dry run writes nothing.
- **Fix:** skip `mkdir`/`chmod` when `PROFILE_DRY_RUN=1`. A test checks that the docs folder is absent after a dry run.
- **Commit:** `eeb0eac`

**2. [Rule 2 - Correctness] pair_run checks the next line strictly**
- **Issue:** a damaged `next:` line could otherwise give an empty N or ORDER.
- **Fix:** pair_run stops when N is not 1 to 3 or ORDER is not ab or ba (T-15-02).
- **Commit:** `eeb0eac`

**3. [Refactor] need_stock_abseil**
- The checks of stock sccache 0.21.0 and ABSEIL_COMMIT are now one function. abseil-pair and cold-abseil both use it, and the messages name the mode. The behavior of abseil-pair does not change.
- **Commit:** `3c2be7c`

## Issues Encountered

- BSD sed has no `\|` in basic regular expressions. pair_run uses `sed -En` with `(ab|ba)`.

## Known Stubs

None. The four "Phase 15: not measured yet." headings are placeholders on purpose. Plans 15-03 to 15-06 fill them with results.

## Requirements

The frontmatter lists COLD-01, COLD-02 and RUST-02 because the plan lists them. This plan gives only the harness and the rules for these requirements, so their checkboxes in REQUIREMENTS.md stay open. `requirements.mark-complete` set them to complete, and that change was reverted. The plans that measure (15-04 to 15-06) or the phase verification close them.

## Notes for Later Plans

- The non-dry path of `pair_run` (gate, arm calls, copy) is not covered by an automated test, because it would start a build or call the gate on the real clock. `pair_copy` was checked by hand with fixture rows: a full pair, a pair with only the reference row, and no rows (refused). The pair smoke run of plan 15-03 is the first end-to-end run.
- `rust-matrix.sh nocache` exists. The changes that research Q2 asks for in rust-matrix.sh belong to a later plan.

## Self-Check: PASSED

- FOUND: scripts/measure/lib.sh (`pair_verdict()` once), scripts/measure/profile.sh, scripts/measure/test-lib.sh, docs/measurements/profile.md
- FOUND commits: 5f207e5, eeb0eac, 7c8b31b, 3c2be7c, 025b164 (all ancestors of HEAD and on origin/feature/phase-15-rust-cold-build)
- `bash scripts/measure/test-lib.sh`: 121 ok, 0 not ok
