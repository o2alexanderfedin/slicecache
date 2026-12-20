# Phase 1: aged-cache dedup measurement

## Why we measured this, and what we decided

slicecache promises to store and send the same bytes one time. That is only worth building if real build caches hold many repeated bytes. This phase checks that before we build the rest.

**Decision: go on.** On a real, aged sccache cache, the store needs 30% of the space that sccache uses.

| Cache | sccache on disk | Store, entries as written | Store, entries decoded first |
|---|---|---|---|
| Aged (real cache, several projects) | 8,604.8 MiB | 3,242.3 MiB (38%) | 2,621.6 MiB (30%) |
| Fresh (20 commits of one project) | 543.4 MiB | 528.5 MiB (97%) | 471.1 MiB (87%) |

Compare the sizes within a row: each row is the same files, stored in different ways. The sccache size is already compressed, and the store size includes its index. Do not compare the two rows as "old against new": the caches also differ in projects, toolchains and size, and we did not measure which of these causes the gap.

| Question | Answer | Reason |
|---|---|---|
| Is chunk dedup needed, or is it enough to skip identical files? | Chunk dedup is needed | Identical files are only 3.3 MiB of the aged cache |
| Decode sccache entries before chunking? | Yes | The store is 19.1% smaller (aged) and 10.9% smaller (fresh). It costs more CPU time and memory |
| Which chunk size? | Keep the default, 4/8/32 KiB | It is within 1.2% of the smallest store in all four cases |

**Warning.** On 20 nearby commits of one project the store is only 13% smaller. For one small project, disk space alone is a weak reason to use slicecache.

**Not shown here.** We did not measure build speed or transfer between machines. Phase 5 (two machines on a LAN) tests whether a fetch from a peer is faster than a new compile.

The rest of this report is the evidence.

## Key figures

We stored two sccache caches in SliceFS stores and measured the stored size. The fresh cache (20 SliceFS commits, 454 files, 543.4 MiB) stores at 0.973 of its original size as sccache wrote it, and at 0.867 when the zstd members are decoded first (profile 4/8/32, zstd level 1, apparent size). The aged cache (7,413 files, 8,604.8 MiB) stores at 0.377 as written and at 0.305 decoded. So decoding before chunking makes the store 19.1% smaller on the aged cache and 10.9% smaller on the fresh cache. In as-written mode the gain is almost all chunk dedup: on the aged cache 5,392.0 MiB come from chunk dedup, against 3.3 MiB of whole-entry duplicates and 8.9 MiB of compression. In decoded mode compression also counts (aged: 6,810.3 MiB of compression and 30,086.7 MiB of chunk dedup). No profile is smallest everywhere (as written: 2/4/16 on the aged cache; decoded: 4/8/32 on the aged cache and 16/64/256 on the fresh cache), but 4/8/32 is within 1.2% of the smallest store in all four cases. Zstd level 3 instead of level 1 makes the aged decoded store 1.9% smaller. Compiling the same commit twice does not give byte-identical sccache entries (138 of 387 differ), but the entries differ only in the order of their zip members. The aged cache is less controlled than the fresh one, and all timings are indicative.

## What was measured

**Fresh cache.** Twenty consecutive first-parent commits of SliceFS `develop`, from `9894f99b` to `7cc309de`. The tree of `7cc309de` equals the tree of tag v2.7.0. The context file said `main`. We used `develop` because the local `main` is stale and its first-parent history jumps one release per merge. Seven steps added no file to the cache: steps 3 (`9c15fff0`), 5 (`9075fd26`), 11 (`ac48d369`), 12 (`d458cfb7`), 15 (`ea3e34cc`), 16 (`a41acd08`) and 19 (`1b5c638d`). All builds ran at one fixed clone path (`~/slicecache-measure/slicefs-fill`) with rustc 1.100.1 and sccache 0.20.1, with the command `cargo build --workspace --all-targets`, a persistent `target/` between commits, and this environment: `CARGO_INCREMENTAL=0`, `RUSTC_WRAPPER=sccache`, `SCCACHE_CACHE_SIZE=50G`, `SCCACHE_IDLE_TIMEOUT=0`, and a dedicated sccache server on port 4297. The cache was empty at the start.

**Aged cache.** A snapshot of `~/Library/Caches/Mozilla.sccache`, taken on 2026-12-18 at 09:23:22Z with an APFS clone (see `aged-snapshot.json`). It holds the entries of several projects and toolchains, so it is less controlled than the fresh cache. It is not 20 commits of one project, and its numbers must not be read that way. The original was only read. Its size before and after the snapshot was the same: 7,413 files and 9,022,796,929 bytes (without the two `CACHEDIR.TAG` files).

**Modes.** `raw` stores each file as sccache wrote it (a zip whose members hold zstd frames). `decoded` decodes the zstd frames, re-packs the entry as a zip with stored members, and stores that. A file that is not a zip passes through unchanged. A file that fails to decode is stored as it is and counted. No file failed to decode in either cache.

**Profiles and level.** Chunk profiles MIN/AVG/MAX in KiB: 2/4/16, 4/8/32 (the SliceFS default) and 16/64/256. The zstd level of the store is 1 (the SliceFS default) in all runs, plus one extra run at level 3 (the level sccache uses) for the aged cache, decoded, 4/8/32.

**Tool.** `slicecache-measure`, tree `9e4c7f735469d068544bd985a4eb0bafce5b4a89` in all 13 runs, with no uncommitted change. The fresh runs used commit `8afa9f214dae9e19d3287506457656a46366c949` and the aged runs used commit `b931141636b3f91942a0da184e75220068f505d6`. Only the scripts and the fresh JSON differ between the two commits, so the tool code is the same. The tool uses SliceFS tag v2.7.0, which is commit `223f7a6683e9b4049b92f84efdd6920f4154e3c0` (`0bb40719...` is the annotated tag object).

## How the figures are defined

The tool computes this chain for each run. Every term is computed, none is estimated.

- A: original bytes of the cache (all files except `CACHEDIR.TAG`).
- B: logical bytes, the bytes given to the store in this mode (in raw mode B equals A).
- C: whole-entry duplicates, files whose BLAKE3 hash of the mode bytes was seen before (count and bytes). A second figure, the canonical duplicates, hashes the entry with its members sorted by name, so entries that differ only in member order count as equal.
- D: chunk references, unique chunks and unique chunk bytes.
- E: chunk dedup saving, (B - C bytes) - D unique chunk bytes.
- F: manifest bytes, the size of the SliceFS manifest nodes (all object bytes minus D unique chunk bytes). They are shown on their own.
- G: compression saving, raw bytes minus stored bytes over all objects.
- H: stored payload, the sum of stored object bytes (D + F - G).
- I: index, the pack tables and tails: 46 bytes per object plus 56 bytes per pack. The `lock-*` files are zero bytes. There is no other index file.
- J: apparent store size, H + I, the sum of file lengths in the store directory.
- K: allocated store size, the sum of `st_blocks` times 512 over regular files. Directories are not counted. `du -sk` also counts directories, so the "store du MiB" column is a little larger.
- L: ratios, always against A. In decoded mode the ratio against B is shown only as "apparent/logical", and B is shown only as the logical size, because decoding would otherwise make the store look better than it is.

The store always tries zstd for each object and keeps the result only when it saves at least 1/16 of the size. So compression cannot be switched off, but the pack tables give the raw size, the stored size and the zstd flag of every object, so the compression figure is exact.

## Results

<!-- tables:begin -->
### Inputs

| cache | files counted | zip | passthrough | skipped | decode failed (decoded mode) | original MiB | original allocated MiB | input digest |
|---|---|---|---|---|---|---|---|---|
| fresh | 454 | 387 | 67 | 2 | 0 | 543.4 | 544.3 | 350a6cc47435 |
| aged | 7413 | 7057 | 356 | 2 | 0 | 8604.8 | 8618.7 | 803a885b63dc |

### Fill steps (fresh cache)

| step | commit | rc | seconds | files after | MiB after |
|---|---|---|---|---|---|
| 1 | 9894f99b | 0 | 146 | 386 | 255.3 |
| 2 | b3454fd9 | 0 | 69 | 394 | 285.2 |
| 3 | 9c15fff0 | 0 | 1 | 394 | 285.2 |
| 4 | 76334b66 | 0 | 30 | 396 | 297.6 |
| 5 | 9075fd26 | 0 | 1 | 396 | 297.6 |
| 6 | b647df51 | 0 | 30 | 398 | 310.0 |
| 7 | 04e794e2 | 0 | 70 | 406 | 340.1 |
| 8 | 3b900c48 | 0 | 34 | 408 | 352.6 |
| 9 | 9deb6af5 | 0 | 79 | 416 | 388.1 |
| 10 | e122c6b1 | 0 | 81 | 424 | 421.0 |
| 11 | ac48d369 | 0 | 1 | 424 | 421.0 |
| 12 | d458cfb7 | 0 | 1 | 424 | 421.0 |
| 13 | 997afe7b | 0 | 74 | 432 | 452.3 |
| 14 | b177d260 | 0 | 35 | 434 | 465.3 |
| 15 | ea3e34cc | 0 | 1 | 434 | 465.3 |
| 16 | a41acd08 | 0 | 1 | 434 | 465.3 |
| 17 | 9ed25e19 | 0 | 75 | 441 | 496.4 |
| 18 | 763f885c | 0 | 30 | 443 | 509.3 |
| 19 | 1b5c638d | 0 | 14 | 443 | 509.3 |
| 20 | 7cc309de | 0 | 70 | 454 | 543.4 |

### fresh: separated figures

| mode | profile | zstd | logical MiB | whole-entry dups | whole-entry dup MiB | canonical dups | canonical dup MiB | chunk dedup saving MiB | manifest MiB | compression saving MiB | zstd objects / objects |
|---|---|---|---|---|---|---|---|---|---|---|---|
| raw | 2/4/16 | 1 | 543.4 | 1 | 0.0 | 1 | 0.0 | 20.1 | 4.1 | 1.1 | 905 / 101704 |
| raw | 4/8/32 | 1 | 543.4 | 1 | 0.0 | 1 | 0.0 | 18.1 | 2.0 | 1.1 | 533 / 51287 |
| raw | 16/64/256 | 1 | 543.4 | 1 | 0.0 | 1 | 0.0 | 12.6 | 0.3 | 0.8 | 223 / 7697 |
| decoded | 2/4/16 | 1 | 2242.4 | 1 | 0.0 | 1 | 0.0 | 654.2 | 14.3 | 1115.3 | 267483 / 270513 |
| decoded | 4/8/32 | 1 | 2242.4 | 1 | 0.0 | 1 | 0.0 | 602.3 | 7.3 | 1182.3 | 137022 / 138183 |
| decoded | 16/64/256 | 1 | 2242.4 | 1 | 0.0 | 1 | 0.0 | 445.2 | 1.0 | 1330.1 | 20078 / 20381 |

### fresh: sizes

| mode | profile | zstd | stored payload MiB | index MiB | apparent MiB | allocated MiB | store du MiB | apparent/orig | allocated/orig | apparent/logical | max RSS MiB | seconds |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| raw | 2/4/16 | 1 | 526.2 | 4.5 | 530.7 | 530.7 | 530.7 | 0.977 | 0.977 | 0.977 | 536.8 | 9.4 |
| raw | 4/8/32 | 1 | 526.2 | 2.3 | 528.5 | 528.5 | 528.5 | 0.973 | 0.973 | 0.973 | 519.3 | 7.9 |
| raw | 16/64/256 | 1 | 530.2 | 0.3 | 530.6 | 530.6 | 530.6 | 0.976 | 0.977 | 0.976 | 447.1 | 7.1 |
| decoded | 2/4/16 | 1 | 487.1 | 11.9 | 499.0 | 499.0 | 499.0 | 0.918 | 0.918 | 0.223 | 1379.3 | 43.4 |
| decoded | 4/8/32 | 1 | 465.0 | 6.1 | 471.1 | 471.1 | 471.1 | 0.867 | 0.867 | 0.210 | 1741.8 | 63.9 |
| decoded | 16/64/256 | 1 | 468.1 | 0.9 | 469.0 | 469.1 | 469.1 | 0.863 | 0.863 | 0.209 | 1486.5 | 36.9 |

### aged: separated figures

| mode | profile | zstd | logical MiB | whole-entry dups | whole-entry dup MiB | canonical dups | canonical dup MiB | chunk dedup saving MiB | manifest MiB | compression saving MiB | zstd objects / objects |
|---|---|---|---|---|---|---|---|---|---|---|---|
| raw | 2/4/16 | 1 | 8604.8 | 135 | 3.3 | 135 | 3.3 | 5465.2 | 50.1 | 10.0 | 10454 / 615178 |
| raw | 4/8/32 | 1 | 8604.8 | 135 | 3.3 | 135 | 3.3 | 5392.0 | 27.8 | 8.9 | 6684 / 320222 |
| raw | 16/64/256 | 1 | 8604.8 | 135 | 3.3 | 135 | 3.3 | 4940.8 | 4.7 | 5.4 | 1983 / 59690 |
| decoded | 2/4/16 | 1 | 39415.2 | 135 | 11.2 | 135 | 11.2 | 30497.6 | 133.3 | 6368.0 | 1459017 / 1483137 |
| decoded | 4/8/32 | 1 | 39415.2 | 135 | 11.2 | 135 | 11.2 | 30086.7 | 80.9 | 6810.3 | 754795 / 766807 |
| decoded | 4/8/32 | 3 | 39415.2 | 135 | 11.2 | 135 | 11.2 | 30086.7 | 80.9 | 6860.5 | 754804 / 766807 |
| decoded | 16/64/256 | 1 | 39415.2 | 135 | 11.2 | 135 | 11.2 | 28550.4 | 14.8 | 8035.3 | 117811 / 122922 |

### aged: sizes

| mode | profile | zstd | stored payload MiB | index MiB | apparent MiB | allocated MiB | store du MiB | apparent/orig | allocated/orig | apparent/logical | max RSS MiB | seconds |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| raw | 2/4/16 | 1 | 3176.4 | 27.0 | 3203.4 | 3203.5 | 3203.5 | 0.372 | 0.372 | 0.372 | 1004.2 | 91.9 |
| raw | 4/8/32 | 1 | 3228.3 | 14.1 | 3242.3 | 3242.5 | 3242.5 | 0.377 | 0.377 | 0.377 | 1131.2 | 75.4 |
| raw | 16/64/256 | 1 | 3660.0 | 2.6 | 3662.6 | 3662.9 | 3662.9 | 0.426 | 0.426 | 0.426 | 1141.9 | 58.5 |
| decoded | 2/4/16 | 1 | 2671.7 | 65.1 | 2736.8 | 2736.9 | 2736.9 | 0.318 | 0.318 | 0.069 | 4958.9 | 504.3 |
| decoded | 4/8/32 | 1 | 2587.9 | 33.6 | 2621.6 | 2621.7 | 2621.7 | 0.305 | 0.305 | 0.067 | 2872.1 | 721.4 |
| decoded | 4/8/32 | 3 | 2537.7 | 33.6 | 2571.4 | 2571.5 | 2571.5 | 0.299 | 0.299 | 0.065 | 3109.0 | 447.4 |
| decoded | 16/64/256 | 1 | 2833.2 | 5.4 | 2838.6 | 2838.8 | 2838.8 | 0.330 | 0.330 | 0.072 | 3663.3 | 388.3 |

### Decoded members by kind (4/8/32, zstd 1)

| cache | kind | members | stored MiB | decoded MiB |
|---|---|---|---|---|
| fresh | obj | 71 | 2.1 | 6.2 |
| fresh | rlib | 314 | 438.2 | 1935.4 |
| fresh | rmeta | 316 | 101.8 | 299.4 |
| fresh | stderr | 314 | 0.1 | 0.2 |
| aged | obj | 376 | 10.3 | 34.6 |
| aged | rlib | 3970 | 5460.8 | 29202.9 |
| aged | rmeta | 6681 | 3123.2 | 10165.1 |
| aged | stderr | 6661 | 1.3 | 3.5 |

### Re-encode check (decoded, 4/8/32, zstd 1)

| cache | checked members | identical members | identical share |
|---|---|---|---|
| fresh | 1015 | 1015 | 1.000 |
| aged | 17688 | 17688 | 1.000 |

### Determinism (MEAS-04)

| item | value |
|---|---|
| commit | 7cc309de |
| keys a | 387 |
| keys b | 387 |
| keys only a | 0 |
| keys only b | 0 |
| byte-identical | 249 |
| differ | 138 |
| order_only | 138 |
| header_only | 0 |
| member_bytes_differ | 0 |
| member_set_differ | 0 |
| non_zip_differ | 0 |
| unreadable | 0 |
| summary verdict | keys_equal_bytes_differ |
<!-- tables:end -->

Reading the tables. On the fresh cache the as-written store is almost as large as the original (0.973), because the entries hold zstd frames that chunk dedup and the store's own zstd barely reduce; decoded mode reaches 0.867. On the aged cache the as-written store is already 0.377, and decoded mode reaches 0.305. The whole-entry duplicate figure is small in every run (1 file on the fresh cache; 135 files on the aged cache, 3.3 MiB as written and 11.2 MiB decoded); the canonical figure equals it in every run, so member order hid no duplicate inside one cache. The profile 2/4/16 has the smallest store for the aged cache as written, 4/8/32 for the aged cache decoded and the fresh cache as written, and 16/64/256 for the fresh cache decoded; the index of 2/4/16 is about twice the index of 4/8/32, and the index of 16/64/256 is about one fifth to one sixth of it. All 17,688 members of the aged cache and all 1,015 members of the fresh cache decode and then re-encode at zstd level 3 to the exact stored frame (identical share 1.000). The table "Decoded members by kind" shows that the `rlib` members hold most of the bytes.

## Plain size of the fresh cache (MEAS-01)

The fresh cache holds 454 files with 569,744,490 apparent bytes (543.4 MiB), 570,703,872 allocated bytes and 557,336 KiB by `du -sk` (`fill-summary.json`). The shell figure and the tool agree: the tool's original bytes are 569,744,490 and its original allocated bytes are 570,703,872 in every fresh run, and its file count is 454 (387 zip entries, 67 other files, and 2 `CACHEDIR.TAG` files that are not counted).

## Determinism (MEAS-04)

No: compiling the same commit twice does not give byte-identical sccache entries. Commit `7cc309de` was built twice at one clone path with one toolchain, each time from a removed `target/` into an empty cache. Both caches hold the same 387 keys (0 keys only in one of them). 249 entries are byte-identical and 138 differ. The member-level comparison gives the verdict `order_only` for all 138: each differing entry holds the same members with the same stored bytes, and only the order of the zip members differs (`.rmeta` and `.rlib` swap places). The cause is in sccache 0.20.1: it keeps the Rust outputs of a compile in a `HashMap` (`src/compiler/rust.rs`) and writes them in its iteration order, and that order is random per map. The compiler output is deterministic in this setting. For whole-entry duplicates this means that a count by file hash misses entries that are equal member by member. The canonical figure counts them; it found no extra duplicate in either cache, because one cache holds each key once. The count of 138 changes from run to run (an earlier probe gave 124). The scope is one commit, one clone path, one toolchain and one machine.

## Notes and limits

- **Timings are indicative.** The machine was busy: the load average was 77 to 116 during the fill and about 31 to 40 at the start of the matrix runs. The fresh runs used 4 parallel jobs and the aged runs used 2 (`parallel_jobs` in each run file). The aged decoded runs took 388 to 721 s and the aged raw runs 58 to 92 s. Sizes are the result of this phase, not time.
- **The aged cache is less controlled.** It mixes projects and toolchains, so part of its dedup likely comes from the same crates built under different keys.
- **Level bias.** The level-1 store of the aged decoded 4/8/32 run is 2,748,915,725 bytes; the level-3 store is 2,696,300,818 bytes, which is 52,614,907 bytes (1.9%) smaller.
- **Memory.** The highest peak resident set size was 4.84 GiB (`aged-decoded-2-4-16-z1`); the aged decoded 4/8/32 level-1 run peaked at 2.80 GiB, the aged raw runs at about 1 GiB, and the fresh decoded runs at 1.3 to 1.7 GiB. This is the peak of the whole process, not the size of the largest entry. We did not look for the cause.
- **Snapshot.** The aged cache was cloned once with `cp -cRp` (method `clone`, no extra space). All seven aged runs read that one snapshot. The original had 7,413 files and 9,022,796,929 bytes before the snapshot, after the snapshot and after all runs.
- **Fill.** The fill record keeps the sccache statistics of the last server session only (`stats_scope`).
- **Delete the data.** The large data lives outside the repository in `~/slicecache-measure` (about 23 GB of stores, the 8.4 GB snapshot, the fresh cache, two build clones and the logs). To remove all of it, run `rm -rf ~/slicecache-measure`. The snapshot is a clone, so this does not touch the original aged cache.

## What this means for the design

- Decoding before chunking pays in size: the store is 19.1% smaller on the aged cache and 10.9% smaller on the fresh cache at 4/8/32 (apparent bytes). It costs more work: the aged decoded 4/8/32 run took 721 s against 75 s for the raw run (busy machine, indicative) and 2.8 GiB peak memory against 1.1 GiB.
- Profile 4/8/32 is at most 1.2% above the smallest store in the four cases, with an index of 4.5 MiB (raw) or 13.3 MiB (decoded) per stored GiB. Profile 2/4/16 has a smaller store only for the aged cache as written (1.2% smaller) and costs 8.7 MiB (raw) and 24.9 MiB (decoded) of index per stored GiB. Profile 16/64/256 is 13.0% (raw) and 8.3% (decoded) larger than 4/8/32 on the aged cache.
- A member-order normalizer is not needed for the sizes measured here: the canonical duplicate count equals the plain count in both caches. It would be needed to make entries byte-stable, for example to compare or sign whole entries between two machines that built the same crate (138 of 387 entries differed in order).
- All 17,688 aged members and all 1,015 fresh members re-encode at zstd level 3 to the exact stored zstd frame, so a decoded member can be turned back into the frame sccache wrote.
- The index is the pack tables: 46 bytes per object plus 56 bytes per pack, and no other index file. An action index of about 100 bytes per entry is small next to it.

## How to reproduce

Run these commands in order from the repository root (they use the toolchain pinned in `rust-toolchain.toml` and sccache 0.20.x):

1. `scripts/measure/fill-sccache.sh` builds the 20 commits into the fresh cache.
2. `scripts/measure/determinism.sh --fresh` builds one commit twice into two empty caches.
3. `cargo build --release --locked -p slicecache-measure`, then `target/release/slicecache-measure compare --a ~/slicecache-measure/det/cache-a --b ~/slicecache-measure/det/cache-b --json docs/measurements/phase-01-dedup/determinism-compare.json`.
4. `scripts/measure/run-matrix.sh --cache fresh` runs the six fresh cells.
5. `scripts/measure/run-matrix.sh --cache aged --jobs 2` takes the snapshot and runs the seven aged cells.
6. `scripts/measure/render-tables.sh docs/measurements/phase-01-dedup` prints the tables of this report.

The environment variable `SLICECACHE_MEASURE_ROOT` sets the data root for large data (default `~/slicecache-measure`). The scripts refuse a data root that is `/`, your home directory, inside the repository or inside the aged cache, and they delete only below the data root. The matrix runner is resumable: run the same command again after an interruption.

## Requirements covered

- MEAS-01 (plain size of a fresh cache): section "Plain size of the fresh cache (MEAS-01)", and the table "Inputs".
- MEAS-02 (stored size in both modes, both caches): sections "Key figures" and "Results", tables "sizes" for each cache.
- MEAS-03 (separate figures: whole-entry duplicates, chunk dedup, compression; apparent, allocated and index size): section "How the figures are defined" and tables "separated figures" and "sizes".
- MEAS-04 (is the same input compiled twice byte-identical, and why not): section "Determinism (MEAS-04)" and the determinism table.
