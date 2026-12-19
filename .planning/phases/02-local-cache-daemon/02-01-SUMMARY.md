---
phase: 02-local-cache-daemon
plan: 01
subsystem: daemon
tags: [rust, slicefs, redb, axum, hyper, unix-socket, durability, clippy, ci]
status: complete

requires:
  - phase: 01-aged-cache-dedup-measurement
    provides: "Working use of the SliceFS v2.7.0 store in slicecache-measure"
provides:
  - "slicecache-api: the traits ChunkStore, BlobWriter, BlobReader, Chunker, ActionCache, Cache, Frontend and the plain types"
  - "slicecache-core: Engine with a streaming put (chunks, sync, index, success) and a streaming get"
  - "slicecache-store-slicefs: SliceStore, StoreFolder (private, locked), FastCdcChunker"
  - "slicecache-index-redb: RedbIndex"
  - "slicecache: the binary with daemon, put and get over a private Unix socket"
  - "Test harness for the real daemon process (Sandbox, Client, Daemon)"
  - "clippy.toml and scripts/check-architecture.sh, both run in CI"
affects: [02-02, 02-03, 02-04, phase-02.1, phase-03, phase-04]

actuals:
  tokens: 18851
  tasks: 3
  commits: 4

plan_head_before: 323f09cad5e8ec4c99808938268ebfa7bc2633fc
plan_head_after: fc0b58a45cc72c397411300c4e52b8b01ea69a1e

tech-stack:
  added: [tokio 1, axum 0.8, hyper 1, hyper-util 0.1, http-body-util 0.1, redb 5, async-trait 0.1, futures-util 0.3, bytes 1, thiserror 2, hex 0.4]
  patterns:
    - "One composition root (daemon.rs) builds the parts and injects them in Parts"
    - "Each store or index call runs in spawn_blocking; a panic in it becomes Error::Unavailable"
    - "Tests run the built binary in a sandbox folder with an empty environment and wait for events, never for time"

key-files:
  created:
    - crates/slicecache-api/src/lib.rs
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-store-slicefs/src/lib.rs
    - crates/slicecache-store-slicefs/src/folder.rs
    - crates/slicecache-store-slicefs/src/chunker.rs
    - crates/slicecache-index-redb/src/lib.rs
    - crates/slicecache/src/main.rs
    - crates/slicecache/src/daemon.rs
    - crates/slicecache/src/http.rs
    - crates/slicecache/src/client.rs
    - crates/slicecache/tests/common/mod.rs
    - crates/slicecache/tests/daemon.rs
    - clippy.toml
    - scripts/check-architecture.sh
  modified:
    - Cargo.toml
    - Cargo.lock
    - .github/workflows/rust.yml
    - crates/slicecache-measure/Cargo.toml

key-decisions:
  - "StoreFolder::default_socket(path) takes the path and not an open folder, because a client needs it and a client must not lock the folder"
  - "check_private(path) is public beside private_dir: the daemon checks the socket folder before it makes the store folder"
  - "Error is Clone, so that one fault can answer each put of a group (plan 02-02)"
  - "CORE-01 and CORE-02 stay open: environment, TOML, Clock and the network traits come in plans 02-02 and 02-04"

requirements-completed: [CORE-03, CORE-04, CORE-05]

duration: 12 min
completed: 2026-12-18
---

# Phase 2 Plan 01: Real Daemon End to End Summary

**`slicecache daemon` stores entries on SliceFS v2.7.0 with a redb index. `put` and `get` reach it over a private Unix socket, and the bytes come back identical, also after SIGKILL and a restart.**

## Commits

| Task | Commit | Content |
|------|--------|---------|
| 1 | `4eb8b2d` | Five crates, one path from the CLI to the store and back |
| 2 (tests) | `9db1d30` | Ten new tests; eight fail |
| 2 | `43e4dba` | Lock, private folders and socket, stale socket, stop in order |
| 3 | `fc0b58a` | clippy bans, `check-architecture.sh`, CI step |

## Verify results

| Check | Result |
|-------|--------|
| Task 1 verify, also run again after the commit (tracer gate) | 1 passed |
| Task 2 verify: `cargo test -p slicecache --locked --test daemon` | 12 passed; 6 more runs, all 12 passed |
| `... --test daemon sigkill` | 2 passed |
| Task 3 verify: architecture, fmt, clippy `-D warnings`, `cargo test --workspace --locked` | all clean; 68 passed, 0 failed (12 in `slicecache`, 56 in `slicecache-measure`) |
| All `grep` acceptance criteria and the guard on `gitflow.yml` and `slicecache-measure/src` | as expected |
| Daemon processes and `/tmp/slc-*` folders after the tests | none |

CI itself did not run, because the branch is not pushed.

## Can the tests fail?

- RED of Task 2: eight of the ten new tests failed for the planned reason (mode 0755, address in use, no refusal, socket file left). Two passed at once, because Task 1 already gave that behavior: `a_file_that_is_not_a_socket_is_not_removed` and `a_client_that_disconnects_in_a_put_stores_nothing`.
- Put without the store sync: both SIGKILL tests and two more fail.
- A body error taken as the end of the body: `a_client_that_disconnects_in_a_put_stores_nothing` fails.
- Planted in library crates: `static`, `pub(crate) static mut`, `thread_local!`, a redb dependency of the core, `Instant::now`, `elapsed`, `env::var`, `thread::sleep`, `OnceLock`. Each one is refused.

## Manual checks (release build)

- 600 MB of random bytes: put 6.8 s, get 4.4 s, identical. The daemon used 5 MB before, 111 MB after the put and 153 MB after the get.
- Memory of a new daemon (resident set) for one entry of random bytes, in MiB. For an entry ten times larger it grows by about half, so it does not follow the entry size, but it is not constant. The cause was not looked for. Plan 02-02 has the tests for the engine; the part of SliceFS stays open.

| Entry | Start | After put | After get | After second get |
|-------|-------|-----------|-----------|------------------|
| 100 MB | 3 | 88 | 112 | 121 |
| 300 MB | 3 | 92 | 122 | 131 |
| 1000 MB | 3 | 126 | 170 | 175 |
- A file of 1025 MiB: the client says "the entry is too large: the limit is 1073741824 bytes", and the key is a miss.
- `put KEY /dev/stdin` and `get KEY` to stdout work.

## Deviations from Plan

**1. [Smaller] tokio features `fs` and `io-util` are not in the binary.** The client does one request for each command, so it reads and writes files with blocking `std` calls. Nothing uses the two features.

**2. [Interface] `StoreFolder::default_socket` is an associated function with a path, not a method.** A client must find the socket and must not open and lock the folder.

**3. [Test] Two tests check a little more than the plan says.** `a_folder_that_others_can_open_is_refused` has a third case (open store folder, socket elsewhere), because in the first case the check of the socket folder answers before `StoreFolder`. The 103-byte test also starts a daemon on a path of exactly 103 bytes.

**4. [Requirements] CORE-01 and CORE-02 are not marked complete**, although the plan lists them. See the decisions.

**5. [State] STATE.md still had "Plan: 5 of 5" of Phase 1**, so `state.advance-plan` declined. `state.begin-phase` was run in its place. It records Phase 2 with four plans and points at plan 2.

**6. [TDD] There is no RED evidence record for Task 2.** `tdd_mode` is false, and the formats that `tdd.md` lists for `gsd_run check tdd-red-evidence` do not include `cargo test`. The RED run was assessed by hand before the code was written: eight of ten tests failed for the planned reasons (see above). The failing tests are in `9db1d30`.

No Rule 4 change, no new package outside the audit table, no auth gate, no stub.

## For the next plans

- **02-02:** `Engine::find` in `engine.rs` gives the real error, and `get` turns it into a miss. Put `remove_if`, the peers and the counters there. A `Chunker` must return at least 1 from `first_len`, or a put does not end; the trait doc says so.
- **02-02:** `BadInput` and `Unavailable` print only their text, so write full sentences in them.
- **02-03:** `SliceStore::open` takes the chunks folder now. The epoch is the constant `EPOCH` in `lib.rs`. `StoreFolder::open` makes the folder, locks it, then makes `chunks/`.
- **02-04:** `main.rs` has the flags in `Cli` with `store()` and `socket()`; `config.rs` replaces them. The 1 GiB limit is `MAX_ENTRY_BYTES` in `daemon.rs`. Relative paths of flags become absolute in `main.rs`.
- **02-04:** The harness clears the environment in `Client::command`. `try_start` has no way to add a variable or a flag to one start yet.
- **All:** At SIGTERM axum waits for open requests, so a client that stands still in a put holds up the stop. This was not tested. SIGKILL is safe at any time.
- **All:** The command line of a daemon is `slicecache --store DIR daemon`, so look for it with `pgrep -f 'slicecache.* daemon'`.

## Self-Check: PASSED

All files of the list exist, and all four commits are in the branch.
