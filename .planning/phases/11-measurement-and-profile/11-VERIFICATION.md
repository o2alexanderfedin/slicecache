---
phase: 11-measurement-and-profile
verified: 2026-12-28T02:19:35Z
status: passed
score: 5/5 must-haves verified
covered_files: [".planning/phases/11-measurement-and-profile/11-01-PLAN.md", ".planning/phases/11-measurement-and-profile/11-01-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-02-PLAN.md", ".planning/phases/11-measurement-and-profile/11-02-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-03-PLAN.md", ".planning/phases/11-measurement-and-profile/11-03-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-04-PLAN.md", ".planning/phases/11-measurement-and-profile/11-04-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-05-PLAN.md", ".planning/phases/11-measurement-and-profile/11-05-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-06-PLAN.md", ".planning/phases/11-measurement-and-profile/11-06-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-07-PLAN.md", ".planning/phases/11-measurement-and-profile/11-07-SUMMARY.md", "crates/slicecache-api/src/lib.rs", "crates/slicecache-core/src/engine.rs", "crates/slicecache-core/src/fetch.rs", "crates/slicecache-core/src/lib.rs", "crates/slicecache-core/src/mem.rs", "crates/slicecache-core/tests/timings.rs", "crates/slicecache-measure/src/build_profile.rs", "crates/slicecache-measure/src/lib.rs", "crates/slicecache-measure/src/main.rs", "crates/slicecache-measure/src/sample.rs", "crates/slicecache-measure/tests/build_profile_cli.rs", "crates/slicecache/src/config.rs", "crates/slicecache/src/daemon.rs", "crates/slicecache/src/lib.rs", "crates/slicecache/src/timings.rs", "crates/slicecache/tests/timings.rs", "docs/measurements/profile.md", "docs/measurements/profile/abseil.jsonl", "docs/measurements/profile/clang2rust.jsonl", "docs/measurements/profile/slicefs.jsonl", "scripts/measure/client-time.sh", "scripts/measure/cmake-front.sh", "scripts/measure/lib.sh", "scripts/measure/profile.sh", "scripts/measure/rust-matrix.sh", "scripts/measure/test-lib.sh"]
covered_digest: "v4:sha256:739f36bf3f232f9d78f7a31061810206ab9f01216267473c4a02429a1e2b4349"
behavior_unverified: 0
overrides_applied: 2
overrides:
  - must_have: "The harness marks a row as not valid when the load rules in the docs do not hold"
    reason: "Owner decision of 2026-12-27: builds start at any load, the arms run A/B in turn with the load recorded, and a pair whose mean loads differ by more than 8 is kept with pair_flags (not marked not valid). The job and nice limits, a missing load value and the record check still make a row not valid (load_rule in lib.sh; the clang2rust fill row is valid:false by the record check)."
    accepted_by: "owner (Alex Fedin)"
    accepted_at: "2026-12-27T00:00:00Z"
  - must_have: "The abseil cold build runs on a quiet machine, in turn with stock sccache. The report says if the gap repeats, and it names the cause or shows that the gap is noise"
    reason: "Owner decisions of 2026-12-27: builds start at any load (the pair ran at load 157 to 201, not a quiet machine), the flagged pair keeps the same G limits, and the verdict 'one pair cannot tell' is accepted with the most likely cause named from the profile (MEAS-02 'cause is named' is met as 'most likely cause'). No extra build."
    accepted_by: "owner (Alex Fedin)"
    accepted_at: "2026-12-27T00:00:00Z"
---

# Phase 11: Measurement and Profile Verification Report

**Phase Goal:** The owner can see where slicecache spends its time on a hit, a miss and a cold build, with numbers that can be trusted, before any speed work starts.
**Verified:** 2026-12-28T02:19:35Z
**Status:** passed (2 truths through the owner's accepted decisions; 4 non-blocking warnings below)
**Re-verification:** No (initial verification)

Branch verified: `origin/feature/phase-11-measurement` at `40517d8`, fork submodule `third_party/sccache` at `8e29192c` (cloned from the fork remote, so it is pushed).

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | One harness command reports server own CPU, client CPU, compiler CPU and wall time, and splits each hit and miss into key, lookup, read, write, sync and peer stages | VERIFIED | `scripts/measure/profile.sh MODE` (gate, builds, `profile-build`). Committed rows carry `profile.cpu` {build_other_s, client_s, server_own_s, compiler_s, wall_s} and `profile.stages` {hit, miss, all} with key, lookup, read, body, write, sync. Stage records come from `Timings` (api) -> `Parts.timings` (core, injected; no static) -> `JsonlTimings` (`SLICECACHE_TIMINGS`, `--timings`). Peer: no build used peers, so no row holds it; `timings_a_get_that_a_peer_serves_has_its_copy_in_the_peer_stage` passes, and `build_profile.rs` maps `peer_us` to the `peer` stage. |
| 2 | The harness marks a row as not valid when the load rules in the docs do not hold | PASSED (override) | `load_rule` (lib.sh:243) gives reasons for jobs > 8, jobs > 4 without nice 15 and a missing load; `cmake-front.sh:780` and `rust-matrix.sh:384` set `valid = not reasons` (with the record-check reasons). A pair load gap above 8 goes to `pair_flags` and does not change `valid`, as the owner decided on 2026-12-27; `profile.md` "When a row is valid" states that rule. `test-lib.sh`: 37 ok, 0 not ok, exit 0. |
| 3 | Abseil cold pair, in turn with stock sccache; the report says if the gap repeats and names the cause or shows noise | PASSED (override) | One pair in `profile/abseil.jsonl` (slicecache 21:44-21:57Z, then stock 21:57-22:09Z, 4 jobs, nice 15, 439 compiles each). G CPU +0.65%, G wall +6.16% (checked against the rows). Verdict "one pair cannot tell" with the load flag (161.1 vs 184.8). The decision rule (84f2292 on 12-25, amended a941014 at 21:05Z) was committed before the pair ran. Named causes: CPU gap of the matrix not present (compiler children +49.2 s, server own -39.3 s); for wall, the cache write (sync 71.8 s of 76.6 s over 437 puts against 0.5 s for stock). The claim that the server finishes the cache write before it sends the result holds in the fork source (`server.rs:1824`, `cache_write.await` before `Ok(res)`). The machine was not quiet (load 157 to 201); the owner accepted this. |
| 4 | The clang2rust warm hit (about 1.23 s server time, about 16 MiB) is split into read, check, decode and write | VERIFIED | `profile/clang2rust.jsonl` hits-warm row: 64 hits, 0 misses, valid. Timed: read pass 1 76.0 ms, read pass 2 (`body`) 63.2 ms, output write (`extract`) 13.5 ms, key 2,715.8 ms. Sampled shares in the store read region: decode 684/1,756 = 39.0%, check 356/1,756 = 20.3%, IO 11.6%, copy 4.9%. Server time 105.31 s / 64 = 1.65 s per hit. All these numbers match the row. Check and decode are sampled shares, not timed stages; 11-CONTEXT decided this and the report says it. |
| 5 | The Rust warm hit on SliceFS is split into dep-info runs, input hashing and store time | VERIFIED | `profile/slicefs.jsonl` warm row: 494 hits, 0 misses, valid. Dep-info 268.4 ms (n 492), file-names 91.6 ms, extern hashing 34.3 ms, source hashing 0.7 ms, key 273.1 ms, read passes about 60 ms, extract 8.6 ms, server 240.89 s / 494 = 0.49 s per hit. All these numbers match the row, except "read, both passes, n 494" (see warning W3). The fork debug lines exist (`rust.rs:484, 838, 2188, 2248`, `compiler.rs:736`). The `cc`-wrapper limit (494 against 565 hits) is documented under "Known limit"; the owner accepted it. |

**Score:** 5/5 truths verified (3 VERIFIED, 2 PASSED through overrides; 0 present but behavior-unverified)

### Plan-level truths (behavior-dependent, checked by named tests)

This table lists the plan truths that need a behavioral test, and the pair rule. The other plan truths (about 33 in all) restate parts of the five roadmap truths above and are checked there.

| Plan | Truth | Status | Evidence |
|------|-------|--------|----------|
| 11-01 | A full queue drops and counts the record and never waits | VERIFIED | `timings::tests::timings_a_full_queue_drops_and_counts_and_never_waits` |
| 11-01 | Mode 0600, append, a symbolic link is refused, no folder is made | VERIFIED | `timings_a_symbolic_link_is_refused_and_its_target_stays`, `timings_an_old_file_is_appended_to`, `timings_no_folder_is_made`; `timings_a_new_file_has_mode_0600` |
| 11-01 | No variable: no file and no record | VERIFIED | `tests/timings.rs::timings_without_the_variable_no_file_is_written` |
| 11-02 | One record for each get and put, also when the body or the put is dropped early | VERIFIED | `slicecache-core --test timings`: 11 passed (`timings_a_body_that_is_dropped_early_gives_one_record`, `timings_a_put_that_is_dropped_before_its_end_gives_one_error_record`, sync, refused, error, peer) |
| 11-03 | The parser templates are the format strings of the fork | VERIFIED | `build_profile_every_template_is_in_the_fork_source` (no skip; it panics when the fork file is missing) in the 72 passing lib tests |
| 11-03 | The profile holds no key, output name or path | VERIFIED | `build_profile_cli` tests pass; the committed rows have no paths. The one 40-hex string is the slicecache commit stamp. |
| 11-04 | The gate refuses at quiet hours and when another measurement runs, and never matches its own run | VERIFIED | `test-lib.sh` fixture cases (37 ok) |
| 11-05 | A mode runs only once; a gate refusal or a failed build stops the driver with no retry | VERIFIED (code) | `once()`, `call()` -> `gate()` -> `stop()` in `profile.sh`; each docs file has exactly the planned rows (2 + 2 + 2) |
| 11-04, 11-05 | For a row of a pair, the mean loads of the two arms differ by at most 8, or the pair is not valid | PASSED (override) | Covered by the SC2 override: `load_rule` still gives the reason, and `pair_copy` puts it into `pair_flags` and does not change `valid` |
| 11-06 | The release build, the stock build and both arms each passed `measure_gate`, and no build ran twice | VERIFIED (code and rows only) | The code enforces this (`call` -> `gate`, `once`), and the rows show one pair. The repo cannot show the gate runs of the release build and the stock build; only the 11-06 SUMMARY says they ran |

### Required Artifacts

| Artifact | Status | Details |
|----------|--------|---------|
| `gsd-tools verify.artifacts` / `verify.key-links` | 20/21 artifacts, 16/16 links | Plans 11-02 to 11-07: all artifacts and links pass. Plan 11-01: `README.md` fails "Missing pattern: SLICECACHE_TIMINGS". The develop merge 4a9d0de moved the settings table from README.md to `docs/setup.md`, and the row is there (`docs/setup.md:98`). `docs/cpp.md:78` also names the variable. The intent is met; only the file changed |
| `crates/slicecache/src/timings.rs` | VERIFIED | 304 lines: bounded `sync_channel`, `try_send`, writer thread, dropped line, O_NOFOLLOW, 0600 |
| `crates/slicecache-core/src/engine.rs` (`Tally`, `Parts.timings`) | VERIFIED | One record from `Drop`; clock read inside the blocking closure; no static |
| `crates/slicecache-measure/src/build_profile.rs`, `sample.rs` | VERIFIED | CPU split, stage distributions, join, record check, sample regions; fcntl, mutex and semaphore waits count as idle (773db8f, with a test) |
| `scripts/measure/profile.sh`, `lib.sh`, `client-time.sh` | VERIFIED | Modes tiny-smoke, abseil-pair, c2r-hits, rust-warm; `load_rule`, `measure_gate`, the client CPU wrapper |
| `docs/measurements/profile.md` | VERIFIED | Method, rules, three result sections, known limit; no "Not measured yet" |
| `docs/measurements/profile/{abseil,clang2rust,slicefs}.jsonl` | VERIFIED | 2 rows each. After 0ded5c5 only `profile.sample` changed: a JSON diff of all three files without `profile.sample` is identical |
| Fork `third_party/sccache` 2c5d2d4d..8e29192c | VERIFIED | 3 files, +59/-8; no TBD, FIXME, XXX or TODO in the added lines |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| `config.rs` (`SLICECACHE_TIMINGS`, `--timings`) | `daemon.rs::timings()` | `JsonlTimings::open` -> `Parts.timings` | WIRED |
| `engine.rs` `Tally` | `Timings::record` | `Drop` | WIRED |
| Fork debug lines | `build_profile.rs` TEMPLATES | log filter `sccache::compiler=debug,sccache::server=debug` | WIRED (test) |
| `cmake-front.sh` / `rust-matrix.sh` | `slicecache-measure profile-build` | row field `profile`, `valid` | WIRED (rows hold it) |
| `profile.sh pair_copy` | `load_rule` with both means | `pair_flags` | WIRED (abseil rows carry the flag) |

### Data-Flow Trace (Level 4)

| Report number | Source | Real data | Status |
|---------------|--------|-----------|--------|
| abseil CPU split, G CPU and G wall | `abseil.jsonl` `profile.cpu`, `wall`, `cpu` | yes, recomputed | FLOWING |
| clang2rust stage means, p90 values and sample shares | `clang2rust.jsonl` hits-warm `profile.stages.hit`, `profile.sample` | yes, recomputed | FLOWING |
| clang2rust store write and sync of the fill | hits-fill row (`valid:false`, record count reason) | yes | FLOWING (see W2) |
| SliceFS Rust stages and shares | `slicefs.jsonl` warm `profile.stages.hit`, `profile.sample` | yes, recomputed | FLOWING |
| Entry size (16.6 MB mean, 36.6 MB p90), wait counts, "both passes n 494" | private records and raw files, not in the committed rows | cannot be checked from the public rows | see W3 |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Profile builder, sample split, fork templates | `cargo test -p slicecache-measure` | 72 + 7 + 2 + 1 + 12 passed (5 test binaries with tests), 0 failed | PASS |
| Stage records of the engine (virtual clock) | `cargo test -p slicecache-core --test timings` | 11 passed | PASS |
| JSONL writer and daemon/sccache lines | `cargo test -p slicecache --lib timings`; `cargo test -p slicecache --test timings` | lib: 7 passed (incl. `timings_a_new_file_has_mode_0600`); integration: 3 passed (daemon line, sccache server line, no variable no file) | PASS |
| Load rule and gate | `/bin/bash scripts/measure/test-lib.sh` | 37 ok, 0 not ok, exit 0 | PASS |
| Script syntax | `bash -n` of lib.sh, profile.sh, cmake-front.sh, rust-matrix.sh, client-time.sh | no errors | PASS |

No timed or measurement build was run (as instructed).

### Probe Execution

Step 7c: not applicable. The phase has no `scripts/*/tests/probe-*.sh`. The measurement drivers are not probes, and the instructions forbid running them.

### Requirements Coverage

| Requirement | Source plans | Status | Evidence |
|-------------|--------------|--------|----------|
| MEAS-01 | 11-01 to 11-05 | SATISFIED (with override on "quiet machine" and pair validity) | Truths 1 and 2 |
| MEAS-02 | 11-04, 11-06 | SATISFIED (with override: "one pair cannot tell", most likely cause named) | Truth 3 |
| MEAS-03 | 11-03, 11-07 | SATISFIED | Truth 4 |
| MEAS-04 | 11-03, 11-07 | SATISFIED | Truth 5 |

No orphaned requirements: REQUIREMENTS.md maps only MEAS-01 to MEAS-04 to Phase 11. MEAS-05 is Phase 16. The REQUIREMENTS.md and ROADMAP.md checkboxes still say Pending. The owner asked for this, and it is not a gap.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (phase-changed files, fork diff) | - | TBD, FIXME, XXX | none found | - |

### Warnings (non-blocking)

- **W1. The client CPU column is below the resolution of its tool.** `client-time.sh` uses `/usr/bin/time -p`, which rounds each call to 0.01 s. The abseil table shows 0.18 s against 0.00 s for 439 calls each. The 11-06 summary says that the column means "below resolution", but `profile.md` shows the numbers with no note. Add one sentence to profile.md. The verdict does not change, because this part is under 0.2 s of 1,740 s.
- **W2. The fill table of clang2rust comes from a row that is not valid.** The table "Store write of the fill" (128.8 ms write, 799.8 ms sync per put) uses the hits-fill row. Its reason is `hits + misses != N - not_cached`, because the fill built 411 compiles for 64 sampled outputs. profile.md says "The fill row is not a timed result", so the reader is told. The stage records of those 411 puts are complete (411 joined, 0 dropped).
- **W3. Some report numbers are not in the committed rows.** The entry size (mean 16.6 MB, p90 36.6 MB, full build 16.5 MB), the wait counts (2,245 fcntl, 863 lock waits) and "read, both passes, n 494, 60.1 ms" come from the private records and samples in the work folder. The joined row gives read 34.1 + body 25.7 = 59.8 ms with n 482. This verification could not check these numbers.
- **W4. The `slicecache_sha` field differs from the commit of the binary.** The clang2rust rows say 60025a7 and the SliceFS rows say 6c202eb, but the binaries are from c710465. `git diff c710465..HEAD -- crates scripts Cargo.* third_party` shows only `slicecache-measure/src/sample.rs` (773db8f). That change does not touch the measured code, and the rows were split again with it (0ded5c5). The 11-07 summary records this.

Info: the tiny-smoke rows stay in the work folder by design (`profile.sh` header), so the repo does not hold them.

### Human Verification Required

None. The open confirmations of the summaries are covered by the owner's decisions of 2026-12-27:
- the sampled fill (411 compiles, 2 h) is covered by "sampled fill (64 hits) for clang2rust";
- the two-G reading and the flagged-pair rule are covered by "pairs with a load gap above 8 kept and flagged with the same limits" and "one pair cannot tell". profile.md records the owner's confirmation;
- the `cc` wrapper is covered by "a known, documented limit".

### Gaps Summary

No blocking gaps. The harness, the stage records, the profile builder and the three result sections exist. They are wired, and their numbers match the committed rows. The two places where the result differs from the roadmap text (not a quiet machine, and a load gap that is flagged rather than not valid, with the abseil verdict "one pair cannot tell") follow the owner's decisions of 2026-12-27. They are recorded as overrides. Warnings W1 to W4 are documentation and traceability notes, and they do not block Phase 12.

---

_Verified: 2026-12-28T02:19:35Z_
_Verifier: Claude (gsd-verifier)_
