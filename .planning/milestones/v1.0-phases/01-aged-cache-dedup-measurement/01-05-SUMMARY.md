---
phase: 01-aged-cache-dedup-measurement
plan: 05
subsystem: measurement
tags: [bash, jq, sccache, sliceFS, dedup, report, meas-01, meas-02, meas-03, meas-04]
status: complete

requires:
  - phase: 01-aged-cache-dedup-measurement
    provides: "Plan 01-02 fresh cache and fill record; 01-03 decoded mode and --check-reencode; 01-04 determinism-compare.json"
provides:
  - "scripts/measure/run-matrix.sh: resumable matrix runner (APFS clone snapshot of the aged cache, one release build, job-limited cells, time -l RSS, consistency gate, publish)"
  - "scripts/measure/render-tables.sh: deterministic Markdown tables from the published JSON; fails on mixed inputs or a failed identity"
  - "13 run JSON files, matrix.json and aged-snapshot.json under docs/measurements/phase-01-dedup/"
  - "docs/measurements/phase-01-dedup.md: the phase report (MEAS-01 to MEAS-04)"
affects: [phase-02, phase-03-sccache-front]

actuals:
  tokens: 25168
  tasks: 3
  commits: 3

plan_head_before: 8afa9f214dae9e19d3287506457656a46366c949
plan_head_after: 95efb616bd6faef85d8fd202c4684e0472988a83

tech-stack:
  added: []
  patterns:
    - "Results are merged with run metadata by jq, published with the home path replaced by ~, and the report tables are generated from the published JSON; a diff gate checks the embedded block"
    - "A failed identity or a mixed input digest stops the renderer, so a wrong table cannot be published"

key-files:
  created:
    - scripts/measure/run-matrix.sh
    - scripts/measure/render-tables.sh
    - docs/measurements/phase-01-dedup/matrix.json
    - docs/measurements/phase-01-dedup/aged-snapshot.json
    - docs/measurements/phase-01-dedup/runs/ (13 run files)
    - docs/measurements/phase-01-dedup.md
  modified: []

key-decisions:
  - "Aged runs used --jobs 2 (fresh runs used 4): the fresh decoded runs peaked at 1.7 GiB, so four aged decoded runs at once could have used tens of GiB. parallel_jobs is recorded in each run file."
  - "tool_git_sha differs between fresh (8afa9f2) and aged (b931141) runs because the scripts were committed between them; tool_tree is the same in all 13 runs, so the fresh runs were not repeated. The report names both commits."
  - "The fill list has seven steps that added no file (3, 5, 11, 12, 15, 16, 19), not six as research expected; the report names all seven from fill.tsv."

patterns-established:
  - "Pattern: published numbers live in JSON; prose quotes them and tables are generated, never typed"

requirements-completed: [MEAS-01, MEAS-02, MEAS-03, MEAS-04]

coverage:
  - id: D1
    description: "run-matrix.sh stores the fresh cache (6 runs) and the aged cache snapshot (7 runs) with checked identities, one input digest per cache and one tool tree, and publishes 13 JSON files plus matrix.json"
    requirement: MEAS-02
    verification:
      - kind: other
        ref: "Task 1 and Task 2 <verify> jq gates on matrix.json and aged-snapshot.json (all true); matrix length 13; store_du_k and max_rss_bytes above 0 in every run"
        status: pass
    human_judgment: false
  - id: D2
    description: "The aged cache stayed read-only: the clone snapshot equals the source and the source is unchanged"
    requirement: MEAS-02
    verification:
      - kind: other
        ref: "aged-snapshot.json: source_before, source_after and snapshot all 7,413 files and 9,022,796,929 bytes; same figures re-measured after cargo test"
        status: pass
    human_judgment: false
  - id: D3
    description: "The report separates whole-entry duplicates, chunk dedup and compression, with apparent, allocated and index size, for both caches and both modes; the embedded tables equal render-tables.sh output"
    requirement: MEAS-03
    verification:
      - kind: other
        ref: "Task 3 <verify>: diff of render-tables.sh output against the tables block (empty), required headings, 7cc309de present, no home path in docs/measurements"
        status: pass
    human_judgment: false
  - id: D4
    description: "MEAS-01 plain size and MEAS-04 determinism are answered in the report from the committed JSON"
    requirement: MEAS-01
    verification:
      - kind: other
        ref: "matrix.json orig_bytes 569,744,490 and orig_allocated_bytes 570,703,872 equal fill-summary.json cache figures; determinism counts equal determinism-compare.json"
        status: pass
    human_judgment: false
  - id: D5
    description: "Whether the numbers guide the design well enough to choose profile, decode and normalizer is a judgement"
    verification: []
    human_judgment: true
    rationale: "The report states facts and a short reading; the design choice belongs to the later phases and the user."

duration: 40min
completed: 2026-12-18
---

# Phase 1 Plan 05: Matrix runs and phase report Summary

**All 13 matrix runs (fresh and aged cache, raw and decoded, three chunk profiles, plus one zstd level-3 run) are stored with checked identities, and the report shows decoded mode 19.1% smaller than raw on the aged cache (0.305 against 0.377 of the original) and 10.9% smaller on the fresh cache (0.867 against 0.973).**

## Performance

- **Duration:** about 40 min (start about 09:12Z, estimated: the start time was not recorded; end 09:52Z). The aged matrix itself took about 20 min with 2 jobs.
- **Tasks:** 3 (1 tracer, 2 auto)
- **Files:** 3 authored (2 scripts, 1 report) and 17 generated JSON files

## Accomplishments

- `run-matrix.sh`: resume, snapshot with APFS clone, one `cargo build --release --locked`, a job limit, `/usr/bin/time -l` for RSS, a 20 GiB free-space check, a consistency gate (one input digest, file count, original size and tool tree per cache; identities true; tool not dirty) and a publish step that replaces the home path with `~`. A second run of the fresh cache skipped all six cells.
- `render-tables.sh`: inputs, fill steps, separated figures and sizes per cache, decoded members by kind, re-encode check and the determinism table. It gives the same output under `/bin/bash` 3.2 and `env bash`.
- Fresh cache (454 files, 543.4 MiB): as written 0.973, decoded 0.867 at 4/8/32. Aged cache (7,413 files, 8,604.8 MiB): as written 0.377, decoded 0.305. In as-written mode the gain is chunk dedup (aged 5,392.0 MiB of chunk dedup, 3.3 MiB of whole-entry duplicates, 8.9 MiB of compression).
- Zstd level 3 makes the aged decoded 4/8/32 store 1.9% smaller than level 1. All 17,688 aged and 1,015 fresh members re-encode at level 3 to the exact stored frame.
- Index at 4/8/32: 4.5 MiB (raw) and 13.3 MiB (decoded) per stored GiB.
- Highest peak memory: 4.84 GiB (`aged-decoded-2-4-16-z1`).
- The aged cache was unchanged before and after: 7,413 files and 9,022,796,929 bytes. No sccache process ran.

## Task Commits

1. **Task 1 (tracer): runner, renderer, six fresh runs** - `b931141` (feat). The tracer `<verify>` was re-run after the commit and passed before the aged run started.
2. **Task 2: aged snapshot and seven aged runs** - `18656b8` (feat)
3. **Task 3: phase report** - `95efb61` (docs)

**Plan metadata:** the docs commit with this SUMMARY, STATE.md, ROADMAP.md and REQUIREMENTS.md follows.

## Deviations from Plan

None to the plan's scope. Three choices that differ from the plan text:

**1. [Judgement] `--jobs 2` for the aged run** instead of the default 4. Reason in key-decisions. Task 2 allows this (the plan says "up to 4 runs at a time"). Peak memory with 2 jobs was at most 4.84 GiB per run, so 4 would likely have been safe, but this was not tested.

**2. [Plan inconsistency] The plan names six no-growth fill steps (from research); `fill.tsv` shows seven.** Step 19 (`1b5c638d`) also added no file. The report lists all seven and gives no cause for the seven, because only the file counts were checked.

**3. [Plan note] `tool_git_sha` is not one value across the 13 runs** (8afa9f2 for fresh, b931141 for aged). The plan's gate is on `tool_tree`, which is identical. Stated in the report.

**Total deviations:** 0 auto-fixed, 3 notes. **Impact:** none on the numbers.

## Issues Encountered

None. No run failed; no snapshot retry was needed.

## Known Stubs

None.

## Threat Flags

None. T-01-17 to T-01-20 were handled as planned: the aged cache was read through a clone and its size matched before and after; deletions go through `safe_rm_under_root`; no file under `docs/measurements` contains the home path (checked with `grep -rl`); every result carries tool sha, tool tree and input digest. No new packages (`Cargo.lock` unchanged).

## Next Phase Readiness

Phase 1 has all five plans done. The data root `~/slicecache-measure` (about 23 GB of stores, an 8.4 GB snapshot, two clones) can be removed with `rm -rf ~/slicecache-measure`; the report says how. The report and its JSON are the input for the design of the later phases.

## Self-Check: PASSED

- FOUND: scripts/measure/run-matrix.sh, scripts/measure/render-tables.sh, docs/measurements/phase-01-dedup.md, docs/measurements/phase-01-dedup/matrix.json, aged-snapshot.json, 13 files in runs/.
- FOUND commits b931141, 18656b8, 95efb61 (ancestors of HEAD; `git rev-list --count 8afa9f2..HEAD` = 3 before this SUMMARY commit).
- Re-run: Task 1 and Task 2 verify commands (true), acceptance criteria (matrix length 13, store_du_k and max_rss_bytes above 0, snapshot method clone, `safe_rm_under_root` count 5, 6 fresh files), Task 3 verify (diff empty, headings, 7cc309de, no home path; 10 `##` headings, MEAS count 7, `develop` count 1), `cargo test --workspace --locked` (41 unit, 1 compare, 12 ingest tests pass).
