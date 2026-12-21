# Phase 1: Aged-Cache Dedup Measurement - Research

**Researched:** 2026-12-17
**Domain:** Offline measurement tool (Rust CLI) over SliceFS `chunk-store` v2.7.0 and sccache 0.20.1 disk-cache entries
**Confidence:** HIGH for the API, the on-disk formats and the fill procedure (all read from source or run on this machine in this session). MEDIUM for time estimates (one machine, with other jobs running at the same time).

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

**Tool form**
- The tool is a Rust binary crate `crates/slicecache-measure` in a new Cargo workspace at the repo root. It uses the SliceFS crates (`chunk-store`, `object-core`, and `storage-engine` if needed) as git dependencies pinned to tag `v2.7.0`, plus `zip` and `zstd` 0.13. — **Reversibility:** costly — this sets the repo's first Cargo layout and the SliceFS pin that every later phase builds on

**Data set**
- Measure two caches: (a) a fresh cache filled from about 20 consecutive SliceFS commits (the controlled data set, for success criterion 1), and (b) the existing aged cache in `~/Library/Caches/Mozilla.sccache` (8.4 GiB, 7415 files, several projects and toolchains) as a second, less controlled data point. Read the aged cache only. Do not change it.

**Project**
- The fresh fill builds SliceFS (local clone at `~/projects/slicefs`). The run uses a separate worktree or clone at one fixed path, so the local working copy is not touched.

**Chunk sizes**
- Run the default FastCDC profile of 4/8/32 KiB plus two more, 2/4/16 KiB and 16/64/256 KiB. Each profile runs in both modes on both caches.

**Decided autonomously**
- [Fill] Q: 'Build command per commit' → Selected: 'cargo build --workspace --all-targets (debug)' — one line in the fill script
- [Fill] Q: 'Cache location' → Selected: 'fresh SCCACHE_DIR outside the repo (not in the repo, not the aged cache), SCCACHE_CACHE_SIZE=50G so nothing is evicted' — environment setting only
- [Fill] Q: 'Toolchain' → Selected: 'pin 1.100.1 for the whole run (installed)' — one value
- [Modes] Q: 'Decoded mode shape' → Selected: 're-pack each entry as a zip whose members are stored uncompressed (zstd decoded), then chunk that' — normalizer is local to the tool
- [Report] Q: 'Figure definitions' → Selected: 'whole-entry dups by BLAKE3 of each entry file; allocated size from st_blocks*512; index size = store metadata/index files on disk' — analysis code only
- [MEAS-04] Q: 'Determinism test' → Selected: 'build one commit twice from a clean target into two empty caches, same path and toolchain, then compare entries key by key (byte-identical or not; if not, show which zip members differ)' — test script only
- [Report] Q: 'Report location' → Selected: 'docs/measurements/ as Markdown, with the raw JSON beside it; large data stays outside the repo' — moving a file is trivial

### Claude's Discretion
- The exact commit range for the fill: 20 consecutive commits on SliceFS main that build with 1.100.1, ending at or near tag v2.7.0.

### Deferred Ideas (OUT OF SCOPE)
None. The discussion stayed within the phase scope.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| MEAS-01 | Developer can fill one sccache cache from about 20 consecutive commits of one Rust project and record its plain size | Section "Fill procedure": a 20-commit range that builds with 1.100.1 (all 20 built, rc=0), the exact env, the server pitfalls, measured time (about 16 min) and the measured cache size (454 files, 569,775,794 bytes) |
| MEAS-02 | Developer can store that cache in a SliceFS chunk store and record stored size, both as sccache wrote it (zip + zstd) and with the zstd decoded before chunking | Section "SliceFS API": exact calls, git dependency line, on-disk layout; section "sccache entry format": decode and repack with `zip` 9 and `zstd` 0.13, run end to end on the aged cache and on the fresh cache |
| MEAS-03 | The measurement report separates whole-entry duplicates, chunk dedup and compression, and shows apparent and allocated sizes plus index size | Section "Accounting model": one exact chain, with the identity `apparent = payload + table_tail` checked on real stores; pack tables give raw vs stored per object |
| MEAS-04 | The measurement checks whether identical compiler outputs give byte-identical sccache entries (compile the same input twice) | Section "MEAS-04": measured result (same keys, 124 of 387 entries differ in bytes, the only difference is zip member order, caused by a `HashMap` in sccache) and the script design |
</phase_requirements>

## Project Constraints (from CLAUDE.md)

Directives from `./.claude/CLAUDE.md` and `~/.claude/CLAUDE.md` that touch this phase:

- **Language:** Rust. SliceFS crates are reused as dependencies, not copied (REQUIREMENTS "Out of Scope": "Copying SliceFS code").
- **SliceFS pin:** git dependency pinned to a tag, never a bare version string (crates.io has an unrelated `chunk-store`).
- **Architecture:** parts behind traits, one composition root, no globals or static state. The measurement tool is a binary and may stay simple, but keep chunking and store access behind small functions (CONTEXT "Established Patterns").
- **Testing:** in-memory parts where possible; no virtual clock is needed in this phase (nothing is time based).
- **Process:** git-flow. Work happens on `feature/phase-01-dedup-measurement`, goes into `develop` by PR.
- **GSD workflow:** file changes go through a GSD command (execute-phase), not direct edits.
- **Global:** "Avoid doing things with little to no value." Keep the tool to what MEAS-01..04 need; the optional items below are marked optional.
- **Text for humans** (reports, PR text) follows the plain-English rule (short, no idioms).

## Summary

Everything the phase needs was run on this machine in this session, not only read. The planner can rely on these results:

1. **SliceFS v2.7.0 as a library works for this job.** `ChunkStore::open(dir, Options { profile, .. })` makes an on-disk store; `FileWriter::write` + `finish` chunks a whole entry with FastCDC and returns a root key; `file::for_each_entry` lists every (chunk id, length) of that root; `sync` + `close` make it durable. The store is a directory of pack files. Every pack ends with a table (46 bytes per object, with raw size, stored size and a zstd flag) and a 56-byte tail. So **raw vs compressed bytes, object counts and index size can all be read exactly from the pack files**, and the identity `apparent size = sum(payload) + sum(table + tail)` held exactly on every store I built. All three required chunk profiles (4/8/32, 2/4/16, 16/64/256 KiB) are valid for `ChunkProfile::new`.
2. **The store always tries zstd per object** (level 1 by default; there is no "off"), but keeps the result only if it saves at least 1/16. So compression cannot be switched off, but it can be measured separately and exactly (raw bytes vs stored bytes per object from the pack tables).
3. **sccache 0.20.1 entries are what STACK.md says**: a zip whose members are declared `Stored` but hold one zstd frame each, all timestamps fixed at 1980-01-01 (17,688 of 17,688 members in the aged cache). Decode with `zip::ZipArchive` + `zstd::stream::copy_decode`; re-encoding with `zstd::stream::copy_encode(.., 3)` reproduced the original bytes for 10 of 10 members tested. Of the 7,415 files in the aged cache, 7,057 are zip entries, 356 are `preprocessor/` files (1 version byte + bincode, not zip), and 2 are `CACHEDIR.TAG`.
4. **Results already seen (preview, not the deliverable):** the aged cache reproduces the PROJECT.md baseline in raw mode (9,022,796,929 bytes in, 3,399,842,100 bytes apparent out = 8.40 GiB to 3.17 GiB at 4/8/32 KiB), and almost all of the gain is chunk dedup (whole-entry duplicates are only 135 files / 3,475,993 bytes, compression is about 0.3%). Decoded mode gives 2,748,915,725 bytes apparent (2.56 GiB), 19% below raw mode. The fresh 20-commit cache shrinks only 2.7% in raw mode and 13% in decoded mode.
5. **The fresh fill is feasible as specified.** All 20 consecutive first-parent commits of SliceFS `develop` ending at `7cc309de` (whose tree is byte-identical to tag `v2.7.0`) built with `cargo build --workspace --all-targets` on toolchain 1.100.1 with sccache. A cold first build takes about 128 s; the whole 20-commit fill took about 16 minutes. The pitfalls are all in the environment (default toolchain is a nightly, incremental must be off, the sccache server must be dedicated).
6. **MEAS-04 has a clear answer already:** same path, same toolchain, clean target, two empty caches gives the same 387 keys (320 zip entries and 67 preprocessor files; equal keys mean all dependency rlibs were byte-equal), 263 files byte-identical and 124 zip entries different only in **zip member order**. The cause is a `HashMap` in sccache's Rust outputs.

**Primary recommendation:** Build one binary `slicecache-measure` with subcommands that (a) scan a cache directory, (b) ingest it into a fresh store directory for a given `(mode, profile)` and print the accounting chain as text and JSON, and (c) compare two caches for MEAS-04. Drive the fill and the determinism build with two small shell scripts. Use one empty store directory per cache x mode x profile. Parse the pack tables yourself (the format is documented in the SliceFS source and a magic + length check makes a mismatch fail loudly). Pin the toolchain with `rust-toolchain.toml` (`1.100.1`) because the machine default is a nightly.

## Architectural Responsibility Map

This is an offline tool with no network and no daemon, so the usual tiers do not apply. The tiers here are the parts of one local run.

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Fresh fill (build 20 commits through sccache) | Shell script (outside the Rust tool) | cargo + sccache server | The build tools already do it; the Rust tool only reads the resulting directory |
| Reading sccache entries (zip, zstd decode, repack) | Rust tool, `entry` module | `zip`, `zstd` crates | Local normalizer (CONTEXT: "normalizer is local to the tool"); same shape the Phase 3 front end needs |
| Chunking and storing | SliceFS `chunk-store` (library) | Filesystem (APFS) | Required reuse; no own chunker |
| Accounting (dups, chunk dedup, compression, sizes) | Rust tool, `account` module | Pack files on disk, `std::fs` metadata | Numbers come from the store's own files, not from the tool's belief |
| Determinism comparison (MEAS-04) | Rust tool `compare` subcommand | Shell script for the two builds | Builds are shell work; comparison is byte and member logic |
| Report | Rust tool writes JSON; Markdown written to `docs/measurements/` | — | CONTEXT: Markdown with raw JSON beside it |

## Standard Stack

### Core

| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `chunk-store` (SliceFS) | git tag `v2.7.0`; Cargo.lock records commit `223f7a6683e9b4049b92f84efdd6920f4154e3c0` | `ChunkStore`, `Options`, `file::FileWriter`, `file::for_each_entry`, re-exports `ChunkProfile` and `ObjectId` | Required reuse (CORE-03, CONTEXT). It re-exports `object_core::{ChunkProfile, ObjectId, ...}`, so a direct `object-core` dependency is not needed |
| `zip` | 9.10.0 (`default-features = false`) | Read sccache entries, write the decoded repack | sccache 0.20.1 itself pins `zip = { version = "9", default-features = false }`. `default-features = false` is **load-bearing**: the default features include `time`, which makes `SimpleFileOptions::default()` stamp the current time and would make repacks non-deterministic (see Pitfall 4) |
| `zstd` | 0.13.6 | Decode member frames, optional re-encode check | Same major as SliceFS and sccache, so one `zstd-sys` is linked |
| `blake3` | 1 (resolved 1.x) | Whole-entry hash for duplicate detection | Same crate SliceFS uses; CONTEXT says BLAKE3 of each entry file |
| `clap` | 4 (`derive`) | Subcommands and flags | SliceFS and STACK.md use clap 4 |
| `serde` + `serde_json` | 1 | JSON report beside the Markdown | CONTEXT: raw JSON beside the report |
| `anyhow` | 1 | Binary-level errors | STACK.md: anyhow only in binaries |

### Supporting

| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| `tempfile` | 3 (resolved 3.27.0) | On-disk temporary stores in tests | Unit and integration tests (dev-dependency) |

### Alternatives Considered

| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| Own parser of pack tails | `storage_engine::read_table` (public) | It needs `storage::SharedPacks` and `PackName`, so the tool would need `storage` as a second git dependency and a `SharedDir` handle. The manual parse is 20 lines and fails loudly on a format change. Use the manual parse; a test cross-checks it against `put_counts` |
| `walkdir` | `std::fs::read_dir` recursion | Not worth a dependency for a two-level directory walk |
| `hex` crate | `ObjectId::to_hex()` and `format!("{:02x}")` | Not needed; also not confirmed from any authoritative source in this research |
| `cargo-nextest` | `cargo test` | `cargo-nextest` is not installed on this machine (checked); use `cargo test` |

**Installation (Cargo.toml of `crates/slicecache-measure`)** — this exact manifest compiled on 1.100.1 in a scratch workspace in this session:

```toml
[package]
name = "slicecache-measure"
version = "0.1.0"
edition = "2024"
publish = false            # a git dependency cannot be published (STACK.md "Publishing blocker")

[dependencies]
chunk-store = { git = "https://github.com/o2alexanderfedin/slicefs", tag = "v2.7.0" }
zip         = { version = "9", default-features = false }
zstd        = "0.13"
blake3      = "1"
clap        = { version = "4", features = ["derive"] }
serde       = { version = "1", features = ["derive"] }
serde_json  = "1"
anyhow      = "1"

[dev-dependencies]
tempfile = "3"
```

Root `Cargo.toml` and `rust-toolchain.toml` (also compiled in the scratch workspace):

```toml
[workspace]
members = ["crates/slicecache-measure"]
resolver = "3"
```

```toml
[toolchain]
channel = "1.100.1"
profile = "minimal"
components = ["clippy", "rustfmt"]
```

Commit `Cargo.lock` (binary crate). Add `/target` to `.gitignore` (the repo `.gitignore` has no `target` entry today). The git dependency is public (`gh repo view`: `"visibility":"PUBLIC"`), so CI needs no credentials.

**Version verification:** `zip` resolved to 9.10.0, `zstd` to 0.13.6, `tempfile` to 3.27.0 in the scratch `Cargo.lock` [VERIFIED: cargo build in this session]. The seam `package-legitimacy check --ecosystem crates` returned OK for all of them (table below).

**Correction to STACK.md:** it says the tag is "commit `0bb40719c0285fa018f926902240bc73aeea737b`". That is the **annotated tag object**. The commit is `223f7a6683e9b4049b92f84efdd6920f4154e3c0` [VERIFIED: `git rev-parse v2.7.0 v2.7.0^{commit}` in `~/projects/slicefs` printed `0bb40719c0285fa018f926902240bc73aeea737b` and `223f7a6683e9b4049b92f84efdd6920f4154e3c0`; `git ls-remote --tags` shows `refs/tags/v2.7.0` and `refs/tags/v2.7.0^{}` with the same two ids; Cargo.lock lines read `source = "git+https://github.com/o2alexanderfedin/slicefs?tag=v2.7.0#223f7a6683e9b4049b92f84efdd6920f4154e3c0"`]. A `tag = "v2.7.0"` dependency is correct as is.

**MSRV:** no SliceFS crate declares `rust-version` (`grep -n "rust-version" Cargo.toml crates/*/Cargo.toml` at v2.7.0 printed nothing), so an MSRV is `[ASSUMED]`. What is verified: the whole dependency set builds on 1.100.1, and `storage-engine` is `edition = "2024"` (`crates/storage-engine/Cargo.toml:4`), so the tool's toolchain must be a recent one anyway.

## Package Legitimacy Audit

Run with `gsd-tools query package-legitimacy check --ecosystem crates zip zstd blake3 clap serde serde_json anyhow thiserror tempfile proptest hex` on 2026-12-17.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| zip | crates.io | first published 2014-11-21 | 10.2M/wk | github.com/zip-rs/zip2 | OK | Approved |
| zstd | crates.io | 2016-02-22 | 12.8M/wk | github.com/gyscos/zstd-rs | OK | Approved |
| blake3 | crates.io | 2019-09-17 | 6.3M/wk | github.com/BLAKE3-team/BLAKE3 | OK | Approved |
| clap | crates.io | 2015-03-01 | 26.6M/wk | github.com/clap-rs/clap | OK | Approved |
| serde | crates.io | — | 42.2M/wk | github.com/serde-rs/serde | OK | Approved |
| serde_json | crates.io | — | 42.6M/wk | github.com/serde-rs/json | OK | Approved |
| anyhow | crates.io | — | 28.5M/wk | github.com/dtolnay/anyhow | OK | Approved |
| thiserror | crates.io | — | 52.4M/wk | github.com/dtolnay/thiserror | OK | Approved (only if a library error type is wanted; not required) |
| tempfile | crates.io | — | 24.9M/wk | github.com/Stebalien/tempfile | OK | Approved (dev-dependency) |
| proptest | crates.io | — | 8.0M/wk | github.com/proptest-rs/proptest | OK | Optional dev-dependency |
| hex | crates.io | — | 20.9M/wk | github.com/KokaKiwi/rust-hex | OK | Not used (not needed) |
| chunk-store (git, o2alexanderfedin/slicefs) | git tag | v2.7.0 | n/a | github.com/o2alexanderfedin/slicefs, public | not a registry package | Required by CONTEXT; project-owned |

**Packages removed due to [SLOP] verdict:** none.
**Packages flagged as suspicious [SUS]:** none.
Every crate above is named in an authoritative source read this session (SliceFS workspace `Cargo.toml`, sccache `Cargo.toml:124-125`, CONTEXT, STACK.md), so none is an unverified WebSearch discovery.

## Architecture Patterns

### System Architecture Diagram

```
   SLICEFS git repo (~/projects/slicefs)                 aged cache (read only)
   20 first-parent commits -> fixed-path clone           ~/Library/Caches/Mozilla.sccache
            |                                                     |
            v  fill.sh: per commit: checkout; cargo build         |
   cargo --workspace --all-targets  (RUSTC_WRAPPER=sccache,       |
   CARGO_INCREMENTAL=0, 1.100.1, dedicated server port)           |
            |                                                     |
            v                                                     |
   FRESH CACHE dir  (SCCACHE_DIR, outside repo)                   |
            |                                                     |
            +----------------------+------------------------------+
                                   v
                    slicecache-measure  ingest  --cache <dir> --mode raw|decoded
                                              --profile 4/8/32 --store <empty dir>
        walk files (skip CACHEDIR.TAG)
          -> BLAKE3 of the file bytes            --> whole-entry duplicate table
          -> mode raw: bytes as is
             mode decoded: zip -> per member zstd decode -> repack Stored zip
             non-zip file (preprocessor/*): pass through as is, counted
          -> FileWriter::write + finish          --> root key
          -> for_each_entry(root)                --> chunk refs, unique chunk ids + bytes
          -> store.sync(); store.close()
          -> read pack files: tail + table       --> raw, stored, zstd flag, table+tail bytes
          -> std::fs metadata: len, blocks*512   --> apparent, allocated
                                   v
                    report.json  +  report.md   (docs/measurements/)

   MEAS-04:  det.sh builds commit X into cache A, rm -rf target, builds again into cache B
             (same path, same toolchain, separate servers)
             -> slicecache-measure compare A B  -> key sets, bytes, member order, member bytes
```

### Recommended Project Structure

```
Cargo.toml                               # [workspace] members, resolver = "3"
rust-toolchain.toml                      # channel 1.100.1
crates/slicecache-measure/
├── Cargo.toml
├── src/
│   ├── main.rs                          # clap subcommands: scan | ingest | compare
│   ├── cache.rs                         # walk a sccache dir: file list, classify (zip / preprocessor / skip)
│   ├── entry.rs                         # decode_entry (zip + zstd), member listing, repack
│   ├── store.rs                         # open store, ingest one body, small wrapper over ChunkStore
│   ├── packs.rs                         # read pack tails and tables (raw, stored, zstd flag)
│   ├── account.rs                       # the accounting chain, as a plain struct, Serialize
│   └── compare.rs                       # MEAS-04 comparison
└── tests/
    └── ingest_roundtrip.rs              # tempdir store, synthetic entries (see Validation Architecture)
scripts/measure/
├── fill-sccache.sh                      # MEAS-01
├── determinism.sh                       # MEAS-04 builds
└── run-matrix.sh                        # 2 caches x 2 modes x 3 profiles
docs/measurements/                       # report.md + report.json
```

Keep chunking and store access behind the small functions in `store.rs` and `entry.rs` so later phases can lift them (CONTEXT "Established Patterns"). The tool does not need traits in this phase.

### Pattern 1: One store directory per cache x mode x profile

**What:** Never reuse a store directory. A `chunk-store` store does **not** record its profile: `ChunkProfile` docs say "A store has one profile, fixed when the store is made (the caller keeps it in the store header)", and `ChunkStore::open` takes the profile from `Options`. Opening an old directory with another profile would silently mix cuts and spoil the dedup figure. The tool must refuse a non-empty `--store` directory.
**When to use:** always. The matrix is 2 caches x 2 modes x 3 profiles = 12 stores: 6 aged stores (about 3.4 GB raw, 2.75 GB decoded at 4/8/32) and 6 fresh stores (about 0.5 GB each), about 22 GB on disk in total [VERIFIED: sizes measured; 480 GiB free on the Data volume].

### Pattern 2: Ingest = write, list, close, then read the files

```rust
// Source: validated in this session against chunk-store v2.7.0 (engine.rs:278, file.rs:191-366, file.rs:720)
use chunk_store::file::{for_each_entry, FileWriter};
use chunk_store::{ChunkProfile, ChunkStore, ObjectId, Options};
use std::collections::HashMap;

fn open_store(dir: &std::path::Path, min_kib: u32, avg_kib: u32, max_kib: u32, zstd_level: i32)
    -> anyhow::Result<ChunkStore>
{
    let profile = ChunkProfile::new(min_kib << 10, avg_kib << 10, max_kib << 10)
        .map_err(|e| anyhow::anyhow!("bad profile: {e}"))?;          // the error is a String
    let store = ChunkStore::open(dir, Options { profile, zstd_level, ..Options::default() })?;
    store.wait_for_upload_slots()?;                                    // batch writer: wait, never "busy"
    Ok(store)
}

// one entry body (raw file bytes, or the decoded repack):
let mut w = FileWriter::new();
w.write(&store, &body)?;
let root: ObjectId = w.finish(&store)?;
for_each_entry(&store, root, |id, len| {                               // one call per chunk ref
    refs += 1;
    uniq.entry(id).or_insert(len);                                     // HashMap<ObjectId, u64>
})?;
// ... after the last entry:
store.sync()?;
store.close()?;                                                        // packs are complete on disk now
```

After `close`, walk the store directory (see "On-disk layout") and parse the packs.

### Anti-Patterns to Avoid

- **Reusing a store directory across profiles or modes.** See Pattern 1.
- **Counting the in-memory `PutCounts` as "stored bytes".** `put_counts()` is the number of `put` calls and their raw bytes before dedup and compression (`engine.rs:202-205`, doc "The bytes of those objects, before compression."). It is a cross-check only.
- **Using `fastcdc` or hashing directly.** Chunk cuts and ids must come from the store (STACK.md "What NOT to Use"). `for_each_entry` gives the true ids and lengths.
- **Timing a run while other builds run.** Throughput numbers are only valid when the machine is idle (see Pitfall 7).
- **Reading the aged cache through a tool that writes.** Open files read-only; never create files under `~/Library/Caches/Mozilla.sccache`. Do not start an sccache server pointed at it.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Chunk cuts, ids, per-object zstd, pack files | An own chunker and own store | `chunk_store::{ChunkStore, FileWriter}` | Required reuse; cut points must equal the store's |
| Chunk counts and unique-chunk figures | A second chunking pass | `file::for_each_entry(store, root, f)` | Gives the exact ids and lengths the store used, in file order |
| Zip parsing and writing | Own zip code | `zip` 9 with `default-features = false` | sccache itself uses it; header details (flags, extra fields, data descriptors) are easy to get wrong |
| zstd decode of a member | A frame parser | `zstd::stream::copy_decode` | Exactly what sccache's reader calls (`cache_io.rs:118`); handles frames with no content size |
| Allocated size | Parsing `du` output | `std::os::unix::fs::MetadataExt::blocks() * 512` | st_blocks is in 512-byte units (see "Sizes on macOS") |
| Whole-entry hash | Own hash | `blake3::hash` | Same hash the store uses; CONTEXT decision |
| Cache-dir walk | A directory-walking crate | `std::fs::read_dir` recursion | Two or three levels; sort names for reproducible output |

**Key insight:** every figure the report needs can be computed from three exact sources: the entry bytes (hash), `for_each_entry` (chunks), and the pack tables (raw and stored). Nothing needs estimation.

## Research Findings

### F1. SliceFS v2.7.0 API (answers question 1)

All values below were read from the extracted tag tree (`git archive v2.7.0`); line numbers are of that tree. `slicefs@v2.7.0` means that tree.

| Need | API | Source (verbatim) |
|------|-----|-------------------|
| Open an on-disk store | `ChunkStore::open(dir: &Path, opts: Options) -> Result<Self>` | `slicefs@v2.7.0:crates/chunk-store/src/engine.rs:278` `pub fn open(dir: &Path, opts: Options) -> Result<Self> {` |
| Options | struct with `zstd_level: i32`, `scratch`, `read_only`, `hasher`, `profile: ChunkProfile`, `refs` | `engine.rs:64-66` `pub struct Options {` / `/// The zstd level of new objects. 0 is the default level of zstd.` / `pub zstd_level: i32,` |
| Default options | level 1, default hasher (BLAKE3-256), profile 4/8/32 | `engine.rs:101-110` `impl Default for Options` with `zstd_level: 1,` at line 104, `hasher: DEFAULT_HASHER,` and `profile: ChunkProfile::DEFAULT,` |
| Profile type | `ChunkProfile::new(min: u32, avg: u32, max: u32) -> Result<ChunkProfile, String>`, values in **bytes** | `slicefs@v2.7.0:crates/object-core/src/lib.rs:106` `pub fn new(min: u32, avg: u32, max: u32) -> std::result::Result<ChunkProfile, String> {` |
| Default profile | 4/8/32 KiB | `object-core/src/lib.rs:88` `pub const DEFAULT: ChunkProfile = ChunkProfile { min: CHUNK_MIN, avg: CHUNK_AVG, max: CHUNK_MAX };` |
| Profile rules | each size a power of two; min < avg < max; max at most 16 MiB; fastcdc limits (min >= 64 B, avg >= 256 B, max >= 1 KiB); a run of zeros must cut into max-size chunks | `object-core/src/lib.rs:94` `pub const MAX_LIMIT: u32 = 16 << 20;` and the doc above `new`: "Refused: a size that is not a power of two, sizes not in the order min < avg < max, a max above ..." |
| Write a whole entry | `FileWriter::new()`, `write(&mut self, store: &ChunkStore, data: &[u8])`, `finish(self, store) -> Result<ObjectId>` | `slicefs@v2.7.0:crates/chunk-store/src/file.rs:191` `pub fn new() -> Self {`, `:205` `pub fn write(&mut self, store: &ChunkStore, data: &[u8]) -> Result<()> {`, `:366` `pub fn finish(mut self, store: &ChunkStore) -> Result<ObjectId> {` |
| List chunks of a root | `file::for_each_entry(store, key, f: impl FnMut(ObjectId, u64))` | `file.rs:720` `pub fn for_each_entry(store: &ChunkStore, key: ObjectId, mut f: impl FnMut(ObjectId, u64)) -> Result<()> {` |
| Durability | `sync(&self)`, `close(&self)` | `engine.rs:760` `pub fn sync(&self) -> Result<()> {`, `:818` `pub fn close(&self) -> Result<()> {` |
| Batch writer | `wait_for_upload_slots(&self)` | `engine.rs:782` `pub fn wait_for_upload_slots(&self) -> Result<()> {` |
| In-memory store (tests, default profile only) | `ChunkStore::in_memory()` | `engine.rs:449` `pub fn in_memory() -> Result<Self> {` |
| Manifest node kind | nodes are objects of kind 1, chunks kind 0 | `file.rs:56` `pub const K_SFM: u8 = 1;` and `file.rs:59` `pub const K_CHUNK: u8 = 0;` |

**Crate facts:** `chunk-store` is `edition = "2021"` (`crates/chunk-store/Cargo.toml:4`), `object-core` `2021`, `storage-engine` `2024` (`crates/storage-engine/Cargo.toml:4`). `chunk-store` re-exports `ChunkProfile`, `ObjectId` and the hashers (`crates/chunk-store/src/lib.rs:33`: `pub use object_core::{chunk_ranges, ChunkProfile, ObjectId, CHUNK_AVG, CHUNK_MAX, CHUNK_MIN, DIGEST_LEN, ID_LEN};`), so one git dependency is enough. Cargo features of `chunk-store`: `test-hasher`, `lock-stats`, `deadlock-detect`, all off by default; none needed. The default object id is `ObjectId` with tag byte 0x1e (BLAKE3-256) [VERIFIED: printed `ObjectId(1e:...)` in the prototype run].

**In-memory store with a custom profile** needs `storage::mem_shared::MemShared` (`ChunkStore::on_mem(Arc<MemShared>, Options)`, `engine.rs:399`), which is in the `storage` crate (a second git dependency). Not worth it: use `ChunkStore::open(tempfile::tempdir(), opts)` in tests instead; it is fast (a 540 MB ingest took 5 to 10 s) and it also gives real pack files for the pack-parser tests.

**Lease and renew.** A writable store holds a lease and the front says "The lease of a writer must be renewed: call [`ChunkStore::renew`] at a fixed time" (`engine.rs` module doc; default `Tuning::renew` is 30 s, `store.rs:326`). I ran a single-process ingest of the whole aged cache (9.0 GB, **88.7 s**, no `renew` call) and it finished without a lease error [VERIFIED: run in this session]. A lost lease needs another process to evict it (`writer.rs` raises `LeaseLost` when the lease record is gone). So for one offline process nothing is needed, but a `store.renew()?` call about every 15 s is cheap insurance and costs one line in the ingest loop. `[ASSUMED]` that this stays true for the longer decoded runs (the 419 s decoded run also finished cleanly, with no renew call, which is evidence but only for this machine).

### F2. On-disk layout of a store, and what "index size" is (answers question 1, MEAS-03)

After `sync()` + `close()` a store directory held exactly these things [VERIFIED: `find` after a prototype run]:

```
<store>/lock-branch  lock-gc  lock-lease  lock-moved  lock-name  lock-pack  lock-snap   (all 0 bytes)
<store>/pack/<h2>/<pack key hex>          (the data: one or more pack files)
<store>/local/scratch/                    (empty directory)
```

`lock-*` files are made by `SharedDir` (`slicefs@v2.7.0:crates/storage/src/shared_dir.rs:83-91` `/// The lock file `lock-<name>` of the store `dir`, made when it is not there.` / `fn lock_file(dir: &Path, name: &str) -> io::Result<File> {`). There is **no separate index file** in a plain `ChunkStore::open` store: each pack carries its own table. (Snapshot objects `snap/` appear only when a caller publishes a snapshot or tag; this tool does not.)

**Pack format** (`slicefs@v2.7.0:crates/storage-engine/src/pack.rs:3-6`, verbatim):

```
//! table: per object, id 33, offset u32, stored u32, raw u32, kind u8
//! tail:  magic 8, count u32, data length u32, hash 16, writer 16, number u64
```

and `pack.rs:23-25`:

```
pub const ENTRY: usize = ID + 13;
pub const TAIL: usize = 56;
const MAGIC: &[u8; 8] = b"slfspak2";
```

(`ID` is 33 at `pack.rs:21`, so a table entry is 46 bytes.) `Loc.kind` is documented at `pack.rs:90` as `/// 0: as it is. 1: one zstd frame.` A pack file is: payload (`data length` bytes), then `count * 46` table bytes, then 56 tail bytes. Integers are little endian. Parsing recipe (matched real packs exactly in this session, `assert_eq!(b.len(), dlen + count * 46 + 56)` held for every pack of the aged raw run (103 packs) and the aged decoded run (83 packs)):

| Field | Where | Meaning |
|-------|-------|---------|
| tail magic | last 56 bytes, `[0..8]` | must equal `b"slfspak2"` or abort |
| count | tail `[8..12]` u32 | objects in the pack |
| data length | tail `[12..16]` u32 | payload bytes |
| per object | table entry `i` at `dlen + 46*i`: `[37..41]` stored u32, `[41..45]` raw u32, `[45]` kind | stored vs raw, zstd flag |

**Index size** for the report = sum over packs of `count * 46 + 56` (table + tail), since there is no other index. The identity `apparent = sum(payload) + sum(table + tail)` held exactly: aged cache raw mode, 4/8/32: `3,385,106,120 + 14,735,980 = 3,399,842,100` [VERIFIED: run]. Report also the (zero-byte) lock files and say so, so a reader does not look for a hidden index. Optional: the action-index a daemon would add (key to root id): `entries x (64 hex key + 33 byte id)`, about 100 bytes per entry; negligible, mention it in one line only.

**Compression per object** (answers "can compression be turned off or measured separately"): the store compresses each object with zstd at `Options::zstd_level` and keeps the compressed form only if it is smaller by at least 1/16: `slicefs@v2.7.0:crates/storage-engine/src/codecs.rs:97` `let worth = data.len() - data.len() / 16;`. The level range is the zstd library range (`level_ok` at `engine.rs:247` is `zstd::compression_level_range().contains(&level)`); a level of 0 means zstd's default (3) and the module doc says so: `engine.rs:32` `//! - The zstd level 0 is the default level of zstd (3), not "no compression".` **There is no way to switch compression off**, but the pack tables give raw and stored size and the zstd flag for every object, so the compression figure is exact.

**zstd level to use.** `Options::default()` is level 1; sccache compresses each member at level 3 over a whole member. On a 540 MB shard of the aged cache in decoded mode, stored payload was 396,597,121 (level 1), 388,840,964 (level 3, -2.0%) and 374,467,281 (level 9, -5.6%) [VERIFIED: run]. Recommendation: primary matrix at the SliceFS default (level 1, what a slicecache store does out of the box), `--zstd-level` as a flag, the level written into the JSON and the Markdown, plus **one** extra run at level 3 for aged cache, decoded, 4/8/32 so the reader sees the bias is about 2%.

**Manifest overhead.** FileWriter also stores SFM1 manifest nodes (41 bytes per chunk ref: 33-byte id + 8-byte length, `file.rs` header comment). They are objects in the same packs. So `sum_raw (all objects) = unique_chunk_bytes + manifest_bytes`. Report `manifest_bytes = sum_raw - unique_chunk_bytes` as its own line: 29,102,042 bytes (0.9%) for the aged cache raw 4/8/32, and it doubles at 2/4/16 [VERIFIED: runs].

### F3. sccache 0.20.1 on-disk layout and entry format (answers question 2)

**Layout.** Main entries: `<k0>/<k1>/<64-hex key>` (two levels). Preprocessor entries (C/C++ only): `preprocessor/<k0>/<k1>/<k2>/<key>` (three levels). Sources (fetched from tag `v0.20.1` with curl): `src/cache/disk.rs:88` `fn make_key_path` joins `key[0..1]`, `key[1..2]`, `key`; `src/cache/utils.rs:19-22` `/// Normalize key `abcdef` into `a/b/c/abcdef`` / `format!("{}/{}/{}/{}", &key[0..1], &key[1..2], &key[2..3], key)`. Confirmed on the aged cache: `5/c/5c3f7caee8d855559bd0e71b4ff2a64009b0f7dc8ddd9934967d7cb12c054064` and `preprocessor/9/9/c/99ca72bf...` [VERIFIED: `find`]. Each LRU root has a `CACHEDIR.TAG` file (`<root>/CACHEDIR.TAG`, `<root>/preprocessor/CACHEDIR.TAG`): skip it.

**Inventory of the aged cache** [VERIFIED: python walk in this session]:

| Class | Files | Bytes |
|-------|-------|-------|
| zip entries (main cache) | 7,057 | 9,015,573,391 |
| preprocessor files (not zip) | 356 | 7,223,538 |
| `CACHEDIR.TAG` | 2 | (tiny, skipped) |
| **Total counted in the report** | **7,413** | **9,022,796,929** (8.40 GiB) |

All 17,688 members of the 7,057 zips are `compress_type 0` (Stored) and have timestamp `(1980, 1, 1, 0, 0, 0)`. Member name suffixes: `rmeta` 6,681, `stderr` 6,661, `rlib` 3,970, `obj` 376 (the `obj` members are C/C++ objects built by `cc` through sccache). File sizes: min 185, median 195,948, max 36,483,653 bytes. The preprocessor files are `1 header byte for the version + bincode` (`src/compiler/preprocessor_cache.rs:48`, doc comment "The current format is 1 header byte for the version + bincode encoding"; a real file starts `02 01 00 ...`). **Rule for the tool:** a file that does not start with `PK\x03\x04` is passed through unchanged in both modes and counted in a `passthrough` field (356 in the aged cache, 67 in the fresh cache).

**Entry format** (sccache `v0.20.1`, `src/cache/cache_io.rs`, fetched with curl):

- `cache_io.rs:278` `// We're going to declare the compression method as "stored",` then `:283` `.compression_method(CompressionMethod::Stored)` (with `.system(System::Unix)` and the file's unix mode).
- `cache_io.rs:294-298` the level: `std::env::var("SCCACHE_CACHE_ZSTD_LEVEL")` ... `.unwrap_or(3);` then `zstd::stream::copy_encode(from, &mut self.zip, compression_level)?;`
- Reader: `cache_io.rs:114` `if file.compression() != CompressionMethod::Stored {` (rejects anything else) and `:118` `zstd::stream::copy_decode(file, to).or(Err(DecompressionFailure))?;`
- Member names: for Rust, the output file name (`libserde-cf3fe5518a7e8df6.rlib`, `...rmeta`), plus `stderr` (and `stdout` only if not empty); for C, `obj`. Unix mode of output members `0o100640` (as seen), `stderr` `0o100644`.
- The zip header fields of a real entry: version 10, flags 0, method 0, time 0, date `0x0021` (1980-01-01), then CRC and sizes. The "compressed" and "uncompressed" size fields both hold the zstd frame length, **not** the decoded length. Frames are written by the streaming encoder, so the frame header has no content size; use the streaming decoder, not `bulk::decompress`.
- Why the dates are fixed: sccache depends on `zip = { version = "9", default-features = false }` (`Cargo.toml:124`), and in zip 9.10.0 `DateTime::default_for_write()` returns `DateTime::default()` (1980-01-01) when the `time` feature is off but the current time when it is on (`zip-9.10.0/src/datetime.rs:203-221`, and the `default` feature list in its `Cargo.toml` includes `"time"`).

**Decode and repack, validated** (10 members from real entries, all decoded, all `copy_encode(.., 3)` re-encodes byte-identical to the stored frame; repack size = decoded sum + about 128 bytes per member):

```rust
// Source: validated against zip 9.10.0 + zstd 0.13.6 on real sccache 0.20.1 entries (this session)
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, System, ZipArchive, ZipWriter};

/// None = not a zip entry we understand: the caller passes the bytes through unchanged.
fn decode_entry(bytes: &[u8]) -> Option<Vec<u8>> {
    if !bytes.starts_with(b"PK\x03\x04") { return None; }
    let mut ar = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..ar.len() {
        let mut f = ar.by_index(i).ok()?;
        if f.compression() != CompressionMethod::Stored { return None; }
        let name = f.name().ok()?.into_owned();                 // zip 9.10: name() returns ZipResult<Cow<str>>
        let mode = f.unix_mode();
        let mut stored = Vec::new(); f.read_to_end(&mut stored).ok()?;
        let mut dec = Vec::new(); zstd::stream::copy_decode(&stored[..], &mut dec).ok()?;  // cap dec.len() in the real tool
        let mut o = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored).system(System::Unix);
        if let Some(m) = mode { o = o.unix_permissions(m); }
        out.start_file(&name, o).ok()?;
        out.write_all(&dec).ok()?;
    }
    Some(out.finish().ok()?.into_inner())
}
```

Member order is kept as read. Decoded size is about 3.9x the stored size on rlib/rmeta (8,092,118 stored bytes became 31,737,980 decoded in the 10-member sample) and **4.6x over the whole aged cache** (9.02 GB to 41.33 GB logical).

**Optional cheap add-on for Phase 3:** in the decoded pass also count how many members re-encode byte-exact at level 3 (`zstd::stream::copy_encode(&dec[..], &mut re, 3)`, compare with the stored frame). It was 10 of 10 here. It costs one more CPU pass; keep it behind a flag (`--check-reencode`), off by default.

### F4. Fill procedure (answers question 3, MEAS-01)

**Commit range (Claude's discretion, decided here).** Use the **20 consecutive first-parent commits of SliceFS `develop` that end at `7cc309de11763952febce324ba9b6cbe0a0876bd`**. Why not "main": the local `main` is stale (`git rev-parse main` = `2aaef965...`, older than v2.7.0), and the first-parent history of `main` is one merge per release with very large jumps. `develop`'s first-parent history is one merge per pull request. `7cc309de` is the develop tip that was merged into v2.7.0, and its tree is identical to the tag's tree: `git rev-parse 7cc309de^{tree} v2.7.0^{tree}` printed `a95155d17866c7bc54fe7be3a281a2a06cd67a82` twice [VERIFIED]. This is a (small) departure from the CONTEXT wording "on SliceFS main"; flag it in the plan so the user can object. The list, oldest first (`git log --first-parent --format=%h 7cc309de -n 20 --reverse`):

```
9894f99b b3454fd9 9c15fff0 76334b66 9075fd26 b647df51 04e794e2 3b900c48 9deb6af5 e122c6b1
ac48d369 d458cfb7 997afe7b b177d260 ea3e34cc a41acd08 9ed25e19 763f885c 1b5c638d 7cc309de
```

Note: 6 of the 19 steps after the first change no Rust file and add no cache entry (`9c15fff0`, `9075fd26`, `ac48d369`, `d458cfb7`, `ea3e34cc`, `a41acd08`; each built in 0 to 1 s), and the last one (`7cc309de`) changes 16 files by 30 lines (`git diff --shortstat 1b5c638d 7cc309de -- crates vendor benchmarks Cargo.toml Cargo.lock`: 16 files changed, 30 insertions, 30 deletions; it looked like a version bump, not read in detail). That is realistic for "20 consecutive merges", but the plan should say so in the report. If the user wants 20 steps that all change code, pick the last 20 states with a non-empty Rust diff instead (a one-line `git diff --name-only a b -- crates vendor benchmarks Cargo.toml Cargo.lock` filter); this is a judgement call, not a technical need.

**All 20 built.** `cargo build --workspace --all-targets` returned rc=0 for every one of the 20 commits with toolchain 1.100.1 on `x86_64-apple-darwin` [VERIFIED: probe run; per-commit seconds in the table below].

**Exact environment of the fill script** (the one used in the probe):

```zsh
export PATH="$HOME/.cargo/bin:$PATH"                       # not on PATH in non-login shells here
export RUSTUP_TOOLCHAIN=1.100.1-x86_64-apple-darwin        # see Pitfall 1
export RUSTC_WRAPPER=sccache
export CARGO_INCREMENTAL=0                                 # see Pitfall 2
export SCCACHE_DIR=<fresh dir outside the repo and outside the aged cache>
export SCCACHE_CACHE_SIZE=50G
export SCCACHE_SERVER_PORT=4297                            # dedicated server, see Pitfall 3
export SCCACHE_IDLE_TIMEOUT=0                              # do not let the server exit between commits
cd <fixed clone path>                                      # absolute paths are part of the key: one fixed path for the whole run
git checkout --quiet <commit>
cargo build --workspace --all-targets
```

SliceFS ships `.cargo/config.toml` with `[build] rustc = "rustc"` and `PKG_CONFIG_PATH = { value = ".pkgconfig", relative = true, force = false }` (`slicefs@v2.7.0:.cargo/config.toml`). Both are harmless here (FUSE-T `fuse-t.pc` is installed; the build needed nothing else). The clone must stay at one path for the whole run, and the same path must be used by the determinism builds. Cargo passes absolute paths in the rustc arguments (`--out-dir`, `-L dependency=`), sccache hashes the arguments (`docs/Caching.md`: "Parsed arguments from the rustc invocation"), and debug info embeds the working directory (PITFALLS.md Pitfall 3, `SCCACHE_BASEDIRS` is the later cure and is out of scope here). Measured: two builds at the same path gave the same 387 keys (MEAS-04 below).

**Measured on this machine** (path `.../fill-probe/slicefs-fill`, dedicated server; steps 8 to 20 overlapped with other CPU-heavy jobs, so the later times are inflated):

| Step | Commit | Seconds | Files in cache after |
|------|--------|---------|----------------------|
| 1 | 9894f99b | 128 (cold; PROJECT.md says 125) | 386 |
| 2 | b3454fd9 | 69 | 394 |
| 3 | 9c15fff0 | 1 | 394 |
| 4 | 76334b66 | 28 | 396 |
| 5 | 9075fd26 | 1 | 396 |
| 6 | b647df51 | 28 | 398 |
| 7 | 04e794e2 | 68 | 406 |
| 8 | 3b900c48 | 39 | 408 |
| 9 | 9deb6af5 | 112 | 416 |
| 10 | e122c6b1 | 88 | 424 |
| 11 | ac48d369 | 1 | 424 |
| 12 | d458cfb7 | 1 | 424 |
| 13 | 997afe7b | 104 | 432 |
| 14 | b177d260 | 68 | 434 |
| 15 | ea3e34cc | 0 | 434 |
| 16 | a41acd08 | 1 | 434 |
| 17 | 9ed25e19 | 86 | 441 |
| 18 | 763f885c | 35 | 443 |
| 19 | 1b5c638d | 17 | 443 |
| 20 | 7cc309de | 82 | 454 |

Total 957 s (about 16 min) with the persistent `target/` between commits. **Final fresh cache: 454 files, 569,775,794 apparent bytes (about 543 MiB, the two `CACHEDIR.TAG` files excluded), 570,703,872 allocated bytes, 557,336 KiB by `du -sk`**; 387 main entries (Rust 316, C/C++ 52, assembler 19, from the server stats `cache_misses`) and 67 preprocessor files [VERIFIED: server `--stats-format json` and `find`]. After step 1 alone the cache was 386 files / 267,728,998 bytes (PROJECT.md: "239 → 238 MiB"; same order).

**Persistent `target/` vs `cargo clean` between commits.** PITFALLS.md says to "record how each commit's cache was built: clean target each time". I measured both. With a persistent `target/`, cargo only calls rustc for changed crates and their dependents, so sccache sees few requests. With `rm -rf target` before each commit, every unit goes through sccache and unchanged units hit. **Measured, same 20 commits, same path, a second empty cache, `rm -rf target` before every commit:** all 20 built (rc=0), 1,676 s in total (28 min, against 957 s / 16 min for the persistent run; both with other jobs running part of the time), and the result is the same cache: **454 files in both, 0 keys only in one, 569,775,794 bytes in both; 288 files byte-identical and 166 zip entries differing only in member order, none differing in any member's bytes** [VERIFIED: key and member comparison script in this session]. So a persistent `target/` gives the same cache in 43% less time. **Recommendation:** persistent `target/` (checkout, build, next commit) as the primary fill, with `rm -rf target` available as a `--clean` flag of the script, and the report states which one was used. Do not switch between the two inside one fill.

**What the stats show about cacheability** (cold step 1, `sccache --show-stats`): 574 compile requests, 321 executed, 319 cache misses (Rust 248, C/C++ 52, Assembler 19), 0 hits; non-cacheable reasons `crate-type 178`, `crate-type (bin) 45`, `crate-type (proc-macro) 13`, `crate-type (cdylib) 1`. So `--all-targets` produces about 240 compilations that never reach the cache (test, bench, bin, proc-macro). That is why the plain cache of a whole workspace build is only about 250 MB.

### F5. Sizes on macOS (answers question 5)

- **Apparent size** = `Metadata::len()` summed over regular files.
- **Allocated size** = `std::os::unix::fs::MetadataExt::blocks()` x 512, summed over regular files. `st_blocks` is in 512-byte units [CITED: doc.rust-lang.org std `MetadataExt::blocks`, "number of blocks allocated to the file, in 512-byte units"]. Verified on this machine (APFS, `/System/Volumes/Data`): a 1-byte file has `blocks=8` (4096 bytes, `blksize=4096`); a 664,730-byte sccache entry has `blocks=1304` = 667,648 bytes (163 x 4096) [VERIFIED: `stat -f '%z %b %k'`].
- Count regular files only (do not count directories); say so in the report. `du -sk` also counts directories, so it is slightly larger (fresh cache: `du -sk` 557,336 KiB; apparent 569,775,794 bytes = 556,421 KiB; allocated by `blocks x 512` 570,703,872 bytes = 557,328 KiB, the 8 KiB difference to `du` being directories). Do not mix the two methods in one table.
- APFS clones, sparse files and transparent compression can make st_blocks differ from "real" use. None of those apply to files written by sccache or by the store (both write plain files); the aged cache is read in place and not copied.

### F6. MEAS-04 determinism (answers question 4)

**What makes sccache entries non-identical** (reasoning from source, then confirmed by the run):

1. **Zip timestamps: not a source of difference.** All 17,688 members of the aged cache are dated 1980-01-01 and `zip 9` without the `time` feature cannot write another date (F3).
2. **Member order: a source of difference.** The Rust outputs are held in a `HashMap<String, ArtifactDescriptor>` (`sccache@v0.20.1:src/compiler/rust.rs:399` `outputs: HashMap<String, ArtifactDescriptor>,`) and written out in iteration order (`rust.rs:2644-2646` `fn outputs<'a>(&'a self) -> Box<dyn Iterator<Item = FileObjectSource> + 'a> {` / `Box::new(self.outputs.iter().map(|(k, v)| FileObjectSource {`; consumed at `src/compiler/compiler.rs:833` `CacheWrite::from_objects(outputs, &pool)`). Rust's `HashMap` order is randomly seeded per map, so the same crate can be written as `[rlib, rmeta, stderr]` once and `[rmeta, rlib, stderr]` the next time.
3. **Compiler output bytes** (embedded paths, build ids): these would change members. With the same path and toolchain they did not (below).

**Measured** (commit `7cc309de`, path `.../fill-probe/slicefs-det`, two empty caches A and B, separate servers on ports 4301 and 4302, `rm -rf target` before each build, 221 s and 238 s) [VERIFIED: run]:

| Question | Result |
|----------|--------|
| Same set of keys in A and B? | Yes: 387 files each, 387 common, 0 only in A, 0 only in B |
| Byte-identical files | 263 of 387 (all 67 preprocessor files and 196 of the 320 zip entries) |
| Zip entries with different bytes | 124 of 320 (39%; the same size every time) |
| Why they differ | Same member names, same member **stored bytes** (the zstd frames) for all 124; only the **order of the members** differs (for example `[rlib, rmeta, stderr]` against `[rmeta, rlib, stderr]` for `libzstd_sys`) |
| Preprocessor files | 67 of 67 identical |
| Server stats | A: 249 Rust, 52 C/C++, 19 assembler misses; 0 hits |

Consequences for the report and for later phases: (a) rustc output is deterministic at the same path and toolchain (equal keys prove all dependency rlibs were byte-equal, because a dependency's digest is part of a dependent's key); (b) the entry file is **not** byte-stable, only its member contents are; (c) whole-entry duplicate counting by file hash will miss entries that differ only in order, so also report a canonical figure: a hash over the member list sorted by name (cheap, optional: it needs no store); (d) a Phase 3 normalizer that sorts members would give identical entries on every rebuild.

**Script design.** `determinism.sh <commit>`: fixed clone path; for `run in A B`: `SCCACHE_DIR=<new empty dir>`, `SCCACHE_SERVER_PORT=<distinct>`, `rm -rf target`, `cargo build --workspace --all-targets`, save `sccache --show-stats`, `sccache --stop-server`. Then `slicecache-measure compare A B` prints: counts of keys in each, only-in-A/B, byte-identical, differ; for each differing zip entry the member lists in order, and per member whether the stored bytes and the decoded bytes are equal, with a one-line verdict "order only" when the sets and all member bytes are equal. **Both caches must be empty and the target removed**, otherwise the second build hits the first cache or cargo skips the compile and nothing is compared. Assert `Cache location` in the stats output equals the intended dir before trusting a run (the server fixes `SCCACHE_DIR` at start-up).

### F7. Accounting model for MEAS-03 (the chain)

Report the following chain per `(cache, mode, profile, zstd level)`. Every term is computed, none estimated. Verified numbers for the aged cache, raw mode, 4/8/32 level 1 are in the last column (all arithmetic checked).

| # | Term | Source | Aged raw 4/8/32 |
|---|------|--------|-----------------|
| A | `orig`: original sccache bytes (all files except `CACHEDIR.TAG`) | file sizes | 9,022,796,929 |
| B | `logical`: bytes handed to `FileWriter` in this mode (raw: = A; decoded: repacked zip bytes, with passthrough files as they are) | sum of body lengths | 9,022,796,929 |
| C | whole-entry duplicates: files whose BLAKE3 (of the **mode** bytes) was seen before: count and bytes | `blake3::hash` | 135 files, 3,475,993 bytes |
| D | `chunk_refs`, `unique_chunks`, `unique_chunk_bytes` | `for_each_entry` | 832,078 refs; 311,412 unique; 3,365,373,930 |
| E | chunk dedup saving beyond whole-entry dups = `(B - C.bytes) - D.unique_chunk_bytes` | arithmetic | 5,653,947,006 |
| F | manifest overhead = `sum_raw - D.unique_chunk_bytes` | pack tables | 29,102,042 |
| G | compression saving = `sum_raw - sum_stored` (raw and stored per object) | pack tables | 9,369,852 (zstd flag set on 6,684 objects) |
| H | stored payload = `sum_stored` = D + F - G | pack tables | 3,385,106,120 |
| I | index = `sum(count x 46 + 56)` over packs | pack tails | 14,735,980 |
| J | apparent store size = H + I (= sum of file lengths in the store dir) | `Metadata::len` | 3,399,842,100 |
| K | allocated store size = sum `blocks x 512` | `MetadataExt::blocks` | 3,400,052,736 |
| L | ratios, always against **A**: `J / A`, `K / A`; for decoded mode also `J / B` | arithmetic | 0.377 |

Rules: (1) in decoded mode all ratios use the **original** sccache bytes A as the denominator, and B is shown only as the logical size (otherwise decoding makes the store look better than it is); (2) the store tool and the report print the zstd level and the profile; (3) a check `H + I == J` is asserted at the end of each ingest (this found no mismatch in any run); (4) `sum_raw` includes manifest nodes, so F must be shown separately.

**Preview numbers (not the deliverable, they show the tool will produce sensible values):**

| Cache | Mode | Profile | Logical | Unique chunk bytes | Stored payload | Apparent | Allocated | Secs (one thread, machine busy) |
|-------|------|---------|---------|--------------------|----------------|----------|-----------|------|
| Aged (9,022,796,929) | raw | 4/8/32 | 9,022,796,929 | 3,365,373,930 | 3,385,106,120 | 3,399,842,100 | 3,400,052,736 | 88.7 |
| Aged | decoded | 4/8/32 | 41,329,848,917 | 9,769,946,887 | 2,713,637,955 | 2,748,915,725 | 2,749,050,880 | 418.2 |
| Fresh (569,775,794) | raw | 4/8/32 | 569,775,794 | 551,315,246 | 552,303,902 | 554,664,802 | 554,696,704 | 5.0 |
| Fresh | decoded | 4/8/32 | 2,351,494,758 | 1,720,110,609 | 487,660,874 | 494,012,622 | 494,043,136 | 25.9 |
| Fresh | raw | 2/4/16 | 569,775,794 | 549,102,338 | 552,215,317 | 556,894,479 | 556,924,928 | 5.8 |
| Fresh | decoded | 2/4/16 | 2,351,494,758 | 1,665,287,400 | 510,790,151 | 523,245,337 | 523,276,288 | 32.1 |
| Fresh | raw | 16/64/256 | 569,775,794 | 556,957,105 | 556,425,878 | 556,784,490 | 556,826,624 | 4.3 |
| Fresh | decoded | 16/64/256 | 2,351,494,758 | 1,884,306,267 | 491,066,017 | 491,999,977 | 492,036,096 | 26.4 |

Reading: the aged cache confirms the PROJECT.md baseline in raw mode (8.40 GiB to 3.17 GiB) and shows decoded mode 19% smaller still. The raw-mode gain is almost all chunk dedup (E is 5.65 GB; C only 3.5 MB; G is 0.3%), which means identical zstd frames recur across entries, so the "zstd already compressed it" worry of PITFALLS.md Pitfall 1 does not stop dedup on this data. In decoded mode the unique chunk bytes are larger (9.77 GB) but compress to 2.71 GB. The fresh cache shows almost no dedup in raw mode (2.7% smaller) and 13% smaller in decoded mode, mostly from per-chunk zstd of data that sccache had compressed per member. All of this is a preview: the plan must produce the real matrix.

**Throughput and memory.** One thread, store on the internal SSD: about 100 MB/s of logical bytes. Estimates for the matrix: aged raw about 1.5 min per profile, aged decoded about 7 min per profile (41 GB logical), fresh cache seconds. The three profiles can run as three processes in parallel (separate store dirs). To avoid decoding the aged cache three times the tool may hold the decoded body in memory and feed three stores in one pass (optional). The largest aged entry is 36.5 MB stored; at the 4.6x expansion the largest decoded body may be about 170 MB held in RAM. `[ASSUMED]`: peak RSS was not measured; the plan should cap decoded size (see Security Domain) and record `/usr/bin/time -l` for the largest run.

## Common Pitfalls

### Pitfall 1: The default Rust toolchain on this machine is a nightly
**What goes wrong:** `rustup show` reports `nightly-2026-02-11-x86_64-apple-darwin (active, default)`. SliceFS has no `rust-toolchain.toml`, so a plain `cargo build` in the fill clone silently uses the nightly, the cache keys contain a different compiler, and the "pinned 1.100.1" decision is broken.
**How to avoid:** the fill script sets `RUSTUP_TOOLCHAIN=1.100.1-x86_64-apple-darwin` (the installed name, checked with `rustup toolchain list`); the slicecache repo gets `rust-toolchain.toml` with `channel = "1.100.1"`. Also `~/.cargo/bin` is not on `PATH` in non-login shells here, so scripts must `export PATH="$HOME/.cargo/bin:$PATH"`.
**Warning signs:** `rustc -V` inside the script prints something other than `rustc 1.100.1 (20ddd0171 2026-11-25)`. Print it at the start of every script and abort if it differs.

### Pitfall 2: Incremental compilation
**What goes wrong:** cargo defaults to incremental for workspace members in the dev profile; per `docs/Rust.md` (v0.20.1) "sccache exits with an error when `CARGO_INCREMENTAL=1` is set" and otherwise leaves those crates uncached.
**How to avoid:** `CARGO_INCREMENTAL=0` in the environment of every cargo call [VERIFIED: probe run, 316 Rust entries incl. all workspace crates, no incremental errors].
**Warning signs:** the number of Rust cache misses after step 1 is far below about 250.

### Pitfall 3: The sccache server is shared and fixes its settings at start
**What goes wrong:** `SCCACHE_DIR` is read when the server starts. An already running server (the user's normal one, default port 4226) keeps writing to its own directory, and stopping it would disturb other builds. A server also exits after 10 minutes idle by default.
**How to avoid:** a dedicated port per run (`SCCACHE_SERVER_PORT=4297`), `SCCACHE_IDLE_TIMEOUT=0` for the fill, and at the start of the script check `sccache --show-stats --stats-format json` has `cache_location` equal to the intended directory and `max_cache_size` equal to 53687091200 (50 GiB) [VERIFIED: both printed as expected]. At the end `sccache --stop-server` on that port (a server with idle timeout 0 never exits by itself). Never touch the default port.
**Warning signs:** `Cache location` shows the default `~/Library/Caches/Mozilla.sccache`, or `pgrep -fl sccache` shows a server before the run starts that is not yours.

### Pitfall 4: `zip` default features turn on timestamps
**What goes wrong:** `zip = "9"` with default features enables `time`; `SimpleFileOptions::default()` then stamps the current time, so two repacks of the same entry differ and the whole-entry duplicate count and the determinism check are polluted. Another crate in the tree that enables `zip/time` through feature unification would do the same.
**How to avoid:** `default-features = false` (as sccache does), plus a unit test that repacks the same input twice and asserts equal bytes and a 1980-01-01 date; run `cargo tree -e features -i zip` once and check `time` is absent.

### Pitfall 5: Reusing a store directory, or opening one with another profile
See Pattern 1. A test asserts that the tool exits with an error on a non-empty `--store`.

### Pitfall 6: Counting the wrong files
**What goes wrong:** `CACHEDIR.TAG` (2 files), `preprocessor/` files (356, not zip), and the `lock-*` files of the store (0 bytes) distort counts.
**How to avoid:** skip `CACHEDIR.TAG`; pass non-zip files through and report `passthrough`; report the store's lock files as zero-byte files; keep the file counts in the JSON. The aged cache count is 7,413 (7,415 minus the two tag files).

### Pitfall 7: Throughput numbers from a busy machine
The preview timings above overlapped with 1 to 2 concurrent cargo builds. Report timings only from an idle run, or label them "busy". Time is not a deliverable of this phase; sizes are.

### Pitfall 8: The aged cache is "less controlled"
It mixes several projects and toolchains, so its dedup comes largely from the same crates built under different keys. The report should say so and must not present the aged numbers as "20 commits of one project". Also say that raw-mode gain there is almost all chunk dedup, not whole-entry duplicates (Pitfall 4 in PITFALLS.md warns about the opposite case).

### Pitfall 9: Zip bombs and memory in the decoder
Decoding the aged cache expands 9 GB to 41 GB. The tool reads local files the user owns, but a damaged entry could decode to a huge buffer. Cap decoded member size (for example 1 GiB), treat a failed decode as passthrough (count it in a `decode_failed` field, never panic), and decode with the streaming API.

## Code Examples

### Reading pack tables (validated against real stores)

```rust
// Source: pack format at slicefs@v2.7.0:crates/storage-engine/src/pack.rs:3-6, 21-25
struct PackStats { count: u64, payload: u64, raw: u64, stored: u64, zstd_objects: u64, table_tail: u64 }

fn read_pack(path: &std::path::Path) -> anyhow::Result<PackStats> {
    let b = std::fs::read(path)?;
    anyhow::ensure!(b.len() >= 56, "pack too short: {}", path.display());
    let t = &b[b.len() - 56..];
    anyhow::ensure!(&t[..8] == b"slfspak2", "not a v2.7.0 pack: {}", path.display());
    let count = u32::from_le_bytes(t[8..12].try_into()?) as usize;
    let dlen  = u32::from_le_bytes(t[12..16].try_into()?) as usize;
    anyhow::ensure!(b.len() == dlen + count * 46 + 56, "pack length mismatch: {}", path.display());
    let (mut raw, mut stored, mut nz) = (0u64, 0u64, 0u64);
    for i in 0..count {
        let e = &b[dlen + i * 46..dlen + (i + 1) * 46];
        stored += u32::from_le_bytes(e[37..41].try_into()?) as u64;
        raw    += u32::from_le_bytes(e[41..45].try_into()?) as u64;
        if e[45] == 1 { nz += 1; }
    }
    Ok(PackStats { count: count as u64, payload: dlen as u64, raw, stored, zstd_objects: nz, table_tail: (count * 46 + 56) as u64 })
}
// packs live at <store>/pack/<h2>/<name>; skip every other file (lock-*, local/scratch)
```

Packs are at most a few hundred MB, so `fs::read` is fine; a streaming read of only the tail and table is a possible refinement.

### Sizes of a directory

```rust
// Source: std::os::unix::fs::MetadataExt::blocks, 512-byte units (verified on APFS)
use std::os::unix::fs::MetadataExt;
fn sizes(files: &[std::path::PathBuf]) -> std::io::Result<(u64, u64)> {
    let (mut apparent, mut allocated) = (0u64, 0u64);
    for p in files { let m = std::fs::metadata(p)?; apparent += m.len(); allocated += m.blocks() * 512; }
    Ok((apparent, allocated))
}
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| STACK.md: sccache 0.21.0 | sccache **0.20.1 is installed** and was the one read for this phase | — | Entry format is the same in the two (STACK.md read `cache_io.rs` at `main`); the aged cache was written by 0.20.x |
| STACK.md: tag = commit `0bb4071...` | the commit is `223f7a6...`, `0bb4071...` is the tag object | this research | Documentation fix only; the Cargo dependency line is unchanged |
| PITFALLS.md: "the zip crate default timestamp was not verified" | verified: fixed 1980-01-01 with `default-features = false`; current time with default features | this research | Zip headers are never a source of difference between two entries of equal members |

**Deprecated/outdated:** none for this phase.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | No MSRV is declared by SliceFS crates; an MSRV for the tool is not stated | Standard Stack | None for this phase: the toolchain is pinned to 1.100.1 |
| A2 | `store.renew()` is not needed for a single offline process (two clean runs of 89 s and 419 s support it) | F1 | A longer or concurrent run could lose the lease; the cure is a `renew()` call every 15 s, which the plan should include anyway |
| A3 | The largest decoded body is about 170 MB (4.6x of 36.5 MB); peak RSS not measured | F7 | Out-of-memory on a small machine; the plan records max RSS and caps decoded size |
| A4 | Throughput numbers (about 100 MB/s one thread) hold on an idle machine | F7 | Only affects the time estimate of the matrix |
| A5 | Using `develop` first-parent history instead of "main" is acceptable to the user | F4 | The user wanted `main`; the range is easy to change (one list in a file) |

## Open Questions

1. **Which 20 commits: "20 consecutive merges" or "20 code-changing states"?**
   - What we know: 6 of the 19 later merges do not change Rust, so they add nothing to the cache; the last is a version bump.
   - What's unclear: whether the user counts those.
   - Recommendation: use the 20 consecutive merges as recorded (it matches "consecutive commits"), state the 6 empty steps in the report; offer the filtered list as a follow-up if the dedup figure looks thin.
2. **Should the report add a per-member-type breakdown (rlib, rmeta, obj, stderr)?**
   - What we know: PITFALLS.md Pitfall 4 asks for it; MEAS-03 does not. Counting logical bytes per member type is cheap in decoded mode; attributing unique chunk bytes per type is not (a chunk can be shared across types).
   - Recommendation: optional. Do logical and stored bytes per member type (cheap); skip chunk attribution.
3. **Primary zstd level for the store: 1 (SliceFS default) or 3 (sccache's level)?**
   - Recommendation: 1 for the matrix, plus one level-3 run (aged, decoded, 4/8/32). Difference is about 2%.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Rust toolchain 1.100.1 | tool build, fill | ✓ | `rustc 1.100.1 (20ddd0171 2026-11-25)`; also 1.100.0 and stable (= 1.100.0), nightlies | — |
| `cargo` on PATH | scripts | ✗ in non-login shells | at `~/.cargo/bin/cargo` | `export PATH="$HOME/.cargo/bin:$PATH"` in every script |
| default toolchain | — | nightly-2026-02-11 (active default) | — | `rust-toolchain.toml` + `RUSTUP_TOOLCHAIN` |
| sccache | fill, determinism | ✓ | 0.20.1 at `~/.cargo/bin/sccache` | — |
| SliceFS clone | fill | ✓ | `~/projects/slicefs`, tag v2.7.0 present; working tree was not touched (read with `git archive`, `git log`, `git clone --local --no-checkout` into a scratch path) | — |
| FUSE-T / pkg-config | building `slicefs` crates | ✓ | `fuse-t.pc` in `/usr/local/lib/pkgconfig`; `pkg-config` at `~/.local/bin` | — |
| Network (github.com) | git dependency | ✓ (public repo) | — | `cargo vendor` or a local path override if offline |
| Disk | stores and caches | ✓ | 480 GiB free on `/System/Volumes/Data`; 12 + 6 stores about 25 GB, 4 GB `target/` per clone | — |
| CPU | parallel profile runs | ✓ | 32 logical CPUs (`hw.ncpu`) | — |
| `cargo-nextest` | tests | ✗ | — | `cargo test` |
| python3 | optional ad-hoc checks | ✓ 3.9.6 | — | not required by the plan |

**Missing dependencies with no fallback:** none.
**Missing dependencies with fallback:** `cargo` on PATH, nextest.

Use a **durable fixed path** for the fill clone and the caches, for example `~/slicecache-measure/{slicefs-fill,sccache-fill,stores}` (not a temp directory; a reboot can clear those). The path is part of the sccache key, so do not move the clone after the fill.

## Validation Architecture

> `workflow.nyquist_validation` is `true` in `.planning/config.json`.

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust built-in test harness (`cargo test`); `tempfile` 3 for stores |
| Config file | none; `rust-toolchain.toml` pins 1.100.1 (Wave 0) |
| Quick run command | `cargo test -p slicecache-measure --lib` |
| Full suite command | `cargo test --workspace` |

### Phase Requirements -> Test Map

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| MEAS-01 | `scan` lists files, skips `CACHEDIR.TAG`, classifies zip / non-zip, sums apparent and allocated bytes of a synthetic cache dir | unit (tempdir) | `cargo test -p slicecache-measure cache::` | ❌ Wave 0 |
| MEAS-01 | fill script prints toolchain, checks `cache_location`, per-commit rc and seconds, and file count | smoke (manual, 2 commits) | `scripts/measure/fill-sccache.sh --commits 2` | ❌ Wave 0 |
| MEAS-02 | `decode_entry`: a synthetic zip with Stored members holding zstd frames decodes to the originals; repack twice gives equal bytes; 1980 date | unit | `cargo test -p slicecache-measure entry::` | ❌ Wave 0 |
| MEAS-02 | ingest of two synthetic entries in a tempdir store, both modes, both a default and a custom profile: root key listing returns the original bytes length; `FileReader` read-back equals the input | integration | `cargo test -p slicecache-measure --test ingest_roundtrip` | ❌ Wave 0 |
| MEAS-02 | non-zip file passes through unchanged in decoded mode and is counted | unit | `cargo test -p slicecache-measure entry::passthrough` | ❌ Wave 0 |
| MEAS-03 | `read_pack` on a store the test just built: `sum(raw) == unique_chunk_bytes + manifest_bytes`, `payload + table_tail == sum of file lengths`, `zstd_objects` > 0 for compressible input and 0 for random input | integration | `cargo test -p slicecache-measure --test ingest_roundtrip packs` | ❌ Wave 0 |
| MEAS-03 | two identical entries give 1 whole-entry duplicate and no new unique chunk; a second entry that shares most bytes gives `unique_chunk_bytes` below the sum | integration | same file | ❌ Wave 0 |
| MEAS-03 | accounting identities hold (`H + I == J`) and the program exits non-zero if they do not | unit | `cargo test -p slicecache-measure account::` | ❌ Wave 0 |
| MEAS-03 | `read_pack` rejects bad magic and a length mismatch | unit | `cargo test -p slicecache-measure packs::` | ❌ Wave 0 |
| MEAS-03 | `--store` non-empty is refused | unit | `cargo test -p slicecache-measure store::refuses_non_empty` | ❌ Wave 0 |
| MEAS-04 | `compare` on two synthetic caches whose entries differ only in member order reports "order only" and zero member byte differences; equal caches report all identical; a differing member is reported by name | unit | `cargo test -p slicecache-measure compare::` | ❌ Wave 0 |
| MEAS-04 | `determinism.sh` end to end on one small commit | smoke (manual) | `scripts/measure/determinism.sh <commit>` | ❌ Wave 0 |
| All | whole matrix run on the **fresh** cache, then spot-check one JSON field against `du -sk` of the store | smoke | `scripts/measure/run-matrix.sh --cache fresh` | ❌ Wave 0 |

### Sampling Rate
- **Per task commit:** `cargo test -p slicecache-measure --lib` (under 30 s).
- **Per wave merge:** `cargo test --workspace` and `cargo clippy --workspace -- -D warnings`.
- **Phase gate:** full tests green, one smoke ingest of the fresh cache in both modes at 4/8/32 with the identities passing, then the full matrix.

### Wave 0 Gaps
- [ ] `Cargo.toml` (workspace), `rust-toolchain.toml`, `.gitignore` entry for `/target`
- [ ] `crates/slicecache-measure/` skeleton and the test files above
- [ ] a small helper in the tests that builds a synthetic sccache entry (zip with Stored members holding `zstd::stream::copy_encode` output at level 3) and a synthetic cache directory with `k0/k1/<64 hex>` names
- [ ] `scripts/measure/*.sh` with a `--dry-run` that prints the environment and the toolchain
- No framework install is needed (`cargo test`).

## Security Domain

> `security_enforcement` is enabled in `.planning/config.json` (`security_asvs_level: 1`, `security_block_on: high`).

The tool is offline, runs as the local user, opens no socket and starts no daemon. It reads files the user already owns (sccache caches) and writes only under directories it is given. The relevant risks are local-file ones.

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | no accounts, no network |
| V3 Session Management | no | none |
| V4 Access Control | yes (file level) | read-only open of the aged cache; the tool never writes under `~/Library/Caches/Mozilla.sccache` (a test with a read-only dir copy); refuse `--store` inside the cache dir |
| V5 Input Validation | yes | treat every cache file as untrusted bytes: check `PK\x03\x04`, require `Stored`, cap decoded member size, cap member count, treat decode errors as passthrough, never `unwrap` on cache content |
| V6 Cryptography | no (hashing only) | BLAKE3 through the `blake3` crate, never hand-rolled; not used for security |
| V12 Files and resources | yes | do not extract members to disk by name (the tool never writes member names to paths, so zip path traversal cannot occur); store directories are new and created by the tool |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Decompression bomb in a damaged or crafted entry | Denial of service | Cap decoded size per member and per entry; streaming decode with a limit; count `decode_failed` |
| Zip member name with `../` | Tampering | Names are only read and written back into an in-memory zip; never used as filesystem paths |
| Modifying the aged cache by mistake | Tampering | Open with read-only access; scripts never set `SCCACHE_DIR` to it; a test or assertion that the file count and mtimes of the root are unchanged is optional |
| A stale sccache server writing to the aged cache | Tampering | Dedicated port and `cache_location` check (Pitfall 3) |
| Supply chain (git dependency, crates) | Tampering | Pin tag, commit `Cargo.lock`, packages checked by the legitimacy seam (all OK) |

## Sources

### Primary (HIGH confidence)
- SliceFS `v2.7.0` source (tag tree, read in this session): `Cargo.toml`, `.cargo/config.toml`, `crates/chunk-store/{Cargo.toml,src/lib.rs,src/engine.rs,src/file.rs}`, `crates/object-core/{Cargo.toml,src/lib.rs}`, `crates/storage-engine/{Cargo.toml,src/lib.rs,src/pack.rs,src/codecs.rs,src/store.rs,src/writer.rs}`, `crates/storage/src/shared_dir.rs`.
- sccache `v0.20.1` source (fetched with curl from the tag): `src/cache/cache_io.rs`, `src/cache/disk.rs`, `src/cache/utils.rs`, `src/compiler/compiler.rs`, `src/compiler/rust.rs`, `src/compiler/preprocessor_cache.rs`, `Cargo.toml`, `docs/Rust.md`, `docs/Caching.md`.
- `zip` 9.10.0 source from the local cargo registry (`src/datetime.rs`, `src/write/options.rs`, `Cargo.toml` features).
- Runs on this machine in this session: prototype builds against the git dependency; 3 profiles x 2 modes on the fresh cache; aged cache raw and decoded at 4/8/32; the 20-commit fill; the determinism builds and comparison; stat and APFS checks. Scripts and outputs are in the scratchpad, not in the repo.
- `gsd-tools query package-legitimacy check` for the crates in the audit.

### Secondary (MEDIUM confidence)
- `std::os::unix::fs::MetadataExt::blocks` documentation (512-byte units), confirmed by `stat` output.

### Tertiary (LOW confidence)
- None used for claims in this file.

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH. The exact manifest compiled; all crates pass the legitimacy check.
- Architecture and accounting: HIGH. Identities were checked on real stores of 0.4 to 3.4 GB.
- Fill procedure: HIGH that all 20 commits build and about 16 min on this machine; MEDIUM for timing on an idle machine.
- MEAS-04: HIGH for this commit and path (one pair of builds); a second pair on another commit would raise it further (optional).
- Pitfalls: HIGH for items measured or read in source.

**Research date:** 2026-12-17
**Valid until:** 2026-12-31 for the machine facts (toolchain list, sccache version); the tag `v2.7.0` and the sccache 0.20.1 source do not change.
