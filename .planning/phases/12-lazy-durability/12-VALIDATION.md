---
phase: "12"
slug: "lazy-durability"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: draft
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-26"
---

# Phase 12 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` with `tokio::test`; in-memory parts `MemStore`, `MemIndex`, `MemPendingLog` (plan 12-04), `MemTimings` (Phase 11) and `VirtualClock`; integration tests start the real binaries (`CARGO_BIN_EXE_slicecache`, `CARGO_BIN_EXE_sccache`); Python 3 standard library for the two measure scripts |
| **Config file** | none beyond `Cargo.toml` |
| **Quick run command** | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo test -p slicecache-core` |
| **Full suite command** | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo test --workspace` |
| **Estimated runtime** | quick: about 1 min after an incremental build; full: several minutes (the sccache, cpp and ccache tests run real cargo, CMake and ccache builds) |

Build limits: at most `-j 4` (`CARGO_BUILD_JOBS=4`) under `nice -n 15`; no cargo build or test between 00:00 and 06:00 local time.

---

## Sampling Rate

- **After every task commit:** run the `<automated>` commands of that task (crate-scoped; the quick command for core tasks)
- **After every plan wave:** `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo test -p slicecache-core -p slicecache-store-slicefs -p slicecache`
- **Final gate (slow, once, plan 12-07 Task 3; also `cargo test -p slicecache --test sccache` in the verification of plan 12-05):** the full suite and `cargo clippy --workspace --all-targets -- -D warnings` are green, and docs/measurements/durability.md has the `Linux default:` line (plan 12-02) and the `Lazy put sync median us:` line (plan 12-07)
- **Max feedback latency:** about 60 s (the quick command after an incremental Rust build)

---

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 12-01-01 | 01 | 1 | DUR-01, DUR-02 | T-12-01 | Bytes of a pending entry go through `open_checked` (full read, BLAKE3 per chunk); the test compares whole bodies | unit + integration (real daemon, SIGTERM) | `cargo test -p slicecache-core` and `cargo test -p slicecache --test durability` | ❌ created by the task (`crates/slicecache/tests/durability.rs`) | ⬜ pending |
| 12-01-02 | 01 | 1 | DUR-01 | T-12-02, T-12-03 | A slot leaves the map only after its index write or as a counted loss; back-pressure at 4 x `sync_max_pending` | unit (virtual clock) | `cargo test -p slicecache-core --lib commit::` | ✅ (`commit.rs` tests module) | ⬜ pending |
| 12-02-01 | 02 | 2 | DUR-04 | T-12-04 | The script writes and removes only four fixed names in the folder it gets; the automated check times nothing | script check | `python3 -I -m py_compile scripts/measure/fsync-bench.py` and `python3 -I scripts/measure/fsync-bench.py --self-check` | ❌ created by the task | ⬜ pending |
| 12-02-02 | 02 | 2 | DUR-04 | T-12-05 | The `Linux default:` line follows the 10 ms rule from the recorded median; load and process count are recorded; no cargo build runs | gated measurement + doc check | the Python check of the task on `docs/measurements/durability.md` | ❌ created by the task | ⬜ pending |
| 12-03-01 | 03 | 3 | DUR-01 | T-12-01 | A bad pending blob is a miss and the get changes neither map nor index; a lazy put record has sync 0 | unit (engine, timings) | `cargo test -p slicecache-core --test engine lazy` and `cargo test -p slicecache-core --test timings` | ✅ | ⬜ pending |
| 12-03-02 | 03 | 3 | DUR-02 | T-12-06 | A put that races the stop is committed or refused, never acknowledged and dropped | unit | `cargo test -p slicecache-core --lib commit::` | ✅ | ⬜ pending |
| 12-03-03 | 03 | 3 | DUR-02, DUR-03 | T-12-07, T-12-08 | Stop, drop and collection commit pending puts; the drop skips while the thread panics; fault reopens are counted ([Fault reopens]) | unit (engine) + store regression | `cargo test -p slicecache-core`, `cargo test -p slicecache-store-slicefs --test engine --test reopen`, `cargo test -p slicecache --test durability` | ✅ | ⬜ pending |
| 12-04-01 | 04 | 4 | DUR-03 | T-12-09, T-12-10, T-12-11 | Bounded, strict parse of `pending.log`; mode 0600; a symbolic link is refused | unit (tempfile) | `cargo test -p slicecache --lib pending_log` and `cargo test -p slicecache-core --lib pending_log` | ❌ created by the task (`crates/slicecache/src/pending_log.rs`) | ⬜ pending |
| 12-04-02 | 04 | 4 | DUR-03 | T-12-12 | Record before the ack; rewrite snapshot under the log lock; lost puts counted at the start; peer copies not counted | unit + integration (stats) | `cargo test -p slicecache-core -p slicecache-store-slicefs` and `cargo test -p slicecache --test stats --test durability --test daemon` | ✅ | ⬜ pending |
| 12-05-01 | 05 | 5 | DUR-02 | T-12-13 | The real sccache server commits lazy puts at `--stop-server` and at its idle end (1 h interval, so only the end drain can commit) | integration (real sccache server, cargo builds) | `cargo test -p slicecache --test sccache lazy_puts_survive` | ✅ | ⬜ pending |
| 12-05-02 | 05 | 5 | DUR-02 | T-12-14 | Each harness pins immediate; a lazy test sets lazy later and wins | integration | `cargo test -p slicecache --test durability --test daemon --test stats --test config` | ✅ | ⬜ pending |
| 12-06-01 | 06 | 6 | DUR-03, DUR-01 | T-12-15 | A cut or changed pack gives Missing or Damaged, never Ok; a read works before the sync | integration (SliceFS store on disk) | `cargo test -p slicecache-store-slicefs --test store` | ✅ | ⬜ pending |
| 12-06-02 | 06 | 6 | DUR-03 | T-12-15, T-12-16 | Real SIGKILL: an acknowledged value of the key or a miss; overwritten key gives A, B or a miss ([Overwritten key]); `lost_puts` within the documented range | integration (real daemon, kill -9) | `cargo test -p slicecache --test durability` | ✅ (created by 12-01-01) | ⬜ pending |
| 12-06-03 | 06 | 6 | DUR-03 | T-12-16 | The docs state the rule per event and the lower-bound note | doc check | `grep -c "SIGKILL" docs/durability.md` | ❌ created by the task | ⬜ pending |
| 12-07-01 | 07 | 7 | DUR-04 | T-12-17 | The Linux default in code equals the measured line (test reads the doc) | unit + config integration | `cargo test -p slicecache --lib config` and `cargo test -p slicecache --test config` | ✅ | ⬜ pending |
| 12-07-02 | 07 | 7 | DUR-01 | T-12-18 | Criterion 2: lazy put sync median below 1 ms and below immediate; lazy miss wall median lower than immediate by at least half of the immediate put sync | gated measurement + doc check | the Python check of the task on `docs/measurements/durability.md` | ❌ created by the task | ⬜ pending |
| 12-07-03 | 07 | 7 | DUR-04, DUR-01 | T-12-17 | Final gate (slow, once): the whole suite and clippy pass with the per-OS default | full suite | `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` | ✅ | ⬜ pending |

All cargo commands above run as `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo ...`.

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

Existing infrastructure covers all phase requirements. No separate Wave 0 plan: each new test file or test helper is created test-first by the task that needs it:

- [x] `crates/slicecache/tests/durability.rs` — created by 12-01-01 (real-daemon lazy tests), extended by 12-06-02 (SIGKILL tests)
- [x] `MemIndex::{hold_commits, commit_started, release_commits}` — created by 12-01-02
- [x] `MemPendingLog` and the `PendingLog` trait — created by 12-04-01
- [x] `Stats.lost_puts`, `Stats.pending_puts` — created by 12-04-02 (tests/stats.rs updated there)
- [x] `SLICECACHE_DURABILITY=immediate` in each test harness — 12-05-02

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Linux and macOS sync times | DUR-04 | Needs the OrbStack VM `slicecache-a`, daytime, a pass of `measure_gate`, and no cargo build of this phase at the same time ([Measurement load]); it runs once and is not repeated without the owner | Plan 12-02 Task 2: `bash -c 'source scripts/measure/lib.sh && measure_gate 2 --no-wait'`, then `orb -m slicecache-a sh -c 'python3 -I "$0" "$HOME/fsync-bench" 40' "$PWD/scripts/measure/fsync-bench.py"`; the same on the Mac with `measure_gate 1 --no-wait` |
| No sync wait in the stage records and the wall time of a miss (roadmap criterion 2) | DUR-01 | Needs daytime and a pass of `measure_gate`; it runs once | Plan 12-07 Task 2: `cargo build -p slicecache --bins`, `sleep 300`, then `bash -c 'source scripts/measure/lib.sh && measure_gate 3 --no-wait' && python3 -I scripts/measure/lazy-miss.py` |

Both rows have an automated check of their recorded result (the Python checks of 12-02-02 and 12-07-02); only the run itself is gated.

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references (each is created by its own task, test-first)
- [x] No watch-mode flags
- [ ] Feedback latency < 12s — not met: a Rust test run after an edit takes about 1 min; the quick command is the fastest sampler
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
