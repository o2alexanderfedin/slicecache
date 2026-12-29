---
phase: 13-local-direct-mode
verified: 2026-12-29T18:01:11Z
status: passed
score: 5/5 must-haves verified
covered_files:
  - .planning/phases/13-local-direct-mode/13-01-PLAN.md
  - .planning/phases/13-local-direct-mode/13-01-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-02-PLAN.md
  - .planning/phases/13-local-direct-mode/13-02-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-03-PLAN.md
  - .planning/phases/13-local-direct-mode/13-03-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-04-PLAN.md
  - .planning/phases/13-local-direct-mode/13-04-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-05-PLAN.md
  - .planning/phases/13-local-direct-mode/13-05-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-06-PLAN.md
  - .planning/phases/13-local-direct-mode/13-06-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-07-PLAN.md
  - .planning/phases/13-local-direct-mode/13-07-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-08-PLAN.md
  - .planning/phases/13-local-direct-mode/13-08-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-09-PLAN.md
  - .planning/phases/13-local-direct-mode/13-09-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-10-PLAN.md
  - .planning/phases/13-local-direct-mode/13-10-SUMMARY.md
  - .planning/phases/13-local-direct-mode/13-11-PLAN.md
  - .planning/phases/13-local-direct-mode/13-11-SUMMARY.md
  - Cargo.lock
  - crates/slicecache-api/src/lib.rs
  - crates/slicecache-core/src/engine.rs
  - crates/slicecache-core/tests/engine.rs
  - crates/slicecache-sccache/Cargo.toml
  - crates/slicecache-sccache/src/lib.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/direct.rs
  - crates/slicecache/tests/direct_change.rs
  - crates/slicecache/tests/direct_depfile.rs
  - crates/slicecache/tests/direct_key.rs
  - crates/slicecache/tests/direct_probe.rs
  - crates/slicecache/tests/direct_rules.rs
  - crates/slicecache/tests/direct_shadow.rs
  - crates/slicecache/tests/direct_text.rs
  - crates/slicecache/tests/direct_verify.rs
  - crates/slicecache/tests/peers.rs
  - crates/slicecache/tests/stats.rs
  - docs/cpp.md
  - docs/setup.md
  - third_party/sccache/src/cache/cache_io.rs
  - third_party/sccache/src/cache/disk.rs
  - third_party/sccache/src/cache/multilevel.rs
  - third_party/sccache/src/cache/readonly.rs
  - third_party/sccache/src/cache/storage.rs
  - third_party/sccache/src/cache/utils.rs
  - third_party/sccache/src/compiler/c.rs
  - third_party/sccache/src/compiler/clang.rs
  - third_party/sccache/src/compiler/compiler.rs
  - third_party/sccache/src/compiler/direct_rules.rs
  - third_party/sccache/src/compiler/gcc.rs
  - third_party/sccache/src/compiler/mod.rs
  - third_party/sccache/src/compiler/preprocessor_cache.rs
  - third_party/sccache/src/compiler/search_list.rs
  - third_party/sccache/src/config.rs
  - third_party/sccache/src/lib.rs
  - third_party/sccache/src/server.rs
  - third_party/sccache/src/test/mock_storage.rs
  - third_party/sccache/src/util.rs
covered_digest: "v4:sha256:a74905fac5c177803acc4766550c196dfb473b4e7d94210502d82635418989e2"
behavior_unverified: 0
overrides_applied: 0
---

# Phase 13: Local Direct Mode Verification Report

**Phase goal:** On the same machine, a C/C++ hit skips the preprocessor, as in stock sccache and ccache. No direct hit gives a wrong object, and a verify mode shows any mismatch.
**Verified:** 2026-12-29T18:01:11Z
**Status:** passed
**Re-verification:** No (initial verification)
**Tree:** slicecache `cc7d10b` (branch `feature/phase-13-local-direct-mode`, equal to `origin`), fork pointer `12e0392d` (on `origin/slicecache-linked`)

## How it was checked

All tests below were run by the verifier on macOS (Apple clang), with `RUSTC_WRAPPER=` (empty), `CARGO_BUILD_JOBS=4`, `nice -n 15`, a private `CARGO_TARGET_DIR`, and `--test-threads=4`. No timed build was run. Port 4226 was not used: each test server listens on a Unix socket in its own sandbox, with its own HOME, XDG folders, store and config. After the runs, the working tree and the fork tree are clean, and no test server is left running.

| Run | Result |
|-----|--------|
| `cargo test -p slicecache --no-fail-fast --test direct --test direct_key --test direct_depfile --test direct_rules --test direct_text --test direct_shadow --test direct_probe --test direct_verify --test direct_change --test cpp --test stats --test help --test config` | exit 0. 13 suites, 115 passed, 0 failed, 0 ignored: direct 2, direct_change 2, direct_depfile 8, direct_key 5, direct_probe 15, direct_rules 8, direct_shadow 18, direct_text 6, direct_verify 5, cpp 28, stats 4, help 1, config 13 |
| The tests with a skip guard again, with `--nocapture` (`make_finds…`, `a_project_root…`, `ninja_finds…`, `embed_is_never_a_direct_hit`, `a_cmake_pch_build…`, `pch_and_module_flags…`, `a_compiler_override…`, `a_dependency_file_of_the_environment…`) | all pass. `make`, `ninja`, `cmake` and `#embed` ran: no `skipped` line. One expected exception: `a_dependency_file_of_the_environment_is_written_by_each_compile` printed "cc does not read DEPENDENCIES_OUTPUT: nothing to check" (Apple clang); its check runs only with GCC |
| `cargo test -p slicecache-sccache --lib` (the storage adapter) | 21 passed |
| `cargo test -p slicecache --test peers -- direct_entries_stay_local` and `--lib the_direct_namespace` | 1 + 2 passed |
| Fork: `cargo test --no-default-features --lib` in `third_party/sccache` | 815 passed, 0 failed |

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | With the switch on, a second compile of an unchanged C/C++ file is a hit with no preprocessor run. The switch is off by default. A fault in the direct get or put is a miss and never fails the build | VERIFIED | `direct.rs::a_second_compile_is_a_direct_hit_with_no_preprocessor_run`: a counting compiler shows 1 `-E` run for 2 compiles, and the object equals a plain compile. `without_the_switch_no_direct_entry_is_written`: 0 direct puts and 0 direct hits. Default `false`: `config.rs` (`switch(DIRECT_MODE, …)`, unit test `config_direct_mode_is_off_with_no_setting…`), `docs/setup.md` row, `help.rs` passes. Get fault: fork `c.rs` maps `Err` of `get_preprocessor_cache_entry` to `DirectOutcome::Fault` and goes on to the preprocessor; tests `a_fault_in_the_direct_get_is_a_miss`, `a_direct_key_that_cannot_be_made_is_a_fault`, `a_text_that_direct_mode_cannot_read_is_no_failure`, `a_direct_hit_that_cannot_write_its_outputs_compiles` (fork), `a_body_fault_of_the_direct_get_is_an_error_and_a_long_entry_is_a_miss` (adapter). Put fault: the fork only logs an `Err` of `put_preprocessor_cache_entry` (`c.rs` near line 1137); the adapter's put does no store I/O, and a failed writer put is only counted (`write_direct_entries`); tests `a_failed_removal_is_counted_and_the_entry_stays_hidden`, `the_put_of_a_result_does_not_wait_for_the_direct_put` |
| 2 | An entry made in one folder is a direct hit in another folder on the same machine. After the hit, the `.d` names the headers of the current folder and the correct target, also with a changed `-MT`; `ninja -n` and `make -q` report no work | VERIFIED | `direct_depfile.rs`: `make_finds_no_work_after_a_direct_hit_in_another_folder` (`make -q` exits 0, and finds work after a header is touched), `ninja_finds_no_work_after_a_direct_hit_in_another_folder` (2 direct hits in folder two, `ninja -n` says "no work to do", `ninja -t deps` names only folder two's headers), `the_depfile_names_this_target_after_a_direct_hit` (`-o`, changed `-MT custom.o`, `-MQ q$x.o` quoted as `q$$x.o`), `an_implicit_depfile_is_written_on_a_direct_hit`, `the_depfile_is_written_before_the_object`, `a_result_without_a_depfile_is_a_miss_not_a_failed_build`, `a_project_root_without_git_shares_direct_entries`, `a_header_under_an_extra_root_stays_right_in_another_folder`. Also `direct_shadow.rs::direct_hits_in_another_folder_still_work` and `direct_probe.rs::a_probe_entry_is_shared_and_rechecked_in_another_folder`. All ran (no skip) |
| 3 | Tests show no wrong hit when a new header shadows an old one, when a file uses `#embed` or `__has_include`, when a PCH flag changes, and when `__TIME__` or `__DATE__` is used | VERIFIED | Shadowing: `direct_shadow.rs`, 18 tests (an earlier `-I` folder, beside the source, a missing `-I` folder, an earlier `-isystem`, a user header over a system header, a forced include, a second includer, a computed include, a built-in folder that was missing, clones). `#embed`/`__has_embed`/`.incbin`: `direct_text.rs::embed_is_never_a_direct_hit` (ran with Apple clang's `#embed`), `incbin_is_never_a_direct_hit`. `__has_include`: `direct_probe.rs`, 15 tests (a probe that appears or goes, a system-header probe, `__has_include_next`, aliases, pasting, macro bodies, arguments), plus `direct_text.rs::a_non_literal_has_include_is_never_direct`. PCH: `direct_rules.rs::pch_and_module_flags_are_never_direct`, `a_cmake_pch_build_gets_no_direct_hit` (ran with cmake and ninja), `implicit_pch_beside_an_include_is_never_direct`. Time macros: `direct_text.rs::time_macros_are_never_direct_hits` (all three names), `direct_rules.rs::a_time_macro_in_a_define_is_never_direct`. How the tests prove it (helpers in `tests/common/cpp.rs`, read): the shadow and probe tests use `shadow_case` (`hit_twice` asserts a direct hit first, then after the change `is_a_right_miss` asserts no new direct hit, a `direct_misses_changed` count, and an object equal to a plain compile without the cache). The rule tests use `positive_control` (a direct hit of `src/ok.c` in the same tree) and `never_direct` (two trigger compiles with no new direct hit, waiting on the ordered writer between them, and two refusals counted under the rule); some of them also compare the object with a plain compile (`same_as_plain` in `direct_text.rs`) |
| 4 | With verify mode on, slicecache preprocesses direct hits, compares the result key, and reports and counts every mismatch | VERIFIED | The roadmap text says "a sample"; D-02 (owner decision) says every hit, and the code does that: in fork `c.rs`, every found entry with `verify` on becomes `VerifyAgainst`, with no sampling. The compile uses the preprocessed key, a mismatch calls `remove_preprocessor_cache_entry` and records `VerifyMismatch`, and a warning names the source, both keys and a likely reason. `direct_verify.rs`: `verify_mode_counts_each_hit` (3 preprocessor runs for 3 compiles, 2 checks), `verify_mode_catches_a_wrong_entry` (mismatch counted in both stats, right object, warning in the log, the new entry verified on the next compile), `a_killed_preprocessor_is_a_failed_check_not_a_mismatch`, `a_verified_compile_that_fails_counts_the_same_in_both_stats`, `verify_without_direct_mode_does_nothing` |
| 5 | The fork's file digest memo is an owned value that the composition root injects. No static holds it | VERIFIED | No `FILE_DIGESTS`, `LazyLock` or `static` memo in `preprocessor_cache.rs`, `search_list.rs`, `direct_rules.rs` or `c.rs`. `sccache_main.rs` makes one `FileDigests::new(MAX_FILE_DIGESTS, Arc::new(SystemFileClock))` and one `SearchListMemo::new(MAX_SEARCH_LISTS)` and passes them in `DirectMemos` to `SccacheStorage::new`; the fork reads them through `PreprocessorCacheStorage::file_digests` and `search_lists`. Tests (all run): fork `two_memos_share_nothing`, `the_clock_is_read_before_the_file`, `the_memo_is_cleared_at_its_bound`; adapter `the_storage_gives_the_injected_digest_memo`, `the_storage_gives_the_injected_search_list_memo` |

**Score:** 5/5 truths verified (0 present but behavior not checked)

The plan-level truths of all 11 PLAN files (`must_haves.truths`) were read and mapped to the tests above or to named fork tests that ran in the 815: for example `a_direct_key_of_fixed_inputs_does_not_change` (golden key), `an_entry_from_a_copy_of_the_tree_has_the_same_bytes` (no timestamps), `the_direct_env_covers_the_normal_env`, `each_refused_compile_skips_the_read_and_the_write` (one decision function), `the_sum_of_server_stats_adds_every_count` (WR-03), `an_include_that_is_not_a_file_does_not_match` and `an_entry_over_the_bounds_is_not_read` (WR-07), `verify_counts_a_failed_preprocessor_as_failed` (WR-01). No plan declares `prohibitions` or `<human-check>` blocks.

### Required Artifacts

`verify.artifacts` over the 11 plans: 26 of 28 pass. The two that do not are errors in the plans' patterns, not gaps:

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `third_party/sccache/src/compiler/preprocessor_cache.rs` (13-04) | `const FORMAT_VERSION: u8 = 3;` | VERIFIED (superseded) | Later plans and the review raised it on purpose: it is `6` now (13-08 to 4, WR-04/WR-05 to 6). The golden key test passes |
| `third_party/sccache/src/compiler/direct_rules.rs` (13-06) | contains `NotAllowed` | VERIFIED (pattern in another file) | The 13-06 plan's own action puts `DirectOutcome::NotAllowed` in `src/cache/storage.rs:49`, where it is. `direct_rules.rs` holds the decision value and the allow list |

All other artifacts exist, have content, and are used (`direct_rules`, `search_list`, `FileDigests`, `SearchListMemo` and `DirectCounters` are each called from the compile path or the composition root).

### Key Link Verification

`verify.key-links`: 22 of 22 links verified over the 11 plans (storage methods to the fork's `PreprocessorCacheStorage`, `sccache_main::storage` to `SccacheStorage::new` with the memos, `daemon::engine` to `LocalDirect`, the counters to `slicecache stats`, the verify branch to `remove_preprocessor_cache_entry`).

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| `slicecache stats` direct lines | `direct_hits`, `direct_misses_*`, `verify_*`, `direct_remove_failed` | `DirectCounters::record` from the fork's `record_direct` on each compile | yes: the integration tests read changed counts after real compiles (`the_stats_count_each_direct_outcome`, `verify_mode_catches_a_wrong_entry`) | FLOWING |
| `sccache --show-stats` direct lines | the same counts | `PreprocessorCacheStorage::direct_stats` | yes: `a_verified_compile_that_fails_counts_the_same_in_both_stats` | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Second compile skips the preprocessor | `--test direct a_second_compile…` (in the suite run) | ok | PASS |
| `make -q` and `ninja -n` after a hit in folder two | `--test direct_depfile -- --nocapture make_finds… ninja_finds…` | ok, no skip line | PASS |
| `#embed` is never a direct hit | `--test direct_text -- --nocapture embed_is_never_a_direct_hit` | ok, no skip line | PASS |
| Direct entries are not asked of or offered to peers (D-23) | `--test peers -- direct_entries_stay_local` | ok | PASS |

### Probe Execution

Not applicable: no plan declares a probe script, and the phase has no `scripts/*/tests/probe-*.sh`.

### Requirements Coverage

| Requirement | Source plan | Status | Evidence |
|-------------|-------------|--------|----------|
| DIR-01 (direct storage in its own namespace; detached put; every fault a miss) | 13-01, 13-02, 13-03 | SATISFIED | Truth 1; `DIRECT_NAMESPACE = "sccache-direct"`; pending map and ordered writer (adapter tests `a_direct_entry_waits_for_its_result`, `a_refused_result_drops_its_direct_entry`, `direct_puts_keep_their_order`) |
| DIR-03 (`.d` after a direct hit) | 13-02 | SATISFIED | Truth 2 |
| DIR-04 (no wrong hit: shadowing, `#embed`, `__has_include`, PCH, time macros; a test each) | 13-04, 13-06, 13-07, 13-08, 13-09, 13-11 | SATISFIED | Truth 3 |
| DIR-05 (verify mode) | 13-10 | SATISFIED | Truth 4 (every hit, per D-02, which is more than "a sample") |
| DIR-06 (entries work in another folder) | 13-02 | SATISFIED | Truth 2 |
| DIR-07 (digest memo owned and injected) | 13-05 | SATISFIED | Truth 5 |

No orphaned requirement: REQUIREMENTS.md maps exactly DIR-01 and DIR-03 to DIR-07 to phase 13, and each appears in a plan. DIR-02 and DIR-08 are phase 16.

### Code review and deferred items

- `13-REVIEW.md`: `fix_status: all_fixed`. Each of the 14 slicecache commits and 9 fork commits that the fix table names is an ancestor of `HEAD` or of the fork pointer, and the fork pointer `12e0392d` is on `origin/slicecache-linked`. The red-first tests that the table names ran and passed (CR-01: `direct_change.rs`, 2 tests; WR-01, WR-03, WR-05, WR-07, IN-02 to IN-04: fork and adapter tests above; WR-02: `a_verified_compile_that_fails_counts_the_same_in_both_stats`; WR-04: `a_new_header_in_a_builtin_folder_that_was_missing_is_a_miss`; WR-06: `a_full_queue_keeps_the_removal`, `a_failed_removal_is_counted_and_the_entry_stays_hidden`).
- `deferred-items.md`: all five items have the status "fixed", each with a named test that ran and passed here (`a_relative_include_outside_the_project_is_not_shared_between_clones`, the four macro-alias and pasting tests in `direct_probe.rs`, `a_new_header_beside_a_second_includer_of_a_computed_include_is_a_miss`, `a_raw_string_line_like_an_include_stays_in_the_key`, the three macro-body probe tests and `a_tbb_like_probe_in_a_macro_body_is_direct_and_rechecked`; the 13-09 item names `a_probe_in_a_macro_body_is_never_direct`, which is now `a_quoted_probe_in_a_macro_body_is_never_direct` after the owner's narrower rule of fork `3b198261` (an angle probe in a macro body is now recorded and checked, a quoted one is still refused), `the_sum_of_server_stats_adds_every_count`). No wrong-hit case is left open there.

### Anti-Patterns Found

Only the lines that this phase added were scanned: the slicecache diff from the `develop` merge-base `580994f` (24 files, +4752) and the fork diff from the old pointer `864067b9` to `12e0392d` (19 files, +8627). No `TBD`, `FIXME`, `XXX`, `TODO`, `HACK` or `PLACEHOLDER`, and no `todo!`, `unimplemented!` or "not yet implemented". Older upstream sccache markers were not counted.

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| `third_party/sccache/src/compiler/linked.rs` | 401 | `static KNOWN: LazyLock<Mutex<HashMap…>>` | Info | Not the file digest memo and not added by this phase; criterion 5 is about the digest memo only. Other statics in the fork (`rust.rs` `REMEMBERED_DEP_INFO`) are outside C/C++ direct mode |

### Notes (information, not gaps)

1. **"A sample" against "every hit".** The roadmap criterion 4 and DIR-05 say "a sample of direct hits". The owner's D-02 replaced that with "every hit", and the code checks every found entry. That meets the criterion. The roadmap and REQUIREMENTS.md text could be brought in line with D-02.
2. **A lost removal and a server restart.** `docs/cpp.md` says that if the store does not take a removal (a tombstone), the wrong entry can be found again after a server restart. This needs two faults at the same time: verify mode found a gap in the entry model, and the store failed a put. It is counted (`direct removals lost`) and logged. With verify mode on, the entry is checked again after the restart. With verify off, the same gap in the model would give a wrong hit whether or not a removal was lost. So this adds no new wrong-hit path, and phase 16 requires zero mismatches before direct mode goes on by default. Not a gap.
3. **Issue #155 (`.incbin` in normal mode).** A changed `.incbin` file gives a stale object with direct mode off. This bug existed before the phase. `13-CONTEXT.md` defers it, and it is tracked as open issue #155. Direct mode refuses `.incbin` (rule `incbin`, test `incbin_is_never_a_direct_hit`). Out of scope for this phase.
4. **Linux evidence not re-run here.** `13-REVIEW.md` reports the same suites green on Linux (GCC 13.3, `alexs-ci/rust:latest`), including the libstdc++ `c++config.h` probe case and the GCC `DEPENDENCIES_OUTPUT` check. The verifier ran macOS only. The roadmap criteria are verified on macOS, so this is noted, not a gap.
5. **Known limits that cost hits, not correctness:** a multi-arch compile writes no entry; a compile whose `-E -v` run fails writes no entry; two folders can overwrite each other's entry (deferred to phase 16 in CONTEXT).

### Human Verification Required

None.

### Gaps Summary

No gaps. All five roadmap criteria and the six requirements are met in the code. The verifier's own runs exercised each one: 115 integration tests, 21 adapter tests, 3 peer and daemon tests, and 815 fork tests, all passing on macOS. All 12 review findings and all 5 deferred items are fixed, and each has a test that passed in this run.

---

_Verified: 2026-12-29_
_Verifier: Claude (gsd-verifier)_
