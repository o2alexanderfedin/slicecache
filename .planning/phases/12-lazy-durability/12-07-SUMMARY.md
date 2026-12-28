---
phase: 12-lazy-durability
plan: 07
subsystem: config, docs, measurement
status: complete
tags: [durability, lazy, default, config, docs]
requires:
  - phase: 12-lazy-durability
    provides: "12-01 durability setting and resolve; 12-02 'Linux default: lazy' and 'macOS default: lazy' lines; 12-05 the immediate pin in each harness and Client::without_env; 12-06 docs/durability.md"
provides:
  - "crates/slicecache/src/config.rs: default_durability(os), LINUX_DEFAULT, and the tests that tie them to docs/measurements/durability.md"
  - "crates/slicecache/tests/durability.rs: a real daemon with no durability setting (pin removed) uses the default of its OS"
  - "docs/durability.md: section 'Default per OS' with the owner's reason and the measured medians"
  - "docs/setup.md: three rows in the settings table; README: link to docs/durability.md"
  - "scripts/measure/lazy-miss.py: the miss check of roadmap success criterion 2 (run once: both parts of the rule hold)"
  - "docs/measurements/durability.md: section 'Miss without the sync wait' with the four median lines"
affects: [phase-12-verification]
actuals:
  tokens: 8846
  tasks: 3
  commits: 11
plan_head_before: e9d34d7eac3eca167296cf372e4a82a319cab5e3
plan_head_after: 06dce6d971737bd7535de0a0fec42820facfd26b
tech-stack:
  added: []
  patterns:
    - "A test of a default removes the harness pin (Client::without_env) and sets only settings that do not choose the mode (a long sync interval), so the pin cannot hide the default"
key-files:
  created:
    - scripts/measure/lazy-miss.py
  modified:
    - crates/slicecache/src/config.rs
    - crates/slicecache/tests/durability.rs
    - docs/durability.md
    - docs/setup.md
    - docs/measurements/durability.md
    - README.md
    - .planning/phases/12-lazy-durability/12-CONTEXT.md
    - .planning/WINDOWS.md
decisions:
  - "Owner decision 2026-12-27: the default durability is lazy on macOS and on Linux. Reason in the owner's words: 'on different hardware it can be quite beneficial, while for cache we do not care that much to store reliably.' A lost put is only a miss (counted in lost_puts); durability = \"immediate\" / SLICECACHE_DURABILITY=immediate keeps the old behavior"
  - "Other systems stay immediate, as the plan says (no sync time is measured for them)"
  - "LINUX_DEFAULT stays tied to the 'Linux default:' line of docs/measurements/durability.md by an include_str! test (T-12-17); the line already says lazy"
  - "The settings rows go into docs/setup.md, because README has no Settings table any more (it links docs/setup.md#settings)"
  - "The miss check (Task 2) ran once on 2026-12-27 at 22:54, after the owner allowed it: lazy put sync median 183.0 us vs immediate 165872.5 us; miss wall median 192.50 ms lazy vs 365.33 ms immediate; both parts of the rule hold, so roadmap success criterion 2 is met"
metrics:
  duration: "about 40 min (22:10 to 22:50), then the Task 2 run and its docs (22:50 to 23:01)"
  completed: 2026-12-27
---

# Phase 12 Plan 07: Default durability per OS Summary

**Lazy is now the default sync mode on macOS and Linux (immediate on other systems), and one gated run through the real sccache server shows that a lazy miss has no sync wait (roadmap success criterion 2 is met): the lazy put sync median is 183.0 us (immediate 165872.5 us), and the miss wall median is 192.50 ms lazy vs 365.33 ms immediate. A unit test ties the Linux default to the measured line, a real-daemon test with the harness pin removed checks the default, and docs/durability.md gives the owner's reason next to the measured medians.**

## Owner decision

Owner decision (2026-12-27, overrides the plan text where it differs): the default is `lazy` on both macOS and Linux. Reason in the owner's words: "on different hardware it can be quite beneficial, while for cache we do not care that much to store reliably." This line is also in 12-CONTEXT.md under "Owner decisions".

## What changed

1. **Default per OS** (`crates/slicecache/src/config.rs`):
   - `default_durability(os)`: `"macos"` gives lazy, `"linux"` gives `LINUX_DEFAULT` (lazy), any other OS gives immediate.
   - `resolve` uses `default_durability(std::env::consts::OS)` when no flag, variable or file sets the mode. Lazy uses the interval 1000 ms and the limit 256.
   - The clap help text of `--durability` says the per-OS default.
2. **Tests** (written first; RED commit `712758a`):
   - `config_with_no_setting_the_mode_is_lazy_on_macos_and_linux` (was `config_with_no_setting_a_put_is_acknowledged_after_its_sync`): on macOS and Linux it expects `Lazy { 1000 ms, 256 }`, else `Immediate`.
   - `config_the_default_mode_per_os`: macos, linux, freebsd, windows.
   - `the_linux_default_follows_the_measurement`: reads docs/measurements/durability.md with `include_str!`; `LINUX_DEFAULT` must equal the one `Linux default:` line, and the `macOS default:` line must be `lazy`.
   - `with_no_setting_the_mode_is_the_default_of_the_os` (tests/durability.rs): the store client with `without_env("SLICECACHE_DURABILITY")`, a sync interval of one hour and a limit of 100000. After one put, on macOS and Linux `pending_puts` is 1 and `entries` is 0; on other systems 0 and 1. Before the change it failed on this Mac (`pending_puts` was 0).
3. **Docs**:
   - docs/durability.md: the Default cell of the settings table is "macOS and Linux: `lazy`. Other systems: `immediate`". The sentence "Today the default is `immediate` on all systems" is replaced by the section "Default per OS": the owner's reason, the medians (Linux 11.55 ms on an OrbStack btrfs VM, macOS 82.47 ms), the VM caveat, a link to the numbers, a lost put is only a miss counted in `lost_puts`, and how to keep immediate.
   - docs/setup.md: three rows in the settings table (`--durability`, `--sync-interval-ms`, `--sync-max-pending`), and the note on lazy mode now says that lazy is the default on macOS and Linux.
   - README.md: a link to docs/durability.md in "Documentation", with the variable and the default.
   - docs/measurements/durability.md: one bullet: the owner set lazy also for a reason other than the 10 ms rule, so a new Linux number below 10 ms does not change the default by itself. The four decision lines are not changed.
4. **Miss check** (`scripts/measure/lazy-miss.py`): written and executable, `py_compile` passes. It ran once (see "Task 2 run" below), and docs/measurements/durability.md has the section `## Miss without the sync wait` with the table of both modes and the four median lines.

## Task 2 run

The owner allowed the run later on 2026-12-27. Before the run (read only): in third_party/sccache/src/server.rs, `start_compile_task` still awaits `cache_write` before it returns `Ok(res)` (`CompileFinished`), so the put is on the wall-time path of a miss.

- Build (not timed): `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo build -p slicecache --bins` at ff6b329, target folder of the main checkout, ended 22:52.
- Gate at 22:54: `MEASURE_NO_LOAD_WAIT=1 bash -c 'source scripts/measure/lib.sh && measure_gate 3 --no-wait'` printed `gate: load 84.92 is above LOAD_START 24 (no wait)`. Its exit code was not captured (the shell was zsh, so `${PIPESTATUS[0]}` was empty). The pass is read from the output: there is no `gate refused` line, and 22:54 plus 3 minutes does not touch the quiet hours 00-06.
- Run, one time, 22:54:52 to 22:55:21 PST: `python3 -I scripts/measure/lazy-miss.py <main checkout>/target/debug/sccache`, exit 0. Load avg at the start 83.72 88.81 108.93, at the end 80.00 87.45 107.74.

| Mode | Puts | Put sync median us | p95 | max | Put total median us | Miss wall median ms | p95 |
|---|---|---|---|---|---|---|---|
| immediate | 40 | 165872.5 | 191254 | 200888 | 166285.5 | 365.33 | 394.59 |
| lazy | 40 | 183.0 | 259 | 13556 | 598.0 | 192.50 | 215.49 |

- Rule (a): 183.0 us < 1000 us and < 165872.5 us: holds.
- Rule (b): 365.33 - 192.50 = 172.83 ms >= 0.5 x 165.87 ms = 82.94 ms: holds.
- Verdict: roadmap success criterion 2 is met on this Mac.
- The plan's Python check on docs/measurements/durability.md prints `183.0 165872.5 192.5 365.33 True` (exit 0); each of the five grep acceptance checks gives 1; `$HOME/slicecache-measure/lazy-miss/result.json` exists. `cargo test -p slicecache --lib config` after the doc change: 20 passed (the `Linux default:` and `macOS default:` lines are not changed).
- .planning/WINDOWS.md had only the item of this unrun check. The item is removed (the ledger file stays, with no item). A first commit (`5692fcd`) removed the whole file by mistake; `06dce6d` restored it with no item.

## Verification

All cargo runs with `RUSTC_WRAPPER=`, `CARGO_BUILD_JOBS=4`, `nice -n 15`, between 22:10 and 22:46 local time, at a Mac load of about 93.

- RED: `cargo test -p slicecache --test durability with_no_setting` failed before the change (`pending_puts` 0, want 1).
- GREEN: `cargo test -p slicecache --lib config` 20 passed; `--test durability --test config` 5 + 11 passed.
- `cargo fmt --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
- `cargo test --workspace --no-fail-fast`: 637 passed, 5 failed, 1 ignored. The 5 failures are all in `tests/setup.rs` and are the known load flakes: `the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start`, `one_command_gives_all_projects_one_cache_and_one_command_stops_it`, `cmake_uses_the_launcher_and_a_rebuild_gets_hits`, `setup_ccache_gives_remote_hits_and_off_removes_the_lines`, `setup_ccache_stops_when_the_helper_cannot_start` (messages such as "a first run of .../sccache did not end within 30 s" and puts 0). Re-run alone once (`--test-threads=1`): 5 passed.
- `python3 -I -m py_compile scripts/measure/lazy-miss.py`: passes.

## Deviations from Plan

**1. [Instruction] Task 2 run later, with changes to the plan's steps.** The first run of this plan did not do the measurement, because its launching instructions said "No timed builds". Later the owner allowed the run, and it was done one time (see "Task 2 run"). Differences from the plan text:
- No `sleep 300` after the build: the owner's rule is that timed builds start at any load and the load is recorded.
- The gate ran with `MEASURE_NO_LOAD_WAIT=1`, as a separate command (its output was read), and the script ran after it, not in one `&&` chain.
- The script got the binary path as its first argument (the target folder of the main checkout), because the worktree has no `target` folder.
- The run was at 22:54 local time, not in daytime as the plan says. The gate's quiet hours (00-06) did not refuse, and the run ended at 22:55, before 00:00, as the owner set.
- The script had no bug: its first run completed with exit 0, so no fix was needed.
- The exit code of the gate was not captured (see "Task 2 run").

**2. [Rule 3 - Blocking] Settings rows in docs/setup.md, not README.** README has no "Settings" section any more (moved to docs/setup.md#settings before this phase). The three rows went into docs/setup.md. README gets one link line that names `SLICECACHE_DURABILITY` and the default, so the README acceptance check for `SLICECACHE_DURABILITY` holds. `SLICECACHE_SYNC_MAX_PENDING` is not in README (only in docs/setup.md and docs/durability.md).

**3. [Script] The socket is not inside the work folder.** The plan says to check that the sccache socket is inside the work folder. The sccache binary of slicecache puts it at `/tmp/slicecache-<uid>/<hash of the store path>.sock` (`config::sccache_socket`), so it is never in the work folder. The script does not set `SCCACHE_SERVER_PORT` and gives each mode its own store, so each server has its own Unix socket and never TCP port 4226. The script docstring says this.

**4. [Owner] Linux default reason.** The plan sets the Linux default only from the 10 ms rule. The owner decided lazy on Linux also for another reason. The code still follows the measured line (it says lazy), and the docs give the owner's reason.

**5. [Rule 2] setup.md note.** The note "In lazy sync mode (`--durability lazy`) ..." in docs/setup.md read as if lazy were opt-in. It now says lazy is the default on macOS and Linux.

Task 3 harness fixes: none needed. Each harness already pins `SLICECACHE_DURABILITY=immediate` (plan 12-05), and no test outside the harnesses starts a daemon or a sccache server.

## Known Stubs

None.

## Unrun verify

None. The Task 2 run, its Python rule check and the `result.json` check are done (see "Task 2 run").

## Threat Flags

None. The script removes only `<work>/<mode>` and `<work>/src`, and refuses a work folder outside `$HOME/slicecache-measure` (T-12-18).

## To confirm

1. Other systems (not macOS or Linux) stay `immediate`, as the plan says. Change `default_durability` if the owner wants lazy there too.
2. The plan's README acceptance check for `SLICECACHE_SYNC_MAX_PENDING` is not met: README has no settings table, so the rows are in docs/setup.md, and README only links docs/durability.md.
3. docs/durability.md quotes the owner's sentence word for word and names "the owner of the project". Change it to plain doc text if the owner prefers.

## Commits

- `712758a` test(12-07): the default durability mode per OS (RED)
- `3a42277` feat(12-07): lazy is the default durability on macOS and Linux
- `de97bc3` docs(12-07): the default per OS and the owner decision
- `94219b3` chore(12-07): the miss check script (not run yet)
- `2734218` docs(12-07): setup notes say lazy is the default on macOS and Linux
- `3376779` docs(12-07): summary
- `ff6b329` docs(12-07): summary states the open criterion; script env as the harness
- `1341c00` docs(12-07): the miss check shows no sync wait in a lazy miss
- `5692fcd` chore(12-07): remove the ledger item of the unrun miss check
- `60b6551` docs(12-07): summary of the miss check run
- `06dce6d` chore(12-07): keep the ledger file, with no item
- a later commit: this summary fix

## Self-Check: PASSED

All listed commits are ancestors of HEAD; scripts/measure/lazy-miss.py exists and is executable; `$HOME/slicecache-measure/lazy-miss/result.json` exists; docs/measurements/durability.md has the section and the four median lines one time each.
