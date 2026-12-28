---
phase: 08-real-cmake-project-measurement
plan: 01
subsystem: measurement
tags: [measurement, cmake, sccache, abseil, macos, apple-clang]
status: complete

requires:
  - phase: 06-c-c-through-the-linked-sccache
    provides: root rule (basedir plus -ffile-prefix-map) that the second-folder gate checks
  - phase: 07-c-c-launcher-setup
    provides: finding that configure compiles go through the launcher (stats zeroed after configure)
provides:
  - scripts/measure/cmake-front.sh (profiles tiny and abseil; steps count cold warm folder series nocache)
  - scripts/measure/cmake-report.py (JSONL rows to Markdown tables)
  - slicecache-measure baseline (per-file zstd-1 baseline with whole-file dedup, cumulative)
  - abseil-cpp macOS (Apple clang) rows and report part 1
affects: [08-02 clang2rust, 08-03 Linux and peer run, 09 ccache path verdict]

actuals:
  tokens: 16922
  tasks: 4
  commits: 7
plan_head_before: e8f4e9a53a48263b98c684c1229f16a6d8c9067a
plan_head_after: e3f91b4b55a05615856fae0858dac0190fab3933

tech-stack:
  added: []
  patterns:
    - "The sccache server runs in the foreground of /usr/bin/time, fresh for each build, so CPU time includes the compiles that the server runs"
    - "Each build row records its own validity (store location, eviction, accounting, gates, smoke result read)"

key-files:
  created:
    - scripts/measure/cmake-front.sh
    - scripts/measure/cmake-report.py
    - crates/slicecache-measure/src/baseline.rs
    - crates/slicecache-measure/tests/baseline_cli.rs
    - docs/measurements/cmake-front.md
    - docs/measurements/cmake-front/abseil-macos.jsonl
  modified:
    - crates/slicecache-measure/src/main.rs
    - crates/slicecache-measure/src/lib.rs
    - .planning/phases/08-real-cmake-project-measurement/08-CONTEXT.md

key-decisions:
  - "D-27, D-28, D-29 accepted by default 2026-12-22 (owner may override): clang2rust data in git only as totals, ratios, times and labels c1-c4; clang2rust on Linux one try of at most 90 minutes without tests; Mac runs in the background with CPU time as the main figure"
  - "CPU time of a cached build = build command + sccache server (the server runs the compiles); the server is restarted under /usr/bin/time for each build"
  - "googletest v1.18.0 instead of v1.15.2 for abseil (D-20 discretion): v1.15.2 does not compile the absl::optional_ref tests; 1.18.0 is the version of abseil's CI"
  - "abseil pin c74b5eef; series c1..c4 = 0421b82f, bc9af6a2, 433d5478, c74b5eef"

requirements-completed: []  # CMEAS-01 and CMEAS-03 are only partly done (abseil macOS); 08-02 and 08-03 finish them

duration: about 75 min (including two abseil matrix runs of about 18 min each)
completed: 2026-12-22
---

# Phase 8 Plan 01: cmake-front.sh and the abseil-cpp matrix on macOS Summary

One script measures a CMake project through the linked sccache (cold, 3 warm, a git worktree, a 4-commit series, no cache) with a per-file zstd baseline; on abseil-cpp with Apple clang, warm and second-folder builds hit 439 of 439 with 4.5 times less CPU than no cache, and the chunk store (0.23 of plain entry bytes) is 19% larger than a per-file zstd-1 cache for one build, catching up to 0.97 after 4 commits.

## Accomplishments

- `scripts/measure/cmake-front.sh`: bash 3.2 runner with WORK guards (not `/`, not HOME, not in the repo or the main repo, not in clang2rust or the owner's caches), a WORK-only `rm`, a free-space guard, full isolation (store, socket, config, sccache folder in WORK; inherited `SCCACHE_*`, `CCACHE_*`, `SLICECACHE_*`, CMake launcher variables removed; `RUSTC_WRAPPER=`), an explicit launcher at every configure, one JSON row per build. Profiles `tiny` (generated git project with a `__FILE__` source and a `-D` build-folder path) and `abseil`; `clang2rust` and `ccache-ref` stop with "plan 08-02".
- `slicecache-measure baseline --state F DIR`: BLAKE3 whole-file dedup over `*.o`, zstd level 1 sizes, cumulative state; tested by `tests/baseline_cli.rs`.
- `scripts/measure/cmake-report.py`: build table, store table, non-cacheable reasons, smoke table.
- abseil-cpp macOS rows (9, all valid) and `docs/measurements/cmake-front.md` part 1 with Method, Limits and a Phase 9 paragraph.

## Key numbers (abseil-cpp, Apple clang 21.0.0, Debug, tests on, N = 439)

| Build | Hits | CPU (s) | Wall (s) |
|---|---|---|---|
| No cache | - | 1567 | 90 |
| Cold | 1 | 1726 | 134 |
| Warm x3 | 439, 439, 439 | 335, 356, 352 | 27, 17, 18 |
| Second folder (worktree) | 439 | 365 | 16 |
| Series c2, c3, c4 | 438, 377, 439 | 350, 804, 361 | 17, 51, 16 |

- Non-cacheable: 0 in every build. Path gate: 0 objects; `ninja -n`: 0 compiles. ctest 359/359 on warm, second folder and no cache.
- Disk: store 162.1 MiB for 719.2 MiB plain entries (0.225); baseline 136.3 MiB (baseline/disk 0.841). After the series: 183.9 MiB store, 179.2 MiB baseline (0.974). c3 added 21.6 MiB to the store against 42.7 MiB to the baseline.

## Task Commits

1. Context: owner questions accepted by default - `8cbd0ed` (docs)
2. Task 1: cmake-front.sh, cmake-report.py, baseline subcommand - `52180cf` (feat)
3. Task 2: baseline CLI tests - `d0b0afc` (test)
4. Task 3 fixes: server CPU time, googletest v1.18.0, series disk_added - `6533613` (fix); CTest 4 summary - `a986c19` (fix)
5. Task 3: abseil macOS rows - `1a0c658` (feat)
6. Task 4: report part 1 - `e3f91b4` (docs)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] CPU time missed the compiles**
- **Found during:** Task 3 (scratch run)
- **Issue:** with a launcher, the compiles run in the daemonized sccache server, not under `/usr/bin/time cmake --build`; cold and warm both showed about 146 s of CPU.
- **Fix:** the server runs in the foreground of `/usr/bin/time` (`SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1`), fresh after each configure; rows have `cpu_build`, `cpu_server`, `cpu`.
- **Files modified:** scripts/measure/cmake-front.sh, scripts/measure/cmake-report.py
- **Commit:** 6533613

**2. [Rule 1 - Bug] ctest summary of CTest 4 not read**
- **Found during:** Task 3 (first full matrix run)
- **Issue:** CTest 4 prints `100% tests passed out of 359` without a failed count; the parser read 0 tests. The first matrix run (rows kept outside git as `runs-run1-no-ctest.jsonl` in WORK) had no ctest data; its hits were the same as in the second run and its disk ratios differed by at most 0.003.
- **Fix:** regex for both formats, per-build ctest logs, a row whose smoke result cannot be read is invalid. The whole matrix was run again; the committed rows are from the second run.
- **Commit:** a986c19

**3. [Rule 3 - Blocking] googletest v1.15.2 does not build current abseil tests**
- **Found during:** Task 3 (scratch cold)
- **Fix:** default tag v1.18.0 (abseil's CI version), within the D-20 discretion. Recorded in the report Method.
- **Commit:** 6533613

**4. [Rule 1 - Bug] series disk_added read 0 before the store opened**
- **Issue:** the store opens lazily, so `slicecache stats` before the first compile of a fresh server fails.
- **Fix:** disk_added uses the disk bytes of the previous row (`WORK/last-disk.txt`).
- **Commit:** 6533613

### Launcher-driven adjustments (not plan defects)

- WORK folders were under the job tmp folder (`.../tmp/p08/`), not `~/slicecache-measure/...`; the script default stays as in D-06. `lib.sh`'s `measure_root`/`safe_rm_under_root` were not used (they are tied to `~/slicecache-measure`); the script has its own WORK-relative `safe_rm` built on `phys_any` and `path_within`.
- No check on port 4226 (D-32 and the launcher rule), although the threat-model row T-08-02 mentions one.
- ROADMAP.md, STATE.md and REQUIREMENTS.md were not changed (launcher rule; CMEAS-01 and CMEAS-03 are only partly done).
- `baseline` reports `files` cumulative over all runs (duplicates included); "a third run adds nothing" is tested as no new distinct content (`run_new == 0`, distinct, raw and zstd unchanged).

## Known Stubs

- `cmake-front.sh`: profile `clang2rust` and step `ccache-ref` stop with "not ready (plan 08-02)". Intentional: the plan defers them to 08-02.
- `docs/measurements/cmake-front.md`: sections "clang2rust on macOS" (08-02), "Linux (GCC)" and "Two machines" (08-03) say "Measured in plan 08-0N". Intentional per Task 4.

## Deferred Issues

- Flaky product test under load and the silent private-folder rule of the socket: see `deferred-items.md`.

## Findings for later plans

- **Baseline scope (for 08-02):** an sccache entry holds the object file and its dependency file; `baseline` counts only `*.o`. In abseil the entries are 4.9% larger than the distinct objects, and dependency files were 6.7% of a 16-compile sample, so baseline/disk is a few points low (0.84 would be about 0.86 to 0.88). The report says so in Limits and uses "about 15%". `baseline.rs` was left as the plan defines it (no rerun); for clang2rust, consider counting `*.o.d` from the compile (ninja deletes them) or stating the same limit.

- With abseil, chunk dedup does not beat per-file zstd for one build (0.84); it halves the bytes of a header change. The Phase 9 verdict should wait for the clang2rust series (08-02).
- The store opens lazily: `slicecache stats` fails until the first compile reaches a fresh server. Scripts must not read stats right after `--start-server`.
- `HttpFrontend::bind` needs a private (0700) parent folder for `SLICECACHE_SOCKET`; with a 0755 WORK, `slicecache stats` silently does not work with the sccache server (only a warn in the server log).

## Self-Check: PASSED

- Files: all 6 created files exist; `bash -n` passes; the tiny self-test assertions of Task 1 pass; the Task 3 and Task 4 verify commands pass.
- Commits 8cbd0ed, 52180cf, d0b0afc, 6533613, a986c19, 1a0c658, e3f91b4 are on `feature/v1.1-phase-08`.
- Workspace gates (RUSTC_WRAPPER= empty): `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` pass; `cargo test --workspace --locked` passed on the second run. The first run had one failure in an unchanged product test under load (`setup.rs` `cmake_uses_the_launcher_and_a_rebuild_gets_hits`: puts 4, misses 3); it passed 3 of 3 alone and in the full rerun. Logged in `deferred-items.md`.
- WORK guards: `WORK=/`, `WORK=<this worktree>/x` and `WORK=<main repo>/zz` each exit 1 with a refusal and create nothing.
- Plan verification: `git diff --name-only` over `*Cargo.toml`, `Cargo.lock`, `third_party` and the product crates prints nothing.
