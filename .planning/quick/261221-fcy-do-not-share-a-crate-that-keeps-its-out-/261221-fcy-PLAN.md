---
quick_id: 261221-fcy
type: quick
status: complete
---

# Do not share a crate that keeps its OUT_DIR as data

**Problem.** With `SCCACHE_BASEDIRS`, sccache (upstream `27ecce8`, #3051) strips the build root
from `env-dep:OUT_DIR` in the key. A crate that keeps `env!("OUT_DIR")` as data gets the binary
of another folder or machine, which holds that other path. Upstream has the same gap between
machines.

**Measured (2026-12-21, rustc on macOS, `tmp/od`):** with `--remap-path-prefix=<OUT_DIR>=<label>`
every label use of `OUT_DIR` (included file names in rmeta, panic locations, debug info) leaves
the outputs, and every value use stays (object code, inlined MIR in rmeta, program).

## Tasks (fork `third_party/sccache`, branch `slicecache-linked`)

1. New module `src/compiler/out_dir.rs`, `OutDirCheck`, in the shape of `linked::LinkReport`:
   `arguments()` (the remap, added after the key), `put()` (scan all outputs except dep-info
   for the absolute OUT_DIR; if found, add record `sccache-out-dir`), `elsewhere()` (on a hit:
   the record names another OUT_DIR), `own_key()` (key + own OUT_DIR).
2. `rust.rs`: active when basedirs are set and the dep-info lists `env-dep:OUT_DIR`; a key
   marker separates new entries. When the scan cannot be trusted (user remap, linker-plugin-lto,
   dylib crate type, no Cargo build root), OUT_DIR stays in the key verbatim instead.
3. `compiler.rs`: hit → if the record names another OUT_DIR, look up and store under `own_key`;
   the link check applies to whichever entry is used.
4. Tests: fork unit tests; slicecache integration test where a crate reads a file through
   `env!("OUT_DIR")` in two folders (fails on the old code) and a crate that only `include!`s
   from OUT_DIR still hits.
5. Measure SliceFS second clone again; update docs (limits, measurement, CONTEXT D-09 note).

**Limit:** a value computed from the path at compile time (for example its length) leaves no
bytes and is not found.
