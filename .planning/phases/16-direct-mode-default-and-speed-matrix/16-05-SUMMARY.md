---
phase: 16-direct-mode-default-and-speed-matrix
plan: 05
subsystem: config
tags: [direct-mode, default, tests, release-build]
status: complete
requires: [16-04]
provides:
  - "direct mode on by default; direct_mode = false or SLICECACHE_DIRECT_MODE=false still turns it off"
  - "CppSandbox and the setup.rs Machine pin SLICECACHE_DIRECT_MODE=false; direct_mode_is_on_by_default checks the real default"
  - "release build of the switch commit: $HOME/slicecache-measure/profile-16c/target-default, named by profile-16c/bin-default.env"
affects: [16-07, 16-08, 16-09]
tech-stack:
  added: []
  patterns: ["switch(name, variable, file, default): the default of an on/off setting is a parameter"]
key-files:
  created:
    - $HOME/slicecache-measure/profile-16c/bin-default.env (outside the repo)
  modified:
    - crates/slicecache/src/config.rs
    - crates/slicecache/tests/common/cpp.rs
    - crates/slicecache/tests/direct.rs
    - crates/slicecache/tests/direct_verify.rs
    - crates/slicecache/tests/cpp.rs
    - crates/slicecache/tests/setup.rs
    - docs/setup.md
decisions:
  - "The release build of the switch commit is in $HOME/slicecache-measure/profile-16c/target-default (not profile-16): profile-16c is the root of the passing verify runs, so later plans read bin-default.env there"
  - "setup.rs Machine::command also pins SLICECACHE_DIRECT_MODE=false: its two CMake tests count the hits and misses of C/C++ compiles through servers outside CppSandbox"
  - "The store counts a direct lookup as a get and a direct entry as a put, so with direct mode on, the exact puts/misses counts of the pinned tests change by design (class a)"
metrics:
  duration: "about 50 min"
  completed: 2027-01-01
actuals:
  tokens: 3550
  tasks: 3
  commits: 6
plan_head_before: 80ef3caaa3a33574f5a953195ab675ec44d7b1de
plan_head_after: 1175b8acb8a686e1d38e4e216870d83f78205cb0
---

# Phase 16 Plan 05: direct mode on by default Summary

When no setting gives a value, the sccache server of slicecache now uses direct mode. `direct_mode = false` in the config file or `SLICECACHE_DIRECT_MODE=false` in the environment still turns it off. Verify mode stays off by default. The C/C++ tests pin direct mode off, and one test checks the real default. The release build of the switch commit is in `$HOME/slicecache-measure/profile-16c/target-default`.

## Precondition

The plan names `profile-16`. The verify runs that pass are in `profile-16c` (16-04-SUMMARY, 16-04c). `tail -n 1 $HOME/slicecache-measure/profile-16c/c-{sqlite,abseil,clang2rust}/verify-verdict.txt` printed `verify: pass` three times (mismatches 0, coverage 100% on all three).

## Tasks

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | direct mode on by default (tracer) | fd5634e | config.rs, tests/common/cpp.rs, tests/direct.rs, docs/setup.md |
| 2 | the off tests set false themselves; run with the real default; CI checks | 1175b8a | tests/direct.rs, tests/direct_verify.rs, tests/cpp.rs, tests/setup.rs |
| 3 | release build of the switch commit, bin-default.env | (outside the repo) | profile-16c/target-default, profile-16c/bin-default.env |

## Task 1

- `switch` has a fourth parameter, `default`. DIRECT_MODE passes `true` and VERIFY_DIRECT passes `false`. The SETTINGS entry of DIRECT_MODE says "on by default" and has `default: "true"`.
- Unit tests: `config_direct_mode_is_on_with_no_setting_and_the_file_can_switch_it_off`, `config_the_direct_mode_variable_wins_over_the_file` (with "false" over the default and an empty variable over a file `false`), `config_direct_mode_is_on_and_verify_direct_is_off_with_no_setting` (`""` gives (true, false); `direct_mode = false` with `verify_direct = true` gives (false, true)), and `config_the_verify_direct_variable_wins_over_the_file`.
- RED first: `direct_mode_is_on_by_default` failed before the config change (no direct put). After the change, 18 config unit tests, 3 direct tests and the help test pass.
- docs/setup.md: only the default cell changed, from `false` to `true`. It says nothing about a warm cache and gives no advice about `direct_mode = false` (the coordinator note: direct entries start cold one time after the gap round, and 0.6.0 refuses the key).

## Task 2

- `with_direct_mode_off_no_direct_entry_is_written` (renamed), `verify_without_direct_mode_does_nothing` and `direct_mode_stays_off` set `SLICECACHE_DIRECT_MODE=false` themselves. Failing-first proof: with `""` in the renamed test, it failed at direct.rs:96. With `"false"` it passes. The `""` form is not committed.

### Hits of the env_clear grep

| File | C/C++ compile? | Done |
|------|----------------|------|
| tests/daemon.rs:324 | no | nothing |
| tests/sccache.rs:138 | no (Rust) | nothing |
| tests/timings.rs:189 | no (Rust) | nothing |
| tests/common/mod.rs:192 | no (the `slicecache` binary only) | nothing |
| tests/common/cpp.rs:85 | CppSandbox::command | the pin of Task 1 |
| tests/common/cpp.rs:637 | `warm_up` starts a script with no arguments | nothing |
| tests/setup.rs:92 | yes: `cmake_uses_the_launcher_and_a_rebuild_gets_hits` and `a_guarded_cmake_project_in_two_worktrees_uses_slicecache_and_shares_the_objects` count C/C++ hits and misses through the installed sccache | `Machine::command` sets `SLICECACHE_DIRECT_MODE=false` with a comment. Each start of the server goes through it: `start_server`, `--start-server` and a compile in `sh` |

### Run with the real default

For this run, the pin in `CppSandbox::command` was set to `""` (an empty value is not set, so the server takes the real default). The line was not removed. It was then restored with `git checkout`. The 13 test files with CppSandbox ran: ccache_faults, ccache_helper, ccache, cpp_faults, cpp, direct_change, direct_depfile, direct_folder, direct_key, direct_rules, direct_text, direct_verify, direct. 11 files passed. 6 tests failed:

| Test | Failure | Class |
|------|---------|-------|
| cpp::make_finds_no_work_after_a_hit_from_another_clone | `puts is not 2` (direct entries are puts too) | (a) |
| cpp::ninja_finds_no_work_after_a_hit_from_another_clone | `puts is not 2` | (a) |
| cpp::an_extra_root_shares_a_dependency_at_another_path | `puts is not 2` | (a) |
| cpp_faults::a_slow_open_of_the_store_costs_the_compiles_at_most_the_budget_in_total | misses 6, not 3 (3 direct lookups that missed) | (a) |
| cpp_faults::a_build_that_starts_with_the_server_gets_its_hits_from_an_open_of_1_5_s | misses 3, not 0 (direct lookups; the 3 result hits are there) | (a) |
| cpp_faults::a_paused_peer_holds_a_compile_for_a_short_time | `misses is not 1` (2 direct misses added) | (a) |

Each failure stops at an exact count of store puts or misses. The store counts a direct lookup as a get and a direct entry as a put. The three clone tests stop before their depfile and object checks, so a probe ran them once more with the pin at `""`, the waits changed to "at least", and the exact puts check of the extra-root test changed to a print. The probe was not committed. All three passed: make and ninja find no work, the `ninja -t deps` paths are right, and no object names the other clone. The extra-root stats were puts 6 (3 results + 3 direct entries), direct_puts 3, hits 1. A second probe ran the three cpp_faults tests to their end in the same way (pin `""`, "at least" waits, the exact count checks changed to prints, all miss records checked). It was not committed, and both files were restored with `git checkout`. All three passed:

- `a_build_that_starts_with_the_server_gets_its_hits_from_an_open_of_1_5_s`: hits 3. The 3 misses are direct lookups (the files have no include, so there are no direct entries).
- `a_slow_open_of_the_store_costs_the_compiles_at_most_the_budget_in_total`: 6 get records (3 direct + 3 result). Total wait 3.0 s (3.001 s, then 30 to 41 µs each), under the 4 s limit, and only one get waited. The budget is shared, so direct mode does not add a second wait. The compiles took 4.3 s (limit 30 s).
- `a_paused_peer_holds_a_compile_for_a_short_time`: 3 miss records, held 0.3 ms, 0.2 ms and 0.25 s, each under FIND_WAIT + 4 s. The compile took 0.63 s.

No class (b) fault: no wrong object, no failed or hung build, no crash, and no time or budget check failed.

### CI checks

`cargo test --workspace --locked` passed: 898 tests, 0 failed. `cargo fmt --all -- --check`, clippy with `-D warnings` and `scripts/check-architecture.sh` ("architecture rules hold") also passed.

## Task 3

- Root: **`$HOME/slicecache-measure/profile-16c`** (the plan says profile-16; the orchestrator moved it to profile-16c). Target folder: `profile-16c/target-default`. File: `profile-16c/bin-default.env` (mode 600).
- BIN_COMMIT: `1175b8acb8a686e1d38e4e216870d83f78205cb0`. This is the pushed head of origin/feature/phase-16-direct-default-matrix, with the commits of Task 1 (fd5634e) and Task 2. The tree was clean.
- Build: `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=$HOME/slicecache-measure/profile-16c/target-default nice -n 15 cargo build --release --locked -p slicecache -p slicecache-measure`. It ran from 2027-01-01 14:54:09 to 15:03:18 local time (549 s). The gate before it: `measure_overrun` 30 min returned 0. The times and the log are in `profile-16c/build-default-{start,end}.txt` and `build-default.log`.
- Checks: all four programs exist and run. slicecache 0.7.0 and sccache 0.21.0 print their versions. `slicecache-measure --help` exits 0. `ccache-storage-slicecache` says that only ccache starts it (exit 2), as the verify build does. `slicecache --help | grep -c 'direct_mode\] \[default: true\]'` prints 1.
- bin-default.env has SCCACHE_BIN, SLICECACHE_BIN and MEASURE_BIN in `target-default/release`, the same SCCACHE_REF_BIN as bin-verify.env (`profile-15/stock/sccache-0.21.0/target/release/sccache`, present), and BIN_COMMIT.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Path] The root of the verdicts and the build is profile-16c, not profile-16**
- **Found during:** precondition and Task 3
- **Fix:** read the verdicts from `profile-16c/c-*`, built into `profile-16c/target-default`, and wrote `profile-16c/bin-default.env` (orchestrator order). No symlinks.

**2. [Rule 2 - Test meaning] setup.rs pins direct mode off**
- **Found during:** Task 2, the env_clear grep
- **Issue:** two CMake tests in setup.rs count C/C++ hits and misses through servers outside CppSandbox
- **Fix:** `Machine::command` sets `SLICECACHE_DIRECT_MODE=false`, with a comment
- **Files modified:** crates/slicecache/tests/setup.rs
- **Commit:** 1175b8a

**3. [Process] The run with the real default set the pin to `""` and did not remove the line**
- An empty value is not set, so the effect is the same as no line. This is simpler to restore.

**4. [Process] Commit count**
- `commits: 6` is `git rev-list --count 80ef3ca..1175b8a` (plan_head_before..plan_head_after). After the rebase, four of them are 16-06 commits (95b2106, 8474ad2, 76e72ef, da72505). The two task commits of this plan are fd5634e and 1175b8a (`git rev-list --count 80ef3ca..1175b8a -- crates docs/setup.md` = 2). The SUMMARY and state commits come after them.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: crates/slicecache/tests/direct.rs `fn direct_mode_is_on_by_default`, `fn with_direct_mode_off_no_direct_entry_is_written`
- FOUND: `SLICECACHE_DIRECT_MODE", "false"` in tests/common/cpp.rs (1), tests/direct_verify.rs (1), tests/cpp.rs (1)
- FOUND: docs/setup.md `` `direct_mode` | `true` ``
- FOUND: commits fd5634e and 1175b8a on origin/feature/phase-16-direct-default-matrix
- FOUND: $HOME/slicecache-measure/profile-16c/target-default/release/{slicecache,sccache,slicecache-measure,ccache-storage-slicecache}
- FOUND: $HOME/slicecache-measure/profile-16c/bin-default.env, mode 600, BIN_COMMIT of 40 hex digits
