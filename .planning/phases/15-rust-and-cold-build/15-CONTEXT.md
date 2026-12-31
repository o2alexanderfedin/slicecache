# Phase 15: Rust and Cold Build - Context

**Gathered:** 2026-12-31
**Status:** Ready for planning
**Mode:** autonomous smart discuss (no question was a preference or hard to reverse)

<domain>
## Phase Boundary

A Rust build and a cold C/C++ build cost less over no cache, where the Phase 11 profile shows a cause. Requirements: COLD-01, COLD-02, RUST-01, RUST-02. Out of scope: a persisted dep-info memo (RUST-03) and Rust direct mode.
</domain>

<decisions>
## Implementation Decisions

### Decided autonomously (all reversible: measurements, and code only where a cause shows)

- **COLD-01 (abseil cold gap):** Phase 11 gave "one pair cannot tell" (G CPU +0.7%, G wall +6.2%, at load 161 and 185). Its wall-time candidate was the cache write: 71.8 s of 76.6 s in `sync` with immediate durability, against 0.5 s for stock sccache. Lazy durability (DUR-01) is now the default. Measure again with A/B pairs in turn (slicecache 0.7.0, then stock sccache 0.21.0, then the other order), with the load recorded, through `measure_gate`. Use the Phase 11 decision rule (G within ±5% means noise; the load flag rule stays). If the gap remains, profile it and fix the named stage. If the gap is gone, the report says so with the rows.
- **COLD-02 (ccache-path cold, 59.1 s against 29.6 s stock ccache):** measure again on the same project as the matrix row (102 compiles) with lazy puts. Check the helper's 8 s put limit (#161) and the put path of the CRSH socket. Fix a cause that remains, or the report shows that no cause remains.
- **RUST-02 (+26% CPU on 41 small crates, cold):** measure the cold build on SliceFS against no cache, with the stage lines of the fork's debug log (dep-info run, file-names run, extern hashing, source hashing, key, put). Reduce each stage that shows a cause.
- **RUST-01 (input digests by file identity):** MEAS-04 does not show hashing as a real cost. Source hashing is 0.7 ms mean (1.0 ms p90) per hit and extern hashing 34 ms. The key (273 ms) waits for the longest parallel stage, the dep-info run (268 ms). So no digest cache is built. The report gives these numbers. If the new RUST-02 numbers show otherwise, revisit before building one.
- **Measurement budget:** only the builds that each requirement needs, and no extra repeat passes. The number of A/B pairs for COLD-01 is the smallest number that gives a verdict under the Phase 11 rule (planner decides, at most 3 pairs). No timed builds 00:00 to 06:00. Builds at -j 4 (or nice 15 with at most -j 8). Do not wait for low load: A/B in turn, with the load recorded.
- **Where results go:** `docs/measurements/profile.md` (new sections) and the matrix rows in `docs/measurements/matrix/`. The README perf part stays minimal and changes only if a headline number changes.
- **Measurements never use or change the user's installed slicecache, its store or its config.** Each arm uses its own sandbox (SCCACHE_DIR, SCCACHE_CONF, a dedicated port or socket, never port 4226).

### Claude's Discretion
- Script layout under `scripts/measure/`, row format (extend the Phase 11 JSONL), and the test approach for any code fix.
</decisions>

<code_context>
## Existing Code Insights

- `scripts/measure/` (Phase 11): `profile.sh`, `rust-matrix.sh`, `lib.sh` with `measure_gate EXPECT_MIN --no-wait`, the load records and `pair_flags`.
- `crates/slicecache-measure`: `build_profile.rs` (stage sums from the timing records, `SLICECACHE_TIMINGS`).
- The fork logs Rust stages at `sccache::compiler=debug,sccache::server=debug`.
- The CRSH helper: `crates/slicecache-crsh` (`PUT_DEADLINE` 8 s, get 5 s).
- Lazy durability (Phase 12) and the store open budget (Phase 14, `GET_BUDGET` 3 s).
</code_context>

<specifics>
## Specific Ideas

- Phase 11 numbers to compare: abseil cold, slicecache 1,790 s CPU and 563 s wall against stock sccache 1,492 s and 370 s (matrix), and the 2026-12-27 pair (G CPU +0.7%, G wall +6.2%).
- ccache-path cold: 59.1 s wall and 56.7 s CPU, against 29.6 s and 65.0 s for stock ccache (`matrix/c-cpp.md`).
</specifics>

<deferred>
## Deferred Ideas

- RUST-03: a persisted dep-info memo (future requirement).
- Rust direct mode.
</deferred>
