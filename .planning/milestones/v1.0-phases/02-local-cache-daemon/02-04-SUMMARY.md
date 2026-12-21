---
phase: 02-local-cache-daemon
plan: 04
subsystem: cli
tags: [rust, clap, toml, config, xdg, stats, json, readme]
status: complete

requires:
  - phase: 02-local-cache-daemon
    provides: "02-01: the daemon, put, get and the test harness; 02-02: the counters and the injected clock; 02-03: the store folder with its header, the index that opens again, the contract checks"
provides:
  - "config.rs: Config, ConfigArgs and resolve (flags, then SLICECACHE_* variables, then TOML, then defaults)"
  - "The default store folder and the default config file of the user"
  - "slicecache stats, in text and with --json, over GET /stats"
  - "ActionCache::totals, Totals and ChunkStore::disk_bytes"
  - "README: how to build and use the daemon, the settings, and what does not work yet"
affects: [phase-02.1, phase-03, phase-04]

actuals:
  tokens: 14947
  tasks: 3
  commits: 6

plan_head_before: 20114dbbe033c2a9139c7e0f7a37f97bf00fd3d9
plan_head_after: e7ebcf202e565ab5772f15731738840ba7ece4f7

tech-stack:
  added: [toml 1 (parse only), clap feature env, "direct use of serde and serde_json, which were in Cargo.lock already"]
  patterns:
    - "Only config.rs reads the environment"
    - "Each subcommand gets its settings from the same resolve()"

key-files:
  created:
    - crates/slicecache/src/config.rs
    - crates/slicecache/tests/config.rs
    - crates/slicecache/tests/stats.rs
  modified:
    - Cargo.lock
    - README.md
    - docs/why.md
    - crates/slicecache-api/Cargo.toml
    - crates/slicecache-api/src/lib.rs
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/src/mem.rs
    - crates/slicecache-core/src/contract.rs
    - crates/slicecache-core/tests/engine.rs
    - crates/slicecache-store-slicefs/src/lib.rs
    - crates/slicecache-index-redb/src/lib.rs
    - crates/slicecache-index-redb/tests/contract.rs
    - crates/slicecache/Cargo.toml
    - crates/slicecache/src/main.rs
    - crates/slicecache/src/daemon.rs
    - crates/slicecache/src/http.rs
    - crates/slicecache/src/client.rs
    - crates/slicecache/tests/common/mod.rs
    - crates/slicecache/tests/daemon.rs

key-decisions:
  - "The whole config file must be valid, also when a flag or a variable replaces the wrong value"
  - "An empty or relative HOME counts as absent, like the XDG variables"
  - "bytes on disk is the allocated space of chunks/ and index.redb, read at each call of stats"

requirements-completed: [CORE-01, CORE-07]

duration: 12 min
completed: 2026-12-19
---

# Phase 2 Plan 04: Settings, Stats and README Summary

**`slicecache daemon` now starts with no argument, or with settings from flags, `SLICECACHE_*` variables or a TOML file. `slicecache stats` shows hits, misses, bytes served and disk use, in text and JSON. The README tells how to use it and what does not work yet.**

## Commits

| Task | Commit | Content |
|------|--------|---------|
| 1 (tests) | `02790b5` | Eight config tests; seven fail |
| 1 | `0763eae` | `config.rs`, default folders, message when no daemon listens |
| 2 | `a79f695` | `totals`, `disk_bytes`, `GET /stats`, `slicecache stats [--json]` |
| 3 | `b936b01` | README and the status line of `docs/why.md` |
| Docs | `98e1c50` | The first version of this summary |
| 1 (test) | `e7ebcf2` | `stats` finds the daemon with no setting too |

## Verify results

| Check | Result |
|-------|--------|
| Task 1: `--test config`, then `--test daemon` | 8 and 13 passed |
| Task 2: `--test stats`, then `--workspace follows_the_contract` | 4 passed, and 4 contract tests passed |
| `--test engine uptime_comes_from_the_injected_clock` | 1 passed |
| Task 3: architecture, fmt, clippy `-D warnings`, `cargo test --workspace --locked` | all clean; 157 passed, 0 failed, 0 ignored |
| All `grep` and `daemon --help` criteria | as expected |
| Repeated runs | config 5 of 5, stats 5 of 5 |
| Daemon processes and `/tmp/slc-*` folders after the tests | none |
| `~/Library/Caches/slicecache` before and after | absent both times, so no test used the real default folder |

The 157 tests: `slicecache` 28 (config 8, daemon 13, damage 3, stats 4), core 43 (lib 15, contract 2, engine 26), index 5, store 25, `slicecache-measure` 56.

CI itself did not run, because the branch is not pushed. All runs were on macOS. So the default folders of Linux and the bounds of the disk size in the stats test were not tried on Linux.

## Can the tests fail?

Failing runs before the code:

- Config: seven of eight tests failed, because there was no `--config`, no variable and no default. `no_home_and_no_store_is_an_error` passed at once, because the old message also named `--store`.
- Stats: all four tests failed with "unrecognized subcommand 'stats'".
- The contract check and the engine test were not run before their code, because they use new functions and fields and do not compile without them.

Breaks on purpose, each one restored after the run:

| Break | What fails |
|-------|-----------|
| A relative XDG variable is used | `the_default_config_file_is_read_when_it_exists_and_may_be_absent` |
| Unknown keys are allowed | `an_unknown_key_in_the_file_is_an_error` |
| `max_entry_bytes` of the file is ignored | `max_entry_bytes_from_the_file_is_used` |
| The uptime is always 0 | `uptime_comes_from_the_injected_clock` |
| The index gives only the last length | `the_redb_index_follows_the_contract` |
| The disk size counts only the last file of each folder | two stats tests |

## Manual check of the README (release build)

`SLICECACHE_STORE` named a new folder below `/tmp`, and the commands ran as they are written. The file came back identical, Ctrl-C (SIGINT) stopped the daemon and removed the socket, and nothing was on stderr. The config file example ran with a temp path in `store`. A folder with other files and no `store.json` was refused.

After these runs one sentence about the store folder changed (the mode of the folder). No command changed. The numbers in the README example are from the first run; the size of `README.md` differs now.

## Deviations from Plan

**1. [Files] Three files that the plan does not list changed.** `tests/common/mod.rs` has `client()`, `flag()`, `env()` and `without_env()`, because the config tests need them. `refusal()` moved there from `tests/daemon.rs`, so both test targets use it. `slicecache-index-redb/tests/contract.rs` checks that the index file has a size above 0.

**2. [Test] The stats test is stricter than the plan.** The bytes on disk must be at least 1 MiB, not only above 0, because random bytes cannot be made smaller.

**3. [Docs] The README says two things more than the plan asks for**, as the orchestrator asked: no build tool uses the cache yet, and a changed byte on disk is a lasting miss. It also says which folders the daemon refuses.

**4. [Commits] Task 2 is one commit.** The stats tests failed before the code, but they were committed together with it.

**5. [TDD] There is no RED evidence record**, for the same reason as in plan 02-01: `gsd_run check tdd-red-evidence` does not read the output of `cargo test`.

New packages in `Cargo.lock`: `toml`, `toml_datetime`, `toml_parser`, `toml_writer`, `serde_spanned` and `winnow`. `toml` is in the audit table of plan 02-01 (verdict OK); the other five are its own dependencies and have no row there.

**6. [Behavior] A client needs a store folder now, also with `--socket`.** After plan 02-01 `slicecache --socket PATH get KEY` worked with no store. Now it is an error when there is no `--store`, no `store` in the file and no `HOME`, because `Config.store` is always set. This matters only for a process with no `HOME`.

No Rule 4 change, no auth gate, no stub.

## The success criteria of Phase 2 and their tests

| Criterion in ROADMAP.md | Tests |
|---|---|
| 1 | `tests/config.rs` |
| 2 and 3 | `tests/daemon.rs` |
| 4 | the contract tests and `slicecache-core/tests/engine.rs` |
| 5 | `tests/stats.rs` |

The code review and the verification of the phase are still to do.

## For the next plans

- **Phase 2.1:** `disk_bytes` counts all files below `chunks/`, also lease files. It drops only when packs are deleted.
- **Phase 3:** `stats --json` has the keys `hits`, `misses`, `puts`, `errors`, `bytes_served_local`, `bytes_served_peers`, `uptime_seconds`, `entries`, `entry_bytes` and `disk_bytes`. The first six start at zero with each daemon.
- **Phase 3:** The counters are for all namespaces together.
- **Phase 3:** Each `stats` call reads the whole index and lists all packs. A tool must not call it many times per second on a large store.
- **Phase 3:** A client with no `HOME` needs `--store`, also when it has `--socket` (deviation 6).
- **All:** An empty variable, for example `SLICECACHE_STORE=`, is an error of clap and does not mean "not set".

## Self-Check: PASSED

All files of the list exist, and all commits of the table are in the branch.
