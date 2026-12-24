# Rust matrix: SliceFS v2.8.2

One run of `cargo build --locked --workspace --all-targets` of [SliceFS](https://github.com/o2alexanderfedin/slicefs) at tag `v2.8.2` (commit `94e990e0`) per setup and step. All builds ran one time, back to back, on 2026-12-24 (UTC), on one Mac (macOS, x86_64, 32 threads) and on the two OrbStack Linux machines on that Mac. Another agent built C/C++ projects on the same Mac at the same time, so the Mac had about 8 build jobs from us and more from other work. The load is in each row. Compare the times between the setups of one table only. They are not benchmarks.

Raw rows: [rust-slicefs.jsonl](rust-slicefs.jsonl). Script: [`scripts/measure/rust-matrix.sh`](../../../scripts/measure/rust-matrix.sh); the two machines: `scripts/measure/cmake-peer.sh rust-peer`.

## Setups

All setups:

- Rust 1.100.1 (`RUSTUP_TOOLCHAIN=1.100.1`), because SliceFS has no `rust-toolchain.toml`.
- `cargo -j 4` at `nice 15`. The tests ran with `-j 4` and `--test-threads=4`.
- `CARGO_INCREMENTAL=0` and an explicit `RUSTC_WRAPPER` (empty for no cache), because the user's `~/.cargo/config.toml` has a wrapper.
- The target folder is `target` in the folder of each build (`CARGO_TARGET_DIR`), so the root of the folder covers it.
- `cargo fetch --locked` ran before the timed builds.
- A cache server starts fresh for each build. It runs in the foreground of `/usr/bin/time`, so the CPU time is the build command plus the server.

The setups:

- **no cache**: `RUSTC_WRAPPER` empty.
- **slicecache**: `RUSTC_WRAPPER` = the `sccache` of this repository (sccache 0.21.0 with the slicecache store), commit `862fe82` (the scripts are from `9a5ba7d` and `53d8919`, with the same program code). It has its own `SLICECACHE_STORE`, a store limit of 200 GiB and no group key on the Mac. It sets `SCCACHE_BASEDIRS` itself to the folder of each compile. On macOS it also caches linked programs (tests, binaries).
- **plain sccache**: stock sccache 0.21.0 (the same version as our fork). `SCCACHE_DIR` in the work folder, `SCCACHE_CONF` = an empty file, its own `SCCACHE_SERVER_UDS`, `SCCACHE_CACHE_SIZE=200G`, and `SCCACHE_BASEDIRS` = the root of the folder of each build, for the server and for cargo. This is its documented setup for a second folder. It does not cache linked programs.

The steps:

- **cold**: an empty cache and a new target folder.
- **warm**: the same build again in the same folder, with a new target folder.
- **folder**: a `git worktree` of the same commit at another path (another length), with a new target folder.
- **peer** (Linux only, slicecache only): machine A builds cold and fills its store. Machine B has an empty store and the same group key, and builds in a folder at another path. Plain sccache has no peer step: it needs a cache server for that.

"Not cacheable" is the sccache counter of calls that it does not cache. For plain sccache it is 245 more than for slicecache (270 against 25), the same as the 245 more hits of slicecache (565 against 320): these are the links. This is a difference of counters, not a count of the links. Cache on disk is `du -sk` of the store or of `SCCACHE_DIR` after the server stopped. Only the cold and warm values hold build entries only. The plain sccache value of the folder step (386 MiB) also holds the entries of the 33 crates that the test run after its warm build compiled. The slicecache store at its folder step holds build entries only. So do not compare the two folder values.

## Mac (macOS, x86_64)

| Setup | Step | Hits | Misses | Not cacheable | Wall (s) | CPU (s): all = build + server | Cache on disk | Load (1 min) before → after | Tests |
|---|---|---|---|---|---|---|---|---|---|
| no cache | - | - | - | - | 482 | 1,599 = 1,599 + 0 | - | 39.1 → 33.1 | - |
| slicecache | cold | 0 | 565 | 25 | 689 | 1,726 = 52 + 1,675 | 1,028 MiB | 31.9 → 49.3 | - |
| slicecache | warm | **565** | 0 | 25 | 116 | **233** = 45 + 188 | 1,028 MiB | 31.5 → 27.4 | 614 passed, 0 failed |
| slicecache | folder | **530** | 35 | 25 | 74 | **334** = 50 + 284 | 1,090 MiB | 22.0 → 25.0 | 614 passed, 0 failed |
| plain sccache | cold | 0 | 320 | 270 | 278 | 1,773 = 1,056 + 717 | 264 MiB | 20.2 → 67.2 | - |
| plain sccache | warm | 320 | 0 | 270 | 182 | 1,214 = 1,125 + 88 | 264 MiB | 64.1 → 62.0 | 614 passed, 0 failed |
| plain sccache | folder | 309 | 11 | 270 | 243 | 1,433 = 1,135 + 299 | 386 MiB | 27.8 → 66.3 | 614 passed, 0 failed |

## Two Linux machines (OrbStack slicecache-a and slicecache-b, x86_64)

| Machine | Setup | Step | Hits | Misses | Not cacheable | Wall (s) | CPU (s): all = build + server | Store on disk | From the peer | Load in the machine / of the Mac (1 min), after |
|---|---|---|---|---|---|---|---|---|---|---|
| A | slicecache | cold | 0 | 318 | 270 | 288 | 1,559 = 890 + 669 | 244 MiB | - | 12.2 / 35.7 |
| B | slicecache | peer | **318** | 0 | 270 | **169** | **926** = 848 + 78 | 244 MiB | 227 MB received for 1,474 MB of entries (15%), 0 bad chunks | 11.0 / 33.4 |
| B | no cache | - | - | - | - | 345 | 1,244 = 1,244 + 0 | - | - | 9.7 / 23.5 |

On Linux sccache does not cache links, so 318 entries are cacheable (565 on macOS).

## What the numbers show

- Same folder again: slicecache got all 565 entries from the cache, the compiles and (from the counters) 245 linked programs. Plain sccache got all 320 compiles, but linked the programs itself. So the warm build used 233 s of CPU with slicecache and 1,214 s with plain sccache (1,599 s with no cache).
- Second folder: slicecache got 530 of 565 entries (35 misses), and plain sccache 309 of 320 (11 misses) with `SCCACHE_BASEDIRS`. The CPU time was 334 s against 1,433 s.
- Disk: the slicecache store is about 4 times larger than the plain sccache folder (1,028 MiB against 264 MiB after cold). It also keeps the linked programs (3,845 MB of entries in total, with the compiles), and plain sccache keeps no programs. So this table does not compare the same content.
- Cold: both caches used a little more CPU than no cache (1,726 s and 1,773 s against 1,599 s). The wall times changed with the load of the Mac (20 to 67), so they do not show which cache is faster.
- Peer: machine B with an empty store got all 318 entries from machine A, in a folder at another path. It received 227 MB for 1,474 MB of entries, with 0 bad chunks. The build took 169 s and 926 s of CPU, against 345 s and 1,244 s with no cache on B.

## How the run went

- The tests: the full SliceFS suite takes much more than 10 minutes at 4 threads. It ran after the slicecache warm build and was stopped after 887 s. All other test runs used a fixed subset: `cargo test -p chunk-store -p metadata -p object-core -p pools -p prolly --tests` (37 test programs). The row of the slicecache warm build gives the counts of these 37 programs from the log of the stopped full suite. All of them had finished, with 614 passed, 0 failed and 8 ignored, the same as in the other runs. The full-suite counts up to the stop are in the row as `tests_full_suite_stopped`.
- Each test run compiled 33 crates again, because `-p` selects other features than `--workspace`. These compiles are not in the rows of the builds: each test run has its own server.
- Tool versions: rustc 1.100.1 and cargo 1.100.1 on all machines (the same toolchain line on A and B), sccache 0.21.0 in both cache setups.

To run it again (Mac, then the two machines; the VMs need the lock of the measurement):

```sh
WORK=/path/to/work PLAIN_SCCACHE=/path/to/stock/sccache \
  scripts/measure/rust-matrix.sh toolchain nocache cold warm folder plain-cold plain-warm plain-folder
scripts/measure/cmake-peer.sh provision && scripts/measure/cmake-peer.sh rust-peer && scripts/measure/cmake-peer.sh cleanup
```
