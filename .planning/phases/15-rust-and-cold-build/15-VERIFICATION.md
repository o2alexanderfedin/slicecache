---
phase: 15-rust-and-cold-build
verified: 2026-12-31T08:03:04Z
status: gaps_found
score: 3/4 must-haves verified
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
  - docs/measurements/matrix/c-cpp.md
  - docs/measurements/matrix/rust.md
  - docs/measurements/profile.md
  - docs/measurements/profile/abseil-15.jsonl
  - docs/measurements/profile/slicefs-15.jsonl
  - docs/measurements/profile/sqlite-ccache-15.jsonl
  - scripts/measure/cmake-front.sh
  - scripts/measure/cmake-peer.sh
  - scripts/measure/lib.sh
  - scripts/measure/profile.sh
  - scripts/measure/run-matrix.sh
  - scripts/measure/rust-matrix.sh
  - scripts/measure/sccache-front.sh
  - scripts/measure/share-across-folders.sh
  - scripts/measure/test-lib.sh
  - third_party/sccache/src/jobserver.rs
covered_digest: "v4:sha256:67c2679e7e41f48692c2cec600281983ea8b55c81b5c5b09afdc44eaea63c97a"
behavior_unverified: 0
overrides_applied: 0
gaps:
  - truth: "The Rust cold-build overhead over no cache (+26% CPU on 41 small crates) is measured on SliceFS, and each stage that shows a cause is reduced (ROADMAP SC3, RUST-02)"
    status: partial
    reason: >-
      Measured on SliceFS and split by stage (one pair, G cpu +16.6%), but no stage was reduced.
      The stage numbers are also confounded: the slicecache cold arm used 5.6 CPU-s per wall-s
      (1,911.69 / 341.55) against 3.8 for no cache (1,639.49 / 426.58), although both ran with
      cargo -j 4. The likely cause: the sccache server makes its own jobserver with num_cpus
      tokens (32 on this Mac) and gives it to the rustc runs that it starts, while in the no-cache
      arm rustc gets the 4 tokens of cargo. This code is identical to stock sccache 0.21.0. It
      probably explains most of the extra rustc CPU (149.75 s, more than the 136.35 s elapsed sum
      of the dep-info and file-names runs). It also makes the proportional split that rates the
      file-names run (estimated 43.42 s, 2.27%, just above the 2% limit) and the dep-info run
      (106.33 s, 5.56%) unreliable. The C/C++ abseil arms do not show the effect (3.91 and 3.89
      CPU-s per wall-s). The cause is "likely", not proven: the pair also has the load flag
      (mean loads 94.08 against 52.27).
    artifacts:
      - path: "third_party/sccache/src/jobserver.rs"
        issue: "Client::new (line 84-86) = Client::new_num(crate::util::num_cpus()); byte-identical to stock sccache 0.21.0 src/jobserver.rs"
      - path: "third_party/sccache/src/server.rs"
        issue: "line 544: the server makes `Client::new()` (num_cpus tokens) for all compiles it runs"
      - path: "third_party/sccache/src/commands.rs"
        issue: "line 1037 `Client::new()`; line 1097 `Client::from_env_fifo().unwrap_or_else(Client::new)` (only a fifo jobserver of the build is used; the pipe jobserver of cargo is not)"
      - path: "third_party/sccache/src/compiler/rust.rs"
        issue: "line 2728 `share_jobserver: true` for the rustc compile (its comment: without a jobserver each rustc runs as many codegen threads as there are CPUs, so the fix must give a limited jobserver, not none); stock 0.21.0 has the same at line 2509"
      - path: "third_party/sccache/src/mock_command.rs"
        issue: "spawn: line 318 acquires a token of the server pool; when share_jobserver is set and the build's jobserver is not a fifo, line 335 `token.configure(&mut inner)` gives the server pool (num_cpus tokens) to rustc; stock 0.21.0 has the same lines 318 and 335"
      - path: "scripts/measure/profile.sh"
        issue: "mode_cold_rust (line 397-401) has the fixed rows file name $DOCS/slicefs-15.jsonl and state folder $W; on the existing file pair_verdict cold-rust says `next: stop` and pair_run refuses on pair1.started. A new pair needs either a harness change (a new rows file name) or a run with PROFILE_DOCS and PROFILE_ROOT set to new folders and the rows then copied to a new file in docs/measurements/profile"
      - path: "docs/measurements/profile/slicefs-15.jsonl"
        issue: "the only RUST-02 row; its stage ratings are confounded by the token count"
    missing:
      - "1. Fix the token count in the fork: the rustc runs that the server starts get no more jobserver tokens than the job limit of the build that sent the compile (respect the build's -j / its jobserver). The mechanism is the planner's choice (the comment above Client::from_env_fifo explains why an inherited pipe jobserver cannot simply be taken over). Add a test that shows the token limit."
      - "2. Rebuild the release programs from the fix commit (the 15-02 command), write a new bin.env with the new BIN_COMMIT (keep the 15-02 bin.env for the old rows)."
      - "3. Harness: make the new pair land in a new rows file (for example docs/measurements/profile/slicefs-15-gap.jsonl) with its own state folder, so pair_verdict counts it as pair 1 of a new file; keep slicefs-15.jsonl unchanged. Either a rows-file option in profile.sh cold-rust (with a dry-run test in test-lib.sh) or PROFILE_DOCS/PROFILE_ROOT set to new folders and the rows copied."
      - "4. Run one new cold-rust pair (SliceFS v2.8.2, no cache first, then slicecache cold, 4 jobs at nice 15, behind measure_gate, not 00:00-06:00, load recorded; the load flag is report-only). Check CPU-s per wall-s of both arms."
      - "5. Apply the stage rule of profile.md to the new row, including the file-names run and the dep-info run. A stage that shows a cause and that a change in this project can reach gets a fix (for the file-names run: research Q2, take the file names from the dep-info run or compute them in the fork) and an after-fix row. The dep-info run stays 'reported only' (RUST-03 deferred, ROADMAP note). If no stage shows a cause, the report says so with the numbers and RUST-02 is met."
      - "6. Update profile.md (new RUST-02 section with the new row), matrix/rust.md pointer, and REQUIREMENTS.md RUST-02 only when step 5 is done."
---

# Phase 15: Rust and Cold Build Verification Report

**Phase Goal:** A Rust build and a cold C/C++ build cost less over no cache, where the profile of Phase 11 shows a cause.
**Verified:** 2026-12-31T08:03:04Z
**Status:** gaps_found
**Re-verification:** No (initial verification)

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1 / COLD-01: the MEAS-02 cause of the abseil cold gap is fixed and a cold row shows the gap is gone, or it is noise | VERIFIED | `docs/measurements/profile/abseil-15.jsonl`: slicecache 1,592.39 s CPU / 407.46 s wall against stock sccache 0.21.0 1,651.11 s / 424.25 s; both rows `valid` true, 4 jobs, nice 15, bin_commit 89b2258, 437 misses, 2 hits. `pair_verdict` run again at HEAD: `G cpu -3.6% (noise), G wall -4.0% (noise)`, `verdict: the gap was noise`, `next: stop`. The MEAS-02 cause (put sync, 71.8 s in Phase 11) is gone: row `profile.stages.all.sync` n 437, p50 0.194 ms. The pair has the load flag (mean loads 47.51 and 55.64, difference 8.13). By the MEAS-02 rule in profile.md ("the verdict uses the same G limits, and the report shows the flag and both loads next to it", owner's decision of 2026-12-27) the flag is report-only, and profile.md shows it. |
| 2 | SC2 / COLD-02: the ccache-path cold wall time (59 s against 29.6 s) is measured again with lazy puts; a remaining cause is fixed or the report shows none remains | VERIFIED | `sqlite-ccache-15.jsonl`: ccache + slicecache 31.59 s wall / 65.20 s CPU against stock ccache 31.00 s / 65.57 s; `pair_verdict` at HEAD: `G cpu -0.4% (noise), G wall +1.9% (noise)`, `verdict: the gap was noise`. The puts reached the store: `remote_storage_write` 204, `remote_storage_error` 0, `remote_storage_timeout` 0, slicecache `entries` 204, `errors` 0, `lost_puts` 0; helper 1 start, 0 faults, 0.13 s CPU; sync p50 0.15 ms (lazy). profile.md: "No cause remains." with H1 to H7. |
| 3 | SC3 / RUST-02: the Rust cold overhead over no cache is measured on SliceFS, and each stage that shows a cause is reduced | FAILED (partial) | Measured: `slicefs-15.jsonl`, G cpu +16.6%, stage table in profile.md (the numbers check against the row: dep_info 496 x 195.19 ms = 96.82 s; file_names 496 x 79.70 ms = 39.53 s; 39.53 / 136.35 x 149.75 = 43.42 s = 2.27% of 1,911.69 s). Not reduced: no code changed in `crates`, `third_party`, `Cargo.*` in this phase (`git diff --stat 8f35f11 HEAD` on these paths is empty). The stage numbers are confounded by the server's jobserver (see Gaps). The "41 small crates" workspace no longer exists; SliceFS as the substitute is recorded in REQUIREMENTS.md and CONTEXT, and is accepted. |
| 4 | SC4 / RUST-01: if MEAS-04 shows input hashing as a real cost, digests are reused by file identity; if not, the report gives the numbers and no cache is built | VERIFIED | The Phase 11 section itself ("Results: Rust warm build of SliceFS") concludes that the key waits for the dep-info run (268 of 273 ms) and that source hashing is 0.7 ms per hit. CONTEXT reads MEAS-04 as "no real cost"; the numeric test (BLAKE3 in the cold row at least 2% of the cold CPU means "revisit") is only in profile.md "Rules for Phase 15 / RUST-01", committed in 025b164 before the first timed row (025b164 is an ancestor of 0ecac32). Extern hashing at about 4.8% of the warm CPU is above the 2% stage limit, but it is not a "real cost" for RUST-01: the stages run in parallel, so a digest cache gives about zero wall gain, and the rule written before the run rates the cold row only. profile.md gives the MEAS-04 numbers (source hashing 0.7 ms mean, extern hashing 34.3 ms, key 273.1 ms waits for the 268.4 ms dep-info run; extern hashing about 4.8% of warm CPU) and the cold-row check: 131 `check` samples of 4,774 x 88.94 s = 2.44 s = 0.13%. No digest cache built: no change in `crates` or `third_party`. The check is robust to the token-count confound (the confound makes the denominator larger; even against the no-cache CPU, 2.44 s is 0.15%). |

**Score:** 3/4 truths verified (0 present, behavior-unverified)

Plan-level truths (15-01 to 15-06 `must_haves`) are process truths that support the four above. Checked: `pair_verdict` and the pair modes exist and are tested (test-lib.sh 240 ok); rows go to new `*-15.jsonl` files, slicecache row first, with pair fields; rules commit 025b164 is before the first timed rows; bin.env (mode 600, BIN_COMMIT 89b2258) and the two release builds are in `$HOME/slicecache-measure/profile-15` (outside the repo; `slicecache --version` gives 0.7.0, the stock binary `sccache 0.21.0`); `jobserver.rs` of the stock 0.21.0 source there is byte-identical to the fork's (`cmp`); each pair ran only as `pair_verdict` named it (each rows file has exactly pair 1). No plan has `prohibitions` or `<human-check>` blocks. The 15-03 "NOT MET" (smoke-run helper sync p50 14.41 ms, a burst on the pending-log append) does not carry over: the three real slicecache rows have sync p50 0.15 ms (SQLite), 0.243 ms (SliceFS) and 0.194 ms (abseil), so the lazy check holds.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `scripts/measure/lib.sh` | `pair_verdict`, `helper_facts`, `cputime_s`, `profile_needs_stats` | VERIFIED | Present, tested, used by profile.sh and cmake-front.sh |
| `scripts/measure/profile.sh` | modes cold-ccache, cold-abseil, cold-rust, pair-smoke; `pair_run` | VERIFIED (with gap note) | Works for the pairs run; cold-rust has a fixed rows file, so a gap-closure pair needs a harness change (gap item 3) |
| `scripts/measure/rust-matrix.sh` | profiled no-cache arm with the same wrapper link | VERIFIED | Both slicefs-15 rows have `profile`, the no-cache row has client CPU 1,611.41 s |
| `scripts/measure/cmake-front.sh` | record check and `helper` object for kind ccache-helper | VERIFIED | `helper` object present in the sqlite-ccache-15 slicecache row |
| `docs/measurements/profile/sqlite-ccache-15.jsonl` | COLD-02 rows | VERIFIED | 2 rows, valid, no `/Users/` |
| `docs/measurements/profile/slicefs-15.jsonl` | RUST-02 rows | VERIFIED (confounded) | 2 rows, valid, no `/Users/`; token-count confound |
| `docs/measurements/profile/abseil-15.jsonl` | COLD-01 rows | VERIFIED | 2 rows, valid, no `/Users/` |
| `docs/measurements/profile.md` | Phase 15 rules and four result sections | VERIFIED | All four sections filled; 0 "not measured yet" |
| `docs/measurements/matrix/c-cpp.md`, `rust.md` | pointers to the new results | VERIFIED | Anchors `#results-sqlite-ccache-cold-cold-02`, `#results-abseil-cold-pairs-cold-01`, `#results-rust-cold-build-of-slicefs-rust-02` |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| profile.sh pair modes | lib.sh `pair_verdict` | `pair_run` asks for the next pair | WIRED | Dry-run tests in test-lib.sh |
| rows files | profile.md verdicts | `pair_verdict` output | WIRED | The three verdicts, run again at HEAD after the review fixes, are the same text as in profile.md |
| sccache server | rustc job tokens | `server.rs:544 Client::new()` -> `rust.rs:2728 share_jobserver: true` -> `mock_command.rs:318/335` acquire + configure | WIRED (this is the gap cause) | num_cpus (32) tokens, not the build's 4; same chain as stock 0.21.0 |

### Data-Flow Trace

Not applicable (measurement phase, no rendered data). Row numbers were traced to profile.md tables by recomputation (see truth 3).

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Measurement script tests | `bash scripts/measure/test-lib.sh` | 240 ok, 0 not ok, exit 0 | PASS |
| COLD-01 verdict from rows | `pair_verdict docs/measurements/profile/abseil-15.jsonl cold-abseil` | `the gap was noise`, `next: stop` | PASS |
| COLD-02 verdict from rows | `pair_verdict .../sqlite-ccache-15.jsonl cold-ccache` | `the gap was noise`, `next: stop` | PASS |
| RUST-02 verdict from rows | `pair_verdict .../slicefs-15.jsonl cold-rust` | `G cpu +16.6% (repeats), G wall -19.9% (no gap)`, `not used (RUST-02 uses the stage rule)` | PASS (as reported) |
| Stock and fork jobserver are the same | `cmp stock/sccache-0.21.0/src/jobserver.rs third_party/sccache/src/jobserver.rs` | identical | PASS |

The rows were written before the code-review fixes (WR-01 to IN-06). The verdicts computed with the HEAD scripts are the same.

### Probe Execution

No probes are declared; Step 7c not applicable.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| COLD-01 | 15-01, 15-02, 15-03, 15-06 | MEAS-02 cause fixed, or noise | SATISFIED | Truth 1 |
| COLD-02 | 15-01, 15-02, 15-03, 15-04 | ccache-path cold gap measured after DUR-01, fixed if a cause remains | SATISFIED | Truth 2 |
| RUST-01 | 15-05 | digest cache only if MEAS-04 shows a cost | SATISFIED | Truth 4 |
| RUST-02 | 15-01, 15-02, 15-03, 15-05 | Rust cold overhead measured and reduced where a stage shows a cause | BLOCKED | Truth 3; REQUIREMENTS.md correctly keeps it Pending |

No orphaned requirements: REQUIREMENTS.md maps exactly these four IDs to Phase 15.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| scripts/measure/lib.sh | 324 | `XXXXXX` | Info | mktemp template, not a debt marker |

No TBD, FIXME, TODO, HACK or placeholder in the nine changed scripts or in profile.md.

### Human Verification Required

Not a status item (status is gaps_found), but recorded from 15-REVIEW.md: the fixes WR-05 (helper CPU only when one live helper), IN-04 (`fault_scrub` of helper fault texts) and IN-06 (helper variables set again per helper step) change paths of `scripts/measure/cmake-front.sh` that only `bash -n` checks. The cold-rust gap path does not use them. They need one real ccache-helper run (the next SQLite ccache row) to confirm.

### Gaps Summary

One gap, RUST-02 (SC3). The phase measured the Rust cold overhead on SliceFS and split it by stage, but reduced nothing, and the split is not reliable. The slicecache arm ran rustc with up to 32 jobserver tokens from the sccache server (identical to stock sccache 0.21.0), while the no-cache arm ran with the 4 tokens of cargo: 5.6 against 3.8 CPU-s per wall-s. That likely causes most of the +16.6% CPU, and it moves the file-names run (2.27%) and the dep-info run (5.56%) estimates. The cause is likely, not proven, because the pair also has a large load difference (94 against 52).

This gap order replaces the order in the 15-05 and 15-06 SUMMARYs, which put the file-names fix first. First fix the token count, rebuild with a new BIN_COMMIT and bin.env, and make cold-rust able to write a new rows file. Then run one new cold-rust pair and apply the stage rule (including the file-names run) to the new row. The stage rule ("That plan measures again after its fix") allows this pair; the "one pair" and "no other build" lines of the Phase 15 budget apply to the first pass. The dep-info run stays reported-only (RUST-03 is a future requirement by ROADMAP note, no later phase in the milestone), so it is neither a gap nor deferred.

COLD-01, COLD-02 and RUST-01 are met. The load flag of the COLD-01 pair is report-only by the owner's decision of 2026-12-27.

---

_Verified: 2026-12-31T08:03:04Z_
_Verifier: Claude (gsd-verifier)_
