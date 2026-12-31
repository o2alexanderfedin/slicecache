---
phase: 15-rust-and-cold-build
plan: 07
subsystem: sccache-fork
tags: [rust-02, jobserver, sccache, fork, gap-closure]
status: complete
requires:
  - "fork slicecache-linked at 5c9481ef (Phase 14)"
provides:
  - "fork commit cedc5c97 on origin/slicecache-linked: each rustc compile that the server runs gets a jobserver of its own with no free token"
  - "slicecache commit 9562cea: the submodule pointer to cedc5c97 and the trade-off note in docs/setup.md (plan 15-08 builds from it)"
affects: [15-08, 15-09, 15-10]
tech-stack:
  added: []
  patterns:
    - "one jobserver::Client::new(0) for each shared-jobserver spawn, kept in the child's Acquired"
key-files:
  created:
    - .planning/phases/15-rust-and-cold-build/15-07-SUMMARY.md
  modified:
    - third_party/sccache/src/jobserver.rs
    - third_party/sccache/src/mock_command.rs
    - third_party/sccache/src/compiler/rust.rs
    - third_party/sccache
    - docs/setup.md
decisions:
  - "15-07: a rustc compile that the sccache server runs gets a jobserver of its own with no free token (one job); the build caps how many compiles run at once, so each build keeps its -j, also with several builds on one server"
  - "15-07: the test reads the free tokens of the child's jobserver with jobserver::Client::available (FIONREAD), because try_acquire is Unsupported on a client made by Client::new in jobserver 0.1.35"
metrics:
  duration: "38 minutes (09:07 to 09:45 UTC)"
  completed: 2026-12-31
actuals:
  tokens: 6000
  tasks: 3
  commits: 1
plan_head_before: 61b263745f9b4a561613bd87069fcebd71339544
plan_head_after: 9562cea04aeee1e177c3ca13f9f2f72ba6192bdf
---

# Phase 15 Plan 07: per-rustc jobserver with no free token Summary

**Each rustc compile that the sccache server runs now gets a jobserver of its own that holds no free token (`jobserver::Client::new(0)`), so it runs on one job and the server's compiles keep to the `-j` of cargo. Before, each rustc got the server pool of 32 tokens. Fork commit `cedc5c97` is on `origin/slicecache-linked`, and slicecache commit `9562cea` points to it.**

## Commits

| Repo | Commit | Message |
|---|---|---|
| fork `o2alexanderfedin/sccache`, branch `slicecache-linked` | `cedc5c97d843011e7b56f8fccea353a1cf374ad7` | A compiler that the server runs gets one job of the build |
| slicecache `feature/phase-15-rust-cold-build` | `9562cea` | fix(15-07): rustc runs of the sccache server keep to the -j of the build |

The fork commit has author and committer `Alex Fedin <77516945+o2alexanderfedin@users.noreply.github.com>`. The push was a fast-forward (`5c9481ef..cedc5c97`). Plan 15-08 builds from `9562cea`.

## What changed in the fork

- `jobserver.rs`: `Acquired::configure` now takes `&mut self` and returns a `Result`. With a private pool it makes `jobserver::Client::new(0)`, configures the command with it, and keeps it in the new field `_compile`, so it stays open as long as the child. With the build's fifo jobserver it hands that on, as before. The command never gets the server pool now.
- `mock_command.rs`: `AsyncCommand::spawn` still takes one server-pool token first (the rate limit). A shared-jobserver child calls `configure(...).context("failed to create the jobserver of the compiler")?`; on an error the spawn fails, with no fallback.
- Removed, because no child can take tokens from the server pool now: `Acquired::mark_shared`, `Acquired::record_exit` and its two calls in `Child`, the `shared` and `exited_on_its_own` fields, `Client::retire`, the `Drop` of `Acquired`, `watch_pool`, and the `limit` field. `Pool::inner` is now `cfg(test)` (only a test reads it; the helper thread holds its own clone).
- Comments: the module comment of `jobserver.rs` (rule, why the job count cannot be read, the trade-off, the fifo case), the `slots` field, the doc of `RunCommand::share_jobserver`, the comments in `spawn`, and the comment above `share_jobserver: true` in `compiler/rust.rs`.
- Tests: new `shared_jobserver_has_no_free_token` and `killed_child_leaves_the_pool_whole` (both `cfg(unix)`, run on macOS and Linux, no sleep). Removed `killed_child_does_not_leak_jobserver_tokens`, `replaced_pool_keeps_the_child_limit`, `failed_spawn_does_not_retire_jobserver_pool` and `LEAK_TOKEN_AND_SIGKILL`. `mock_command.rs` has no `target_os = "linux"` now.

## TDD: the new test before the change

On the unchanged code (with only the test and its `cfg(test)` accessors added), `shared_jobserver_has_no_free_token` failed at assertion (a):

```text
assertion `left != right` failed: the child got the server pool
  left: "42,43"
 right: "42,43"
```

After the change it passes.

## Test results

| Run | Result |
|---|---|
| macOS filtered: `cargo test --no-default-features --lib -- mock_command:: jobserver:: commands::test::local_compile` | 18 passed, 0 failed |
| macOS CI command of "sccache fork": `cargo test --lib --locked` (default features) | 896 passed, 0 failed |
| macOS non-test builds: `cargo check --lib --locked` and `--no-default-features` | default features: 0 warnings; no default features: only the 2 rust.rs warnings that were there before (`log::Level::Trace`, unread `RustCompilation` fields) |
| `rustfmt --edition 2024 --check` on the 3 fork files | pass |
| Docker Linux (`rust:1.100.0-bookworm`, `--cpus 4`): `cargo test --lib --locked --no-run -j 4` | built |
| Docker Linux: `cargo test --lib --locked --no-default-features -j 4 -- mock_command:: jobserver:: commands::test::local_compile` | 18 passed, 0 failed |
| slicecache `cargo fmt --all -- --check` | pass |
| slicecache `cargo clippy --workspace --all-targets -- -D warnings` | pass (`Finished dev profile`) |
| slicecache `cargo test --workspace --locked` | 62 test binaries, 886 passed, 0 failed, 1 ignored (`mdns_finds_the_peer`, needs multicast; ignored before this plan) |

The filtered run counts 18 because `commands::test::local_compile_gets_fifo_jobserver` runs the test binary again as a child ("running 1 test").

No PR exists for `feature/phase-15-rust-cold-build` yet. The local CI-command run and the Docker run are the check now; the "sccache fork" CI job runs when the PR opens.

## Acceptance checks

- `jobserver::Client::new(0)` on a non-comment line of `jobserver.rs`: 1
- `fn shared_jobserver_has_no_free_token` in `mock_command.rs`: 1
- `failed to create the jobserver of the compiler` in `mock_command.rs`: 1
- `fn mark_shared` and `fn retire` in `jobserver.rs`: 0 and 0
- `target_os = "linux"` in `mock_command.rs`: 0
- `fn killed_child_leaves_the_pool_whole` in `mock_command.rs`: 1
- `gets one job of the build` in `docs/setup.md`: 1
- the submodule pointer is `cedc5c97` (not `5c9481ef`), on `origin/slicecache-linked`, and `git submodule status` starts with a space

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] `try_acquire` cannot check the child's jobserver**
- **Found during:** Task 1
- **Issue:** The plan said `try_acquire` works on a client made by `Client::new`. In jobserver 0.1.35 such a client has no `is_non_blocking` flag, so `try_acquire` returns `Unsupported`, and check (b) failed with `Kind(Unsupported)`.
- **Fix:** Check (b) uses `jobserver::Client::available()`, which counts the bytes in the pipe (FIONREAD) and takes none. This is also better for the child: `try_acquire` would set the read end, which the child shares, to non-blocking.
- **Files modified:** third_party/sccache/src/mock_command.rs
- **Commit:** cedc5c97 (fork)

**2. [Rule 3 - Blocking] `Pool::inner` only read by a test**
- **Found during:** Task 2
- **Issue:** After the removal of the pool hand-over, only the test accessor `pool_jobserver` reads `Pool::inner`, so a non-test build of the fork (as slicecache links it) would warn "field is never read".
- **Fix:** `Pool::inner` is `#[cfg(test)]`; the per-compile client field is `_compile`, like `_token` and `_slot`.
- **Files modified:** third_party/sccache/src/jobserver.rs
- **Commit:** cedc5c97 (fork)

**3. Ledger base after a rebase**
- The planner pushed 5 commits of 15-09 to the branch during this plan. The parent commit was rebased on them (no conflict, they do not touch these files) and pushed. `plan_head_before` is the rebased base `61b2637`, so `commits` counts only this plan's commit (the metadata commit of this SUMMARY comes after it).

**4. RUST-02 stays Pending in REQUIREMENTS.md**
- `requirements.mark-complete RUST-02` checked the box, but this plan closes only item 1 of the gap; plan 15-10 measures the new pair and decides the RUST-02 status. The change to REQUIREMENTS.md was reverted.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: third_party/sccache/src/jobserver.rs, third_party/sccache/src/mock_command.rs, third_party/sccache/src/compiler/rust.rs, docs/setup.md
- FOUND: fork commit cedc5c97 on origin/slicecache-linked
- FOUND: parent commit 9562cea on origin/feature/phase-15-rust-cold-build
