---
phase: 11-measurement-and-profile
verified: 2026-12-28T05:37:41Z
status: passed
score: 5/5 must-haves verified
covered_files: [".planning/phases/11-measurement-and-profile/11-01-PLAN.md", ".planning/phases/11-measurement-and-profile/11-01-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-02-PLAN.md", ".planning/phases/11-measurement-and-profile/11-02-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-03-PLAN.md", ".planning/phases/11-measurement-and-profile/11-03-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-04-PLAN.md", ".planning/phases/11-measurement-and-profile/11-04-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-05-PLAN.md", ".planning/phases/11-measurement-and-profile/11-05-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-06-PLAN.md", ".planning/phases/11-measurement-and-profile/11-06-SUMMARY.md", ".planning/phases/11-measurement-and-profile/11-07-PLAN.md", ".planning/phases/11-measurement-and-profile/11-07-SUMMARY.md", "crates/slicecache-api/src/lib.rs", "crates/slicecache-core/src/engine.rs", "crates/slicecache-core/src/fetch.rs", "crates/slicecache-core/src/lib.rs", "crates/slicecache-core/src/mem.rs", "crates/slicecache-core/tests/timings.rs", "crates/slicecache-measure/Cargo.toml", "crates/slicecache-measure/src/build_profile.rs", "crates/slicecache-measure/src/lib.rs", "crates/slicecache-measure/src/main.rs", "crates/slicecache-measure/src/sample.rs", "crates/slicecache-measure/tests/build_profile_cli.rs", "crates/slicecache/src/config.rs", "crates/slicecache/src/daemon.rs", "crates/slicecache/src/lib.rs", "crates/slicecache/src/timings.rs", "crates/slicecache/tests/timings.rs", "docs/cpp.md", "docs/measurements/profile.md", "docs/measurements/profile/abseil.jsonl", "docs/measurements/profile/clang2rust.jsonl", "docs/measurements/profile/slicefs.jsonl", "docs/setup.md", "scripts/measure/client-time.sh", "scripts/measure/cmake-front.sh", "scripts/measure/lib.sh", "scripts/measure/profile.sh", "scripts/measure/rust-matrix.sh", "scripts/measure/test-lib.sh"]
covered_digest: "v4:sha256:3c849f206a6aef653e3c43524241e8b63809112e4d73743d3718cc363173cf78"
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
re_verification:
  previous_status: passed
  previous_score: 5/5
  gaps_closed: []
  gaps_remaining: []
  regressions: []
---

# Phase 11: Measurement and Profile Verification Report

**Phase Goal:** The owner can see where slicecache spends its time on a hit, a miss and a cold build, with numbers that can be trusted, before any speed work starts.
**Verified:** 2026-12-28T05:37:41Z
**Status:** passed (2 truths through the owner's accepted decisions of 2026-12-27; non-blocking warnings below)
**Re-verification:** Yes. The earlier report (passed, 5/5, at `40517d8`) was stale after the review fixes and the develop merge.

Branch verified: `origin/feature/phase-11-measurement` at `a9e9e6a` (merge of `origin/develop` with SliceFS v2.9.2). Fork submodule `third_party/sccache` at `8e29192c`, the same pointer as before (the review fixes did not change the fork).

## What changed since the earlier report

- 26 commits in `40517d8..a9e9e6a`:
  - 18 fix commits for WR-01 to WR-11 and IN-01, 02, 05, 06, 07, 09;
  - 2 commits with the fix status in 11-REVIEW.md;
  - the review, the earlier verification (2 commits) and the merge;
  - the SliceFS v2.9.2 commit and its PR merge from develop (`crates/slicecache-store-slicefs/Cargo.toml`, `crates/slicecache-measure/Cargo.toml`, `Cargo.lock`).
- **The rows.** The three `docs/measurements/profile/*.jsonl` files were made again with the fixed `profile-build` (9b6952d). A field-by-field JSON diff against the rows at `40517d8` shows changes only under `profile`:
  - added: `profile.cpu.client_calls`, `profile.cpu.client_resolution_s` (0.01), `profile.compiles.other_below_resolution`;
  - removed: `profile.stages.{all,hit}.other` in the abseil slicecache row, the clang2rust hits-warm row and the SliceFS warm row (the hit time has whole milliseconds, WR-07);
  - no other value changed. `client_s` stays the same in every row (the hits-fill row: 411 calls in 410 files; the extra call was 0.00).
  - No top-level field (`valid`, `hits`, `misses`, `wall`, `cpu`, `load_*`, `pair_flags`, `invalid_reasons`, and so on) changed.
- **The tool after the rows.** `git diff 9b6952d..HEAD -- crates/slicecache-measure/src` holds only WR-11 (a cut last record line counts as dropped) and WR-09 (`--log` is optional). Neither adds or changes an output field, and all rows have `records.dropped: 0`. So the rows are still what the final tool writes for these inputs.
- **profile.md.** It now says:
  - the client column is below the 10 ms resolution (this closes the earlier W1);
  - the gate covers every timed build of `cmake-front.sh` and `rust-matrix.sh`, and not the release builds or the build of stock sccache;
  - the overrun check, the honest gate time of the fill, and that "Unpack in sccache" is not measured;
  - the `cc`-wrapper limit holds for these numbers, and the harness is fixed for later runs.

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | One harness command reports server own CPU, client CPU, compiler CPU and wall time, and splits each hit and miss into key, lookup, read, write, sync and peer stages | VERIFIED | `scripts/measure/profile.sh MODE`: modes tiny-smoke, abseil-pair, c2r-hits and rust-warm; `call` -> `gate` -> `stop`, and `once`. The committed rows carry `profile.cpu` {build_other_s, client_s, client_calls, client_resolution_s, server_own_s, compiler_s, wall_s} and `profile.stages` {hit, miss, all} with key, lookup, read, body, write, sync and extract. Stage records: `Timings` (api) -> `Parts.timings` (core, injected, no static) -> `JsonlTimings` (`SLICECACHE_TIMINGS` / `--timings`; the writer is now joined on drop). Peer: no build used peers; `timings_a_get_that_a_peer_serves_has_its_copy_in_the_peer_stage` passes. The `other` (unpack) stage was withdrawn as below resolution. It is not one of the stages that SC1 names. |
| 2 | The harness marks a row as not valid when the load rules in the docs do not hold | PASSED (override) | `load_rule` (lib.sh:247) gives the reasons (jobs > 8, jobs > 4 without nice 15, no load value). `cmake-front.sh:1049` and `rust-matrix.sh:476` set `r["valid"] = not reasons`. In `profile.sh` (205-231), `pair_copy` puts a pair load gap above 8 into `pair_flags` and keeps `valid`, as the owner decided. `test-lib.sh`: 69 ok, 0 not ok, exit 0. |
| 3 | Abseil cold pair, in turn with stock sccache; the report says if the gap repeats and names the cause or shows noise | PASSED (override) | One pair in `profile/abseil.jsonl`. Recomputed from the rows: G CPU +0.65%, G wall +6.16%. The CPU differences are compiler +49.21 s, server own −39.26 s, build other +1.15 s and client +0.18 s (total +11.28 s). Cache write: sync 71.8 s of 76.6 s. Sample shares: other 37.7%, key 27.8%, sync 20.0%, store_write 12.3%, index 2.1%. The load flag is 161.1 against 184.8 (diff 23.74). All of these match profile.md. The verdict "one pair cannot tell" and the most likely cause are given. The machine was not quiet; the owner accepted this. |
| 4 | The clang2rust warm hit (about 1.23 s server time, about 16 MiB) is split into read, check, decode and write | VERIFIED | `clang2rust.jsonl` hits-warm: 64 hits, 0 misses, valid. Key 2,715.8 / 3,928.0 ms, lookup 0.02 / 0.03, read pass 1 76.0 / 181.8, read pass 2 63.2 / 165.2, extract 13.5 / 32.1. Server time 105.31 s / 64 = 1.65 s (children 1.45 s, own 0.195 s). Store-read shares: decode 684/1,756 = 39.0%, check 20.3%, IO 11.6%, copy 4.9%, and other 427 = 24.3%. Regions: store_read 74.0%, other 10.4%, key 10.0%, extract 5.5%. The fill write table (128.8 / 164.3 / 210.6 and 799.8 / 182.8 / 1,851.9 ms) matches the hits-fill row. The entry mean of 16.6 MB = `bytes_served_local` / 64. All of these match profile.md. |
| 5 | The Rust warm hit on SliceFS is split into dep-info runs, input hashing and store time | VERIFIED | `slicefs.jsonl` warm: 494 hits, 0 misses, valid. From `stages.hit`: dep-info n 492, 268.4 / 461.4 ms; file-names n 489, 91.6 / 126.5 ms; extern hashing n 483, 34.3 / 88.1 ms; source hashing n 492, 0.7 / 1.0 ms; key n 492, 273.1 / 464.0 ms; lookup n 482, 0.03; extract n 493, 8.6 / 15.7 ms. Read, both passes: mean 60.1 ms = `stages.all.read` 34.25 + `stages.all.body` 25.82 (n 494). Server 240.89 s / 494 = 0.49 s (children 0.27 s, own 0.22 s). Regions: store read 38.3%, key 31.7%, other 21.2%, extract 8.7%, index 0.1%. All of these match profile.md. The `cc`-wrapper limit (494 against 565 hits) is documented; the owner accepted it. |

**Score:** 5/5 truths verified (3 VERIFIED, 2 PASSED through overrides; 0 present but behavior-unverified)

### Plan-level truths (behavior-dependent, checked by named tests)

| Plan | Truth | Status | Evidence |
|------|-------|--------|----------|
| 11-01 | A full queue drops and counts the record and never waits | VERIFIED | `timings_a_full_queue_drops_and_counts_and_never_waits` |
| 11-01 | Mode 0600, append, a symbolic link is refused, no folder is made | VERIFIED | `timings_a_new_file_has_mode_0600`, `timings_an_old_file_is_appended_to`, `timings_a_symbolic_link_is_refused_and_its_target_stays`, `timings_no_folder_is_made` |
| 11-01 (WR-11) | The writer is joined at the end, so no record in the queue is lost | VERIFIED | `timings_a_drop_waits_until_every_record_is_written`; `build_profile_a_cut_last_record_counts_as_dropped` |
| 11-01 | No variable: no file and no record | VERIFIED | `tests/timings.rs::timings_without_the_variable_no_file_is_written` |
| 11-01 | The sccache server writes get lines | VERIFIED | `timings_the_sccache_server_writes_a_line_per_get`. Since 434cbc0 it needs at least one get line with all fields and no more lines than lookups. A get before the store is open has no record (late_cache.rs), so the test no longer needs equal counts |
| 11-02 | One record for each get and put, also when the body or the put is dropped early | VERIFIED | `slicecache-core --test timings`: 11 passed |
| 11-03 | The parser templates are the format strings of the fork | VERIFIED | `build_profile_every_template_is_in_the_fork_source`, in the 77 passing lib tests |
| 11-03 | The profile holds no key, output name or path | VERIFIED | `build_profile_cli` tests pass. WR-08: `privacy_scan` checks every SHA of 7 or more characters (test-lib cases) |
| 11-04 | The gate refuses at quiet hours and when another measurement runs, and never matches its own run; test hooks only with GATE_TEST=1; a bad quiet-hours value is refused | VERIFIED | `test-lib.sh` (69 ok), with the WR-01, WR-02 and IN-05 cases |
| 11-05 | A mode runs only once; a gate refusal or a failed build stops the driver with no retry | VERIFIED (code) | `once()`, `call()` -> `gate()` -> `stop()` in `profile.sh`. Each docs file has exactly 2 rows |
| 11-04, 11-05 | For a row of a pair, the mean loads differ by at most 8, or the pair is not valid | PASSED (override) | Covered by the SC2 override |
| 11-06 | The release build, the stock build and both arms each passed `measure_gate`, and no build ran twice | Split | **Arms: VERIFIED (code and rows).** `profile.sh` gates each step, and the rows show one pair. **Release binary build and stock sccache build: attested only by the 11-06 SUMMARY.** profile.md now says that no script builds them, so no script gates them. This is not counted in the score (the roadmap truths are the score, as in the earlier report). See warning W5 |

### Required Artifacts

| Artifact | Status | Details |
|----------|--------|---------|
| `gsd-tools verify.artifacts` / `verify.key-links` | 20/21 artifacts, 16/16 links | Plans 11-02 to 11-07 pass. Plan 11-01: `README.md` fails "Missing pattern: SLICECACHE_TIMINGS". An earlier develop merge moved the settings table to `docs/setup.md`, and the row is at `docs/setup.md:98`; `docs/cpp.md:78` also names the variable. The intent is met; only the file changed |
| `crates/slicecache/src/timings.rs` | VERIFIED | Bounded queue, `try_send`, writer thread joined in `Drop` (line 83), O_NOFOLLOW, 0600 |
| `crates/slicecache-core/src/engine.rs` (`Tally`, `Parts.timings`) | VERIFIED | One record from `Drop`; no static |
| `crates/slicecache-measure/src/build_profile.rs`, `sample.rs`, `main.rs` | VERIFIED | CPU split with `client_calls` (WR-05), `client_resolution_s` (WR-06), `other` left out at ms resolution (WR-07), `--log` optional (WR-09), a cut last line counts as dropped (WR-11) |
| `scripts/measure/profile.sh`, `lib.sh`, `cmake-front.sh`, `rust-matrix.sh`, `client-time.sh` | VERIFIED | `unset GATE_TEST` in the three entry scripts. `gate_now` -> `measure_gate "${EXPECT_MIN:-60}" --no-wait`, called with no mode condition in `build()` (`cmake-front.sh:650`, `rust-matrix.sh:277`), with `measure_overrun` after the build (WR-03, WR-04). `RAW/bin/sccache` link as `RUSTC_WRAPPER` (WR-10). `bash -n` clean on all six scripts |
| `docs/measurements/profile.md` | VERIFIED | Method, rules, the three result sections, and the known limit |
| `docs/measurements/profile/{abseil,clang2rust,slicefs}.jsonl` | VERIFIED | 2 rows each. Only `profile` fields differ from the earlier rows (see above) |
| Fork `third_party/sccache` 8e29192c | VERIFIED | Not changed since the earlier report |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| `config.rs` (`SLICECACHE_TIMINGS`, `--timings`) | `daemon.rs` | `JsonlTimings::open` -> `Parts.timings` | WIRED |
| `engine.rs` `Tally` | `Timings::record` | `Drop` | WIRED |
| Fork debug lines | `build_profile.rs` TEMPLATES | log filter | WIRED (test) |
| `cmake-front.sh` / `rust-matrix.sh` | `slicecache-measure profile-build` | row field `profile`, `valid` | WIRED (the rows hold it) |
| `profile.sh pair_copy` | `load_rule` with both means | `pair_flags` | WIRED (the abseil rows carry the flag) |

### Data-Flow Trace (Level 4)

| Report number | Source | Real data | Status |
|---------------|--------|-----------|--------|
| abseil CPU split, G CPU, G wall, sample shares | `abseil.jsonl` | yes, recomputed | FLOWING |
| clang2rust stage means and p90 values, sample shares, fill write and sync, entry mean | `clang2rust.jsonl` | yes, recomputed | FLOWING |
| SliceFS stages, read both passes (mean), shares | `slicefs.jsonl` | yes, recomputed | FLOWING |
| Entry p90 36.6 MB, full-build mean 16.5 MB, read-both-passes p90 141.4 ms, wait counts (2,245 fcntl, 863 lock waits and others) | private records and samples | not in the committed rows | see W3 |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Profile builder, sample split, fork templates | `cargo test -p slicecache-measure` | 77 + 7 + 3 + 1 + 12 passed, 0 failed | PASS |
| JSONL writer | `cargo test -p slicecache --lib timings` | 8 passed (incl. `timings_a_drop_waits_until_every_record_is_written`) | PASS |
| Daemon and sccache lines | `cargo test -p slicecache --test timings` | 3 passed | PASS |
| Engine stage records (virtual clock) | `cargo test -p slicecache-core --test timings` | 11 passed | PASS |
| Lint | `cargo clippy -p slicecache-measure -p slicecache -p slicecache-core --all-targets -- -D warnings` | Finished, no warnings | PASS |
| Load rule, gate, privacy scan, overrun | `/bin/bash scripts/measure/test-lib.sh` | 69 ok, 0 not ok, exit 0 | PASS |
| Script syntax | `bash -n` of the six scripts | no errors | PASS |

All cargo runs used `RUSTC_WRAPPER=` (empty), `CARGO_BUILD_JOBS=4` and `nice -n 15`. No measurement driver and no timed build ran. `git status` was clean after the runs.

### Probe Execution

Step 7c is not applicable. The phase has no `scripts/*/tests/probe-*.sh`, and the measurement drivers are not probes.

### Requirements Coverage

| Requirement | Source plans | Status | Evidence |
|-------------|--------------|--------|----------|
| MEAS-01 | 11-01 to 11-05 | SATISFIED (override on "quiet machine" and pair validity) | Truths 1 and 2 |
| MEAS-02 | 11-04, 11-06 | SATISFIED (override: "one pair cannot tell", most likely cause named) | Truth 3 |
| MEAS-03 | 11-03, 11-07 | SATISFIED | Truth 4 |
| MEAS-04 | 11-03, 11-07 | SATISFIED | Truth 5 |

No orphaned requirements. REQUIREMENTS.md maps only MEAS-01 to MEAS-04 to Phase 11. The checkboxes still say Pending; that is for the phase completion step.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `scripts/measure/lib.sh` | 427 | `XXXXXX` | none | `mktemp` template, not a debt marker |
| (other phase-changed lines) | - | TBD, FIXME, XXX, TODO, HACK | none found | - |

### Advisory (New Scope, Unevidenced)

None.

### Warnings (non-blocking)

- **W1 (earlier).** Closed. profile.md marks the client column "below the resolution" and explains the 10 ms step.
- **W2. The clang2rust fill table comes from a row that is not valid.** profile.md now states the reason ("hits + misses != N - not_cached", n kept at K = 64). The stage records of the 411 puts are complete (411 joined, 0 dropped). The harness is fixed for later runs (WR-03).
- **W3, narrower now. Some report numbers are not in the committed rows.** These two can now be checked from the rows:
  - the entry mean of 16.6 MB (`bytes_served_local` / 64);
  - the SliceFS "read, both passes, n 494, 60.1 ms" (`stages.all.read` + `stages.all.body`).

  These still come only from the private records and samples: the entry p90 of 36.6 MB, the full-build mean of 16.5 MB, the read-both-passes p90 of 141.4 ms, and the wait counts.
- **W4. The rows describe older binaries than the tree.**
  - The `slicecache_sha` of the rows (60025a7, 6c202eb) differs from the commit of the binaries (c710465). The 11-07 SUMMARY records this.
  - Since c710465, the tree has changed in two ways:
    - the develop merge moved the SliceFS pin from v2.8.0 to v2.9.2 (`crates/slicecache-store-slicefs/Cargo.toml`, `Cargo.lock`);
    - WR-11 changed `crates/slicecache/src/timings.rs` (the writer is now joined on drop).
  - No build ran again. So the rows describe the c710465 binaries with SliceFS v2.8.0, not the current tree.
  - Phase 12 should take its baseline from a new run, not from these rows.
- **W5. The gate of the release build and the stock build has no evidence in the repo.** Only the 11-06 SUMMARY says that these two builds passed `measure_gate`. profile.md now says correctly that no script gates them.
- **W6. Two numbers in the 11-07 SUMMARY are old.** `11-07-SUMMARY.md` lines 76 and 106 still give "Unpack" as 0.01 ms and 3.2 ms. profile.md withdraws these values as artifacts of the millisecond cut (WR-07). The SUMMARY is a record of the run; profile.md is the published result.
- **Open review items (known, not blocking).**
  - WR-06: a client timer with microseconds is still open.
  - WR-07: the fork does not yet print the "Cache hit in" time in microseconds.
  - IN-03: the arm order is fixed.
  - IN-04: the own-run matcher is loose.
  - IN-08: the `sync` region rule matches too much.
  - IN-10: the record has no `fault` field.

  11-REVIEW.md gives the reason for each of these.

### Human Verification Required

None. The owner's decisions of 2026-12-27 cover the open confirmations of the summaries:
- the sampled fill of 64 hits;
- the flagged-pair rule and the verdict "one pair cannot tell";
- the documented `cc`-wrapper limit.

### Gaps Summary

There are no blocking gaps. These parts exist, are wired and are tested:
- the harness;
- the stage records;
- the profile builder;
- the three result sections.

The fixes of the review are in the code and the tests pass. The rows that were made again differ from the earlier rows only in `profile` fields. Every number in profile.md that the rows hold matches the rows. The two places where the result differs from the roadmap text follow the owner's decisions of 2026-12-27, and they are recorded as overrides:
- the machine was not quiet, and a load gap is flagged, not marked not valid;
- the abseil verdict is "one pair cannot tell".

Warnings W2 to W6 are notes on documentation and traceability. They do not block Phase 12.

---

_Verified: 2026-12-28T05:37:41Z_
_Verifier: Claude (gsd-verifier)_
