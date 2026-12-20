---
phase: 01-aged-cache-dedup-measurement
plan: 01
subsystem: measurement
tags: [rust, cargo-workspace, sliceFS, chunk-store, sccache, dedup, ci]

requires: []
provides:
  - Cargo workspace with toolchain pin 1.100.1 and the SliceFS chunk-store git dependency at tag v2.7.0
  - slicecache-measure crate (modules cache, store, packs, account) and the `ingest` subcommand in raw mode
  - Schema-1 JSON accounting with the size identities checked by the tool
  - CI workflow rust.yml (fmt, clippy -D warnings, test, all --locked)
affects: [01-02, 01-03, 01-04, 01-05, phase-02-daemon, phase-03-sccache-front]

actuals:
  tokens: 11783
  tasks: 3
  commits: 4

plan_head_before: bacee109f4e2269142b48dc33e664d9bafd18b07
plan_head_after: 5b6b69d5fd399298f1e81183bb92e9ed794b032e

tech-stack:
  added: [chunk-store (git, v2.7.0), zip 9 (no default features), zstd 0.13, blake3 1, clap 4, serde, serde_json, anyhow, tempfile]
  patterns:
    - "One new store directory per run; a non-empty --store is refused"
    - "Every accounting figure comes from the entry bytes, for_each_entry and the pack tables, never from estimates"
    - "Thin clap binary over a library, so Phase 2 and 3 can lift store.rs"

key-files:
  created:
    - Cargo.toml
    - Cargo.lock
    - rust-toolchain.toml
    - crates/slicecache-measure/Cargo.toml
    - crates/slicecache-measure/src/lib.rs
    - crates/slicecache-measure/src/main.rs
    - crates/slicecache-measure/src/cache.rs
    - crates/slicecache-measure/src/store.rs
    - crates/slicecache-measure/src/packs.rs
    - crates/slicecache-measure/src/account.rs
    - crates/slicecache-measure/tests/ingest_roundtrip.rs
    - .github/workflows/rust.yml
  modified:
    - .gitignore

key-decisions:
  - "chunk_dedup_saving_bytes, manifest_bytes and compression.saving_bytes are i64 in the JSON so a negative value is reported as a failed identity instead of a panic or silent wrap"
  - "check_store_path resolves the nearest existing ancestor of --store, so a store that does not exist yet and lies inside the cache (or behind a symlink into it) is still refused"
  - "Directories are not counted in store apparent or allocated size; only regular files are (per RESEARCH F5)"

patterns-established:
  - "Pattern: JSON accounting field names are the contract for the render script of plan 01-05"
  - "Pattern: unit tests live in each module; integration tests drive the built binary through CARGO_BIN_EXE_slicecache-measure"

requirements-completed: [MEAS-02, MEAS-03]

coverage:
  - id: D1
    description: "slicecache-measure ingest stores an sccache-layout directory as written (raw mode, 4/8/32 KiB, zstd level 1) in a new SliceFS store and writes the schema-1 JSON accounting"
    requirement: MEAS-02
    verification:
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#raw_ingest_end_to_end"
        status: pass
    human_judgment: false
  - id: D2
    description: "The accounting separates whole-entry duplicates, chunk dedup, manifest overhead and compression, and reports stored payload, index, apparent and allocated sizes, with identities checked and a failed identity exiting non-zero after the JSON is written"
    requirement: MEAS-03
    verification:
      - kind: unit
        ref: "crates/slicecache-measure/src/account.rs#tests (consistent_value_passes, broken_h_plus_i_names_the_identity, negative_saving_is_a_failure_not_a_panic, raw_mode_logical_must_equal_orig)"
        status: pass
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#raw_ingest_end_to_end"
        status: pass
    human_judgment: false
  - id: D3
    description: "The cache stays read-only input: a store inside the cache and a non-empty store are refused, a read-only cache tree is ingested with an unchanged listing, and malformed packs are rejected with the file named"
    verification:
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#read_only_cache_is_ingested_and_left_untouched"
        status: pass
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#non_empty_store_is_refused_and_no_json_is_written"
        status: pass
      - kind: integration
        ref: "crates/slicecache-measure/tests/ingest_roundtrip.rs#store_inside_the_cache_is_refused"
        status: pass
      - kind: unit
        ref: "crates/slicecache-measure/src/packs.rs#tests (wrong magic, short file, length mismatch)"
        status: pass
    human_judgment: false
  - id: D4
    description: "CI workflow runs fmt, clippy -D warnings and tests on toolchain 1.100.1 for pull requests; gitflow.yml is unchanged"
    verification:
      - kind: other
        ref: "ruby YAML parse of .github/workflows/rust.yml; git diff --quiet 8a8c053 -- .github/workflows/gitflow.yml; cargo fmt --check; cargo clippy --workspace --all-targets --locked -- -D warnings; cargo test --workspace --locked (all local, all pass)"
        status: pass
    human_judgment: true
    rationale: "The workflow itself has not run on GitHub yet; the same commands pass locally, and its first real run happens when the feature branch gets a pull request"

duration: 5min
completed: 2026-12-18
status: complete
---

# Phase 1 Plan 01: Walking Skeleton Summary

**Cargo workspace and `slicecache-measure ingest`: an sccache directory goes into a new SliceFS v2.7.0 store as written, and the tool reads the store's pack tables back to write a schema-1 JSON accounting with its size identities checked.**

## Performance

- **Duration:** 5 min
- **Started:** 2026-12-18T08:30:17Z
- **Completed:** 2026-12-18T08:35:25Z
- **Tasks:** 3
- **Files modified:** 13 (12 created, 1 modified; Cargo.lock generated)

## Accomplishments

- Tracer path works end to end on a synthetic sccache-layout cache: walk, raw bodies, `FileWriter` into a new on-disk store at 4/8/32 KiB and zstd level 1, `for_each_entry` chunk listing, `sync` and `close`, pack-table parse, JSON.
- The accounting chain (original, logical, whole-entry duplicates, chunk refs and unique bytes, chunk dedup saving, manifest bytes, compression saving, stored payload, index, apparent and allocated store size, ratios) is written with `identities_ok`; a broken identity makes the binary exit non-zero after the JSON is on disk.
- Hardening: non-empty `--store` refused ("not empty"), a store equal to or inside the cache refused (also when it does not exist yet), pack files with wrong magic, short length or wrong total length rejected with the file name, lease renewed every 15 s, and a read-only cache tree ingests with an unchanged (rel, len, mtime) listing.
- CI: `.github/workflows/rust.yml` runs fmt, clippy `-D warnings` and tests, all `--locked`, on toolchain 1.100.1 with `contents: read` and only `actions/checkout`. `gitflow.yml` has no diff against 8a8c053.
- Cargo.lock resolves chunk-store to `git+https://github.com/o2alexanderfedin/slicefs?tag=v2.7.0#223f7a6683e9b4049b92f84efdd6920f4154e3c0`. `cargo tree -e features -i zip` shows no `time` feature.

Tracer verified end-to-end before expansion (`raw_ingest_end_to_end` re-run, 1 passed).

## Task Commits

1. **Task 1: End-to-end raw ingest (tracer)** - `a97f780` (feat)
2. **Task 2: Harden the slice (TDD)**
   - RED: `5e12d25` (test) - 2 unit and 2 integration tests failed: non-empty store and store inside cache were not refused
   - GREEN: `2431b8b` (feat) - refusals and lease renewal; 19 unit and 6 integration tests pass
3. **Task 3: CI workflow and rustfmt** - `5b6b69d` (chore)

**Plan metadata:** the docs commit that adds this SUMMARY, STATE.md and ROADMAP.md follows.

## Files Created/Modified

- `Cargo.toml`, `rust-toolchain.toml`, `Cargo.lock`, `.gitignore` - virtual workspace (resolver 3), pin 1.100.1, lock file, `/target` ignored
- `crates/slicecache-measure/Cargo.toml` - manifest with the SliceFS git dependency at tag v2.7.0
- `crates/slicecache-measure/src/cache.rs` - sccache directory walk, zip/passthrough classification, apparent and allocated sizes
- `crates/slicecache-measure/src/store.rs` - `Profile`, `open_new_store`, `put_body`, `close_store`, `check_store_path`
- `crates/slicecache-measure/src/packs.rs` - `slfspak2` tail and table parser, store totals
- `crates/slicecache-measure/src/account.rs` - `Accounting` (schema 1), `measure`, `check_identities`, `display_path`
- `crates/slicecache-measure/src/main.rs`, `src/lib.rs` - thin clap binary and the library root
- `crates/slicecache-measure/tests/ingest_roundtrip.rs` - 6 integration tests through the built binary
- `.github/workflows/rust.yml` - CI

## Decisions Made

- Signed (i64) fields for E, F and G so a negative result is an identity failure that is written to the JSON, not a panic.
- `check_store_path` canonicalizes the cache and the nearest existing ancestor of the store, then compares by path components, so `cache2` next to `cache` is allowed and a not-yet-created store inside the cache is refused.
- `Mode` derives `Default` (Raw) so `Accounting` can derive `Default`; plan 01-03 adds `Decoded` without touching `main.rs`.

## Deviations from Plan

None - plan executed exactly as written.

Notes that are not deviations:

- The plan said unused `zip` and `zstd` dependencies fire no lint. On 1.100.1 cargo prints a manifest warning (`cargo::unused_dependencies`) for them. It is not rustc or clippy output, so `clippy -D warnings` still passes. It goes away when plan 01-03 uses both crates.
- Rust cargo commands ran with `PATH="$HOME/.cargo/bin:$PATH"`; `RUSTC_WRAPPER` was not set.

## Issues Encountered

None. One compile error in the new test (`FileReader::read` needs `&mut self`) was fixed before the RED commit.

## Authentication Gates

None.

## Known Stubs

None.

## Threat Flags

None. The new surface (store directory creation, the CI workflow) is covered by T-01-01, T-01-02 and T-01-05 of the plan's threat model.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- Plan 01-02 (fill and determinism scripts) does not depend on this plan's code; plan 01-03 adds `Mode::Decoded` and `entry.rs` to `account.rs` and `lib.rs`.
- The JSON field names of schema 1 are fixed for the render script of plan 01-05.
- Not yet run: the tool on the real aged cache (`~/Library/Caches/Mozilla.sccache`) and a first GitHub run of `rust.yml`; both come with later plans and the pull request.

---
*Phase: 01-aged-cache-dedup-measurement*
*Completed: 2026-12-18*

## Self-Check: PASSED

- All 13 files in `key-files` exist on disk.
- Commits a97f780, 5e12d25, 2431b8b and 5b6b69d are ancestors of HEAD; `git rev-list --count bacee109..HEAD` = 4.
- Plan verification re-run: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` (19 unit + 6 integration passed); gitflow.yml unchanged against 8a8c053.
- Acceptance criteria of Tasks 1 to 3 re-checked (tag, default-features, Cargo.lock commit, channel, `/target`, rustc 1.100.1, test counts, grep counts).
