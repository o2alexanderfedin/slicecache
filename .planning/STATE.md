---
gsd_state_version: "1.0"
current_phase: 3
current_phase_name: Single-Machine sccache Cache
status: executing
stopped_at: Completed 03.3-02-PLAN.md
last_updated: "2026-12-21T06:53:00.909Z"
last_activity: 2026-12-19, phases 4 and 5 verified
state_head: 66976fc2f50dec1e9d5e336ecd53163b4ac5a47f
progress:
  total_phases: 11
  completed_phases: 9
  total_plans: 17
  completed_plans: 17
  percent: 82
current_plan: 01
last_activity_desc: Phases 4 and 5 verified
---

# Project State

## Project Reference

See: .planning/PROJECT.md (updated 2026-12-17)

**Core value:** The same bytes are stored and sent one time across builds, versions and machines, with no cache service to run: a machine gets what it lacks from its peers, and every chunk is checked by its hash.
**Current focus:** Milestone 1 audit

## Current Position

Phase: 3 (Single-Machine sccache Cache)
Status: Complete. All phases of Milestone 1 are verified
Last activity: 2026-12-21, SCC-05 closed (SliceFS built through slicecache)

Progress: [██████████] 100%

## Performance Metrics

**Velocity:**
- Total plans completed: 10
- Average duration: -
- Total execution time: 0.0 hours

**By Phase:**

| Phase | Plans | Total | Avg/Plan |
|-------|-------|-------|----------|
| 1 | 5 | - | - |
| 2 | 4 | - | - |
| 02.1 | 1 | - | - |

**Recent Trend:**
- Last 5 plans: -
- Trend: -

*Updated after each plan completion*
**Per-Plan Metrics:**

| Plan | Duration | Tasks | Files |
|------|----------|-------|-------|
| Phase 1 P01 | 5 min | 3 tasks | 13 files |
| Phase 1 P02 | 29 min | 3 tasks | 7 files |
| Phase 1 P03 | 20 min | 2 tasks | 5 files |
| Phase 1 P04 | 15 min | 2 tasks | 5 files |
| Phase 1 P05 | 40 min | 3 tasks | 20 files |
| Phase 02 P01 | 12 min | 3 tasks | 24 files |
| Phase 02 P02 | 18 min | 3 tasks | 14 files |
| Phase 02 P03 | 25 min | 3 tasks | 18 files |
| Phase 02 P04 | 12 min | 3 tasks | 22 files |
| Phase 03.3 P01 | 35min | 2 tasks | 7 files |
| Phase 03.3 P02 | 3h | 3 tasks | 10 files |

## Accumulated Context

### Decisions

Decisions are logged in PROJECT.md Key Decisions table.
Recent decisions affecting current work:

- [Roadmap]: Offline aged-cache measurement comes first; it needs no daemon or network and can change the design
- [Roadmap]: libp2p (QUIC, TCP fallback) for v1, with mDNS, rendezvous and Kademlia behind `Discovery`; this replaces research's "TCP for the spike, iroh later"
- [Roadmap]: All discovery methods land before the spike; v1 has no static peer list, so rendezvous and Kademlia bootstrap are the config-addressed fallback if mDNS fails on the LAN
- [Roadmap]: Phase 1 bench calls the pinned SliceFS crates directly; the `ChunkStore` adapter (CORE-03) is built in Phase 2
- [Phase 1]: Accounting fields E, F, G are signed (i64) so a negative value fails an identity instead of panicking
- [Phase 1]: check_store_path resolves the nearest existing ancestor of --store, so a not-yet-created store inside the cache is refused
- [Phase 1]: [Phase 1] Fill uses persistent target/ between commits; range is 20 first-parent develop commits ending 7cc309de (tree equals v2.7.0), not main
- [Phase 1]: [Phase 1] Measurement scripts run sccache only on dedicated ports (4297, 4301, 4302) and delete only under ~/slicecache-measure; aged cache stays read-only
- [Phase 1]: Decoded-mode ratios keep orig_bytes as denominator; whole_entry_dups_canonical is an extra column beside the BLAKE3-of-bytes figure; decode_limits are recorded in the JSON
- [Phase 1]: MEAS-04: same commit built twice gives 249/387 byte-identical sccache entries; all 138 differing entries differ only in zip member order (same members, same stored bytes)
- [Phase 1]: compare verdict order_only requires equal per-member unix modes; otherwise header_only
- [Phase 1]: Aged matrix runs used --jobs 2; fresh runs used 4. parallel_jobs is recorded in each run file.
- [Phase 1]: tool_tree is identical in all 13 runs (9e4c7f73); tool_git_sha differs between fresh (8afa9f2) and aged (b931141) because only scripts and JSON were committed between them.
- [Phase 1]: Phase 1 result: decoded mode is 19.1% smaller than raw on the aged cache and 10.9% smaller on the fresh cache at 4/8/32; 4/8/32 is within 1.2% of the smallest profile in all four cases.
- [Phase 02]: StoreFolder::default_socket takes a path, because a client finds the socket without a lock on the folder
- [Phase 02]: The daemon checks the socket path and its folder before it makes anything (check_private)
- [Phase 02]: CORE-01 and CORE-02 stay open after 02-01: Clock and network traits come in 02-02, environment and TOML in 02-04
- [Phase 02]: Group commit: one task takes all queued puts, then syncs, then writes the index; an item of another store epoch is an error
- [Phase 02]: A get reads the whole entry one time before the first byte, so a late fault is a miss; entries over 1 MiB are read two times
- [Phase 02]: After SIGTERM open requests have 5 s on the injected clock, then the daemon ends them
- [Phase 02]: A store sync counts only when its handle is still in use after the flush; a reopen holds the lock from the pack list to the swap
- [Phase 02]: Each write, sync or renewal error makes the store open again on the next write; each damaged root does it at most one time
- [Phase 02]: store.json is format 1; a folder with other files and no header is refused and not changed
- [Phase 02]: The whole config file must be valid, also when a flag or a variable replaces the wrong value
- [Phase 02]: An empty or relative HOME counts as absent, like the XDG variables
- [Phase 02]: Bytes on disk in the stats is the allocated space of chunks/ and index.redb, read at each call
- [Phase 03.3]: D-09: a worktree is another machine. slicecache sets SCCACHE_BASEDIRS to the cwd and keeps every env! value in the key except OUT_DIR (upstream strips that one). The remap, oso prefix and store guard of plans 03.3-01/02 are dropped (tag attempt/remap-folders)
- [Phase 03.3]: Link records name a path by role (the longest basedir that holds the cwd, or the build root), whichever is longest; a record path left absolute in another basedir counts as changed
- [Phase 03.3]: D-10: proc-macro compiles get --remap-path-prefix when basedirs are set (their keys do not change)

### Pending Todos


### Blockers/Concerns

- [Phase 1]: Confirm the exact sccache entry format (zip + zstd) at the pinned sccache version; research read 0.15.0 and 0.21.0
- [Phase 5]: The two machines were the OrbStack machines `slicecache-a` and `slicecache-b` (user, 2026-12-19). Wi-Fi and the macOS Local Network permission stay untested
- [Milestone 1]: Entries are unsigned (trust is v2); use only on a trusted LAN
- [Roadmap]: Research measurement-hygiene items are not v1 requirements, so not success criteria: commit script and raw output, measurement plan before the run, hit-count gate before timing, 5+ runs with median and spread, byte-diff of non-identical entries, written design decision. Add as requirements if wanted

### Roadmap Evolution

- Phase 03.3 inserted after Phase 3: Cache keys by file hashes, not by folder: worktrees, clones and other home folders share entries (user request 2026-12-20)

## Deferred Items

Items acknowledged and deferred at milestone close, most recent first:

| Category | Item | Status | Deferred At | Milestone |
|----------|------|--------|-------------|-----------|
| *(none)* | | | | |

## Session Continuity

Last session: 2026-12-21T06:52:59.704Z
Stopped at: Completed 03.3-02-PLAN.md
Resume file: None

### Quick Tasks Completed

| # | Description | Date | Directory |
|---|-------------|------|-----------|
| 261221-fcy | Do not share a crate that keeps its OUT_DIR as data | 2026-12-21 | [261221-fcy](./quick/261221-fcy-do-not-share-a-crate-that-keeps-its-out-/) |
| 261221-lto | Check bitcode for OUT_DIR, keep recache per checkout | 2026-12-21 | [261221-lto](./quick/261221-lto-check-bitcode-for-out-dir-keep-recache-per-checkout/) |
