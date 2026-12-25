---
phase: "10"
slug: "faults-and-documentation"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-24"
---

# Phase 10 — Validation Strategy

> Retroactive Nyquist audit (State B: no VALIDATION.md, rebuilt from the PLAN, SUMMARY and
> VERIFICATION files). Audit base: `origin/develop` at 9088a6b.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` (built-in harness); real ccache 4.13+ and ninja for the fault tests (`SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache`); shell `grep` checks for the documentation |
| **Config file** | none (workspace `Cargo.toml`; CI in `.github/workflows/rust.yml`) |
| **Quick run command** | `RUSTC_WRAPPER= cargo test --locked -p slicecache --test cpp_faults` |
| **Full suite command** | `RUSTC_WRAPPER= SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache cargo test --workspace --locked` |
| **Estimated runtime** | ~2 min for the two fault files (real compiles, paused and killed processes) |

---

## Sampling Rate

- **After every task commit:** the test file of the task (`--test cpp_faults` or `--test ccache_faults`) or the doc grep line
- **After every plan wave:** `cargo test --locked -p slicecache --test cpp_faults --test ccache_faults --test cpp --test sccache`
- **Before `/gsd-verify-work`:** full suite must be green
- **Max feedback latency:** ~120 s

---

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 10-01-01 | 01 | 1 | CFLT-01 | T-10-01, T-10-03 | only a sandbox PID is killed; sandbox env only | integration | `cargo test -p slicecache --test cpp_faults a_server_killed` | ✅ | ✅ green |
| 10-01-02 | 01 | 1 | CFLT-01 | T-10-03 | stopped and full store: exit 0, byte-equal objects | integration | `cargo test -p slicecache --test cpp_faults` | ✅ | ✅ green |
| 10-01-03 | 01 | 1 | CFLT-01 | T-10-02, T-10-04 | busy store and paused peer: short wait; `Paused` resumes on drop | integration | `cargo test -p slicecache --test cpp_faults --test cpp --test sccache` | ✅ | ✅ green |
| 10-02-01 | 02 | 1 | CFLT-02 | T-10-05, T-10-06 | on/off texts match `setup.rs`; links resolve | doc check | 10-02 Task 1 verify line (grep + link check) | ✅ | ✅ green |
| 10-02-02 | 02 | 1 | CFLT-02 | T-10-05, T-10-06 | paths, toolchain, limits; time limits match the constants; no private project name | doc check | 10-02 Task 2 verify line | ✅ | ✅ green |
| 10-03-01 | 03 | 2 | CFLT-01 | T-10-08, T-10-10 | paused owner: get and put end before ccache's 10 s | integration (real ccache) | `SLICECACHE_TEST_REQUIRE_TOOLS=ccache cargo test -p slicecache --test ccache_faults paused` | ✅ | ✅ green |
| 10-03-02 | 03 | 2 | CFLT-01 | T-10-07, T-10-09, T-10-10 | killed owner/helper, owner that cannot open, full store: exit 0, byte-equal | integration (real ccache) | `SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache cargo test -p slicecache --test ccache_faults` | ✅ | ✅ green |
| 10-03-03 | 03 | 2 | CFLT-02 | T-10-11 | ccache part of the docs; fault texts agree with tests | doc check | 10-03 Task 3 verify line | ✅ | ✅ green |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

### Requirement coverage

| Requirement | Automated evidence | Status |
|-------------|--------------------|--------|
| CFLT-01 (stopped, slow or full slicecache is a miss on both paths; get ends before 10 s) | `tests/cpp_faults.rs` (7 tests), `tests/ccache_faults.rs` (7 tests); each asserts exit 0, byte-equal objects and a sign that the fault fired | COVERED |
| CFLT-02 (docs: use, path rule, same toolchain, limits) | grep and link-check verify lines of 10-02 and 10-03 against `docs/cpp.md`, `README.md` and the code constants | COVERED |

The option P test of 10-01 (CPATH-03) is not counted: the owner dropped CPATH-03 on 2026-12-23 and the code and test were removed (`REQUIREMENTS.md`).

### Audit run (2026-12-24)

Run on this Mac with real ccache 4.14.3 and ninja (`SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache`): `cpp_faults` 7 passed, `ccache_faults` 7 passed. The doc verify lines of 10-02 (Tasks 1, 2) and 10-03 (Task 3) pass. The security audit of this phase found one doc omission (the 30 s fault memory after a server that ran before the request and does not open the store); `docs/cpp.md` now names it (commit 1d307d7).

---

## Wave 0 Requirements

Existing infrastructure covers all phase requirements.

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| The C/C++ page reads clearly for a new user | CFLT-02 | Clarity is a human judgment; the automated checks cover only that each fact is there and agrees with the code | Read `docs/cpp.md` from the README link and follow "Switch it on" on a clean machine |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references (none missing)
- [x] No watch-mode flags
- [x] Feedback latency < 120 s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** approved 2026-12-24

## Validation Audit 2026-12-25

| Metric | Count |
|---|---|
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |
