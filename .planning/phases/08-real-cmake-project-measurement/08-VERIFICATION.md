---
phase: 08-real-cmake-project-measurement
verified: 2026-12-24T17:00:00Z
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
covered_digest: "v4:sha256:f8410bebfaf5328c641338600f0e6682340684e82a7995827e56a21e6043c799"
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
re_verification:
  previous_status: passed
  previous_score: 21/21
  gaps_closed: []
  gaps_remaining: []
  regressions: []
---

# Phase 8: Real CMake Project Measurement Verification Report

**Phase Goal:** Numbers from a real CMake project show if C/C++ builds get the store-once gain and the peer gain that Rust builds get. Until this phase, chunk dedup for C/C++ entries is a hypothesis.
**Verified:** 2026-12-24T17:00:00Z
**Status:** passed
**Re-verification:** Yes. The two covered scripts `scripts/measure/cmake-front.sh` and `scripts/measure/cmake-peer.sh` changed after the last verifier run (since commit 3581c90). All other covered inputs did not change.

## Re-verification method

Rules of this pass: nothing was run (no measurement script, no build, no cargo). Evidence is the committed records and the script source.

1. `git diff --quiet 3581c90 HEAD` over `docs/measurements/cmake-front/`, `docs/measurements/cmake-front.md`, `crates/slicecache-measure/src` and `scripts/measure/cmake-report.py` shows no change. The committed numbers that prove the goal are the ones the first pass checked. They were read again: abseil macOS 9 rows, abseil Linux 9 rows, abseil peer 6 rows, all `valid: true`; warm and folder hits 439 of 439; series 438/377/439; peer B hits 439 of 439, `bytes_received` 169,958,869 / 170,594,567 / 170,557,647, `bad_chunks` 0, `toolchain_equal` true. clang2rust: 11 valid src rows, 3 tests-ON rows not valid (override 1).
2. The diff of the two scripts was read (cmake-front.sh +395 lines, cmake-peer.sh +55). `bash -n` passes for both.
3. The new code is a SQLite profile (`BUILD_SYS=make`), a stock-sccache arm, an out-of-the-box switch, new row fields, a stricter `server_start`, and a `rust-peer` command. The CMake path (`count`, `cold`, `warm`, `folder`, `series`, `nocache`, `serve`, `peer`, `local`) keeps its commands: `configure` and `build` take the old cmake branch, and `clean_build` and `ninja_compiles` keep the old cmake calls inside the new wrappers.
4. The safety guards that the plan truths rest on are still in the script: refusal of WORK in the owner's clang2rust, `~/Library/Caches` and `~/.local/share/slicecache` (line 89), `unset` of inherited cache variables (141-144), `RUSTC_WRAPPER=` (153), `git clone -q --no-hardlinks` of the owner repo (396), port 4226 only in a comment. `cmake-peer.sh` still allows only `slicecache-a` and `slicecache-b` (lines 33-37).
5. Regression gate by the orchestrator on this HEAD: `cargo test --workspace --locked --no-fail-fast` passed, 469 tests, 0 failed (includes `crates/slicecache-measure` tests).

The 08-REVIEW.md findings (2 warnings, 6 infos) are about the new SQLite and stock-sccache paths and about edge cases of the changed `server_start` and `not_cached` code. None of them touches a must-have of this phase (see "Code review findings").

## Goal Achievement

The goal is achieved and the result still stands. abseil-cpp gives C/C++ numbers on both compilers and on two machines. Store once: one build is kept in 0.225 (Apple clang) and 0.205 (GCC) of the plain entry bytes; Rust is 0.19. Peer: machine B gets 439 of 439 compiles for 0.161 of the entry bytes over the network, with 0 bad chunks; Rust is 0.17. The hypothesis has an answer: most of the store gain inside one abseil build is zstd, not chunk dedup (baseline/disk 0.84 and 0.76); chunk dedup pays across versions (0.97 and 0.89 after 4 commits) and within one clang2rust build (1.12). The report states this plainly and 09-CONTEXT.md has the note.

### Observable Truths

| # | Truth | Status | Evidence |
|---|---|---|---|
| 1 | SC1: one script measures abseil-cpp cold, warm, second folder and a series of 3 or more commits, and reports hit rate, non-cacheable reasons, disk use against plain entries, and time | VERIFIED | `cmake-front.sh` has the steps count/cold/warm/folder/series/nocache (kept in the new version). `abseil-macos.jsonl`: 9 rows, all valid; cold 1 hit, warm 439 x3, folder 439, series 438/377/439; `not_cached` `{}`; entry and disk bytes and `wall`/`cpu` in every row. Report tables match the rows. |
| 2 | SC2: the same measurement between two machines reports the bytes that the second machine received from its peer | VERIFIED | `abseil-peer.jsonl`: B peer x3, `bytes_received` 169,958,869 / 170,594,567 / 170,557,647 against about 1,056 MB of entry bytes (0.161), hits 439 of 439, `bad_chunks` 0, `toolchain_equal` true. Peer path in `cmake-peer.sh` (`peer`, `serve`, `unserve`) kept; the new `PEER_LOCAL` switch defaults to the old behaviour (`nocache local`). |
| 3 | SC3: the script runs on macOS with Apple clang and on Linux with GCC, and the report gives both | VERIFIED | macOS rows: Apple clang 21.0.0, Darwin. Linux rows: GCC 13.3.0 (Ubuntu), Linux; 9 valid rows on slicecache-a. Report table "macOS and Linux side by side". Records unchanged since the first pass. |
| 4 | 08-01: the tiny profile runs end to end, writes one row per build, warm and folder hits = N minus non-cacheable | VERIFIED | `tiny` generator and all steps in the script. The same run path produced the abseil rows. Not run again (no-builds rule). |
| 5 | 08-01: each row holds project, platform, compiler, step, label, N, hits/misses, not_cached, slicecache stats, wall/CPU, load, SHA | VERIFIED | Row keys read from the JSONL. The script change only adds fields (`cache_du_bytes`, `cache_tool`, `build_tool`, `folder_objects`, `own_path_objects`, `ident_nocache`, `arm`). |
| 6 | 08-01: the measurement never uses the owner's caches | VERIFIED | Every cache row has `location_ok: true`, cache location `$WORK/store`. Guards still in the script (line 89 refusal, 141-144 unsets, 153 `RUSTC_WRAPPER=`). The new sccache arm adds its own `location_ok` check on `$WORK/sccache-ref`. |
| 7 | 08-01: second-folder gate (no first-root path in objects; `ninja -n` has no compile) | VERIFIED | `folder` rows: `gate_path_objects` 0 and `gate_ninja_compiles` 0 (macOS, Linux, clang2rust). The new script only wraps `ninja_compiles` and adds a further object comparison. |
| 8 | 08-01: `slicecache-measure baseline` adds objects to a cumulative state, BLAKE3 whole-file dedup, zstd-1 sizes; each row carries it | VERIFIED | `baseline.rs` and `tests/baseline_cli.rs` (2 tests) unchanged; the 469-test workspace run passed. Every cache row has `baseline{...}`. |
| 9 | 08-01: report has the abseil macOS table (N, cold, warm, folder, series 4, no cache, reasons, disk ratios, baseline ratios, time, ctest) | VERIFIED | `docs/measurements/cmake-front.md` unchanged and complete; ctest 359/359 in the `smoke` field. |
| 10 | 08-02: nothing built, configured or written in the owner's clang2rust repo | VERIFIED | `git clone -q --no-hardlinks` into WORK (line 396), refusal of a WORK inside the owner tree, configure with `-S` on the clone. |
| 11 | 08-02: the clang2rust profile configures like the owner (LLVM 22.1.4, Ninja, Debug, tests on) with explicit launchers and empty RUSTC_WRAPPER | VERIFIED | Profile kept in the script; rows `compiler` "clang version 22.1.4"; tests-ON rows N = 1,141. |
| 12 | 08-02: rows for cold, 2 warm, worktree and series of 4, each valid | PASSED (override) | src part (N = 377): 11 valid rows. Tests-ON pass: cold and 2 warm only, not valid. Override 1 (owner decision). |
| 13 | 08-02: ccache reference arm (sandboxed CCACHE_DIR and CCACHE_CONFIGPATH) has cold, 2 warm, worktree rows | VERIFIED | 4 `arm: ccache` rows with `ccache_stats`, `ccache_size_bytes`, `ccache_conf`. The new `REF_DEFAULT` switch defaults to 0 and keeps the config of the plan; `CCACHE_ARM` stays `ccache`. |
| 14 | 08-02: second-folder result split into kept-per-folder and other misses | VERIFIED | clang2rust folder row `folder_split` {misses 2, kept_per_folder 2, other_misses 0, matches_row true}. |
| 15 | 08-02: committed clang2rust rows and report hold only aggregates | VERIFIED | Records unchanged: `commit` null; no `/Users/` path or source file name. |
| 16 | 08-03: cmake-peer.sh runs only on slicecache-a and slicecache-b | VERIFIED | Lines 33-37 of `cmake-peer.sh`: any other name dies with "is not allowed". The new `rust-peer` command goes through the same `A`/`B` check. |
| 17 | 08-03: `cargo test -p slicecache --test cpp` with ninja required passes with GCC before Linux numbers | VERIFIED | The 19-of-19 run on slicecache-a is in the report; independent: CI Ubuntu job with `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`. The orchestrator's 469-test workspace run on this HEAD passed. |
| 18 | 08-03: abseil matrix with GCC 13.3 on slicecache-a has valid rows with the same fields | VERIFIED | `abseil-linux.jsonl`: 9 valid rows, cold 1, warm 439 x3, folder 439, series 438/377/439, nocache. |
| 19 | 08-03: peer run: B empty store, other folder length, 3 runs with bytes_received vs bytes_served_peers, hits vs N, bad_chunks 0, time; B no cache and B local; equal toolchains | VERIFIED | `abseil-peer.jsonl`: A cold, B peer x3, B nocache, B local; `toolchain_equal` true on all 6 rows; `bad_chunks` 0. |
| 20 | 08-03: clang2rust on Linux follows D-28 | PASSED (override) | Probe not started; `clang2rust-linux.txt` and the report give the reason. Override 2 (owner time rule). |
| 21 | 08-03: report gives macOS and Linux side by side, two-machine bytes, Phase 9 verdict; 09-CONTEXT.md has a note | VERIFIED | Report sections present and unchanged; `09-CONTEXT.md` "## Phase 8 result". |

**Score:** 21/21 truths verified (19 VERIFIED, 2 PASSED by override; 0 present, behavior-unverified)

Both overrides still hold: they rest on owner decisions about the extra project clang2rust, the script change does not touch them, and the roadmap criteria rest on abseil-cpp.

### Required Artifacts

| Artifact | Expected | Status | Details |
|---|---|---|---|
| `scripts/measure/cmake-front.sh` | single-machine runner, profiles tiny/abseil/clang2rust | VERIFIED | `bash -n` passes; the three profiles and the steps are still present; also contains the later SQLite profile and sccache arm |
| `scripts/measure/cmake-report.py` | JSONL to Markdown | VERIFIED | unchanged |
| `scripts/measure/cmake-peer.sh` | two-machine driver | VERIFIED | `bash -n` passes; machine check, `orb -m`, peer steps kept |
| `crates/slicecache-measure/src/baseline.rs` | per-file zstd baseline | VERIFIED | unchanged; tests green |
| `docs/measurements/cmake-front.md` | report | VERIFIED | unchanged |
| `docs/measurements/cmake-front/abseil-macos.jsonl` | raw rows | VERIFIED | 9 rows, all valid |
| `docs/measurements/cmake-front/abseil-linux.jsonl` | raw rows | VERIFIED | 9 rows, all valid |
| `docs/measurements/cmake-front/abseil-peer.jsonl` | peer rows | VERIFIED | 6 rows, all valid |
| `docs/measurements/cmake-front/clang2rust-macos.jsonl` | aggregate rows | VERIFIED | 14 rows (11 src valid, 3 tests-ON not valid, override 1) |
| `docs/measurements/cmake-front/clang2rust-peer.jsonl` | only if the D-28 probe passed | N/A | not made (override 2) |

### Key Link Verification

| From | To | Via | Status | Details |
|---|---|---|---|---|
| cmake-front.sh | lib.sh | `. "$here/lib.sh"` | WIRED | unchanged |
| cmake-front.sh | linked sccache | explicit `-DCMAKE_*_COMPILER_LAUNCHER` | WIRED | `configure` cmake branch unchanged |
| cmake-report.py | cmake-front.md | rendered tables | WIRED | unchanged |
| cmake-front.sh | owner's clang2rust | read-only clone | WIRED | `git clone -q --no-hardlinks` at line 396 |
| cmake-front.sh | ccache | `CCACHE_DIR`, `CCACHE_CONFIGPATH` in WORK | WIRED | kept; `REF_DEFAULT=1` only empties the config file and adds a stricter check that `cache_dir` is the WORK folder |
| cmake-peer.sh | cmake-front.sh | `orb -m <machine> bash` | WIRED | the script name is now `${FRONT:-cmake-front.sh}`, same default |
| cmake-front.md | 09-CONTEXT.md | Phase 9 verdict note | WIRED | unchanged |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|---|---|---|---|---|
| cmake-front.md tables | hits, bytes, ratios, times | committed JSONL rows (unchanged since the first pass) | yes: the rows were re-read and agree with the report | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|---|---|---|---|
| Scripts parse | `bash -n cmake-front.sh && bash -n cmake-peer.sh` | ok | PASS |
| Committed records unchanged | `git diff --quiet 3581c90 HEAD -- docs/measurements/cmake-front docs/measurements/cmake-front.md crates/slicecache-measure/src scripts/measure/cmake-report.py` | exit 0 | PASS |
| Row counts and validity | python3 read of the 6 JSONL files | 9/9, 9/9, 6/6, 5/5 ccache, 4/4 ccache peer, 11 of 14 clang2rust | PASS |
| Measurement scripts, builds, cargo | not run | hard rules of this pass; orchestrator's 469-test run passed | SKIP |

### Probe Execution

No probe is declared by the plans and no `scripts/*/tests/probe-*.sh` exists. Not applicable.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|---|---|---|---|---|
| CMEAS-01 | 08-01, 08-02 | A script measures a real CMake project (abseil-cpp first): cold, warm, second folder, series of 3+; hit rate, non-cacheable reasons, disk against plain entries, time | SATISFIED | Truths 1, 4-9. REQUIREMENTS.md: checked, "Complete" |
| CMEAS-02 | 08-03 | The same measurement between two machines reports bytes received from the peer | SATISFIED | Truths 2, 19. REQUIREMENTS.md: checked, "Complete" |
| CMEAS-03 | 08-01, 08-03 | Runs on macOS (Apple clang) and Linux (GCC) | SATISFIED | Truths 3, 17, 18. REQUIREMENTS.md: checked, "Complete" |

No orphaned requirements: REQUIREMENTS.md maps only CMEAS-01 to CMEAS-03 to Phase 8 (line 84-86), and all three IDs appear in the plan frontmatter.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|---|---|---|---|---|
| (phase files) | - | TBD/FIXME/XXX | none found | - |
| `clang2rust-macos.jsonl` | rows 12-14 | 1 of 1,141 compiles neither hit nor miss (tests-ON pass) | Warning | rows marked not valid, not used for any criterion; the cause recorded in `deferred-items.md` was fixed (PR #97) |

### Code review findings (08-REVIEW.md, advisory)

Judged only as they bear on the must-haves. The review disposition file lists all 7 findings as `open` (not triaged). The review says the CMake path verified in this phase is functionally unchanged, and the diff read here agrees.

| Finding | Bears on a must-have? | Note |
|---|---|---|
| WR-01: `count` step crashes for PROJECT=sqlite | No | SQLite profile only (added after Phase 8). The `count` step for tiny, abseil and clang2rust still reads `compile_commands.json`. |
| WR-02: a make build that never reaches the launcher gives a valid row with N = 0 | No | `BUILD_SYS=make` only. For CMake, N comes from `compile_commands.json` and the committed rows have N = 439 and 377, so this hole does not exist in the records of this phase. |
| IN-01: `requests_not_compile` folded into `not_cached` for every project | No | Stricter check only. Every committed CMake row is valid with `not_cached` `{}`, so no committed row is affected. A later CMake re-run with a nonzero value would show as invalid, not as a false pass. |
| IN-02: `cmake-peer.sh` does not forward the new arm variables to the machines | No | Concerns the SQLite and stock-sccache arms in the VMs, not the abseil peer run. |
| IN-03: shellcheck directive on the wrong line | No | Lint only. |
| IN-04: `ident.json` attached to later rows of the same WORK | No | New determinism field; no phase-8 row carries it. |
| IN-05: group key left on the machines when a peer run fails | No | Cleanup on failure. The success path removes the key and checks that it is not in the rows. The failed-run path is outside the committed measurement. |
| IN-06: `until ... | grep -q` under pipefail | No | At most a delay in `server_start`. |

These are worth a follow-up ticket for the later arms. They are WARNING-level quality items on code outside the phase goal, not gaps.

### Human Verification Required

None. This is a measurement phase; its results are committed rows and a report, and they were checked against each other and against the script source.

### Gaps Summary

No gaps. The roadmap criteria rest on abseil-cpp and the committed abseil rows support all three on both platforms and between two machines. The script changes after the first verification add new profiles and arms and keep the CMake path, the owner-cache guards and the two-machine restriction. Two plan truths about clang2rust stay carried by the owner overrides above.

Things to know:

- The tiny self-test time ("under 5 minutes") and the GCC test run on slicecache-a were not run again; they rest on the 08-01 and 08-03 records and on CI.
- The macOS abseil rows of 08-01 were taken before the 4-job rule (load 41 to 168). The report says to compare their hits and CPU time only.
- The two scripts now cover more than phase 8 needs. If the scripts change again, this report must be run again; the covered digest above is bound to the present script text.

---

_Verified: 2026-12-24T17:00:00Z_
_Verifier: Claude (gsd-verifier)_
