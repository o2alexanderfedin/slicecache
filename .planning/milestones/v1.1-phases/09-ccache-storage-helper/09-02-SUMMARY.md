---
phase: 09-ccache-storage-helper
plan: 02
subsystem: ccache
tags: [ccache, crsh, protocol, tdd]
status: complete
requires: [09-01]
provides:
  - slicecache_crsh::codec (all frames of protocol v1, both directions)
  - Server with get, put, remove, stop, info, exists; greeting 0x00 0x01 0x02
  - Client with get, put, remove, exists, info, stop
affects: [09-03, 09-05]
tech-stack:
  added: []
  patterns: [codec / server / client split; every answer through the codec]
key-files:
  created:
    - crates/slicecache-crsh/src/codec.rs
    - crates/slicecache-crsh/src/server.rs
    - crates/slicecache-crsh/src/client.rs
    - crates/slicecache-crsh/tests/protocol.rs
  modified:
    - crates/slicecache-crsh/src/lib.rs
    - crates/slicecache/src/ccache_helper.rs
    - crates/slicecache/tests/daemon.rs
    - crates/slicecache/tests/ccache.rs
decisions:
  - "Backend::info is async with a default body; Backend::exists defaults to get"
  - "A cut answer is ClientError::Io (UnexpectedEof); an answer over the caller's limit is Protocol and is not read"
metrics:
  duration: 35min
  completed: 2026-12-22
actuals:
  tokens: 26000
  tasks: 3
  commits: 7
plan_head_before: d36b6cda51d68c15dbce1216b9ecb14440ed22aa
plan_head_after: 7d4c550ff1d07d99c8081d79548047746523c73d
requirements-completed: [CCH-02]
---

# Phase 9 Plan 02: CRSH protocol v1, complete Summary

The crate `slicecache-crsh` now speaks all of CRSH v1: a codec for every frame in both directions, a server that answers get, put, remove, stop, info and exists as the ccache spec says, and a client for all six operations. 30 tests prove it over a real Unix socket, with no ccache binary.

## What was built

- **`codec.rs`**: `Request`, `Answer`, `Greeting`, `Info`, `Key` (1 to 255 bytes at construction; a read key can be empty so that the server can answer err). Readers take the caller's value limit and return `TooLarge` before any value byte is read; memory grows only with the bytes that come. Messages are cut to 255 bytes at a char boundary. Readers never panic: a short input is `Truncated`, an unknown op or status is an error.
- **`server.rs`**: greeting `01 03 00 01 02`; one function per operation; an empty key is err and the connection goes on; a value over the limit is err and the connection closes; an unknown op is err and the connection closes; a cut frame only closes. `StopMode::EndServing` ends `serve` with `Ended::Stopped`; `CloseConnection` closes only that connection. `Backend::exists` and `Backend::info` have default bodies. `CacheBackend`: exists from `Cache::get` (body dropped unread), info `slicecache <version>`.
- **`client.rs`**: `get`, `put`, `remove`, `exists`, `info`, `stop`, `capabilities()`. `exists` and `info` are refused locally (`Unsupported`, nothing sent) when the server does not list them. Errors: `Refused(text)` for err, `Protocol`, `Unsupported`, `Io` (also for a cut answer).
- The helper forwards `remove` now, and answers err with the owner's text.

## TDD Gate Compliance

| Task | RED commit | GREEN commit | RED evidence |
|------|------------|--------------|--------------|
| 1 Codec | 3a17b9e | fcbf065 | `cargo test -p slicecache-crsh`: `unresolved import slicecache_crsh::codec`. The planned red ("the items do not exist"). |
| 2 Server | f2465d8 | 243b7fe | `method info is not a member of trait Backend`. The planned red ("no info, no exists, capability list [0x00]"). |
| 3 Client | e98a588 | 3242eb0 | `no method named exists / info / remove / capabilities`, `no variant Unsupported`. The planned red. |

Semantic assessment: each red is a compile failure of the new test target because the planned public items are missing, which is what each task's RED step names. The GSD classifier (`check tdd-red-evidence`) has no adapter for the libtest output of `cargo test`, so no classifier verdict was recorded; this is a deviation of form, not of order (each test commit precedes its implementation commit). No REFACTOR commit was needed: the split into `codec.rs`, `server.rs` and `client.rs` happened in the GREEN commit of Task 1.

## Verification

- `cargo test -p slicecache-crsh --locked`: 30 passed, also with `PATH=/usr/bin:/bin:$HOME/.cargo/bin` (no ccache on PATH).
- `SLICECACHE_TEST_REQUIRE_TOOLS=ccache cargo test -p slicecache --test daemon --test ccache --locked`: 19 passed.
- clippy `-D warnings`, `fmt --check`, `scripts/check-architecture.sh`: clean.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The tracer test timed out once on a loaded machine**
- **Found during:** Task 3 run of the 09-01 tests (load average over 100 from other jobs on the machine)
- **Issue:** the test waited at most 10 s for the owner's CRSH socket; the server took about 6 s to start on that machine, and once more than 10 s.
- **Fix:** wait up to 30 s (the same limit as the release try step of 09-05).
- **Files modified:** crates/slicecache/tests/ccache.rs
- **Commit:** 7d4c550

**2. Client API takes `&Key` and `Bytes`**
- The plan names `codec::Key` for the client; the 09-01 users (helper, daemon test) were changed in the GREEN commit of Task 1 (not Task 3), because the split had to compile.

## Known Stubs

None.

## Self-Check: PASSED

- Files exist: crates/slicecache-crsh/src/{codec,server,client}.rs, crates/slicecache-crsh/tests/protocol.rs.
- Commits exist: 3a17b9e, fcbf065, f2465d8, 243b7fe, e98a588, 3242eb0, 7d4c550.
