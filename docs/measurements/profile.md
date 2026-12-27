# Profile: where slicecache spends time

This report shows where slicecache spends time on a cache hit, a cache miss and a cold build. All builds run on one Mac. The method part below was written before any timed build ran. The result sections stay empty until the builds run.

## What this measures

- **MEAS-01.** For each build: the CPU of the server itself, the CPU of the client, the CPU of the compiler, and the wall time. Each hit and each miss is split into stages: key, lookup, read, write, sync and peer.
- **MEAS-02.** The abseil cold-build gap of the matrix: slicecache 1,790 s CPU against 1,492 s for stock sccache, and 563 s against 370 s wall ([c-cpp.md](matrix/c-cpp.md)). This report shows if the gap repeats or is noise, and names its most likely cause.
- **MEAS-03.** The clang2rust warm hit (about 1.23 s of server time for one entry of about 16 MiB), split into read, check, decode and write.
- **MEAS-04.** The Rust warm hit on SliceFS, split into dep-info runs, input hashing and store time.

This report does not change the speed of slicecache. The `fsync` cost on Linux is Phase 12.

## The four CPU numbers

| Number | Source |
|---|---|
| Compiler CPU | The CPU of the server with its children (`/usr/bin/time -p` around the server, user plus sys), minus the server's own CPU. The children of the server are the preprocessor runs, the compiler runs and the probe runs. |
| Server own CPU | `ps -o cputime= -p <server pid>` just before the server stops. This value has no children. |
| Client CPU | The sum of the `user` and `sys` lines of all files that [client-time.sh](../../scripts/measure/client-time.sh) writes in `CLIENT_TIMES_DIR`, one file for each client call. |
| Build other | The CPU of the build command (`/usr/bin/time -p` around `cmake --build` or `cargo build`), minus the client CPU. |
| Wall | The `real` line of the build command. |

`client-time.sh` runs one client call under `/usr/bin/time -p` and appends the times to `CLIENT_TIMES_DIR/c.<pid>`. Both arms of a pair use it, so both arms pay the same extra cost:

- In CMake, the compiler launcher is `client-time.sh;<sccache>`.
- In Cargo, `RUSTC_WRAPPER` is `client-time.sh`, with `CLIENT_TIME_PROG=<sccache>`.

## Stage records

- When `SLICECACHE_TIMINGS=<file>` is set, the daemon writes one JSON line for each get and each put. The fields are `v`, `op`, `outcome`, `ns`, `key`, `bytes`, `at_us`, `lookup_us`, `read_us`, `body_us`, `peer_us`, `write_us`, `sync_us` and `total_us`. When the writer queue is full, the daemon drops the record and counts it. The file then gets a line `{"v":1,"op":"dropped","count":N}`.
- The sccache server of the fork writes debug lines for the stages that the daemon does not see: `Extracted outputs in`, `dep-info run took`, `file-names run took`, `hashing <n> externs took` and `hashing <n> source files took`. The log filter is `sccache::compiler=debug,sccache::server=debug`. We do not use full `SCCACHE_LOG=trace`, because debug lines cost less and give the same stages for MEAS-04.
- The records and the log lines are joined by the sccache key.
- The Rust stages run at the same time (`try_join!`). Thus their sum can be more than the time of the hash key.
- Check (BLAKE3) and decode (zstd) inside a store read are not timed stages. They are shares of one `sample` profile of the server.

## When a row is valid

The function `load_rule` in [lib.sh](../../scripts/measure/lib.sh) is the one rule.

- A build uses at most 4 jobs, or at most 8 jobs at nice 15.
- Each row records the 1-minute load before and after its build, and their mean.
- The arms of a pair run in turn. When the mean loads of the two arms differ by more than `LOAD_PAIR_MAX` = 8, the pair is kept: each row gets the flag in `pair_flags`, and the report shows the loads next to the times (owner's decision of 2026-12-27; before it, such a row was not valid).
- A row with no other arm (a warm set) shows its load. It is not marked not valid because of its load.
- The record check of `profile-build` passes, and the build has no cache errors.

## The gate

The function `measure_gate MINUTES` in [lib.sh](../../scripts/measure/lib.sh) runs before each timed or heavy build. MINUTES is the expected duration of the build. The timed builds, the fill builds, the release builds and the build of stock sccache all call it.

- The gate refuses when another measurement runs. It does not count its own run: the top-most measurement script of its own process chain and all children of that script.
- The gate refuses when the interval from now to now + MINUTES overlaps 00:00 to 06:00 local time (`MEASURE_QUIET_HOURS`). The clang2rust night run uses the Mac at that time.
- When the 1-minute load is above `LOAD_START` = 24, the gate waits in steps of 60 s, at most `GATE_WAIT_MIN` = 30 minutes. Then the build starts at any load, and the row records the load. The load never makes the gate refuse.
- `MEASURE_NO_LOAD_WAIT=1` skips this wait. The owner decided on 2026-12-27 that the Mac is almost always busy, so each build starts at once at any load; `profile.sh` sets it by default. The quiet hours and the check for other measurements stay.
- When the gate refuses, the driver stops. It writes the reason and the UTC time to `gate-refused.txt` in its work folder, and it tells which steps ran. It runs no further step and does not retry. The owner decides on a new run.
- No build is repeated.

## Build budget

- The abseil cold check is one pair: slicecache, then stock sccache 0.21.0, at the same commit of abseil and one after the other. A `sample` profile of each server runs in the same time window of its build.
- The stock binary: an offline build (`cargo build --release --locked --offline`) of the crates.io package `sccache-0.21.0.crate` from the local cargo cache, with its own `Cargo.lock` and release profile, and strip off. The package names commit `3d067ceb` ("prepare 0.21.0") in its `.cargo_vcs_info.json`, and its `src` is the same as the `src` of that commit in the fork. Tag v0.21.0 is not in the fork clone, so the tag itself was not compared. `--version` prints `sccache 0.21.0`.
- One warm clang2rust hit set.
- One warm SliceFS Rust build.
- One tiny smoke run (a tiny CMake project and a two-crate Cargo workspace). It counts in the budget.
- The fill builds that the warm sets need run only after the owner chooses them.

## Decision rule for the abseil pair (MEAS-02)

This rule was written before the pair ran.

- G = (CPU of slicecache − CPU of stock sccache) / CPU of stock sccache. G for the wall time is calculated in the same way.
- When both rows are valid:
  - G of +10% or more means "the gap repeats".
  - G from −5% to +5% means "the gap was noise".
  - Any other G means "one pair cannot tell".
- When a row is not valid, or one arm did not run, the verdict is "one pair cannot tell".
- When the mean loads of the arms differ by more than 8 (`pair_flags`), the verdict uses the same G limits, and the report shows the flag and both loads next to it (owner's decision of 2026-12-27).
- "One pair cannot tell" is an accepted result. No extra build runs.
- In each case the report names the most likely cause from the profile. First it names the part with the largest share of the CPU difference: build other, client, server own or compiler. Then it names the stage sums and the `sample` regions that explain that part.

## Privacy of clang2rust

The public text holds only totals, ratios, times and the labels c1 to c4. The per-request records, the logs and the samples of clang2rust stay in the private folder of the work folder.

## The pair runs instrumented

- Both arms use the same sccache log filter, the same client wrapper and the same `sample` window.
- Only the slicecache arm writes stage records.
- The stock binary keeps the release profile of sccache 0.21.0 (`lto = true`, `codegen-units = 1`). Its symbols stay in the binary for `sample` (strip is off; strip does not change the machine code).
- The slicecache binary uses the release profile of this workspace (the Cargo defaults).
- This difference of profiles is one possible cause of a gap in the server's own CPU.

## Results: abseil cold pair

One pair ran on 2026-12-27 from 21:44 to 22:10 UTC (slicecache, then stock sccache 0.21.0; abseil `0421b82`; 4 jobs at nice 15; in each arm 439 compiles, 2 hits and 437 misses; rows in [profile/abseil.jsonl](profile/abseil.jsonl)).

| Arm | Wall (s) | CPU (s) | Build other (s) | Client (s) | Server own (s) | Compiler (s) | Load before / after | Mean load | Pair load difference | Valid |
|---|---|---|---|---|---|---|---|---|---|---|
| slicecache | 765.4 | 1,740.2 | 152.6 | 0.18 | 14.2 | 1,573.3 | 156.8 / 165.4 | 161.1 | 23.7 (flag) | yes |
| stock sccache 0.21.0 | 720.9 | 1,729.0 | 151.4 | 0.00 | 53.4 | 1,524.1 | 201.1 / 168.6 | 184.8 | 23.7 (flag) | yes |

- **Verdict: one pair cannot tell.** G for CPU is +0.7% (the band of "the gap was noise") and G for wall is +6.2% (between the bands); when the two G values are in different bands, this report gives "one pair cannot tell" (a reading fixed before the run), here with the load flag (mean loads 161.1 and 184.8, a difference of 23.7, more than 8).
- The CPU gap of the matrix (+20%) is not in this pair: of the +11.3 s that is left, the largest part is the compiler (+49.2 s, about 3% of the CPU of the child processes at different loads, which the profile cannot tie to slicecache code), and the server's own CPU goes the other way (−39.3 s).
- The server's own CPU is lower with slicecache (14.2 s against 53.4 s), because 84% of the busy samples of stock sccache are in `key` (its preprocessor cache mode hashes the headers), so the release profile of stock sccache (`lto = true`, `codegen-units = 1`) does not make slicecache slower here.
- For the wall time, the candidate is the cache write, which both servers complete before they send a result: summed over the 437 puts it takes 76.6 s with slicecache (71.8 s of it in `sync`, `File::sync_all` that waits in `fcntl`) against 0.5 s with stock sccache, and the `compile` stage sums are 2,598 s against 2,483 s (elapsed time over 4 parallel jobs, not CPU).
- 81% of the busy samples of slicecache (in `sync` and `index`) are waits in `fcntl` (the sync of the store and the commit of the redb index), not CPU.
- One pair on one Mac at loads of 157 to 201 (not a quiet machine) cannot separate these causes from the noise of the load.

## Results: clang2rust warm hits

Not measured yet.

## Results: Rust warm build of SliceFS

Not measured yet.
