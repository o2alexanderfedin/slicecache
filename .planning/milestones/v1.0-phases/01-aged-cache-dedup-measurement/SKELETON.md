# Walking Skeleton — slicecache

**Phase:** 1
**Generated:** 2026-12-18

## Capability Proven End-to-End

A developer runs `slicecache-measure ingest` on an sccache cache directory and gets a SliceFS chunk store on disk plus a JSON accounting of that store (original bytes, whole-entry duplicates, chunk dedup, compression, stored payload, index, apparent and allocated size), with the size identities checked by the tool itself.

The thinnest path (plan 01-01, task 1): cache directory walk -> entry bytes (raw mode) -> `chunk_store::file::FileWriter` into a new on-disk store (profile 4/8/32 KiB, zstd level 1) -> `for_each_entry` chunk listing -> `sync` + `close` -> pack-table parse -> accounting chain -> JSON file. Later plans widen this one path (decoded mode, more profiles, `compare`, scripts, the real runs, the report); none of them replaces it.

## Architectural Decisions

| Decision | Choice | Rationale |
|---|---|---|
| Language and toolchain | Rust, pinned to 1.100.1 by `rust-toolchain.toml` (components clippy, rustfmt) | Project constraint (Rust). The machine default is a nightly, so the pin is required for repeatable builds; SliceFS `storage-engine` is edition 2024 |
| Workspace layout | Virtual workspace at the repo root, `resolver = "3"`, members under `crates/<name>`; `Cargo.lock` committed | CONTEXT "Tool form". Later phases add `crates/slicecache-*` members next to the measure crate. Reversibility: costly (every later phase builds on this layout) |
| SliceFS reuse | One git dependency, `chunk-store` at tag `v2.7.0` (Cargo.lock resolves commit `223f7a6683e9b4049b92f84efdd6920f4154e3c0`; `0bb40719...` is the annotated tag object, not the commit) | Required reuse, never a bare version string (crates.io has an unrelated `chunk-store`). `chunk-store` re-exports `ChunkProfile` and `ObjectId`, so `object-core` is not a direct dependency |
| Crate shape | `crates/slicecache-measure`: library modules (`cache`, `store`, `packs`, `account`, later `entry`, `compare`) plus a thin clap binary (`main.rs`) | The binary is the deliverable; the library lets integration tests call the code and lets Phase 2 and Phase 3 lift the store wrapper (`store.rs`) and the sccache entry codec (`entry.rs`) |
| Data layer | SliceFS on-disk store opened with `ChunkStore::open(dir, Options { profile, zstd_level, .. })`; one new store directory per run; the tool reads pack tables (`slfspak2` tail, 46-byte entries) for raw, stored and index bytes | The store has no separate index file; every figure comes from the store's own files, not from estimates |
| Errors | `anyhow` in this binary crate | STACK.md: `anyhow` only in binaries; library crates of later phases use `thiserror` |
| Data location | Large data (fill clone, caches, stores, results) under `SLICECACHE_MEASURE_ROOT` (default `$HOME/slicecache-measure`), never in the repo; the aged cache `~/Library/Caches/Mozilla.sccache` is read only | CONTEXT "Data set" and "Cache location"; a reboot can clear temp dirs, so the root is durable |
| Output | One JSON file per run (`schema: 1`), merged and published to `docs/measurements/phase-01-dedup/`; Markdown tables generated from that JSON by `scripts/measure/render-tables.sh` | CONTEXT "Report location"; generated tables keep the report repeatable |
| Scripts | bash 3.2 compatible (macOS `/bin/bash`), under `scripts/measure/`, sharing guards in `scripts/measure/lib.sh` | Fill, determinism and matrix runs are shell work around cargo and sccache |
| Tests | `cargo test` with `tempfile` on-disk stores; integration tests run the built binary through `CARGO_BIN_EXE_slicecache-measure` | An in-memory store with a custom profile needs a second SliceFS crate; on-disk temp stores are fast and give real pack files |
| CI | New workflow `.github/workflows/rust.yml` (fmt, clippy `-D warnings`, test, all `--locked`); `.github/workflows/gitflow.yml` (branch-policy) unchanged | Cheap check of every PR; git-flow policy stays as it is |
| Process | git-flow: this work is on `feature/phase-01-dedup-measurement` and goes to `develop` by PR | Project constraint |

## Stack Touched in Phase 1

- [x] Project scaffold — Cargo workspace, toolchain pin, `.gitignore` `/target`, test runner (`cargo test`), lint (`cargo clippy -D warnings`, `cargo fmt --check`)
- [x] Routing — CLI subcommands `ingest` (plan 01-01) and `compare` (plan 01-04) in `crates/slicecache-measure/src/main.rs`
- [x] Database — a real SliceFS chunk-store write (`FileWriter`) and a real read (`FileReader` read-back test, pack-table parse)
- [x] UI — the CLI's JSON output and one-line text summary; the Markdown report generated from the JSON
- [x] Deployment — documented local run commands (`scripts/measure/*.sh`) plus the CI workflow

## Out of Scope (Deferred to Later Slices)

- A daemon, a socket, any network or peer exchange (Phases 2 and 4)
- The trait set and DI composition root (`ChunkStore`, `Chunker`, `Clock`, ... — Phase 2, CORE-02); this phase calls SliceFS directly
- An sccache WebDAV front end and the decode-on-put / re-encode-on-get normalizer in a live path (Phase 3); this phase only measures the decoded shape offline
- Eviction, garbage collection, signing, trust lists (v2)
- Throughput as a deliverable: times are recorded but labeled indicative; sizes are the deliverable

## Subsequent Slice Plan

- Phase 2: a local daemon from config on the SliceFS store; durable put/get under an opaque key; `slicecache stats` (lifts `store.rs`)
- Phase 3: sccache stores to slicecache over WebDAV on localhost; decode before chunking and re-encode on get (lifts `entry.rs`)
- Phase 4: libp2p peer exchange of missing chunks, each checked by BLAKE3
- Phase 5: two-machine LAN spike with measured bytes moved and warm-build time
