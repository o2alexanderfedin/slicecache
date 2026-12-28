---
phase: 09-ccache-storage-helper
plan: 01
subsystem: ccache
tags: [ccache, crsh, helper, tracer, owner-socket]
status: complete
requires: []
provides:
  - crate slicecache-crsh (CRSH frames, Backend, Server, Client, CacheBackend)
  - program ccache-storage-slicecache
  - CRSH socket of both store owners at config::crsh_socket(store)
  - http::PrivateSocket
affects: [09-02, 09-03, 09-04, 09-05]
tech-stack:
  added: [slicecache-crsh (workspace crate, no new crates.io package)]
  patterns: [one owner of the store lease; the helper forwards CRSH frames to it]
key-files:
  created:
    - crates/slicecache-crsh/Cargo.toml
    - crates/slicecache-crsh/src/lib.rs
    - crates/slicecache/src/ccache_helper.rs
    - crates/slicecache/src/bin/ccache-storage-slicecache.rs
    - crates/slicecache/tests/ccache.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - crates/slicecache/Cargo.toml
    - crates/slicecache/src/lib.rs
    - crates/slicecache/src/config.rs
    - crates/slicecache/src/http.rs
    - crates/slicecache/src/sccache_main.rs
    - crates/slicecache/src/daemon.rs
    - crates/slicecache/tests/common/cpp.rs
    - crates/slicecache/tests/daemon.rs
    - scripts/check-architecture.sh
decisions:
  - "The CRSH socket of a store owner is /tmp/slicecache-<uid>/<16 hex of the store hash>.crsh, from the store path only (config::crsh_socket)"
  - "CacheBackend answers noop (not stored) when the cache is full, not err: a full cache is no fault"
  - "The owner's CRSH server is bound before the HTTP socket, so a `slicecache stats` answer means ccache helpers find the owner"
metrics:
  duration: 50min
  completed: 2026-12-22
actuals:
  tokens: 21000
  tasks: 2
  commits: 4
plan_head_before: e5321887669d1af32adfc0a62bbff0a7f89e788d
plan_head_after: c11b42fc5de040d6eee11907cdc728c8120ace5c
requirements-completed: [CCH-01, CCH-03]  # CCH-02 only in part (no info, exists); finished in 09-02
---

# Phase 9 Plan 01: ccache through the storage helper, end to end Summary

Real ccache 4.14.3 gets a remote hit from the slicecache store: ccache starts `ccache-storage-slicecache`, the helper forwards CRSH frames to the store owner on `config::crsh_socket(store)`, and the owner (the sccache server or `slicecache daemon`) stores the entry in the namespace `ccache`.

## What was built

- **`slicecache-crsh`** (new crate): frames of protocol v1 for greeting, get, put, remove and stop in host byte order; the `Backend` trait; `Server` (one task per connection, `StopMode::EndServing` or `CloseConnection`, the value limit checked before any value byte is read); `Client`; `CacheBackend` over `Arc<dyn Cache>` (namespace `ccache`, lowercase hex key, put in 256 KiB pieces, `overwrite = 0` with the key present is noop, remove is noop).
- **Helper** `ccache-storage-slicecache`: binds `CRSH_IPC_ENDPOINT` first (umask 077, a socket file that refuses connections is removed), then reads the URL attributes (never `SLICECACHE_*`), and forwards each request to the owner. `stop` ends it and removes the socket file.
- **Owners**: the sccache server binds the CRSH socket in `open()` before the HTTP socket; `slicecache daemon` binds it before the ready line and serves it until the signal. A client `stop` closes only that connection.
- **`http::PrivateSocket`**: the private-socket logic of `HttpFrontend` (path check, 0700 folder, `.lock`, stale removal, mode 0600, remove on drop) as one type, used by HTTP and CRSH.
- **Architecture rule**: `slicecache-crsh` must not depend on a SliceFS, redb, libp2p, HTTP, sccache or core crate, and has no static items. Checked by hand: with `slicecache-core` added as a normal dependency, the script fails; after the revert it holds.

## Verification

- `SLICECACHE_TEST_REQUIRE_TOOLS=ccache cargo test -p slicecache --test ccache --test daemon --locked`: 19 passed (ccache 4.14.3). In the tracer run, ccache showed `remote_storage_read_hit 2`, `remote_storage_error 0`, `remote_storage_timeout 0`; the store showed `puts 2`.
- `scripts/check-architecture.sh`: holds. `cargo tree -p slicecache-crsh -e normal`: no forbidden crate.
- `grep -c '## 5. Written decision' 09-SPIKE.md` = 1 (CCH-01 decision exists; this plan follows it).
- clippy `-D warnings` and `fmt --check`: clean.
- Tracer gate: the Task 1 verify ran again after the commit and passed before Task 2 started.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `bytes` added as a dependency of `crates/slicecache`**
- **Found during:** Task 1
- **Issue:** the helper's `Backend` implementation needs `bytes::Bytes`; the crate did not name it.
- **Fix:** `bytes = "1"` in `crates/slicecache/Cargo.toml`. The package is already in `Cargo.lock` (no new package; the lock changed only for the new workspace crate).
- **Commit:** cf4b7f0

**2. [Rule 1 - Bug avoided] A full cache is noop, not err**
- **Found during:** Task 1
- **Issue:** the plan says "a put error becomes a Fault". `Error::Full` is no fault by the `Cache` contract (sccache storage treats it the same way); err would mark the ccache backend failed for the compile.
- **Fix:** `CacheBackend::put` answers `Ok(false)` (noop) for `Error::Full`.
- **Commit:** cf4b7f0

**3. TDD commit form**
- Task 1 and Task 2 each have a `test(09-01)` commit (red) and a `feat(09-01)` commit (green). The red of Task 1 is a build failure (`CARGO_BIN_EXE_ccache-storage-slicecache` is not defined: there is no helper program), which is the red that the plan names. The GSD RED-evidence classifier has no adapter for the libtest output of `cargo test`, so the red evidence is the observed test output, not a classifier verdict.

## Known Stubs

- `ccache_helper.rs`: `OwnerBackend::remove` answers noop without a call to the owner, and the helper uses the fixed 1 GiB limit. Plans 09-02 and 09-03 replace the backend (forwarded remove, configured limit, deadlines, auto-start). Not a goal blocker for this plan.

## Self-Check: PASSED

- Files exist: crates/slicecache-crsh/src/lib.rs, crates/slicecache/src/ccache_helper.rs, crates/slicecache/src/bin/ccache-storage-slicecache.rs, crates/slicecache/tests/ccache.rs.
- Commits exist: 830dfe7, cf4b7f0, a7b126e, c11b42f.
