---
phase: 09-ccache-storage-helper
plan: 06
subsystem: ccache-measurement
tags: [ccache, measurement, cmake, peer, cmeas]
status: complete
requires: [09-03, 09-04]
provides:
  - the ccache arm of cmake-front.sh (ccache-cold, ccache-warm, ccache-folder, ccache-peer)
  - the peer-ccache mode of cmake-peer.sh
  - abseil rows of the ccache arm on macOS and on two machines
  - the report section "ccache through slicecache"
affects: []
tech-stack:
  added: []
  patterns: [the real `slicecache setup --ccache` under env -i with HOME in WORK, then its env file is sourced]
key-files:
  created:
    - docs/measurements/cmake-front/abseil-ccache-macos.jsonl
    - docs/measurements/cmake-front/abseil-ccache-peer.jsonl
  modified:
    - scripts/measure/cmake-front.sh
    - scripts/measure/cmake-peer.sh
    - scripts/measure/cmake-report.py
    - docs/measurements/cmake-front.md
decisions:
  - "The ccache arm follows docs/cpp.md: base_dir = folder root plus -ffile-prefix-map, hash_dir at its default (true), not CCACHE_NOHASHDIR as the plan said"
  - "The step names ccache-cold/-warm/-folder now run the ccache arm with slicecache storage; the stock ccache single steps are ccache-ref-cold/-warm/-folder (ccache-ref is unchanged)"
  - "The configure of the ccache arm runs with CCACHE_DISABLE=1, so no helper or server starts before the server of the script"
metrics:
  duration: 50min
  completed: 2026-12-24
actuals:
  tokens: 17600
  tasks: 3
  commits: 5
plan_head_before: 590e9bc49c1ff5f1118ccdd8d69adaaf50a4c505
plan_head_after: 2751f758032f3af8db99131ecc64c3ab2171b819
requirements-completed: [CCH-05]
---

# Phase 9 Plan 06: ccache measurement Summary

With ccache as the CMake launcher and slicecache as its remote storage, abseil got all 439 compiles from the store in a git worktree on macOS, and machine B with an empty store got all 439 from machine A in each of 3 runs (169 MiB received for 1,022 MiB of entries, 0 bad chunks, 0 remote errors or timeouts).

## What was built

- **`cmake-front.sh`**: the ccache arm. Steps `ccache-cold`, `ccache-warm`, `ccache-folder` and `ccache-peer`.
  - Each step runs the real `slicecache setup --ccache` under `env -i` with `HOME`, `CARGO_HOME` and `TMPDIR` in WORK, and the config and store of WORK. It checks that the env file names the WORK store, then sources it (the three ccache lines).
  - The step sets `CCACHE_DIR`, `CCACHE_CONFIGPATH` (an empty file) and `XDG_STATE_HOME` (the log of the helper) in WORK, and `CCACHE_BASEDIR` = the root of the folder that is built.
  - It requires the helper next to `slicecache`, and ccache 4.13 or later (`CCACHE_BIN` or PATH).
  - It appends `socket` and `max_store_bytes` (and `mdns = false` when the peer block did not set `mdns`) to the WORK config. A server that the helper starts gets the same settings.
  - The script starts the server before each build and waits until the store answers. After each row, it stops the helpers and then the server. The EXIT trap also stops the helpers.
  - Rows have `kind` = `ccache-helper` and the counters `remote_storage_*`, the direct and preprocessed hits, the misses and `local_storage_write`, plus the slicecache stats and the effective `ccache -p` settings.
  - A row is invalid when it has a remote error or timeout, when ccache wrote to local storage, or when the server or the helper URL names a store outside WORK.
- **`cmake-peer.sh peer-ccache PROJECT`**:
  - Each machine downloads the pinned ccache 4.14.4 musl-static file into `~/cmeas/ccache` and checks its SHA-256 before it unpacks it.
  - A runs `ccache-cold serve`. B runs `ccache-peer` 3 times. Then A stops serving.
  - `provision` also copies the helper. `cleanup` also checks that no helper is left.
- **`cmake-report.py`**: a table of ccache's remote counters per build. The store table is shown only when there are cache-arm rows, and the peer table shows the bytes for the ccache arm too.
- **`docs/measurements/cmake-front.md`**: the section "ccache through slicecache". It has the macOS table, the two-machine table, a comparison with the sccache path, the settings, the limits, the commands in Method, and a pointer from "What this says for Phase 9".

## Results (abseil, 4 jobs, nice 15, shared Mac)

| | ccache through slicecache | sccache path |
|---|---|---|
| Worktree, macOS: hits of 439 | 439 (878 remote read hits) | 439 |
| Warm, macOS: CPU (s) | 126 to 136 | 335 to 356 (08-01, not with 4 jobs) |
| Peer, B: hits of 439, 3 runs | 439, 439, 439 | 439, 439, 439 |
| Peer, B: received / entry bytes | 0.165 | 0.161 |
| Peer, B: CPU (s) | 108 to 113 | 202 to 220 |
| Cold, Linux A: CPU (s) | 1,706 | 1,730 |

The Mac load average was 12 to 20 during the macOS builds and 17 to 19 during the peer builds. All builds ran with 4 jobs at nice 15. The times are relative.

## Verification

- Tiny self-test (`ccache-cold ccache-warm ccache-folder`): every row is valid, and the folder row has 6 remote read hits. Setup wrote only below `WORK/ccache-home`. No helper or server was left.
- Tiny peer preflight (`peer-ccache tiny`): B got 6 remote read hits in each of 3 runs, `bytes_received` was above 0, and `bad_chunks` was 0.
- The plan's Task 2 check passes on the committed rows. It ran against this worktree, with the row step names `ccache-folder` and `ccache-peer`.
- The plan's Task 3 check passes: `grep -c remote_storage_read_hit docs/measurements/cmake-front.md` = 1, and the renderer reads the new rows.
- No `/Users/` or `/home/` path is in the committed rows. After `cmake-peer.sh cleanup`, the two machines are clean (no sccache, no helper). The Mac has no helper or server of this worktree left.

## Deviations from Plan

### Auto-fixed Issues

**1. [Owner decision / docs/cpp.md] No `CCACHE_NOHASHDIR`**
- **Issue:** the plan sets `CCACHE_NOHASHDIR=1` (hash_dir = false), which is the old advice. The owner's rule and docs/cpp.md say: use `base_dir` plus `-ffile-prefix-map`, and never `hash_dir = false`.
- **Fix:** the arm uses `CCACHE_BASEDIR` = the folder root and the `ccache_flags` prefix map of the reference arm. `hash_dir` stays true. The report names these settings.
- **Commit:** 180503d

**2. [Rule 3 - Blocking] Step names were taken**
- **Issue:** `ccache-cold`, `ccache-warm` and `ccache-folder` already ran the stock ccache arm of 08-02.
- **Fix:** these names now run the new arm, as the plan says. The stock single steps are now `ccache-ref-cold`, `ccache-ref-warm` and `ccache-ref-folder`, and `ccache-ref` is unchanged. Both arms use separate build folders, a separate ccache folder, a separate config file and a separate done file. `ccache_setup` unsets the variables of the new arm.
- **Commit:** 180503d

**3. [Rule 2 - Isolation] The helper log, the configure and the ccache path**
- **Issue:** the helper inherits the real HOME of the build, so its log would go to `~/.local/state`. CMake's compiler checks go through the launcher, and could start a helper and a server before the server of the script. The isolation loop removes `CCACHE_BIN` before the arm reads it.
- **Fix:** `XDG_STATE_HOME` in WORK. The configure runs with `CCACHE_DISABLE=1`. `CCACHE_BIN` is read before the loop.
- **Commit:** 180503d

**4. [Rule 1 - Verify commands] The plan's verify commands**
- **Issue:** the verify commands `cd` into another worktree (`wf_9c2fc6df-ca5-2`), build without the load limits, and look for row steps that did not exist.
- **Fix:** the checks ran in this worktree, with `-j 4` and nice 15. The row steps are `ccache-cold`, `ccache-warm`, `ccache-folder` and `ccache-peer`, so the checks pass unchanged on those names.

### Not done (time rule of the owner)

- No abseil run of stock ccache (`ccache-ref`). Plan 08-02 measured stock ccache on clang2rust only, so the report says that there is no abseil stock ccache row to compare. The sccache path is the comparison for abseil.
- No `nocache` or `local` rows in the ccache peer mode. The plan names only A's fill and B's 3 runs. Each build ran once.

## Findings

- **The hwaes test fails with ccache on macOS:** 358 of 359 abseil tests passed after the warm and worktree builds on macOS. `absl_random_internal_randen_hwaes_test` failed. This comes from ccache, not from the store.
  - Abseil compiles `randen_hwaes.cc` with `-Xarch_x86_64 -maes`.
  - A compile of that one file through stock ccache 4.14.3, with local storage only, gives an object with no `aesenc` instruction. With no ccache, the object has one.
  - On Linux (GCC, no `-Xarch_*` flags), 359 of 359 tests passed after the third peer run.
  - The report says this.
  - Upstream issue (filed later): https://github.com/ccache/ccache/issues/1896 ("-Xarch_x86_64 option is dropped when no -arch is given").
- **The helper's owner socket is outside WORK:** it is at `/tmp/slicecache-<uid>/<hash>.crsh`, named by a hash of the store path. Every store owner puts its socket there; it holds no data. The report names it as a limit.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: scripts/measure/cmake-front.sh (contains `ccache-folder`, `setup --ccache`)
- FOUND: scripts/measure/cmake-peer.sh (contains `ccache-cold`)
- FOUND: docs/measurements/cmake-front/abseil-ccache-macos.jsonl
- FOUND: docs/measurements/cmake-front/abseil-ccache-peer.jsonl
- FOUND: docs/measurements/cmake-front.md (contains `remote_storage_read_hit`)
- FOUND commits: 180503d, 560358d, 03925a7, 4a69abd, 2751f75
