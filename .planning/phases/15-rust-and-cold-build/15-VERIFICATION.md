---
phase: 15-rust-and-cold-build
verified: 2026-12-31T20:21:08Z
status: passed
score: 4/4 must-haves verified
covered_files:
  - .planning/phases/15-rust-and-cold-build/15-01-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-01-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-02-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-02-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-03-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-03-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-04-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-04-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-05-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-05-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-06-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-06-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-07-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-07-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-08-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-08-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-09-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-09-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-10-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-10-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-11-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-11-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-12-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-12-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-13-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-13-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-14-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-14-SUMMARY.md
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/cpp.rs
  - crates/slicecache/tests/cpp_faults.rs
  - crates/slicecache/tests/sccache.rs
  - docs/measurements/matrix/c-cpp.md
  - docs/measurements/matrix/rust.md
  - docs/measurements/profile.md
  - docs/measurements/profile/abseil-15.jsonl
  - docs/measurements/profile/slicefs-15.jsonl
  - docs/measurements/profile/slicefs-15b-edit.jsonl
  - docs/measurements/profile/slicefs-15b.jsonl
  - docs/measurements/profile/slicefs-15c-edit.jsonl
  - docs/measurements/profile/slicefs-15c.jsonl
  - docs/measurements/profile/sqlite-ccache-15.jsonl
  - docs/setup.md
  - scripts/measure/cmake-front.sh
  - scripts/measure/cmake-peer.sh
  - scripts/measure/lib.sh
  - scripts/measure/profile.sh
  - scripts/measure/run-matrix.sh
  - scripts/measure/rust-matrix.sh
  - scripts/measure/sccache-front.sh
  - scripts/measure/share-across-folders.sh
  - scripts/measure/test-lib.sh
  - third_party/sccache/src/client.rs
  - third_party/sccache/src/commands.rs
  - third_party/sccache/src/compiler/rust.rs
  - third_party/sccache/src/jobserver.rs
  - third_party/sccache/src/mock_command.rs
  - third_party/sccache/src/net.rs
  - third_party/sccache/src/server.rs
  - third_party/sccache/src/test/utils.rs
covered_digest: "v4:sha256:daf499c898feb45b4bfa38231c3a301110e76fd1be592f5d2889dac4135bf737"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: gaps_found
  previous_score: 3/4
  gaps_closed:
    - "RUST-02 (SC3): the Rust cold overhead is measured on SliceFS and reduced where a stage shows a cause (round 2: fd passing of cargo's jobserver, 2 pairs, conditions 1 to 3 hold)"
  gaps_remaining: []
  regressions: []
---

# Phase 15: Rust and Cold Build Verification Report

**Phase Goal:** A Rust build and a cold C/C++ build cost less over no cache, where the profile of Phase 11 shows a cause.
**Verified:** 2026-12-31T20:21:08Z
**Status:** passed
**Re-verification:** Yes, after gap round 2 (plans 15-11 to 15-14) and the gap-closure review fixes (15-REVIEW-GAPS.md)

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1 / COLD-01: the MEAS-02 cause of the abseil cold gap is fixed and a cold row shows the gap is gone, or it is noise | VERIFIED (regression check) | `abseil-15.jsonl` has no commit after `69e6de9`. `pair_verdict docs/measurements/profile/abseil-15.jsonl cold-abseil` at HEAD: `verdict: the gap was noise`, `next: stop`. |
| 2 | SC2 / COLD-02: the ccache-path cold wall time is measured again with lazy puts; a remaining cause is fixed or the report shows none remains | VERIFIED (regression check) | `sqlite-ccache-15.jsonl` has no commit after `69e6de9`. `pair_verdict ... cold-ccache` at HEAD: `verdict: the gap was noise`, `next: stop`. profile.md removes no line since `608c4a4`. |
| 3 | SC3 / RUST-02: the Rust cold overhead over no cache is measured on SliceFS, and each stage that shows a cause is reduced | VERIFIED | Details below. The rules came first. The verdict recomputes from the rows. The three conditions hold by the rules written before the pairs. |
| 4 | SC4 / RUST-01: if MEAS-04 shows input hashing as a real cost, digests are reused by file identity; if not, the report gives the numbers and no cache is built | VERIFIED (regression check) | The new cold rows pass the RUST-01 check: the `check` samples of the `key` region are 297 of 11,593 busy samples times 95.49 s = 2.45 s (0.12% of 2,031.19 s), and 226 of 12,428 times 95.00 s = 1.73 s (0.09%). The limit is 2%. No digest cache is built. |

**Score:** 4/4 truths verified (0 present, behavior-unverified)

### RUST-02 in detail

**Rules before rows.**
- The round-2 rules commit is `fb72524` (2026-12-31 08:20 PST = 16:20Z). The first round-2 rows commit is `61b52ed` (10:04 PST). The pair-1 rows have `time_utc` 17:53Z and 18:03Z.
- `git merge-base --is-ancestor fb72524 61b52ed` passes.
- The subsection "### Gap closure round 2 of RUST-02" (42 lines, up to "## Results: SQLite") is byte-identical at `fb72524` and at HEAD (`cmp`). So no rule was added or changed after the pairs.
- `scripts/measure/lib.sh` (`pair_verdict`) has no change between the BIN_COMMIT `a80da4b` and HEAD.

**Verdict recomputed from the rows.** `pair_verdict docs/measurements/profile/slicefs-15c.jsonl cold-rust-rest` at HEAD gives the same text as profile.md:

```text
pair 1 ORDER=ba: G cpu +14.2% (repeats), G wall +15.8% (repeats), G wall rest +8.1% (cannot tell)
pair 2 ORDER=ab: G cpu +13.0% (repeats), G wall +6.3% (cannot tell), G wall rest -1.0% (noise)
combined (2 usable, mean): G wall rest +3.5% (noise)
verdict: condition 3 holds
next: stop
```

**Independent recomputation** from the 4 rows (python over `profile.cpu`, `profile.stages.all`, `profile.sample`). All rows are valid, have BIN_COMMIT `a80da4b`, `pair_mode` `cold-rust-rest` and orders ba and ab. No row contains `/Users/`.

| Item | Pair 1 (ba) | Pair 2 (ab) | Limit | Result |
|---|---|---|---|---|
| Condition 1: J = (compiler − dep_info − file_names) / wall | (1,868.08 − 104.42 − 40.17) / 565.52 = 3.048 | (1,850.45 − 107.07 − 39.35) / 557.56 = 3.056 | ≤ 4.2 each | holds |
| Busy samples | 11,593 | 12,428 | ≥ 4,000 to rate the server regions | both rated |
| E = (key + cache_write) / 4 | 37.46 s | 38.26 s | – | – |
| G wall rest | +8.11% | −1.03% | mean ≤ +5% | mean +3.54%, holds |
| Server `key` / `other` / `extract` (CPU s, share) | 31.45 (1.55%) / 33.14 (1.63%) / 0 | 30.06 (1.49%) / 36.01 (1.79%) / 0 | 2% | mean 30.75 / 34.57 / 0, no cause |
| File-names, extern hashing, source hashing (elapsed / 4, share of the wall) | 1.78% / 0.54% / 0.03% | 1.76% / 0.54% / 0.03% | 5% (CPU estimates below 2%) | no cause |
| SliceFS store work, reported only: `store_write`, `sync`, `index` (share of the CPU) | 1.37% / 0.13% / 0.02% | 1.28% / 0.13% / 0.02% | – | below the limits, so no zstd-level lever is named |
| Dep-info run (reported only, RUST-03) | 4.62% of the wall | 4.80% of the wall | – | reported only |

- Condition 2 holds: no rated stage other than the dep-info run shows a cause.
- The `store_write` count is 3,370 in both pairs. This is a coincidence in the rows, not a copy: the `decode` kinds differ (1,995 and 2,031).
- Edit loop (`slicefs-15c-edit.jsonl`, reported and not rated): edit 109.09 s / 443.00 s CPU against nocache-edit 98.29 s / 378.48 s. That is G wall +11.0% and G cpu +17.0% (round 1: +32.3% / +16.4%). The slicecache step ran at the higher mean load (104.44 against 67.55).
- REQUIREMENTS.md has `[x] RUST-02` and traceability `Complete`, with a round-2 note that matches the numbers. `matrix/rust.md` links to `#rust-02-with-the-jobserver-of-cargo`, and that heading exists (profile.md line 513).

**Honest notes (not blocking):**
- The raw cost is still there: G cpu +14.2% and +13.0%, raw G wall +15.8% and +6.3%. RUST-02 is met by the rules, which rate the rest after the explained part E and rate the stages that only slicecache has. It is not met by a raw cost near zero.
- Condition 3 holds on the mean of two very different pairs (+8.1% and −1.0%). The stop rule written before the pairs allows this, and the load difference of each pair was small (6.02 and 0.34).
- The `key` stage (elapsed sum / 4) is 5.13% and 5.31% of the wall, above the 5% limit. By the Phase 15 stage rule, `key` and `compile` are shown and not rated in RUST-02: `key` wraps its parallel stages, and those are rated one by one. `key` is also in E.

### Review fixes after the measurement: is the measurement still valid?

The pair measured the programs of BIN_COMMIT `a80da4b` (fork `0fcace09`). After the pair, the 15-REVIEW-GAPS fixes changed the fork (`0fcace09..0be62467`, 6 commits; `0be62467` is on `origin/slicecache-linked`) and the parent (`97dd02f..cec5322`; pointer bump `6707038`). `git diff --quiet a80da4b HEAD -- crates third_party Cargo.toml Cargo.lock` now fails. No pair ran on the HEAD programs, because the round-2 budget allows no other build.

It is not correct to say that the fixes did not touch the token path. The fork diff, as I read it:
- **WR-02 (client):** the client now reads the jobserver descriptors of the environment before it makes any descriptor (`commands.rs`, `ServerConnection::send_build_jobserver`). It also refuses a named descriptor that has close-on-exec (`jobserver.rs` `pipe_jobserver_in`). This decides which descriptors the client sends, so it is on the token path.
- **IN-03:** one parser (last value wins) now decides fifo or pipe in the client and in `mock_command::names_fifo_jobserver`. For cargo's flags (`-j --jobserver-fds=R,W --jobserver-auth=R,W`), both the old and the new rule give "pipe".
- **Server keep rule:** it now uses a 4 KiB control buffer, sets close-on-exec on each received descriptor (and closes one when this fails), and has `one_pipe`. `one_pipe` compares `(st_dev, st_ino)` on Linux and Android, and is always true on macOS, where the pair ran.
- **WR-01, WR-05, IN-01, IN-04:** these change the handling of extra descriptors, error paths, BSD flags and test checks. A normal build sends exactly two descriptors, so they do not change the measured path.

What stays the same is the result for a cargo build on this Mac: cargo gives its wrapper the pipe ends with no close-on-exec, so the client sends them, and the server gives them to rustc. Behavioral evidence at HEAD: this verifier ran the end-to-end test `a_rustc_of_the_server_uses_the_jobserver_of_cargo` (`crates/slicecache/tests/sccache.rs:626`) at HEAD with the fork at `0be62467` (`cargo test --locked -p slicecache --test sccache -- --exact ...`, 4 jobs, nice 15). The output was `running 1 test ... ok`, `1 passed; 0 failed; 41 filtered out`. The test checks that the rustc of the server sees the same `<dev>:<ino>` pipe as a build script of cargo, and that the server compiled 3 crates (3 misses, 3 puts).

The parent changes since `a80da4b`:
- the stop path (WR-04: all stop runs start first and share one budget);
- the start-time stop of servers at old socket names (WR-03);
- the edit-loop checks in `rust-matrix.sh` (IN-05, IN-06).

WR-03 runs once per server start: `stop_old_servers_at_the_start` is called in `storage()` (`sccache_main.rs:392`), on its own thread. It spawns a stop process only when a listener exists on an old socket name of the same store. In the measurement sandbox there was none. So it adds no work to the compile path that the pair measured. IN-05 and IN-06 touch only the edit loop, which is reported and not rated.

Judgment: the measurement stays valid for RUST-02. The changes after the pair do not change which jobserver the rustc of the server uses in a cargo build on macOS, and a test at HEAD shows this. A new pair on the HEAD programs would only confirm this. The rules give no budget for it, and I see no reason to ask for one.

**Behaviour change (documented in docs/setup.md):** the server socket is now `<stem>-2.sock`. The first new server stops any server that listens on the previous socket name (and the 0.4.0 name) of the same store, and this includes an installed 0.7.0 release server. So a branch or dev build that runs with the default store stops the owner's installed server, and then takes the store. `sccache --stop-server` and `slicecache setup` stop such servers too. Tests run with sandbox stores and do not touch the installed server. Users who update should know this. It is intended, and it is not a gap.

### Plan-level truths of 15-11 to 15-14

No plan of 15-11 to 15-14 has `prohibitions:` or a `<human-check>` block.

- 15-11:
  - The end-to-end pipe identity test passed at HEAD (run here).
  - `struct BuildJobserver` (jobserver.rs), `fn with_build_jobserver` (mock_command.rs), the log text `the compile uses the jobserver of the build` (server.rs) and the one-job fallback `jobserver::Client::new(0)` (jobserver.rs:258) are present.
  - The fork commits `0fcace09..0be62467` have author and committer `77516945+o2alexanderfedin@users.noreply.github.com`.
  - `0be62467` is on `origin/slicecache-linked`, and the submodule pointer names it.
  - The setup note says "uses the jobserver of cargo".
  - Claimed, not run again here: the request bytes do not change, the no-descriptor and old-client fallback tests, the fork tests on macOS and in Docker Linux, and the workspace test, clippy and fmt runs.
- 15-12:
  - The rows carry `bin_commit` `a80da4b`.
  - Claimed, not run again here: the release build and `bin.env` in `$HOME/slicecache-measure/profile-15c`. These are outside the repo and were not read again here.
- 15-13:
  - `cold-rust-rest`, `COLD_RUST_STOP` and the stub-harness tests are present: test-lib.sh gives 341 ok.
  - The rules subsection was in place before the pairs and has not changed since (see above).
- 15-14:
  - There are 2 pairs, with the slicecache row first in each and `pair_mode` `cold-rust-rest`.
  - The edit-loop rows were committed (`006557b`) between the commits of the pair-1 rows (`61b52ed`) and the pair-2 rows (`f020378`).
  - `slicefs-15.jsonl`, `slicefs-15b.jsonl` and `slicefs-15b-edit.jsonl` are unchanged since `608c4a4`.
  - REQUIREMENTS.md and the matrix pointer are as the plan says.
  - Claimed, not run again here: the sample window (SAMPLE_AT=60, SAMPLE_SECS=200) and the gate and quiet-hours conditions. The busy counts (11,593 and 12,428) agree with a window of 200 s.

### Advisory (New Scope, Unevidenced)

None.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache` (fork `0be62467`): `net.rs`, `client.rs`, `commands.rs`, `jobserver.rs`, `server.rs`, `mock_command.rs` | fd passing of cargo's jobserver, with a one-job fallback | VERIFIED | Present and wired. The end-to-end test passed at HEAD. |
| `crates/slicecache/src/config.rs`, `sccache_main.rs` | `<stem>-2.sock`, stop of old servers | VERIFIED | `SERVER_GENERATION`, `previous_sccache_socket`, `stop_old_servers_at_the_start` (called at line 392). The tests exist (`cpp_faults.rs:326`, `:347`). |
| `scripts/measure/lib.sh`, `profile.sh`, `test-lib.sh` | `cold-rust-rest`, `COLD_RUST_STOP=rest` | VERIFIED | test-lib.sh: 341 ok, 0 not ok (this run) |
| `docs/measurements/profile/slicefs-15c.jsonl` | 1 to 3 pairs by the stop rule | VERIFIED | 2 pairs, 4 valid rows, stop after pair 2 |
| `docs/measurements/profile/slicefs-15c-edit.jsonl` | edit loop after pair 1 | VERIFIED | edit, nocache-base, nocache-edit (commit `006557b` between the pair-1 and pair-2 commits) |
| `docs/measurements/profile.md` | rules before the pairs, results | VERIFIED | Rules at line 311 are unchanged since `fb72524`. Results at line 513. |
| `docs/measurements/matrix/rust.md`, `.planning/REQUIREMENTS.md` | pointer, RUST-02 complete | VERIFIED | — |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| sccache client (cargo's wrapper) | server | `pipe_jobserver_of_env` → `send_build_jobserver` → `request_compile` (SCM_RIGHTS) | WIRED | The descriptors are read before any descriptor of the client exists. Close-on-exec ends are refused. |
| server read | rustc of that compile | `recvmsg` → `keep` → `BuildJobserver` → child configure | WIRED | The end-to-end test shows the same pipe in rustc and in the build script |
| rows | profile.md verdict | `pair_verdict ... cold-rust-rest` | WIRED | Same text at HEAD |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Harness tests | `bash scripts/measure/test-lib.sh` | 341 ok, 0 not ok, rc 0 | PASS |
| RUST-02 verdict | `pair_verdict docs/measurements/profile/slicefs-15c.jsonl cold-rust-rest` | `combined (2 usable, mean): G wall rest +3.5% (noise)`, `verdict: condition 3 holds`, `next: stop` | PASS |
| COLD-01 / COLD-02 verdicts | `pair_verdict ... cold-abseil` / `cold-ccache` | `the gap was noise`, `next: stop` (both) | PASS |
| rustc of the server uses cargo's jobserver at HEAD | `cargo test --locked -p slicecache --test sccache -- --exact a_rustc_of_the_server_uses_the_jobserver_of_cargo` | 1 passed, 0 failed (build 4 min 27 s) | PASS |
| Rules unchanged after the pairs | `cmp` of the round-2 subsection at `fb72524` and HEAD | identical | PASS |

The fork unit tests (905 lib tests, Docker Linux runs) and the workspace test run of 15-REVIEW-GAPS are claimed and were not run again here.

### Probe Execution

No probes declared; not applicable.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| COLD-01 | 15-01..15-03, 15-06 | MEAS-02 cause fixed, or noise | SATISFIED | Truth 1 |
| COLD-02 | 15-01..15-04 | ccache-path cold gap measured after DUR-01 | SATISFIED | Truth 2 |
| RUST-01 | 15-05 | digest cache only if MEAS-04 shows a cost | SATISFIED | Truth 4 |
| RUST-02 | 15-01..15-03, 15-05, 15-07..15-14 | Rust cold overhead measured and reduced where a stage shows a cause | SATISFIED | Truth 3 |

No orphaned requirements. RUST-03 (dep-info memo) stays deferred, and the reports say so.

### Anti-Patterns Found

No TBD, FIXME, XXX, TODO or HACK in the lines added since the previous verification (parent `608c4a4..HEAD`, fork `cedc5c97..0be62467`).

### Human Verification Required

None as a status item. Carried note from earlier reports: the 15-REVIEW fixes WR-05, IN-04 and IN-06 in `cmake-front.sh` still need one real ccache-helper run to confirm. This is not on the path of any success criterion.

### Gaps Summary

No gap remains. Round 2 built design (a): the client sends cargo's jobserver descriptors to the server over the Unix socket, and the server gives them to that rustc. The one-job pool is the fallback. Two SliceFS pairs, run by rules committed before them, give J 3.05 and 3.06. No rated stage shows a cause, and the combined G wall rest is +3.5%. The review fixes after the pair changed how the client picks the descriptors and how the server checks them, and they added the stop of old-name servers. A test at HEAD shows that a cargo build still gives its pipe to the rustc of the server, so the measurement still holds. The raw cold cost over no cache stays at about +13% CPU. The rules explain this cost and do not remove it.

---

_Verified: 2026-12-31T20:21:08Z_
_Verifier: Claude (gsd-verifier)_
