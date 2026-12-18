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

| Requirement | Behavior | Test Type | Automated Command | File Exists | Status |
|-------------|----------|-----------|-------------------|-------------|--------|
| MEAS-01 | `scan` lists files, skips `CACHEDIR.TAG`, classifies zip / non-zip, sums apparent and allocated bytes | unit | `cargo test -p slicecache-measure cache::` | ❌ W0 | ⬜ pending |
| MEAS-01 | fill script: toolchain, `cache_location` check, per-commit rc/seconds, file count | smoke (manual, 2 commits) | `scripts/measure/fill-sccache.sh --commits 2` | ❌ W0 | ⬜ pending |
| MEAS-02 | `decode_entry` round trip of a synthetic zip with zstd members; repack deterministic | unit | `cargo test -p slicecache-measure entry::` | ❌ W0 | ⬜ pending |
| MEAS-02 | ingest both modes, default + custom profile, read-back equals input | integration | `cargo test -p slicecache-measure --test ingest_roundtrip` | ❌ W0 | ⬜ pending |
| MEAS-02 | non-zip passes through unchanged in decoded mode | unit | `cargo test -p slicecache-measure entry::passthrough` | ❌ W0 | ⬜ pending |
| MEAS-03 | pack accounting identities; zstd count >0 for compressible, 0 for random | integration | `cargo test -p slicecache-measure --test ingest_roundtrip packs` | ❌ W0 | ⬜ pending |
| MEAS-03 | whole-entry dup and chunk dedup figures on synthetic entries | integration | same file | ❌ W0 | ⬜ pending |
| MEAS-03 | identities enforced (non-zero exit if broken); bad pack rejected; non-empty store refused | unit | `cargo test -p slicecache-measure account:: packs:: store::` | ❌ W0 | ⬜ pending |
| MEAS-04 | `compare`: order-only vs identical vs differing member | unit | `cargo test -p slicecache-measure compare::` | ❌ W0 | ⬜ pending |
| MEAS-04 | `determinism.sh` end to end on one commit | smoke (manual) | `scripts/measure/determinism.sh <commit>` | ❌ W0 | ⬜ pending |
| All | full matrix on the fresh cache; spot-check JSON vs `du -sk` | smoke | `scripts/measure/run-matrix.sh --cache fresh` | ❌ W0 | ⬜ pending |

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
| 20-commit fill | MEAS-01 | ~16 min of real builds | Run `scripts/measure/fill-sccache.sh`, check file count and size in its output |
| Full matrix on aged cache | MEAS-02/03 | ~1 h, reads 8.4 GiB | Run `scripts/measure/run-matrix.sh --cache aged`, read report |
| Determinism | MEAS-04 | Two clean builds | Run `scripts/measure/determinism.sh <commit>` |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 60s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
