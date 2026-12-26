# Phase 11: Measurement and Profile - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-25
**Phase:** 11-measurement-and-profile
**Areas discussed:** Stage timings, Measurement conditions, Build budget

---

## Stage timings

| Option | Description | Selected |
|--------|-------------|----------|
| Env var, JSONL (Recommended) | `SLICECACHE_TIMINGS=<file>`: per-request stage records; off by default | ✓ |
| Only external profiles | No code change: macOS `sample` and `SCCACHE_LOG=trace` | |
| Always-on counters | Stage totals in `slicecache stats` for every run | |

**User's choice:** Env var, JSONL

---

## Measurement conditions

| Option | Description | Selected |
|--------|-------------|----------|
| Night runs | Timing builds at night with a strict load limit | |
| Daytime A/B in turn | slicecache and stock sccache one after the other under the same load | ✓ |
| Linux VMs | slicecache-a/b; quieter, but the gap was measured on macOS | |

**User's choice:** Daytime A/B in turn

---

## Build budget

| Option | Description | Selected |
|--------|-------------|----------|
| One pair | 1 slicecache + 1 sccache abseil cold build, plus a profile | ✓ |
| Two pairs in turn | A B A B: 4 cold builds | |
| Three pairs in turn | 6 cold builds | |

**User's choice:** One pair

---

## Decided autonomously

[auto] [Harness] — Q: "Where does the harness live?" → Selected: "extend scripts/measure and the slicecache-measure crate" (reversible technical — decided autonomously: local scripts used only by measurement)
[auto] [Harness] — Q: "Where do the rows go?" → Selected: "docs/measurements/profile/ JSONL and profile.md" (reversible technical — decided autonomously: new folder, no readers yet)
[auto] [Rust split] — Q: "How is a Rust hit split?" → Selected: "parse SCCACHE_LOG=trace, add spans where missing" (reversible technical — decided autonomously: only log lines)
[auto] [Validity] — Q: "Which load rule?" → Selected: "the matrix docs rule, load stored per row" (reversible technical — decided autonomously: one function in lib.sh)

## Claude's Discretion

- JSONL field names and the non-blocking writer design
- Full warm clang2rust build or a sample of hits, within the build budget

## Deferred Ideas

- Linux `fsync` cost (Phase 12)
- Direct-mode eligibility counts (Phase 13)
