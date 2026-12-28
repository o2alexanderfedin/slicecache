---
phase: 08-real-cmake-project-measurement
plan: 03
subsystem: measurement
tags: [measurement, cmake, gcc, linux, peer, orbstack]
status: complete
requires:
  - 08-01 (cmake-front.sh, abseil macOS rows)
  - 08-02 (clang2rust macOS rows)
provides:
  - scripts/measure/cmake-peer.sh (provision, gate, single, peer, cleanup over orb -m; only slicecache-a and slicecache-b)
  - cmake-front.sh steps serve, unserve, peer, local, toolchain; peer fields, Mac load and toolchain in rows
  - docs/measurements/cmake-front/abseil-linux.jsonl, abseil-peer.jsonl, clang2rust-linux.txt
  - docs/measurements/cmake-front.md sections Linux (GCC), Two machines, Phase 9 verdict
affects: [09-06 ccache arm, Phase 9 scope decision (5 of 6 Phase 9 plans were already done, so the verdict applies to 09-06)]
tech-stack:
  added: []
  patterns: [OrbStack two-machine driver with stdin-only group key, Mac load from `mac uptime` in each row]
key-files:
  created:
    - scripts/measure/cmake-peer.sh
    - docs/measurements/cmake-front/abseil-linux.jsonl
    - docs/measurements/cmake-front/abseil-peer.jsonl
    - docs/measurements/cmake-front/clang2rust-linux.txt
  modified:
    - scripts/measure/cmake-front.sh
    - scripts/measure/cmake-report.py
    - docs/measurements/cmake-front.md
    - .planning/phases/09-ccache-storage-helper/09-CONTEXT.md
decisions:
  - "clang2rust on Linux (D-28) not started: the owner's time rule of this run allows only the builds of the success criteria; Linux stays abseil only"
  - "Phase 9 verdict: finish Phase 9 as planned, no larger; its value is the second folder and the peer for ccache users, not disk or speed; 09-06 can use abseil only (owner decides)"
  - "googletest at one fixed path on both machines (GTEST_DIR): headers outside the project root are in the key with their full path"
metrics:
  duration: 73min
  completed: 2026-12-24
actuals:
  tokens: 17869
  tasks: 4
  commits: 7
plan_head_before: 1e1bad796126421e967ea4596e8e20530d10e481
plan_head_after: 19e5245ecf83fb6ce3bbf847d7bea0d2ac13f619
requirements-completed: [CMEAS-02, CMEAS-03]
---

# Phase 8 Plan 03: Linux, two machines Summary

abseil with GCC 13.3 on an OrbStack machine gets the same hits as with Apple clang (439/439 warm and in a second folder, 0 not cacheable), and a second machine with an empty store gets all 439 compiles from its peer for 0.16 of the entry bytes over the network, with 0 bad chunks.

## Results

| | Result |
|---|---|
| Gate (D-25) | `SLICECACHE_TEST_REQUIRE_TOOLS=ninja cargo test -p slicecache --test cpp` on slicecache-a with GCC as cc: 19 of 19 passed (Phase 6 GCC item closed) |
| Preflight (D-30) | tiny cold, warm, folder on A: 4/4 warm, 3/4 folder (the `-D` path compile stays per folder, as designed) |
| Tracer | tiny from A to B: 3 runs, 3/4 hits each (same reason), bytes received > 0, 0 bad chunks, equal toolchains |
| abseil Linux | cold 1/439, warm 439 x3, folder 439, series 438/377/439, 0 not cacheable; disk/entry 0.205 -> 0.160; baseline/disk 0.758 -> 0.892; ctest 359/359 |
| abseil peer | B: 439/439 hits x3, 162.7 MiB received for 1,007.6 MiB of entries (0.161; Rust v1.0: 0.17), 0 bad chunks; wall/CPU 61/212 s against no cache 497/1,973 s and local store 46/179 s |
| clang2rust Linux | not measured (see Deviations) |

All builds ran with 4 jobs at nice 15 inside the machines. The machines share the Mac's processor; the Mac load average was 21 to 38 during the builds (each row records the load of the machine and of the Mac). Times are relative only.

## Deviations from Plan

1. **[Owner rule] clang2rust on Linux not started (Task 3).** The task's time rule ("only the builds the success criteria need; smallest project if a build from zero takes more than about 1 hour") excludes the D-28 probe: a cold clang2rust build took 47 min at 4 jobs on the Mac, and the probe adds LLVM 22 and a Rust nightly on both machines, a cold build on A and the peer builds on B. The plan's fallback applies: `clang2rust-linux.txt` gives the reason; no peer file. No package source was added to the machines.
2. **[Rule 3 - Blocking] Scripts run from a checkout in each machine, not from `~/cmeas/scripts`.** `cmake-front.sh` takes the repo from its own folder; a copy in `~/cmeas/scripts` would make `$HOME` the repo and trip the WORK guard. Both machines fetch the branch from the Mac repo (D-31) and check out the same SHA; the programs come from `~/bin` via `SCCACHE_BIN`, `SLICECACHE_BIN`, `MEASURE_BIN`.
3. **[Rule 2 - Correctness] googletest at one path on both machines (`GTEST_DIR`).** The root rule maps only the project root; googletest headers outside it would give other keys on B. Recorded in the report Limits as a not-measured case.
4. **[Rule 3] `time` package added** (`/usr/bin/time` was missing on both machines); B also got `cmake` and `ninja-build`. Packages added (Ubuntu archive): A `time`; B `time`, `cmake`, `cmake-data`, `ninja-build`, `libarchive13t64`, `libjsoncpp25`, `librhash0`, `libuv1t64`. `~/work/slicecache` of both machines is now detached at `2a5b15c`, and `~/bin/{slicecache,sccache,slicecache-measure}` were replaced (built at `58c2260`).
5. **[Rule 1 - Bug] Peer driver fixes.** `local p=$1 out=...$p` failed under `set -u` (1af6c95); the startup check stopped A's serving server before `unserve` could read `bytes_sent` (fad4000); `unserve` did not wait for the detached server to exit, so the first `peer abseil` stopped after the 3 peer runs (2a5b15c). The rest (B no cache, B local) ran with `PEER_RESUME=rest`; no build was repeated. A's `bytes_sent` (511,111,083) is from the log of the first run and equals the sum of B's three `bytes_received`.
6. **[Rule 1] Compiler field.** GCC's first `--version` line is `c++ (Ubuntu ...)`, so the plan's verify (`'gcc' in compiler`) did not match the rows taken before the fix. `compiler_id` now prefixes `GCC:` (the B no-cache and local rows have it); in the committed copies of the earlier rows, `GCC: ` was added to that field where `toolchain` shows `gcc-13` (stated in the report Method). The plan's verify then passes as written.
7. **Temp files:** the driver rows were kept under the job's temp folder (`DRIVER_WORK`), not `~/slicecache-measure`, by the task's temp-file rule; they were deleted at the end. The refused-name check used a neutral name, not another VM name.
8. **ccache:** this plan has no ccache arm; docs/cpp.md (base_dir plus `-ffile-prefix-map`, never `hash_dir = false`) needed no change here. The path swap P is removed and was not used.

## Known Stubs

None.

## Threat Flags

None. The group key was made per run, sent to the machines only through stdin into files of mode 0600, and deleted at the end. The first `peer abseil` run stopped before its key check, so the committed rows and report were checked for any 64-hex string (0 matches; commit SHAs are 40 hex).

## Self-Check: PASSED

- Files: scripts/measure/cmake-peer.sh, docs/measurements/cmake-front/abseil-linux.jsonl, abseil-peer.jsonl, clang2rust-linux.txt exist.
- Commits 58c2260, 1af6c95, fad4000, 2a5b15c, 19ead6c, 4c0299e, 19e5245 are on HEAD.
- Machines: no sccache or slicecache process left, `~/cmeas` deleted on both.
