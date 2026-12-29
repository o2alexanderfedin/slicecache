# Phase 11: Measurement and Profile - Context

**Gathered:** 2026-12-25
**Status:** Ready for planning

<domain>
## Phase Boundary

Make the cost of slicecache visible before any speed work: a harness that reports server CPU, client CPU, compiler CPU and wall time per build, and splits each hit and miss into key, lookup, read, write, sync and peer stages. Use it to (1) check the abseil cold-build gap against stock sccache, (2) split the clang2rust warm hit (about 1.23 s of server time per 16 MiB entry) into read, check, decode and write, and (3) split the Rust warm hit on SliceFS into dep-info runs, input hashing and store time. Requirements: MEAS-01 to MEAS-04. No speed fixes in this phase. The Linux `fsync` measurement is Phase 12 (DUR-04).

</domain>

<decisions>
## Implementation Decisions

### Stage timings
- The daemon writes one JSONL record per request (stage times: key, lookup, read, write, sync, peer, and the totals) to the file named by `SLICECACHE_TIMINGS=<file>`. Off by default; no measurable cost when off. — **Reversibility:** costly — it is a user-visible setting and record format that docs and later phases (12 to 16) and users' slow-build reports will depend on
- The fork's sccache server stages (preprocess, hash, dep-info) come from `SCCACHE_LOG=trace` plus a few added spans where a stage has none, so that the records and the trace can be joined per compile

### Measurement conditions
- Daytime A/B in turn: slicecache and stock sccache run one after the other under the same load. The report compares the two arms, not absolute times. Each row keeps the load before and after; the existing load rule marks a row not valid
- No measurement build may overlap the clang2rust night run (00:30 to about 05:30 on 2026-12-26) or another measurement. Builds use at most 4 jobs (or 8 at nice 15), as in the matrix docs

### Build budget
- The abseil cold check is one pair only: 1 slicecache cold build and 1 stock sccache cold build, plus a profile (`sample` of the server and the stage records) of the slicecache build. If one pair cannot tell a gap from noise, the report says so and does not add builds
- Run only the builds the plan needs (one warm clang2rust hit set, one warm SliceFS Rust build, the abseil pair)

### Decided autonomously
- [Harness] Q: "Where does the harness live?" → Selected: "extend `scripts/measure/` (`cmake-front.sh`, `rust-matrix.sh`, `lib.sh`) and the `slicecache-measure` crate for the report" — local scripts used only by measurement
- [Harness] Q: "Where do the rows go?" → Selected: "JSONL in `docs/measurements/profile/` and one Markdown report `docs/measurements/profile.md`" — new folder, no readers yet
- [Rust split] Q: "How is a Rust hit split?" → Selected: "parse `SCCACHE_LOG=trace` of the fork server, add spans where a stage has none" — only log lines
- [Validity] Q: "Which load rule?" → Selected: "the matrix docs rule, load before and after stored per row" — one function in `lib.sh`
- [Rust split, revised 2026-12-25 before execution] Q: "Which log level carries the fork stage lines?" → Selected: "added `debug!` lines with a `sccache::compiler=debug,sccache::server=debug` filter instead of full `SCCACHE_LOG=trace`" — this was an autonomous choice, and debug lines are cheaper and equal for MEAS-04
- [Load rule, revised] Q: "What load numbers?" → Selected: "a pair counts when the two arms' mean loads differ by at most 8; a build starts when load is at most 24 or after a 30-minute wait, and the row records the load; a row is marked not valid only if its arm differs by more than 8 from the other arm" — the owner chose daytime A/B, which compares arms, not absolute times
- [Quiet hours] Q: "How is overlap with the night run prevented?" → Selected: "every timed or heavy build (including building stock sccache) calls the gate with its expected duration; the gate refuses if start + duration crosses 00:00 to 06:00 local time or another measurement runs" — one function in `lib.sh`
- [MEAS-02 outcome] Q: "Is 'one pair cannot tell' acceptable?" → Selected: "yes: with the owner's one-pair budget, the report may conclude that the pair cannot separate the gap from noise, and names the most likely cause from the profile" — follows from the owner's build-budget decision
- [Fills] Q: "Who chooses the fill builds of 11-07?" → Selected: "the owner, at a blocking checkpoint with no auto-select; driver modes refuse a fill until the answer is recorded" — the fills are outside the listed budget
- [Smoke] Q: "Smoke run?" → Selected: "one tiny smoke run (the `tiny` cmake project and a two-crate cargo workspace, smaller than SQLite; no retry), counted as part of the build budget" — small and needed to test the harness
- [MEAS-03 split] Q: "Are check and decode timed stages?" → Selected: "no: read and write are timed stages; check and decode are sampled shares from one `sample` profile of the hit set, and the report says so" — adding timers inside the fork's decode path costs more than it tells; the sample gives the shares

### Claude's Discretion
- Exact JSONL field names of the stage records, and how records are written without blocking the request (a channel to a writer task is expected)
- Whether the clang2rust warm split uses the full warm build or a sample of the hits, within the build budget above

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `scripts/measure/lib.sh`: safety guards (no port 4226, no aged cache, safe `rm`), shared by all measurement scripts
- `scripts/measure/cmake-front.sh`, `cmake-report.py`, `rust-matrix.sh`, `run-matrix.sh`, `render-tables.sh`: the v1.1 matrix harness with rows in `docs/measurements/cmake-front/*.jsonl` and `matrix`
- `crates/slicecache-measure` (`account.rs`): accounting used by measurement
- `Stats` in `crates/slicecache-api/src/lib.rs` and `engine.rs` `stats()`; `slicecache stats` text in `crates/slicecache/src/lib.rs`

### Established Patterns
- Composition root injects all parts; no globals or static state (project constraint) — the timings writer must be injected, not a static
- `Clock` trait in `slicecache-core/src/clock.rs` for time; tests use a virtual clock
- Rows carry `run`, `time_utc`, commit, jobs, load before/after and a `valid` flag

### Integration Points
- Hit and miss paths: `crates/slicecache-core/src/engine.rs`, `fetch.rs`, the commit/group-commit path, `crates/slicecache-store-slicefs`
- Client and daemon: `crates/slicecache/src/client.rs`, `daemon.rs`, `sccache_main.rs`; sccache storage adapter `crates/slicecache-sccache/src/lib.rs`

</code_context>

<specifics>
## Specific Ideas

- Research numbers to reproduce or explain: abseil cold 1,790 s against 1,492 s CPU and 563 s against 370 s wall (matrix); SQLite hit about 95% preprocessor; put wait 105 to 120 ms mostly `F_FULLFSYNC`; Rust hit about 80 ms in `generate_hash_key`
- Research files: `.planning/research/ARCHITECTURE.md` (measured hot path), `STACK.md`, `SUMMARY.md` (open questions)
- clang2rust data in the public repo: only totals, ratios, times and labels c1 to c4

</specifics>

<deferred>
## Deferred Ideas

- Linux `fsync` cost (Phase 12, DUR-04)
- Direct-mode eligibility counts per project (Phase 13)

</deferred>
