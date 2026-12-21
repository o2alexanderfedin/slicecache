# Sharing across folders: a second SliceFS clone

**The target was not reached.** The second clone got 422 of 564 cacheable compiles from the cache. The target is at least 520. Most of the gap (97 compiles) comes from one proc macro, `rustversion`, and the crates that depend on it. The rest is in the expected `env!` class and in 3 crates that the store guard refuses. Even with the `rustversion` chain fixed, the result would be 519. The phase waits for a decision.

hits: 422 of 564

## Method

Measured on 2026-12-20 with `scripts/measure/share-across-folders.sh`, macOS, SliceFS at `e510f3ae`. Two clones, `ca` and `cbbbbb`. Each clone has its own `target/`. The store, socket, config and sccache folders are in `WORK`, so no group, peer or live store is used. Both builds ran `cargo build --locked --workspace --all-targets` with `CARGO_INCREMENTAL=0`, and the server wrote a debug log. Other programs used many cores (load about 40), and the debug log costs time, so the times are only a rough guide.

| Build | Hits of 564 | Real time |
|---|---|---|
| Second clone, before this phase (CONTEXT) | 290 | 112 s |
| Same folder again (CONTEXT) | 564 | 39 s |
| First clone now, empty store | 0 | 171 s |
| Second clone now | 422 | 135 s |

## Misses of the second clone (142)

| Class | Compiles | Cause |
|---|---|---|
| `rustversion` chain | 97 (2 libraries direct, 9 libraries and 86 test programs after them) | See below |
| Test programs that hold their folder through `env!` | 35 | Expected (D-03) |
| Libraries with an env-dep that holds the clone folder | 7: `aws_types`, `crc32c`, `ref_cast`, `serde`, `serde_core`, `serde_json`, `thiserror` | Expected (D-03); probably `OUT_DIR` of a build script. Their rlibs were identical in both clones |
| Not stored in either clone: the store guard refused them | 3: `blake3`, `ring`, `zstd_sys` | See below |

**The `rustversion` chain.** `rustversion` is a proc macro. Its `.rustc` metadata section differs between the clones; it is the only one of the 14 proc macros where it does. sccache does not cache proc macros, so their compile gets no `--remap-path-prefix`. Probably `rustversion` includes a file from its `OUT_DIR` (in the target folder), so its metadata holds the target folder. `arc_swap` and `num_enum` take it as an extern, so their keys differ. Their rlibs then differ too (32 bytes in the `arc_swap` metadata), and the change goes on through `fuser`, `slicefs`, `slicefs_cli`, the `aws_*` crates and `storage_s3` to 86 test programs. The CONTEXT measurement did not show this, because its wrapper (`wrap2.sh`) added the remap to every rustc call, also to proc macros.

**The guard refusals.** The rlibs of `blake3`, `ring` and `zstd_sys` hold the folder of the crate in the cargo registry (4, 42 and 37 matches), which is the project folder of these compiles. They do not hold the target folder. The C code that `cc` builds into them has this path. The guard refused them in **both** clones, also in the first one, so they are not stored at all. With CACHE_VERSION 7 they were stored. This is a regression for builds in one folder too. No program was refused.

## Output path check

0 files in the target folder of the second clone hold the path of the first clone.

## lldb

Not done on a SliceFS program in this run: the target folders were removed after the gap was found. The integration test `a_program_from_another_folder_names_lines_inside_the_project` checks it on a small project: lldb started in the project folder resolves `it.rs:2`, and from another folder the breakpoint stays pending.

## Possible next steps (a decision of the owner)

- Add the remap to proc-macro compiles too, which sccache does not cache. This changes no key, but it changes compiles that this phase did not plan to touch.
- Let the guard accept an output that holds only the registry folder of the crate, or treat that folder in another way. This changes what is stored.
- Both are needed to reach 520 on this project: 564 − 42 (env-dep) = 522 when the other two classes are gone.
