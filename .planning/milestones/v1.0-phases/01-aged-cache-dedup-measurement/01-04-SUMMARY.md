---
phase: 01-aged-cache-dedup-measurement
plan: 04
subsystem: measurement
tags: [rust, sccache, zip, determinism, compare, meas-04]
status: complete

requires:
  - phase: 01-aged-cache-dedup-measurement
    provides: "Plan 01-02 determinism caches (det/cache-a, det/cache-b) and determinism-builds.json"
  - phase: 01-aged-cache-dedup-measurement
    provides: "Plan 01-03 entry codec (read_members, decode_member, encode_entry)"
provides:
  - "compare.rs: compare(a, b, limits) -> CompareReport with one verdict per differing entry"
  - "slicecache-measure compare --a DIR --b DIR --json OUT"
  - "docs/measurements/phase-01-dedup/determinism-compare.json: the MEAS-04 member-level answer"
affects: [01-05, phase-03-sccache-front]

actuals:
  tokens: 21584
  tasks: 2
  commits: 2

plan_head_before: 4cb1a9aee420b7f9018637c58ab75e770e01fdb5
plan_head_after: 9dc56ee0ba0faa1dbd55023f373a6c089ed3e3b0

tech-stack:
  added: []
  patterns:
    - "Entries are paired by member name (stable sort), so a repeated name cannot hide a difference"
    - "A member that fails to decode gives decoded_equal None, never a panic"

key-files:
  created:
    - crates/slicecache-measure/src/compare.rs
    - crates/slicecache-measure/tests/compare_cli.rs
    - docs/measurements/phase-01-dedup/determinism-compare.json
  modified:
    - crates/slicecache-measure/src/lib.rs
    - crates/slicecache-measure/src/main.rs

key-decisions:
  - "MEAS-04 answer: the same commit built twice does NOT give byte-identical sccache entries (249 of 387 identical, 138 differ), but all 138 differing entries have the same members with the same stored bytes; only the zip member order differs"
  - "order_only requires equal unix modes per member; if the order differs and a mode also differs the verdict is header_only, so order_only never hides a header difference"

patterns-established:
  - "Pattern: two independent methods (shell cmp in determinism.sh, Rust compare) must agree on every count before a result is published"

requirements-completed: [MEAS-04]

coverage:
  - id: D1
    description: "compare subcommand classifies every differing common key with one verdict and names differing members with stored and decoded equality"
    requirement: MEAS-04
    verification:
      - kind: unit
        ref: "crates/slicecache-measure/src/compare.rs#tests (11 tests, one per verdict plus key sets and read-only)"
        status: pass
      - kind: integration
        ref: "crates/slicecache-measure/tests/compare_cli.rs#compare_end_to_end"
        status: pass
    human_judgment: false
  - id: D2
    description: "Published comparison of the two determinism caches agrees exactly with the shell-level counts and gives the cause"
    requirement: MEAS-04
    verification:
      - kind: other
        ref: "jq -e --slurpfile d determinism-builds.json (key counts, identical, differ, verdict, verdict sum, entries length, cause)"
        status: pass
    human_judgment: false
---

# Phase 1 Plan 04: Determinism compare Summary

**`slicecache-measure compare` shows that two builds of one commit differ only in zip member order: all 138 differing sccache entries (of 387) hold the same members with the same stored zstd bytes.**

## Performance

- **Duration:** about 15 min
- **Tasks:** 2 (1 tracer, 1 auto)
- **Files:** 5 created or modified, plus the published JSON

## Accomplishments

- `compare.rs` walks two caches read-only, key by key. For each common key with different bytes it gives one verdict (`order_only`, `header_only`, `member_bytes_differ`, `member_set_differ`, `non_zip_differ`, `unreadable`). For `member_bytes_differ` it names each differing member and says whether the decoded bytes are equal.
- `compare` subcommand writes pretty JSON and prints a short text summary.
- Ran it on the plan 01-02 caches and published `determinism-compare.json`.

## MEAS-04 result

| Item | Value |
|------|-------|
| Keys in A / B / common | 387 / 387 / 387 |
| Only in A / only in B | 0 / 0 |
| Byte-identical | 249 |
| Differ | 138 |
| Verdicts | order_only 138; all other verdicts 0 |
| Summary verdict | `keys_equal_bytes_differ` |
| Cause | All 138 differing entries have the same members with the same bytes; only the order of the members differs. |

Every differing entry has 3 members (`.rmeta`, `.rlib`, `stderr`); the `.rmeta` and `.rlib` swap places. The compiled bytes are deterministic here; the member order comes from sccache's randomly seeded HashMap, so the count of 138 will change from run to run. Consequences:

- Whole-entry duplicate counts by file hash miss entries that are equal member by member. The `whole_entry_dups_canonical` column from plan 01-03 counts them.
- A normalizer that sorts members (Phase 3, RESEARCH F6 consequence d) is enough to make these entries byte-stable. No decode or re-encode is needed for this cause.
- Scope: one commit, one clone path, one toolchain, one machine, Rust and C/C++ entries only.

## Task Commits

1. **Task 1: compare subcommand** - `128cab1` (feat)
2. **Task 2: published determinism-compare.json** - `9dc56ee` (docs)

## Verification

- `cargo test --workspace --locked`: 41 unit, 1 compare_cli, 12 ingest tests pass.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean; `cargo fmt --check`: clean.
- jq cross-check against `determinism-builds.json`: true (keys, identical, differ, verdict, verdict sum, entries length, cause).
- `grep -c "$HOME"` in the published JSON: 0 (paths written as `~/...`).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug prevention] order_only also requires equal unix modes**
- **Found during:** Task 1 design
- **Issue:** The contract rule "same names and stored bytes but different order -> order_only" would label an entry order_only even when a member's unix mode also differs, which makes the cause sentence ("only the order differs") false.
- **Fix:** An entry whose order differs and whose per-name modes also differ gets `header_only`. For the real data this changes nothing (138 order_only, 0 header_only). Unit test `swapped_order_with_another_mode_is_header_only` covers it.
- **Files modified:** crates/slicecache-measure/src/compare.rs
- **Commit:** 128cab1

**Total deviations:** 1 auto-fixed (1 correctness refinement). **Impact:** none on the published numbers or the JSON contract.

## Issues Encountered

- `cargo fmt` and one closure lifetime error in the first build; fixed before the first commit.

## Known Stubs

None.

## Threat Flags

None. No new network, auth or file-write surface; the tool only reads both caches and writes `--json`.

## Next Plan Readiness

Ready for 01-05 (matrix runs and report). It can quote `determinism-compare.json` fields: `keys`, `identical`, `differ`, `verdicts`, `summary_verdict`, `cause`.

## Self-Check: PASSED

- FOUND: crates/slicecache-measure/src/compare.rs, crates/slicecache-measure/tests/compare_cli.rs, docs/measurements/phase-01-dedup/determinism-compare.json
- FOUND commits: 128cab1, 9dc56ee (ancestors of HEAD)
