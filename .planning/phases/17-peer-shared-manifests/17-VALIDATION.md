---
phase: "17"
slug: "peer-shared-manifests"
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2027-01-02"
---

# Phase 17 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. The full test map is in `17-RESEARCH.md` §"Validation Architecture"; this file is the contract.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | `cargo test` (Rust built-in) |
| **Config file** | none (workspace `Cargo.toml`; the fork `third_party/sccache/Cargo.toml`) |
| **Quick run command** | fork: `cd third_party/sccache && CARGO_BUILD_JOBS=4 RUSTC_WRAPPER= nice -n 15 cargo test --lib --locked <name>`; slicecache: `CARGO_BUILD_JOBS=4 RUSTC_WRAPPER= nice -n 15 cargo test -p <crate> --locked <name>` |
| **Full suite command** | `CARGO_BUILD_JOBS=4 RUSTC_WRAPPER= nice -n 15 cargo test --workspace --locked` and, in `third_party/sccache`, `cargo test --lib --locked` with the same environment |
| **Estimated runtime** | several minutes per full suite (day time only, never 00:00–06:00) |

---

## Sampling Rate

- **After every task commit:** the quick command of the tests that the task adds or changes.
- **After every plan wave:** both full suites.
- **Before `/gsd-verify-work`:** both full suites green, then the real-build proof (D-15).
- **Builds:** never from 00:00 to 06:00; `-j 4`, nice 15; never the installed slicecache, `~/.cargo/config.toml` or sccache port 4226 (`RUSTC_WRAPPER` set empty).

---

## Per-Task Verification Map

The planner fills the task IDs. Each row of the "Phase Requirements to Test Map" in `17-RESEARCH.md` must map to one task of one plan.

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| see plans | — | — | PEER-04 | T-17-* | a crafted or broken peer entry is a miss or a verified preprocess | unit / integration | see each PLAN `<verify>` | ❌ W0 | ⬜ pending |

---

## Wave 0 Requirements

- [ ] `third_party/sccache/src/test/mock_storage.rs` records the keys of `put` and `get` and the new result key of a direct put
- [ ] a delayed `PeerService` on `VirtualClock` for the `daemon.rs` tests
- [ ] a helper that writes a crafted `PreprocessorCacheEntry` as bytes for integration tests

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| A new machine gets direct hits from its peer on a real abseil build, and verify on B shows 0 mismatches | PEER-04 (SC1) | needs two machines and a real build | `scripts/measure/cmake-peer.sh peer abseil` with the direct and verify knobs, after `measure_gate EXPECT_MIN --no-wait` on the Mac, day time (17-DESIGN.md §11) |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
