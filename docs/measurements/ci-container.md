# A clean build in a CI container

This page shows how much time slicecache saves on a clean build in a Linux container, as a CI job does it. Measured on 2026-12-27.

## Result

With a warm cache, a clean build of the SliceFS workspace took **48% less time**: 458 s against 878 s, the averages of 3 pairs. The cache served all 318 compile steps.

| Run | slicecache | Build time | Hits | Misses |
|---|---|---|---|---|
| cache fill | on, empty cache | 964.4 s | 0 | 318 |
| pair 1 | off | 877.3 s | - | - |
| pair 1 | on | 435.5 s | 318 | 0 |
| pair 2 | off | 909.8 s | - | - |
| pair 2 | on | 523.5 s | 318 | 0 |
| pair 3 | off | 845.5 s | - | - |
| pair 3 | on | 415.8 s | 318 | 0 |

- **Off:** 877.5 s on average (845 to 910 s).
- **On, with a warm cache:** 458.3 s on average (416 to 524 s). That is 0.52 of the time with no cache, about 419 s less per build.
- **The first build with an empty cache** took about 10% more time than a build with no cache (964 s against 877 s). This is the cost of filling the cache.
- **What is left:** a warm build still takes about 7 to 8 minutes. This is work that the cache does not store. It is probably mostly the link step of the test programs and the build scripts. This part was not measured separately.

## What was measured

- **The build:** `cargo build --locked -q --workspace --all-targets` of the whole [SliceFS](https://github.com/o2alexanderfedin/slicefs) workspace, at `develop` commit `8513ab7`.
- **A cold build each time:** each run starts from a new `git clone --depth 1` and an empty target folder.
- **No download time:** the cargo registry and git caches are shared volumes, filled before the timed runs with `cargo fetch --locked`.
- **Time:** the wall time of the cargo build only (`date +%s%N` before and after).

## Setup

- **Container:** Linux x64 in Docker (OrbStack on an Apple Silicon Mac), limited to 4 CPUs and 6 GB of memory (`docker run --rm --cpus 4 --memory 6g`).
- **Image:** a CI runner image with Rust 1.100.0 (minimal profile, clippy, rustfmt), clang, lld and build-essential. slicecache is installed with its `install.sh`.
- **slicecache on:** `~/.cargo/config.toml` sets `build.rustc-wrapper` to the `sccache` program of slicecache, and `incremental = false`. The cache is on a Docker volume (`~/.cache`) that stays between runs. Before each "on" run: `sccache --zero-stats`. After the run, the hits and misses come from `sccache --show-stats`.
- **slicecache off:** `RUSTC_WRAPPER=` and `CARGO_BUILD_RUSTC_WRAPPER=` (empty), so rustc runs directly.
- **Order:** one run first to fill the cache, then 3 pairs, off and on in turns (off, on, off, on, off, on). The host was busy with other work. The turns put about the same load on both sides.

## Raw rows

Time of the start, run, mode, commit, build time in ms, hits, misses:

```text
21:30:00 cold-fill on  8513ab7 964388 0   318
21:55:10 pair1     off 8513ab7 877305 -   -
22:03:29 pair1     on  8513ab7 435549 318 0
22:19:36 pair2     off 8513ab7 909753 -   -
22:29:25 pair2     on  8513ab7 523515 318 0
22:54:08 pair3     off 8513ab7 845451 -   -
23:02:00 pair3     on  8513ab7 415828 318 0
```
