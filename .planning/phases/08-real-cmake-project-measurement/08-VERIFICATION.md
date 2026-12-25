---
phase: 08-real-cmake-project-measurement
verified: 2026-12-25T05:30:00Z
verified_head: 90a535b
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
covered_digest: "v4:sha256:5a23efaee06510d6f352ee96bf0628e2c9234c23e9fed6f37122ee5f960892ff"
behavior_unverified: 0
overrides_applied: 2
overrides:
  - must_have: "clang2rust rows exist for cold, 2 warm, a worktree and a series of 4 first-parent develop commits that change cpp/src; each row is valid (08-02)"
    reason: "The full matrix (cold, 2 warm, worktree, series c2-c4, ccache reference) exists and is valid for the clang2rust src part (N = 377, tests OFF). Tests-ON matrix measured on 2026-12-25 (8 jobs at nice 15, slicecache 2671d71): slicecache cold 0/1,141, warm 1,141/1,141, folder 462/1,141 (679 misses kept per folder by path -D values that the code uses), series c2 1,139, c3 1,136, c4 0/1,177 (605 commits; one new compile option for all targets); stock ccache cold 14, warm 1,141, folder 462. Store 3,257 MiB against ccache 3,745 MiB after the cold build. Rows: the 9 night-mac rows of docs/measurements/cmake-front/clang2rust-macos.jsonl; text: cmake-front.md 'With the tests'. The rows are marked valid: false only because the server got 1,141 compile requests for the 1,142 entries of compile_commands.json (hits + misses = 1,141; 0 cache errors). clang2rust is not a roadmap success criterion; the roadmap criteria rest on abseil-cpp."
    accepted_by: "owner (decision of 2026-12-23 as recorded in 08-02-SUMMARY.md and docs/measurements/cmake-front.md 'With the tests'; entered by gsd-verifier)"
    accepted_at: "2026-12-23T00:00:00Z"
  - must_have: "clang2rust on Linux follows D-28: a probe of at most 90 minutes; if configure and the cpp2rust target build pass, a src-only peer run; else the report names the reason and Linux stays abseil only (08-03)"
    reason: "The probe ran 2026-12-25; blocked by clang2rust source (macOS-only headers); see cmake-front.md (PR #129). The fallback branch holds: docs/measurements/cmake-front/clang2rust-linux.txt and the report name the reason, and Linux stays abseil only. D-28 was 'accepted by default, owner may override'; CONTEXT says clang2rust is never the GCC data point, so SC3 does not depend on it."
    accepted_by: "owner (time rule of the 08-03 run as recorded in 08-03-SUMMARY.md Deviation 1 and clang2rust-linux.txt; entered by gsd-verifier)"
    accepted_at: "2026-12-24T00:00:00Z"
human_verification: []
re_verification:
  previous_status: passed
  previous_score: 21/21
  gaps_closed: []
  gaps_remaining: []
  regressions: []
advisory: []
---

# Phase 8: Real CMake Project Measurement Verification Report

**Phase Goal:** Numbers from a real CMake project show if C/C++ builds get the store-once gain and the peer gain that Rust builds get. Until this phase, chunk dedup for C/C++ entries is a hypothesis.
**Verified:** 2026-12-25T05:30:00Z (code HEAD 90a535b)
**Status:** passed
**Re-verification:** Yes. The last report was stale: since its commit (b5c5106) three covered files changed: `scripts/measure/cmake-front.sh` (+40/-18), `scripts/measure/cmake-peer.sh` (+40/-18) and `crates/slicecache-measure/tests/baseline_cli.rs` (+100, three guard tests). All other covered inputs did not change.

## Re-verification method

Rules of this pass: nothing was run that builds or measures (no measurement script, no build, no cargo by the verifier). Evidence is the committed records, the script source and the orchestrator's test log.

1. `git diff --quiet b5c5106 HEAD -- docs/measurements/cmake-front docs/measurements/cmake-front.md crates/slicecache-measure/src scripts/measure/cmake-report.py` exits 0. The numbers that prove the goal did not change. They were read again with python3 (counts below).
2. `git diff --stat 90a535b HEAD -- . ':!.planning'` is empty: the worktree HEAD (018265f) differs from 90a535b only in planning files, so the test log applies to the code at 90a535b.
3. The script diff since b5c5106 was read in full. It comes from PR #105 (`9aba078`, review findings of phases 8 and 9) and `948caa6` (read the output first, then grep). It changes: `server_start`, `compiler_id`, `ccache` config check and `helper_setup` read the output into a variable before `grep` (pipefail safety); `head -1` becomes `sed -n 1p`; `count` stops for `PROJECT=sqlite`; a make build with no launcher call stops; `requests_not_compile` goes to `not_cached` only for make builds; `ident.json` goes to a row only when `ident.key` matches; the `du` folder is quoted (`du_dirs` always holds one folder, lines 563-567); `cmake-peer.sh` sends more variables into the machines, and `key_put`/`key_drop` remove the group key with an EXIT trap also when a run fails (the only `trap` in the script, lines 91 and 101). None of these changes the CMake path of the committed rows: `configure`, the `build` cmake branch, `count` for tiny/abseil/clang2rust, and the row fields of the committed rows are the same.
4. `bash -n` passes for both scripts (also checked by the test `the_measure_scripts_parse`).
5. The guards of the plan truths are in the script at new line numbers: refusal of WORK in the owner's clang2rust, `~/Library/Caches` and `~/.local/share/slicecache` (`cmake-front.sh` line 90), `unset` of inherited cache variables (142-145), `RUSTC_WRAPPER=` (154), `git clone -q --no-hardlinks` of the owner repo (401), port 4226 only in a comment (46). `cmake-peer.sh` allows only `slicecache-a` and `slicecache-b` (lines 36-45).
6. Test gate by the orchestrator on this code: `cargo test --workspace --locked --no-fail-fast`, with `a_compile_never_reaches_another_sccache` skipped locally (it uses port 4226; CI runs it). Log ends with `EXIT 0`; 48 `test result` lines; 505 passed, 0 failed, 1 ignored; no `FAILED` or `panicked` line. By name, these are `ok`: the five `baseline_cli` tests (`whole_file_duplicates_count_once_over_runs`, `a_state_file_in_the_build_folder_is_refused`, `the_measure_scripts_parse`, `cmake_front_refuses_a_work_folder_of_the_owner`, `cmake_peer_refuses_a_machine_that_is_not_allowed`), `late_cache::tests::a_get_before_a_slow_open_ends_is_counted_as_a_miss` (PR #97) and `cmake_uses_the_launcher_and_a_rebuild_gets_hits` (the test of deferred item 1).
7. Must-have count: 3 roadmap success criteria + 6 `must_haves.truths` in each of 08-01, 08-02 and 08-03 = 21. The PLANs have no `<human-check>` block and no `prohibitions:` block.

## Goal Achievement

The goal is achieved and the result still stands. abseil-cpp gives C/C++ numbers on both compilers and on two machines. Store once: one build is kept in 0.225 (Apple clang) and 0.205 (GCC) of the plain entry bytes; Rust is 0.19. Peer: machine B gets 439 of 439 compiles for 0.161 of the entry bytes over the network, with 0 bad chunks; Rust is 0.17. The hypothesis has an answer: most of the store gain inside one abseil build is zstd, not chunk dedup (baseline/disk 0.84 and 0.76); chunk dedup pays across versions (0.97 and 0.89 after 4 commits) and within one clang2rust build (1.12). The report states this plainly and 09-CONTEXT.md has the note.

### Observable Truths

| # | Truth | Status | Evidence |
|---|---|---|---|
| 1 | SC1: one script measures abseil-cpp cold, warm, second folder and a series of 3 or more commits, and reports hit rate, non-cacheable reasons, disk use against plain entries, and time | VERIFIED | `cmake-front.sh` has the steps count/cold/warm/folder/series/nocache. `abseil-macos.jsonl`: 9 rows, all valid; cold 1 hit, warm 439 x3, folder 439, series 438/377/439; `not_cached` `{}`; entry and disk bytes and `wall`/`cpu` in every row. Report tables match the rows (report and rows unchanged). |
| 2 | SC2: the same measurement between two machines reports the bytes that the second machine received from its peer | VERIFIED | `abseil-peer.jsonl`: 6 valid rows; B peer x3, `bytes_received` 169,958,869 / 170,594,567 / 170,557,647 against about 1,056 MB of entry bytes (0.161), hits 439 of 439, `bad_chunks` 0, `toolchain_equal` true. The `peer` path of `cmake-peer.sh` keeps its steps; only the key handling moved into `key_put`/`key_drop`. |
| 3 | SC3: the script runs on macOS with Apple clang and on Linux with GCC, and the report gives both | VERIFIED | macOS rows: Apple clang, Darwin. Linux rows: GCC 13.3.0 (Ubuntu), Linux; 9 valid rows on slicecache-a. Report table "macOS and Linux side by side". Records unchanged. |
| 4 | 08-01: the tiny profile runs end to end, writes one row per build, warm and folder hits = N minus non-cacheable | VERIFIED | `tiny` generator and all steps in the script. The same run path produced the abseil rows. Not run again (no-builds rule). |
| 5 | 08-01: each row holds project, platform, compiler, step, label, N, hits/misses, not_cached, slicecache stats, wall/CPU, load, SHA | VERIFIED | Row keys read from the JSONL. The script change only adds `build_sys` to the row inputs and narrows when `not a compile` is added. |
| 6 | 08-01: the measurement never uses the owner's caches | VERIFIED | Every cache row has `location_ok: true`. Guards in the script (line 90 refusal, 142-145 unsets, 154 `RUSTC_WRAPPER=`). New test evidence: `cmake_front_refuses_a_work_folder_of_the_owner` passes (WORK in HOME, `.cache`, `Library/Caches`, `.local/share/slicecache`, `projects/clang2rust`, `.cargo` and the repo are refused, and the folder is not made). |
| 7 | 08-01: second-folder gate (no first-root path in objects; `ninja -n` has no compile) | VERIFIED | `folder` rows: `gate_path_objects` 0 and `gate_ninja_compiles` 0 (macOS, Linux, clang2rust). Gate code not changed by the new diff. |
| 8 | 08-01: `slicecache-measure baseline` adds objects to a cumulative state, BLAKE3 whole-file dedup, zstd-1 sizes; each row carries it | VERIFIED | `baseline.rs` unchanged; `whole_file_duplicates_count_once_over_runs` and `a_state_file_in_the_build_folder_is_refused` pass. Every cache row has `baseline{...}`. |
| 9 | 08-01: report has the abseil macOS table (N, cold, warm, folder, series 4, no cache, reasons, disk ratios, baseline ratios, time, ctest) | VERIFIED | `docs/measurements/cmake-front.md` unchanged and complete; ctest 359/359 in the `smoke` field. |
| 10 | 08-02: nothing built, configured or written in the owner's clang2rust repo | VERIFIED | `git clone -q --no-hardlinks` into WORK (line 401), configure with `-S` on the clone. New test evidence: a WORK in `~/projects/clang2rust` is refused by `cmake_front_refuses_a_work_folder_of_the_owner`. |
| 11 | 08-02: the clang2rust profile configures like the owner (LLVM 22.1.4, Ninja, Debug, tests on) with explicit launchers and empty RUSTC_WRAPPER | VERIFIED | Profile kept in the script; rows `compiler` "clang version 22.1.4"; tests-ON rows N = 1,141. |
| 12 | 08-02: rows for cold, 2 warm, worktree and series of 4, each valid | PASSED (override) | src part (N = 377): 11 valid rows (cold, 2 warm, folder, c2-c4, and 4 ccache rows). Tests-ON matrix measured 2026-12-25: 9 rows (slicecache cold, warm, folder, c2-c4; ccache cold, warm, folder), valid: false only because the server got 1,141 compile requests for 1,142 entries. Override 1. |
| 13 | 08-02: ccache reference arm (sandboxed CCACHE_DIR and CCACHE_CONFIGPATH) has cold, 2 warm, worktree rows | VERIFIED | 4 `arm: ccache` rows, all valid. The config check now reads `ccache -p` once and greps the text; the checks are the same (`base_dir` from the WORK config file, or with `REF_DEFAULT=1` only `cache_dir` in WORK). |
| 14 | 08-02: second-folder result split into kept-per-folder and other misses | VERIFIED | clang2rust folder row `folder_split` {misses 2, kept_per_folder 2, other_misses 0, matches_row true}. |
| 15 | 08-02: committed clang2rust rows and report hold only aggregates | VERIFIED | `! grep -Eq '/Users/\|clang2rust/\|\.cpp' clang2rust-macos.jsonl` succeeds; `commit` null. |
| 16 | 08-03: cmake-peer.sh runs only on slicecache-a and slicecache-b | VERIFIED | Lines 36-45 of `cmake-peer.sh`. New test evidence: `cmake_peer_refuses_a_machine_that_is_not_allowed` passes (other names, the same name twice, and three names are refused). |
| 17 | 08-03: `cargo test -p slicecache --test cpp` with ninja required passes with GCC before Linux numbers | VERIFIED | The 19-of-19 run on slicecache-a is in the report; independent: CI Ubuntu job with `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`. The workspace run on this code passed (505 passed, 0 failed). |
| 18 | 08-03: abseil matrix with GCC 13.3 on slicecache-a has valid rows with the same fields | VERIFIED | `abseil-linux.jsonl`: 9 valid rows, cold 1, warm 439 x3, folder 439, series 438/377/439, nocache. |
| 19 | 08-03: peer run: B empty store, other folder length, 3 runs with bytes_received vs bytes_served_peers, hits vs N, bad_chunks 0, time; B no cache and B local; equal toolchains | VERIFIED | `abseil-peer.jsonl`: A cold, B peer x3, B nocache, B local; `toolchain_equal` true on all 6 rows; `bad_chunks` 0. |
| 20 | 08-03: clang2rust on Linux follows D-28 | PASSED (override) | Probe ran 2026-12-25; blocked by clang2rust source (macOS-only headers); `clang2rust-linux.txt` and cmake-front.md give the reason (PR #129). Override 2. |
| 21 | 08-03: report gives macOS and Linux side by side, two-machine bytes, Phase 9 verdict; 09-CONTEXT.md has a note | VERIFIED | Report sections present and unchanged; `09-CONTEXT.md` "## Phase 8 result". |

**Score:** 21/21 truths verified (19 VERIFIED, 2 PASSED by override; 0 present, behavior-unverified)

Both overrides still hold: they rest on owner decisions about the extra project clang2rust, the script change does not touch them, and the roadmap criteria rest on abseil-cpp.

### Advisory (New Scope, Unevidenced)

None.

### Required Artifacts

| Artifact | Expected | Status | Details |
|---|---|---|---|
| `scripts/measure/cmake-front.sh` | single-machine runner, profiles tiny/abseil/clang2rust | VERIFIED | `bash -n` passes; the three profiles and the steps are present; also holds the later SQLite profile and sccache arm |
| `scripts/measure/cmake-report.py` | JSONL to Markdown | VERIFIED | unchanged |
| `scripts/measure/cmake-peer.sh` | two-machine driver | VERIFIED | `bash -n` passes; machine check, `orb -m`, peer steps kept; key cleanup now also on failure |
| `crates/slicecache-measure/src/baseline.rs` | per-file zstd baseline | VERIFIED | unchanged; its tests pass |
| `crates/slicecache-measure/tests/baseline_cli.rs` | baseline tests (+ guard tests added by 08-VALIDATION) | VERIFIED | 5 tests, all `ok` in the log |
| `docs/measurements/cmake-front.md` | report | VERIFIED | unchanged |
| `docs/measurements/cmake-front/abseil-macos.jsonl` | raw rows | VERIFIED | 9 rows, all valid |
| `docs/measurements/cmake-front/abseil-linux.jsonl` | raw rows | VERIFIED | 9 rows, all valid |
| `docs/measurements/cmake-front/abseil-peer.jsonl` | peer rows | VERIFIED | 6 rows, all valid |
| `docs/measurements/cmake-front/clang2rust-macos.jsonl` | aggregate rows | VERIFIED | 20 rows (11 src valid, 9 tests-ON of 2026-12-25 marked not valid (1,141 requests for 1,142 entries); override 1) |
| `docs/measurements/cmake-front/clang2rust-peer.jsonl` | only if the D-28 probe passed | N/A | not made (override 2) |

### Key Link Verification

| From | To | Via | Status | Details |
|---|---|---|---|---|
| cmake-front.sh | lib.sh | `. "$here/lib.sh"` | WIRED | unchanged |
| cmake-front.sh | linked sccache | explicit `-DCMAKE_*_COMPILER_LAUNCHER` | WIRED | `configure` cmake branch unchanged |
| cmake-report.py | cmake-front.md | rendered tables | WIRED | unchanged |
| cmake-front.sh | owner's clang2rust | read-only clone | WIRED | `git clone -q --no-hardlinks` at line 401 |
| cmake-front.sh | ccache | `CCACHE_DIR`, `CCACHE_CONFIGPATH` in WORK | WIRED | same checks, now on the text of one `ccache -p` call |
| cmake-peer.sh | cmake-front.sh | `orb -m <machine> bash` | WIRED | `${FRONT:-cmake-front.sh}` at line 82 |
| cmake-front.md | 09-CONTEXT.md | Phase 9 verdict note | WIRED | unchanged |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|---|---|---|---|---|
| cmake-front.md tables | hits, bytes, ratios, times | committed JSONL rows (unchanged since b5c5106) | yes: the rows were read again and agree with the report | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|---|---|---|---|
| Scripts parse | `bash -n cmake-front.sh && bash -n cmake-peer.sh` | ok | PASS |
| Committed records unchanged | `git diff --quiet b5c5106 HEAD -- docs/measurements/cmake-front docs/measurements/cmake-front.md crates/slicecache-measure/src scripts/measure/cmake-report.py` | exit 0 | PASS |
| No code change after 90a535b | `git diff --stat 90a535b HEAD -- . ':!.planning'` | empty | PASS |
| Row counts and validity | python3 read of the JSONL files | abseil macOS 9/9, Linux 9/9, peer 6/6; clang2rust 11 of 14 | PASS |
| No private data in clang2rust rows | `! grep -Eq '/Users/\|clang2rust/\|\.cpp' clang2rust-macos.jsonl` | ok | PASS |
| Guard tests and baseline tests | the five `baseline_cli` tests in the orchestrator's log | all `ok` | PASS |
| Measurement scripts, builds, cargo | not run by the verifier | hard rules of this pass | SKIP |

### Probe Execution

No probe is declared by the plans and no `scripts/*/tests/probe-*.sh` exists. Not applicable.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|---|---|---|---|---|
| CMEAS-01 | 08-01, 08-02 | A script measures a real CMake project (abseil-cpp first): cold, warm, second folder, series of 3+; hit rate, non-cacheable reasons, disk against plain entries, time | SATISFIED | Truths 1, 4-9. REQUIREMENTS.md: checked, "Complete" |
| CMEAS-02 | 08-03 | The same measurement between two machines reports bytes received from the peer | SATISFIED | Truths 2, 19. REQUIREMENTS.md: checked, "Complete" |
| CMEAS-03 | 08-01, 08-03 | Runs on macOS (Apple clang) and Linux (GCC) | SATISFIED | Truths 3, 17, 18. REQUIREMENTS.md: checked, "Complete" |

No orphaned requirements: REQUIREMENTS.md maps only CMEAS-01 to CMEAS-03 to Phase 8 (lines 84-86), and all three IDs appear in the plan frontmatter.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|---|---|---|---|---|
| (phase files) | - | TBD/FIXME/XXX | none found | - |
| `clang2rust-macos.jsonl` | rows 12-20 | the server got 1,141 compile requests for the 1,142 entries of compile_commands.json (tests-ON matrix of 2026-12-25) | Info | rows marked not valid, not used for any criterion; 0 cache errors. Not the PR #97 cause (these builds include PR #97); which entry does not reach the server is not known |

### Deferred items (deferred-items.md)

Both items are marked resolved, and the code agrees:

- Get before the store opens: PR #97. `crates/slicecache/src/late_cache.rs` has `a_get_before_a_slow_open_ends_is_counted_as_a_miss` (ok in the log); `cmake_uses_the_launcher_and_a_rebuild_gets_hits` is also ok.
- Socket folder must be private: PR #98. `crates/slicecache-store-slicefs/src/folder.rs:209` gives the "chmod 700" message; tests in `crates/slicecache/tests/daemon.rs` and `sccache.rs` check it.

### Code review findings (08-REVIEW.md and 08-REVIEW-DISPOSITION.md)

The disposition file now records all 8 findings as `fixed` (PR #105, open 0). The fix of each is present in the source read for this pass:

| Finding | Fix present in source | Test |
|---|---|---|
| WR-01: `count` crashes for PROJECT=sqlite | yes: `step_count` stops with a message for make builds | none |
| WR-02: make build with no launcher call gives a valid N = 0 row | yes: `build` stops when `.compiles` is 0 | none |
| IN-01: `requests_not_compile` folded into `not_cached` for every project | yes: only when `build_sys` is make | none |
| IN-02: `cmake-peer.sh` does not send the new arm variables | yes: `front_env` sends them | none |
| IN-03: shellcheck directive on the wrong line | yes: removed; `du` folder quoted (always one folder) | none |
| IN-04: `ident.json` on later rows of the same WORK | yes: only when `ident.key` matches | none |
| IN-05: group key left on the machines when a run fails | yes: `key_put`/`key_drop` with an EXIT trap | none |
| IN-06: `until ... \| grep -q` under pipefail | yes: answer read into a variable, then searched | none |

None of these touches a must-have of this phase: they are about the later SQLite, stock-sccache and Rust-peer arms, or about failure paths outside the committed measurement. The CMake path of the committed rows is functionally the same.

### Human Verification Required

None. This is a measurement phase; its results are committed rows and a report, and they were checked against each other, against the script source and against the test log.

### Gaps Summary

No gaps and no new warnings. The roadmap criteria rest on abseil-cpp, and the committed abseil rows support all three on both platforms and between two machines. The script changes since the last verification close the review findings and make pipes safe under pipefail; they keep the CMake path, the owner-cache guards and the two-machine restriction, and three of those guards now have passing tests. Two plan truths about clang2rust stay carried by the owner overrides above.

Things to know:

- The tiny self-test time ("under 5 minutes") and the GCC test run on slicecache-a were not run again; they rest on the 08-01 and 08-03 records and on CI.
- The macOS abseil rows of 08-01 were taken before the 4-job rule (load 41 to 168). The report says to compare their hits and CPU time only.
- The WR-01 to IN-06 fixes have no tests of their own (they need real builds or machines). A later re-run of the SQLite or peer arms is their first real check.
- `a_compile_never_reaches_another_sccache` was not in the local run (port 4226); CI runs it. It is not a test of this phase.
- If the covered files change again, this report must be run again; the covered digest above is bound to the present text.

---

_Verified: 2026-12-25T05:30:00Z (code HEAD 90a535b)_
_Verifier: Claude (gsd-verifier)_
