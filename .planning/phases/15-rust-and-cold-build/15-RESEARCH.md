# Phase 15: Rust and Cold Build - Research

**Researched:** 2026-12-30
**Domain:** measurement harness (bash, `slicecache-measure`), the put path (lazy durability), the ccache storage helper, the Rust key of the sccache fork
**Confidence:** MEDIUM overall. The code facts are HIGH (read this session). The causes are hypotheses until the new rows exist.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Decided autonomously (all reversible: measurements, and code only where a cause shows)

- **COLD-01 (abseil cold gap):** Phase 11 gave "one pair cannot tell" (G CPU +0.7%, G wall +6.2%, at load 161 and 185). Its wall-time candidate was the cache write: 71.8 s of 76.6 s in `sync` with immediate durability, against 0.5 s for stock sccache. Lazy durability (DUR-01) is now the default. Measure again with A/B pairs in turn (slicecache 0.7.0, then stock sccache 0.21.0, then the other order), with the load recorded, through `measure_gate`. Use the Phase 11 decision rule (G within ±5% means noise; the load flag rule stays). If the gap remains, profile it and fix the named stage. If the gap is gone, the report says so with the rows.
- **COLD-02 (ccache-path cold, 59.1 s against 29.6 s stock ccache):** measure again on the same project as the matrix row (102 compiles) with lazy puts. Check the helper's 8 s put limit (#161) and the put path of the CRSH socket. Fix a cause that remains, or the report shows that no cause remains.
- **RUST-02 (+26% CPU on 41 small crates, cold):** measure the cold build on SliceFS against no cache, with the stage lines of the fork's debug log (dep-info run, file-names run, extern hashing, source hashing, key, put). Reduce each stage that shows a cause.
- **RUST-01 (input digests by file identity):** MEAS-04 does not show hashing as a real cost. Source hashing is 0.7 ms mean (1.0 ms p90) per hit and extern hashing 34 ms. The key (273 ms) waits for the longest parallel stage, the dep-info run (268 ms). So no digest cache is built. The report gives these numbers. If the new RUST-02 numbers show otherwise, revisit before building one.
- **Measurement budget:** only the builds that each requirement needs, and no extra repeat passes. The number of A/B pairs for COLD-01 is the smallest number that gives a verdict under the Phase 11 rule (planner decides, at most 3 pairs). No timed builds 00:00 to 06:00. Builds at -j 4 (or nice 15 with at most -j 8). Do not wait for low load: A/B in turn, with the load recorded.
- **Where results go:** `docs/measurements/profile.md` (new sections) and the matrix rows in `docs/measurements/matrix/`. The README perf part stays minimal and changes only if a headline number changes.
- **Measurements never use or change the user's installed slicecache, its store or its config.** Each arm uses its own sandbox (SCCACHE_DIR, SCCACHE_CONF, a dedicated port or socket, never port 4226).

### Claude's Discretion
- Script layout under `scripts/measure/`, row format (extend the Phase 11 JSONL), and the test approach for any code fix.

### Deferred Ideas (OUT OF SCOPE)
- RUST-03: a persisted dep-info memo (future requirement).
- Rust direct mode.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| COLD-01 | The cause found in MEAS-02 is fixed, or shown to be noise in the matrix | Section "Q1": scripts, the needed change to `profile.sh`, the pair stop rule, expected minutes. The cause that MEAS-02 named (immediate `sync` on the put path) is already changed by DUR-01; the pair shows if the gap is gone |
| COLD-02 | The ccache-path cold wall gap (59 s against 29.6 s for stock ccache) is measured after DUR-01 and fixed if a cause remains | Section "Q1" (how to run the row) and "Q3" (7 hypotheses, each with the number that confirms or refutes it). The 2026-12-24 row already refutes the 8 s deadline as the cause of that row |
| RUST-01 | Rust input digests are cached by file identity, if MEAS-04 shows hashing as a real cost | Section "Q4": the MEAS-04 numbers confirm "no cache", with an honest CPU bound for extern hashing |
| RUST-02 | The Rust cold-build overhead over no cache is measured on SliceFS and reduced where a stage shows a cause | Section "Q2": the row, the script, the stage sources, the Phase 11 cold profile (already in the repo), the likely costly stages and which of them a fix can reach |
</phase_requirements>

## Project Constraints (from CLAUDE.md and the owner's standing rules)

From `./.claude/CLAUDE.md`:
- Rust. Each part is a trait with implementations that one composition root injects. No globals, no static state. Tests use in-memory parts and a virtual clock.
- git-flow: feature branch into `develop` by PR.
- GSD workflow: file changes go through a GSD command.

From the owner's memory rules (they apply to every plan of this phase):
- Cap build parallelism: `-j 4`, or at most `-j 8` under `nice 15`. Another project (clang2rust ctest) runs on the same Mac.
- Measurement time budget: run only the builds that the plan needs. No extra repeat passes.
- A/B, not quiet: timed builds start at any load. Fairness comes from the A/B order and the recorded load.
- No timed build from 00:00 to 06:00 local (the clang2rust night run).
- Cache: speed over durability. Lazy durability is the default on all OSes; a loss is only a miss.
- Fix all bugs, no flakes: each failing test gets a root-cause fix.
- No self-matching wait loops: wait on a PID or a file, never `while pgrep -f text`.
- Stress load cap: added test load at most 32 `yes`, keep the PIDs, kill them on exit.
- README perf part minimal: few small tables; details go to `docs/measurements`.
- SliceFS speed is upstream work: slicecache focuses on its own key cost.
- Never touch the user's installed slicecache (`~/.local/share/slicecache`, `~/Library/Caches/slicecache`, `~/.config/slicecache`) or TCP port 4226.

## Summary

All four requirements are measurement-first. No new package is needed. The scripts of Phase 11 already run each needed build. Three small harness changes are needed first: a pair mode with a free order and a new output file, `--stats` for the ccache helper arm, and an equal client wrapper in the Rust no-cache arm. The release binaries and an unstripped stock sccache 0.21.0 do not exist on disk now and must be built first (about 3 and 23 minutes, not timed).

The largest known cold cost was the immediate sync on the put path. Phase 12 removed it from the wall path: the default is now lazy, and a lazy put waits for its batch only when 4 x 256 = 1,024 puts are pending. The data in the repo shows how large the old cost was. In the Phase 11 SliceFS cold row, `sync` summed to 866.8 s over 494 puts (mean 1.75 s per put, maximum 28.6 s). In the abseil pair it was 71.8 s over 437 puts. So the new rows will most likely show a smaller wall gap for abseil and SliceFS. They will not show a smaller CPU gap from this change, because a sync wait is not CPU.

The ccache-path gap (59.1 s against 29.6 s) is not fully explained by the old sync. Two puts per compile at 105 to 166 ms each give 21 to 34 s only if all puts ran one at a time. But the same engine on the sccache path lost only 4.7 s on the same project. Thus the new row must record the stage records of the `ccache` namespace, the helper log and the helper CPU. Then it can confirm or refute each hypothesis.

**Primary recommendation:** Build the binaries, make the three harness changes with tests, write the multi-pair stop rule into `profile.md` before any timed build, then run in this order (cheapest first): the SQLite ccache pair (minutes), the SliceFS no-cache and cold pair (about 40 minutes), and the abseil pairs (about 26 minutes per pair, at most 3). Change code only where a row names a stage.

## Corrections to the task framing

1. **There is no 41-crate matrix row and no script for it.** The "+26% CPU on 41 small crates" comes from `.planning/research/ARCHITECTURE.md` section 3.6. That was a generated toy workspace (40 library crates of 200 functions, one binary). Its sandbox and raw logs were deleted (section 9 of that file). It cannot run again as it was. Phase 15 measures SliceFS with `rust-matrix.sh nocache` and `cold`, as CONTEXT.md decides. [VERIFIED: .planning/research/ARCHITECTURE.md:151-158, 355-367 read this session]
2. **The SliceFS numbers in the repo show a smaller overhead than +26%.** The matrix (2026-12-24, slicecache 0.4.0, immediate puts): no cache 1,599 s CPU and 482 s wall; slicecache cold 1,726 s CPU (+7.9%) and 689 s wall (+43%). [VERIFIED: docs/measurements/matrix/rust.md "Mac" table]
3. **`PUT_DEADLINE` is not in `crates/slicecache-crsh`.** It is in the helper binary. [VERIFIED: crates/slicecache/src/ccache_helper/owner.rs:19-24] Quote: `pub const GET_DEADLINE: Duration = Duration::from_secs(5);` `pub const PUT_DEADLINE: Duration = Duration::from_secs(8);` `pub const FAULT_MEMORY: Duration = Duration::from_secs(2);`
4. **The 59.1 s row already refutes the 8 s deadline for that row.** The row has `remote_storage_error` 0, `remote_storage_timeout` 0, `remote_storage_write` 204 and `remote_storage_read_miss` 204. [VERIFIED: docs/measurements/matrix/c-sqlite.jsonl, row `step` `ccache-cold`, read with python this session]

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Timed builds, gate, load records, pair check | Measurement scripts (`scripts/measure/*.sh`) | — | The gate and the load rule live in `lib.sh`; drivers call them |
| Stage sums, CPU split, record check | `slicecache-measure profile-build` | Fork debug log | Joins the server log and `SLICECACHE_TIMINGS` records |
| Put write and sync | `slicecache-core` engine and `GroupCommit` | SliceFS `ChunkStore` | Lazy mode acks before the sync |
| ccache remote storage | `ccache-storage-slicecache` helper (separate process) | CRSH socket of the sccache server | The helper never opens the store |
| Rust key (dep-info run, file-names run, hashing) | sccache fork `compiler/rust.rs` | — | Runs in the sccache server |
| Linked programs on macOS | sccache fork `compiler/linked.rs` | Store | Large entries; part of the cold put bytes |
| Results | `docs/measurements/profile.md`, `docs/measurements/matrix/*` | `docs/measurements/profile/*.jsonl` | CONTEXT.md decision |

## Standard Stack

No new library and no new tool. This phase installs no package.

| Tool | Version on this Mac | Purpose | Evidence |
|------|---------------------|---------|----------|
| `scripts/measure/profile.sh` | repo | Driver of profile builds: one budget item per call, gate before each step | [VERIFIED: profile.sh read] |
| `scripts/measure/cmake-front.sh` | repo | abseil and SQLite builds; arms `cold`, `sccache-ref-cold`, `ccache-ref-cold`, `ccache-cold` | [VERIFIED: cmake-front.sh:1938-1966] |
| `scripts/measure/rust-matrix.sh` | repo | SliceFS builds; steps `nocache`, `cold` | [VERIFIED: rust-matrix.sh:611-613] |
| `slicecache-measure profile-build` | repo | CPU split, stage sums, record check, sample split | [VERIFIED: build_profile.rs:153-283] |
| ccache | 4.14.3 (`~/.local/bin/ccache`) | Stock ccache arm and launcher of the helper arm | [VERIFIED: `ccache --version` this session] |
| stock sccache | 0.21.0, must be built (see Environment) | Arm B of the abseil pairs | [VERIFIED: 11-06-SUMMARY.md] |
| Rust toolchain | 1.100.1 installed (`rustup toolchain list`) | SliceFS builds (`RUSTUP_TOOLCHAIN=1.100.1`) | [VERIFIED: rust-matrix.sh:80] |

## Package Legitimacy Audit

Not applicable. This phase installs no external package. The stock sccache 0.21.0 is built offline from the `sccache-0.21.0.crate` that is already in `~/.cargo/registry/cache/index.crates.io-1949cf8c6b5b557f/` (the method of plan 11-06).

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Q1. How to run the cold rows again

### Facts of today's code (0.7.0)

- Lazy is the default durability. [VERIFIED: crates/slicecache/src/config.rs:21-36] Quote: `const SYNC_INTERVAL_MS: u64 = 1000;` `const SYNC_MAX_PENDING: usize = 256;` `const DEFAULT_DURABILITY: DurabilityMode = DurabilityMode::Lazy;`
- A lazy put waits for its batch only at 4 times the pending limit. [VERIFIED: crates/slicecache-core/src/commit.rs:422, 463-466] Quote: `let waits = pending >= lazy.max_pending.saturating_mul(4);` and `if !waits { return Ok(()); }`. So the 102 or 204 puts of SQLite and the 437 puts of abseil never wait for a sync.
- The `sync_us` of a lazy put record holds only the submit to the pending map (Phase 12: lazy median put sync 183 us against 165,872.5 us immediate). [CITED: docs/measurements/durability.md:149-159] Use this as the proof that a row ran lazy: the median `sync_us` of its put records is below 1,000 us.
- Direct mode is off by default, so the abseil cold rows have the same key work as in Phase 11. [VERIFIED: crates/slicecache/src/config.rs:264-270] Quote: `about: "C/C++: a hit skips the preprocessor (direct mode); off by default.` and `default: "false",`
- The rows do not record the durability mode. The scripts remove all `SLICECACHE_*` variables and write an empty `config.toml`, so the default applies. [VERIFIED: rust-matrix.sh:83, `for v in $(env | sed -n 's/^\(SCCACHE_[A-Za-z0-9_]*\)=.*/\1/p; s/^\(CCACHE_[A-Za-z0-9_]*\)=.*/\1/p; s/^\(SLICECACHE_[A-Za-z0-9_]*\)=.*/\1/p'); do`; the same loop is in the isolation block of cmake-front.sh]
- The `cold` step of cmake-front.sh starts from an empty store and an empty build folder each time, so a second pair is cold too. [VERIFIED: scripts/measure/cmake-front.sh:1089-1105] Quote: `safe_rm "$WORK/store"` `safe_rm "$B1"`. `sref_cold` empties `SCCACHE_DIR` and `SB1`; `helper_cold` empties the store, `CCACHE_DIR` and `HB1`; `ccache_cold` empties `CCACHE_DIR` and `CB1`. [VERIFIED: cmake-front.sh:1606-1622, 1755-1772, 1862-1882 read with sed]

### COLD-01: the abseil pairs

**Script that exists:** `profile.sh abseil-pair` runs `cmake-front.sh cold` (slicecache), then `cmake-front.sh sccache-ref-cold` (stock), with `SAMPLE_AT=120 SAMPLE_SECS=30`, then `pair_copy` (load rule with both mean loads) into `docs/measurements/profile/abseil.jsonl`. [VERIFIED: profile.sh:180-202]

**What must change (it cannot run again as it is):**
1. The order is fixed: arm A is always slicecache. [VERIFIED: profile.sh:194-200] Quote: `new_rows "$rows" "$n0" | sed -n 1p >"$W/arm-a.json"` then `(call sccache-ref-cold "$EXPECT_ABSEIL_REF" "$W" cmake-front.sh sccache-ref-cold)`. Add an order switch (for example `ORDER=ab|ba`), and keep "arm A = slicecache" in `pair_copy` for the G sign.
2. `once "$out"` refuses because `docs/measurements/profile/abseil.jsonl` exists, and the marker `abseil-pair.started` of a work folder refuses a second call. Use a new mode (for example `cold-abseil`) with a new output file (for example `docs/measurements/profile/abseil-15.jsonl`), one marker per pair (`pair1.started`, ...), and a new `PROFILE_ROOT`. Do not use `FORCE=1` on the Phase 11 file.
3. The Phase 11 rule covers one pair only. A rule to combine pairs is a new decision. Write it into `profile.md` before the first timed build (see the recommendation below).
4. The stock binary must have symbols for `sample` (Phase 11 rule). The only stock binary on disk (`~/.claude/jobs/107ba55a/tmp/stock-sccache/bin/sccache`) prints `sccache 0.21.0` but has 255 symbols (stripped), and Phase 11 refused it. [VERIFIED: `nm | wc -l` this session] Build it again by the 11-06 method.

**Recommended stop rule (a recommendation, to be written before the run):**
- Pair 1: slicecache, then stock. Compute G for CPU and G for wall with the Phase 11 bands (G of +10% or more: "the gap repeats"; -5% to +5%: "the gap was noise"; else "cannot tell"). When both G values are in the same decisive band, stop: that is the verdict.
- Else pair 2: stock, then slicecache. Use the mean of the two per-pair G values (CPU and wall each). The same bands. When both means are in the same decisive band, stop.
- Else pair 3: slicecache, then stock. Use the median of the three per-pair G values. Then "cannot tell" is an accepted result, and no further build runs.
- The load flag rule of Phase 11 stays (a pair with a mean-load difference above 8 is kept and flagged).
- **G below -5% (slicecache uses less than stock) is a hole in the Phase 11 bands.** Those bands give "cannot tell" for it, and that starts another pair. Recommendation: for COLD-01 and COLD-02, G below -5% means "no gap" (the gap is gone), the same as the noise band, because both requirements ask only if slicecache is slower. The owner must confirm this before the run (Open Question 4).
- Pair 1 alone is a valid verdict under the Phase 11 rule. Pairs 1 and 2 together are the ABBA order, which cancels a load that rises or falls in a straight line.

**Expected wall time per build (for `EXPECT_MIN`):**

| Arm | Matrix (load 29 to 42) | Phase 11 pair (load 157 to 201) | Recommended `EXPECT_MIN` |
|-----|------------------------|---------------------------------|--------------------------|
| slicecache cold | 563.0 s | 765.4 s | 25 (the default `EXPECT_ABSEIL_COLD`) |
| stock sccache cold | 369.6 s | 720.9 s | 25 (the default `EXPECT_ABSEIL_REF` is 20; 720.9 s is 12 minutes, so 20 is enough, but 25 is safer at a load above 200) |

[VERIFIED: scripts/measure/profile.sh:48-59] Quote: `EXPECT_ABSEIL_COLD=${EXPECT_ABSEIL_COLD:-25}` `EXPECT_ABSEIL_REF=${EXPECT_ABSEIL_REF:-20}`. One Phase 11 pair took 25 min 31 s with the configures. [VERIFIED: 11-06-SUMMARY.md:28] The gate refuses a step whose interval touches 00:00 to 06:00. So start a pair before about 23:00 local; the clock check after each build (`gate-overrun.txt`) stops a pair that runs late.

**Abseil pin:** `ABSEIL_COMMIT=c74b5eef58a62c50fff819c69773e93ef9afd356` (c1 is then `0421b82`), the same as the matrix and Phase 11. [CITED: docs/measurements/matrix/c-cpp.md, "To run again"]

### COLD-02: the SQLite ccache-path row

**Script that exists:** `cmake-front.sh` with `PROJECT=sqlite`. Arms: `ccache-ref-cold` (stock ccache) and `ccache-cold` (ccache with slicecache as its only remote storage, the lines of `slicecache setup --ccache`). [VERIFIED: cmake-front.sh:1951, 1954] The project is SQLite `version-3.51.1` with `--disable-amalgamation`, 102 library compiles plus one link call (N = 103). [CITED: docs/measurements/matrix/c-cpp.md]

**What must change:**
1. No `profile.sh` mode runs these arms. Add one (for example `cold-ccache`) with the same order switch, gate, `pair_copy` and a new output file (for example `docs/measurements/profile/sqlite-ccache-15.jsonl`).
2. In profile mode the helper arm gets the stage records, but `profile_run` passes `--stats` only for kind `cache`. [VERIFIED: scripts/measure/cmake-front.sh:284] Quote: `[ "$kind" != cache ] || set -- "$@" --stats "$RAW/slicecache.json"`. With records and no stats, `profile-build` adds `records: no stats`, and the profile is not valid. [VERIFIED: crates/slicecache-measure/src/build_profile.rs:251] Quote: `(None, Some(_)) => reasons.push("records: no stats"),`. Pass `--stats` also for kind `ccache-helper`.
3. `profile-build` joins records only for the sccache namespaces. The `ccache` namespace records stay "unjoined", but their stages still go into the `all` group (`write`, `sync`, `put_total`). [VERIFIED: build_profile.rs:190-208] That is enough for COLD-02. Optionally add a per-namespace stage split.
4. The helper CPU is in no number. The helper is a separate process that ccache starts, and it stays after the build. [CITED: docs/measurements/matrix/c-cpp.md, Notes] Read its pid from its log lines (`{seconds} pid {pid}: {text}`, [VERIFIED: crates/slicecache/src/ccache_helper.rs `write_line`, read with cat]) and record `ps -o cputime= -p <pid>` before `helpers_stop`. Record also the count of `start:` lines (helper starts) and every line that is not a start or an exit (faults, such as "the store owner did not answer in 8 s").
5. Record in the row the ccache counters that already exist (`remote_storage_error`, `remote_storage_timeout`), as the 2026-12-24 row does.

**Pairs:** one pair (stock ccache cold, then ccache+slicecache cold) with the same stop rule as COLD-01. G for wall is the main number here.

**Expected wall time:** 29.6 s (stock ccache) and 59.1 s (ccache+slicecache) for the build. With the clone and the configure, one call takes a few minutes. Use `EXPECT_MIN=5`. [CITED: docs/measurements/matrix/c-cpp.md SQLite table]

## Q2. RUST-02: the row, the stages, the likely costs

### The row

- Project: SliceFS tag `v2.8.2`, `cargo build --locked --workspace --all-targets`, Rust 1.100.1, `-j 4` at nice 15. [VERIFIED: scripts/measure/rust-matrix.sh:79-80] Quote: `SLICEFS_TAG=${SLICEFS_TAG:-v2.8.2}` and `export RUSTUP_TOOLCHAIN=${RUST_TOOLCHAIN:-1.100.1}`. Keep `v2.8.2` for comparison with the matrix and Phase 11.
- Arms: `rust-matrix.sh nocache` (no wrapper) and `rust-matrix.sh cold` (slicecache, empty store, new target folder). [VERIFIED: rust-matrix.sh:612-613]
- Profile mode: `PROFILE=1` with `EXPECT_MIN`. The slicecache arm then writes `RAW/server.log` with `SCCACHE_LOG=warn,sccache::compiler=debug,sccache::server=debug` and `RAW/timings.jsonl` (`SLICECACHE_TIMINGS`), and runs `profile-build`. [VERIFIED: rust-matrix.sh:189-195, 271-293 read with sed]

### Where the stage numbers come from

| Stage | Source | Kind |
|-------|--------|------|
| dep-info run | fork log `[crate]: dep-info run took …` | elapsed per crate |
| file-names run | fork log `[crate]: file-names run took …` | elapsed per crate |
| extern hashing | fork log `[crate]: hashing N externs took …` | elapsed per crate |
| source hashing | fork log `[crate]: hashing N source files took …` | elapsed per crate |
| key | fork log `generate_hash_key took …` | elapsed per crate |
| compile, cache write | fork log `Compiled in …`, `Cache write finished in …` | elapsed per crate |
| put write, put sync | `SLICECACHE_TIMINGS` (`write_us`, `sync_us`, `total_us`) | elapsed per put |
| server own CPU | `ps -o cputime=` of the server before it stops | CPU |
| compiler CPU | server with children (`/usr/bin/time -p`) minus own CPU | CPU (all rustc children: dep-info runs, file-names runs, real compiles, links) |
| shares inside server own CPU | `sample` of the server (`SAMPLE_SECS` > 0) | sampled shares |

[VERIFIED: crates/slicecache-measure/src/build_profile.rs:33-44 (the templates), read with grep and sed; the stage lines in third_party/sccache/src/compiler/rust.rs:484, 838, 2188, 2248]

The stage lines are elapsed times, not CPU. The Rust stages of the key run at the same time. [VERIFIED: third_party/sccache/src/compiler/rust.rs:2293-2294] Quote: `futures::try_join!(inputs, source_files_and_hashes_and_env_deps, outputs)?;`. So the CPU of the overhead can only be found by subtraction: (slicecache cold total CPU) - (no-cache total CPU), split into server own, client, build other and compiler. The split of the compiler part between the dep-info and file-names runs is an estimate (in proportion to their elapsed sums).

### The data already in the repo: the Phase 11 cold row (immediate puts)

`docs/measurements/profile/slicefs.jsonl`, first row (2026-12-28, 494 misses, wall 1,231.4 s, load 358.6 before and 198.2 after). [VERIFIED: read with python this session]

| Part | Value |
|------|-------|
| CPU total | 2,165.8 s = build other 85.6 + client 36.2 (below the resolution) + server own 102.4 + compiler 1,941.5 |
| compile (elapsed sum) | 2,854.2 s |
| cache write (elapsed sum) | 906.3 s; of it `sync` 866.8 s (mean 1,754.6 ms, median 470.4 ms, p90 4,560.6 ms, max 28,609 ms) and `write` 33.8 s (mean 68.4 ms) |
| key (elapsed sum) | 279.3 s (mean 563.2 ms) |
| dep-info run | 223.7 s (mean 451.0 ms, median 203.6 ms, p90 871.7 ms) |
| file-names run | 62.8 s (mean 126.6 ms) |
| extern hashing | 15.6 s (mean 31.5 ms) |
| source hashing | 0.35 s (mean 0.70 ms) |
| artifact (zip) | 11.8 s |
| lookup, get | 0.1 s in total |

What this shows, by code reading and arithmetic:
1. **Put sync (wall, not CPU).** 906 s of cache write over 4 jobs is up to about 227 s of the 1,231 s wall. The fork awaits the cache write before the compile result returns. [CITED: 11-06-SUMMARY.md:67] Lazy durability removes the sync from this path. Expected new `sync_us`: below 1 ms per put.
2. **dep-info run (CPU and wall).** It is the longest key stage, and it is on the critical path of each crate (the compile starts after the key). It parses and expands the whole crate, and the real compile does it again. Stock sccache does the same run. The only known fix is a memo (`REMEMBERED_DEP_INFO`, in memory; a persisted one is RUST-03, deferred). On a cold build the memo can never help. **If the new row shows that the dep-info run is the main cost, no fix is in scope; the report says so.**
3. **file-names run (CPU).** About 127 ms of elapsed per crate, at the same time as the dep-info run, so it costs CPU but little wall. A reduction would need rustc to print the file names in the dep-info run, or the fork to compute the names. Both are not checked. [ASSUMED] Treat it as a candidate only if its CPU share is real.
4. **Server own CPU (102.4 s, about 5% of the total).** It holds the zip of each entry, the chunking, the zstd and BLAKE3 of the store, the index and the rustc spawns. On macOS the fork also stores the linked programs (245 links in the matrix; the entries hold 3,842 MB). The Phase 11 cold row had no `sample`. Run the new cold row with a sample (`SAMPLE_AT=120 SAMPLE_SECS=30`) to split this part.
5. **Extern hashing and source hashing.** Small (see Q4).

### What must change in `rust-matrix.sh`

1. The no-cache arm has no wrapper, and the cold arm has `client-time.sh` (a link named `sccache`) as `RUSTC_WRAPPER`. So "over no cache" carries the wrapper cost (526 calls of `/usr/bin/time` and `sh`). Give the no-cache arm the same link with no `CLIENT_TIME_PROG`: `client-time.sh` then runs `rustc …` under `/usr/bin/time`, and both arms pay the same cost. The link must keep the name `sccache`, so that the `cc` crate sends its C compiles through it in both arms (profile.md, "Known limit").
2. The no-cache arm in profile mode gets no `RAW` folder, because `PROG` is empty. [VERIFIED: rust-matrix.sh:263, `if [ "$PROFILE" = 1 ] && [ -n "$PROG" ]; then`] Give it a `RAW` folder for the time and load files and the client times (no server log, no records).
   - `profile_run` of `rust-matrix.sh` passes `--log`, `--server-time` and `--client-times` with no check. [VERIFIED: rust-matrix.sh:345-346] Quote: `set -- "$MEASURE" profile-build --log "$RAW/server.log" --build-time "$RAW/build-time"` and `--server-time "$RAW/server-time" --client-times "$RAW/client-times"`. A no-cache arm has no server log and no server time, so the tool fails ("profile: tool failed"). Make each input conditional, as `cmake-front.sh:277-283` does.
   - With the wrapper link and no `CLIENT_TIME_PROG`, the client times of the no-cache arm hold the rustc CPU itself, not a cache client. So the subtraction must map the columns per arm: no-cache total = build CPU (cargo plus the wrapped rustc runs); slicecache total = build CPU plus server CPU. Compare totals, then split the slicecache side only.
3. `EXPECT_SLICEFS_COLD` is 20, but the Phase 11 cold took 1,231 s (20.5 minutes). [VERIFIED: profile.sh:58] Quote: `EXPECT_SLICEFS_COLD=${EXPECT_SLICEFS_COLD:-20}`. Use 30 for cold and 20 for no cache (482 s at load 39 in the matrix).
4. Add a `profile.sh` mode (for example `cold-rust`): `nocache`, then `cold` (or the other order), `pair_copy`, a new output file (for example `docs/measurements/profile/slicefs-15.jsonl`).

**Pairs:** one pair (no cache, then slicecache cold). A second pair in the other order only when the planner's rule for "a stage shows a cause" cannot decide.

**Recommended rule for "a stage shows a cause" (write it before the run):** a stage shows a cause when its estimated CPU is at least 2% of the slicecache cold CPU, or its elapsed sum divided by 4 jobs is at least 5% of the cold wall. A stage below both limits is reported and not changed. (The limits are a recommendation, not a decision.)

## Q3. COLD-02: possible causes of the 2x cold wall, and how the new row tests each

The 2026-12-24 row: wall 59.09 s, CPU 56.7 s (build 55.87 s, server 0.83 s), 204 puts, 204 read misses, 0 errors, 0 timeouts, server uptime 65 s, load 20.1 and 19.75, slicecache 0.4.0 (immediate puts). Stock ccache: 29.6 s wall, 65.0 s CPU. CPU close to wall means that on average only about one job ran at a time, against about 2.2 for stock ccache. So the jobs waited. [VERIFIED: docs/measurements/matrix/c-sqlite.jsonl and c-cpp.md]

Facts from the code and the ccache source that limit the causes:
- ccache puts every entry with overwrite yes, inline, before the process ends. [CITED: github.com/ccache/ccache `src/ccache/storage/storage.cpp` at `master`, not the 4.14.3 tag] So `CacheBackend::put` never does its extra get. [VERIFIED: crates/slicecache-crsh/src/server.rs:269-273] Quote: `if !overwrite && self.cache.get(&key).await.is_some() {`
- Each ccache process connects one time to the shared helper. ccache starts the helper only when the connect fails, under a lock file, and then polls the socket every 1 ms for at most 10 s. [CITED: `src/ccache/storage/remote/helper.cpp` at `master`]
- The helper keeps up to 4 idle connections to the store owner and gives a put 8 s. [VERIFIED: owner.rs:19-24 above; `POOL: usize = 4` read with cat]
- The CRSH server runs one task per connection. [VERIFIED: crates/slicecache-crsh/src/server.rs:79-80, 105-111 read with sed]
- The owner engine of the sccache server is the same engine as the sccache path, with a commit wait of 10 ms in immediate mode. [VERIFIED: crates/slicecache/src/daemon.rs:35-36] Quote: `const COMMIT_WAIT: Duration = Duration::from_millis(10);`

| # | Hypothesis | Evidence now | The number in the new row that confirms or refutes it |
|---|------------|--------------|--------------------------------------------------------|
| H1 | The immediate sync of each put was on the wall path: 2 puts per compile, one after the other in each ccache process | 204 puts x 105 to 166 ms = 21 to 34 s if they ran one at a time, which matches the 29.5 s gap. But on the same project the sccache path (102 puts, same engine) lost only 4.7 s (31.8 s against 27.1 s). With group commit, 4 jobs share syncs. So H1 explains perhaps 8 to 17 s, not all | Median `sync_us` of the `ccache` put records below 1 ms (lazy), and the wall G against stock ccache. If G drops into the noise band: H1 was the cause, and DUR-01 fixed it. If the wall stays near 2x: H1 was not the main cause |
| H2 | The 8 s put deadline fired, and then `FAULT_MEMORY` gave errors for 2 s (#161) | Refuted for the 2026-12-24 row: `remote_storage_error` 0 and `remote_storage_timeout` 0. In lazy mode a put waits for a sync only at 1,024 pending puts, so it can pass 8 s only when the store write itself stalls | `remote_storage_error`, `remote_storage_timeout`, helper log lines "did not answer in 8 s", maximum `write_us` of the put records |
| H3 | The helper started more than one time (a start per compile) | Not likely by code: ccache starts it only after a failed connect, under a lock; the helper exits only after its idle time, a `stop`, or a failed bind | Count of `start:` lines in the helper log: 1 means refuted |
| H4 | The two socket hops (ccache to helper to owner) and the copies cost time | The entries are small (6.93 MB for 204 entries, about 34 KB each), so the copies cost milliseconds | Per-put `total_us` of the records against the ccache-side time of a put (ccache logs its remote storage times when `CCACHE_LOGFILE` is set; not set in the harness now) |
| H5 | A sync inside the store blocks the writes of other puts, so puts wait for each other also in lazy mode (the batch sync each second) | Not checked in SliceFS. `ChunkStore::sync` and `put_chunks` both take a read lock of the writer slot, so that lock does not serialize them; a lock inside `storage_engine::Writer` was not read [ASSUMED] | The distribution of `write_us` (median, p90, max) of the put records; a p90 near the batch sync time (about 100 ms) supports H5 |
| H6 | The helper itself is slow (2 worker threads, CPU not counted) | Its CPU was never recorded | Helper CPU (`ps -o cputime=`) and a `sample` of the helper pid during the build |
| H7 | Something outside slicecache (make order, load) | Load was 20 for both arms; the stock arm had the same make | The A/B order and the recorded load of both arms |

If the new wall G is in the noise band, the report says: the cause was the immediate put (H1), DUR-01 removed it, and no cause remains. If not, the report names the largest of H4 to H6 from the numbers above, and the plan fixes that stage.

## Q4. RUST-01: the MEAS-04 numbers confirm "no digest cache"

From the warm SliceFS build of Phase 11 (494 hits; profile.md, "Results: Rust warm build of SliceFS"):

| Stage | Mean (ms) | p90 (ms) | Elapsed sum per build |
|-------|-----------|----------|-----------------------|
| dep-info run | 268.4 | 461.4 | 132.5 s |
| file-names run | 91.6 | 126.5 | 45.5 s |
| extern hashing | 34.3 | 88.1 | 16.8 s |
| source hashing | 0.7 | 1.0 | 0.35 s (cold row) |
| key in total | 273.1 | 464.0 | — |

[VERIFIED: docs/measurements/profile.md Rust table; elapsed sums from docs/measurements/profile/slicefs.jsonl read with python]

- **Wall:** a digest cache by file identity can save at most the hashing stages. They run at the same time as the dep-info run (`try_join!`, rust.rs:2293-2294), and the key waits for the longest stage. So the wall gain is about 0.
- **CPU:** source hashing is negligible (0.35 s per build). Extern hashing is the only hashing with a visible share. Its elapsed sum is 16.8 s per warm build, about 4.8% of the 349.8 s CPU of the warm build, and 15.6 s per cold build, about 0.7% of the 2,165.8 s cold CPU. Because `hash_all_externs` hashes the files of one crate in parallel (util.rs:471-497), its CPU can be above its elapsed time. The upper bound from the sample: all of the `key` region of the server own CPU is 31.7% of 108.8 s, about 34 s (about 10% of the warm CPU), and that region also holds the rustc spawns and the dep-info parse. So on a warm build the extern-hashing CPU is between a small value and about 10%; this run cannot tell more.
- **Note on the limits:** both warm numbers are above the 2% CPU limit that Q2 recommends. That limit is for the stages of the cold build (RUST-02) only. The RUST-01 conclusion does not rest on a CPU limit.
- **Conclusion:** the RUST-01 conclusion rests on two things: (1) the wall gain of a digest cache is about 0, because the key waits for the dep-info run; (2) the locked decision of CONTEXT.md. No cache is built. The report gives the table above and the CPU bound as it is. If the new cold row with its sample shows BLAKE3 in `key` above the 2% cold limit, revisit before building one (CONTEXT.md).

## Architecture Patterns

### Data flow of one profiled pair

```
profile.sh MODE (order ab|ba)
   |
   +--> measure_gate EXPECT_MIN  -- refuse? --> gate-refused.txt, stop (no retry)
   |
   +--> arm script (cmake-front.sh STEP | rust-matrix.sh STEP)
   |        |  isolated env: own WORK, store, socket, SCCACHE_DIR/CONF, no port 4226
   |        |  server in foreground of /usr/bin/time  (SCCACHE_LOG debug, SLICECACHE_TIMINGS)
   |        |  build under /usr/bin/time (-j 4, nice 15); optional sample of the server pid
   |        |  stats -> stop server -> profile-build (log + records + times + sample)
   |        +--> one JSONL row in WORK/runs.jsonl (load_before, load, load_mean)
   |
   +--> gate_after_build: ran into quiet hours? --> gate-overrun.txt, stop
   |
   +--> second arm (same path)
   |
   +--> pair_copy: load_rule with both mean loads -> pair_flags -> docs/measurements/profile/<new>.jsonl
   |
   +--> stop rule (written in profile.md before the run): verdict, or next pair (max 3)
```

### Pattern: one new driver mode per requirement, reuse the arm scripts
**What:** each requirement gets one `profile.sh` mode that only orders existing steps and copies rows. The arm scripts stay the single place of isolation, gate and row format.
**When to use:** all three cold measurements of this phase.

### Anti-Patterns to Avoid
- **`FORCE=1` on a Phase 11 mode:** it appends to the Phase 11 rows file and mixes two releases. Use new files.
- **A rerun after a gate refusal or an overrun:** the rule is no retry; the owner decides.
- **Comparing elapsed stage sums as CPU:** the stage lines are elapsed; CPU comes from subtraction only.
- **Waiting for a low load:** `MEASURE_NO_LOAD_WAIT=1` (the `profile.sh` default) stays.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Gate, quiet hours, other-measurement check | a new check | `measure_gate` and `gate_after_build` in `lib.sh` | Already tested in `test-lib.sh` |
| Pair load check | new arithmetic | `load_rule 4 15 <mean A> <mean B>` and `pair_copy` | Same rule as Phase 11 |
| Stage sums and CPU split | a new parser | `slicecache-measure profile-build` | Joins log and records; has a record check |
| Stock sccache binary | a download | offline build of the crate in the cargo cache (11-06 method) | Same binary profile as Phase 11 |
| Sandboxes | manual env | the isolation blocks of the arm scripts | They refuse the owner's folders and port 4226 |

## Common Pitfalls

### Pitfall 1: The quiet hours cut a pair
**What goes wrong:** arm A runs, arm B is refused at 00:00. **How to avoid:** start each pair before about 23:00 local with `EXPECT_MIN` 25. `pair_copy` copies arm A with "pair incomplete"; that pair does not count. **Warning sign:** `gate-refused.txt` in the work folder.

### Pitfall 2: A stale or debug binary
**What goes wrong:** `target/release` does not exist now, and an old binary from another folder has another version. **How to avoid:** build `cargo build --release -p slicecache -p slicecache-measure` at `-j 4` from the branch head before the first timed build, and check `slicecache --version` prints 0.7.0 or later. `profile-build` checks records against stats, which catches a stale `slicecache-measure`.

### Pitfall 3: The `cc` crate skips the wrapper
**What goes wrong:** C compiles of build scripts bypass the cache when the wrapper file is not named `sccache`. **How to avoid:** keep the `RAW/bin/sccache` link to `client-time.sh` in both Rust arms.

### Pitfall 4: A row that cannot prove it ran lazy
**What goes wrong:** the rows have no durability field. **How to avoid:** add the median `sync_us` of the put records to the report next to each slicecache row (lazy: below 1 ms), and record `pending_puts` and `lost_puts` of `slicecache stats` after `settle`.

### Pitfall 5: The helper outlives the row
**What goes wrong:** the helper keeps running after the build, so its CPU and its log are lost or mixed into the next row. **How to avoid:** read its pid and CPU before `helpers_stop`, and copy its log into `RAW`.

### Pitfall 6: Elapsed time read as CPU
**What goes wrong:** "dep-info 224 s" is not 224 s of CPU. At load 300 the elapsed time is much more than the CPU. **How to avoid:** use the subtraction method of Q2 for CPU; use the elapsed sums only for the wall path.

## Code Examples

Commands as the plans can use them (values verified above; new mode names are recommendations):

```bash
# Binaries (not timed; no gate needed, -j 4)
RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo build --release -p slicecache -p slicecache-measure

# Stock sccache 0.21.0 with symbols (11-06 method; about 23 minutes; outside the repo)
#   unpack ~/.cargo/registry/cache/index.crates.io-1949cf8c6b5b557f/sccache-0.21.0.crate
#   into a new empty folder, then (strip off, release profile unchanged):
#   RUSTC_WRAPPER= CARGO_PROFILE_RELEASE_STRIP=false nice -n 15 cargo build --release --locked --offline -j 4
#   check: --version prints "sccache 0.21.0"; nm | grep -c generate_hash_key >= 1

# COLD-02 (new mode, recommended name): stock ccache, then ccache+slicecache, SQLite
PROFILE_ROOT=$HOME/slicecache-measure/profile-15 ORDER=ab EXPECT_MIN=5 \
  scripts/measure/profile.sh cold-ccache

# RUST-02 (new mode): no cache, then slicecache cold with a sample
PROFILE_ROOT=$HOME/slicecache-measure/profile-15 ORDER=ab \
  EXPECT_SLICEFS_NOCACHE=20 EXPECT_SLICEFS_COLD=30 SAMPLE_AT=120 SAMPLE_SECS=30 \
  scripts/measure/profile.sh cold-rust

# COLD-01 (new mode): pair 1 = ab, pair 2 = ba, pair 3 = ab, only as the stop rule says
PROFILE_ROOT=$HOME/slicecache-measure/profile-15 ORDER=ab PAIR=1 \
  SCCACHE_REF_BIN=<stock sccache with symbols> \
  ABSEIL_COMMIT=c74b5eef58a62c50fff819c69773e93ef9afd356 \
  EXPECT_ABSEIL_COLD=25 EXPECT_ABSEIL_REF=25 \
  scripts/measure/profile.sh cold-abseil
```

The `profile.sh` parts that a new mode reuses as they are: `gate`, `call`, `stop`, `pair_copy`, `new_rows`, `lines_of`. [VERIFIED: profile.sh:84-140, 205-240 read with cat]

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| Immediate durability: a put acks after its sync | Lazy: a put acks after its last byte; a batch syncs each 1,000 ms or at 256 pending | Phase 12 (DUR-01) | The sync leaves the wall path of each miss |
| SliceFS `v2.8.0` (`39f38ad`) at the Phase 11 abseil pair | `v2.9.2` (`b09850e`) | commit `7f604a8` "chore(deps): use SliceFS v2.9.2", 2026-12-27 17:48 PST, after the abseil pair (13:44 PST) | Store speed may differ from the Phase 11 abseil rows [VERIFIED: Cargo.lock:491; `git show 0dcc93e:Cargo.lock`; `git log -S v2.9.2`] |
| Store open blocked gets | Background open; gets wait at most 3 s in total | Phase 14 | No effect on a cold build that waits for the server first |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | A sync inside `storage_engine::Writer` can block concurrent writes (H5) | Q3 | Low: the new row's `write_us` shows it either way |
| A2 | rustc could print the file names in the dep-info run, or the fork could compute them, to remove the file-names run | Q2 | Medium: a plan built on it can fail; treat as a spike only if the share is real |
| A3 | The helper log is at `$XDG_STATE_HOME/slicecache/ccache-storage-slicecache.log` in the harness (`XDG_STATE_HOME=$WORK/state`) | Q1 | Low: the plan finds the file with `find "$WORK/state"` |
| A4 | The 2% CPU and 5% wall limits for "a stage shows a cause" | Q2 | Medium: a policy choice; the owner can change it before the run |
| A5 | The multi-pair stop rule (mean of 2, median of 3) | Q1 | Medium: a policy choice; must be fixed in profile.md before the first build |
| A6 | `CARGO_PROFILE_RELEASE_STRIP=false` keeps symbols for the stock build as in 11-06 | Code Examples | Low: the `nm` check catches it |
| A7 | G below -5% means "no gap" for COLD-01 and COLD-02 | Q1 | Medium: without it, a faster slicecache starts extra pairs |

**Method note:** the GSD seams `research-plan`, `classify-confidence` and `research-store` were not used in this run. The confidence tags come from what was read this session. No build ran.

## Open Questions

1. **Does the ccache gap remain after lazy puts?**
   - What we know: the old row had 0 errors and 0 timeouts; the sync explains only part of the gap.
   - What's unclear: H4 to H6.
   - Recommendation: run the SQLite pair first (cheapest). Plan a fix task only after the row.
2. **Is the dep-info run the main Rust cold cost?**
   - What we know: it is the longest key stage (mean 451 ms cold), and stock sccache does it too.
   - What's unclear: its CPU share (only an estimate by subtraction).
   - Recommendation: if it is the main cost, report it and make no change (RUST-03 is deferred).
3. **Which `ORDER` for the first Rust pair?** Recommendation: no cache first, so the slicecache arm does not run on a page cache that the other arm warmed with the same crates. (Both arms compile the same crates, so either order warms the files of the other; the A/B record is the defence.)
4. **What does G below -5% mean?** The Phase 11 bands give "cannot tell" for it.
   - Recommendation: "no gap" for COLD-01 and COLD-02 (see Q1). The owner confirms before the run.

## Where the results go (CONTEXT.md: profile.md and the matrix)

- New sections in `docs/measurements/profile.md`: the stop rule (before the run), then one result section each for COLD-01, COLD-02 and RUST-02, and the RUST-01 table.
- New rows files: `docs/measurements/profile/*-15.jsonl` (recommended names above).
- Matrix text that must change, with a pointer to the new profile sections:
  - `docs/measurements/matrix/c-cpp.md`, SQLite bullet "The cold build of ccache + slicecache took 59.1 s … This run does not show the cause."
  - `docs/measurements/matrix/c-cpp.md`, abseil bullet "The cold build of slicecache used 1,790 s of CPU …".
  - `docs/measurements/matrix/rust.md`, bullet "Cold: both caches used a little more CPU than no cache …".
- A profile-mode row is not the same measure as a matrix row: it has the `client-time.sh` wrapper, the debug log and, in some arms, a `sample`. So do not put profile rows into the matrix tables as if they were matrix rows. Add them as a note, or run a plain (not profile) row only if the owner asks for one (it costs builds).
- The README perf part changes only if a headline number changes.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Release `sccache`, `slicecache`, `slicecache-measure`, `ccache-storage-slicecache` | all arms | ✗ (`target/` is absent) | — | Build: about 3 minutes (11-06) |
| Stock sccache 0.21.0 with symbols | COLD-01 arm B | ✗ (only a stripped copy, 255 symbols) | — | Offline build from `sccache-0.21.0.crate` in the cargo cache, about 23 minutes (11-06). The stripped copy is usable for timing only, with no stock sample |
| ccache | COLD-02 | ✓ | 4.14.3 | — |
| Rust 1.100.1 | RUST-02 | ✓ | installed | — |
| CMake, Ninja | abseil | ✓ | 4.4.4, 1.13.2 | — |
| GNU Make | SQLite | ✓ | 3.81 (matrix) | — |
| Network to github.com | clones of abseil, googletest, SQLite, SliceFS | ✓ | — | Reuse clones in an old work folder only if they are in the new `PROFILE_ROOT` |
| Free disk | builds | ✓ | 518 GiB free | — |
| `/usr/bin/time`, `sample` | CPU and samples | ✓ (macOS) | — | — |
| `shellcheck` | script lint | ✗ | — | `bash -n` and `test-lib.sh` |
| `cargo-nextest` | tests | ✗ | — | `cargo test` |

**Missing dependencies with no fallback:** none.
**Missing dependencies with fallback:** the binaries (build them), shellcheck (`bash -n`).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | `cargo test` (Rust 1.101.0 in CI), bash fixture tests `scripts/measure/test-lib.sh` |
| Config file | none; `.github/workflows/rust.yml` runs fmt, clippy `-D warnings`, `scripts/check-architecture.sh`, `cargo test --workspace --locked` |
| Quick run command | `bash scripts/measure/test-lib.sh` and `cargo test -p slicecache-measure --locked` |
| Full suite command | `cargo test --workspace --locked` (at `-j 4`, `nice 15`) |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| COLD-01 | New pair mode: order switch, new output file, one marker per pair | fixture (no build): run the mode with stub arm scripts | `bash scripts/measure/test-lib.sh` (new cases) | ❌ Wave 0 |
| COLD-01 | Stop rule computes the verdict from 1, 2 or 3 pairs | unit (python or Rust in `slicecache-measure`) | `cargo test -p slicecache-measure` or a `test-lib.sh` case | ❌ Wave 0 |
| COLD-02 | `profile_run` passes `--stats` for kind `ccache-helper` | fixture: grep the written `profile-cmd.txt` | `bash scripts/measure/test-lib.sh` | ❌ Wave 0 |
| COLD-02 | Helper pid and CPU read from its log before `helpers_stop` | fixture with a fake log line | `bash scripts/measure/test-lib.sh` | ❌ Wave 0 |
| COLD-02 | Any code fix of the put path | unit with in-memory parts and the virtual clock | `cargo test -p slicecache-core` / `-p slicecache` | depends on fix |
| RUST-02 | No-cache arm uses the same wrapper link and gets a `RAW` folder | fixture | `bash scripts/measure/test-lib.sh` | ❌ Wave 0 |
| RUST-02 | Any stage reduction | unit in the fork or core | `cargo test -p sccache --lib` (fork) | depends on fix |
| RUST-01 | No code; the report gives the table | manual review | — | — |
| all | The measured rows themselves | manual-only (timed builds, owner's budget) | — | — |

### Sampling Rate
- **Per task commit:** `bash scripts/measure/test-lib.sh` and `bash -n` on each changed script; `cargo test -p slicecache-measure --locked` when the tool changes.
- **Per wave merge:** `cargo test --workspace --locked` and clippy.
- **Phase gate:** full suite green before `/gsd-verify-work`; no timed build is part of a test.

### Wave 0 Gaps
- [ ] `test-lib.sh` cases for the new `profile.sh` modes (stub arm scripts that write one row each; check the order, the output file, the refusal of a second run of the same pair).
- [ ] A test of the multi-pair stop rule (pure function: G values in, verdict out).
- [ ] A fixture for the helper pid and CPU lines.

## Security Domain

`security_enforcement` is on (ASVS level 1). This phase changes measurement scripts and, only if a cause shows, the put path. It adds no network service and no auth.

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | — |
| V3 Session Management | no | — |
| V4 Access Control | yes (local) | Sockets in a private folder (mode 0700, owner check), the helper refuses an owner socket folder that other users can open (owner.rs `open_folder`) |
| V5 Input Validation | yes | The scripts check numbers (`EXPECT_MIN`, `SAMPLE_*`) and refuse paths in the repo or in the owner's folders (`path_within`, `phys_any`) |
| V6 Cryptography | no | BLAKE3 is used only as a content hash; no change |
| V14 Configuration | yes | Each arm scrubs `SCCACHE_*`, `CCACHE_*`, `SLICECACHE_*` and uses its own config file |

### Known Threat Patterns for this phase

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| A measurement writes into the user's store or config | Tampering | Work folders under `$HOME/slicecache-measure/...`; the arm scripts refuse `~/.local/share/slicecache`, `~/Library/Caches`, `~/.cargo`, the repo |
| A measurement stops or uses the user's server on port 4226 | Denial of service | `lib.sh` refuses port 4226; the arms use Unix sockets in WORK |
| Cloned source runs build scripts | Elevation of privilege | Pinned tag or commit (SQLite `version-3.51.1`, abseil `c74b5ee…`, googletest `v1.18.0`, SliceFS `v2.8.2`); runs as the user, inside WORK |
| A row leaks a home path | Information disclosure | Row writers replace WORK and HOME; only SliceFS, SQLite and abseil (public) are measured |

## Sources

### Primary (HIGH confidence)
- Code read this session: `scripts/measure/{profile.sh,lib.sh,cmake-front.sh,rust-matrix.sh,client-time.sh,test-lib.sh}`, `crates/slicecache-measure/src/build_profile.rs`, `crates/slicecache-crsh/src/{server.rs,codec.rs,client.rs}`, `crates/slicecache/src/{ccache_helper.rs,ccache_helper/owner.rs,keep_alive.rs,daemon.rs,sccache_main.rs,config.rs,pending_log.rs}`, `crates/slicecache-core/src/{engine.rs,commit.rs}`, `third_party/sccache/src/compiler/rust.rs`, `third_party/sccache/src/util.rs`, `third_party/sccache/src/cache/cache_io.rs`, SliceFS `chunk-store/src/engine.rs` at `b09850e`.
- Data read this session: `docs/measurements/profile.md`, `docs/measurements/profile/slicefs.jsonl`, `docs/measurements/matrix/{c-cpp.md,rust.md,c-sqlite.jsonl}`, `docs/measurements/durability.md`, `.planning/research/ARCHITECTURE.md`, `.planning/phases/11-measurement-and-profile/11-06-SUMMARY.md`, `11-06-PLAN.md`, issue #161 (`gh issue view`).

### Secondary (MEDIUM confidence)
- ccache source at `master` (not the 4.14.3 tag): `src/ccache/storage/storage.cpp`, `src/ccache/storage/remote/helper.cpp`, `doc/remote_storage_helper_spec.md` (WebFetch).

### Tertiary (LOW confidence)
- None.

## Metadata

**Confidence breakdown:**
- Scripts and harness changes: HIGH (read this session).
- Pair rule and limits: MEDIUM (recommendations; policy).
- Causes of the gaps: MEDIUM for the sync part (Phase 11 numbers), LOW for H4 to H6 until the new row exists.
- RUST-01 conclusion: HIGH for the wall argument, MEDIUM for the CPU bound.

**Research date:** 2026-12-30
**Valid until:** 2027-01-30 (the code is stable; the numbers change with each release)
