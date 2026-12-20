# slicecache inside sccache: SliceFS builds

Measured on 2026-12-19 with `scripts/measure/sccache-front.sh`: `cargo build --workspace --all-targets` on SliceFS, macOS. Other programs used many cores at the same time (load 40 to 140), so differences below about 15% mean nothing.

| Build | No cache | slicecache | sccache 0.21.0 with its disk cache |
|---|---|---|---|
| Clean build, empty cache | 128 s | 135 s | 122 s |
| Clean build after a change of commit, 3 commits | | 79, 78, 85 s | 71, 65, 76 s |
| Clean build, full cache, 3 builds | | 66, 79, 69 s | 73, 71, 60 s |
| The same in alternating order, 4 pairs | | 74, 63, 71, 87 s | 64, 62, 74, 89 s |
| CPU time of the server for these 4 builds | | 61 s | 48 s |
| Cache on disk, 329 entries | | 259 MiB | 304 MiB |

**slicecache is as fast as sccache here, and not faster.** The four commits are almost equal, so there is little for the chunk store to share.

## One edit, then a build

Three edits for each file, each a new private function.

| File | Incremental, no cache | slicecache, incremental off |
|---|---|---|
| `slicefs-cli/src/lib.rs` | 20, 12, 23 s | 18, 22, 21 s |
| `storage-engine/src/lib.rs` | 29, 58, 55 s | 74, 68, 57 s |

For repeated edits of one module, the incremental build of rustc is the better choice.

## Where the time goes when each lookup is a hit

All 320 lookups were hits, but the build still used about 950 s of CPU time, against about 1,620 s with no cache. sccache does not look up 258 of the 583 calls:

| Not cached | Calls |
|---|---|
| no crate type: mostly test programs | 187 |
| programs | 45 |
| proc macros | 13 |
| other | 13 |

- **Test programs are most of the rest.** Without `--all-targets` the build used about 80 s of CPU time, not about 950 s.
- **macOS checks each new program at its first start.** A trivial new program took 0.3 s at its first start and 0.00 s at the second. During builds, trivial build scripts took 12 s and more to run, probably because they wait in a queue for this check.

## With test programs in the cache

Measured on 2026-12-19 with phase 03.1, the same project and machine (load 45 to 85). "Off" is `SCCACHE_CACHE_LINKED=0`.

| Clean build | Off | On |
|---|---|---|
| Full cache, 3 pairs in alternating order | 71, 64, 68 s | 32, 31, 36 s |
| CPU time of cargo and rustc | about 950 s | about 56 s |
| Empty cache | 135 s (the table at the top) | 134 s |
| Cache on disk | 259 MiB (the table at the top) | 946 MiB |

- **Half the time.** All 552 lookups were hits. sccache still skips 25 of the 582 calls, 13 of them proc macros.
- **The server works more.** It used about 200 s of CPU time for each build with a full cache, after larger reads and writes brought this down from about 290 s. It reads and checks 3.6 GB of entries.
- **The store is larger.** The 3.6 GB of entries take 946 MiB.
- Three later builds with these larger reads and writes took 41, 27 and 28 s.
