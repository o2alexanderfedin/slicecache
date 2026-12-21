# Summary 03: slicecache as the storage of sccache

Built directly, with no plan files. The decision of 2026-12-19 replaced the planned WebDAV route: slicecache implements the `Storage` trait of sccache in one process, with no HTTP.

- `slicecache-sccache` puts the `Cache` trait behind the `Storage` trait. The composition root injects it.
- Our fork of sccache 0.21.0 is the submodule `third_party/sccache`. It lets a program pass its own storage in, and lets a storage ask for entries that are not compressed.
- The review (`03-REVIEW.md`) found 15 faults, and all are fixed.

## Daily use (SCC-05)
- **slicecache:** on since 2026-12-19, with an installed copy in `~/.local/share/slicecache` and a local `.cargo/config.toml` that is not in git. `RUSTC_WRAPPER= cargo build` turns it off for one build.
- **SliceFS:** not yet. The owner sets it up in that clone.

| Clean build of slicecache with its tests, one run each | Time |
|---|---|
| No cache | 53 s |
| Empty cache | 58 s |
| Full cache | 14 s (312 hits, 3 misses) |

The 508 entries after these builds and one clippy run have 1,246 MB and use 321 MB of disk. There were no errors.
