---
phase: 12-lazy-durability
verified: 2026-12-28T20:30:00Z
status: passed
score: 9/9 must-haves verified
covered_files: [".planning/phases/12-lazy-durability/12-01-PLAN.md", ".planning/phases/12-lazy-durability/12-01-SUMMARY.md", ".planning/phases/12-lazy-durability/12-02-PLAN.md", ".planning/phases/12-lazy-durability/12-02-SUMMARY.md", ".planning/phases/12-lazy-durability/12-03-PLAN.md", ".planning/phases/12-lazy-durability/12-03-SUMMARY.md", ".planning/phases/12-lazy-durability/12-04-PLAN.md", ".planning/phases/12-lazy-durability/12-04-SUMMARY.md", ".planning/phases/12-lazy-durability/12-05-PLAN.md", ".planning/phases/12-lazy-durability/12-05-SUMMARY.md", ".planning/phases/12-lazy-durability/12-06-PLAN.md", ".planning/phases/12-lazy-durability/12-06-SUMMARY.md", ".planning/phases/12-lazy-durability/12-07-PLAN.md", ".planning/phases/12-lazy-durability/12-07-SUMMARY.md", "README.md", "crates/slicecache-api/src/lib.rs", "crates/slicecache-core/src/commit.rs", "crates/slicecache-core/src/engine.rs", "crates/slicecache-core/src/evict.rs", "crates/slicecache-core/src/fetch.rs", "crates/slicecache-core/src/lib.rs", "crates/slicecache-core/src/mem.rs", "crates/slicecache-core/tests/engine.rs", "crates/slicecache-core/tests/timings.rs", "crates/slicecache-store-slicefs/src/folder.rs", "crates/slicecache-store-slicefs/src/lib.rs", "crates/slicecache-store-slicefs/tests/engine.rs", "crates/slicecache-store-slicefs/tests/reopen.rs", "crates/slicecache-store-slicefs/tests/store.rs", "crates/slicecache/src/compiler_version.rs", "crates/slicecache/src/config.rs", "crates/slicecache/src/cpp_paths.rs", "crates/slicecache/src/daemon.rs", "crates/slicecache/src/late_cache.rs", "crates/slicecache/src/lib.rs", "crates/slicecache/src/pending_log.rs", "crates/slicecache/src/sccache_main.rs", "crates/slicecache/src/setup.rs", "crates/slicecache/tests/ccache.rs", "crates/slicecache/tests/ccache_faults.rs", "crates/slicecache/tests/common/cpp.rs", "crates/slicecache/tests/common/mod.rs", "crates/slicecache/tests/config.rs", "crates/slicecache/tests/cpp.rs", "crates/slicecache/tests/durability.rs", "crates/slicecache/tests/help.rs", "crates/slicecache/tests/sccache.rs", "crates/slicecache/tests/setup.rs", "crates/slicecache/tests/share_target.rs", "crates/slicecache/tests/stats.rs", "crates/slicecache/tests/timings.rs", "docs/cpp.md", "docs/durability.md", "docs/measurements/durability.md", "docs/measurements/profile.md", "docs/setup.md", "scripts/measure/cmake-front.sh", "scripts/measure/fsync-bench.py", "scripts/measure/lazy-miss.py", "scripts/measure/lib.sh", "scripts/measure/rust-matrix.sh"]
covered_digest: "v4:sha256:4d2c0f1cac1d7fe79d1f29fa4ae3677eb45d83477180e7c4e43cb81fb778c751"
behavior_unverified: 0
overrides_applied: 2
overrides:
  - must_have: "The sync mode is set in the config. The default for each OS comes from measured numbers, and Linux fsync is measured before its default is set"
    reason: "Owner decision 2026-12-27 (12-CONTEXT.md, REQUIREMENTS.md DUR-04 as revised by commit a32f9f3): the default is lazy on every OS. macOS and Linux were measured, and Linux was measured (d96d4ce, 21:56) before its default was set (3a42277, 22:23). Other systems get lazy with no number of their own, because a lost put is only a miss."
    accepted_by: "owner (Alex Fedin), recorded in 12-CONTEXT.md"
    accepted_at: "2026-12-27T00:00:00Z"  # the records give the date only; the time of day is not recorded
  - must_have: "Plan 12-07: README lists the three settings with their flag, variable, file key and per-OS default"
    reason: "README stays short. docs/setup.md holds the one settings table, and tests/help.rs keeps it equal to --help of every command; README links to it (README.md:123). A second copy in README would drift."
    accepted_by: "owner (Alex Fedin), dialog answer 'Keep README short' on 2026-12-28"
    accepted_at: "2026-12-28T00:00:00Z"
gaps: []
old_gaps:
  - truth: "Plan 12-07: README lists the three settings with their flag, variable, file key and per-OS default"
    status: failed
    reason: "README has one link line only (README.md:123). The rows are in docs/setup.md (Settings) and docs/durability.md:24-28. 12-07-SUMMARY lists this as deviation 2 and 'To confirm' item 2, and no owner record accepts it."
    artifacts:
      - path: "README.md"
        issue: "No rows for --durability, --sync-interval-ms, --sync-max-pending"
    missing:
      - "The three rows in README, or an owner override in this file (suggested text in the Gaps Summary)"
---

# Phase 12: Lazy Durability Verification Report

**Phase Goal:** A miss and a peer hit no longer wait for the disk sync. A crash can lose an entry, but slicecache never serves wrong or partial bytes.
**Verified:** 2026-12-28T20:30:00Z, at 4acc5dd on `feature/phase-12-lazy-durability`
**Status:** passed (all roadmap success criteria hold; the 12-07 README rows are closed by an owner override of 2026-12-28)
**Re-verification:** No. This is the first verification.

## Tests run by the verifier

The task allowed the two unit test commands. I also ran some integration tests by name. They need the debug binaries, so cargo built them (`-j 4`, `nice 15`, private target folder). Each test runs in a `Sandbox` under `/tmp/slc-*`. The `common` harness puts HOME, XDG_CACHE_HOME and XDG_CONFIG_HOME inside it (`tests/common/mod.rs:63-130`), and the `Project` harness of `tests/sccache.rs` clears the environment and sets HOME in the sandbox (`tests/sccache.rs:120-125`). None of them uses TCP port 4226, and none of them touches the real store or cache folders. I did not run a timed build.

| Command | Result |
|---|---|
| `cargo test -p slicecache-core` | 132 passed, 0 failed (52 + 3 + 65 + 12 + 0) |
| `cargo test -p slicecache --lib` | 155 passed, 0 failed |
| `cargo test -p slicecache-store-slicefs --test store` | 12 passed |
| `cargo test -p slicecache --test durability --test help --test config` | 5 + 1 + 13 passed |
| `cargo test -p slicecache --test sccache lazy_puts_survive -- --test-threads=1` | 2 passed (41 s) |

## Goal Achievement

### Observable Truths

| # | Truth (source) | Status | Evidence |
|---|---|---|---|
| 1 | SC1: A put answers the compiler before the disk sync. The sync runs later in a batch. A get of the new entry before the sync ends is a hit with the correct bytes. (DUR-01) | VERIFIED | Code: `engine.rs:351-378` (lazy branch of `commit_blob`: an epoch check, then `submit_lazy`, then the log line, then the ack); `commit.rs:390-451` (`submit_lazy` puts the slot in the map and returns before any sync, unless 4 x `max_pending` puts are pending); `commit.rs:575-638` (`run_lazy`: interval or count limit, then `commit_lazy`); `commit.rs:683-737` (the batch order is sync, index `put_many`, and only then the slot removal); `engine.rs:200-232` (`find` reads the pending map before the index, and the bytes go through `open_checked` at `engine.rs:662-674`). Tests passed: `commit::tests::a_lazy_put_is_acknowledged_before_its_sync`, `a_slot_goes_only_after_the_index_write`, `lazy_sync_starts_on_the_injected_clock`, `lazy_sync_starts_at_the_pending_limit`; `tests/engine.rs:1054` `a_lazy_put_is_a_hit_before_its_sync` (the put gives `Ok` and the get gives the exact bytes while every store sync is held); `slicefs tests/store.rs:164` `a_blob_reads_before_the_sync`; real daemon `tests/durability.rs:55` (a hit before the sync, `entries` 0). |
| 2 | SC2: The Phase 11 harness shows no sync wait in the wall time of a miss. | VERIFIED | `docs/measurements/durability.md:136-162`. I computed the medians again from the raw stage records `~/slicecache-measure/lazy-miss/{immediate,lazy}/timings.jsonl` (`op` put, `outcome` stored, 40 each). The put `sync_us` median is 165872.5 for immediate and 183.0 for lazy, and the largest lazy value is 13556. These are the same as the doc and `result.json` (`rule_a`/`rule_b` true). The wall-time medians are 365.33 ms and 192.50 ms. `scripts/measure/lazy-miss.py:75-76,158-165,207-212` sets `SLICECACHE_DURABILITY` and `SLICECACHE_TIMINGS` for each mode and applies the rule that the doc states. Note: the run was at ff6b329, before the WR-01 fix (9099c66). That fix adds a `store.epoch()` read in `spawn_blocking` (`engine.rs:357`), which reads a lock and does no disk sync. At HEAD, `crates/slicecache-core/tests/timings.rs:343` `a_lazy_put_has_no_sync_stage` (passed) holds every store sync, sees the lazy put answer before any sync starts, and asserts a put record with `stages.sync == 0`. `a_lazy_put_is_a_hit_before_its_sync` (passed) shows the same through the engine. |
| 3 | SC3: After a graceful stop or a restart of the daemon, every acknowledged put is a hit. (DUR-02) | VERIFIED | `daemon.rs:197-238`: SIGTERM or SIGINT, then the front ends end, then `engine.stop()`. `engine.rs:175-182` calls `commit.stop()`. `commit.rs:486-497` and `run_lazy` close the queue, drain it, run the last batch, and return only after it ends. The sccache server path: `Drop for Engine` (`engine.rs:424-441`) calls `commit_now`. Tests passed: `tests/durability.rs:55` (real SIGTERM; after the restart all 3 entries are hits and `entries` is 3); `tests/sccache.rs:593` `lazy_puts_survive_the_end_of_the_server`; `tests/sccache.rs:602` `lazy_puts_survive_the_idle_end_of_the_server`; `tests/engine.rs:1178` `engine_stop_syncs_every_lazy_put`; `tests/engine.rs:1190` `the_drop_of_the_engine_syncs_every_lazy_put`; `commit::tests::stop_returns_after_the_last_batch_ends` and `a_put_that_races_the_stop_is_committed_or_refused`. |
| 4 | SC4: After a SIGKILL during a series of puts, each acknowledged key is a hit with the bytes of an acknowledged put of that key, or a miss. No get returns wrong or partial bytes. The daemon counts the lost entries, and the docs state the rule. (DUR-03) | VERIFIED | Real SIGKILL tests passed: `tests/durability.rs:103` `sigkill_loses_whole_puts_and_counts_them` (`misses <= lost_puts <= 12`, and 0 after a second restart); `:136` `sigkill_during_puts_never_serves_wrong_bytes` (6 writers; each acknowledged key gives its exact bytes or a miss); `:189` `sigkill_after_an_overwrite_gives_an_acknowledged_value_or_a_miss`. No partial bytes: `open_checked` reads the whole entry before the first byte (`engine.rs:662-674`), and `read_window` refuses a short read (`engine.rs:706-713`). Torn data: `slicefs tests/store.rs:175,218,228` (an unsynced put is `Missing` after a reopen; a cut pack and a changed table byte give a miss). Count: `pending_log.rs` (file part) and `lost_at_start` (`engine.rs:397-420`); the in-run losses in `finish`/`give_up` (`commit.rs:739-781`); shown in stats (`lib.rs:159,173`). The rule is in `docs/durability.md:5,53-93,95-112`. |
| 5 | SC5: The sync mode is set in the config. The default for each OS comes from measured numbers, and Linux `fsync` is measured before its default is set. (DUR-04) | PASSED (override) | Config: `config.rs:149-174` (flag, env and `[key in the file]` for `durability`, `sync_interval_ms` and `sync_max_pending`) and `config.rs:571-596` (resolve: flag or env, then file, then `DEFAULT_DURABILITY`). Default: `config.rs:29-35` sets `DurabilityMode::Lazy` for every OS. Measurement: `docs/measurements/durability.md:62-72` (Linux 11.55 ms, macOS 82.47 ms; the lines `Linux default: lazy` and `macOS default: lazy`). The test `config::tests::the_linux_default_follows_the_measurement` (passed) ties the constant to both doc lines, and `config_with_no_setting_the_mode_is_lazy_on_each_os` and the real-binary test `durability.rs:225` `with_no_setting_the_mode_is_lazy` (both passed) check the default. Order: the Linux number was committed in d96d4ce (2026-12-27 21:56) before the default was set in 3a42277 (22:23). The override is needed because the default for other systems comes from the owner decision, not from a number. |
| 6 | Goal: a peer hit no longer waits for the disk sync. | VERIFIED | `fetch.rs:117` calls `commit_blob(.., Origin::Copy)`, which goes through the same lazy branch. Tests passed: `tests/engine.rs:1127` `a_lazy_peer_copy_is_a_hit_before_its_sync` (store syncs held; the get gives the bytes and `entries` is 0) and `:1031` `a_lazy_engine_serves_its_puts_and_peer_copies_before_their_sync` (0 syncs before the stop). Phase 14 covers further peer-path speed work. |
| 7 | Quick task: precedence is flag > env > file > default. | VERIFIED | `config.rs:571-596` uses `args.x.or(file.x)`, and clap fills `args` from the flag, then from `env`. Tests passed: `tests/config.rs:21` `flag_wins_over_environment_over_file_over_default` (real binary); `tests/config.rs:158` `timings_from_the_file_is_used_and_the_variable_and_the_flag_win`; unit tests `config_the_durability_flag_wins_over_the_file` and `config_the_sync_numbers_of_the_file_reach_lazy_mode`. For the settings with no flag, the variable wins over the file (`config.rs:269-271`, the help header). |
| 8 | Quick task: `--help` and the config file show every setting. | VERIFIED | `tests/help.rs:110` (passed) parses the Settings table of `docs/setup.md`. For `--help` and for each of the six subcommands, it checks that each row has its flag, variable, `[key in the file: ..]` and `[default: ..]`, and that each `SLICECACHE_*` name in a help is in the table. Unit tests `each_setting_has_a_key_in_the_file_or_a_reason` and `each_setting_is_passed_to_the_server_of_the_helper_or_not_on_purpose` passed. The settings with no flag are in `config.rs:226-252` (`NO_FLAG`) and `settings_help` (`config.rs:268-290`). |
| 9 | Plan 12-07 truth: "README lists the three settings with their flag, variable, file key and per-OS default." | PASSED (override) | README has one link line (`README.md:123`) that names `SLICECACHE_DURABILITY` and the default `lazy`. The rows are in `docs/setup.md` (Settings) and `docs/durability.md:24-28`. Recorded as deviation 2 and "To confirm" item 2 in 12-07-SUMMARY, with no owner acceptance. The deviation looks intentional: see the override suggestion in the Gaps Summary. |

**Score:** 8/9 truths verified (1 of them by override). 0 are present but behavior-unverified. 1 failed (a doc placement of plan 12-07).

The plan must-haves of 12-01 to 12-06 are covered by truths 1 to 4 and by the named tests above. Two plan truths changed later by the owner's decisions, and I do not count them as gaps:
- 12-01: "immediate stays the default". It was scoped to that plan.
- 12-07: "any other OS is immediate". The owner changed this on 2026-12-27 (quick task, 089f08e). This is why the artifact check reports `fn default_durability` missing in `config.rs`: that function was replaced by the one constant `DEFAULT_DURABILITY`.

12-02 said "daytime". The runs were at 21:55 PST, and the owner allowed runs until 23:00 (12-02-SUMMARY:83).

### Required Artifacts

| Artifact | Expected | Status | Details |
|---|---|---|---|
| `crates/slicecache-core/src/commit.rs` | Lazy group commit, pending map, stop drain, `commit_now` | VERIFIED | `verify.artifacts` passes (12-01, 12-03); it is used by `engine.rs` |
| `crates/slicecache-core/src/engine.rs` | Pending-first `find`, lazy `commit_blob`, `lost_at_start`, `Drop` | VERIFIED | Used by the daemon and the sccache server through `daemon::engine` |
| `crates/slicecache/src/pending_log.rs` | `FilePendingLog` (0600, no symbolic link, 16 MiB limit) | VERIFIED | Built in `daemon.rs:106-109`; 14 `pending_log_*` unit tests passed |
| `crates/slicecache/src/config.rs` | Durability settings, default, help | VERIFIED | One artifact pattern (`fn default_durability`) is superseded by the owner decision (see above) |
| `docs/durability.md` | Rules per event, no wrong bytes, counters | VERIFIED | `docs/durability.md:49-112` |
| `docs/measurements/durability.md` | Per-OS sync times, the miss check | VERIFIED | The raw files in `~/slicecache-measure/{durability,lazy-miss}/` exist and match the doc |
| `scripts/measure/fsync-bench.py`, `scripts/measure/lazy-miss.py` | Measurement scripts | VERIFIED | Both exist, and the documented runs used them |

`verify.artifacts` gives 21/22 passed in total (12-07: the one superseded pattern). `verify.key-links` gives 16/16 verified.

### Key Link Verification

| From | To | Via | Status |
|---|---|---|---|
| `Engine::find` | `GroupCommit::pending_entry` | It reads the pending map before the index (`engine.rs:201`) | WIRED |
| `Engine::commit_blob` | `GroupCommit::submit_lazy` + `PendingLog::append` | The lazy branch (`engine.rs:351-378`) | WIRED |
| `fetch.rs` peer copy | `commit_blob(Origin::Copy)` | `fetch.rs:117` | WIRED |
| `daemon::serve` | `Engine::stop` -> `GroupCommit::stop` | After the front ends end (`daemon.rs:237`) | WIRED |
| sccache server exit | `Drop for Engine` -> `commit_now` | The fork drops the runtime before `exit()` (12-05-SUMMARY:50); proven by `tests/sccache.rs:593,602` | WIRED |
| Collection | `commit_pending_locked` before `begin_collect` | `commit.rs:669-681`; `tests/engine.rs:1207` passed | WIRED |
| `DEFAULT_DURABILITY` | `docs/measurements/durability.md` default lines | `config.rs:744-758` (a test) | WIRED |
| `docs/setup.md` Settings | `--help` of 7 commands | `tests/help.rs:110` | WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|---|---|---|---|---|
| `slicecache stats` `lost_puts` | `GroupCommit::lost` | `lost_at_start` (the log against the index) + `finish`/`give_up` | Yes; the SIGKILL tests read it from a real daemon | FLOWING |
| `slicecache stats` `pending_puts` | `pending_len()` | The pending map | Yes; `durability.rs:116` reads 12 | FLOWING |
| Durability mode | `Config::durability` | Flag, env, file, default | Yes; the real binary is lazy with no setting (`durability.rs:225`) | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|---|---|---|---|
| A lazy put is a hit before its sync and survives SIGTERM | `cargo test -p slicecache --test durability` | 5 passed | PASS |
| The sccache server drains at `--stop-server` and at its idle end | `cargo test -p slicecache --test sccache lazy_puts_survive` | 2 passed | PASS |
| A torn or unsynced pack is a miss | `cargo test -p slicecache-store-slicefs --test store` | 12 passed | PASS |
| `--help` coverage | `cargo test -p slicecache --test help` | 1 passed | PASS |
| SC2 medians match the raw records | Python over `timings.jsonl` | immediate 165872.5 us, lazy 183.0 us | PASS |

### Probe Execution

Step 7c: not applicable. No plan declares a `scripts/*/tests/probe-*.sh` probe. The two gated measurements (VALIDATION "Manual-Only") were run once by the executor with the owner's permission. I checked their raw output, and I did not run them again (no timed builds).

### Requirements Coverage

| Requirement | Source Plans | Status | Evidence |
|---|---|---|---|
| DUR-01 | 12-01, 12-03, 12-06, 12-07 | SATISFIED | Truths 1, 2, 6 |
| DUR-02 | 12-01, 12-03, 12-05 | SATISFIED | Truth 3 |
| DUR-03 | 12-03, 12-04, 12-06 | SATISFIED | Truth 4 |
| DUR-04 | 12-02, 12-07 | SATISFIED | Truth 5. The text of REQUIREMENTS.md:25 now says lazy on every OS (owner, 2026-12-27) |

No requirement is orphaned. REQUIREMENTS.md maps only DUR-01..04 to Phase 12, and the plans claim all four. The traceability table (REQUIREMENTS.md:83-86) still says "Pending". The milestone process updates it, not this phase.

### Code Review Fixes (12-REVIEW.md)

The review marks WR-01..WR-03 as "fixed: requires human verification". I read each fix in the code, and the tests that failed before each fix pass now. So I do not make them human items:
- WR-01: `engine.rs:351-361` refuses the put when the epoch of its blob differs from the store epoch, and `engine.rs:221-231` falls back to the older index entry. Tests: `a_lazy_put_that_is_open_across_a_reopen_is_refused` and `a_lost_pending_put_falls_back_to_the_older_index_entry` (passed).
- WR-02: `commit.rs:245-256` (`fail_waiters`) is called in `commit_batch` at a failed sync or index write, and in `run_lazy` at a failed blocking task. Tests: `a_put_that_waits_gets_the_error_of_a_failed_sync`, `..._index_write` and `a_failed_commit_now_answers_the_puts_that_wait` (passed).
- WR-03: `commit.rs:420-424` keeps `Origin::Put`. Test: `a_copy_that_replaces_a_pending_client_put_keeps_its_count` (passed).
- IN-01..IN-04: fixed; the pending-log limit tests passed.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|---|---|---|---|---|
| (47 changed files) | - | `TBD`/`FIXME`/`XXX` | none found | - |
| (added lines) | - | `TODO`/`HACK`/`todo!`/`unimplemented!` | none found | - |
| `.planning/ROADMAP.md` | 93 | SC5 still says "The default for each OS comes from measured numbers" | Info | The roadmap text is older than the owner decision; the code, DUR-04 and the docs follow the owner. An update of the line is suggested |
| `.planning/ROADMAP.md` | 98-104 | Plan checkboxes of Phase 12 are not ticked | Info | Bookkeeping for the phase-complete step |

### Human Verification Required

None.

### Gaps Summary

One gap, and it is not in the phase goal. Every roadmap success criterion of Phase 12 holds in the code:
- A lazy put and a peer copy are answered before the sync.
- A get finds a pending put with the exact, hash-checked bytes.
- The daemon and the sccache server sync every pending put before they end.
- A real SIGKILL gives only exact bytes or misses, and `lost_puts` counts the losses.
- The measurement shows a lazy miss with no sync wait (183 us against 165.9 ms put sync, and a wall-time median of 192.5 ms against 365.3 ms).
- The default is lazy, by the recorded owner decision, and a test ties it to the measurement doc.

The gap: the plan 12-07 truth "README lists the three settings with their flag, variable, file key and per-OS default" is not met. README has one link line (`README.md:123`). The settings are in the single table of `docs/setup.md`, and `tests/help.rs` checks that table against `--help`. This looks intentional. To accept it, the owner adds to the frontmatter:

```yaml
overrides:
  - must_have: "README lists the three settings with their flag, variable, file key and per-OS default"
    reason: "Settings live in the docs/setup.md table that tests/help.rs checks against --help; README stays short and links it"
    accepted_by: "owner"
    accepted_at: "<ISO timestamp>"
```

The other way to close it is to add the three rows to README.

Small follow-ups that are not gaps:
- Update ROADMAP.md:93 to the owner decision.
- The SC2 numbers are from ff6b329. A re-run of `lazy-miss.py` at HEAD would confirm them after the WR-01 epoch read. But `a_lazy_put_has_no_sync_stage` already shows at HEAD that a lazy put has no sync in its path.

---

_Verified: 2026-12-28T20:30:00Z_
_Verifier: Claude (gsd-verifier)_
