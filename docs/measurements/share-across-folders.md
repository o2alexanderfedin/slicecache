# Sharing across folders: a second SliceFS clone

A worktree or a clone in another folder is the same case as the project on another machine. sccache handles that with `SCCACHE_BASEDIRS`, so slicecache uses it: its `sccache` sets `SCCACHE_BASEDIRS` to the folder of each compile. A clean build of a second SliceFS clone then got 529 of its 564 cacheable compiles from the cache, in 53 s (the first clone: 165 s). Without it, the clone got 290.

hits: 529 of 564

## Method

Measured on 2026-12-21 with `scripts/measure/share-across-folders.sh` on macOS 26.2, Intel Xeon W-3245 (32 threads), SliceFS at `e510f3ae`. Other programs used many cores (load 70), and both builds wrote a debug log, so the times are only a rough guide. The last run was after the fixes that six verifications asked for (several folders in `SCCACHE_BASEDIRS`, a folder inside an `env!` value, a moved target folder, a library path with `..`, a symlink before `..`, a `+verbatim` static library), and after the check of `OUT_DIR` below. Each earlier run also gave 529 (40 s and 146 s; 36 s and 127 s; 43 s and 147 s; 43 s and 126 s; 49 s and 159 s).

- Two clones, `ca` and `cbbbbb`. Each clone has its own `target/`.
- The store, socket, config and sccache folders are in `WORK`. No group key, peer or live store is used.
- Both builds ran `cargo build --locked --workspace --all-targets` with `CARGO_INCREMENTAL=0`. `ca` was built first with an empty store, then `cbbbbb`.

| Build of the second clone | Hits of 564 |
|---|---|
| slicecache 0.2.0, no setting | 290 |
| Same folder again | 564 |
| `SCCACHE_BASEDIRS` set by slicecache, before the proc-macro remap | 432 |
| **Now** | **529** |

## What slicecache sets

- `SCCACHE_BASEDIRS`: the folder of the compile. sccache strips it from the key, as between machines. For programs, the cargo build root counts as one more basedir, as sccache already does for env-deps.
- `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS`: every variable, except `OUT_DIR`. A crate that reads a variable with `env!` keeps its value in its key, also when a folder is only a part of the value, so worktree B never runs a program of worktree A through `CARGO_BIN_EXE_<name>`. A value that is the same in each folder costs no hit. `OUT_DIR` is stripped, as sccache does: crates use it to `include!` a file, and the key has the hash of that file.
- Programs (test programs are programs too) use the same basedirs in their key. The record of a link keeps a path in the folder of the build or in its build root relative, by role, and checks the file in the folder that builds. With several folders in `SCCACHE_BASEDIRS`, the folder of the build is the longest one that holds its cwd, as for the key. A path is named by the longest of these places, as the key strips the longest. A path that the record keeps absolute in another basedir counts as changed, because the key does not hold it. In the key of a program, only the folder of the build and its build root leave the paths of `-L`, `--extern`, `--out-dir` and `-C link-arg`, and a path with `..` stays as it is: the linker follows symlinks before it goes up, so a library next to the project (`<project>/../libs`) stays in the key. Such a program can miss also in its own folder; it is never wrong.

- A proc macro is not cached, but the crates that use it hash its output. When basedirs are set, its compile gets `--remap-path-prefix` for its cwd and the Cargo build root, so it has the same bytes in each folder. Its own key does not change: it has none.

A value that the user sets wins.

## Misses of the second clone (35)

All 35 are programs that read their folder: `CARGO_BIN_EXE_*` or `CARGO_MANIFEST_DIR` through `env!` (for example `cli_error_tests`, `config_file_tests`, `ctl_spool_tests`). They must build again: a test of worktree B must run the programs of B. The same happens between machines.

Before the proc-macro remap, 97 more compiles missed: the proc macro `rustversion` includes a file from its `OUT_DIR`, so its output held the build root, and `arc_swap`, `num_enum` and all crates after them got another key in each folder.

## Limits

- Outputs keep the absolute paths of the folder that built them, as between machines: debug info of a program from worktree A names the files of A.
- `env!("OUT_DIR")` is keyed without its folder, as upstream sccache does between machines (`SCCACHE_BASEDIRS` strips the Cargo build root from env-deps, #3051). This lets the many crates that `include!` a file from `OUT_DIR` share (the file itself is in the key). A crate that keeps the path as data, for example to read a file at run time, is not shared: rustc gets `--remap-path-prefix` for its `OUT_DIR`, which takes the folder out of file names but not out of `env!` values, and if an output still holds the `OUT_DIR`, each folder or machine gets its own entry. In SliceFS 8 crates use `OUT_DIR` (serde, serde_json, thiserror and others); none keeps it, so all of them are shared. In debug info and panic messages, a file in `OUT_DIR` is now named `OUT_DIR/<file>`. Not found: a value that rustc computes from the path at compile time, for example its length.
- A program that links through a relative `-L` (`native=../libs`) or a path with `..` can miss, also in its own folder. It is never taken with the files of another folder.
- A proc macro that writes its folder with `std::env::var` makes the crate that uses it print the folder of the build that filled the cache. On one machine that folder exists, so nothing fails.
- Not measured: a `CARGO_TARGET_DIR` outside the project. A test shows that a program is not taken from the cache when its target folder moved and a library changed.
- Programs are cached on macOS only.
