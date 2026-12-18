---
phase: "1"
slug: "aged-cache-dedup-measurement"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-17"
---

# Phase 1 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Source: 01-RESEARCH.md § Validation Architecture.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust built-in test harness (`cargo test`), `tempfile` 3 |
| **Config file** | none — Wave 0 adds `rust-toolchain.toml` (1.100.1) and the workspace `Cargo.toml` |
| **Quick run command** | `cargo test -p slicecache-measure --lib` |
| **Full suite command** | `cargo test --workspace && cargo clippy --workspace -- -D warnings` |
| **Estimated runtime** | ~30 seconds (after first build) |

---

## Sampling Rate

- **After every task commit:** Run `cargo test -p slicecache-measure --lib`
- **After every plan wave:** Run the full suite command
- **Before `/gsd-verify-work`:** Full suite green, plus one smoke ingest of the fresh cache in both modes at 4/8/32 with the accounting identities passing
- **Max feedback latency:** 60 seconds

---

## Per-Task Verification Map

Task IDs are filled by the planner; requirement → test mapping:

All cargo commands run from the repo root with `PATH="$HOME/.cargo/bin:$PATH"` first (cargo is not on PATH in non-login shells). The crate is lib + bin, so `--lib` works. Only one positional test filter is allowed; extra filters go after `--`. A filter that matches nothing exits 0, so "0 passed" counts as a failure. There is no `scan` subcommand: the cache walk is covered by `cache::` unit tests, and plain size comes from the fill script and the `files`/`orig_*` fields of every ingest JSON.

| Task | Requirement | Behavior | Test Type | Automated Command | File Exists | Status |
|------|-------------|----------|-----------|-------------------|-------------|--------|
| 01-01 T1 | MEAS-02, MEAS-03 | raw ingest end to end through the binary: chain fields, whole-entry dup, identities, zstd objects | integration | `cargo test -p slicecache-measure --locked --test ingest_roundtrip raw_ingest_end_to_end` | ❌ W0 | ⬜ pending |
| 01-01 T2 | MEAS-01, MEAS-03 | cache walk (CACHEDIR.TAG skipped, zip/non-zip, apparent + allocated), profile parse, non-empty / inside-cache store refused, bad packs rejected, identity failure detected | unit | `cargo test -p slicecache-measure --locked --lib -- cache:: store:: packs:: account::` | ❌ W0 | ⬜ pending |
| 01-01 T2 | MEAS-02, MEAS-03 | read-back equals input, read-only cache unchanged, random input compresses little, CLI refuses non-empty store | integration | `cargo test -p slicecache-measure --locked` | ❌ W0 | ⬜ pending |
| 01-01 T3 | all | fmt, clippy -D warnings, tests (same as CI); gitflow.yml unchanged | lint + suite | `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked` | ❌ W0 | ⬜ pending |
| 01-02 T1 | MEAS-01 | fill script: toolchain, dedicated server, `cache_location` check, per-commit rc/seconds, plain size (2-commit smoke) | smoke | `scripts/measure/fill-sccache.sh --dry-run` then `scripts/measure/fill-sccache.sh --name smoke --commits 2`; gate: `jq -e` on `logs/smoke/fill-summary.json` | ❌ W0 | ⬜ pending |
| 01-02 T2 | MEAS-01 | 20-commit fill published | data gate | `jq -e` on `docs/measurements/phase-01-dedup/fill-summary.json` (20 steps rc 0, last commit 7cc309de, toolchain 1.100.1) | ❌ W0 | ⬜ pending |
| 01-02 T3 | MEAS-04 | same commit built twice into two empty caches; key and byte counts consistent | data gate | `scripts/measure/determinism.sh --fresh`; gate: `jq -e` on `docs/measurements/phase-01-dedup/determinism-builds.json` | ❌ W0 | ⬜ pending |
| 01-03 T1 | MEAS-02 | decoded ingest end to end; entry codec round trip, deterministic repack (1980 dates), caps, non-zip and truncated input | integration + unit | `cargo test -p slicecache-measure --locked --test ingest_roundtrip decoded_ingest_end_to_end` and `cargo test -p slicecache-measure --locked --lib -- entry::` | ❌ W0 | ⬜ pending |
| 01-03 T2 | MEAS-02, MEAS-03 | 3 profiles x 2 modes hold identities, zstd level recorded, canonical dups, re-encode check, decoded read-back, zip `time` feature absent | integration | `cargo test -p slicecache-measure --locked` plus `cargo tree -p slicecache-measure -e features -i zip --locked` check | ❌ W0 | ⬜ pending |
| 01-04 T1 | MEAS-04 | `compare` verdicts: identical, order_only, header_only, member_bytes_differ, member_set_differ, non_zip_differ, unreadable | integration + unit | `cargo test -p slicecache-measure --locked --test compare_cli compare_end_to_end` and `cargo test -p slicecache-measure --locked --lib -- compare::` | ❌ W0 | ⬜ pending |
| 01-04 T2 | MEAS-04 | tool compare of the determinism caches agrees with the shell counts | data gate | `jq -e --slurpfile d .../determinism-builds.json ... determinism-compare.json` | ❌ W0 | ⬜ pending |
| 01-05 T1 | MEAS-02, MEAS-03 | fresh matrix: 6 runs, one input digest, one tool tree, tables render; tool orig bytes == fill plain size | data gate | `scripts/measure/run-matrix.sh --cache fresh`; gate: `jq -e` on `matrix.json` and `render-tables.sh` | ❌ W0 | ⬜ pending |
| 01-05 T2 | MEAS-02, MEAS-03 | aged matrix from one snapshot: 7 runs, one input digest, level 1/3 pair, re-encode check | data gate | `scripts/measure/run-matrix.sh --cache aged`; gate: `jq -e` on `matrix.json` and `aged-snapshot.json` | ❌ W0 | ⬜ pending |
| 01-05 T3 | MEAS-01..04 | report tables equal a fresh render; required sections; no home path under docs/measurements | doc gate | `diff <(render-tables.sh ...) <(tables block of the report)` plus heading greps | ❌ W0 | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] Workspace `Cargo.toml`, `rust-toolchain.toml` (1.100.1), `/target` in `.gitignore`
- [ ] `crates/slicecache-measure/` skeleton and the test files above
- [ ] Test helper that builds a synthetic sccache entry (zip, Stored members holding zstd level-3 frames) and a synthetic `k0/k1/<64 hex>` cache dir
- [ ] `scripts/measure/*.sh` with `--dry-run` printing environment and toolchain

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| 20-commit fill | MEAS-01 | ~16-30 min of real builds (run in background, resumable) | Run `scripts/measure/fill-sccache.sh`; the published `fill-summary.json` is gated by `jq -e` |
| Full matrix on aged cache | MEAS-02/03 | ~20-60 min, reads a snapshot of the 8.4 GiB cache (run in background, resumable) | Run `scripts/measure/run-matrix.sh --cache aged`; `matrix.json` is gated by `jq -e` |
| Determinism | MEAS-04 | Two clean builds (~8-10 min) | Run `scripts/measure/determinism.sh --fresh` (commit defaults to 7cc309de; `--commit SHA` to change) |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 60s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
