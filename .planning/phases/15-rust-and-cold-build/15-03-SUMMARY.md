---
phase: 15-rust-and-cold-build
plan: 03
subsystem: measurement
tags: [harness, ccache-helper, rust-matrix, pair-smoke, profile]
status: complete
requires:
  - "15-01: pair_run, pair_copy and pair_verdict in profile.sh and lib.sh"
  - "15-02: bin.env and the release programs in $HOME/slicecache-measure/profile-15"
provides:
  - "lib.sh: profile_needs_stats, helper_facts, cputime_s (with fixture tests)"
  - "cmake-front.sh: the record check (--stats) for kind ccache-helper, and a helper object in the ccache-helper row"
  - "rust-matrix.sh: a profiled no-cache arm with the same wrapper link as the slicecache arm"
  - "profile.sh: mode pair-smoke"
  - "stock sccache 0.21.0 rebuilt with rustc 1.101.0 (the same compiler as slicecache)"
affects: [15-04, 15-05, 15-06]
tech-stack:
  added: []
  patterns: ["each profile-build input only when its file exists (cmake-front.sh and rust-matrix.sh)"]
key-files:
  created:
    - .planning/phases/15-rust-and-cold-build/15-03-SUMMARY.md
  modified:
    - scripts/measure/lib.sh
    - scripts/measure/test-lib.sh
    - scripts/measure/cmake-front.sh
    - scripts/measure/rust-matrix.sh
    - scripts/measure/profile.sh
decisions:
  - "The stock sccache 0.21.0 is now built with rustc 1.101.0, the compiler of the slicecache programs, so the server CPU of the two arms comes from the same compiler (orchestrator decision)"
  - "The pair-smoke run folder is run-<yymmdd-HHMMSS> (UTC) with the short sub folders abs, cc and rust, because the sockets of the arms are in them (limit 103 bytes)"
  - "The sync p50 check of the helper row is NOT MET in the smoke (14.41 ms); the cause is queueing on the pending-log append in a burst of puts, not a sync. No change in crates/ (outside this plan, and it would change BIN_COMMIT)"
metrics:
  duration: "about 31 minutes (21:32 to 22:03 local)"
  completed: 2026-12-30
actuals:
  tokens: 5700
  tasks: 3
  commits: 3
plan_head_before: 41e62947cbe5c5bf71380a8ef35a8ae036c89eab
plan_head_after: adfbda694a3c9d4df14910c762ac977f65e74180
---

# Phase 15 Plan 03: Arm fixes and the pair smoke run Summary

**The ccache-helper row now has a record check and a `helper` object (pid found, CPU, starts, exits, faults), the no-cache Rust arm is profiled through the same `sccache` wrapper link, and one pair-smoke run took all three pair shapes end to end on tiny projects with six valid rows. One check of step 3 is NOT MET: the median put "sync" of the helper row is 14.41 ms, not below 1 ms. The cause is queueing on the pending-log append in a burst of puts, not a sync (evidence below).**

## NOT MET: sync p50 of the helper row

| Check (Task 3 step 3) | Want | Got |
|---|---|---|
| `profile.stages.all.sync.p50_ms` of the ccache-helper row | below 1 (lazy) | **14.41** (n 8, p90 18.09, max 18.09) |

Cause, from the records and the sample of that row:

- **The row ran lazy.** `log_pending` is called only on the lazy branch of `Engine::commit_blob`, and the sample shows it. The stats after the build show `pending_puts` 0 and `lost_puts` 0. `grep -c 'fsync\|F_FULLFSYNC\|fcntl'` on the sample prints 0.
- **The "sync" stage is all of `commit_blob`** (engine.rs: the time from the start of `commit_blob` to its end goes to `stages.sync`). In lazy mode that is the epoch check, the slot and the append to the pending log.
- **The puts came in a burst.** Six puts started within 27 ms (at 2183 to 2210 ms after the server start) and ended in two groups (about 2207 ms and 2228 ms). In the sample, one thread is in `write()` of `FilePendingLog::append` (11 samples) and the others wait on its mutex (10 and 22 samples). The 84-byte put between the two groups took 0.16 ms of sync, and the two puts after them 0.18 ms and 0.16 ms. The load was about 36 at that time, so one `write()` of the log took more than 10 ms.
- **The sccache rows of the same run were lazy and fast:** the abs cold row has sync p50 0.131 ms (n 4), the rust cold row 0.174 ms (n 4). Their puts were not in a burst.

So the threshold "p50 below 1 ms" is not a reliable sign of lazy puts when a few puts come at the same time on a busy disk. It is not a fault of the harness. I did not change `crates/`: that is outside this plan, it forces the 15-02 rebuild and a new BIN_COMMIT, and it changes what plans 15-04 to 15-06 measure. Plans 15-04 to 15-06 read `profile.stages.all.sync.*` as report numbers, not as a gate, so this does not block them; their reports must say that "sync" includes the pending-log append and can include this queueing. I tried to add it to `.planning/WINDOWS.md` (`gsd-tools windows append --kind deviation`), but the tool refused the file ("Ledger table ... disagrees with the fenced JSON entries" for no row), so the item is only in this SUMMARY. I did not edit the ledger by hand.

## Stock sccache rebuild (orchestrator step, before the smoke)

| Item | Value |
|---|---|
| Quiet-hours check | `measure_overrun 21:32 30` in bash returned 0 |
| Command | `RUSTUP_TOOLCHAIN=1.101.0 RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=<stock>/target CARGO_PROFILE_RELEASE_STRIP=false nice -n 15 cargo build --release --locked --offline` in `bash -c`, in `$HOME/slicecache-measure/profile-15/stock/sccache-0.21.0` |
| Time | 21:32:53 to 21:49:33 local (1000 s; cargo: 16m 39s), exit 0, untimed |
| `--version` | `sccache 0.21.0` |
| `nm \| grep -c generate_hash_key` | 44 (28,771 symbols) |
| Compiler in the binary (`strings -a \| grep rustc/<commit>`) | `rustc/4fe83d837` only = rustc 1.101.0 (4fe83d837 2026-12-22) |
| Old binary | kept as `stock/sccache-0.21.0-rustc-1.95.0-nightly` (`rustc/9e79395f9`, rustc 1.95.0-nightly 2026-02-10) |

Compilers of all programs in bin.env, checked with `strings -a` (the rustc commit that the binary holds):

| Program | Compiler |
|---|---|
| SCCACHE_BIN (our fork) | rustc 1.101.0 (`4fe83d837`) |
| SLICECACHE_BIN | rustc 1.101.0 (`4fe83d837`) |
| MEASURE_BIN | rustc 1.101.0 (`4fe83d837`) |
| SCCACHE_REF_BIN (stock 0.21.0) | rustc 1.101.0 (`4fe83d837`), rebuilt in this plan |

`bin.env` got five comment lines with these compilers at the top. Its values and its mode (600) did not change. The 15-02 SUMMARY deviation 2 ("rebuild the stock binary with RUSTUP_TOOLCHAIN=1.101.0") is now done.

## Tasks

| Task | Commit | What |
|---|---|---|
| 1 | b21d42c | lib.sh `profile_needs_stats`, `helper_facts`, `cputime_s` with 27 new test cases; cmake-front.sh `--stats` for kind ccache-helper, `helper_row_facts` before `helpers_stop`, the `helper` object in the row, `RAW/helper.log` |
| 2 | 869e72c | rust-matrix.sh: in profile mode every arm gets RAW and the link `RAW/bin/sccache` to client-time.sh; `CLIENT_TIME_PROG` only with a cache program; each profile-build input only when its file exists; `SERVER_REAL` cleared per build |
| 3 | adfbda6 | profile.sh: `smoke_workspace` (shared by tiny-smoke and pair-smoke) and mode `pair-smoke` |

### Task 1 notes

- `helper_facts` also reads `LOG.1` (the log after a rotation) and counts only lines from the build start (`$T/build-t0`, written by `build()`).
- The row writer adds `"helper": {"pid_found", "cpu_s", "starts", "exits", "faults", "fault_texts"}`. The fault texts have WORK replaced by `$WORK` and HOME by `~`. No pid and no path go into the row. The pid stays in `$T/helper-facts` and the raw copy in WORK/private.
- The valid rules did not change. Fault lines are numbers for the report.
- The log is found with `find "$XDG_STATE_HOME" "$WORK/ccache-home" -name ccache-storage-slicecache.log`. Both folders are in WORK (`helper_setup` sets `XDG_STATE_HOME=$WORK/state`).

**SQLite make branches (read, no build).** I read `configure`, `build`, `build_timed`, `count_n`, `row`, `ccache_cold`, `helper_setup`, `helper_configure`, `helper_server_start`, `helper_build` and `helper_cold` on the profile paths with `BUILD_SYS=make`:

- Helper arm (`ccache-cold`): `server_start` makes RAW and the server log in profile mode, so `build()` keeps it and sets `CLIENT_TIMES_DIR`; `configure` writes `.launcher` (ccache, so no client-time.sh); `build_timed` writes `$T/time` and `.compiles`; `count_n` reads `.compiles`; `row` reads the ccache stats, the helper facts (before `helpers_stop`), the slicecache stats and the server time; `profile_run` gets `--build-time`, `--log`, `--server-time`, `--server-own`, `--timings`, `--stats` and `--sample` when they exist.
- Reference arm (`ccache-ref-cold`): no server, so `build()` calls `raw_new`; `row` writes `{}` for the sccache and slicecache stats; `profile_run` gets only `--build-time` (no client times: the launcher is ccache), so there is no "records" reason.
- `$T/build-t0` is written in `build()` for both build systems.
- No gap found. The smoke run tested the same code with PROJECT=tiny (CMake and Ninja).

### Task 2 notes

- In profile mode `PROFILE_BUILD=1` for every arm; it only changes what `server_start` logs, and `server_start` runs only with a cache program. The sample needs `SERVER_REAL`, which `build()` now clears, so the no-cache build has no sample and no own CPU.
- The row code needs no change: with no stats and no server time, `cpu_server` is 0 and profile-build gives no reason (no timings and no stats).

## The smoke run (one run, not a measurement)

- Command: `bash -c 'set -a; . $HOME/slicecache-measure/profile-15/bin.env; set +a; PROFILE_ROOT=$HOME/slicecache-measure/profile-15 bash scripts/measure/profile.sh pair-smoke'`, output in `$HOME/slicecache-measure/profile-15/pair-smoke/driver.log`, as a background command.
- Time: 21:52:27 to 21:53:34 local (2026-12-31T05:52:27Z to 05:53:34Z), exit 0. Each of the six builds passed `measure_gate` (load 35 to 42, above LOAD_START 24, no wait by the owner's decision).
- Run folder: `$HOME/slicecache-measure/profile-15/pair-smoke/run-261231-055227` with `abs`, `cc` and `rust`.
- Steps: cold, sccache-ref-cold, ccache-cold, ccache-ref-cold, nocache, cold.

| Pair (sub folder) | Order | slicecache wall / CPU | reference wall / CPU | Verdict file, last line |
|---|---|---|---|---|
| cold-abseil shape, PROJECT=tiny (abs) | ab | 2.39 s / 3.32 s | 2.18 s / 3.35 s | `next: pair 2 ORDER=ba` |
| cold-ccache shape, PROJECT=tiny (cc) | ab | 2.51 s / 2.92 s | 1.92 s / 2.78 s | `next: stop` |
| cold-rust shape, two-crate workspace (rust) | ba | 1.44 s / 2.53 s | 0.79 s / 1.39 s | `next: stop` |

These numbers are from tiny projects at a load of about 36. They test the harness and say nothing about the gaps.

### Checks of step 3

| Check | Result |
|---|---|
| Three `rows.jsonl` files, 2 rows each, slicecache row first | pass |
| Each row has `pair_mode`, `pair_n` 1, `pair_order`, `pair_arm` | pass |
| `bin_commit` equals BIN_COMMIT (89b2258) in all six rows | pass |
| All six rows `valid` true, `invalid_reasons` empty | pass |
| No `verdict-pair1.txt` says "not usable"; each ends with a `next:` line | pass |
| Helper row: `helper.starts` at least 1 | pass (1; exits 0, faults 0, pid_found true) |
| Helper row: `helper.cpu_s` a number | pass (0.02) |
| Helper row: `profile.valid` true (record check ran) | pass (records: 8 gets miss, 8 puts stored) |
| Helper row: `remote_storage_error` 0 | pass (also `remote_storage_timeout` 0) |
| Helper row: `profile.stages.all.sync.p50_ms` below 1 | **NOT MET: 14.41** (see the section at the top) |
| Helper object: no `/Users/` text, no pid value | pass |
| No-cache rust row: `profile-cmd.txt` has no `--log` and no `--server-time` | pass (only `--build-time` and `--client-times`) |
| No-cache rust row: `profile.cpu.build_s` and `profile.cpu.client_s` above 0 | pass (1.39 and 1.17; 7 client calls) |
| Slicecache rust row: `profile.valid` true | pass |
| `git status --porcelain docs/measurements/profile` prints nothing | pass |
| Plan automated verify (python check of the newest run) | pass (prints 3, exit 0) |

## Verification

- `/bin/bash -n` on cmake-front.sh, lib.sh, rust-matrix.sh and profile.sh: pass.
- `bash scripts/measure/test-lib.sh`: 148 cases, 0 "not ok" (25 new cases).
- Acceptance greps: `^helper_facts()` 1, `^profile_needs_stats()` 1, `helper_facts` in cmake-front.sh code 1, `profile_needs_stats` in cmake-front.sh code 1, the three names in test-lib.sh 27, the old `PROFILE ... -n "$PROG"` condition in rust-matrix.sh 0, `pair-smoke` in profile.sh code 6.

## Deviations from Plan

1. **[Orchestrator step] Stock sccache rebuilt with rustc 1.101.0** before the smoke run (see above). It is outside the plan text; the orchestrator asked for it.
2. **[Rule 3 - Blocking] Short run and sub folder names.** The plan says `$W/run-<UTC time>` with one sub folder per pair. With `run-<yyyymmddTHHMMSSZ>` and sub names like `cold-abseil`, the socket `sccache-ref.sock` of the stock server would be 107 bytes, above the limit of 103, and rust-matrix.sh refuses a WORK of 90 bytes or more. I used `run-<yymmdd-HHMMSS>` (UTC) and the sub folders `abs`, `cc` and `rust`, and the mode refuses a run folder that is too long. Commit adfbda6.
3. **[Rule 1 - Bug] `SERVER_REAL` was not cleared per build in rust-matrix.sh.** With no server in the arm, a value from an earlier build of the same process could start a sample of a wrong pid. `build()` now clears it. Commit 869e72c.
4. **TDD order.** The new test cases were written first and failed (25 "not ok"), but they were committed together with the code in b21d42c, not as a separate test commit. History was not rewritten.
5. **The sync p50 check is NOT MET** (see the section at the top). No fix, because the cause is outside the plan's code.
6. **REQUIREMENTS.md not changed.** COLD-01, COLD-02 and RUST-02 stay open, as the orchestrator said.

## Known Stubs

None.

## Threat Flags

None. The helper object follows T-15-08 (counts, CPU and scrubbed fault texts only); the smoke rows stayed in the run folder (T-15-09); the helper facts use only lines since the build start and are read before `helpers_stop` (T-15-10); every build went through `measure_gate` in its own WORK (T-15-11).

## Self-Check: PASSED

- FOUND: commits b21d42c, 869e72c, adfbda6
- FOUND: scripts/measure/lib.sh, scripts/measure/profile.sh, this SUMMARY
- FOUND: the smoke run folder run-261231-055227 with three rows files of 2 rows each
