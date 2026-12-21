# Sharing across folders: a second SliceFS clone

A clean build of a second clone got 522 of its 564 cacheable compiles from the cache, in 41 s. Before this phase it got 290, in 112 s. The 42 compiles that ran again are all crates that read their folder through an env-dep, as D-03 requires.

hits: 522 of 564

## Method

Measured on 2026-12-20 with `scripts/measure/share-across-folders.sh` on macOS 26.2, Intel Xeon W-3245 (32 threads), SliceFS at `e510f3ae`. Other programs used many cores (load 50 to 90), and both builds wrote a debug log, so the times are only a rough guide.

- Two clones, `ca` and `cbbbbb` (names of different length). Each clone has its own `target/`.
- The store, socket, config and sccache folders are in `WORK`. No group key, peer or live store is used.
- Both builds ran `cargo build --locked --workspace --all-targets` with `CARGO_INCREMENTAL=0`. `ca` was built first with an empty store, then `cbbbbb`.

| Build | Hits of 564 | Real time |
|---|---|---|
| Second clone, before this phase (CONTEXT) | 290 | 112 s |
| Same folder again (CONTEXT) | 564 | 39 s |
| First clone now, empty store | 0 | 157 s |
| **Second clone now** | **522** | **41 s** |

## Misses of the second clone (42)

| Class | Compiles | Env-dep that holds the folder |
|---|---|---|
| Test programs | 35 | `CARGO_BIN_EXE_*` or `CARGO_MANIFEST_DIR` through `env!` (for example `cli_error_tests`, `tar_view_tests`, `smoke`) |
| Libraries | 7: `aws_types`, `crc32c`, `ref_cast`, `serde`, `serde_core`, `serde_json`, `thiserror` | `OUT_DIR`: the code that the build script writes is included with `include!(concat!(env!("OUT_DIR"), ...))` |

No other class. The store guard refused no entry in either clone.

## What this phase had to change to get there

A first run of this measurement got 422 of 564. Two causes, both fixed in the sccache fork:

- **Proc macros.** sccache does not cache a proc macro, so its compile got no remap. `rustversion` includes a file from its `OUT_DIR`, so its metadata held the target folder. Each crate that uses it hashes that metadata, so `arc_swap` and `num_enum` missed, and 95 compiles after them. Proc-macro compiles now get the same remap. Their own keys do not change, because they are not cached.
- **C code in crates of the registry.** The rlibs of `blake3`, `ring` and `zstd_sys` hold the folder of the crate in the cargo registry, from the debug info of the C objects that `cc` builds. The guard refused them, also in the first clone. Now the guard accepts a crate folder under `$CARGO_HOME/registry/src` or `$CARGO_HOME/git/checkouts`: cargo pins its files by checksum or commit, so the path is only a label. The project folder of a workspace and the target folder stay guarded.

## Output path check

0 files in the target folder of the second clone hold the path of the first clone.

## lldb

The program `slicefs` (`crates/slicefs-cli/src/main.rs`) of the second clone came from the cache. lldb started in the folder of the second clone stops at the breakpoint:

```
(lldb) breakpoint set --file main.rs --line 17
Breakpoint 1: where = slicefs`slicefs::main + 4 at main.rs:17:5, address = 0x0000000100004214
(lldb) run
* thread #1, name = 'main', queue = 'com.apple.main-thread', stop reason = breakpoint 1.1
    frame #0: 0x0000000100004214 slicefs`slicefs::main at main.rs:17:5
-> 17  	    slicefs_cli::run_main(slicefs_cli::default_app);
```

Started in the folder above it, the same breakpoint gives `no locations (pending)`.

## Limits

- Only code that reads its folder (`env!`, an env-dep) compiles again in another folder.
- The debug info of a program is relative to the project folder, so start lldb there. lldb started in another folder does not find the source (D-04).
- A test program of a workspace member shows no file and line for its own frames in a `RUST_BACKTRACE` of `cargo test`, because cargo runs it in the member folder. The panic message still names the file and line (D-08).
- With a `CARGO_TARGET_DIR` that no project folder holds, programs stay per folder. Libraries are still shared.
- A proc macro that reads its folder through `std::env` is not seen in the key. The store guard keeps such outputs out of the cache (T-03.3-04).
- Programs are shared on macOS only. On other systems sccache does not cache programs.
