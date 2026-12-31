# Phase 16 Discussion Log

**Date:** 2026-12-31. **Mode:** autonomous smart discuss.

All questions were reversible technical choices: the measurement design, the harness changes, and the default value of one setting that a user can still turn off. No question was a product preference or hard to reverse, so no question was asked. The orchestrator gave decisions D1 to D6. D7 to D11 follow from them and from the code. All are in 16-CONTEXT.md.

## Inputs

- ROADMAP Phase 16 (success criteria 1 to 4 and the notes) and REQUIREMENTS DIR-02, DIR-08, MEAS-05.
- Phase 13: 13-CONTEXT (D-01 to D-04), 13-VERIFICATION, 13-REVIEW IN-01, deferred-items.md.
- Phase 15: 15-CONTEXT, the pair driver (`profile.sh`, `lib.sh` `pair_verdict`) and the results in `docs/measurements/profile.md`.

## Questions and answers

| # | Question | Answer | Source |
|---|----------|--------|--------|
| 1 | Verify before the default changes? | Yes: abseil, SQLite and clang2rust full builds; each mismatch gets a test and a root-cause fix first | D1 (orchestrator) |
| 2 | How many sessions? | One, which serves verify, DIR-08 and the matrix rows where it can | D2 (orchestrator) |
| 3 | How is DIR-08 judged? | Warm abseil pairs with the Phase 15 driver, up to 3 pairs, ab and ba; a stop rule decides when to stop; after the last pair, met at a combined G CPU of at most +10.0% | D3 (orchestrator), D10 |
| 4 | When does the default change, and what do users read? | After zero mismatches; the switch still turns it off; release notes say to change all machines of a group at the same time | D4 (orchestrator), D11 |
| 5 | Which rows, against what? | abseil, SQLite, clang2rust, SliceFS; direct mode and lazy puts at default settings, against stock ccache 4.14.3 and stock sccache 0.21.0 | D5 (orchestrator) |
| 6 | New tools? | No: reuse the Phase 15 harness | D6 (orchestrator) |
| 7 | Can the stock arms keep the "best setup" of the 2026-12-24 matrix? | No: that setup copies the owner's ccache sloppiness and sets other values. All stock arms use `REF_DEFAULT=1` (`sccache-default` for Rust) | D7 (from D2, D5 and `cmake-front.sh`) |
| 8 | How does a run turn on direct or verify mode, when the scripts remove all `SLICECACHE_*` variables? | One knob per setting, read before the scrub, written into the sandbox `config.toml`; each row records both; a verify row is never a matrix row | D8 (from the code) |
| 9 | When is a verify run proof? | `verify_mismatches` 0, `verify_checks` about the direct entries of the fill, and `verify_failed` and `direct_remove_failed` explained; profile mode so that the warning lines are logged | D9 (from the code and D1) |
| 10 | The Phase 13 item "two folders overwrite each other's direct entry"? | Deferred again with an issue: it costs hits, never a wrong object, and D1 to D6 do not ask for it | Deferred in 16-CONTEXT |

## Left to the planner (Claude's discretion)

- The order of the switch commit and the measurements (research recommends one binary from the switch commit).
- The clang2rust variant (research recommends `C2R_TESTS=OFF`).
- An optional `folder` step with verify on.
- The stop bands of the DIR-08 rule before the last pair (research proposes +5.0% and +15.0%).
