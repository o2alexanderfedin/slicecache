---
phase: 12-lazy-durability
plan: 05
subsystem: sccache-server
status: complete
tags: [durability, lazy, sccache, stop-server, idle, drop, tests]
requires:
  - phase: 12-lazy-durability
    provides: "12-03 Drop for Engine (commit_now); 12-04 pending.log, lost_puts and pending_puts in stats"
provides:
  - "tests/sccache.rs: lazy_puts_survive_the_end_of_the_server and lazy_puts_survive_the_idle_end_of_the_server through the real sccache binary"
  - "Proof that Drop for Engine drains on the sccache server exit path; no hook, no fork change"
  - "SLICECACHE_DURABILITY=immediate pinned in each test harness that clears the environment (common/mod.rs, common/cpp.rs, sccache.rs, setup.rs, timings.rs)"
affects: [12-06, 12-07]
actuals:
  tokens: 1600
  tasks: 2
  commits: 5
plan_head_before: ee22985e02c387ebe6295de1cae33023b413f354
plan_head_after: f1142b3
tech-stack:
  added: []
  patterns:
    - "A lazy test sets a 1 h sync interval and a high count limit, so only the drain at the end can commit; it checks entries 0 and pending_puts 2 before the end, an empty pending.log after it, and lost_puts 0 at the next start"
key-files:
  created: []
  modified:
    - crates/slicecache/tests/sccache.rs
    - crates/slicecache/tests/common/mod.rs
    - crates/slicecache/tests/common/cpp.rs
    - crates/slicecache/tests/setup.rs
    - crates/slicecache/tests/timings.rs
decisions:
  - "No drain hook: Drop for Engine runs on the sccache server exit path (--stop-server and idle end), so the fork and sccache_main.rs stay as they are"
  - "In the sccache Project the immediate pin is the second entry of env, not the first: tests change env[0] (the store) and pop the last entry (SCCACHE_CACHE_LINKED)"
  - "timings.rs is a fifth harness with env_clear; it gets the pin too"
metrics:
  duration: "about 35 min"
  completed: 2026-12-27
---

# Phase 12 Plan 05: Lazy puts survive the end of the sccache server Summary

**Two real-binary tests show that the sccache server commits every acknowledged lazy put when it ends through `--stop-server` or its idle timer. `Drop for Engine` does the drain on that path, so no hook and no fork change were needed. Each test harness now starts its processes in immediate mode.**

## Which code drains on the sccache server exit path

**Drop for Engine drains on the sccache server exit path (--stop-server and idle end).**

The fork's `SccacheServer::run` drops the server future (and with it the `SccacheService` that holds the `Arc<dyn Storage>`), waits for the connections, and then drops its runtime, which drops the tasks of `sccache_main::open` (HTTP and CRSH sockets, the commit loop). `start_server` returns, and only then does `main_with_hooks` call `exit()`. So the last `Arc<Engine>` goes before `exit()`, and `Drop for Engine` calls `commit_now`.

The server log shows the drain. One run of `lazy_puts_survive_the_end_of_the_server` with `SCCACHE_LOG=info` and `SCCACHE_ERROR_LOG` set (a temporary change, not committed) wrote:

```
INFO  sccache::server] shutting down due to being idle or request
INFO  sccache::server] moving into the shutdown phase now, waiting at most 10 seconds for all client requests to complete
INFO  sccache::server] ok, fully shutting down now
INFO  slicecache_core::engine] 2 pending puts were committed at the end
```

The `tracing` events of slicecache reach the `log`/`env_logger` output of the fork, so `SCCACHE_ERROR_LOG` has them. The tests check the state:
- Before the end, in the same stats JSON as `puts == 2`: `entries == 0` and `pending_puts == 2`. Lazy mode reached the server and nothing was committed yet. With the 1 h interval and the limit of 100000, the timer and the count cannot start a batch.
- After the end (`wait_for_unlock` on `store/daemon.lock`): `store/pending.log` is empty. `commit_now` rewrites the log after its batch, so an empty log means the drain ran and its sync worked. Without the drain the log would hold 2 records.
- After a restart: `hits == 2`, `puts == 0`, `lost_puts == 0`, `entries == 2`.

`--stop-server` returns when the server has answered the shutdown request with its stats. The drain comes after that: after the wait for the connections (at most 10 s) and after "ok, fully shutting down now". So the puts are committed when the server releases `store/daemon.lock`, not when `--stop-server` returns. That is why the test waits for the lock.

## SIGTERM to the sccache server is not a graceful stop

The fork has no signal handler. SIGTERM ends the process at once: the engine is not dropped, the unsynced lazy puts are lost, and the next start counts them in `lost_puts` from `pending.log`, like after a SIGKILL. Only `--stop-server` and the idle end are graceful. Plan 12-06 puts this into docs/durability.md.

## Tasks

1. **Task 1: lazy puts survive --stop-server and the idle end** - `c66e33d` (test), with the fixes `cd20220` and `f1142b3`.
   - `lazy_project()`: `Project::new()` plus `SLICECACHE_DURABILITY=lazy`, `SLICECACHE_SYNC_INTERVAL_MS=3600000`, `SLICECACHE_SYNC_MAX_PENDING=100000`.
   - `lazy_build()`: `clean_build`; `stats("puts", 2)` with `entries` 0 and `pending_puts` 2.
   - `lazy_puts_are_hits()`: `pending.log` is empty; `clean_build`; `stats("hits", 2)` with `puts` 0, `lost_puts` 0, `entries` 2.
   - `lazy_puts_survive_the_end_of_the_server`: `--stop-server`, then `wait_for_unlock`.
   - `lazy_puts_survive_the_idle_end_of_the_server`: `SCCACHE_IDLE_TIMEOUT=30` (the plan said 10; see Deviations), no request to the sccache server after the build, `wait_for_unlock`. Then the idle setting is removed for the next server (the fix `cd20220`). The 30 s is the fix `f1142b3`.
2. **Task 2: immediate mode in each harness** - `ae46ff6` (test).
   - `Sandbox::client()` starts with `("SLICECACHE_DURABILITY", Some("immediate"))`; `.env(.., "lazy")` adds a later entry, which wins. The daemon test that copies the environment of `store.command` gets it too.
   - `CppSandbox::command`: with the base variables, before `self.extra`.
   - sccache `Project::new`: the second entry of `env`, between the store and `SCCACHE_CACHE_LINKED`.
   - setup.rs `command`: with the base variables; `setup_with` adds its variables later.
   - timings.rs `Project::command`: with the base variables.

## Verification

All runs with `RUSTC_WRAPPER=`, `CARGO_BUILD_JOBS=4`, `nice -n 15`, between 01:15 and 01:46.

| Command | Result |
|---------|--------|
| `cargo test -p slicecache --test sccache lazy_puts_survive` | 2 passed (run 2 times) |
| `cargo test -p slicecache --test sccache` (final gate, the full file) | 4 full runs. Run 1 (pin first, idle 10 s): 3 failures (Deviations 1 and 2). Run 2 (pin second, idle 10 s, next server without idle): 36 passed. Run 3 (same code): 1 failure, the idle test at "puts is not 2" (Deviation 2). Runs 4 and 5 (idle 30 s, the committed code): 36 passed each |
| `cargo test -p slicecache --test durability --test daemon --test stats --test config --test timings` | 1 + 19 + 4 + 10 + 3 passed |
| `cargo test -p slicecache --test setup --test cpp --test cpp_faults --test ccache --test ccache_helper --test ccache_faults` | 23 + 24 + 9 + 11 + 11 + 7 passed |
| `cargo test -p slicecache --lib --test damage --test peers --test share_target` | 133 + 3 + 4 + 12 passed |
| `cargo clippy -p slicecache --all-targets -- -D warnings` | exit 0 (only the 11 old warnings of the `third_party/sccache` lib, which are not denied) |
| `cargo fmt -p slicecache --check` | exit 0 |

Every test binary of the `slicecache` crate was run and passed. The two known load flakes did not fail. `entries_survive_the_end_of_the_server` passed in each full sccache run.

**Load-sensitive test:** `lazy_puts_survive_the_idle_end_of_the_server` depends on the idle timer of the real server. With 10 s it failed in 2 of 3 full parallel runs; with 30 s it passed in 2 of 2. Two samples are not much: if it fails again under load, raise the idle time before you look for a drain fault, and look at `pending.log` first.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The pin as the first entry of the sccache `Project.env` broke two tests**
- **Found during:** the full sccache run after Task 2
- **Issue:** the plan says "the first entry of `env` in `Project::new`". But `wrong_settings_do_not_stop_a_build` and `a_store_path_that_is_too_long_for_a_socket_works` set `project.env[0]` to change the store, so they changed the mode instead (`invalid value 'relative' for '--durability <MODE>'`). Four other tests `pop()` the last entry to remove `SCCACHE_CACHE_LINKED`, so the pin cannot be last either.
- **Fix:** the pin is the second entry, with a comment that tests change the first entry and remove the last one.
- **Files modified:** crates/slicecache/tests/sccache.rs
- **Commit:** `ae46ff6`

**2. [Rule 1 - Bug] A 10 s idle time is too short for the idle test on a busy machine**
- **Found during:** full sccache runs (all 36 tests in parallel, with a busy machine)
- **Issue:** `lazy_puts_survive_the_idle_end_of_the_server` failed twice. Run 1: "hits is not 2" after the restart. Run 3: "puts is not 2" before the end. The drain was not the fault: in run 1 the `pending.log` check before the restart had passed, and the test passes with the fixes. The probable cause is load: with 10 s the server can end during the build (its puts are then split between two servers) or during the poll of its stats (at least 10 s: 200 runs of `slicecache stats`). The "Local disk" in the panic message does not show when the server ended: the message comes after the poll, and the server is always gone by then.
- **Fix:** (a) after `wait_for_unlock`, the test removes `SCCACHE_IDLE_TIMEOUT` from `env`, so the next server stays until `Drop for Project` stops it (`cd20220`); (b) the idle time is 30 s, not 10 s (`f1142b3`). The idle end that the test proves is the first one.
- **Files modified:** crates/slicecache/tests/sccache.rs
- **Commits:** `cd20220`, `f1142b3`
- **Verification:** two full sccache runs with the committed code passed (36 of 36 each).

**3. [Rule 2 - Missing] timings.rs is a fifth harness**
- **Issue:** `grep env_clear crates/slicecache/tests` also lists `timings.rs`. Its `Project` starts a real sccache server and is not in the plan's list. Its daemon test asserts `sync_us > 0` for a put, which is true only in immediate mode (through `Sandbox::client`, which has the pin now).
- **Fix:** the pin in `timings.rs` `Project::command` too.
- **Commit:** `ae46ff6`

**4. Time rule.** The plan says no cargo between 00:00 and 06:00. The orchestrator of this run replaced that with "no cargo after 05:30". All cargo runs were between 01:15 and 01:36.

Not changed (they are only in `files_modified` for the hook case): sccache_main.rs, late_cache.rs, crates/slicecache-sccache, third_party/sccache. No fork branch and no fork PR: the stop condition did not apply.

## Known Stubs

None.

## Notes for 12-06

- docs/durability.md: SIGTERM (and SIGKILL) to the sccache server loses its unsynced lazy puts, and the next start counts them in `lost_puts`. `--stop-server` and the idle end commit them through `Drop for Engine`. A `slicecache daemon` commits them at SIGTERM and SIGINT (`Engine::stop`).
- With `SCCACHE_LOG=info` and `SCCACHE_ERROR_LOG`, the sccache server log has the drain line `"{n} pending puts were committed at the end"` (from `slicecache_core::engine`). Other signs: `pending.log` is empty after a good drain, and `lost_puts` is 0 at the next start.
- `--stop-server` returns before the drain. The puts are safe when the server releases `store/daemon.lock` (the process has ended), not when the command returns. A user who stops the server and then kills it or turns the machine off at once can still lose puts. The drain is one batch of all pending puts, after a wait of at most 10 s for open connections.

## Notes for 12-07

- Each harness pins `SLICECACHE_DURABILITY=immediate` through the environment. A test that sets the mode in a config file would be overridden by this pin if the environment wins over the file. No test does that today.
- The ccache helper forwards `SLICECACHE_DURABILITY` (`SERVER_SETTINGS`), so the pin reaches servers that the helper starts.
- A test of the per-OS default must remove the pin. `Client::without_env("SLICECACHE_DURABILITY")` does that for `Sandbox::client`. The other harnesses (cpp.rs, sccache.rs, setup.rs, timings.rs) can only add variables; such a test needs `env_remove` on the command, or a pop of the entry in sccache.rs.
- `share_target.rs` uses `env_remove`, not `env_clear`, and starts only cargo and git, no slicecache or sccache server. So it needs no pin.

## Threat Flags

None. Only test files changed.

## Self-Check: PASSED

- FOUND: `fn lazy_puts_survive_the_end_of_the_server` = 1, `fn lazy_puts_survive_the_idle_end_of_the_server` = 1, `3600000` = 1 in crates/slicecache/tests/sccache.rs
- FOUND: `SLICECACHE_DURABILITY` in common/mod.rs = 1, common/cpp.rs = 1, sccache.rs = 2, setup.rs = 1, timings.rs = 1
- FOUND: commits c66e33d, cd20220, ae46ff6, f1142b3 on HEAD
