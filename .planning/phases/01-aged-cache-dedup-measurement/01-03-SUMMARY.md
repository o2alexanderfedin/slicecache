---
phase: 01-aged-cache-dedup-measurement
plan: 03
subsystem: measurement
tags: [rust, sccache, zip, zstd, sliceFS, dedup, decoded-mode]

requires:
  - phase: 01-aged-cache-dedup-measurement
    provides: "Plan 01-01 workspace, raw ingest, schema-1 accounting and identity checks"
provides:
  - "entry.rs: sccache 0.20.1 entry codec (read_members, decode_member, decode_entry, encode_entry, canonical_digest, member_kind, Limits) with capped streaming decode"
  - "ingest --mode decoded: zip entries re-packed as Stored members with zstd decoded before chunking; failures pass through and count in files.decode_failed"
  - "JSON additions: whole_entry_dups_canonical, members_by_kind, decode_limits, reencode"
  - "ingest --check-reencode flag"
affects: [01-04, 01-05, phase-03-sccache-front]

actuals:
  tokens: 8573
  tasks: 2
  commits: 3

plan_head_before: a17fc5dc1be87c94cfb6bfad5966b15cb074ffba
plan_head_after: 6b808852c79b85c85b2d3005df4fe79b16735432

tech-stack:
  added: []
  patterns:
    - "Entry content never panics: every parse path returns an anyhow error; a failed decode stores the original bytes and increments decode_failed"
    - "Decoding goes through zstd's streaming Decoder wrapped in Read::take(cap + 1), so a damaged entry cannot decode to a huge buffer"
    - "Per-run memory of the ingest loop lives in RunState (digest, seen sets, limits)"
    - "Per-entry figures (members_by_kind, reencode counts) are applied only after the whole entry decodes, so a passthrough entry never contributes"

key-files:
  created:
    - crates/slicecache-measure/src/entry.rs
  modified:
    - crates/slicecache-measure/src/lib.rs
    - crates/slicecache-measure/src/account.rs
    - crates/slicecache-measure/src/main.rs
    - crates/slicecache-measure/tests/ingest_roundtrip.rs

key-decisions:
  - "Decoded ratios keep orig_bytes (A) as denominator; logical_bytes (B) is the decoded size, so ratios stay comparable between modes"
  - "whole_entry_dups (BLAKE3 of mode bytes) stays the primary figure; whole_entry_dups_canonical is an extra column that counts duplicates differing only in member order"
  - "Limits derives Serialize and is written to the JSON as decode_limits, so the caps in force are part of the record"
  - "decode_entry_with(visit) added next to decode_entry so the re-encode check reuses the single decode pass"

patterns-established:
  - "Pattern: entry.rs is the codec Phase 3 lifts; encode_entry is the re-encode side of the sccache front"

requirements-completed: [MEAS-02, MEAS-03]

coverage:
  - id: D1
    description: "ingest --mode decoded stores each sccache zip entry with its zstd members decoded and re-packed as Stored members, passes broken entries through and counts them, and keeps identities true"
    requirement: MEAS-02
    verification:
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#decoded_ingest_end_to_end"
        status: pass
      - kind: unit
        ref: "crates/slicecache-measure/src/entry.rs#tests (11 tests: round trip, repeatable 1980 repack, size and member caps, truncated zip, damaged frame)"
        status: pass
    human_judgment: false
  - id: D2
    description: "All three chunk profiles and the zstd level work in both modes with identities holding and the JSON recording profile and level"
    requirement: MEAS-03
    verification:
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#custom_profiles_hold_identities"
        status: pass
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#zstd_level_recorded"
        status: pass
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#read_back_decoded_body"
        status: pass
    human_judgment: false
  - id: D3
    description: "Order-independent duplicate figure, per-kind member totals and the optional re-encode check (level 3 matches sccache frames, level 19 frames do not)"
    requirement: MEAS-03
    verification:
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#canonical_duplicates_ignore_member_order"
        status: pass
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#reencode_check_counts_members"
        status: pass
    human_judgment: false
  - id: D4
    description: "The zip time feature is absent from the resolved build, so repacks are repeatable"
    verification:
      - kind: other
        ref: "cargo tree -p slicecache-measure -e features -i zip --locked (zip v9.10.0, no feature \"time\")"
        status: pass
    human_judgment: false

duration: 20min
completed: 2026-12-18
status: complete
---

# Phase 1 Plan 03: Decoded Mode and Entry Codec Summary

**`slicecache-measure ingest --mode decoded` decodes the zstd members inside each sccache zip entry, re-packs them as Stored members and chunks that, using a new capped, panic-free entry codec (`entry.rs`) that Phase 3 can lift.**

## Performance

- **Duration:** about 20 min
- **Tasks:** 2 (a tracer task and a TDD task)
- **Files:** 5 (1 created, 4 modified)

## Accomplishments

- `entry.rs`: `read_members`, streaming `decode_member` with a 1 GiB cap, `decode_entry` (same names, unix modes and order, dated 1980-01-01), `encode_entry` in the sccache shape, `canonical_digest` and `member_kind`. All failures are errors, not panics.
- Decoded mode in `account.rs`: a zip entry that fails to decode, or passes a cap, is stored unchanged and counted in `files.decode_failed`. Ratios keep the original sccache bytes as denominator.
- New JSON fields (schema stays 1): `whole_entry_dups_canonical`, `members_by_kind` (null in raw mode), `decode_limits`, `reencode` (null unless decoded mode runs with `--check-reencode`).
- The tracer test (`decoded_ingest_end_to_end`) was checked before the expansion task: it passed, then the plan went on.
- Tests: 11 `entry::` unit tests and 6 new integration tests; the workspace has 30 unit and 12 integration tests, all passing. `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo fmt --check` are clean.

## Task Commits

1. **Task 1 (tracer): decoded ingest and entry codec** - `c85c370` (feat)
2. **Task 2 RED: profile, level, canonical and re-encode tests** - `42d8f01` (test; two tests failed as expected)
3. **Task 2 GREEN: canonical duplicates and `--check-reencode`** - `6b80885` (feat)

## Deviations from Plan

**1. [Rule 3 - Blocking] `ingest_file` had 8 arguments and clippy `-D warnings` failed**
- **Found during:** Task 1
- **Fix:** the per-run state (digest, seen sets, limits) moved into a small private `RunState` struct passed as one argument. Task 2 then added the canonical seen-set to it.
- **Files modified:** crates/slicecache-measure/src/account.rs
- **Commit:** c85c370

**2. [Plan inconsistency] "main.rs is unchanged by this plan"**
- The plan-level `<verification>` says main.rs is unchanged, but Task 2, its acceptance criteria and the interfaces block all require the `--check-reencode` flag in main.rs. I followed Task 2. main.rs gained only that flag.

**3. [Addition] `decode_entry_with(visit)`**
- A visitor variant of `decode_entry`, so the re-encode check uses the same decode pass and does not decode twice. `decode_entry` keeps the contract signature and calls it.

**Total deviations:** 1 auto-fixed (blocking), 1 plan inconsistency, 1 small addition. No effect on scope.

## Known Stubs

None.

## Threat Flags

None. T-01-11 (decode caps), T-01-12 (names never used as paths) and T-01-13 (no panic on bad zips) are covered by unit tests and the broken entry in the end-to-end test. No new packages; `Cargo.lock` is unchanged.

## Issues Encountered

None. The decoded mode has been tested only on synthetic caches here; the real aged and fresh caches are measured in plan 01-05.

## Next Phase Readiness

Plan 01-04 can use `read_members`, `decode_member`, `encode_entry` and `Limits` from `entry.rs`. Plan 01-05 can run the matrix with `--mode decoded`, any of the three profiles, and `--check-reencode` where wanted.

## Self-Check: PASSED

- `crates/slicecache-measure/src/entry.rs` exists; commits c85c370, 42d8f01, 6b80885 are on the branch.
- Acceptance criteria re-run: `entry::` 11 passed (at least 6 needed); `pub mod entry` count 1; `decode_failed` count 3 in account.rs; `whole_entry_dups_canonical`, `members_by_kind` and `check_reencode` are present; `custom_profiles_hold_identities` 1 passed; zip has no `time` feature.
