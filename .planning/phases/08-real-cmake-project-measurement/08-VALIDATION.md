---
phase: "08"
slug: "real-cmake-project-measurement"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-24"
---

# Phase 08 — Validation Strategy

> Retroactive validation (State B: no VALIDATION.md existed; rebuilt from the PLAN, SUMMARY and
> VERIFICATION files). Phase 8 is a measurement phase. Its results are committed JSONL rows and a
> report, made by real builds on the Mac and in two OrbStack machines. Those builds are not
> repeatable in a test run (hours of build time, private project, machines). So the automated
> part checks the code that the numbers rest on (the baseline subcommand) and the safety guards of
> the scripts. The measured numbers stay manual-only, with the committed rows as their evidence.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | cargo test (Rust integration tests); `bash -n`; `python3 -m py_compile` |
| **Config file** | `crates/slicecache-measure/Cargo.toml` |
| **Quick run command** | `RUSTC_WRAPPER= cargo test -p slicecache-measure --test baseline_cli` |
| **Full suite command** | `RUSTC_WRAPPER= cargo test -p slicecache-measure` |
| **Estimated runtime** | ~5 seconds after the build |

---

## Sampling Rate

- **After every task commit:** Run the quick command
- **After every plan wave:** Run the full command
- **Before `/gsd-verify-work`:** Full suite must be green
- **Max feedback latency:** 10 seconds

---

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 08-01-01 | 01 | 1 | CMEAS-01, CMEAS-03 | T-08-01, T-08-02 | WORK in HOME, the repo or an owner cache folder is refused before any folder is made | integration (stub HOME) | `cargo test -p slicecache-measure --test baseline_cli -- the_measure_scripts_parse cmake_front_refuses_a_work_folder_of_the_owner` | ✅ | ✅ green |
| 08-01-02 | 01 | 1 | CMEAS-01 | — | N/A | integration | `cargo test -p slicecache-measure --test baseline_cli -- whole_file_duplicates_count_once_over_runs a_state_file_in_the_build_folder_is_refused` | ✅ | ✅ green |
| 08-01-03 | 01 | 1 | CMEAS-01, CMEAS-03 | — | N/A | record check | committed `abseil-macos.jsonl` (9 rows, all valid) | ✅ | manual-only (see below) |
| 08-01-04 | 01 | 1 | CMEAS-01 | — | N/A | record check | `docs/measurements/cmake-front.md` sections | ✅ | manual-only |
| 08-02-01 | 02 | 2 | CMEAS-01 | T-08-04 | the owner's clang2rust is cloned, never built in place | integration (stub HOME) | `... cmake_front_refuses_a_work_folder_of_the_owner` (WORK in `~/projects/clang2rust` refused) | ✅ | ✅ green |
| 08-02-02 | 02 | 2 | CMEAS-01 | T-08-06 | sandboxed ccache arm | record check | committed `clang2rust-macos.jsonl` | ✅ | manual-only |
| 08-02-03 | 02 | 2 | CMEAS-01 | T-08-05 | report holds aggregates only | record check | grep of the committed report for owner paths | ✅ | manual-only |
| 08-03-01 | 03 | 3 | CMEAS-02, CMEAS-03 | T-08-07 | a machine name other than slicecache-a/b is refused before any command runs | integration (stub HOME) | `cargo test -p slicecache-measure --test baseline_cli -- cmake_peer_refuses_a_machine_that_is_not_allowed` | ✅ | ✅ green |
| 08-03-02 | 03 | 3 | CMEAS-02, CMEAS-03 | T-08-08 | group key not in rows | record check | committed `abseil-linux.jsonl`, `abseil-peer.jsonl` | ✅ | manual-only |
| 08-03-03 | 03 | 3 | — | T-08-09 | N/A | — | not run (D-28 override 2, see 08-VERIFICATION.md) | — | n/a |
| 08-03-04 | 03 | 3 | CMEAS-02, CMEAS-03 | — | N/A | record check | report sections `## Linux`, two machines, Phase 9 | ✅ | manual-only |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

Existing infrastructure covers all phase requirements. This audit added three tests to the
existing file `crates/slicecache-measure/tests/baseline_cli.rs`:

- `the_measure_scripts_parse`: `bash -n` on `cmake-front.sh`, `cmake-peer.sh` and `lib.sh`.
- `cmake_front_refuses_a_work_folder_of_the_owner`: with HOME in a temporary folder, WORK equal to
  HOME, in `~/.cache`, `~/Library/Caches`, `~/.local/share/slicecache`, `~/projects/clang2rust`,
  `~/.cargo` or in the repo is refused with the right message, and the folder is not made.
- `cmake_peer_refuses_a_machine_that_is_not_allowed`: a machine that is not `slicecache-a` or
  `slicecache-b`, the same name twice, or three names are refused before `orb` is called.

The tests only call the scripts on paths that their guards refuse. No build, server or machine
command runs.

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| abseil cold, warm, second folder, series of 4 on macOS (Apple clang): hit rate, non-cacheable reasons, disk use, time | CMEAS-01, CMEAS-03 | Real builds of about 440 compiles each; the result is the committed record, not a code property | Read `docs/measurements/cmake-front/abseil-macos.jsonl`: 9 rows, all `valid: true`, warm and folder 439 of 439 hits. To repeat: `WORK=... PROJECT=abseil scripts/measure/cmake-front.sh count cold warm folder series nocache` (hours, owner machine) |
| The same on Linux with GCC 13.3 | CMEAS-03 | Needs the OrbStack machine slicecache-a | `abseil-linux.jsonl`: 9 valid rows. To repeat: `scripts/measure/cmake-peer.sh single abseil ...` |
| Bytes that machine B gets from its peer | CMEAS-02 | Needs two machines and a group key | `abseil-peer.jsonl`: B hits 439 of 439, `bytes_received` about 0.161 of the entry bytes, `bad_chunks` 0. To repeat: `scripts/measure/cmake-peer.sh peer abseil` |
| clang2rust matrix and the ccache reference arm | CMEAS-01 | Private project of the owner; 47 min per cold build | `clang2rust-macos.jsonl`: 11 valid src rows; tests-ON rows not valid (owner override 1 in 08-VERIFICATION.md) |
| The committed report agrees with the rows | CMEAS-01..03 | Report is prose and tables | Done by gsd-verifier (08-VERIFICATION.md, rows re-read) |
| The tiny self-test end to end | CMEAS-01 | Runs real CMake builds and the sccache server | `W=$(mktemp -d ~/slicecache-measure/t.XXXX); WORK=$W PROJECT=tiny scripts/measure/cmake-front.sh count cold warm folder series nocache` |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies (record tasks are manual-only by nature)
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] Feedback latency < 10s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** approved 2026-12-24
