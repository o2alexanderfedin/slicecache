# Phase 1: Aged-Cache Dedup Measurement - Context

**Gathered:** 2026-12-17
**Status:** Ready for planning

<domain>
## Phase Boundary

An offline measurement, with no daemon and no network. Fill one fresh sccache cache from about 20 consecutive commits of SliceFS. Then store that cache, and the existing 8.4 GiB aged cache, in a SliceFS chunk store in two modes: as sccache wrote it (zip + zstd), and with the zstd decoded before chunking. Report whole-entry duplicates, chunk dedup and compression as separate figures, with apparent size, allocated size and index size. Also report whether building the same input twice gives byte-identical sccache entries.

</domain>

<decisions>
## Implementation Decisions

### Tool form
- The tool is a Rust binary crate `crates/slicecache-measure` in a new Cargo workspace at the repo root. It uses the SliceFS crates (`chunk-store`, `object-core`, and `storage-engine` if needed) as git dependencies pinned to tag `v2.7.0`, plus `zip` and `zstd` 0.13. — **Reversibility:** costly — this sets the repo's first Cargo layout and the SliceFS pin that every later phase builds on

### Data set
- Measure two caches: (a) a fresh cache filled from about 20 consecutive SliceFS commits (the controlled data set, for success criterion 1), and (b) the existing aged cache in `~/Library/Caches/Mozilla.sccache` (8.4 GiB, 7415 files, several projects and toolchains) as a second, less controlled data point. Read the aged cache only. Do not change it.

### Project
- The fresh fill builds SliceFS (local clone at `~/projects/slicefs`). The run uses a separate worktree or clone at one fixed path, so the local working copy is not touched.

### Chunk sizes
- Run the default FastCDC profile of 4/8/32 KiB plus two more, 2/4/16 KiB and 16/64/256 KiB. Each profile runs in both modes on both caches.

### Decided autonomously
- [Fill] Q: 'Build command per commit' → Selected: 'cargo build --workspace --all-targets (debug)' — one line in the fill script
- [Fill] Q: 'Cache location' → Selected: 'fresh SCCACHE_DIR outside the repo (not in the repo, not the aged cache), SCCACHE_CACHE_SIZE=50G so nothing is evicted' — environment setting only
- [Fill] Q: 'Toolchain' → Selected: 'pin 1.100.1 for the whole run (installed)' — one value
- [Modes] Q: 'Decoded mode shape' → Selected: 're-pack each entry as a zip whose members are stored uncompressed (zstd decoded), then chunk that' — normalizer is local to the tool
- [Report] Q: 'Figure definitions' → Selected: 'whole-entry dups by BLAKE3 of each entry file; allocated size from st_blocks*512; index size = store metadata/index files on disk' — analysis code only
- [MEAS-04] Q: 'Determinism test' → Selected: 'build one commit twice from a clean target into two empty caches, same path and toolchain, then compare entries key by key (byte-identical or not; if not, show which zip members differ)' — test script only
- [Report] Q: 'Report location' → Selected: 'docs/measurements/ as Markdown, with the raw JSON beside it; large data stays outside the repo' — moving a file is trivial

### Claude's Discretion
- The exact commit range for the fill: 20 consecutive commits on SliceFS main that build with 1.100.1, ending at or near tag v2.7.0.

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- No source code yet. This phase creates the first Cargo workspace.
- SliceFS v2.7.0: `chunk_store::file::FileWriter` (streaming FastCDC plus manifest), `object_core::ChunkProfile` (default 4/8/32 KiB), BLAKE3 IDs, zstd per object. The in-memory store exists for tests. See `.planning/research/STACK.md`, "SliceFS reuse notes".

### Established Patterns
- From the project constraints: traits with a DI composition root, no globals, in-memory parts for tests. The measurement tool is a binary, so it can stay simple, but it keeps the chunking and store access behind small functions that later phases can reuse.

### Integration Points
- CI: `.github/workflows/gitflow.yml` runs only the branch policy. A Rust CI job (build + test) can be added here.
- Process: git-flow. This work happens on `feature/phase-01-dedup-measurement` and goes into `develop` by PR.

</code_context>

<specifics>
## Specific Ideas

- Baseline numbers to compare against (from PROJECT.md): an old sccache folder of 8.4 GiB went to 3.2 GiB in a SliceFS store. One fresh cache of one build gives no gain (239 → 238 MiB).
- sccache entries are zip files whose members are marked "Stored" but contain zstd frames (default level 3). This is the reason for the decoded mode.

</specifics>

<deferred>
## Deferred Ideas

None. The discussion stayed within the phase scope.

</deferred>
