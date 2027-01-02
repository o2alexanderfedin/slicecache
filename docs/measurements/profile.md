# Profile: where slicecache spends time

This report shows where slicecache spends time on a cache hit, a cache miss and a cold build. All builds run on one Mac. The method part below was written before any timed build ran. The result sections at the end were written after the builds of plans 11-06 and 11-07.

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
| Client CPU | The sum of the `user` and `sys` lines of all calls in the files that [client-time.sh](../../scripts/measure/client-time.sh) writes in `CLIENT_TIMES_DIR`. There is one file for each process id, and a file holds more than one call when a process id is used again (`client_files` and `client_calls` in the profile). |
| Build other | The CPU of the build command (`/usr/bin/time -p` around `cmake --build` or `cargo build`), minus the client CPU. |
| Wall | The `real` line of the build command. |

`client-time.sh` runs one client call under `/usr/bin/time -p` and appends the times to `CLIENT_TIMES_DIR/c.<pid>`. Both arms of a pair use it, so both arms pay the same extra cost:

- In CMake, the compiler launcher is `client-time.sh;<sccache>`.
- In Cargo, `RUSTC_WRAPPER` is `client-time.sh`, with `CLIENT_TIME_PROG=<sccache>`.

The client CPU is below the resolution of `/usr/bin/time -p`. It prints `user` and `sys` with 2 decimals (10 ms), and one call of the cache client uses a few milliseconds, so most calls show 0.00. The profile gives this step as `client_resolution_s` (0.01). The client CPU of a build can be off by up to 2 steps per call (8.8 s for 439 calls), and that CPU goes into "build other". So the client column of this report is not a measured difference between the arms.

## Stage records

- When `SLICECACHE_TIMINGS=<file>` is set, the daemon writes one JSON line for each get and each put. The fields are `v`, `op`, `outcome`, `ns`, `key`, `bytes`, `at_us`, `lookup_us`, `read_us`, `body_us`, `peer_us`, `write_us`, `sync_us` and `total_us`. When the writer queue is full, the daemon drops the record and counts it. The file then gets a line `{"v":1,"op":"dropped","count":N}`.
- The sccache server opens its store in the background. A get waits for the open, but all gets of one server start together wait at most 3 seconds; a put never waits. Parallel gets wait in the same 3 seconds, so a build loses at most that time. A get that the open does not reach in time is a miss: its line has `outcome` `miss`, `bytes` 0 and all stage times 0, and its `total_us` is its wait. A get that waits and then reaches the store has the line of the store, which does not count the wait. A put that comes before the store is open is not stored (a lost put): its line has `outcome` `error` and `bytes` 0. Thus each get and each put has one line, also on a busy machine that opens the store late, and the miss lines agree with the misses of the stats.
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

The function `measure_gate MINUTES` in [lib.sh](../../scripts/measure/lib.sh) runs just before each timed build of `cmake-front.sh` and `rust-matrix.sh`, in all modes and arms, and `profile.sh` runs it before each of its steps. MINUTES is the expected duration of the build (`EXPECT_MIN`, default 60). The fill builds are timed builds of these scripts, so they call it too. No script builds the release binaries or stock sccache, so these builds do not call it.

- The gate refuses when another measurement runs. It does not count its own run: the top-most measurement script of its own process chain and all children of that script.
- The gate refuses when the interval from now to now + MINUTES overlaps 00:00 to 06:00 local time (`MEASURE_QUIET_HOURS`). The clang2rust night run uses the Mac at that time.
- When the 1-minute load is above `LOAD_START` = 24, the gate waits in steps of 60 s, at most `GATE_WAIT_MIN` = 30 minutes. Then the build starts at any load, and the row records the load. The load never makes the gate refuse.
- `MEASURE_NO_LOAD_WAIT=1` skips this wait. The owner decided on 2026-12-27 that the Mac is almost always busy, so each build starts at once at any load; `profile.sh` sets it by default. The quiet hours and the check for other measurements stay.
- After each gated build, the script checks the clock again (`measure_overrun`). When the build ran into the quiet hours, because its expected minutes were too few, the script writes the reason to `gate-overrun.txt` in its work folder and starts no further build, and `profile.sh` stops.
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
| slicecache | 765.4 | 1,740.2 | 152.6 | 0.18 (below the resolution) | 14.2 | 1,573.3 | 156.8 / 165.4 | 161.1 | 23.7 (flag) | yes |
| stock sccache 0.21.0 | 720.9 | 1,729.0 | 151.4 | 0.00 (below the resolution) | 53.4 | 1,524.1 | 201.1 / 168.6 | 184.8 | 23.7 (flag) | yes |

- **Verdict: one pair cannot tell.** G for CPU is +0.7% (the band of "the gap was noise") and G for wall is +6.2% (between the bands); when the two G values are in different bands, this report gives "one pair cannot tell" (a reading fixed before the run), here with the load flag (mean loads 161.1 and 184.8, a difference of 23.7, more than 8).
- The owner confirmed on 2026-12-27 that this verdict stays "one pair cannot tell" and that the load-flag rule (commit a941014) stays.
- The CPU gap of the matrix (+20%) is not in this pair: of the +11.3 s that is left, the largest part is the compiler (+49.2 s, about 3% of the CPU of the child processes at different loads, which the profile cannot tie to slicecache code), and the server's own CPU goes the other way (−39.3 s).
- The server's own CPU is lower with slicecache (14.2 s against 53.4 s), because 84% of the busy samples of stock sccache are in `key` (its preprocessor cache mode hashes the headers), so the release profile of stock sccache (`lto = true`, `codegen-units = 1`) does not make slicecache slower here.
- For the wall time, the candidate is the cache write, which both servers complete before they send a result: summed over the 437 puts it takes 76.6 s with slicecache (71.8 s of it in `sync`, `File::sync_all` that waits in `fcntl`) against 0.5 s with stock sccache, and the `compile` stage sums are 2,598 s against 2,483 s (elapsed time over 4 parallel jobs, not CPU).
- The sample split counts waits in `fcntl` as idle, not busy. In the slicecache sample, 2,245 samples wait in `fcntl` (the sync of the store and the commit of the redb index); before this rule they were 81% of the busy samples. The 514 busy samples that are left are: `other` 37.7%, `key` 27.8%, `sync` 20.0%, `store_write` 12.3% and `index` 2.1%. The shares of stock sccache do not change (2,928 busy samples, `key` 84%).
- One pair on one Mac at loads of 157 to 201 (not a quiet machine) cannot separate these causes from the noise of the load.

## Results: clang2rust warm hits

One hit set ran on 2026-12-28 from 00:36 to 00:38 UTC (commit c1 of clang2rust, with the tests; 4 jobs at nice 15; rows in [profile/clang2rust.jsonl](profile/clang2rust.jsonl)).

- **The set.** K = 64 outputs of the default build, taken at equal steps from the sorted list, with the owner's choice "sampled-fill". The fill built these 64 outputs into an empty store. In CMake with Ninja an object waits for the libraries that its target links, so the fill compiled 411 files (411 misses and 411 puts in 2 h, at load 148 to 262), not 64. The fill row is not a timed result. It keeps n = 64 and is not valid ("hits + misses != N - not_cached"), because the harness then set n to K.
- **The gate time of the fill.** The gate got 20 minutes for the fill (the time of 64 compiles), but the fill ran 7,179 s (about 120 minutes) for 411 compiles. It ran from 14:36 to 16:36 local time, so it did not touch the quiet hours. The harness is fixed for later runs: `cmake-front.sh hits-fill` counts the cache compiles that `ninja -t commands` lists for the K outputs, uses that count as n of the row, and gives the gate the minutes scaled to that count.
- **The hit set.** 64 hits and 0 misses. The row and its profile are valid. Wall 80.3 s, at load 303.6 before and 322.0 after (mean 312.8).
- **Entry size.** The mean entry of the set is 16.6 MB, and the 90th percentile is 36.6 MB. The mean of the full build is 16.5 MB.
- **Server time per hit.** 1.65 s (105.3 s for 64 hits): 1.45 s is in the children of the server, and 0.195 s is the CPU of the server itself. On a hit, the children are the preprocessor runs for the key. The matrix value is 1.23 s, from another run at 8 jobs.

Table 1. Timed stages, mean per hit (elapsed time, from the stage records and the server log):

| Stage | Source | Mean (ms) | 90th percentile (ms) |
|---|---|---|---|
| Key | `generate_hash_key`, with the preprocessor run | 2,715.8 | 3,928.0 |
| Lookup | `lookup_us` | 0.02 | 0.03 |
| Read pass 1 | `read_us`: the store reads all of the entry one time before the answer, so that a fault is a miss | 76.0 | 181.8 |
| Read pass 2 | `body_us`: the store reads the entry again, one window at a time, while it sends the answer | 63.2 | 165.2 |
| Unpack in sccache | `other`: the "Cache hit" time of sccache minus the get time of the daemon | not measured | not measured |
| Output write | `extract`: sccache writes the object files of the hit | 13.5 | 32.1 |

"Unpack in sccache" is not measured. The fork writes the "Cache hit in" time in whole milliseconds (cut), and the get time of the daemon is in microseconds. Their difference was 0 for most hits, and the earlier value (0.01 ms mean, 0.0 ms at the 90th percentile) came from the cut, not from the work. `profile-build` now leaves this stage out when the hit time has whole milliseconds, and counts these hits in `other_below_resolution` (64 here).

Table 2. Sampled shares of the CPU of the server (one `sample` of the server, 15 s from 2 s after the start; 2,372 busy samples). These are shares of a sampling profile, not timed stages. A share times the read time gives only an estimate.

| Part | Samples | Share of the store read region | Share of all busy samples |
|---|---|---|---|
| Store read region (all) | 1,756 | 100% | 74.0% |
| Decode (zstd) | 684 | 39.0% | 28.8% |
| Check (BLAKE3) | 356 | 20.3% | 15.0% |
| IO (`read`, `pread`) | 203 | 11.6% | 8.6% |
| Copy (`memcpy`, `memmove`) | 86 | 4.9% | 3.6% |
| Other code in the store read (with 31 samples of allocation) | 427 | 24.3% | 18.0% |

The other regions of the sample are `other` 10.4% (code outside the named regions, of which 80 samples are copies), `key` 10.0% (the key work inside the server), `extract` 5.5% (the output write) and `sync` 0.0% (1 sample). The split counts lock waits (`__psynch_mutexwait`) and waits in `fcntl` as idle: here 57 lock waits (in the store read) and 47 `fcntl` waits (in `other`, in `File::sync_all` under the shared folder of the store, not in a put). Before this rule they were 4% of the busy samples (2,476).

Store write of the fill (411 puts, mean entry 24.9 MB, from the stage records of the fill row). This is the store side of a write, not the output write of a hit:

| Per put | Mean (ms) | Median (ms) | 90th percentile (ms) |
|---|---|---|---|
| Store write (`write_us`) | 128.8 | 164.3 | 210.6 |
| Sync (`sync_us`) | 799.8 | 182.8 | 1,851.9 |

- The largest part of the server time of a hit is the preprocessor run for the key: 1.45 s of the 1.65 s per hit is the CPU of its child processes.
- The server itself uses 0.195 s of CPU per hit, and 74% of its busy samples are in the store read.
- In the store read, decode (zstd) is the largest part (39%), then check (BLAKE3, 20%), and then IO (12%); copies are small (5%).
- The store reads each entry two times (read pass 1 and 2), 139 ms per hit together (elapsed, at load 313), and the output write takes 14 ms.
- So a faster read path can save at most about 0.15 s of the 1.65 s; the key is the large part.

## Results: Rust warm build of SliceFS

One warm build ran on 2026-12-28 from 01:00 to 01:02 UTC (SliceFS `v2.8.2`, commit `94e990e0`; `cargo build --locked --workspace --all-targets`, no tests; Rust 1.100.1; 4 jobs at nice 15; rows in [profile/slicefs.jsonl](profile/slicefs.jsonl)). The fill was one cold build just before it (00:39 to 00:59 UTC, 494 misses, wall 1,231 s, at load 358.6 before and 198.2 after). The cold row is kept as a cold profile.

- **Hits.** 494 hits and 0 misses (25 calls not cacheable). The row and its profile are valid. Wall 123.3 s, at load 198.7 before and 270.6 after (mean 234.7). The server log also has 2 compile probes of build scripts (`proc-macro2` and `thiserror`, which test a compiler feature) that failed; sccache counts them as failed compiles, not as misses, and the store does not keep them.
- **Fewer entries than the matrix.** The matrix warm row has 565 hits from 597 calls; here there are 494 hits from 526 calls, with almost the same entry bytes (3,842 MB against 3,845 MB). The 71 calls that are missing are most likely the C compiles of the `cc` crate: `cc` sends C compiles through `RUSTC_WRAPPER` only when the file name of the wrapper is `sccache` (`cc` 1.2.58, `VALID_WRAPPERS`), and in profile mode the wrapper is `client-time.sh`. So in this run the C files of the build scripts compiled with no cache, and the matrix mean per hit also holds 71 small C hits.
- **Server time per hit.** 0.49 s (240.9 s for 494 hits): 0.27 s is in the children of the server, and 0.22 s is the CPU of the server itself. The matrix value is 0.33 s, at a load of about 30 and with the 71 C hits, so the two values are not the same measure.
- **Compiler CPU of the warm build.** 132.1 s, the CPU of the children of the server. It holds the dep-info and file-names rustc runs of the hits, and also the rustc runs of the 25 calls that sccache does not cache (13 of them compile proc-macro crates) and of the 2 probes. The rows do not split this CPU by kind.
- **Dep-info reused.** 0 of 494 hits.

Mean per hit (elapsed time, from the server log and the stage records):

| Stage | Source | n | Mean (ms) | 90th percentile (ms) |
|---|---|---|---|---|
| Dep-info run | rustc `--emit=dep-info` | 492 | 268.4 | 461.4 |
| File-names run | rustc `--print file-names` | 489 | 91.6 | 126.5 |
| Extern hashing | the hashes of the extern crates | 483 | 34.3 | 88.1 |
| Source hashing | the hashes of the source files | 492 | 0.7 | 1.0 |
| `generate_hash_key` in total | the key | 492 | 273.1 | 464.0 |
| Lookup | `lookup_us` | 482 | 0.03 | 0.03 |
| Read, both passes | `read_us` + `body_us` of each record | 494 | 60.1 | 141.4 |
| Unpack in sccache | `other` | 0 | not measured | not measured |
| Output write | `extract`: sccache writes the outputs of the hit | 493 | 8.6 | 15.7 |

"Unpack in sccache" is not measured, for the same cause as in the clang2rust table: the hit time has whole milliseconds. The earlier value (3.2 ms mean, 4.2 ms at the 90th percentile, 482 hits) had a cut of up to 1 ms in each hit.

The sampled shares of the server itself (one `sample`, 30 s from 10 s after the start; shares of a sampling profile, not timed stages) are: store read 38.3%, `key` 31.7%, `other` 21.2%, `extract` 8.7% and `index` 0.1% of 2,101 busy samples. The split counts 863 lock waits (`__psynch_mutexwait`) and 77 samples in `fcntl` (76 of them in `File::sync_all`) as idle; before this rule they were busy samples, almost all in `other` (then 45% of 3,041 busy samples). 281 samples in `other` and `key` start the rustc runs (`posix_spawn`).

- The largest part of a Rust hit is the dep-info rustc run: 268 ms of the 273 ms of the key.
- The Rust stages of the key run at the same time (`try_join!`), so the dep-info run, the file-names run and the extern hashing (268, 92 and 34 ms) do not add up to the key time; the key waits for the longest stage.
- The store time is small next to the key: the two read passes take 60 ms per hit, and the output write takes 9 ms.
- The children of the server (the rustc runs that it starts) use 0.27 s of the 0.49 s of server time per hit.
- At this load (mean 234.7) the key takes 273 ms per hit, and the research value of about 80 ms in `generate_hash_key` comes from another run at another load, so this run does not show if the time of the key changed.

## Known limit of these runs

In profile mode the `cc` crate does not send C compiles through the wrapper, because the file name of the wrapper is `client-time.sh`, not `sccache`. This is the most likely cause of 494 hits in the SliceFS warm build against 565 in the matrix, and the time per hit in this report is not the same measure as the time per hit in the matrix.

The harness is fixed for later runs: `rust-matrix.sh` now uses a link named `sccache` to `client-time.sh` (`RAW/bin/sccache`) as `RUSTC_WRAPPER`. The SliceFS build was not run again, so the numbers above keep this limit.

## Rules for Phase 15

These rules were written before the first timed build of Phase 15.

### Bands and G

- G is the same as in MEAS-02: (slicecache − reference arm) / reference arm, for the CPU and for the wall time.
- G of +10% or more: "the gap repeats".
- G from −5% to +5%: "the gap was noise".
- G below −5%: "no gap" (slicecache used less). For COLD-01 (orchestrator decision of 2026-12-30) and for COLD-02 (the same reason: both ask only if slicecache is slower), it counts with the noise band and starts no further pair.
- Any other G: "cannot tell".

### Stop rule (COLD-01 and COLD-02)

- Pair 1 runs with slicecache first.
- If pair 1 does not decide, pair 2 runs with the reference arm first. The verdict uses the mean of the per-pair G values.
- If pair 2 does not decide, pair 3 runs with slicecache first. The verdict uses the median of the per-pair G values.
- Never more than 3 pairs. After pair 3, "cannot tell" is an accepted result.
- A pair counts toward the 3 also when it is incomplete or has a row that is not valid. Such a pair is not used for the mean and the median.
- COLD-01 is decided when the CPU G and the wall G are in the same decisive class: both "the gap repeats", or both in the noise band or "no gap".
- COLD-02 is decided by the wall G alone, because the gap of the requirement is wall time. Its CPU G adds the CPU of the ccache storage helper to the slicecache arm, and the report shows it.
- The load flag of a pair (the mean loads differ by more than 8) stays as in MEAS-02.
- `pair_verdict` in [lib.sh](../../scripts/measure/lib.sh) is this rule. `profile.sh` (modes `cold-ccache` and `cold-abseil`) runs only the pair that `pair_verdict` names, in the order that it names, and refuses when it says stop.

### RUST-02

- One pair of SliceFS `v2.8.2`: no cache first, then slicecache cold (`profile.sh cold-rust`). No second pair.
- Both arms use the same wrapper link named `sccache` to `client-time.sh`.
- The "+26% CPU on 41 small crates" of the requirement came from a generated workspace that no longer exists (.planning/research/ARCHITECTURE.md, section 3.6). So this phase measures SliceFS, as the phase context decides.
- The CPU of the overhead comes from subtraction only: (total CPU of slicecache cold) − (total CPU of no cache). It is split into the server own CPU, the extra rustc CPU, the client CPU and build other. The extra rustc CPU is the compiler CPU of the cold arm minus the client CPU of the no-cache arm (there, the client CPU is the rustc CPU).
- The extra rustc CPU is split between the dep-info runs and the file-names runs in proportion to their elapsed sums. This split is an estimate.
- The server own CPU is split by the `sample` regions.

### Stage rule

- It applies to RUST-02 always, and to COLD-01 and COLD-02 only when the gap remains.
- The rule rates only what slicecache adds over the reference arm.
- A stage shows a cause when its added estimated CPU is at least 2% of the CPU of the slicecache row, or when its added elapsed sum divided by the 4 jobs is at least 5% of the wall time of that row.
- What slicecache adds, for a stage that only the slicecache arm has: its whole value. These stages are the put records (write, sync and put total), the CPU of the ccache storage helper, and in RUST-02 (against no cache) the dep-info run, the file-names run, extern hashing, source hashing, cache write and the server own CPU by `sample` region.
- What slicecache adds, for a stage that both arms log: slicecache minus the reference arm. In COLD-01 these stages are key, compile, cache write, extract, and the server own CPU by `sample` region.
- In RUST-02 the `compile` and `key` stages are shown and not rated. The compile runs in both arms (its extra CPU is in the extra rustc CPU), and the key only wraps its parallel stages.
- A stage with no CPU estimate is rated by the wall limit only.
- A stage below both limits is reported and not changed.
- A dep-info run that shows a cause is reported only. Stock sccache does the same run, and the only known fix, a persisted memo, is RUST-03 (deferred).
- A stage that shows a cause, and that a change in this project can reach, becomes a gap for a gap-closure plan of Phase 15, with its numbers. That plan measures again after its fix.

### RUST-01

- No digest cache is built.
- The report gives the MEAS-04 numbers: the key waits for the longest of its parallel stages, the dep-info run, so a digest cache gives about zero wall gain. Extern hashing is about 4.8% of the CPU of the warm build.
- The new cold row is checked one time: if the BLAKE3 samples (`check`) of the `key` region, times the server own CPU, are 2% or more of the cold CPU, the report says "revisit" and the phase gets a gap. The phase builds no cache.

### Lazy check

- Lazy durability is the default, and the rows do not record the mode.
- The report shows, next to each slicecache row, the median put sync (`profile.stages.all.sync.p50_ms`). Below 1 ms means a lazy put (Phase 12: 0.183 ms lazy against 165.9 ms immediate).

### Build budget of Phase 15

- One release build of slicecache 0.7.0 and one offline build of stock sccache 0.21.0 with symbols. These builds are not timed.
- One pair smoke run on tiny projects. It is a test of the harness, not a measurement, and its rows stay in the work folder.
- SQLite ccache cold pairs: 1 to 3, by the stop rule.
- One SliceFS pair.
- abseil cold pairs: 1 to 3, by the stop rule.
- No other build.
- Each timed build runs behind `measure_gate EXPECT_MIN --no-wait`, with 4 jobs at nice 15, at any load (the arms in turn, the load recorded).
- No timed build runs from 00:00 to 06:00 local time.
- Each timed build runs in its own sandbox, never with the owner's slicecache, store, config or port 4226.

### Gap closure of RUST-02

These rules were written after the first SliceFS pair and before the gap-closure pair and the edit loop.

- Likely cause, found by the verification (J below is the test): the sccache server gave each rustc compile that it started its own pool of one token per CPU (32 on this Mac). So `cargo -j 4` did not limit the cold arm: it used 5.6 CPU s per wall s, against 3.8 with no cache.
- The fix: the fork commit of plan 15-07, which the `third_party/sccache` pointer names at BIN_COMMIT, gives each such rustc a jobserver of its own with no free token. The -j of cargo caps how many compiles run at the same time.
- The risk of the fix is wall time. A crate that compiles alone no longer uses free jobs of the build for code generation (plain `cargo -j 4` lets it use up to 4). This shows at the end of a cold build, and more in the rebuild of one large crate after an edit. Keeping to -j is the intended behaviour.
- The fix does not change the compiles that the client runs itself (not cached, for example proc macros). Their CPU is in the client CPU, and J does not count it.
- Budget, one item each:
  - One more release build that is not timed. Its BIN_COMMIT is a slicecache commit that contains the new submodule pointer.
  - One `profile.sh pair-smoke` run on tiny projects before the pair, with the new edit steps. It is a test of the harness, not a measurement, and its rows stay in the work folder.
  - One more SliceFS pair of the same shape as the first: `v2.8.2`, no cache first, then slicecache cold, 4 jobs at nice 15, behind `measure_gate`, never from 00:00 to 06:00 local time, at any load with the load recorded, in its own sandbox. Command: `profile.sh cold-rust` with `PROFILE_ROOT=$HOME/slicecache-measure/profile-15b` and `COLD_RUST_ROWS=slicefs-15b.jsonl`. The rows go to [profile/slicefs-15b.jsonl](profile/slicefs-15b.jsonl).
  - The edit loop below.
  - No other build. slicefs-15.jsonl stays as it is.
- The bands, the splits and the stage rule above apply to the new row without change.
- Condition 1, jobserver check: J = (compiler CPU − elapsed sum of the dep-info runs − elapsed sum of the file-names runs) / wall, of the slicecache row, is at most 4.2 (4 jobs plus 5%). The fields are `profile.cpu.compiler_s`, `profile.stages.all.dep_info.sum_s`, `profile.stages.all.file_names.sum_s` and `wall`. The first pair had J = 4.76 ((1,761.16 − 96.82 − 39.53) / 341.55). The report also gives the CPU s per wall s of both arms.
- Condition 2, stage rule: no stage other than the dep-info run shows a cause.
  - If the extra rustc CPU (the compiler CPU of the cold row minus the client CPU of the no-cache row) is 0 or below, the dep-info and file-names runs have no CPU estimate. The wall limit alone rates them. The report also gives the elapsed sum of each as a share of the cold CPU (a note, not a rating).
  - The dep-info run stays reported only: stock sccache does the same run, and a persisted memo is RUST-03 (deferred).
- Condition 3, wall rule on the rest (orchestrator decision of 2026-12-31). The wall rule catches the wall cost of the one-job design; condition 2 already rates the stages that only slicecache has. So the report splits the wall difference (slicecache wall − no-cache wall) into two parts:
  - The explained part E = (elapsed sum of `key` + elapsed sum of `cache_write`) / 4. The key wraps the dep-info run, the file-names run and the hashing, which run at the same time.
  - The rest. G wall rest = (slicecache wall − no-cache wall − E) / no-cache wall must be at most +5% (the noise band or better).
  - In the first row, E was (109.54 + 31.97) / 4 = 35.4 s, 8.3% of the no-cache wall. The dep-info run alone was 96.82 / 4 = 24.2 s, 5.7%.
  - The report gives first the raw G wall of the pair (from `pair_verdict`), then G wall rest, E in seconds and as a share of the no-cache wall, and both mean loads. The load flag stays report-only (owner's decision of 2026-12-27).
- RUST-02 is met only when conditions 1, 2 and 3 all hold. Else RUST-02 stays Pending, and the report names each failed condition as a remaining gap:
  - Condition 1: the jobserver fix did not hold.
  - Condition 2: each stage that shows a cause, with its numbers. This gap closure makes no fix.
  - Condition 3: G wall rest is the wall cost of the one-job rule, and the report names the fallback design below.
- Fallback design (named, not built): give each rustc of the server a share of the jobserver of cargo, so that it gets free jobs of the build as it does with no cache. The client and the server of slicecache always talk over a Unix socket (`/tmp/slicecache-<uid>/<hash>.sock`; SCCACHE_SERVER_UDS is always set). So two ways are open:
  - (a) SCM_RIGHTS: the client sends the jobserver descriptors of cargo (from `CARGO_MAKEFLAGS --jobserver-auth=R,W`) to the server with the compile request. The server gives them to that rustc and closes them when the compile ends.
  - (b) A token proxy: before it sends the compile, the client takes up to k free tokens of the jobserver of cargo without a block, and sends k. The server gives that rustc a private pool of k tokens. The client writes the k tokens back after the answer.
  - Check before either is planned: for (a), a server that reads the request without `recvmsg` must drop the descriptors safely. For (b), the jobserver crate cannot take a token without a block from inherited pipe descriptors (`try_acquire` returns Unsupported); tokens that the client holds but rustc does not use are lost to the other jobs of cargo for that compile; and a client that is killed loses its k tokens.
- Edit loop (reported, not rated): after the pair, `profile.sh edit-rust` with the same PROFILE_ROOT and COLD_RUST_ROWS.
  - Step 1, slicecache: one fixed comment line is appended to the source file of the largest workspace member (the most bytes of `.rs` under its src folder). Then a rebuild runs in the target folder and store of the cold arm.
  - Step 2, no cache: a full base build of the same tag (row `nocache-base`, a setup row), then the same edit and a rebuild.
  - One run each, behind `measure_gate`, 4 jobs at nice 15, never from 00:00 to 06:00. The rows go to [profile/slicefs-15b-edit.jsonl](profile/slicefs-15b-edit.jsonl).
  - The report gives, next to the pair: the wall, the CPU, the compiled units and (slicecache row) the hits and misses of both rebuilds, G wall and G cpu of the edit loop, and both loads.
  - The edit loop needs one more full no-cache build (the `nocache-base` setup row). It does not change the RUST-02 result.

### Gap closure round 2 of RUST-02

These rules were written after the pair of [profile/slicefs-15b.jsonl](profile/slicefs-15b.jsonl) and before any pair of round 2.

- What changed: the fork commit of plan 15-11, which the `third_party/sccache` pointer names at the BIN_COMMIT of profile-15c. The sccache client sends the jobserver descriptors of cargo with the compile request (SCM_RIGHTS over the Unix socket), and the server gives them to that rustc. So the rustc uses the free jobs of the build. With no descriptors, the rustc gets one job, as after plan 15-07. All rustc runs of a build share the pool of cargo, so J must stay at or below 4.2.
- Budget, one item each:
  - One untimed release build (plan 15-12, `$HOME/slicecache-measure/profile-15c`).
  - One `profile.sh pair-smoke` run before pair 1. It is a test of the harness, and its rows stay in the work folder.
  - 1 to 3 SliceFS pairs, by the stop rule of condition 3 below.
  - One edit loop, right after pair 1.
  - No other build.
- Pair command: `profile.sh cold-rust` with `PROFILE_ROOT=$HOME/slicecache-measure/profile-15c`, `COLD_RUST_ROWS=slicefs-15c.jsonl`, `COLD_RUST_STOP=rest`, `EXPECT_SLICEFS_NOCACHE=20`, `EXPECT_SLICEFS_COLD=30`, `SAMPLE_AT=60` and `SAMPLE_SECS=200`. The rows go to [profile/slicefs-15c.jsonl](profile/slicefs-15c.jsonl).
- The shape is the same as before: SliceFS `v2.8.2`, `cargo build --locked --workspace --all-targets`, 4 jobs at nice 15, behind `measure_gate`, never from 00:00 to 06:00 local time (timed and untimed builds), at any load with the load recorded, in its own sandbox, never with the owner's slicecache or port 4226. slicefs-15.jsonl and the slicefs-15b files stay as they are.
- Server sample: each cold arm samples the server from 60 s after the start, for 200 s, at 1 ms.
  - This is the smallest window that gives 4,000 busy samples with a margin of two at the lowest rate seen (1,235 busy samples in 30 s in slicefs-15b.jsonl, about 41 per second).
  - `sample` suspends the server at each interval, and only the slicecache arm has a server. So the sample can only make the slicecache wall longer: it biases condition 3 against slicecache, never toward a false pass.
  - The window ends at 260 s, before the end of the shortest cold arm so far (341.55 s).
  - The report gives the busy count of each sample.
- Thin sample: a sample with fewer than 4,000 busy samples does not rate the server regions of its pair. The report gives them as "not rated, thin sample". No step runs again. If no pair has 4,000 busy samples, the server regions are not rated and condition 2 does not hold.
- The bands, the splits and the stage rule of "Rules for Phase 15" apply without change, except for the points below.
- Condition 1: J (the formula of "Gap closure of RUST-02") is at most 4.2 in each usable pair.
- Condition 2: the stage rule rates the combined values of the usable pairs (pair 1 alone, the mean of 2, or the median of 3). It rates the server regions only from pairs with at least 4,000 busy samples. Condition 2 holds when no rated stage other than the dep-info run shows a cause.
  - Reported only, as SliceFS store work: cache write, put write, put sync, and the server regions `store_write`, `sync` and `index`. These are the put of SliceFS. In slicefs-15b.jsonl, 327 of the 524 samples of `store_write` were zstd frames (the sampler counts each `ZSTD_`, `HUF_` and `FSE_` frame as `decode`, compression included). The owner makes the store faster upstream in SliceFS, and no slicecache fix is planned.
  - The report gives their numbers and says for each one whether it passes the limits of the stage rule.
  - If `store_write` or cache write passes the limits, the report names the one lever on the slicecache side: the zstd level that slicecache gives to SliceFS (`zstd_level` in `SliceStore::open`, crates/slicecache-store-slicefs/src/lib.rs, lines 138 to 141). This round makes no change to it.
  - The dep-info run stays reported only (RUST-03, deferred).
  - The rating when the extra rustc CPU is 0 or below stays as in "Gap closure of RUST-02".
- Condition 3: G wall rest of each pair, as in "Gap closure of RUST-02" (E = (elapsed sum of `key` + elapsed sum of `cache_write`) / 4).
  - Stop rule (`pair_verdict ROWS cold-rust-rest` in [lib.sh](../../scripts/measure/lib.sh)): pair 1 with no cache first (ba), pair 2 with slicecache first (ab), pair 3 with no cache first (ba).
  - The usable pairs are combined: one pair as it is, the mean of 2, or the median of 3.
  - A combined G wall rest of at most +5% (the noise band or "no gap"): condition 3 holds, stop.
  - +10% or more: condition 3 fails, stop.
  - Between: the next pair. After pair 3, a combined value above +5% and below +10% means that condition 3 does not hold ("cannot tell" is not a pass).
  - A pair with a row that is not valid, or with no `key` or `cache_write` sum, counts toward the 3 and is not used.
  - The report gives, for each pair, the raw G wall and G cpu (not used), E, the rest and both mean loads. The load flag stays report-only (owner's decision of 2026-12-27).
- Edit loop (reported, not rated): `profile.sh edit-rust` with the same PROFILE_ROOT and COLD_RUST_ROWS, right after pair 1 and before any pair 2.
  - Pair 1 ends with the slicecache cold arm, whose target folder and store the edit step uses. `edit-rust` needs exactly 2 rows, so it cannot run after pair 2.
  - If pair 1 is not complete, the edit loop does not run, and the report says so.
  - One run each, behind `measure_gate`. The rows go to [profile/slicefs-15c-edit.jsonl](profile/slicefs-15c-edit.jsonl).
  - The report compares it with [profile/slicefs-15b-edit.jsonl](profile/slicefs-15b-edit.jsonl).
- RUST-02 is met only when conditions 1, 2 and 3 all hold. Then the report says that the one-job rule of plan 15-07 with the fd passing of plan 15-11 is the shipped design (one job only when no descriptors come). Else RUST-02 stays Pending, and the report names each failed condition with its numbers. No fix is made or planned in this round.

## Results: SQLite ccache cold (COLD-02)

One pair ran on 2026-12-31 from 06:07Z to 06:09Z: SQLite version-3.51.1 with `--disable-amalgamation` (102 compiles), 4 jobs at nice 15, slicecache 0.7.0 at `89b2258` with lazy puts against stock ccache 4.14.3; the rows are in [profile/sqlite-ccache-15.jsonl](profile/sqlite-ccache-15.jsonl).

| Pair | Arm | Wall s | CPU s | Helper CPU s | Server own s | Load before / after | Mean load | Pair load difference | Valid | Median put sync ms |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 (ab) | ccache + slicecache | 31.59 | 65.20 | 0.13 | 0.38 | 44.29 / 41.12 | 42.70 | 4.08 (no flag) | yes | 0.15 |
| 1 (ab) | stock ccache | 31.00 | 65.57 | – | – | 39.88 / 53.68 | 46.78 | 4.08 (no flag) | yes | – |

The `pair_verdict` output (its CPU G adds the 0.13 s of the helper to the slicecache arm):

```text
pair 1 ORDER=ab: G cpu -0.4% (noise), G wall +1.9% (noise)
combined (1 usable, one): G cpu -0.4% (noise), G wall +1.9% (noise)
verdict: the gap was noise
next: stop
```

| # | Hypothesis (research Q3) | Number in these rows | Result |
|---|---|---|---|
| H1 | The immediate put sync was on the wall path | Median put sync 0.15 ms (lazy), G wall +1.9% | confirmed |
| H2 | The 8 s put limit fired | 0 errors, 0 timeouts, 0 helper fault lines, maximum `write` 15.3 ms | refuted |
| H3 | The helper started more than one time | 1 helper start | refuted |
| H4 | The two socket hops cost time | No gap remains; time in the engine outside write and sync: 0.06 s for 204 puts; no hop time recorded | refuted (no gap to explain) |
| H5 | A store sync blocks the writes of other puts | `write` p50 0.157 ms, p90 1.56 ms, maximum 15.3 ms | refuted |
| H6 | The helper is slow | Helper CPU 0.13 s; server samples: other 79%, store_write 11%, sync 8%, index 2% (no sample of the helper) | refuted |
| H7 | Something outside slicecache (load, order) | Mean loads 42.7 and 46.8 (difference 4.08, no flag); one pair, slicecache first | refuted (order not tested) |

No cause remains. The 2026-12-24 gap (59.1 s against 29.6 s) came from the immediate put (H1), which DUR-01 removed. On the CRSH put path the rows show no deadline fault, no error, one helper start and 0.13 s of helper CPU; they do not show a hop time. The "sync" stage counts all of `commit_blob`, which in lazy mode includes the append to the pending log: its p90 is 7.35 ms and its maximum 37.0 ms, but all puts together took 0.60 s, at most 0.15 s of wall over 4 jobs (0.47%), so it is below the stage limits.

## Results: Rust cold build of SliceFS (RUST-02)

One pair ran on 2026-12-31 from 06:17Z to 06:31Z (no cache ended at 06:24:59Z, slicecache cold at 06:30:52Z): SliceFS `v2.8.2`, `cargo build --locked --workspace --all-targets`, Rust 1.100.1, 4 jobs at nice 15, slicecache 0.7.0 at `89b2258` with lazy puts; the rows are in [profile/slicefs-15.jsonl](profile/slicefs-15.jsonl). The "+26% CPU on 41 small crates" of the requirement came from a generated workspace that no longer exists (.planning/research/ARCHITECTURE.md, section 3.6), so this phase measured SliceFS.

The stage ratings of this first pair are confounded by the jobserver of the server; see [RUST-02 after the jobserver fix](#rust-02-after-the-jobserver-fix).

| Arm | Wall s | CPU s | Build other s | Client s | Server own s | Compiler s | Load before / after | Mean load | Pair load difference | Valid | Median put sync ms |
|---|---|---|---|---|---|---|---|---|---|---|---|
| no cache (first) | 426.58 | 1,639.49 | 28.08 | 1,611.41 (the rustc runs) | – | – | 28.96 / 75.58 | 52.27 | 41.81 (flag) | yes | – |
| slicecache cold | 341.55 | 1,911.69 | 31.00 | 30.59 | 88.94 | 1,761.16 | 72.57 / 115.59 | 94.08 | 41.81 (flag) | yes | 0.243 |

Split of the extra CPU (subtraction only):

| Part | CPU s | Share of the cold CPU |
|---|---|---|
| Total difference (1,911.69 − 1,639.49) | 272.20 | 14.24% |
| Server own CPU | 88.94 | 4.65% |
| Extra rustc CPU (compiler 1,761.16 − no-cache client 1,611.41) | 149.75 | 7.83% |
| – of it dep-info runs (estimate, by elapsed sum 96.82 of 136.35 s) | 106.33 | 5.56% |
| – of it file-names runs (estimate, by elapsed sum 39.53 of 136.35 s) | 43.42 | 2.27% |
| Client CPU of the cold arm | 30.59 | 1.60% |
| Build other difference (31.00 − 28.08) | 2.92 | 0.15% |

Stages that only slicecache has (limits: estimated CPU at least 2% of 1,911.69 s, or elapsed sum / 4 at least 5% of 341.55 s):

| Stage | n | Elapsed sum s | Mean ms | p90 ms | Estimated CPU s | Share of the cold CPU | Elapsed sum / 4, share of the cold wall | Shows a cause |
|---|---|---|---|---|---|---|---|---|
| Dep-info run | 496 | 96.82 | 195.2 | 329.9 | 106.33 | 5.56% | 7.09% | yes |
| File-names run | 496 | 39.53 | 79.7 | 97.1 | 43.42 | 2.27% | 2.89% | yes |
| Extern hashing | 496 | 11.32 | 22.8 | 49.0 | 2.32 | 0.12% | 0.83% | no |
| Source hashing | 496 | 0.60 | 1.2 | 1.1 | 0.12 | 0.01% | 0.04% | no |
| Cache write | 565 | 31.97 | 56.6 | 141.0 | 18.35 | 0.96% | 2.34% | no |
| Put write | 565 | 26.97 | 47.7 | 119.4 | 14.40 | 0.75% | 1.97% | no |
| Put sync | 565 | 0.81 | 1.4 | 2.3 | 3.76 | 0.20% | 0.06% | no |
| Server own: `key` region | 2,002 samples | – | – | – | 37.30 | 1.95% | – | no |
| Server own: `other` region | 1,787 samples | – | – | – | 33.29 | 1.74% | – | no |
| Server own: `store_write` region | 773 samples | – | – | – | 14.40 | 0.75% | – | no |
| Server own: `sync` region | 202 samples | – | – | – | 3.76 | 0.20% | – | no |
| Server own: `index` region | 10 samples | – | – | – | 0.19 | 0.01% | – | no |
| Compile | 565 | 1,036.63 | 1,834.7 | 3,590.0 | – | – | – | not rated |
| Key | 567 | 109.54 | 193.2 | 309.0 | – | – | – | not rated |

Notes to the stage table: the hashing CPU is the 131 BLAKE3 (`check`) samples of the `key` region out of 4,774 busy samples, times the server own CPU (2.44 s), split by the elapsed sums; cache write is the `store_write`, `sync` and `index` regions together, put write the `store_write` region and put sync the `sync` region; the `extract`, `store_read` and `disk_cache` regions have 0 samples; the sample covers 30 s from 120 s after the start.

- `verdict-pair1.txt` gives G cpu +16.6% and G wall −19.9%; the G wall is not a gain of slicecache, because the cold arm ran at almost twice the mean load (94.08 against 52.27, pair flag), both arms and the server ran at nice 15, and RUST-02 does not use the verdict.
- The median put sync is 0.243 ms, so the puts were lazy ("sync" includes the pending-log append), against a median of 470.4 ms and a sum of 866.8 s in the Phase 11 cold row with immediate puts; the cache write sum fell from 906.3 s to 31.97 s.
- This row has 565 misses against 494 in Phase 11, because the C compiles of the `cc` crate now go through the wrapper link named `sccache`; they have no Rust stages, so the Rust stages have n 496.
- The extra rustc CPU (149.75 s) is more than the elapsed sum of the dep-info and file-names runs (136.35 s), so a part of it comes from elsewhere: the higher load of the cold arm, or the jobserver of the server, which has as many tokens as the Mac has CPUs and gives them to the rustc runs that it starts, while cargo gives 4 (5.6 CPU s per wall s in the cold arm against 3.8 with no cache); by its elapsed sum the file-names run is at most 2.07% of the cold CPU.
- Dep-info run, shows a cause (5.56% of the CPU, 7.09% of the wall): reported only, because stock sccache does the same run, a cold build cannot use the in-memory memo, and a persisted memo is RUST-03 (deferred).
- File-names run, shows a cause (estimated 43.42 s, 2.27% of the CPU, just above the 2% limit): it goes to the gap list of Phase 15 for a gap-closure plan, which needs an after-fix cold row of the same pair shape.
- All other stages and server regions are below both limits; the largest is the `key` region of the server own CPU (37.30 s, 1.95%).

### RUST-02 after the jobserver fix

One pair ran on 2026-12-31 from 14:20Z to 14:41Z (no cache ended at 14:29:53Z, slicecache cold at 14:41:10Z) and the edit loop from 14:44Z to 15:00Z: SliceFS `v2.8.2`, `cargo build --locked --workspace --all-targets`, Rust 1.100.1, 4 jobs at nice 15, slicecache 0.7.0 at `67d63c8` with the fork at `cedc5c9` and lazy puts; the rows are in [profile/slicefs-15b.jsonl](profile/slicefs-15b.jsonl) and [profile/slicefs-15b-edit.jsonl](profile/slicefs-15b-edit.jsonl).

| Arm | Wall s | CPU s | CPU s per wall s | Build other s | Client s | Server own s | Compiler s | Load before / after | Mean load | Pair load difference | Valid | Median put sync ms |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| no cache (first) | 578.82 | 1,828.30 | 3.16 | 29.78 | 1,798.52 (the rustc runs) | – | – | 233.72 / 145.92 | 189.82 | 85.18 (flag) | yes | – |
| slicecache cold | 662.63 | 2,082.16 | 3.14 | 32.64 | 34.64 | 96.04 | 1,918.84 | 130.81 / 78.47 | 104.64 | 85.18 (flag) | yes | 0.24 |

```text
pair 1 ORDER=ba: G cpu +13.9% (repeats), G wall +14.5% (repeats)
combined (1 usable, one): G cpu +13.9% (repeats), G wall +14.5% (repeats)
verdict: not used (RUST-02 uses the stage rule)
next: stop
```

Against the first pair, the no-cache arm took 578.82 s and 1,828.30 s of CPU (426.58 s and 1,639.49 s before) and the cold arm 662.63 s and 2,082.16 s (341.55 s and 1,911.69 s); the cold arm now uses 3.14 CPU s per wall s against 5.60, and the no-cache arm 3.16 against 3.84.

Condition 1 holds: J = (1,918.84 − 106.21 − 38.48) / 662.63 = 2.68, at most 4.2 (the first pair had 4.76).

Split of the extra CPU (subtraction only):

| Part | CPU s | Share of the cold CPU |
|---|---|---|
| Total difference (2,082.16 − 1,828.30) | 253.86 | 12.19% |
| Server own CPU | 96.04 | 4.61% |
| Extra rustc CPU (compiler 1,918.84 − no-cache client 1,798.52) | 120.32 | 5.78% |
| – of it dep-info runs (estimate, by elapsed sum 106.21 of 144.69 s) | 88.32 | 4.24% |
| – of it file-names runs (estimate, by elapsed sum 38.48 of 144.69 s) | 32.00 | 1.54% |
| Client CPU of the cold arm | 34.64 | 1.66% |
| Build other difference (32.64 − 29.78) | 2.86 | 0.14% |

Stages that only slicecache has (limits: estimated CPU at least 2% of 2,082.16 s, or elapsed sum / 4 at least 5% of 662.63 s):

| Stage | n | Elapsed sum s | Mean ms | p90 ms | Estimated CPU s | Share of the cold CPU | Elapsed sum / 4, share of the cold wall | Shows a cause |
|---|---|---|---|---|---|---|---|---|
| Dep-info run | 496 | 106.21 | 214.1 | 307.6 | 88.32 | 4.24% | 4.01% | yes |
| File-names run | 496 | 38.48 | 77.6 | 84.3 | 32.00 | 1.54% | 1.45% | no |
| Extern hashing | 496 | 11.99 | 24.2 | 53.9 | 0.98 | 0.05% | 0.45% | no |
| Source hashing | 496 | 0.32 | 0.6 | 0.9 | 0.03 | 0.00% | 0.01% | no |
| Cache write | 565 | 31.41 | 55.6 | 140.0 | 44.33 | 2.13% | 1.18% | yes |
| Put write | 565 | 27.70 | 49.0 | 125.6 | 40.75 | 1.96% | 1.05% | no |
| Put sync | 565 | 0.50 | 0.9 | 0.4 | 3.50 | 0.17% | 0.02% | no |
| Server own: `key` region | 252 samples | – | – | – | 19.60 | 0.94% | – | no |
| Server own: `other` region | 413 samples | – | – | – | 32.12 | 1.54% | – | no |
| Server own: `store_write` region | 524 samples | – | – | – | 40.75 | 1.96% | – | no |
| Server own: `sync` region | 45 samples | – | – | – | 3.50 | 0.17% | – | no |
| Server own: `index` region | 1 sample | – | – | – | 0.08 | 0.00% | – | no |
| Compile | 565 | 2,055.81 | 3,638.6 | 7,078.0 | – | – | – | not rated |
| Key | 567 | 116.85 | 206.1 | 287.0 | – | – | – | not rated |

The method is that of the first pair (hashing CPU: the 13 BLAKE3 `check` samples of the `key` region out of 1,235 busy samples, times the server own CPU, 1.01 s; the sample covers 30 s from 120 s after the start), but this sample has 1,235 busy samples against 4,774, so the `store_write` share (42% against 16%) is less certain, which is a note and not a change of the rating.

Condition 2 fails: cache write shows a cause (estimated 44.33 s, 2.13% of the cold CPU), the dep-info run shows a cause and is reported only, and all other stages are below both limits.

| Wall rule on the rest | Seconds | Share of the no-cache wall |
|---|---|---|
| Raw G wall (`pair_verdict`): 662.63 − 578.82 | 83.81 | +14.5% |
| E = (key 116.85 + cache write 31.41) / 4 | 37.06 | 6.40% |
| Rest: 83.81 − 37.06 | 46.75 | 8.08% |
| G wall rest (limit +5%) | – | +8.08% |

Condition 3 fails: G wall rest is +8.08%, above +5%, although the cold arm ran at the lower mean load (104.64 against 189.82, pair flag, report only).

| Step | Edited file | Compiled units | Hits / misses | Wall s | CPU s | CPU s per wall s | Load before / after | Mean load |
|---|---|---|---|---|---|---|---|---|
| edit (slicecache) | `crates/slicefs/src/lib.rs` | 3 | 0 / 109 | 146.75 | 459.14 | 3.13 | 155.67 / 216.23 | 185.95 |
| nocache-base (setup) | – | 261 | – | 619.08 | 1,858.06 | 3.00 | 217.81 / 188.96 | 203.38 |
| nocache-edit | `crates/slicefs/src/lib.rs` | 3 | – | 110.92 | 394.44 | 3.56 | 188.96 / 158.77 | 173.87 |

Both rebuilds compiled the same 3 packages (`slicefs`, `slicefs-cli`, `prolly-bench`), which with `--all-targets` gave 112 compile requests in the slicecache arm (109 misses, 3 not cacheable; `slicefs-cli` alone has 82 test files); the slicecache edit gives G wall +32.3% and G cpu +16.4% against `nocache-edit`, and `nocache-base` is a second no-cache cold build, a setup row.

The edit loop is reported, not rated: it shows the cost of the one-job rule when one large crate and its dependents rebuild alone, and keeping to -j is the intended behaviour (the owner caps builds at -j 4 on this shared Mac).

RUST-02 stays Pending: condition 1 holds, so the jobserver fix holds, and two conditions fail as remaining gaps. Condition 2: cache write (the `store_write`, `sync` and `index` regions, 44.33 s, 2.13% of the cold CPU; put write alone 1.96%) shows a cause, and the gap-closure rules name no change for it. Condition 3: G wall rest of +8.08% (46.75 s of 578.82 s) is the wall cost of the one-job rule, and the fallback design of the rules applies: a share of cargo's jobserver for each rustc of the server, by (a) SCM_RIGHTS over the Unix socket or (b) a token proxy in the client. No fix is made in this gap closure, and the dep-info run stays reported only (RUST-03 deferred).

The rows with the jobserver of cargo (gap closure round 2): see [RUST-02 with the jobserver of cargo](#rust-02-with-the-jobserver-of-cargo).

### RUST-02 with the jobserver of cargo

Two pairs ran on 2026-12-31 (pair 1 from 17:45Z to 18:03Z, no cache first; pair 2 from 18:17Z to 18:36Z, slicecache first) and the edit loop from 18:04Z to 18:17Z: SliceFS `v2.8.2`, `cargo build --locked --workspace --all-targets`, Rust 1.100.1, 4 jobs at nice 15, slicecache 0.7.0 at `a80da4b` with the fork at `0fcace0` and lazy puts; the rows are in [profile/slicefs-15c.jsonl](profile/slicefs-15c.jsonl) and [profile/slicefs-15c-edit.jsonl](profile/slicefs-15c-edit.jsonl).

| Pair | Arm | Wall s | CPU s | CPU s per wall s | Build other s | Client s | Server own s | Compiler s | Load before / after | Mean load | Pair load difference | Valid | Median put sync ms | Busy samples |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 (ba) | no cache (first) | 488.47 | 1,778.79 | 3.64 | 29.66 | 1,749.13 (the rustc runs) | – | – | 85.15 / 113.01 | 99.08 | 6.02 | yes | – | – |
| 1 (ba) | slicecache cold | 565.52 | 2,031.19 | 3.59 | 32.64 | 34.98 | 95.49 | 1,868.08 | 107.00 / 79.13 | 93.06 | 6.02 | yes | 0.26 | 11,593 |
| 2 (ab) | slicecache cold (first) | 557.56 | 2,013.25 | 3.61 | 33.63 | 34.17 | 95.00 | 1,850.45 | 69.57 / 79.32 | 74.44 | 0.34 | yes | 0.25 | 12,428 |
| 2 (ab) | no cache | 524.73 | 1,781.32 | 3.39 | 30.30 | 1,751.02 (the rustc runs) | – | – | 73.71 / 74.49 | 74.10 | 0.34 | yes | – | – |

```text
pair 1 ORDER=ba: G cpu +14.2% (repeats), G wall +15.8% (repeats), G wall rest +8.1% (cannot tell)
pair 2 ORDER=ab: G cpu +13.0% (repeats), G wall +6.3% (cannot tell), G wall rest -1.0% (noise)
combined (2 usable, mean): G wall rest +3.5% (noise)
verdict: condition 3 holds
next: stop
```

Against round 1, the no-cache arm took 488.47 s and 524.73 s with 1,778.79 s and 1,781.32 s of CPU (578.82 s and 1,828.30 s before) and the cold arm 565.52 s and 557.56 s with 2,031.19 s and 2,013.25 s (662.63 s and 2,082.16 s); the cold arm now uses 3.59 and 3.61 CPU s per wall s against 3.14, and the no-cache arm 3.64 and 3.39 against 3.16.

Condition 1 holds: J = (1,868.08 − 104.42 − 40.17) / 565.52 = 3.05 in pair 1 and (1,850.45 − 107.07 − 39.35) / 557.56 = 3.06 in pair 2, both at most 4.2 (round 1 had 2.68 with one job for each rustc of the server).

| Part of the extra CPU (subtraction only) | Pair 1 CPU s | Pair 1 share of the cold CPU | Pair 2 CPU s | Pair 2 share of the cold CPU |
|---|---|---|---|---|
| Total difference | 252.40 (2,031.19 − 1,778.79) | 12.43% | 231.93 (2,013.25 − 1,781.32) | 11.52% |
| Server own CPU | 95.49 | 4.70% | 95.00 | 4.72% |
| Extra rustc CPU (compiler − no-cache client) | 118.95 (1,868.08 − 1,749.13) | 5.86% | 99.43 (1,850.45 − 1,751.02) | 4.94% |
| – of it dep-info runs (estimate, by elapsed sum) | 85.90 | 4.23% | 72.71 | 3.61% |
| – of it file-names runs (estimate, by elapsed sum) | 33.05 | 1.63% | 26.72 | 1.33% |
| Client CPU of the cold arm | 34.98 | 1.72% | 34.17 | 1.70% |
| Build other difference | 2.98 (32.64 − 29.66) | 0.15% | 3.33 (33.63 − 30.30) | 0.17% |

Stages that only slicecache has, as the mean of the 2 pairs (limits: estimated CPU at least 2% of the CPU of the cold row, or elapsed sum / 4 at least 5% of its wall; both samples have at least 4,000 busy samples, so the server regions are rated):

| Stage | n | Elapsed sum s | Mean ms | p90 ms | Estimated CPU s | Share of the cold CPU | Elapsed sum / 4, share of the cold wall | Shows a cause |
|---|---|---|---|---|---|---|---|---|
| Dep-info run | 496 | 105.74 | 213.2 | 346.8 | 79.31 | 3.92% | 4.71% | yes (reported only) |
| File-names run | 496 | 39.76 | 80.2 | 88.6 | 29.88 | 1.48% | 1.77% | no |
| Extern hashing | 496 | 12.15 | 24.5 | 53.1 | 1.97 | 0.10% | 0.54% | no |
| Source hashing | 496 | 0.71 | 1.4 | 2.4 | 0.11 | 0.01% | 0.03% | no |
| Server own: `key` region | 3,818 and 3,932 samples | – | – | – | 30.75 | 1.52% | – | no |
| Server own: `other` region | 4,023 and 4,711 samples | – | – | – | 34.57 | 1.71% | – | no |
| Server own: `extract` region | 0 and 0 samples | – | – | – | 0.00 | 0.00% | – | no |
| Compile | 565 | 1,897.90 | 3,359.1 | 6,646.0 | – | – | – | not rated |
| Key | 567 | 117.24 | 206.8 | 307.5 | – | – | – | not rated |

The hashing CPU comes from the BLAKE3 `check` samples of the `key` region (297 of 11,593 and 226 of 12,428 busy samples, times the server own CPU: 2.45 s and 1.73 s), split by elapsed sum, as in round 1.

Condition 2 holds: no rated stage shows a cause, and the dep-info run (79.31 s, 3.92% of the cold CPU) is reported only.

| SliceFS store work (reported only) | n | Elapsed sum s | Mean ms | p90 ms | Estimated CPU s | Share of the cold CPU | Elapsed sum / 4, share of the cold wall | Passes the limits |
|---|---|---|---|---|---|---|---|---|
| Cache write | 565 | 34.19 | 60.5 | 146.0 | 29.92 | 1.48% | 1.52% | no |
| Put write | 565 | 30.02 | 53.1 | 129.9 | 26.76 | 1.32% | 1.34% | no |
| Put sync | 565 | 0.52 | 0.9 | 1.3 | 2.69 | 0.13% | 0.02% | no |
| Server own: `store_write` region | 3,370 and 3,370 samples | – | – | – | 26.76 | 1.32% | – | no |
| Server own: `sync` region | 327 and 351 samples | – | – | – | 2.69 | 0.13% | – | no |
| Server own: `index` region | 55 and 64 samples | – | – | – | 0.47 | 0.02% | – | no |

No store work row passes the limits (1,995 and 2,031 of the 3,370 `store_write` samples were zstd frames), so this round names no lever on the slicecache side.

| Wall rule on the rest | Pair 1 (ba) | Pair 2 (ab) |
|---|---|---|
| Raw G wall (not used) | 565.52 − 488.47 = 77.05 s, +15.8% | 557.56 − 524.73 = 32.83 s, +6.3% |
| Raw G cpu (not used) | +14.2% | +13.0% |
| E = (key + cache write) / 4 | (115.98 + 33.85) / 4 = 37.46 s, 7.67% | (118.50 + 34.52) / 4 = 38.26 s, 7.29% |
| Rest | 39.59 s | −5.43 s |
| G wall rest (limit +5%) | +8.11% | −1.03% |
| Mean load, no cache / slicecache | 99.08 / 93.06 | 74.10 / 74.44 |
| Load flag (report only) | no (6.02) | no (0.34) |

Condition 3 holds: the mean G wall rest of the 2 pairs is +3.5%, at most +5%, and the stop rule says `next: stop` after pair 2 (round 1 had +8.08% in one pair).

| Step | Edited file | Compiled units | Hits / misses | Wall s | CPU s | CPU s per wall s | Load before / after | Mean load |
|---|---|---|---|---|---|---|---|---|
| edit (slicecache) | `crates/slicefs/src/lib.rs` | 3 | 0 / 109 | 109.09 | 443.00 | 4.06 | 57.63 / 151.25 | 104.44 |
| nocache-base (setup) | – | 261 | – | 508.50 | 1,801.44 | 3.54 | 132.24 / 75.47 | 103.86 |
| nocache-edit | `crates/slicefs/src/lib.rs` | 3 | – | 98.29 | 378.48 | 3.85 | 72.15 / 62.94 | 67.55 |

Both rebuilds compiled the same 3 packages as in round 1 (112 compile requests in the slicecache arm: 109 misses, 3 not cacheable), and the slicecache edit gives G wall +11.0% and G cpu +17.0% against `nocache-edit` (round 1: 146.75 s against 110.92 s, G wall +32.3% and G cpu +16.4%).

The edit loop is reported, not rated, and its slicecache step ran at the higher mean load (104.44 against 67.55).

RUST-02 is met: conditions 1, 2 and 3 all hold (J of 3.05 and 3.06, no rated stage shows a cause, and G wall rest +3.5% over 2 pairs). So the one-job rule of plan 15-07 with the fd passing of plan 15-11 is the shipped design: the rustc of the server uses the jobserver of cargo, and it gets one job only when no descriptors come. The dep-info run stays reported only (RUST-03 deferred), and this round makes no fix.

## Results: Rust input digests (RUST-01)

MEAS-04 numbers (the warm SliceFS build of Phase 11, 494 hits; "Results: Rust warm build of SliceFS"):

| Stage | Mean (ms) | 90th percentile (ms) |
|---|---|---|
| Dep-info run | 268.4 | 461.4 |
| File-names run | 91.6 | 126.5 |
| Extern hashing | 34.3 | 88.1 |
| Source hashing | 0.7 | 1.0 |
| `generate_hash_key` in total | 273.1 | 464.0 |

- Wall: the Rust key stages run at the same time (`try_join!`), and the key waits for the longest one, the dep-info run (268 of 273 ms), so a digest cache by file identity gives about zero wall gain.
- CPU: source hashing is 0.35 s per build; extern hashing is 16.8 s of elapsed time per warm build, about 4.8% of its 349.8 s CPU (it hashes the files of one crate in parallel, so its CPU can be a little higher; the upper bound is the whole `key` region, 31.7% of 108.8 s of server own CPU).
- The check of the new cold row ([profile/slicefs-15.jsonl](profile/slicefs-15.jsonl), slicecache row): 131 BLAKE3 (`check`) samples in the `key` region out of 4,774 busy samples, times 88.94 s of server own CPU, is 2.44 s, 0.13% of the 1,911.69 s cold CPU, below the 2% limit.
- No digest cache is built.

## Results: abseil cold pairs (COLD-01)

One pair ran on 2026-12-31 from 06:39Z to 06:54Z (slicecache ended at 06:47:00Z, stock sccache at 06:54:17Z): abseil `0421b82` (pin c74b5ee), 4 jobs at nice 15, in each arm 439 compiles, 2 hits and 437 misses, slicecache 0.7.0 at `89b2258` with lazy puts against stock sccache 0.21.0 (offline build with symbols); the rows are in [profile/abseil-15.jsonl](profile/abseil-15.jsonl). Since the Phase 11 pair, lazy durability is the default (DUR-01), and the store is SliceFS v2.9.2.

| Pair | Order | Arm | Wall s | CPU s | Build other s | Client s | Server own s | Compiler s | Load before / after | Mean load | Pair load difference | Valid | Median put sync ms |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | ab | slicecache | 407.46 | 1,592.39 | 132.35 | 0.00 (below the resolution) | 13.57 | 1,446.47 | 40.98 / 54.04 | 47.51 | 8.13 (flag) | yes | 0.194 |
| 1 | ab | stock sccache 0.21.0 | 424.25 | 1,651.11 | 131.18 | 0.00 (below the resolution) | 47.55 | 1,472.38 | 52.22 / 59.07 | 55.64 | 8.13 (flag) | yes | – |

The `pair_verdict` output:

```text
pair 1 ORDER=ab: G cpu -3.6% (noise), G wall -4.0% (noise)
combined (1 usable, one): G cpu -3.6% (noise), G wall -4.0% (noise)
verdict: the gap was noise
next: stop
```

- **The gap is gone.** G for CPU is −3.6% and G for wall is −4.0%, both in the noise band, so the stop rule ran no second pair. The pair has the load flag (mean loads 47.51 and 55.64, a difference of 8.13, more than 8); the verdict uses the same G limits, and the stock arm ran second at the higher load, which helps slicecache.
- The cause that MEAS-02 named, the immediate sync on the put path (71.8 s of 76.6 s of cache write in the Phase 11 pair), left the wall path with DUR-01: the `sync` stage now sums to 0.34 s over 437 puts with a median of 0.194 ms (Phase 11: 71.8 s, median 155.7 ms), and the cache write sums to 5.32 s (Phase 11: 76.6 s). "sync" includes the append to the pending log.
- The server own CPU stays lower with slicecache (13.57 s against 47.55 s); 55% of the busy samples of stock sccache are in `key`.
- Both arms used about 3.9 CPU seconds per wall second (slicecache 3.91, stock 3.89), so in this C/C++ build neither arm used more than the 4 jobs; the jobserver effect of the Rust cold arm (5.6, see RUST-02) does not show here.
- COLD-01 is met.

## Rules for Phase 16

These rules were written before the first timed build of Phase 16.

### Arms, binaries and settings

- There are two slicecache binaries. The verify runs (the fill, the verify warm build and the verify folder build of SQLite, abseil and clang2rust) use the release build of plan 16-02, where direct mode is off by default, with `direct_mode = true` in the sandbox config (`DIRECT=true`).
- All later slicecache builds (the warm rows, the DIR-08 pairs and the SliceFS rows) use the release build of the switch commit (plan 16-05) with no direct setting. Direct mode is then the default.
- The switch changes only the default value. So the fill rows count as rows at default settings. Each row records `direct_setting` ("true" for the fills) and its `bin_commit`. The warm rows use the stores that the fills made.
- The slicecache arm has no settings, except the places of the sandbox (`SLICECACHE_STORE`, `SLICECACHE_SOCKET`, `SLICECACHE_CONFIG`). `STORE_LIMIT=default`, so the store limit of the binary applies.
- `SLICECACHE_MDNS=false` has no effect here. The sandbox has no group key, and with no group key slicecache starts no network part ([config.rs](../../crates/slicecache/src/config.rs)).
- Lazy puts are the default.
- The stock arms are stock sccache 0.21.0 (the profile-15 build with rustc 1.101.0) and stock ccache 4.14.3, with `REF_DEFAULT=1`: an empty config, no `base_dir`, no `SCCACHE_BASEDIRS`, no map flag, no cache size and no sloppiness. For SliceFS, the stock arm is the arm `sccache-default` of `rust-matrix.sh`.
- The places of the sandbox stay (`SCCACHE_DIR`, an empty `SCCACHE_CONF`, `CCACHE_DIR`, `CCACHE_CONFIGPATH`). `SCCACHE_SERVER_UDS` keeps every arm off TCP port 4226 (D2). `SCCACHE_IDLE_TIMEOUT=0`, because the server runs in the foreground of `/usr/bin/time` and the harness stops it.
- Every build: 4 jobs at nice 15, `WARM_RUNS=1`, and `PROFILE=0` (no client wrapper, no log filter, no stage records). The one exception is the verify warm build: it uses `PROFILE=1`, so that the server log has the warning lines. The verify folder build keeps its own debug log, as the folder step always does.
- clang2rust: only the src part, with `C2R_TESTS=OFF` (377 compiles), as the orchestrator decided. The row field `variant` records it. Its rows go to the docs only after `privacy_scan`. Its logs stay in the private folder.

### Verify runs (DIR-02)

- For each project, in one work folder (`profile.sh c-verify`): the fill (cold, direct mode on), then the warm build with verify on, then the folder build (a git worktree of the same commit) with verify on.
- `verify_verdict` in [lib.sh](../../scripts/measure/lib.sh) is the rule. "pass" needs at least 1 direct entry in the fill, 0 mismatches in both verify rows, and checks in the warm build of at least 90% of the direct entries of the fill. Its other verdicts are "mismatch", "not covered", "no fill" and "no verify row". `c-verify` writes the output to `verify-verdict.txt` in its work folder.
- Each `verify_failed` and each `direct_remove_failed` above 0 is read in the server log and explained in the report.
- The mismatch warning lines and the count `verify_mismatches` must agree.
- A verify row is never a matrix row or a DIR-08 row.
- The default switch waits until all three projects give "pass".

### DIR-08 rule

- `pair_verdict` mode `warm-abseil` in [lib.sh](../../scripts/measure/lib.sh) is this rule. `profile.sh warm-abseil` runs only the pair that it names, in the order that it names, and refuses when it says stop.
- The pair: slicecache warm against stock sccache warm, on the fills of the matrix cold rows in the same work folder (`PROFILE_ROOT/c-abseil`). The mode refuses before any gate when the c-verify steps, the c-rows step `sccache-ref-cold` or its file `sccache-ref-cold.done` are missing, or when the stock fill row does not have the arm `plain sccache (default)`.
- Per pair, G cpu = (slicecache CPU − stock sccache CPU) / stock sccache CPU × 100.
- A pair is usable when both rows are valid and have `full_hits` true, and the slicecache row has all of these:
  - direct hits of at least 90% of the direct entries (`direct_puts`) of the fill;
  - no direct miss of kind changed or fault;
  - direct mode not off (`direct_setting` is not "false");
  - it is not a verify row.
- Misses with no entry are by design: a compile whose entry a rule refused after the preprocessor is such a miss in each warm build. They do not make a pair unusable. Each pair line shows the direct hits and the direct misses per kind.
- The combined G cpu is the one value of one usable pair, the mean of two, or the median of three.
- After pair 1 or pair 2: at most +5.00% gives "DIR-08 met"; +15.00% or more gives "DIR-08 not met"; both stop. Any other value runs the next pair: pair 1 ab, pair 2 ba, pair 3 ab (ab: the slicecache arm first).
- After 3 pairs: at most +10.00% gives "DIR-08 met", else "DIR-08 not met". With no usable pair, the verdict is "no usable pair".
- The rule is one-sided: a negative G is met.
- Wall G is shown, not rated.
- The load flag stays as in MEAS-02.
- A pair counts toward the 3 also when it is not usable.
- The rows of the first usable pair (pair 1 when it is usable, else the next usable one) are also the abseil warm rows of the matrix. With no usable pair, the matrix has no abseil warm rows, and the report says why.
- When DIR-08 is not met, the report gives the CPU split of the last usable pair (build and server) and the direct counts, and the phase gets a gap. A profiled pair (`PROFILE=1` with a sample) is a step of that gap closure.

### Matrix rows (MEAS-05)

- The rules of "When a row is valid" (Phase 11) apply, and `valid` is true.
- Slicecache rows: `verify_direct` false and `store_limit` "default". `direct_setting` is "true" (fill rows, binary of plan 16-02) or "default" (binary of the switch commit).
- Stock rows: arm `plain sccache (default)` or `plain ccache (default)`.
- C/C++ warm rows have `full_hits` true. The slicecache warm rows also have direct hits of at least 90% of the direct entries of the fill and no direct miss of kind changed or fault; `c-rows` stops otherwise.
- The SliceFS rows of `rust-matrix.sh` have no `full_hits`. Their misses are reported.
- One row per step (rep 1).
- A step whose row is not valid stops its mode. The row is reported, and no build runs again without the owner.
- Rows files: `docs/measurements/matrix/c-sqlite-16.jsonl`, `cpp-abseil-16.jsonl`, `cpp-clang2rust-16.jsonl` and `rust-slicefs-16.jsonl`. The verify rows go to `docs/measurements/profile/verify-16.jsonl`, and the DIR-08 pairs to `docs/measurements/profile/abseil-warm-16.jsonl`.
- The rows of 2026-12-24 stay as history.

### Build budget of Phase 16

- One release build before the switch and one after it. These builds are not timed.
- One `profile.sh smoke-16` run on tiny projects. It is a test of the harness, not a measurement, and its rows stay in the work folder. A second run only after a harness fix.
- `c-verify`: 3 builds per project (9).
- `c-rows`: SQLite 5, abseil 3, clang2rust 5.
- DIR-08 pairs: 1 to 3 (2 to 6 builds), by the rule.
- SliceFS: 4.
- No other build.
- Each timed build runs behind `measure_gate EXPECT_MIN --no-wait`, at any load (the arms in turn, the load recorded).
- No timed build runs from 00:00 to 06:00 local time. A build starts only when its expected minutes end before 00:00 (clang2rust cold: 180 minutes, so its last start is 21:00).
- clang2rust runs over two days: the verify steps on the first day, the c-rows steps on the second.
- The untimed builds and the cargo test and clippy runs also start only when `measure_overrun` allows them. `scripts/measure/test-lib.sh` builds nothing and can run at any time.

### A mismatch

- A project with "mismatch" or "not covered" stops the phase before the switch.
- Each mismatch gets a synthetic test that fails first (with no private text of clang2rust), then a root-cause fix, then a new release build in a new folder, then the c-verify steps of all three projects again, with a new `PROFILE_ROOT` and new rows files. Only the slicecache rows run again.
- Folders that overwrite the direct entries of each other cost hits, not correctness. That is issue #170, and it is not part of this phase.

## Results: verify runs (DIR-02)

DIR-02 verify runs (binary fc89176): pass on all three projects; the default switch can start. Binary 46fd50e: pass on all three projects too, see "Verify runs of round 4" below.

- Sessions (2027-01-01, local time): SQLite 10:07 to 10:10, abseil 10:10 to 10:46, clang2rust 10:49 to 14:05 (fill 107 minutes, verify warm 29 minutes, verify folder 41 minutes).
- Binary: slicecache 0.7.0, `bin_commit` fc89176 (fork 4a62b365). This is the third round of the gap loop of plan 16-04: round 1 found a folder part in the result key, round 2 found that `-dynamic` was not on the allow list (SQLite had no direct entry). The rows of round 2 stay in the `-16b` files as a record.
- Settings: direct mode on in the sandbox config (`DIRECT=true`), verify on for the two verify builds, 4 jobs at nice 15, `STORE_LIMIT=default`. clang2rust: the src part with `C2R_TESTS=OFF` (row field `variant` "tests OFF"). The load was high (mean load of the rows 103 to 327); each build started at once, by the rules.
- Rows: [profile/verify-16c.jsonl](profile/verify-16c.jsonl) (the 6 verify rows), [matrix/c-sqlite-16c.jsonl](matrix/c-sqlite-16c.jsonl), [matrix/cpp-abseil-16c.jsonl](matrix/cpp-abseil-16c.jsonl) and [matrix/cpp-clang2rust-16c.jsonl](matrix/cpp-clang2rust-16c.jsonl) (the 3 fill rows). The files have the name `-16c`, not `-16`, because each round of the gap loop has its own rows files.
- The fill rows are also the slicecache cold rows of the matrix (rule in "Rules for Phase 16").

| Project | Build | Compiles | Direct entries written | Direct entries not allowed | Checks | Mismatches | Failed checks | Failed removes | Coverage |
|---------|-------|----------|------------------------|----------------------------|--------|------------|---------------|----------------|----------|
| SQLite | fill | 102 | 94 | 0 | 0 | 0 | 0 | 0 | 94 of 94 (100%) |
| SQLite | verify warm | 102 | 0 | 0 | 94 | 0 | 0 | 0 | |
| SQLite | verify folder | 102 | 0 | 0 | 94 | 0 | 0 | 0 | |
| abseil | fill | 439 | 175 | 264 | 0 | 0 | 0 | 0 | 175 of 175 (100%) |
| abseil | verify warm | 439 | 0 | 264 | 175 | 0 | 0 | 0 | |
| abseil | verify folder | 439 | 0 | 264 | 175 | 0 | 0 | 0 | |
| clang2rust | fill | 377 | 111 | 243 | 0 | 0 | 0 | 0 | 111 of 111 (100%) |
| clang2rust | verify warm | 377 | 0 | 243 | 111 | 0 | 0 | 0 | |
| clang2rust | verify folder | 377 | 4 | 243 | 107 | 0 | 0 | 0 | |

The `verify_verdict` output of each project:

```text
SQLite
fill: direct_puts 94, direct_dropped 0, direct_not_allowed {}
verify-warm: checks 94, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 8, changed 0, fault 0
verify-folder: checks 94, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 8, changed 0, fault 0
coverage: 94 of 94 direct entries checked (100.0%)
verify: pass

abseil
fill: direct_puts 175, direct_dropped 0, direct_not_allowed {"flag": 1, "include_not_modelled": 1, "probe": 262}
verify-warm: checks 175, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 263, changed 0, fault 0
verify-folder: checks 175, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 263, changed 0, fault 0
coverage: 175 of 175 direct entries checked (100.0%)
verify: pass

clang2rust
fill: direct_puts 111, direct_dropped 23, direct_not_allowed {"time_macro": 243}
verify-warm: checks 111, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 266, changed 0, fault 0
verify-folder: checks 107, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 270, changed 0, fault 0
coverage: 111 of 111 direct entries checked (100.0%)
verify: pass
```

- Failed checks and failed removes: 0 in each row, so there is nothing to explain. The warning lines in the server logs agree with the rows: 0 lines `the entry is removed. Likely reason:` and 0 lines `so the check failed; the entry stays`; one "is right" line for each check.
- In verify mode a found entry is a check, not a direct hit, so the verify rows show 0 direct hits.
- Compiles with no direct entry (they use the preprocessor, as with direct mode off):
  - SQLite: 8 compiles have no include after preprocessing, so there is nothing to record (by design).
  - abseil: 262 have a `__has_include` probe that the scan cannot record, 1 has the flag `-Xarch_x86_64`, and 1 includes a framework header of the macOS SDK. Both refusals stay: ccache 4.14.3 gives a stale object when a probed header appears, and the fork reads the value of `-Xarch_x86_64` as a flag for all archs.
  - clang2rust: 243 are refused by the rule `time_macro`. 23 entries are larger than the limit for one direct entry (16 MiB), so they are not written (`direct_dropped`).
- The folder builds: SQLite 102 of 102 hits, abseil 439 of 439 hits, clang2rust 375 of 377 hits. The 2 clang2rust misses are compiles where a basedir stays in the preprocessed text, so their key keeps the folder, by design. Their objects also differ between the two folders. In the clang2rust folder build, 4 of the 111 entries gave no direct result, and no log line gives the reason. For each of the 4, the preprocessor gave the hit and a new entry was written. This costs direct hits, not correctness.

### Verify runs of round 4: binary 46fd50e

The fix of the googletest alias (fork 9a2f485e, direct entry format 8) makes more compiles cacheable, so the verify runs ran again with the new binary in a new root (`profile-16d`) on 2027-01-02 from 03:39Z to 04:41Z (2027-01-01 19:39 to 20:41 local time), with the same settings. Rows: [profile/verify-16d.jsonl](profile/verify-16d.jsonl), [matrix/c-sqlite-16d.jsonl](matrix/c-sqlite-16d.jsonl) and [matrix/cpp-abseil-16d.jsonl](matrix/cpp-abseil-16d.jsonl). The clang2rust run came on 2027-01-02 after 06:00 (see below).

```text
SQLite
fill: direct_puts 94, direct_dropped 0, direct_not_allowed {}
verify-warm: checks 94, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 8, changed 0, fault 0
verify-folder: checks 94, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 8, changed 0, fault 0
coverage: 94 of 94 direct entries checked (100.0%)
verify: pass

abseil
fill: direct_puts 436, direct_dropped 0, direct_not_allowed {"flag": 1, "include_not_modelled": 1}
verify-warm: checks 437, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 1, changed 0, fault 0
verify-folder: checks 433, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 5, changed 0, fault 0
coverage: 437 of 436 direct entries checked (100.2%)
verify: pass
```

- abseil: the 262 googletest compiles that the probe rule refused before now have a direct entry. 437 compiles have an entry (436 puts, and 1 compile with the same direct key as another). In the folder build, the 4 googletest library sources (their input is outside the abseil tree) keep the folder in their direct key, so the folder build checks 433. This costs direct hits in a second folder, not correctness.
- The warning lines agree with the rows: one "is right" line for each check, 0 removed entries, 0 failed checks.
- clang2rust (the src part, `C2R_TESTS=OFF`, label c1): verify run on 2027-01-02 from 06:07 to 07:41 local time (fill 72 minutes, verify warm 8 minutes, verify folder 7 minutes; mean load of the rows 28 to 54). The counts are the same as with binary fc89176: the alias and macro-call rules of the fix do not change a clang2rust compile. Its fill row is in [matrix/cpp-clang2rust-16d.jsonl](matrix/cpp-clang2rust-16d.jsonl).

```text
clang2rust
fill: direct_puts 111, direct_dropped 23, direct_not_allowed {"time_macro": 243}
verify-warm: checks 111, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 266, changed 0, fault 0
verify-folder: checks 107, mismatches 0, failed 0, remove failed 0, direct hits 0, direct misses no entry 270, changed 0, fault 0
coverage: 111 of 111 direct entries checked (100.0%)
verify: pass
```

Verify runs of round 4 (binary 46fd50e): pass on all three projects (SQLite, abseil, clang2rust), with 0 mismatches, 0 failed checks and 0 failed removes.

## Results: abseil warm pairs (DIR-08)

**DIR-08 is met.** Round 4 (binary `46fd50e`, with the fix of the googletest alias): G for CPU is +7.85%, the median of 3 usable pairs, which is at most +10.00%. The pair of 16-07 (binary `1175b8a`, G cpu +96.74%) is kept below as history.

### Round 4: binary 46fd50e

Three pairs ran on 2027-01-02 from 05:18:48Z to 06:59:07Z (2027-01-01 21:18 to 22:59 local time; each step includes its ctest run): abseil `0421b82` (pin c74b5ee), 4 jobs at nice 15, in each arm 439 compiles and 439 hits, slicecache 0.7.0 at `bin_commit` `46fd50e` (fork 9a2f485e, direct entry format 8) with direct mode at its default (no direct setting) against stock sccache 0.21.0 out of the box (`REF_DEFAULT=1`), one warm build per arm, `PROFILE=0`, on the fills of the matrix cold rows in `PROFILE_ROOT/c-abseil` of a new root (`profile-16d`). The slicecache fill is the cold step of the new verify run (436 direct entries, verify: pass, see DIR-02 and [profile/verify-16d.jsonl](profile/verify-16d.jsonl)), and the stock fill is a new `sccache-ref-cold` step in the same work folder; both fill rows are in [matrix/cpp-abseil-16d.jsonl](matrix/cpp-abseil-16d.jsonl). The pair rows are in [profile/abseil-warm-16d.jsonl](profile/abseil-warm-16d.jsonl).

| Pair | Order | Arm | Wall s | CPU s | Build CPU s | Server CPU s | Direct hits | Direct misses | Load before / after | Mean load | Pair load difference | Valid |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | ab | slicecache | 30.77 | 160.58 | 141.69 | 18.89 | 437 | 2 (no entry 1, changed 0, fault 0, not allowed 1) | 182.00 / 174.44 | 178.22 | 47.04 (flag) | yes |
| 1 | ab | stock sccache 0.21.0 | 27.72 | 151.08 | 141.56 | 9.52 | – | – | 130.63 / 131.72 | 131.18 | 47.04 (flag) | yes |
| 2 | ba | stock sccache 0.21.0 | 28.78 | 151.89 | 142.63 | 9.26 | – | – | 172.15 / 185.44 | 178.80 | 85.32 (flag) | yes |
| 2 | ba | slicecache | 37.12 | 164.85 | 145.41 | 19.44 | 437 | 2 (no entry 1, changed 0, fault 0, not allowed 1) | 247.90 / 280.34 | 264.12 | 85.32 (flag) | yes |
| 3 | ab | slicecache | 36.56 | 166.57 | 147.12 | 19.45 | 437 | 2 (no entry 1, changed 0, fault 0, not allowed 1) | 303.59 / 305.77 | 304.68 | 86.04 (flag) | yes |
| 3 | ab | stock sccache 0.21.0 | 31.71 | 154.44 | 144.46 | 9.98 | – | – | 216.25 / 221.03 | 218.64 | 86.04 (flag) | yes |

The `pair_verdict` output:

```text
pair 1 ORDER=ab: G cpu +6.29%, G wall +11.00% (not rated); direct hits 437, direct misses 2 (no entry 1, changed 0, fault 0, not allowed 1)
pair 2 ORDER=ba: G cpu +8.53%, G wall +28.98% (not rated); direct hits 437, direct misses 2 (no entry 1, changed 0, fault 0, not allowed 1)
pair 3 ORDER=ab: G cpu +7.85%, G wall +15.29% (not rated); direct hits 437, direct misses 2 (no entry 1, changed 0, fault 0, not allowed 1)
combined (3 usable, median): G cpu +7.85%, G wall +15.29% (not rated)
verdict: DIR-08 met
next: stop
```

- The rule: pair 1 (+6.29%) and pair 2 (+8.53%, mean +7.41%) were between +5.00% and +15.00%, so the rule ran 3 pairs. The median of the 3 is +7.85%, at most +10.00%.
- The build CPU is almost the same in both arms (141.69 to 147.12 s against 141.56 to 144.46 s). The difference is in the server: 18.89 to 19.45 s against 9.26 to 9.98 s, about 9.5 s for 439 direct hits (about 22 ms per hit). In round 1 the server used 161.37 s.
- Direct hits 437 of 439 in each slicecache arm. The 2 misses are the compile with `-Xarch_x86_64` (not allowed) and the compile with a framework header of the macOS SDK (no entry); both refusals stay (see DIR-02).
- Each pair has the load flag (differences 47.04, 85.32 and 86.04, more than 8). In each pair the slicecache arm ran at the higher load, so the load works against slicecache here.
- In each arm 6 or 7 of 359 ctest tests fail by timeout (mutex and spinlock shards) under the high load, as in round 1. This is not a rule of "When a row is valid", and all rows are valid.
- Wall G is +15.29% (not rated).
- Pair 1 is usable, so its two rows are the abseil warm rows of the matrix.

### Pair 1 of 16-07: binary 1175b8a (history)

One pair ran on 2027-01-01 from 23:56:40Z to 2027-01-02 00:30:13Z (the slicecache step ended at 00:14:29Z, the stock sccache step at 00:30:13Z; each step includes its ctest run): abseil `0421b82` (pin c74b5ee), 4 jobs at nice 15, in each arm 439 compiles and 439 hits, slicecache 0.7.0 at `bin_commit` `1175b8a` with direct mode at its default (no direct setting) against stock sccache 0.21.0 out of the box (`REF_DEFAULT=1`), one warm build per arm, `PROFILE=0`, on the fills of the matrix cold rows in `PROFILE_ROOT/c-abseil`; the rows are in [profile/abseil-warm-16.jsonl](profile/abseil-warm-16.jsonl).

| Pair | Order | Arm | Wall s | CPU s | Direct hits | Direct misses | Load before / after | Mean load | Pair load difference | Valid |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | ab | slicecache | 75.40 | 308.78 | 175 | 264 (no entry 263, changed 0, fault 0, not allowed 1) | 120.51 / 192.71 | 156.61 | 194.49 (flag) | yes |
| 1 | ab | stock sccache 0.21.0 | 33.40 | 156.95 | – (its own stats: 439 direct cache hits) | – (its own stats: 0) | 356.81 / 345.38 | 351.10 | 194.49 (flag) | yes |

The `pair_verdict` output:

```text
pair 1 ORDER=ab: G cpu +96.74%, G wall +125.75% (not rated); direct hits 175, direct misses 264 (no entry 263, changed 0, fault 0, not allowed 1)
combined (1 usable, one): G cpu +96.74%, G wall +125.75% (not rated)
verdict: DIR-08 not met
next: stop
```

- With this binary, the rule gave "not met": G for CPU is +96.74% after pair 1, which is more than +15.00%, so the rule stopped after one pair.
- The CPU difference is in the server: the build CPU is 147.41 s (slicecache) against 146.83 s (stock), and the server CPU is 161.37 s against 10.12 s.
- A probable cause (not yet proven by a profile): stock sccache 0.21.0 uses its own direct mode (preprocessor cache mode) by default and had 439 direct hits. Slicecache had 175 direct hits. For the other 264 compiles, the fill stored no direct entry (262 with a `__has_include` probe, 1 with `-Xarch_x86_64`, 1 with a framework header; both refusals stay on purpose, see DIR-02), so the server runs the preprocessor for them in each warm build.
- The server CPU is read when the server stops, after the ctest run of the step (server up time: slicecache 1,066 s, stock 938 s). So for both arms it also contains the CPU of the idle server during ctest.
- Wall G is +125.75% (not rated).
- The pair has the load flag (mean loads 156.61 and 351.10, a difference of 194.49, more than 8). The slicecache arm ran at the lower load, so the load does not explain the gap.
- In both arms, 7 of 359 ctest tests fail by timeout (mutex and spinlock shards) under the high load. This is not a rule of "When a row is valid", and both rows are valid.
- Pair 1 was usable, so its two rows were the abseil warm rows of the matrix until round 4 replaced them.
- The next step of the rule was a gap: a profile found where the server CPU went, the fix followed (`.planning/debug/direct-probe-alias-cacheable.md`), and round 4 above ran new pairs.
