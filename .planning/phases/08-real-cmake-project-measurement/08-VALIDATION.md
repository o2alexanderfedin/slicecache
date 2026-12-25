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
> part checks the code that the numbers rest on (the baseline subcommand), the safety guards of
> the scripts, and the committed rows and report (read-only record checks from the plans).
> Making the numbers again stays manual-only.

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
| 08-01-03 | 01 | 1 | CMEAS-01, CMEAS-03 | — | N/A | record check (read-only) | plan 08-01 Task 3 `python3 -I` check on `docs/measurements/cmake-front/abseil-macos.jsonl` (steps present, rows valid, series >= 3) | ✅ | ✅ green |
| 08-01-04 | 01 | 1 | CMEAS-01 | — | N/A | record check (read-only) | plan 08-01 Task 4 `grep` checks on `docs/measurements/cmake-front.md` (Apple clang, non-cacheable, entry, Method, Limits) | ✅ | ✅ green |
| 08-02-01 | 02 | 2 | CMEAS-01 | T-08-04 | the owner's clang2rust is cloned, never built in place | integration (stub HOME) | `... cmake_front_refuses_a_work_folder_of_the_owner` (WORK in `~/projects/clang2rust` refused) | ✅ | ✅ green |
| 08-02-02 | 02 | 2 | CMEAS-01 | T-08-05, T-08-06 | rows hold no private path or file name | record check (read-only) | `! grep -Eq '/Users/\|clang2rust/\|\.cpp' docs/measurements/cmake-front/clang2rust-macos.jsonl` and the step/arm set of plan 08-02 Task 2 | ✅ | ✅ green (the plan's `all valid` part fails on the 3 tests-ON rows: owner override 1 in 08-VERIFICATION.md; the SHA part reads a private file outside the repo and was not run) |
| 08-02-03 | 02 | 2 | CMEAS-01 | T-08-05 | report holds aggregates only | record check (read-only) | plan 08-02 Task 3 `grep` checks on `docs/measurements/cmake-front.md` (no owner path) | ✅ | ✅ green |
| 08-03-01 | 03 | 3 | CMEAS-02, CMEAS-03 | T-08-07 | a machine name other than slicecache-a/b is refused before any command runs | integration (stub HOME) | `cargo test -p slicecache-measure --test baseline_cli -- cmake_peer_refuses_a_machine_that_is_not_allowed` | ✅ | ✅ green |
| 08-03-02 | 03 | 3 | CMEAS-02, CMEAS-03 | T-08-08 | group key not in rows | record check (read-only) | plan 08-03 Task 2 `python3 -I` check on `abseil-linux.jsonl` and `abseil-peer.jsonl` (GCC rows valid; 3 peer rows valid with `bad_chunks` 0) and `! grep -qi group_key` | ✅ | ✅ green |
| 08-03-03 | 03 | 3 | — | T-08-09, T-08-10 | N/A | record check (read-only) | `test -s docs/measurements/cmake-front/clang2rust-linux.txt` (D-28 fallback branch; override 2) | ✅ | ✅ green |
| 08-03-04 | 03 | 3 | CMEAS-02, CMEAS-03 | — | N/A | record check (read-only) | plan 08-03 Task 4 `grep` checks (`## Linux`, two machines, Phase 9, GCC, `Phase 8 result` in 09-CONTEXT.md) | ✅ | ✅ green |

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

The tests only call the scripts on paths that their guards refuse, with `SCCACHE_BIN=/nonexistent`
so that a broken guard stops at the program check. No build, server or machine command runs.

The record checks are the read-only parts of the plans' `<automated>` blocks. They read only
committed files, so they run in seconds and need no build. They check that the committed rows and
report hold what the requirements ask for. They do not make the numbers again: that needs the
real builds below.

---

## Manual-Only Verifications

Each requirement has an automated check above (guard tests and record checks). These rows are
the parts that only a real run can show again.

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| abseil cold, warm, second folder, series of 4 on macOS (Apple clang): hit rate, non-cacheable reasons, disk use, time | CMEAS-01, CMEAS-03 | Real builds of about 440 compiles each; the result is the committed record, not a code property | Read `docs/measurements/cmake-front/abseil-macos.jsonl`: 9 rows, all `valid: true`, warm and folder 439 of 439 hits. To repeat: `WORK=... PROJECT=abseil scripts/measure/cmake-front.sh count cold warm folder series nocache` (hours, owner machine) |
| The same on Linux with GCC 13.3 | CMEAS-03 | Needs the OrbStack machine slicecache-a | `abseil-linux.jsonl`: 9 valid rows. To repeat: `scripts/measure/cmake-peer.sh single abseil ...` |
| Bytes that machine B gets from its peer | CMEAS-02 | Needs two machines and a group key | `abseil-peer.jsonl`: B hits 439 of 439, `bytes_received` about 0.161 of the entry bytes, `bad_chunks` 0. To repeat: `scripts/measure/cmake-peer.sh peer abseil` |
| clang2rust matrix and the ccache reference arm | CMEAS-01 | Private project of the owner; 47 min per cold build | `clang2rust-macos.jsonl`: 11 valid src rows; tests-ON rows not valid (owner override 1 in 08-VERIFICATION.md) |
| The committed report agrees with the rows in each number | CMEAS-01..03 | Report is prose and tables | Done by gsd-verifier (08-VERIFICATION.md, rows re-read) |
| The tiny self-test end to end | CMEAS-01 | Runs real CMake builds and the sccache server | `W=$(mktemp -d ~/slicecache-measure/t.XXXX); WORK=$W PROJECT=tiny scripts/measure/cmake-front.sh count cold warm folder series nocache` |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] Feedback latency < 10s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** approved 2026-12-24
