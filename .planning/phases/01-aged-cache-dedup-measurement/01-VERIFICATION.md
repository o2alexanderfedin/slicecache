---
phase: 01-aged-cache-dedup-measurement
verified: 2026-12-18T10:30:00Z
status: passed
score: 12/12 must-haves verified
covered_files:
  - ".planning/phases/01-aged-cache-dedup-measurement/01-01-PLAN.md"
  - ".planning/phases/01-aged-cache-dedup-measurement/01-01-SUMMARY.md"
  - ".planning/phases/01-aged-cache-dedup-measurement/01-02-PLAN.md"
  - ".planning/phases/01-aged-cache-dedup-measurement/01-02-SUMMARY.md"
  - ".planning/phases/01-aged-cache-dedup-measurement/01-03-PLAN.md"
  - ".planning/phases/01-aged-cache-dedup-measurement/01-03-SUMMARY.md"
  - ".planning/phases/01-aged-cache-dedup-measurement/01-04-PLAN.md"
  - ".planning/phases/01-aged-cache-dedup-measurement/01-04-SUMMARY.md"
  - ".planning/phases/01-aged-cache-dedup-measurement/01-05-PLAN.md"
  - ".planning/phases/01-aged-cache-dedup-measurement/01-05-SUMMARY.md"
  - "crates/slicecache-measure/src/account.rs"
  - "crates/slicecache-measure/src/compare.rs"
  - "crates/slicecache-measure/src/entry.rs"
  - "crates/slicecache-measure/src/main.rs"
  - "crates/slicecache-measure/src/store.rs"
  - "docs/measurements/phase-01-dedup.md"
  - "docs/measurements/phase-01-dedup/matrix.json"
  - "scripts/measure/fill-sccache.sh"
  - "scripts/measure/lib.sh"
  - "scripts/measure/run-matrix.sh"
covered_digest: "v4:sha256:c8d3551e68bfb2d4a7c8e724c9b1de5d2655f834ec5d9627395dc274b0f16e1f"
behavior_unverified: 0
overrides_applied: 0
human_verified:
  - item: "Resume path of the fill script (and WR-03 / WR-04 guards)"
    result: passed
    date: 2026-12-18
    note: "The test found that the WR-03 count check missed a lost file. It was fixed in 3254c21 (a per-step file list) and re-tested."
---

# Phase 1: Aged-Cache Dedup Measurement Verification Report

**Phase Goal:** As a developer, I want to measure an aged sccache cache in a SliceFS store, so that real dedup numbers guide the design.
**Verified:** 2026-12-18
**Status:** passed
**Re-verification:** Yes, after the human resume test (2026-12-18)

The phase goal is achieved. Real, internally consistent dedup numbers exist for an aged sccache cache, and the report that carries them is reproducible from committed data. The resume path of the fill script was then tested by hand. The test found and fixed one weak guard (see Human Verification).

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1 / MEAS-01: one sccache cache filled from about 20 consecutive commits of one Rust project (one path, one toolchain), plain size recorded | VERIFIED | `fill-commits.txt` has 20 SHAs ending at `7cc309de...`. `fill-summary.json`: 20 steps, rustc 1.100.1, one `clone_path`, `tree_equals_tag_v2_7_0: true`. Plain size is 454 files, 569,744,490 bytes, 570,703,872 allocated, `du -sk` 557,336. Every fresh run in `matrix.json` has `orig_bytes` 569744490 and 454 files, so the tool agrees with the shell figure. |
| 2 | SC2 / MEAS-02: the cache is stored in a SliceFS chunk store in two modes (as written, zstd decoded) and the stored size is recorded for each, with no daemon | VERIFIED | `matrix.json` holds 13 runs: raw and decoded, three profiles, both caches, plus one level-3 run. The binary uses `chunk-store` pinned to tag v2.7.0 (`Cargo.lock` has commit `223f7a66...`). I recomputed the figures from the JSON: aged raw 4/8/32 is 3,399,842,100 B (0.377 of original), aged decoded is 2,748,915,725 B (0.305), fresh raw is 554,148,668 B (0.973), fresh decoded is 493,989,037 B (0.867). The report's 19.1% and 10.9% gains and the 1.9% level-3 gain (52,614,907 B) match. Tests `decoded_ingest_end_to_end` and `read_back_decoded_body` pass. |
| 3 | SC3 / MEAS-03: per mode, whole-entry duplicates, chunk dedup and compression are separate figures, plus apparent, allocated and index size | VERIFIED | The report has "separated figures" and "sizes" tables for both caches. The tables in the report equal the output of `scripts/measure/render-tables.sh` byte for byte (I ran it, exit 0, diff clean). All 13 runs have `identities_ok: true`. Manifest bytes, canonical duplicates and the figure definitions (A to L) are given. |
| 4 | SC4 / MEAS-04: the report states whether compiling the same input twice gives byte-identical entries | VERIFIED | Section "Determinism (MEAS-04)": no, 138 of 387 differ. `determinism-compare.json` has 387 keys on both sides, 0 only on one side, 249 identical, 138 differ, all 138 `order_only`. The 12 compare tests pass, including `swapped_member_order_is_order_only`. The cause named in the report (a `HashMap` in sccache's `rust.rs`) is not re-checked here (no sccache source offline). The data supports `order_only`, so the verdict does not depend on it. |
| 5 | The tool writes the full accounting chain to JSON and checks identities, exiting non-zero after writing the JSON when one fails | VERIFIED | `account.rs` has `check_identities` and a test (`broken_h_plus_i_names_the_identity`). Every published run has `identities_ok: true`. |
| 6 | The tool only reads the cache: it refuses a `--store` inside `--cache` and a non-empty `--store`, and refuses a `--json` path inside an input (WR-01) | VERIFIED | Tests `read_only_cache_is_ingested_and_left_untouched`, `store_inside_the_cache_is_refused`, `non_empty_store_is_refused_and_no_json_is_written`, `check_output_path_refuses_inputs_and_inside` and `compare_does_not_change_the_caches` all pass. The original aged cache still has 7,413 files and 9,022,796,929 bytes (I counted them), directory mtime 2026-12-17 (before the work). |
| 7 | Decoded mode re-packs deterministically; a non-zip or failed entry passes through and is counted; decode never panics on cache content | VERIFIED | Entry tests (`round_trip_keeps_names_order_modes_and_plain_bytes`, determinism, cap tests, truncated input errors) pass. The runs show 0 decode failures and 356 and 67 pass-throughs. The re-encode check is 17,688 of 17,688 (aged) and 1,015 of 1,015 (fresh). |
| 8 | The aged cache was read through an APFS clone snapshot, equal to the source in files and bytes | VERIFIED | `aged-snapshot.json`: source before, source after and snapshot all equal 7,413 files, 9,022,796,929 B, 9,037,410,304 allocated, `du_k` 8,825,604. My own count of the live cache gives the same files and bytes. |
| 9 | One input and one tool build across all runs of a cache | VERIFIED | One `input_digest` per cache (`803a885b63dc` aged, `350a6cc47435` fresh). One `tool_tree` `9e4c7f73...`, `tool_dirty: false` in all 13. I confirmed `git rev-parse 8afa9f2:crates/slicecache-measure` and `b931141:crates/slicecache-measure` both equal `9e4c7f73...`. |
| 10 | The report's tables are generated from committed JSON and match the report | VERIFIED | The `render-tables.sh` output equals the `tables:begin` to `tables:end` block (diff clean). Narrative figures I spot-checked against `matrix.json` (ratios, 19.1%, 10.9%, 1.2% within-smallest claim, 4.84 GiB peak RSS, level-3 delta) all match. |
| 11 | CI runs fmt, clippy `-D warnings` and tests on the pinned toolchain, and `gitflow.yml` is unchanged | VERIFIED | `.github/workflows/rust.yml` has the three steps with `--locked`, a 20-minute timeout and a SHA-pinned checkout. `rust-toolchain.toml` pins 1.100.1. Locally: `cargo fmt --check` OK, clippy `-D warnings` clean, `cargo test --workspace --locked` gives 43 + 1 + 12 passed, 0 failed. I did not run the workflow on GitHub. |
| 12 | The fill and the matrix are resumable; scripts never point a server at the aged cache or the default port, and delete only below the data root | VERIFIED | The guards exist (`safe_rm_under_root`, `refuse_aged_dir`, port 4226 named as never used). The manual test of 2026-12-18 (see Human Verification) covered the fill resume, the lost-files guard, and both WR-04 free-space guards. |

**Score:** 12/12 truths verified

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `rust-toolchain.toml` | pin 1.100.1 | VERIFIED | Present, channel 1.100.1 |
| `crates/slicecache-measure/Cargo.toml` | `tag = "v2.7.0"` | VERIFIED | `chunk-store` git dependency with tag v2.7.0 |
| `Cargo.lock` | commit `223f7a66...` | VERIFIED | Present on 5 package entries |
| `src/account.rs`, `store.rs`, `packs.rs`, `cache.rs`, `entry.rs`, `compare.rs`, `main.rs` | accounting, store, pack parser, walk, codec, compare, CLI | VERIFIED | All exist, are substantive, are exercised by tests and produced the published data |
| `tests/ingest_roundtrip.rs`, `tests/compare_cli.rs` | end-to-end tests | VERIFIED | 12 and 1 tests pass |
| `.github/workflows/rust.yml` | CI | VERIFIED | See truth 11 |
| `scripts/measure/{lib,fill-sccache,determinism,run-matrix,render-tables}.sh`, `fill-commits.txt` | scripts | VERIFIED (exists, used) | `fill-commits.txt` has 20 SHA lines plus 2 comment lines, last is `7cc309de...` |
| `docs/measurements/phase-01-dedup/{fill-summary,determinism-builds,determinism-compare,aged-snapshot,matrix}.json`, `fill.tsv`, `runs/` (13 files) | published data | VERIFIED | All present, mutually consistent |
| `docs/measurements/phase-01-dedup.md` | the report, with `tables:begin` | VERIFIED | Present, covers MEAS-01 to MEAS-04 |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| `main.rs` | `account::measure` | `Cmd::Ingest` | WIRED | `main.rs:78` |
| `account.rs` | `store::put_body`, `packs::read_store` | measure loop | WIRED | `account.rs:427`, `:341` |
| `account.rs` | `entry::decode_entry_with` | decoded mode | WIRED | `account.rs:264` |
| `compare.rs` | `entry::read_members`/`decode_member` | verdicts | WIRED | `compare.rs:9`, `:203` |
| `Cargo.toml` | `Cargo.lock` | tag to commit | WIRED | Resolved to `223f7a66...` |
| `render-tables.sh` | `matrix.json` and other JSON | jq | WIRED | Ran it, output equals the report block |
| `run-matrix.sh` | `lib.sh` / ingest binary | source, `slicecache-measure ingest` | WIRED | Produced all 13 runs |

### Data-Flow Trace (Level 4)

| Artifact | Data Variable | Source | Produces Real Data | Status |
|----------|---------------|--------|--------------------|--------|
| Report tables | matrix.json runs | real ingests of the clone snapshot and fresh cache (7,413 and 454 files), pack tables read from disk | Yes | FLOWING |
| Report determinism table | determinism-compare.json | member-level compare of two real caches (387 keys) | Yes | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Report tables equal the generator output | `render-tables.sh docs/measurements/phase-01-dedup` diffed with the report block | identical | PASS |
| Aged cache unchanged | file and byte count of `~/Library/Caches/Mozilla.sccache` | 7413 files, 9022796929 B | PASS |
| Build and tests | `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace --locked` | clean; 56 passed, 0 failed | PASS |
| Tool tree of published runs equals committed code at the run commits | `git rev-parse <commit>:crates/slicecache-measure` | `9e4c7f73...` for both | PASS |
| Fills and matrix | not re-run (instructed; about 1 hour) | published data checked instead | SKIPPED |

### Probe Execution

No probe scripts are declared by the plans or present (`scripts/*/tests/probe-*.sh`). SKIPPED.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| MEAS-01 | 01-02, 01-05 | Fill one sccache cache from about 20 commits, record plain size | SATISFIED | Truth 1 |
| MEAS-02 | 01-01, 01-03, 01-05 | Store in SliceFS, as written and decoded, record stored size | SATISFIED | Truth 2 |
| MEAS-03 | 01-01, 01-03, 01-05 | Separate whole-entry dups, chunk dedup, compression; apparent, allocated, index | SATISFIED | Truth 3 |
| MEAS-04 | 01-02, 01-04, 01-05 | Check byte-identical entries for the same input twice | SATISFIED | Truth 4 |

All four IDs in the PLAN frontmatter (01-01: MEAS-02, MEAS-03; 01-02: MEAS-01, MEAS-04; 01-03: MEAS-02, MEAS-03; 01-04: MEAS-04; 01-05: all four) appear in REQUIREMENTS.md, marked Complete and mapped to Phase 1. REQUIREMENTS.md maps no other ID to Phase 1, so there are no orphaned requirements.

### Decisions in 01-CONTEXT.md

Honored: Rust crate `crates/slicecache-measure` in a root workspace with SliceFS pinned to v2.7.0; two caches (fresh plus aged, aged read only); fixed clone path; three profiles in both modes on both caches; `cargo build --workspace --all-targets`, `SCCACHE_CACHE_SIZE=50G`, rustc 1.100.1; decoded mode is a re-pack to stored members; report in `docs/measurements/` with JSON beside it; large data outside the repo. One deviation, explained in the report: `develop` was used instead of `main` for the commit range (CONTEXT left the exact range to Claude's discretion; the end tree equals tag v2.7.0).

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (none) | | No TBD/FIXME/XXX/TODO/HACK/`todo!` in `crates`, `scripts`, `.github` or the report | n/a | n/a |

### Notes (no gap, for the record)

- **Published results come from the pre-review tool.** The 13 runs used tool tree `9e4c7f73...`. The review fixes WR-01 and WR-06 changed `entry.rs`, `main.rs` and `store.rs` (HEAD tree is `224dab79...`). The new decode cap defaults to 4 GiB, far above any real entry, and the others are path guards, so the numbers are not affected. The report states the tool tree used, so this is traceable, but it does not mention the later fixes.
- **`.planning/ROADMAP.md` still shows Phase 1 as `[ ]`** while the plans are 5/5 executed. This is orchestrator bookkeeping, not a code gap.
- **Review items IN-01 to IN-05** remain open by design (`fix_scope: critical_warning`).
- **Aged cache is a weaker data point** than the fresh one, as the report says. It is a clear caveat in the text, not a defect.

### Human Verification Required

#### 1. Resume path of the fill script (and WR-03 / WR-04 guards)

**Test:** Run `scripts/measure/fill-sccache.sh --commits 3` with `SLICECACHE_MEASURE_ROOT` set to a scratch directory. Stop it after step 1 or 2 and run it again. Then delete some files from the fresh cache and run it again. Optionally, run `scripts/measure/run-matrix.sh --cache fresh` with low free space (or a patched `MIN_FREE_KIB`) to see the WR-04 refusal.
**Expected:** The second run prints `resuming after step N` and builds only the remaining commits, without cleaning `target/` or the cache. After files are removed, the script exits with `cache has X files, but step N ended with Y; refusing to resume`. The matrix runner refuses to start a cell or a full copy when free space is below the limit.
**Why human:** This is state-transition logic in shell. No test covers it, the fill resume was never run, and the WR-03 and WR-04 changes were only syntax-checked. The measurement data does not depend on it (the fill ran in one uninterrupted pass), so accepting the risk is also a valid choice.

**Result (2026-12-18): passed, after one fix.**
- Interrupt: a 2-commit fill into the run name `resumetest` was stopped by SIGTERM during step 2. No process was left and no server was listening on port 4297. `fill.tsv` kept only step 1.
- WR-03 (first try): one step-1 file was removed and the run resumed. **The guard did not fire.** The interrupted step 2 had already added 7 entries (393 files against 386 recorded), and these hid the loss. The run finished as a full fill without the file.
- Fix `3254c21`: each step saves the sorted cache file list (`files-after-NN.txt`), and resume requires every listed file to still exist. Runs that have no list keep the count check.
- WR-03 (re-test): the same scenario now stops with `cache lost 1 file(s) that step 1 left; refusing to resume`. No server starts and `fill.tsv` is unchanged. When the file was put back, the resume printed `resuming after step 1 of 2`, built only step 2 and finished: 2 rows, both file lists, `cache_location_ok: true`.
- WR-04: these runs used a scratch data root, a `df` stand-in with a fixed free size, and a `cp` stand-in that refuses APFS clones.
  - With 30 GiB free, `--jobs 2` stops before any store with `less than 20 GiB per job free`, and `--jobs 1` starts cells.
  - The aged full-copy fallback stops with `not enough space for a full copy` at 10 GiB free. At 30 GiB free it copies, and the copy is checked equal to the source.
- All test data was removed afterwards. The published measurement data was not touched.

### Gaps Summary

No gaps. All four roadmap success criteria and all four requirements (MEAS-01 to MEAS-04) are met by real, internally consistent, reproducible data in the codebase. The report figures match the committed JSON and the generator output, the tool code builds and its 56 tests pass, and the original aged cache is unchanged. The one human-verification item (the fill resume with the WR-03 and WR-04 guards) passed after the fix in `3254c21`.

---

_Verified: 2026-12-18_
_Verifier: Claude (gsd-verifier)_

**Note (2026-12-18):** the opening of `docs/measurements/phase-01-dedup.md` was rewritten to state the decision first. No measured figure or table changed. The digest was refreshed without a new verifier run.
