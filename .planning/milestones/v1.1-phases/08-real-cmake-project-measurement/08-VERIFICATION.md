---
phase: 08-real-cmake-project-measurement
verified: 2026-12-25T15:46:18Z
verified_head: e307d6a
status: passed
score: 21/21 must-haves verified
covered_files:
  - ".planning/phases/08-real-cmake-project-measurement/08-01-PLAN.md"
  - ".planning/phases/08-real-cmake-project-measurement/08-01-SUMMARY.md"
  - ".planning/phases/08-real-cmake-project-measurement/08-02-PLAN.md"
  - ".planning/phases/08-real-cmake-project-measurement/08-02-SUMMARY.md"
  - ".planning/phases/08-real-cmake-project-measurement/08-03-PLAN.md"
  - ".planning/phases/08-real-cmake-project-measurement/08-03-SUMMARY.md"
  - "crates/slicecache-measure/src/baseline.rs"
  - "crates/slicecache-measure/src/lib.rs"
  - "crates/slicecache-measure/src/main.rs"
  - "crates/slicecache-measure/tests/baseline_cli.rs"
  - "docs/measurements/cmake-front.md"
  - "docs/measurements/cmake-front/abseil-linux.jsonl"
  - "docs/measurements/cmake-front/abseil-macos.jsonl"
  - "docs/measurements/cmake-front/abseil-peer.jsonl"
  - "docs/measurements/cmake-front/clang2rust-linux.txt"
  - "docs/measurements/cmake-front/clang2rust-macos.jsonl"
  - "docs/measurements/matrix/cpp-abseil.jsonl"
  - "scripts/measure/cmake-front.sh"
  - "scripts/measure/cmake-peer.sh"
  - "scripts/measure/cmake-report.py"
covered_digest: "v4:sha256:f3c9fd42b6854c6c5c66f407c94a8eef49f063a459c8be0a09b7ae0b9fe7a6d9"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: passed
  previous_score: "21/21 (2 by override)"
  gaps_closed: []
  gaps_remaining: []
  regressions: []
  overrides_removed:
    - "08-02 clang2rust rows (truth 12): the override named an owner decision of 2026-12-23 that only stopped the tests-ON matrix. That matrix was measured later, and the owner did not rule on the new rows. The truth holds on its own words without an override (see truth 12)."
    - "08-03 D-28 (truth 20): the probe ran on 2026-12-25 and took the fallback branch that the truth names. The truth holds without an override (see truth 20)."
advisory: []
---

# Phase 8: Real CMake Project Measurement Verification Report

**Phase Goal:** Numbers from a real CMake project show if C/C++ builds get the store-once gain and the peer gain that Rust builds get. Until this phase, chunk dedup for C/C++ entries is a hypothesis.
**Verified:** 2026-12-25T15:46:18Z (deltas at 97a8722, 23844ea and e307d6a; full check 2026-12-25T15:27:19Z at df2aebd)
**Code HEAD:** e307d6a for the deltas below; df2aebd for the full check (worktree `final-reverify`)
**Status:** passed
**Re-verification:** Yes. The last report (passed, 21/21 with 2 overrides) went stale because covered files changed. It had no `gaps:`, so all 21 truths were checked again. In PR #133 a measurement agent, not a verifier, edited the two overrides by hand and kept `accepted_by: owner` lines from earlier decisions. I derived both again from the evidence and removed both overrides (see truths 12 and 20).

## Delta re-verification at e307d6a (2026-12-25)

**Changes.** `git diff --stat ae69ba6 e307d6a` (ae69ba6 holds the report at 23844ea): `scripts/measure/cmake-front.sh` (+25/-3, `count_n`) and one bullet of `docs/measurements/cmake-front.md`. No row file and no measure code changed; the raw rows keep `n` 1,142 and `valid: false`.

- **The cause of the 1,141-of-1,142 gap.** The report bullet "Valid: no" now says: the missing entry is a test helper program whose target has `EXCLUDE_FROM_ALL`; CMake writes it to `compile_commands.json`, but the default `ninja` build does not compile it. The source of this is a configure-only check at c1 with the tests on, in a temporary clone that is now deleted: 1,142 entries against 1,141 compile commands in `ninja -t commands`. I could not run that check again (the clone is gone and the project is private), so this part rests on the record. It agrees with the rows: the gap is exactly 1 in every step and in both arms (c3: N 1,141, 1,140 requests; c4: N 1,178, 1,177 requests), with 0 cache errors and 0 compile failures.
- **The fix in `count_n`** (lines 463-497). For Ninja builds, N now counts a C/C++ entry only when its output is in `ninja -t commands`. With no command list, or no output name, it counts the entry as before. Make builds still use `.compiles`. `bash -n` passes. **Run here:** I loaded `count_n` from the script into a shell and ran it on a CMake project made for this test (Ninja, `a.cpp`, `l.c`, and a target `h` with `EXCLUDE_FROM_ALL`): 3 entries in `compile_commands.json`, N = 2. With `build.ninja` moved away (no command list): N = 3, the old count. The temporary folder is deleted.
- **Not yet used in a measurement.** No row was taken with the new count. A row with an `EXCLUDE_FROM_ALL` target from before this fix keeps the old N.

**Re-judgment.**

- **Truth 12:** still VERIFIED, for the reason in "Note on truth 12": the src-part rows meet every element. Now that the cause is known, the tests-ON rows are also complete as a measurement: every compile of the default build is a hit or a miss (1,141 of 1,141). Their `valid: false` comes from an N that counted one entry that the build does not compile, not from the cache. They still have one warm build per arm, not two.
- **The row about the 9 tests-ON rows** goes from ⚠️ Warning to ℹ️ Info. The open question (an unknown cause) is closed by the record above and agrees with the rows. Two facts stay: the raw rows keep `valid: false` (so the 08-02 automated check `all(x['valid'] for x in r)` still fails on the committed file), and there is one warm build per arm.
- Truths 1 and 5 (the script and its row fields): VERIFIED. The change narrows N to the compiles of the default build; the abseil rows had hits + misses = N already, so their N does not change.

## Delta re-verification at 23844ea (2026-12-25)

**Changes.** `git diff --stat 449fe08 23844ea` (449fe08 committed the reports at 97a8722): only `docs/measurements/cmake-front.md`, 2 lines. No script, row file or measure code changed.

- Limits, Linux bullet (line 410): "clang2rust was not built on Linux" is now "clang2rust has no Linux row: the probe stopped after 333 of 377 compiles on a macOS-only header in its source", with a link to `#clang2rust-on-linux-the-probe-of-2026-12-25`. The heading "clang2rust on Linux: the probe of 2026-12-25" (line 245) gives that anchor, and the numbers agree with `clang2rust-linux.txt`. This closes the last Info item about old report text.
- Limits, side-file bullet (line 404): 0.855 is now "at the low end of the range above". The range in the same bullet is "about 0.86 to 0.88"; 0.855 rounds to 0.86, so the new words fit better than "in the range". Text only.

**Effect.** The 21 truths stay as in the full check (all VERIFIED, 0 overrides). No open Info item about the report text is left.

## Delta re-verification at 97a8722 (2026-12-25)

**Changes.** `git diff --stat 5e7097e 97a8722` (5e7097e committed the full-check reports at df2aebd): `crates/slicecache/tests/cpp.rs` +40, `docs/cpp.md` 2 lines, `docs/measurements/cmake-front.md` 2 lines. No source file, script or row file changed.

- `docs/measurements/cmake-front.md` (covered), line 243: the sentence about clang2rust on Linux now says that it was not measured in the 08-03 run, that the probe ran later and was blocked, and points to the next section. This closes the first Info row below about line 243.
- Same file, Limits (line 404): the side-file bullet now says that the night rows of 2026-12-25 (abseil series on macOS and clang2rust with the tests) have the fix, with abseil cold baseline/disk 0.855. I checked the rows: the abseil night rows have `side_files` 439 to 1,756, and the 6 slicecache tests-ON rows of clang2rust have `side_files` 1,141 to 6,885; the 3 ccache rows have no baseline, as before. This closes the Info row about the Limits text.
- Still open at 97a8722 (Info): Limits line 410 said "clang2rust was not built on Linux". Closed at 23844ea (see above).

**Effect.** No script, row file or measure code changed. The 21 truths stay as in the full check below (all VERIFIED, 0 overrides).

## What changed since the last report (edb1b19..df2aebd)

- `crates/slicecache-measure/src/baseline.rs`, `main.rs`, `tests/baseline_cli.rs` (600d3a6): the baseline also counts the files that a compile writes beside its object (`<object>.d`, `<stem>.d`, `.dwo`, `.gcno`, `.su`, `.ci`, `.dia`), as `side_files` and `side_distinct`; an old state file still loads. Two new tests.
- `scripts/measure/cmake-front.sh`: `EXTRA_ROOTS` becomes `SLICECACHE_EXTRA_ROOTS` of the builds and is recorded as a count in the row; CMake builds run with `-- -d keepdepfile`, so the dependency files stay for the baseline.
- `scripts/measure/cmake-peer.sh`: `GTEST_DIR_B`, `PEER_EXTRA_ROOTS`, `PEER_NOCACHE`. The machine check (lines 40-45) did not change.
- `docs/measurements/cmake-front.md`: restructured. The main abseil macOS table now uses the Darwin rows of `matrix/cpp-abseil.jsonl` (4 jobs, nice 15); the 08-01 rows of `abseil-macos.jsonl` are marked superseded. A new series table (night of 2026-12-25), the tests-ON matrix of clang2rust, the Linux probe of clang2rust, and the peer run with googletest at another path on B.
- Rows: `abseil-macos.jsonl` +4 (`run: night-mac`, series c1 to c4); `abseil-peer.jsonl` +2 (`run: night-gtest`); `clang2rust-macos.jsonl`: the 3 partial tests-ON rows of 2026-12-23 are replaced by 9 tests-ON rows of 2026-12-25; `clang2rust-linux.txt` gets the probe result.
- `08-02-SUMMARY.md`, `08-03-SUMMARY.md`: frontmatter only (`requirements-completed`).

## Evidence scope

1. **Tests.** I did not run cargo or any measurement. All code at df2aebd is the same as at develop d857c5e (`git diff --stat d857c5e df2aebd -- . ':!.planning'` shows only `cmake-front.md`, `abseil-macos.jsonl` and `clang2rust-macos.jsonl`). CI run 51772751526 on d857c5e: `rust` (Linux) 512 passed, 0 failed; `macos` 513 passed, 0 failed. In both logs these are `ok`: `whole_file_duplicates_count_once_over_runs`, `a_state_file_in_the_build_folder_is_refused`, `the_files_beside_an_object_count_and_lone_ones_do_not`, `an_old_state_file_loads`, `the_measure_scripts_parse`, `cmake_front_refuses_a_work_folder_of_the_owner`, `cmake_peer_refuses_a_machine_that_is_not_allowed`, `a_get_before_a_slow_open_ends_is_counted_as_a_miss`, `cmake_uses_the_launcher_and_a_rebuild_gets_hits`.
2. **Scripts parse:** `bash -n` on `cmake-front.sh` and `cmake-peer.sh` passes (run here).
3. **Rows:** every JSONL file was read with python3. The counts below are from that read.
4. **Privacy:** `! grep -Eq '/Users/|clang2rust/|\.cpp' clang2rust-macos.jsonl` succeeds; `commit` is null in all 20 rows.
5. **`verify.artifacts`:** 08-01 5/5, 08-02 3/3 (exit 0); 08-03 3/4 (exit 1): `docs/measurements/cmake-front.md` "Missing pattern: bytes_received". The field name was not in the report at edb1b19 either; the report gives the value as the column "Bytes received" (lines 256 and 268) and in the text (line 262). I count the artifact as present (Info row). **`verify.key-links`:** 08-01 3/3, 08-03 2/2 (exit 0); 08-02 1/2 (exit 1): pattern `clone --no-hardlinks` not found, because the script has `git clone -q --no-hardlinks` (line 406). The link is there; only the pattern text differs (Info row).
6. **Must-have count:** 3 roadmap success criteria + 6 truths in each of 08-01, 08-02, 08-03 = 21. No `<human-check>` block and no `prohibitions:` block in the PLANs.

## Goal Achievement

The goal is achieved. abseil-cpp gives C/C++ numbers on two compilers and two machines:

- **Store once:** one build is kept in 0.227 (Apple clang, matrix row) and 0.205 (GCC) of the plain entry bytes; Rust is 0.19.
- **Peer:** machine B gets 439 of 439 compiles for about 0.16 of the entry bytes over the network, with 0 bad chunks (3 runs of 2026-12-24, and one run of 2026-12-25 with googletest at another path on B and `SLICECACHE_EXTRA_ROOTS`).
- **The hypothesis has an answer:** inside one abseil build, most of the gain is zstd, not chunk dedup (baseline/disk 0.836 on macOS, 0.758 on Linux). Chunk dedup pays across versions (0.986 after the night series c4 on macOS) and inside one clang2rust build (src part 1.12; tests-ON cold build: baseline 3,727 MiB against a store of 3,257 MiB). The report states this, and `09-CONTEXT.md` has the "Phase 8 result" note.

### Observable Truths

| # | Truth | Status | Evidence |
|---|---|---|---|
| 1 | SC1: one script measures abseil-cpp cold, warm, second folder and a series of 3+ commits, and reports hit rate, non-cacheable reasons, disk use against plain entries, and time | ✓ VERIFIED | `cmake-front.sh` steps `count cold warm folder series nocache` (unchanged in kind). Matrix Darwin rows (made with `cmake-front.sh`, matrix/c-cpp.md "Code"): nocache, cold 2/439, warm 439/439, folder 439/439, all valid. Night series rows of `abseil-macos.jsonl`: c1 2, c2 438, c3 377, c4 439 of 439, all valid, `not_cached` `{}`. Each row has entry bytes, disk bytes, baseline, wall and CPU. |
| 2 | SC2: the same measurement between two machines reports the bytes that the second machine received from its peer | ✓ VERIFIED | `abseil-peer.jsonl` 8 rows, all valid. B peer x3: `bytes_received` 169,958,869 / 170,594,567 / 170,557,647; 439/439; `bad_chunks` 0; `toolchain_equal` true. New night-gtest row: B 439/439 from the peer, 170,372,005 bytes, `extra_roots` 1, googletest at another path on B. |
| 3 | SC3: the script runs on macOS with Apple clang and on Linux with GCC, and the report gives both | ✓ VERIFIED | Darwin rows (Apple clang) in the matrix and `abseil-macos.jsonl`; `abseil-linux.jsonl` 9 valid rows, GCC 13.3.0. Report section "macOS and Linux side by side" (line 193). |
| 4 | 08-01: the tiny profile runs end to end, one row per build, warm and folder hits = N minus non-cacheable | ✓ VERIFIED | The `tiny` profile is in the script (lines 116, 268). Evidence of the run is the 08-01 record; not run again here. The same step code made the valid abseil and clang2rust rows. See the Info row on `keepdepfile`. |
| 5 | 08-01: each row holds project, platform, compiler, step, label, N, hits and misses, `not_cached`, slicecache stats, wall and CPU, load, slicecache SHA | ✓ VERIFIED | Keys read from the JSONL rows, old and new; new rows add `extra_roots` and `side_files`/`side_distinct` in `baseline`. |
| 6 | 08-01: the measurement never uses the owner's caches | ✓ VERIFIED | Every `slicecache` row in all files has `location_ok: true`. Guards in the script: WORK refusals (lines 85-96, including `~/Library/Caches` and `~/.local/share/slicecache`), all `SCCACHE_*`, `CCACHE_*` and `SLICECACHE_*` of the caller unset (lines 144-146; `EXTRA_ROOTS` is read before that from its own name), `RUSTC_WRAPPER=` (line 158), port 4226 only in a comment (line 46). `cmake_front_refuses_a_work_folder_of_the_owner` ok in CI. |
| 7 | 08-01: second-folder gate (no first-root path in objects; `ninja -n` has no compile) | ✓ VERIFIED | All `folder` rows have `gate_path_objects` 0 (where the arm records it) and `gate_ninja_compiles` 0: abseil macOS, matrix, Linux, and both clang2rust folder rows. |
| 8 | 08-01: `slicecache-measure baseline` adds objects to a cumulative state, BLAKE3 whole-file dedup, zstd-1 sizes; each row carries it | ✓ VERIFIED | `baseline.rs` keeps the BLAKE3 set and zstd level 1 (`add_file`); side files are added with the same dedup. Four baseline tests ok in CI. Cache rows carry `baseline`; the night rows show `side_files` 439 per build. |
| 9 | 08-01: the report has the abseil macOS (Apple clang) table: N, cold, warm, second folder, series of 4, no-cache time, non-cacheable reasons, disk/entry and baseline/disk after cold and after the series, wall and CPU, ctest on builds from the cache | ✓ VERIFIED | `cmake-front.md`: main table (lines 39-44) from the matrix rows: N 439, no cache 1,584 s CPU, cold, warm, folder, not cacheable 0, disk/entry 0.227, baseline/disk 0.836, wall and CPU. I checked the ratio from the row: 170,848,256 / 753,962,032 = 0.2266, 142,899,857 / 170,848,256 = 0.836. Series table (lines 66-80) from the night rows: c1 to c4 with 0.226 and 0.855 after cold, 0.178 and 0.986 after c4. ctest: 359 of 359 on warm, folder and no cache (matrix `smoke` field). |
| 10 | 08-02: nothing is built, configured or written in the owner's repository | ✓ VERIFIED | `git clone -q --no-hardlinks` of the owner's repository into WORK (`cmake-front.sh` line 406); the WORK guard refuses a WORK in or around it (lines 92-96); `cmake_front_refuses_a_work_folder_of_the_owner` ok. Report Method: the link of the owner's `compile_commands.json` and its `git status` were the same before and after. |
| 11 | 08-02: the clang2rust profile configures like the owner (LLVM 22.1.4, Ninja, Debug, tests on) with explicit launchers and empty `RUSTC_WRAPPER` | ✓ VERIFIED | The 9 tests-ON rows of 2026-12-25: `compiler` "clang version 22.1.4", N 1,142 (tests on), `location_ok` true, the main program ran `--help` with exit 0 on the cache builds. Explicit launchers and `RUSTC_WRAPPER=` are in the script. |
| 12 | 08-02: rows exist for cold, 2 warm, a worktree and a series of 4 first-parent develop commits that change the C++ sources; each row is valid (no eviction, no refusal, the main program runs `--help` with exit 0 on builds from the cache) | ✓ VERIFIED | Reading: the truth names the steps and its own validity rule; "tests on" is in truth 11, not in this truth. The src part (tests OFF, N = 377, 2026-12-23) has every step that the truth names: cold, warm x2, folder, series c2 to c4, all with `valid: true`, `evicted` 0, `refused` 0, smoke ok on the cache builds; plus 4 valid ccache rows. See the Info row on the tests-ON rows, and "Note on truth 12" below. No override is used. |
| 13 | 08-02: ccache reference arm (sandboxed `CCACHE_DIR` and `CCACHE_CONFIGPATH`) has cold, 2 warm, worktree rows | ✓ VERIFIED | src part: 4 `arm: ccache` rows (cold, warm x2, folder), all valid. Tests-ON: cold, warm, folder (marked not valid, see the Info row). |
| 14 | 08-02: the second-folder result is split into kept-per-folder and other misses | ✓ VERIFIED | src folder row: `folder_split` misses 2, kept per folder 2, other 0, `matches_row` true. Tests-ON folder row: misses 679, kept per folder 679, other 0, `matches_row` true. |
| 15 | 08-02: the committed clang2rust rows and report hold only aggregates | ✓ VERIFIED | Privacy grep (scope item 4) succeeds; `commit` null in all rows; the report names commits only as c1 to c4. |
| 16 | 08-03: `cmake-peer.sh` runs only on slicecache-a and slicecache-b | ✓ VERIFIED | Lines 40-45 unchanged; `cmake_peer_refuses_a_machine_that_is_not_allowed` ok in CI. |
| 17 | 08-03: `cargo test -p slicecache --test cpp` with ninja required passes with GCC before Linux numbers | ✓ VERIFIED | The 19-of-19 run on slicecache-a is in the 08-03 record. Independent: CI job `rust` (Ubuntu, GCC, `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`) passes `tests/cpp.rs` at d857c5e. |
| 18 | 08-03: abseil matrix with GCC 13.3 on slicecache-a has valid rows with the same fields | ✓ VERIFIED | `abseil-linux.jsonl` unchanged: 9 valid rows, cold 1, warm 439 x3, folder 439, series 438/377/439, nocache. |
| 19 | 08-03: peer run: B with an empty store, folder of another length, 3 runs with bytes received against bytes served, hits against N, bad chunks 0, time; B no cache and B local; equal toolchains | ✓ VERIFIED | `abseil-peer.jsonl`: A cold, B peer x3, B nocache, B local (2026-12-24), `toolchain_equal` true, `bad_chunks` 0, wall and CPU in each row. |
| 20 | 08-03: clang2rust on Linux follows D-28: a probe of at most 90 minutes; if configure and the main target build pass, a src-only peer run; else the report names the reason and Linux stays abseil only | ✓ VERIFIED | The probe ran on 2026-12-25 on slicecache-a (PR #129, about 45 minutes from the first install to the stop, as PR #129 states). The build did not pass: it stopped after 333 of 377 compiles, because one source file includes macOS-only system headers with no platform guard. So the "else" branch applies, and it holds: `clang2rust-linux.txt` and `cmake-front.md` "clang2rust on Linux: the probe of 2026-12-25" (lines 245-250) give the reason; there is no clang2rust peer file; Linux stays abseil only. No override is needed. |
| 21 | 08-03: the report gives macOS and Linux side by side, the two-machine bytes, a Phase 9 verdict; `09-CONTEXT.md` has a note | ✓ VERIFIED | Report sections "macOS and Linux side by side" (193), "Two machines" (252), "Phase 9 verdict" (349); `09-CONTEXT.md` "## Phase 8 result" (line 136). |

**Score:** 21/21 truths verified (0 by override; 0 present, behavior-unverified)

### Note on truth 12 (the tests-ON matrix)

My reading: truth 12 lists the steps and gives its own validity rule; the "tests on" configuration is part of truth 11. The src-part rows meet every element of truth 12, so it is VERIFIED with no override.

The tests-ON matrix of 2026-12-25 is extra evidence, not the basis of the verdict. It has cold, one warm, folder and series c2 to c4 for slicecache, and cold, one warm and folder for ccache. By the truth's own rule (no eviction, no refusal, `--help` exit 0) its rows are good. But all 9 rows have `valid: false` with the reason `hits + misses != N - not_cached`: in each step the server got 1,141 compile requests for the 1,142 entries of `compile_commands.json` (0 cache errors, 0 compile failures). At e307d6a the cause is recorded: the extra entry is a target with `EXCLUDE_FROM_ALL`, which the default build does not compile, so hits + misses = 1,141 is every compile of the build (see the delta at e307d6a). This is the Info row below. The plan's Task 2 asked for this matrix with the tests on, and its automated check (`all(x['valid'] for x in r)`) fails on the committed file.

Night of 2026-12-26 (`"run": "night2"`, 6 rows, rows 21-26): the cold build and 2 warm builds of each arm ran again with the N rule of e307d6a, at the same c1, 8 jobs, nice 15, slicecache at c62425f. All 6 rows are `valid: true`: N = 1,141; slicecache cold 0 hits and 1,141 misses, warm 1,141 of 1,141 twice; ccache cold 14 hits and 1,127 misses, warm 1,141 of 1,141 twice; 0 cache errors, `evicted` 0, `refused` 0, `--help` exit 0 after the last warm build of each arm. The report marks the cold and warm rows of 2026-12-25 as superseded. The folder and series rows of 2026-12-25 (6 rows) keep `valid: false` for the N reason above; in each of them hits + misses = N - 1. So the automated check still fails on the committed file, but now only on those rows and not on cold or warm.

The owner's decision of 2026-12-23 was only to stop the tests-ON steps. The owner did not rule on the 9 rows measured later, so this report does not cite that decision as an acceptance of anything.

### Advisory (New Scope, Unevidenced)

None.

### Required Artifacts

| Artifact | Expected | Status | Details |
|---|---|---|---|
| `scripts/measure/cmake-front.sh` | single-machine runner, profiles tiny, abseil, clang2rust | ✓ VERIFIED | `bash -n` passes; `EXTRA_ROOTS` and `keepdepfile` added |
| `scripts/measure/cmake-report.py` | JSONL to Markdown | ✓ VERIFIED | unchanged |
| `scripts/measure/cmake-peer.sh` | two-machine driver | ✓ VERIFIED | `bash -n` passes; machine check unchanged |
| `crates/slicecache-measure/src/baseline.rs` | per-file zstd baseline | ✓ VERIFIED | side files added; tests ok |
| `crates/slicecache-measure/tests/baseline_cli.rs` | baseline and guard tests | ✓ VERIFIED | 7 tests, all ok in CI |
| `docs/measurements/cmake-front.md` | report | ✓ VERIFIED | restructured; tables agree with the rows that they name |
| `docs/measurements/cmake-front/abseil-macos.jsonl` | raw rows | ✓ VERIFIED | 13 rows, all valid (9 of 08-01, marked superseded in the report; 4 night series) |
| `docs/measurements/matrix/cpp-abseil.jsonl` | rows of the main macOS table | ✓ VERIFIED | Darwin `none` and `slicecache` rows: 4, all valid |
| `docs/measurements/cmake-front/abseil-linux.jsonl` | raw rows | ✓ VERIFIED | 9 rows, all valid |
| `docs/measurements/cmake-front/abseil-peer.jsonl` | peer rows | ✓ VERIFIED | 8 rows, all valid |
| `docs/measurements/cmake-front/clang2rust-macos.jsonl` | aggregate rows | ✓ VERIFIED | 26 rows: 11 src valid; 9 tests-ON of 2026-12-25 with `valid: false` (Info: N counted one `EXCLUDE_FROM_ALL` entry; their cold and warm rows are superseded); 6 tests-ON of 2026-12-26 (`night2`: cold and 2 warm per arm), all valid |
| `docs/measurements/cmake-front/clang2rust-linux.txt` | reason when the D-28 probe does not pass | ✓ VERIFIED | names the probe and the blocker |

### Key Link Verification

| From | To | Via | Status | Details |
|---|---|---|---|---|
| `cmake-front.sh` | `lib.sh` | `. "$here/lib.sh"` | ✓ WIRED | unchanged |
| `cmake-front.sh` | linked sccache | explicit `-DCMAKE_*_COMPILER_LAUNCHER` | ✓ WIRED | unchanged |
| `cmake-front.sh` | owner's repository | read-only clone `--no-hardlinks` | ✓ WIRED | line 406 |
| `cmake-front.sh` | ccache | `CCACHE_DIR`, `CCACHE_CONFIGPATH` in WORK | ✓ WIRED | unchanged |
| `cmake-front.sh` | `slicecache-measure baseline` | per-build baseline into the row | ✓ WIRED | night rows carry `side_files` |
| `cmake-peer.sh` | `cmake-front.sh` | `orb -m <machine> bash` | ✓ WIRED | `EXTRA_ROOTS`/`GTEST_DIR` per machine added |
| `cmake-front.md` | JSONL rows | tables | ✓ WIRED | main table names the matrix rows; series table names the night rows |
| `cmake-front.md` | `09-CONTEXT.md` | Phase 9 verdict note | ✓ WIRED | unchanged |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|---|---|---|---|---|
| `cmake-front.md` tables | hits, bytes, ratios, times | the JSONL rows that each table names | yes: hits, CPU and ratios of the main table and the night series table agree with the rows | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|---|---|---|---|
| Scripts parse | `bash -n cmake-front.sh && bash -n cmake-peer.sh` | ok | ✓ PASS |
| Baseline and guard tests | CI run 51772751526, both jobs | all ok | ✓ PASS |
| Night tables against rows | python3 read of the `night-mac` rows | abseil series: disk/entry 0.226 and 0.178, baseline/disk 0.855 and 0.986, CPU 1,186 / 241 / 503 / 202 s; tests-ON: store 3,257 MiB, baseline 3,727 MiB, folder +610 MiB, after c4 6,228 against 8,694 MiB; all as in the report | ✓ PASS |
| Row counts and validity | python3 read of all JSONL files | abseil macOS 13/13, matrix Darwin 4/4, Linux 9/9, peer 8/8; clang2rust 11 valid of 20 | ✓ PASS |
| `location_ok` and folder gates | python3 read | all slicecache rows `location_ok` true; all folder gates 0 | ✓ PASS |
| No private data in clang2rust rows | grep | ok | ✓ PASS |
| Measurement scripts, builds | not run | rule of this pass | ? SKIP |

### Probe Execution

No `scripts/*/tests/probe-*.sh` exists and the plans declare none. The D-28 "probe" is a measurement step, not a probe script; its result is checked in truth 20.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|---|---|---|---|---|
| CMEAS-01 | 08-01, 08-02 | A script measures a real CMake project (abseil-cpp first): cold, warm, second folder, series of 3+; hit rate, non-cacheable reasons, disk against plain entries, time | ✓ SATISFIED | Truths 1, 4-9 |
| CMEAS-02 | 08-03 | The same measurement between two machines reports bytes received from the peer | ✓ SATISFIED | Truths 2, 19 |
| CMEAS-03 | 08-01, 08-03 | Runs on macOS (Apple clang) and Linux (GCC) | ✓ SATISFIED | Truths 3, 17, 18 |

The new `requirements-completed` fields (08-02: CMEAS-01; 08-03: CMEAS-02, CMEAS-03) agree with the plans. REQUIREMENTS.md maps no other ID to Phase 8.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|---|---|---|---|---|
| (changed files) | - | TBD/FIXME/XXX | none | - |
| `clang2rust-macos.jsonl` | rows 12-20 | 9 tests-ON rows with `valid: false`: N counted 1,142 entries, but 1 of them (a target with `EXCLUDE_FROM_ALL`) is not in the default build, so 1,141 requests is the whole build. Rows 21-26 (`night2`, 2026-12-26) measured cold and 2 warm builds per arm again, all valid with N = 1,141; they supersede the cold and warm rows of 12-20. The folder and series rows (6) stay with `valid: false` | ℹ️ Info (was ⚠️ Warning until e307d6a) | Not used for a roadmap criterion. The plan 08-02 automated check (`all(x['valid'] for x in r)`) still fails on the committed file, on the 9 rows of 2026-12-25. See "Note on truth 12". |
| `08-03-PLAN.md` / `cmake-front.md` | 256, 268 | `verify.artifacts` pattern `bytes_received` not in the report (the report says "Bytes received") | ℹ️ Info | Literal pattern only; the bytes are in the report |
| `08-02-PLAN.md` / `cmake-front.sh` | 406 | `verify.key-links` pattern `clone --no-hardlinks` does not match `clone -q --no-hardlinks` | ℹ️ Info | Literal pattern only; the read-only clone is there |
| `cmake-front.md` | 243 | Old text about the Linux probe | closed at 97a8722 | The sentence now points to the probe section. Line 410 was closed at 23844ea. |
| `cmake-front.md` | Limits, line 404 | Side-file text said all numbers were from before the fix | closed at 97a8722 | The bullet now names the night rows as having the fix; the matrix row (136.3 MiB, 0.836) is from before it, the night series (139.2 MiB, 0.855) after it |
| `cmake-front.sh` | 492 | `-- -d keepdepfile` is a Ninja option; the tiny profile was not run again after this change | ℹ️ Info | The night runs (abseil, clang2rust) used it with Ninja and gave valid rows; make builds take the other branch |

### Human Verification Required

None.

### Gaps Summary

No gaps. The roadmap criteria rest on abseil-cpp, and its rows support all three on both platforms and between two machines; the restructured report agrees with the rows it names. Both overrides of the last report are removed:

- Truth 20 (D-28) now holds on its own: the probe ran, did not pass, and the fallback branch is in the records.
- Truth 12 holds on its own words through the valid src-part rows. The owner's decision of 2026-12-23 (stop the tests-ON steps) does not cover the tests-ON rows measured later, so it is not cited as an acceptance. Those 9 rows are an Info item: `valid: false` because N counted one entry that the build does not compile (cause recorded at e307d6a; `count_n` now leaves such entries out). Their cold and warm rows are superseded by the 6 valid `night2` rows of 2026-12-26 (cold and 2 warm builds per arm, N = 1,141).

---

_Verified: 2026-12-25T15:46:18Z (deltas at 97a8722, 23844ea and e307d6a); full check 2026-12-25T15:27:19Z at df2aebd_
_Verifier: Claude (gsd-verifier)_
