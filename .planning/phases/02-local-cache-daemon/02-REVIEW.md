---
phase: 02-local-cache-daemon
reviewed: 2026-12-19T08:49:33Z
depth: deep
files_reviewed: 41
files_reviewed_list:
  - .github/workflows/rust.yml
  - Cargo.toml
  - README.md
  - clippy.toml
  - crates/slicecache-api/Cargo.toml
  - crates/slicecache-api/src/lib.rs
  - crates/slicecache-core/Cargo.toml
  - crates/slicecache-core/src/clock.rs
  - crates/slicecache-core/src/commit.rs
  - crates/slicecache-core/src/contract.rs
  - crates/slicecache-core/src/engine.rs
  - crates/slicecache-core/src/lib.rs
  - crates/slicecache-core/src/mem.rs
  - crates/slicecache-core/src/peers.rs
  - crates/slicecache-core/src/virtual_clock.rs
  - crates/slicecache-core/tests/contract.rs
  - crates/slicecache-core/tests/engine.rs
  - crates/slicecache-index-redb/Cargo.toml
  - crates/slicecache-index-redb/src/lib.rs
  - crates/slicecache-index-redb/tests/contract.rs
  - crates/slicecache-store-slicefs/Cargo.toml
  - crates/slicecache-store-slicefs/src/chunker.rs
  - crates/slicecache-store-slicefs/src/clock.rs
  - crates/slicecache-store-slicefs/src/folder.rs
  - crates/slicecache-store-slicefs/src/lib.rs
  - crates/slicecache-store-slicefs/tests/common/mod.rs
  - crates/slicecache-store-slicefs/tests/folder.rs
  - crates/slicecache-store-slicefs/tests/reopen.rs
  - crates/slicecache-store-slicefs/tests/store.rs
  - crates/slicecache/Cargo.toml
  - crates/slicecache/src/client.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/src/http.rs
  - crates/slicecache/src/main.rs
  - crates/slicecache/tests/common/mod.rs
  - crates/slicecache/tests/config.rs
  - crates/slicecache/tests/daemon.rs
  - crates/slicecache/tests/damage.rs
  - crates/slicecache/tests/stats.rs
  - scripts/check-architecture.sh
findings:
  critical: 1
  warning: 4
  info: 2
  total: 7
  necessity: 0
status: fixed
---

# Phase 2: Code Review Report

**Reviewed:** 2026-12-19T08:49:33Z (HEAD `18702c2`, diff base `7e8a8d3`)
**Depth:** deep
**Files Reviewed:** 41
**Status:** issues_found

## Summary

The main path is sound. The order of a put (chunks, sync, index, answer) holds in the code, also across a reopen. No probe gave wrong bytes as a success.

The faults are at the edges: the log, the removal of a bad entry, the socket file and the number of open files. The worst one is the log: when nobody reads stderr any more, one reopen of the store stops the cache until a restart.

"Reproduced" means that a probe showed the failure, on the release binary or in a test on the real store. All probes used a copy of the workspace and temporary stores.

## Narrative Findings (AI reviewer)

## Critical Issues

### CR-01: A log line to a closed stderr panics and can stop the cache until a restart

**File:** `crates/slicecache/src/daemon.rs:35-39`, `crates/slicecache-store-slicefs/src/lib.rs:159-172`
**Classification:** BLOCKER
**Reproduced:** yes, with a pipe whose reader is gone and with a closed terminal

**Issue:** When `tracing-subscriber` cannot write a log line, it calls `eprintln!`. That panics when stderr gives an error (EPIPE or EIO). `SliceStore::writable` logs "the store was opened again" while it holds the write lock on `current`. The panic poisons this lock, and after that each `current()` panics too.

Failure scenario:
1. The user starts `slicecache daemon 2>&1 | head -1`, or starts it in the background, detaches it and closes the terminal.
2. The store must open again: a put failed because the disk was full, an fsync failed, the lease was lost, or a pack is cut short.
3. From then on each put, and each get of a stored key, closes the connection with no answer. The process stays alive, so nothing starts it again. The probes caused step 2 with a cut pack and with a lost lease.

Without a reopen, each other warning does harm too: a get with a fault closes the connection and is not a miss, and a failed maintenance run ends the maintenance loop (the last one only read).

**Fix:** One line. With it, the pipe probe gives the same answers as with a good stderr:

```rust
tracing_subscriber::fmt()
    .with_writer(std::io::stderr)
    .with_max_level(tracing::Level::INFO)
    .with_ansi(false)
    .log_internal_errors(false) // the default calls eprintln!, which panics without a stderr
    .init();
```

## Warnings

### WR-01: A stderr pipe that nobody reads stops the daemon, and SIGTERM does not end it

**File:** `crates/slicecache/src/daemon.rs:35-39`; the log calls at `crates/slicecache-core/src/engine.rs:176,191,234,267`
**Classification:** WARNING
**Reproduced:** yes

**Issue:** The log is written with a blocking write on the async threads. When a parent process keeps the stderr pipe open and does not read it, the pipe is full after 64 KiB. In the probe, 461 broken puts were enough. The next request with a warning got no answer, and the process was still there 20 s after SIGTERM. A thread that waits in the log write holds up the end of the runtime. When the line of a reopen meets a full pipe, it waits with the lock of the store held, so all gets and puts wait (only read).

**Fix:** Write the log from a thread of its own with a bounded queue that drops lines when it is full. `tracing_appender::non_blocking(std::io::stderr())` does this; keep its guard until the end of `run`. It is a new dependency and was not tried here. It should also make the fix of CR-01 unnecessary.

### WR-02: A slow get can remove the index entry of a put that was acknowledged

**File:** `crates/slicecache-core/src/engine.rs:110-120`
**Classification:** WARNING
**Reproduced:** yes, on the real SliceFS store with a wrapper that holds one failed read. The window is short, and no probe hit it without the wrapper.

**Issue:** `remove_if` compares root and length. The comment says that this protects a newer put, but the same bytes give the same root. So an entry that was stored again is equal to the bad one.

Failure scenario:
1. A pack is lost. Two builds ask for the same key.
2. Get A finds `Missing` and stops for a moment before `remove_if`.
3. Get B is a miss. Build B compiles and puts the same bytes. The put is acknowledged, and a get gives the entry.
4. Get A goes on and removes the new entry. The acknowledged put is gone.

The test `an_entry_that_was_replaced_meanwhile_is_kept` cannot find this: it puts other bytes, and `MemStore` gives equal bytes different roots.

**Fix:** Count the index commits under a small lock, and remove only when there was no commit since the entry was read. A removal that is skipped does no harm, because the next get does it. With this change the new test and the tests of both crates pass.

```rust
// commit(), around the write of the index
let mut commits = commits.lock().unwrap();
*commits += 1;
index.put_many(&entries)?;

// find()
let before = *commits.lock().unwrap(); // before index.get
// ... Missing or Damaged:
let now = commits.lock().unwrap();     // held during the removal
if *now == before {
    index.remove_if(&key, &entry)?;
}
```

### WR-03: Two daemons that replace one stale socket can both become ready

**File:** `crates/slicecache/src/http.rs:56-57,83-105` and `69-74`
**Classification:** WARNING
**Reproduced:** yes, in 1 of 150 runs with no forced timing

**Issue:** `remove_stale` connects, gets "refused", and then removes the file. Between these steps another daemon can bind the same path, and its live socket is removed. The lock of the store folder does not help, because the two daemons have different stores and the same `--socket`.

Failure scenario: after a crash leaves a stale socket, two daemons with different stores and one socket path start at the same time. Both print `ready`. Clients reach only one of them. When the other one stops, `Drop` removes the socket of the live one, and then no client reaches any daemon.

**Fix:** Before `remove_stale`, take an exclusive `File::try_lock` on `<socket>.lock` in the same folder. Keep the file in `HttpFrontend` until after the socket is removed, and do not delete the lock file. When the lock is taken, refuse with "another process listens".

### WR-04: With the macOS limit of 256 open files, idle clients make new ones wait for ever

**File:** `crates/slicecache/src/daemon.rs:33-46`, `crates/slicecache/src/http.rs:115-118`, `crates/slicecache/src/client.rs:121-144`
**Classification:** WARNING
**Reproduced:** yes, with a limit of 256, which is the soft limit of `launchctl limit maxfiles` on this machine

**Issue:** The daemon does not raise its limit of open files. It also has no limit on connections and no time limit for an idle one.

- With 300 idle connections, a new client connects but gets no answer. It still had none after more than 20 s. `slicecache get` has no timeout, so a build would hang and not get a miss.
- With 300 clients at the same time (150 puts), only 43 puts were stored. The others failed, most of them with 500. "Too many open files" in one write makes the store open again, and that fails each other open put. Up to 235 clients all was correct.

**Fix:** Raise the soft `RLIMIT_NOFILE` at the start of `daemon::run`, for example to the smaller of the hard limit and 10240. This was not tried here. A limit on idle time can wait for the sccache front end in Phase 3.

## Info

### IN-01: The last reader of an old store handle closes it on an async thread

**File:** `crates/slicecache-core/src/engine.rs:256-274`, `crates/slicecache-store-slicefs/src/lib.rs:329-334`
**Reproduced:** the drop took 63 ms, against 11 µs for the current handle. That it runs on an async thread was only read.
**Issue:** After a reopen, an answer that is still open keeps the old handle. Its body is dropped on an async thread, where SliceFS gives the lease back with blocking file syncs. This happens at most one time for each reopen. Summary 02-03 names it already.
**Fix:** Nothing now. If it matters later, drop the old `SliceFs` on a thread of its own in a `Drop` of `Handle`.

### IN-02: The name of a new index file is not synced

**File:** `crates/slicecache-index-redb/src/lib.rs:29-32`, `crates/slicecache-store-slicefs/src/folder.rs:161`
**Reproduced:** no, only read
**Issue:** The store folder is synced when `store.json` is written, but `index.redb` and `chunks/` are made after that. POSIX lets a power loss remove a name that was not synced, and then all acknowledged puts of a new store are gone. Common file systems such as ext4 and APFS are not expected to do this.
**Fix:** One `File::open(folder)?.sync_all()` after the index is open and before the daemon is ready.

## What was tried and held

| Promise | Probe | Result |
|---|---|---|
| 1 | 12 threads put while SIGTERM arrives, beside 40 stalled gets | exit after 5.3 s; 24 acknowledged puts, none lost |
| 1 | Reopen during a flush, between the pack list and the swap, and with an open put | correct by reading; the tests of the phase cover it |
| 2 | All packs overwritten after the first bytes of an answer (3 runs) | a correct start, then an error and exit code 2 |
| 2 | 180 damaged copies of a store: changed bits and cut files, in the index or in a pack | never wrong bytes |
| 3 | A put 200 times over the limit | a clear 413 each time |
| 4 | Modes, foreign files, a second daemon on one store, key and namespace parsing | correct |
| 6 | README commands, exit codes and settings | true |

In 2 of the 120 runs with a damaged index, redb panicked in puts and the daemon answered them with 500. In 57 of the 120 runs the daemon refused to start. In both cases the cache needs a new store folder. No change is proposed.

Not tested: a real power loss, a real full disk, Linux.

---

_Reviewed: 2026-12-19T08:49:33Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: deep_

## Outcome

Fixed on 2026-12-19, each with a test that failed before the fix: CR-01, WR-01, WR-02, WR-03, WR-04.

- CR-01 and WR-01 have one fix, `tracing_appender::non_blocking`.
- WR-02 differs from the proposal: the number of index writes goes up after the write, and a get reads it without the lock. So a get does not wait for the index write of a put.

Not changed: IN-01 (about 60 ms, at most one time for each reopen) and IN-02 (only a power loss on an unusual file system).
