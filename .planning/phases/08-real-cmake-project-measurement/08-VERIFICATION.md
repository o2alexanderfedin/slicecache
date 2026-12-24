---
phase: 08-real-cmake-project-measurement
verified: 2026-12-24T05:17:46Z
status: passed
score: 21/21 must-haves verified (2 by override)
covered_files:
  - .planning/phases/08-real-cmake-project-measurement/08-01-PLAN.md
  - .planning/phases/08-real-cmake-project-measurement/08-01-SUMMARY.md
  - .planning/phases/08-real-cmake-project-measurement/08-02-PLAN.md
  - .planning/phases/08-real-cmake-project-measurement/08-02-SUMMARY.md
  - .planning/phases/08-real-cmake-project-measurement/08-03-PLAN.md
  - .planning/phases/08-real-cmake-project-measurement/08-03-SUMMARY.md
  - crates/slicecache-measure/src/baseline.rs
  - crates/slicecache-measure/src/lib.rs
  - crates/slicecache-measure/src/main.rs
  - crates/slicecache-measure/tests/baseline_cli.rs
  - docs/measurements/cmake-front.md
  - docs/measurements/cmake-front/abseil-linux.jsonl
  - docs/measurements/cmake-front/abseil-macos.jsonl
  - docs/measurements/cmake-front/abseil-peer.jsonl
  - docs/measurements/cmake-front/clang2rust-linux.txt
  - docs/measurements/cmake-front/clang2rust-macos.jsonl
  - scripts/measure/cmake-front.sh
  - scripts/measure/cmake-peer.sh
  - scripts/measure/cmake-report.py
covered_digest: "v4:sha256:6a559b3e90f99553c42ca937dc93912f879b62912dd8ea0596b9463954e52ec0"
behavior_unverified: 0
overrides_applied: 2
overrides:
  - must_have: "clang2rust rows exist for cold, 2 warm, a worktree and a series of 4 first-parent develop commits that change cpp/src; each row is valid (08-02)"
    reason: "The full matrix (cold, 2 warm, worktree, series c2-c4, ccache reference) exists and is valid for the clang2rust src part (N = 377, tests OFF). The tests-ON pass ran cold and 2 warm only (N = 1,141; rows marked valid: false because 1 compile was neither hit nor miss); its folder, series and ccache steps were stopped by owner decision (2026-12-23): about 5 more hours at 4 jobs on the shared Mac, repeating the src results. clang2rust is not a roadmap success criterion; the roadmap criteria rest on abseil-cpp."
    accepted_by: "owner (decision of 2026-12-23 as recorded in 08-02-SUMMARY.md and docs/measurements/cmake-front.md 'With the tests'; entered by gsd-verifier)"
    accepted_at: "2026-12-23T00:00:00Z"
  - must_have: "clang2rust on Linux follows D-28: a probe of at most 90 minutes; if configure and the cpp2rust target build pass, a src-only peer run; else the report names the reason and Linux stays abseil only (08-03)"
    reason: "The probe was not started. The owner's time rule for the 08-03 run allowed only the builds that the success criteria need (a cold clang2rust build took 47 min at 4 jobs on the Mac, plus LLVM 22 and a Rust nightly on both machines). The fallback branch holds: docs/measurements/cmake-front/clang2rust-linux.txt and the report name the reason, and Linux stays abseil only. D-28 was 'accepted by default, owner may override'; CONTEXT says clang2rust is never the GCC data point, so SC3 does not depend on it."
    accepted_by: "owner (time rule of the 08-03 run as recorded in 08-03-SUMMARY.md Deviation 1 and clang2rust-linux.txt; entered by gsd-verifier)"
    accepted_at: "2026-12-24T00:00:00Z"
human_verification: []
---

# Phase 8: Real CMake Project Measurement Verification Report

**Phase Goal:** Numbers from a real CMake project show if C/C++ builds get the store-once gain and the peer gain that Rust builds get. Until this phase, chunk dedup for C/C++ entries is a hypothesis.
**Verified:** 2026-12-24T05:17:46Z
**Status:** passed
**Re-verification:** No (initial verification)

Method of this pass: the committed rows and the report were read, and the report figures were checked against the raw JSONL rows. No build or measurement was run (owner rule for this pass). The only test evidence is the CI result of the merged PRs #76 and #80 (rust and macos jobs green).

## Goal Achievement

The goal is achieved. abseil-cpp gives C/C++ numbers on both compilers and on two machines. Store once: one build is kept in 0.225 (Apple clang) and 0.205 (GCC) of the plain entry bytes; Rust is 0.19. Peer: machine B gets 439 of 439 compiles for 0.161 of the entry bytes over the network, with 0 bad chunks; Rust is 0.17. The hypothesis has an answer: most of the store gain is zstd, not chunk dedup, within one abseil build (baseline/disk 0.84 and 0.76); chunk dedup pays across versions (0.97 and 0.89 after 4 commits) and within one clang2rust build (1.12). The report states this plainly, and 09-CONTEXT.md has the note.

### Observable Truths

| # | Truth | Status | Evidence |
|---|---|---|---|
| 1 | SC1: one script measures abseil-cpp cold, warm, second folder and a series of 3 or more commits, and reports hit rate, non-cacheable reasons, disk use against plain entries, and time | VERIFIED | `scripts/measure/cmake-front.sh` (1,243 lines, steps count/cold/warm/folder/series/nocache). `abseil-macos.jsonl`: 9 rows, all `valid: true`; cold hits 1, warm 439 x3, folder 439, series c2/c3/c4 438/377/439, `not_cached` `{}` in every row; `slicecache.entry_bytes` 754,162,156 and `disk_bytes` 170,008,576 (0.225); `wall` and `cpu` in every row. Report tables match the rows (719.2 MiB / 162.1 MiB). |
| 2 | SC2: the same measurement between two machines reports the bytes that the second machine received from its peer | VERIFIED | `abseil-peer.jsonl`: B peer x3, `bytes_received` 169,958,869 / 170,594,567 / 170,557,647 (162.1 to 162.7 MiB) against `bytes_served_peers` about 1,056 MB (0.161); hits 439 of 439 each; `bad_chunks` 0; `toolchain_equal: true` on all 6 rows. Report section "Two machines". |
| 3 | SC3: the script runs on macOS with Apple clang and on Linux with GCC, and the report gives both | VERIFIED | macOS rows: `compiler` "Apple clang version 21.0.0", `platform` "Darwin x86_64". Linux rows: `toolchain` "c++ (Ubuntu 13.3.0-6ubuntu2~24.04.2) 13.3.0" (unedited field; the `compiler` field had "GCC: " added after capture, as the report Method states), `platform` "Linux x86_64". Report table "macOS and Linux side by side". |
| 4 | 08-01: the tiny profile runs end to end, writes one row per build, warm and folder hits = N minus non-cacheable | VERIFIED | The `tiny` generator and all steps are in the script; the same run path produced the 9 abseil macOS and 9 abseil Linux rows. Not run again in this pass (no-builds rule): the "under 5 minutes" figure rests on the 08-01 and 08-03 records only. |
| 5 | 08-01: each row holds project, platform, compiler, step, label, N, hits/misses, not_cached, slicecache stats, wall/CPU, load, SHA | VERIFIED | Row keys read from the JSONL: `project`, `platform`, `compiler`, `step`, `label`, `n`, `hits`, `misses`, `not_cached`, `slicecache{entries,entry_bytes,disk_bytes,evicted,refused,...}`, `wall`, `cpu`, `load`, `slicecache_sha`. |
| 6 | 08-01: the measurement never uses the owner's caches | VERIFIED | Every cache row has `location_ok: true` and `cache_location` "slicecache: $WORK/store". Script: unsets inherited variables (lines 120-123), `RUSTC_WRAPPER=` (132), refuses a WORK in the owner's clang2rust, `~/Library/Caches` or `~/.local/share/slicecache` (71), a WORK-only `rm` (88), explicit launchers (383). Port 4226 appears only in a comment. |
| 7 | 08-01: second-folder gate (no first-root path in objects; `ninja -n` has no compile) | VERIFIED | `folder` rows: `gate_path_objects` 0 and `gate_ninja_compiles` 0 (macOS and Linux); clang2rust folder row also 0/0. |
| 8 | 08-01: `slicecache-measure baseline` adds objects to a cumulative state, BLAKE3 whole-file dedup, zstd-1 sizes; each row carries it | VERIFIED | `crates/slicecache-measure/src/baseline.rs` (120 lines, uses blake3 and zstd); `tests/baseline_cli.rs` has 2 tests, run by `cargo test --workspace --locked` in CI (green on #76 and #80). Every cache row has `baseline{distinct,files,raw_bytes,zstd_bytes,...}`. |
| 9 | 08-01: report has the abseil macOS table (N, cold, warm, folder, series 4, no cache, reasons, disk ratios, baseline ratios, time, ctest) | VERIFIED | `docs/measurements/cmake-front.md` "abseil-cpp on macOS (Apple clang)"; ctest 359/359 is in the `smoke` field of the warm-3, folder and nocache rows. |
| 10 | 08-02: nothing built, configured or written in the owner's clang2rust repo | VERIFIED | Script: `git clone -q --no-hardlinks` into WORK (line 338), refuses a clone inside the owner tree, reads the owner repo with `--no-optional-locks`, configures with `-S` on the clone. Report Method states the `compile_commands.json` link and `git status` were the same before and after (run-time fact, not re-checkable now). |
| 11 | 08-02: the clang2rust profile configures like the owner (LLVM 22.1.4, Ninja, Debug, tests on) with explicit launchers and empty RUSTC_WRAPPER | VERIFIED | Script lines 324-354: LLVM 22.1.4 prefix, `-DCPP2RUST_BUILD_TESTS=${C2R_TESTS:-ON}`; rows `compiler` "clang version 22.1.4"; the tests-ON rows (N = 1,141) show the tests-on configure built. |
| 12 | 08-02: rows for cold, 2 warm, worktree and series of 4, each valid | PASSED (override) | src part (N = 377): all 11 rows valid, both arms. Tests-ON pass: cold and 2 warm only, `valid: false` ("hits + misses != N - not_cached"). Override: owner decision of 2026-12-23 (see frontmatter). |
| 13 | 08-02: ccache reference arm (sandboxed CCACHE_DIR and CCACHE_CONFIGPATH) has cold, 2 warm, worktree rows with ccache stats and cache size | VERIFIED | 4 `arm: ccache` rows with `ccache_stats`, `ccache_size_bytes`, `ccache_conf.base_dir` "<clone>"; script lines 971-989. |
| 14 | 08-02: second-folder result split into kept-per-folder and other misses | VERIFIED | clang2rust folder row: `folder_split` {misses 2, kept_per_folder 2, other_misses 0, freed_by_rule_k 4, matches_row true}. |
| 15 | 08-02: committed clang2rust rows and report hold only aggregates | VERIFIED | `commit` is null in every clang2rust row; the only 40-hex value is slicecache's own `slicecache_sha`; no `/Users/` path or source file name. The report names only generic folder labels (`cpp/src`, `<clone>/cpp/build`). |
| 16 | 08-03: cmake-peer.sh runs only on slicecache-a and slicecache-b | VERIFIED | `scripts/measure/cmake-peer.sh` lines 29-35: any other name ends with "is not allowed". |
| 17 | 08-03: `cargo test -p slicecache --test cpp` with ninja required passes with GCC before Linux numbers | VERIFIED | The run on slicecache-a (19 of 19) is in the report only. Independent evidence: the Ubuntu CI job runs `cargo test --workspace --locked` with `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache` (cc is GCC there), green on #80. |
| 18 | 08-03: abseil matrix with GCC 13.3 on slicecache-a has valid rows with the same fields | VERIFIED | `abseil-linux.jsonl`: 9 rows, all valid; cold 1, warm 439 x3, folder 439, series 438/377/439, nocache; evicted/refused 0; `jobs` 4. |
| 19 | 08-03: peer run: B empty store, other folder length, 3 runs with bytes_received vs bytes_served_peers, hits vs N, bad_chunks 0, time; B no cache and B local; equal toolchains | VERIFIED | `abseil-peer.jsonl`: A cold, B peer x3, B nocache, B local; `toolchain_equal: true` on all rows; bad_chunks 0. A's 487.4 MiB sent equals the sum of B's 3 `bytes_received`. |
| 20 | 08-03: clang2rust on Linux follows D-28 | PASSED (override) | Probe not started; `clang2rust-linux.txt` and the report give the reason; Linux stays abseil only. Override: owner time rule of the 08-03 run (see frontmatter). |
| 21 | 08-03: report gives macOS and Linux side by side, two-machine bytes, Phase 9 verdict; 09-CONTEXT.md has a note | VERIFIED | Report sections "macOS and Linux side by side", "Two machines", "Phase 9 verdict"; `09-CONTEXT.md` "## Phase 8 result" with the ratios and the recommendation. |

**Score:** 21/21 truths verified (19 VERIFIED, 2 PASSED by override; 0 present, behavior-unverified)

### Required Artifacts

| Artifact | Expected | Status | Details |
|---|---|---|---|
| `scripts/measure/cmake-front.sh` | single-machine runner, profiles tiny/abseil/clang2rust | VERIFIED | `bash -n` passes; contains `zero-stats`, `no-hardlinks`, `CCACHE_CONFIGPATH` |
| `scripts/measure/cmake-report.py` | JSONL to Markdown | VERIFIED | contains `disk_bytes`, `entry_bytes` |
| `scripts/measure/cmake-peer.sh` | two-machine driver | VERIFIED | `bash -n` passes; contains `slicecache-b`, `orb -m` |
| `crates/slicecache-measure/src/baseline.rs` | per-file zstd baseline | VERIFIED | uses blake3; CLI tests green in CI |
| `docs/measurements/cmake-front.md` | report | VERIFIED | 383 lines. The tool check for 08-03 says "Missing pattern: bytes_received": the report writes "Bytes received" in prose. The section exists with the values; this is a pattern literal miss, not a stub. |
| `docs/measurements/cmake-front/abseil-macos.jsonl` | raw rows | VERIFIED | 9 rows |
| `docs/measurements/cmake-front/abseil-linux.jsonl` | raw rows | VERIFIED | 9 rows |
| `docs/measurements/cmake-front/abseil-peer.jsonl` | peer rows | VERIFIED | 6 rows |
| `docs/measurements/cmake-front/clang2rust-macos.jsonl` | aggregate rows | VERIFIED | 14 rows (11 src valid, 3 tests-ON not valid) |
| `docs/measurements/cmake-front/clang2rust-peer.jsonl` | (only if the D-28 probe passed) | N/A | Not made: probe not started (override 2) |

### Key Link Verification

| From | To | Via | Status | Details |
|---|---|---|---|---|
| cmake-front.sh | lib.sh | `. "$here/lib.sh"` | WIRED | line 48 |
| cmake-front.sh | linked sccache | explicit `-DCMAKE_*_COMPILER_LAUNCHER` | WIRED | line 383 |
| cmake-report.py | cmake-front.md | rendered tables | WIRED | the report tables have the renderer's columns |
| cmake-front.sh | owner's clang2rust | read-only clone | WIRED | The tool says "Pattern 'clone --no-hardlinks' not found": line 338 is `git clone -q --no-hardlinks`. Pattern literal miss. |
| cmake-front.sh | ccache | `CCACHE_DIR`, `CCACHE_CONFIGPATH` in WORK | WIRED | lines 971, 1090 |
| cmake-peer.sh | cmake-front.sh | `orb -m <machine> bash` | WIRED | line 51 |
| cmake-front.md | 09-CONTEXT.md | Phase 9 verdict note | WIRED | "## Phase 8 result" links back to the report |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|---|---|---|---|---|
| cmake-front.md tables | hits, bytes, ratios, times | committed JSONL rows (from `sccache --show-stats --stats-format=json`, `slicecache stats --json`, `/usr/bin/time -p`) | yes: report values match the rows (for example 754,162,156 B = 719.2 MiB; 170,008,576 B = 162.1 MiB; 169,958,869 B = 162.1 MiB) | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|---|---|---|---|
| Scripts parse | `bash -n cmake-front.sh && bash -n cmake-peer.sh` | ok | PASS |
| Report figures match rows | python3 summary of all 4 JSONL files | all checked values agree | PASS |
| Builds and tests | not run | no-builds rule of this pass; CI of #76 and #80 is green | SKIP |

### Probe Execution

No `scripts/*/tests/probe-*.sh` exists, and the plans declare no probe. Not applicable.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|---|---|---|---|---|
| CMEAS-01 | 08-01, 08-02 | A script measures a real CMake project (abseil-cpp first): cold, warm, second folder, series of 3+; hit rate, non-cacheable reasons, disk against plain entries, time | SATISFIED | Truths 1, 4-9. REQUIREMENTS.md still showed it as Pending (left open by 08-01 because 08-02 was not done); updated with this verification. |
| CMEAS-02 | 08-03 | The same measurement between two machines reports bytes received from the peer | SATISFIED | Truths 2, 19 |
| CMEAS-03 | 08-01, 08-03 | Runs on macOS (Apple clang) and Linux (GCC) | SATISFIED | Truths 3, 17, 18 |

No orphaned requirements: REQUIREMENTS.md maps only CMEAS-01 to CMEAS-03 to Phase 8.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|---|---|---|---|---|
| (phase files) | - | TBD/FIXME/XXX | none found | - |
| (phase files) | - | TODO/HACK/PLACEHOLDER, "Measured in plan 08-0N", "not ready" | none found | The 08-01 stubs were filled by 08-02 and 08-03 |
| `clang2rust-macos.jsonl` | rows 12-14 | 1 of 1,141 compiles neither hit nor miss (tests-ON pass) | Warning | Rows are marked not valid and not used for any criterion. Likely the same accounting item as in `deferred-items.md` (a get during the lazy store opening). |

### Test Quality Audit

| Test File | Linked Req | Active | Skipped | Circular | Assertion Level | Verdict |
|---|---|---|---|---|---|---|
| `crates/slicecache-measure/tests/baseline_cli.rs` | CMEAS-01 (baseline column) | 2 | 0 | no (expected zstd sizes are computed with the zstd crate on fixture bytes, not by the tool) | Value | OK |

Disabled tests on requirements: 0. Circular patterns: 0. Insufficient assertions: 0.

### Decision Coverage

All trackable CONTEXT.md decisions are honored by shipped artifacts (32 of 32).

### Human Verification Required

N/A. This is a measurement phase. Its results are committed rows and a report, and they were checked against each other in this pass.

### Gaps Summary

No gaps. The roadmap criteria rest on abseil-cpp, and the abseil rows support all three on both platforms and between two machines. Two plan truths about the extra project clang2rust were cut by owner decisions: the tests-ON matrix (stopped after cold and 2 warm builds) and the Linux probe (not started). Both are recorded as overrides with their source. Things to know:

- The tool checks report 2 failures. Both are pattern literal misses (`clone -q --no-hardlinks`; "Bytes received" in prose). They are not defects.
- The tiny self-test time ("under 5 minutes") and the 19-of-19 GCC test run on slicecache-a were not run again in this pass. The CI Ubuntu job gives independent evidence for the GCC tests.
- The macOS abseil rows of 08-01 were taken before the 4-job rule (load 41 to 168). The report says to compare their hits and CPU time only.

---

_Verified: 2026-12-24T05:17:46Z_
_Verifier: Claude (gsd-verifier)_
