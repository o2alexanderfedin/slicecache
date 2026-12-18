---
phase: 01-aged-cache-dedup-measurement
fixed_at: 2026-12-18T00:00:00Z
review_path: .planning/phases/01-aged-cache-dedup-measurement/01-REVIEW.md
iteration: 1
findings_in_scope: 6
fixed: 6
skipped: 0
status: all_fixed
---

# Phase 1: Code Review Fix Report

**Fixed at:** 2026-12-18
**Source review:** .planning/phases/01-aged-cache-dedup-measurement/01-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 6 (WR-01 to WR-06; IN-* excluded by `fix_scope: critical_warning`)
- Fixed: 6
- Skipped: 0

**Verification ran in the main checkout, not in a worktree.** The task said to stay on `feature/phase-01-dedup-measurement`, so no worktree was made. After the Rust changes, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace --locked` all passed (43 unit tests, 1 + 12 integration tests). Shell files were checked with `bash -n` only (shellcheck is not installed). No measurement fill or matrix run was started. `docs/measurements` is unchanged.

## Fixed Issues

### WR-01: `--json` output path is not guarded against the read-only cache

**Files modified:** `crates/slicecache-measure/src/store.rs`, `crates/slicecache-measure/src/main.rs`
**Commit:** 7ab8d80
**Applied fix:** Added `store::check_output_path(inputs, out)`. It resolves `out` and refuses a path that equals or lies inside any input dir. `ingest` calls it with `--cache`, and `compare` calls it with `--a` and `--b`, both before any work starts. A unit test covers inside, equal, outside and prefix-sibling paths. The reviewer's extra "parent directory must exist" check was left out on purpose: the existing integration tests write `--json` into the store directory, which ingest creates, so that check broke 3 tests. That part belongs to IN-03.

### WR-02: `server_location_ok` accepts a substring match

**Files modified:** `scripts/measure/lib.sh`
**Commit:** f5d5504
**Applied fix:** The `case` pattern now matches `"<dir>"` with both quotes. The recorded `fill-summary.json` shows that sccache prints `Local disk: "<dir>"`, so real output still matches. A quick check showed that `cache-a` no longer matches `cache-a2`.

### WR-03: Resume path never checks that the cache still matches the TSV

**Files modified:** `scripts/measure/fill-sccache.sh`
**Commit:** ef243fa
**Applied fix:** When resuming with `DONE > 0`, the script reads `files_after` of the last kept TSV row. It dies if the cache holds fewer files. A missing or emptied cache counts as 0 files, so it is caught. This is script logic that `bash -n` cannot test, so it needs a human check: **requires human verification**.

### WR-04: Disk-space guard misses the aged snapshot and parallel jobs

**Files modified:** `scripts/measure/run-matrix.sh`
**Commit:** 0bb7193
**Applied fix:** Before the full `cp -Rp` fallback, the script now checks that free space is at least the cache's allocated size plus `MIN_FREE_KIB`. In the cell loop, the free-space requirement is `MIN_FREE_KIB * JOBS`, so running jobs are covered. This is script logic that `bash -n` cannot test, so it needs a human check: **requires human verification**.

### WR-05: CI workflow has no timeout, concurrency control, and uses a tag-pinned action

**Files modified:** `.github/workflows/rust.yml`
**Commit:** 5e54a7b
**Applied fix:** Added `timeout-minutes: 20` and a `concurrency` group with `cancel-in-progress`. `actions/checkout` is pinned to `11d5960a326750d5838078e36cf38b85af677262` (the commit that the `v4` tag points to, read with `gh api`), with a `# v4` comment. The workflow only runs on GitHub, so it is not tested here.

### WR-06: Decoder caps do not bound total memory for a damaged or crafted entry

**Files modified:** `crates/slicecache-measure/src/entry.rs`
**Commit:** a2031b3
**Applied fix:** Added `Limits.max_entry_decoded` (default 4 GiB). `read_members` sums the declared member sizes and `decode_entry_with` sums the decoded lengths. Each fails with a "limit" error when the sum passes the cap. A new unit test shows that two members under the member cap trip the entry cap. The new field appears in `decode_limits` in the JSON of new runs. The published `matrix.json` is not changed and shows the old shape. The default is far above any real entry, so existing results do not change. I did not lower the peak memory of `account::ingest_file`, which holds three copies in decoded mode. The total cap bounds it, and a smaller change was the goal.

## Not in scope

IN-01 to IN-05 remain open in `01-REVIEW.md` (`fix_scope: critical_warning`).

---

_Fixed: 2026-12-18_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
