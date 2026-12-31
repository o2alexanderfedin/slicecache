---
phase: 15-rust-and-cold-build
verified: 2026-12-31T15:16:39Z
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
  - .planning/phases/15-rust-and-cold-build/15-07-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-07-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-08-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-08-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-09-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-09-SUMMARY.md
  - .planning/phases/15-rust-and-cold-build/15-10-PLAN.md
  - .planning/phases/15-rust-and-cold-build/15-10-SUMMARY.md
  - docs/measurements/matrix/c-cpp.md
  - docs/measurements/matrix/rust.md
  - docs/measurements/profile.md
  - docs/measurements/profile/abseil-15.jsonl
  - docs/measurements/profile/slicefs-15.jsonl
  - docs/measurements/profile/slicefs-15b-edit.jsonl
  - docs/measurements/profile/slicefs-15b.jsonl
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
  - third_party/sccache/src/commands.rs
  - third_party/sccache/src/compiler/rust.rs
  - third_party/sccache/src/jobserver.rs
  - third_party/sccache/src/mock_command.rs
  - third_party/sccache/src/server.rs
covered_digest: "v4:sha256:23acfebecbeeeee3ce1ff3f8a9317bd5b863ed9661bc31ca5c6c320d49161705"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: gaps_found
  previous_score: 3/4
  gaps_closed: []
  gaps_remaining:
    - "RUST-02 (SC3): the Rust cold overhead is measured on SliceFS, but not reduced to the limits of the gap-closure rules (conditions 2 and 3 fail)"
  regressions: []
  progress_on_remaining_gap:
    - "Gap item 1 (token count) is closed: fork cedc5c97 gives each rustc of the server its own jobserver with no free token; J = 2.68 (limit 4.2, first pair 4.76); cold arm 3.14 CPU-s per wall-s (first pair 5.60)"
    - "Gap items 2 to 6 are done (rebuild 67d63c8 + profile-15b/bin.env; COLD_RUST_ROWS + edit-rust; new pair slicefs-15b.jsonl and edit loop slicefs-15b-edit.jsonl; stage rule applied; profile.md, matrix/rust.md, REQUIREMENTS.md updated with RUST-02 Pending)"
gaps:
  - truth: "The Rust cold-build overhead over no cache (+26% CPU on 41 small crates) is measured on SliceFS, and each stage that shows a cause is reduced (ROADMAP SC3, RUST-02)"
    status: partial
    reason: >-
      The jobserver fix holds (condition 1: J = 2.68 <= 4.2), but by the rules of profile.md
      "Gap closure of RUST-02" (written before the pair) RUST-02 is not met. Condition 2 fails:
      cache write shows a cause, estimated CPU 44.33 s = 2.13% of the 2,082.16 s cold CPU
      ((524 store_write + 45 sync + 1 index) / 1,235 busy samples x 96.04 s server own CPU).
      That estimate comes from a short server sample: 30 s, 1,235 busy samples (the first pair
      had 4,774); the store_write share moved from 16% to 42%. Condition 3 fails: G wall rest
      = (662.63 - 578.82 - 37.06) / 578.82 = +8.08% > +5% (raw G wall +14.5%, G cpu +13.9%).
      The cause of condition 3 is the one-job rule of fork cedc5c97: each rustc of the server
      runs on one job, so the compile elapsed sum doubled (2,055.81 s against 1,036.63 s), and
      the edit loop shows it more (G wall +32.3%, 146.75 s against 110.92 s). Orchestrator
      evidence, reproduced by this verifier from the per-client times of the cold arm
      (raw/cold-20261231T143000Z/client-times, start = file mtime - real): compiles in flight
      were 1 for 86.8 s, 2 for 22.0 s, 3 for 60.9 s, 4 for 491.6 s; idle slot-seconds 365.4
      (91.4 s over 4 jobs). So sharing cargo's own tokens could win back far more than the
      about 18 s that condition 3 needs (+5% of 578.82 s = 28.94 s against a rest of 46.75 s).
      The pair is one pair with a load difference of 85.18 (flag, report-only; the cold arm had
      the lower load). The branch now carries the one-job fix, which costs wall time: it must
      not be released as is.
    artifacts:
      - path: "third_party/sccache/src/jobserver.rs"
        issue: "line 212 `jobserver::Client::new(0)` per shared-jobserver spawn: correct for the token count (J 2.68), but each rustc of the server gets one job and cannot use free tokens of cargo (wall cost, condition 3)"
      - path: "third_party/sccache/src/mock_command.rs"
        issue: "line 339 configures the child with the private one-job client; no path hands cargo's own jobserver (pipe descriptors from CARGO_MAKEFLAGS) to the rustc of the server"
      - path: "third_party/sccache/src/commands.rs"
        issue: "the client side only takes a fifo jobserver of the build (`Client::from_env_fifo`); it does not send cargo's pipe descriptors to the server"
      - path: "docs/measurements/profile/slicefs-15b.jsonl"
        issue: "the only gap-closure pair; server sample 1,235 busy samples (30 s from 120 s), too short to rate cache write at 2.13% against the 2% limit with confidence; one pair with load difference 85.18"
      - path: "docs/measurements/profile/slicefs-15b-edit.jsonl"
        issue: "edit loop G wall +32.3% / G cpu +16.4% (reported, not rated): the clearest view of the one-job wall cost"
      - path: "docs/measurements/profile.md"
        issue: "section 'Gap closure of RUST-02' rates cache write as a slicecache stage with no named owner, takes the server sample at 30 s, and rates the wall on one pair; the next round needs new rules before its pair (see missing item 3)"
    missing:
      - "1. Build design (a) of profile.md 'Gap closure of RUST-02': the client passes cargo's jobserver descriptors (from CARGO_MAKEFLAGS --jobserver-auth=R,W) to the server over the Unix socket with SCM_RIGHTS, with the compile request; the server gives them to that rustc, so each rustc of the server uses cargo's own pool, and closes them when the compile ends. When the client has no descriptors (no jobserver of the build), fall back to the current one-job pool (Client::new(0)). The fifo path (Client::from_env_fifo) stays as it is. Check first, as the rules say: a server that reads the request without recvmsg must drop the descriptors safely. Tests: the rustc of the server gets cargo's pool when descriptors come; the one-job pool when none come; the descriptors are closed after the compile (also on a killed child); macOS and Linux."
      - "2. Rebuild the release programs from the fix commit (untimed, the 15-08 command) into a new folder $HOME/slicecache-measure/profile-15c with a new bin.env (new BIN_COMMIT); new rows files docs/measurements/profile/slicefs-15c.jsonl and slicefs-15c-edit.jsonl (COLD_RUST_ROWS=slicefs-15c.jsonl, PROFILE_ROOT=profile-15c). slicefs-15.jsonl and slicefs-15b*.jsonl stay unchanged."
      - "3. Write the rules of the new round in profile.md before any pair: (i) a longer server sample, for example the whole cold arm or at least 4,000 busy samples, so the cache-write share is not rated from 1,235 samples; (ii) cache write (the store_write, sync and index regions) is named as the SliceFS store write: upstream, the owner optimizes it in SliceFS, no slicecache fix is planned, so it is reported with its numbers (whether it then still counts in condition 2 is for the rules to state; note that slicecache passes the zstd_level option to SliceFS, crates/slicecache-store-slicefs/src/lib.rs:138-141, and the largest sample kind of the region is zstd); (iii) the wall condition (G wall rest at most +5%) uses the ab/ba stop rule with up to 3 pairs, because one pair with a load difference of 85 is thin; keep condition 1 (J at most 4.2) and the other stage limits."
      - "4. Run the new pair(s) by that stop rule (SliceFS v2.8.2, 4 jobs at nice 15, behind measure_gate, never 00:00-06:00 local, load recorded, own sandbox) and one edit-loop run per arm (profile.sh edit-rust)."
      - "5. Report: new subsection in profile.md with J, the stage table, E, G wall rest, both loads and the edit loop against slicefs-15b; matrix/rust.md pointer; REQUIREMENTS.md RUST-02 only when the conditions of step 3 hold."
---

# Phase 15: Rust and Cold Build Verification Report

**Phase Goal:** A Rust build and a cold C/C++ build cost less over no cache, where the profile of Phase 11 shows a cause.
**Verified:** 2026-12-31T15:16:39Z
**Status:** gaps_found
**Re-verification:** Yes, after gap round 1 (plans 15-07 to 15-10)

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | SC1 / COLD-01: the MEAS-02 cause of the abseil cold gap is fixed and a cold row shows the gap is gone, or it is noise | VERIFIED (regression check) | `abseil-15.jsonl` is unchanged since the previous verification (`git diff 69e6de9 HEAD` does not list it). `pair_verdict` run again at HEAD (after the 15-09 script changes): `verdict: the gap was noise`, `next: stop`. The scripts changed by 15-09 still pass `test-lib.sh` (284 ok, 0 not ok). |
| 2 | SC2 / COLD-02: the ccache-path cold wall time is measured again with lazy puts; a remaining cause is fixed or the report shows none remains | VERIFIED (regression check) | `sqlite-ccache-15.jsonl` is unchanged; `pair_verdict` run again at HEAD: `verdict: the gap was noise`, `next: stop`; profile.md removes no line since `69e6de9`, so "No cause remains." stands. |
| 3 | SC3 / RUST-02: the Rust cold overhead over no cache is measured on SliceFS, and each stage that shows a cause is reduced | FAILED (partial) | Progress: the token-count cause of round 1 is fixed. Fork `cedc5c97` (submodule pointer, `git submodule status` shows ` cedc5c97...`) has `jobserver::Client::new(0)` at `jobserver.rs:212` and the tests `shared_jobserver_has_no_free_token` (`mock_command.rs:935`) and `killed_child_leaves_the_pool_whole` (`:1036`). The new pair `slicefs-15b.jsonl` (BIN_COMMIT 67d63c8, both rows valid) gives J = (1,918.84 − 106.21 − 38.48) / 662.63 = 2.68 (limit 4.2; first pair 4.76) and 3.14 CPU-s per wall-s for the cold arm (3.16 for no cache). Not met by the rules written before the pair: condition 2 fails (cache write 44.33 s = 2.13% of 2,082.16 s, from 570 of 1,235 busy samples x 96.04 s); condition 3 fails (G wall rest +8.08% > +5%; raw G wall +14.5%; E = 37.06 s). Edit loop: 146.75 s against 110.92 s wall, +32.3% (reported, not rated). All numbers recomputed from the rows by this verifier, including the compile elapsed sums (`profile.stages.all.compile.sum_s`: 1,036.63 s in `slicefs-15.jsonl`, 2,055.81 s in `slicefs-15b.jsonl`). The rules came first: their commit `d12b82c` (2026-12-31 01:23 PST) is an ancestor of the first rows commit `b92e5ca` (06:44 PST, after the pair at 14:20Z to 14:41Z), and `git diff d12b82c HEAD -- docs/measurements/profile.md` and `git diff 69e6de9 HEAD -- docs/measurements/profile.md` remove no line. |
| 4 | SC4 / RUST-01: if MEAS-04 shows input hashing as a real cost, digests are reused by file identity; if not, the report gives the numbers and no cache is built | VERIFIED (regression check) | Unchanged evidence; the new cold row also passes the RUST-01 check: 13 `check` samples of the `key` region of 1,235 busy x 96.04 s = 1.01 s = 0.05% of the cold CPU (limit 2%). No digest cache built. |

**Score:** 3/4 truths verified (0 present, behavior-unverified)

Plan-level truths of 15-07 to 15-10 checked against the code and rows:

- 15-07: fork fix present and wired (`mock_command.rs:339` configures each shared-jobserver child with the private client; the error text `failed to create the jobserver of the compiler` is also in the release program, per 15-08). Its behavior shows in the row: J 2.68. The fork's own unit tests were not run again here (a full fork test build); the row is the behavioral evidence.
- 15-08: `profile-15b/bin.env` (read by this verifier) has `BIN_COMMIT=67d63c8893dfc45cf1d9a63343b19d2817bd247a`; the cold and no-cache rows carry `bin_commit` 67d63c8; `git diff --quiet 67d63c8 HEAD -- crates third_party Cargo.toml Cargo.lock` passes.
- 15-09: `COLD_RUST_ROWS` and `edit-rust` exist and are tested (test-lib.sh 284 ok, 0 not ok, run by this verifier); the rules subsection "Gap closure of RUST-02" precedes the results.
- 15-10: rows files exist, no `/Users/`, slicecache cold row first; `pair_verdict` at HEAD gives the same text as profile.md (`G cpu +13.9% (repeats), G wall +14.5% (repeats)`); REQUIREMENTS.md keeps RUST-02 Pending with a correct note.

### Orchestrator evidence (reproduced)

From the per-client times of the cold arm (`$HOME/slicecache-measure/profile-15b/cold-rust/rust/raw/cold-20261231T143000Z/client-times`, 597 files, start = file mtime − `real`), this verifier computed the same histogram:

| Compiles in flight | Seconds |
|---|---|
| 0 | 0.9 |
| 1 | 86.8 |
| 2 | 22.0 |
| 3 | 60.9 |
| 4 | 491.6 |

Idle slot-seconds (fewer than 4 compiles in flight, at least one): 365.4, that is 91.4 s over 4 jobs. Condition 3 needs about 18 s (rest 46.75 s, limit 28.94 s). With the one-job rule, a rustc that compiles alone cannot use these idle tokens; sharing cargo's own tokens (design (a)) could win back far more than that.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache/src/jobserver.rs`, `mock_command.rs`, `compiler/rust.rs` (fork cedc5c97) | per-rustc jobserver with no free token, tests | VERIFIED | Present, wired, behavior shown by J 2.68; it is also the cause of the wall cost (gap) |
| `docs/setup.md` | trade-off note | VERIFIED | line 31 "gets one job of the build" and the wall-time trade-off |
| `scripts/measure/profile.sh`, `rust-matrix.sh`, `lib.sh`, `test-lib.sh` | COLD_RUST_ROWS, edit-rust, edit_file | VERIFIED | test-lib.sh 284 ok |
| `docs/measurements/profile/slicefs-15b.jsonl` | gap-closure pair | VERIFIED (thin) | 2 valid rows; short server sample (1,235 busy); load difference 85.18 |
| `docs/measurements/profile/slicefs-15b-edit.jsonl` | edit loop | VERIFIED | edit, nocache-base, nocache-edit; 3 compiled units each rebuild |
| `docs/measurements/profile.md` | rules before the pair, results subsection | VERIFIED | "Gap closure of RUST-02" (line 272) and "RUST-02 after the jobserver fix" (line 393) |
| `docs/measurements/matrix/rust.md` | pointer | VERIFIED | link to `#rust-02-after-the-jobserver-fix` |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| sccache server spawn | rustc job tokens | `mock_command.rs:339` -> `Acquired::configure` -> `Client::new(0)` (`jobserver.rs:212`) | WIRED | One job per rustc of the server; the server pool is no longer handed on |
| client | server | Unix socket compile request | NOT WIRED for jobserver | cargo's pipe jobserver does not reach the rustc of the server (design (a) is the gap) |
| rows files | profile.md verdicts | `pair_verdict` | WIRED | Same text at HEAD |

### Data-Flow Trace

Not applicable (measurement phase). Row numbers traced to the profile.md tables by recomputation: J 2.68; cache write 570/1,235 x 96.04 = 44.33 s (2.13%); E (116.85 + 31.41)/4 = 37.06 s; rest 46.75 s = 8.08%; raw G wall 83.81/578.82 = 14.5%; edit 146.75/110.92 = +32.3%.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Harness tests | `bash scripts/measure/test-lib.sh` | 284 ok, 0 not ok | PASS |
| RUST-02 verdict from new rows | `pair_verdict docs/measurements/profile/slicefs-15b.jsonl cold-rust` | `G cpu +13.9% (repeats), G wall +14.5% (repeats)`, `next: stop` | PASS (as reported) |
| Compiles-in-flight histogram | python over client-times (mtime − real) | 1: 86.8 s, 2: 22.0 s, 3: 60.9 s, 4: 491.6 s; idle 365.4 slot-s | PASS (matches orchestrator) |
| Submodule pointer | `git submodule status third_party/sccache` | ` cedc5c97...` | PASS |

### Probe Execution

No probes declared; not applicable.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| COLD-01 | 15-01..15-03, 15-06 | MEAS-02 cause fixed, or noise | SATISFIED | Truth 1 |
| COLD-02 | 15-01..15-04 | ccache-path cold gap measured after DUR-01 | SATISFIED | Truth 2 |
| RUST-01 | 15-05 | digest cache only if MEAS-04 shows a cost | SATISFIED | Truth 4 |
| RUST-02 | 15-01..15-03, 15-05, 15-07..15-10 | Rust cold overhead measured and reduced where a stage shows a cause | BLOCKED | Truth 3; REQUIREMENTS.md keeps it Pending |

No orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| scripts/measure/lib.sh | 324 | `XXXXXX` | Info | mktemp template, not a debt marker |

No TBD, FIXME, TODO or HACK in the lines added by 15-07 to 15-10 (parent diff `69e6de9..HEAD` and fork diff `5c9481ef..cedc5c97`).

Info: in both pairs the `decode` kind is the largest part of the `store_write` region (460 of 773 samples in the first pair, 327 of 524 in the second). The sampler counts every `ZSTD_`, `HUF_` or `FSE_` leaf as `decode` (`crates/slicecache-measure/src/sample.rs:94-96`), encode included, and puts a frame in `store_write` when a `BlobWriter` frame is above it (`sample.rs:66`). The `BlobWriter` of the server is `crates/slicecache-store-slicefs/src/lib.rs:449`, whose `write` and `push_chunk` call SliceFS `store.put`; so these samples are zstd compression inside the SliceFS put, not slicecache code. slicecache only chooses the level (`zstd_level`, `lib.rs:138-141`). The rules of the next round should say whether that level is in scope.

### Human Verification Required

None as a status item. Carried from the previous report: the 15-REVIEW fixes WR-05, IN-04 and IN-06 in `cmake-front.sh` still need one real ccache-helper run to confirm (not on the RUST-02 path).

### Gaps Summary

One gap remains: RUST-02 (SC3). Round 1 fixed the cause it was planned for: the server no longer gives each rustc 32 tokens (J 2.68, 3.14 CPU-s per wall-s). But the fix gives each rustc of the server one job, and that costs wall time: G wall rest +8.08% (limit +5%), raw +14.5%, edit loop +32.3%. The client times show 365.4 idle slot-seconds in the cold arm, so cargo's own tokens are the way back. Cache write (2.13%) also fails condition 2, but its estimate comes from a short sample (1,235 busy samples) and the stage is the SliceFS store write, which the owner optimizes upstream.

Next round, in this order: (1) design (a): pass cargo's jobserver descriptors from the client to the server over the Unix socket (SCM_RIGHTS), so each rustc of the server uses cargo's own pool, with the one-job pool as the fallback when there are none (the fifo path stays); (2) rebuild into profile-15c with a new bin.env, rows to slicefs-15c*.jsonl; (3) rules before the pair: a longer server sample (the whole cold arm or at least 4,000 busy samples), cache write named as the SliceFS store write (upstream, owner optimizes it, no slicecache fix planned), and the wall condition with the ab/ba stop rule (up to 3 pairs); (4) the new pair(s) and the edit loop; (5) the report.

The branch now carries the one-job fix, which costs wall time. It must not be released as is.

No item is deferred: phases 16 and 17 do not cover the Rust jobserver or RUST-02. The dep-info run stays reported only (RUST-03).

---

_Verified: 2026-12-31T15:16:39Z_
_Verifier: Claude (gsd-verifier)_
