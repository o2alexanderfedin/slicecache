---
quick_id: 261221-fcy
status: complete
date: 2026-12-21
---

# Summary: do not share a crate that keeps its OUT_DIR as data

**Result.** A crate whose outputs keep its `OUT_DIR` (for example to read a file at run time)
now gets a key per folder or machine. Crates that only `include!` from `OUT_DIR` are still
shared.

**How (fork `7e10a2cf`, new module `src/compiler/out_dir.rs`).** When the key strips a folder
from `env-dep:OUT_DIR`, rustc gets `--remap-path-prefix=<OUT_DIR>=OUT_DIR` (after the key, as
the link arguments). After the compile, every output except dep-info is scanned for the
absolute `OUT_DIR`; if found, the entry holds a record with it. On a hit, a record with another
`OUT_DIR` sends the lookup and the store to a key made from the key and the own `OUT_DIR`. A
user remap or `-C linker-plugin-lto` keeps `OUT_DIR` in the key verbatim. A key marker keeps
new entries apart from old ones.

**Evidence.**
- Probe crates (tmp): with the exact remap every label use left the outputs; every value use
  stayed (object code, inlined MIR in metadata, program).
- SliceFS: 8 crates use `OUT_DIR` (serde, serde_core, serde_json, thiserror, ref_cast,
  rustversion, crc32c, aws_types); after the remap none of their outputs holds it.
- Test `a_crate_that_reads_its_out_dir_at_run_time_is_its_own_in_each_folder` fails on the
  old fork (folder B printed the folder of A) and passes now. Fork: 749 tests pass.
- SliceFS second clone: 529 of 564 hits, 53 s against 165 s (load 70), as before.

**Limit.** A value that rustc computes from the path at compile time (for example its length)
leaves no bytes and is not found.

**Changed for users.** In debug info and panic messages a file in `OUT_DIR` is named
`OUT_DIR/<file>`.
