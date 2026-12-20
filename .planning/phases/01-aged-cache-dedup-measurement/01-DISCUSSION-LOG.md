# Phase 1: Aged-Cache Dedup Measurement - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-17
**Phase:** 1-Aged-Cache Dedup Measurement
**Areas discussed:** Tool form, Data set, Project, Chunk sizes

---

## Tool form

| Option | Description | Selected |
|--------|-------------|----------|
| Rust crate (Recommended) | New workspace, crates/slicecache-measure, SliceFS git dep pinned v2.7.0 | ✓ |
| Script + SliceFS CLI | Shell/Python driving SliceFS storage-cli | |

**User's choice:** Rust crate

## Data set

| Option | Description | Selected |
|--------|-------------|----------|
| Fresh fill only | Exactly the roadmap: one controlled cache | |
| Fresh + existing 8.4 GiB | Also measure the real aged cache as a second data point | ✓ |
| Existing 8.4 GiB only | No build time, uncontrolled | |

**User's choice:** Fresh + existing 8.4 GiB

## Project

| Option | Description | Selected |
|--------|-------------|----------|
| SliceFS | Local, matches earlier baseline numbers | ✓ |
| A public project | Reproducible by anyone, smaller | |

**User's choice:** SliceFS

## Chunk sizes

| Option | Description | Selected |
|--------|-------------|----------|
| Default only | 4/8/32 KiB | |
| Default + 2 more | Also 2/4/16 and 16/64/256 KiB | ✓ |

**User's choice:** Default + 2 more

---

## Decided autonomously

[auto] [Fill] — Q: "Build command per commit" → Selected: "cargo build --workspace --all-targets (debug)" (reversible technical — decided autonomously: one line in the fill script)
[auto] [Fill] — Q: "Cache location" → Selected: "fresh SCCACHE_DIR outside the repo, SCCACHE_CACHE_SIZE=50G" (reversible technical — decided autonomously: environment setting only)
[auto] [Fill] — Q: "Toolchain" → Selected: "pin 1.100.1" (reversible technical — decided autonomously: one value)
[auto] [Modes] — Q: "Decoded mode shape" → Selected: "re-pack entry zip with uncompressed members, then chunk" (reversible technical — decided autonomously: normalizer local to the tool)
[auto] [Report] — Q: "Figure definitions" → Selected: "BLAKE3 per entry; st_blocks*512; store metadata size" (reversible technical — decided autonomously: analysis code only)
[auto] [MEAS-04] — Q: "Determinism test" → Selected: "same commit twice, clean target, two empty caches, compare key by key" (reversible technical — decided autonomously: test script only)
[auto] [Report] — Q: "Report location" → Selected: "docs/measurements/ Markdown + JSON" (reversible technical — decided autonomously: moving a file is trivial)

## Claude's Discretion

- Exact SliceFS commit range for the fill.

## Deferred Ideas

None.
