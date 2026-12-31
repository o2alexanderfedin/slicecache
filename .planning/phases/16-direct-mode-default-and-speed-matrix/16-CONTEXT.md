# Phase 16: Direct Mode by Default and Speed Matrix - Context

**Gathered:** 2026-12-31
**Status:** Ready for planning
**Mode:** autonomous smart discuss (all questions were reversible technical choices; no question was asked)

<domain>
## Phase Boundary

Verify mode (DIR-05, Phase 13) runs on full builds of abseil, SQLite and clang2rust and shows zero mismatches. Each mismatch found first gets a test and a root-cause fix. Then direct mode goes on by default (DIR-02), and the switch can still turn it off. On abseil with a full cache, slicecache CPU is at most stock sccache CPU plus 10% (DIR-08). The speed matrix gets direct-mode and lazy-put rows for abseil, SQLite, clang2rust and SliceFS against stock ccache 4.14.3 and stock sccache 0.21.0, all at default settings, with CPU and wall time (MEAS-05).

Requirements: DIR-02, DIR-08, MEAS-05. Not in this phase: manifests shared with peers (PEER-04, Phase 17), Rust direct mode, a persisted dep-info memo (RUST-03).
</domain>

<decisions>
## Implementation Decisions

### Orchestrator decisions (all reversible technical choices)

- **D1 Verify first.** Run the verify mode of direct mode (DIR-05; Phase 13 docs and code: `crates/slicecache` direct mode, `SLICECACHE_DIRECT_MODE` and `SLICECACHE_VERIFY_DIRECT`, config keys `direct_mode` and `verify_direct`) on full builds of abseil, SQLite and clang2rust. Each mismatch gets a test and a root-cause fix before the default changes. clang2rust: only a clone in a tmp folder (`~/projects/clang2rust` is read-only: no build and no write in it). Public docs hold only totals, ratios, times and the labels c1 to c4: no file names, paths, hashes or logs of the private project.
- **D2 One measurement session.** One session serves the verify runs, DIR-08 and the matrix rows where it can. The measurement budget is minimal. Timed builds run only through `measure_gate`, never from 00:00 to 06:00, at `-j 4` and nice 15, A/B in turn with the load recorded. Never use the user's installed slicecache, store, config or port 4226. Each arm has its own sandbox. No arm uses a ccache sloppiness option or another setting that is not the default.
- **D3 DIR-08.** abseil with a full cache (warm): slicecache CPU is at most stock sccache CPU plus 10%. Use the Phase 15 pair driver and its stop-rule style (up to 3 pairs, orders ab and ba).
- **D4 Default switch.** Direct mode goes on by default only after zero mismatches. The switch still turns it off. With direct mode on, the result keys differ (review 13 IN-01), so the release notes must say that every machine of a group changes at the same time.
- **D5 Matrix rows.** abseil, SQLite, clang2rust and SliceFS: direct mode and lazy puts at default settings, against stock ccache 4.14.3 and stock sccache 0.21.0 (the binary in `$HOME/slicecache-measure/profile-15/stock`, built with rustc 1.101.0). The rows pass the Phase 11 row rules. The README performance part stays minimal (few small tables, default settings).
- **D6 Reuse the Phase 15 harness** (`scripts/measure`: `profile.sh`, `lib.sh` `pair_verdict`, `cmake-front.sh`, `rust-matrix.sh`, the matrix steps). No new tools.

### Decided autonomously (each follows from D1 to D6)

- **D7 Stock arms out of the box.** Every stock ccache and stock sccache arm of this phase, including the DIR-08 pairs, runs with `REF_DEFAULT=1`. Reason: without it, `cmake-front.sh` copies the owner's ccache `sloppiness` into the reference config and sets `base_dir`, `max_size`, `SCCACHE_BASEDIRS`, a cache size and the map flag. That breaks D2 and D5. The SliceFS stock arm uses the `sccache-default` arm of `rust-matrix.sh`.
- **D8 Harness knobs for direct and verify.** The scripts remove every `SLICECACHE_*` variable and start from an empty `config.toml`, so a run cannot set direct or verify mode today. Add one variable for each, read before the scrub (as `EXTRA_ROOTS` is), that writes `direct_mode` and `verify_direct` into the sandbox `config.toml`. Each row records both values. A row made with verify on is never a matrix row or a DIR-08 row.
- **D9 What "zero mismatches" means.** For each project, a fill (cold, direct mode on) and then one warm build with verify on. Verify passes when `verify_mismatches` is 0, `verify_checks` is about the number of direct entries of the fill (a verify run that checks nothing proves nothing), and each `verify_failed` and `direct_remove_failed` above 0 is read and explained. The warning lines need `SCCACHE_LOG` with `warn`, so verify runs use profile mode (`PROFILE=1`). For clang2rust the log stays in the private folder; a fix gets a synthetic test with no private text.
- **D10 DIR-08 rule.** A new pair mode for warm abseil in `lib.sh` (`pair_verdict`) and `profile.sh`, with cases in `test-lib.sh`. Its rule goes into `docs/measurements/profile.md` before the first timed build. The rule is one-sided, and a stop rule in the Phase 15 style decides when to stop (at most 3 pairs). The limit is +10.0%: after the last pair, DIR-08 is met when the combined G for CPU is at most +10.0%. Wall time is reported, not rated.
- **D11 Release notes.** The text uses the "Before you upgrade" form of v0.7.0: the C/C++ cache starts empty one time; switch all machines of a group at the same time (or set `direct_mode = false` on all of them); restart running sccache servers so that they read the new default.

### Claude's Discretion

- The order of the default switch and the measurements (switch commit first and one binary for all runs, or verify on today's binary with the setting by hand, then a new binary for the rows). The research recommends one binary built from the switch commit; see 16-RESEARCH.md.
- The clang2rust build variant (`C2R_TESTS=OFF`, 377 compiles, or `ON`, 1,141 compiles) and its expected minutes. The research recommends `OFF` because of the build budget and the quiet hours.
- Whether a `folder` step with verify on is added (it checks direct entries against a second tree, where a mismatch is more likely than in an unchanged rebuild).
- The stop bands of the DIR-08 rule before the last pair. The research proposes: stop with "met" at a combined G for CPU of at most +5.0%, stop with "not met" at +15.0% or more, else the next pair.
- `WARM_RUNS=1` for every warm, verify-warm and stock-warm call (the script defaults are 3 for abseil and 2 for clang2rust).
- Names of the new knobs, row fields and pair mode; the test layout. Follow the patterns of Phases 11, 12 and 15.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Requirements and roadmap
- `.planning/ROADMAP.md` — Phase 16 goal, success criteria 1 to 4, and the notes (one session; review 13 IN-01)
- `.planning/REQUIREMENTS.md` — DIR-02, DIR-08, MEAS-05

### Direct mode and verify mode (Phase 13)
- `.planning/phases/13-local-direct-mode/13-CONTEXT.md` — D-01 (switch), D-02 and D-03 (verify every hit; on a mismatch remove the entry and use the preprocessed key), D-04 (counters)
- `.planning/phases/13-local-direct-mode/13-VERIFICATION.md` — what was proven; known limits that cost hits, not correctness
- `.planning/phases/13-local-direct-mode/13-REVIEW.md` — IN-01 (result keys differ with direct mode on)
- `docs/cpp.md` — sections "Direct mode", "Verify mode", "When a compile does not use direct mode"
- `docs/setup.md` — the settings table (rows `direct_mode`, `verify_direct`)
- `crates/slicecache/src/config.rs` — `switch()`, the `SETTINGS` entries of `SLICECACHE_DIRECT_MODE` and `SLICECACHE_VERIFY_DIRECT`, the config unit tests
- `crates/slicecache/src/sccache_main.rs` — `DirectMode { on, verify }` at the composition root
- `third_party/sccache/src/compiler/c.rs` — the verify branch and its warning line
- `crates/slicecache-api/src/lib.rs` — `Stats` fields `direct_*`, `verify_checks`, `verify_mismatches`, `verify_failed`
- `crates/slicecache/tests/common/cpp.rs` — `CppSandbox`, `direct_sandbox`, `verify_sandbox`
- `crates/slicecache/tests/direct.rs`, `direct_verify.rs`, `cpp.rs` — tests that assume direct mode is off by default

### Measurement harness (Phases 11 and 15)
- `docs/measurements/profile.md` — "When a row is valid", "The gate", "Rules for Phase 15" (bands, G, stop rule), abseil and SQLite results of Phase 15
- `scripts/measure/profile.sh` — pair modes, `pair_run`, `pair_copy`, `EXPECT_*` minutes
- `scripts/measure/lib.sh` — `measure_gate`, `load_rule`, `pair_verdict`, `privacy_scan`
- `scripts/measure/cmake-front.sh` — steps `cold`, `warm`, `folder`, `ccache-ref-*`, `sccache-ref-*`, `REF_DEFAULT`, the scrub of `SLICECACHE_*`
- `scripts/measure/rust-matrix.sh` — steps `nocache`, `cold`, `warm`, `default-cold`, `default-folder`
- `scripts/measure/test-lib.sh` — tests of `pair_verdict` and the gate
- `$HOME/slicecache-measure/profile-15/bin.env` — the Phase 15 binaries (slicecache 0.7.0 at `89b2258`; stock sccache 0.21.0 built with rustc 1.101.0)

### Matrix and README
- `docs/measurements/matrix/c-cpp.md`, `docs/measurements/matrix/rust.md` — current rows and setups
- `docs/measurements/cmake-front.md` — clang2rust sizes and times (src part and with the tests)
- `README.md` — section "Performance"

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- Verify mode is complete: it checks every found direct entry, removes a wrong entry, counts it, and logs a warning with the source, both keys and a likely reason.
- `slicecache stats --json` already goes into each slicecache row of `cmake-front.sh` (field `slicecache`), so the direct and verify counts are in the rows with no new code.
- `profile.sh` `pair_run` and `pair_copy`, and `lib.sh` `pair_verdict`: the Phase 15 pair driver.
- `REF_DEFAULT=1` in `cmake-front.sh` (stock tools out of the box) and the `sccache-default` arm of `rust-matrix.sh`.

### Established Patterns
- A setting change follows the Phase 12 settings rule: `--help`, `docs/setup.md` and the config tests.
- Test harnesses pin a default that changes (Phase 12 pinned `SLICECACHE_DURABILITY=immediate` in `CppSandbox::command`), and one test checks the real default.
- Each rule of a measurement is written in `docs/measurements/profile.md` before the first timed build.

### Integration Points
- `config.rs` `switch()` (the default value), `SETTINGS` texts, `docs/setup.md`, `docs/cpp.md`, `README.md`.
- `cmake-front.sh` and `rust-matrix.sh`: the scrub of `SLICECACHE_*` and the sandbox `config.toml`.

</code_context>

<specifics>
## Specific Ideas

- Phase 15 abseil cold pair: slicecache 407 s wall and 1,592 s CPU against stock sccache 424 s and 1,651 s (load about 50).
- Matrix of 2026-12-24 (direct mode off): abseil warm CPU 273 s (slicecache) against 135 s (stock sccache) and 133 s (stock ccache); SQLite warm 23 s against 13 s and 12 s. DIR-08 asks slicecache to come within +10% of stock sccache.
- clang2rust (src part, 377 compiles): cold 2,844 s wall and 9,419 s CPU at load about 18; warm about 155 s wall.
</specifics>

<deferred>
## Deferred Ideas

- Manifests shared with peers: Phase 17 (PEER-04).
- Two folders that keep overwriting each other's direct entry (`extra_roots`, generated headers in a build folder outside the project). 13-CONTEXT deferred it to Phase 16. It costs hits and never gives a wrong object, so it does not block the default switch, and D1 to D6 do not ask for it. It gets a GitHub issue; a later phase fixes it if the matrix or the owner's builds show the cost.
- Issue #155 (`.incbin` in normal mode gives a stale object): a separate bug with its own issue; direct mode already refuses `.incbin`.
- Rust direct mode and RUST-03.
</deferred>

---

*Phase: 16-direct-mode-default-and-speed-matrix*
*Context gathered: 2026-12-31*
