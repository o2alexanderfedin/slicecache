---
phase: 09-ccache-storage-helper
reviewed: 2026-12-24T00:00:00Z
depth: standard
files_reviewed: 11
files_reviewed_list:
  - crates/slicecache-crsh/Cargo.toml
  - crates/slicecache/Cargo.toml
  - crates/slicecache/src/ccache_helper.rs
  - crates/slicecache/src/ccache_helper/owner.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/src/setup.rs
  - crates/slicecache/tests/ccache_helper.rs
  - crates/slicecache/tests/setup.rs
  - scripts/measure/cmake-front.sh
  - scripts/measure/cmake-peer.sh
findings:
  critical: 0
  warning: 3
  info: 4
  total: 7
  necessity: 0
status: issues_found
---

# Phase 9: Code Review Report (re-review after 3d6738b)

**Reviewed:** 2026-12-24
**Depth:** standard
**Files Reviewed:** 11
**Status:** issues_found

## Summary

Scope was the diff `3d6738b..HEAD` of the listed files, plus the code they call (`start.rs`, `late_cache.rs`, `client.rs`, test helpers). Nothing was built or run (read-only review). I read `necessity-review.md`; no necessity finding stands.

The three recent fixes meet the phase goal in the normal path: one `setup --ccache` installs the helper and runs it once (warm), the helper waits for an owner that is still opening, and the socket-folder message names the cause. Hash functions of `config::sccache_socket` and `sccache_main::server_socket` agree for a valid config, so the helper looks at the right socket. `EarlyMisses` is wired into every path that serves stats (`LateCache::stats` goes through the wrapped engine, and the crsh and HTTP sockets get the wrapped engine), so there is no double count and no path that misses the counter.

No data-loss or security defect found. The problems are in the new start-race wait (it can stall a build when the server is up but never gets an owner socket, and it spawns a start per request) and in a wrong setup message.

## Warnings

### WR-01: The new wait for a "late" owner has no memory and can stall every compile when the server never binds the owner socket

**File:** `crates/slicecache/src/ccache_helper/owner.rs:186-198` (and `sccache_main.rs:134,152-156`)
**Issue:** When `sccache --start-server` fails and the server socket answers, `connect` loops until the request deadline (5 s for get, 8 s for put). This is right while the server opens the store. But the owner socket (CRSH) is bound only after a successful open, and `serve_crsh` only logs a warning if its bind fails (`sccache_main.rs:154`); `LateCache` can also stay in `Failed` (store held by another process, bad index). In those states the server socket always answers and the owner socket never comes. Before this change, the start failure was an err at once plus 2 s fault memory. Now each request waits the full 5 s, then the fault memory covers only 2 s, then the next wave waits 5 s again. With `ccache -j N` that is a stall of about 5 s in every 7 s window for the whole build, for every get and put. The deadline is below ccache's 10 s, so ccache counts a plain miss and the build still works, but it is much slower than with no cache. The final fault text ("the store owner did not answer in 5 s") also does not say that a server runs and has no owner socket.
Also, the check is done once. If the server was shutting down (idle timeout) when the start failed, the loop never starts a new server; it waits until the deadline, and only the next request after the 2 s memory restarts it.
**Fix:** After the wait ends at the deadline for this reason, remember a longer fault (for example 30 s) with a text such as "a server runs but has not opened the store owner socket", so that the wait costs once per half minute and the log says why. In the loop, re-check `server_answers()` every few steps; if it no longer answers, call `start_once()` again.

### WR-02: A start is spawned for every new request while a late server binds

**File:** `crates/slicecache/src/ccache_helper/owner.rs:186-192, 232-238`
**Issue:** `start_once` reuses a start only while it has not finished (`start.peek().is_none()`). The failing start of the fix finishes in milliseconds, so each request that arrives during the wait (up to 5 s, many compiles in parallel) runs `try_connect`, then spawns its own `sccache --start-server` (a full process, which itself spawns a server child that fails to bind), then `server_answers`. The new test uses one request and does not show this. The cost is a burst of short processes exactly when the machine is busy (the server is opening a store).
**Fix:** Test `server_answers()` before `start_once()`. When the server answers, skip the start and go to the wait loop. This also removes the extra process in the normal late-owner case and makes the start of the first request the only one:
```rust
if self.server_answers().await { /* wait for the owner socket */ }
else if let Err(text) = self.start_once().await { return Err(self.remember(...)); }
```

### WR-03: `setup` prints a wrong warning when the new helper cannot start

**File:** `crates/slicecache/src/setup.rs:321-328, 338-367`
**Issue:** `warm` returns `false` both when the helper did not end within 30 s and when it never started (`Err(_) => return false`: permission denied, wrong architecture, `noexec` mount, file missing after the rename). `install` then prints "a first run of X did not end within 30 s; the first ccache compile can miss the cache" for all cases. For a helper that cannot start at all the message is wrong, and the user is told that only the first compile misses, while every ccache compile will. Setup then still reports success, so the phase goal ("one setup command") hides a helper that does not run.
**Fix:** Return an enum (`Done`, `Slow`, `NotStarted(io::Error)`) from `warm`. For `NotStarted`, print the OS error and say that ccache cannot start the helper; consider failing setup (before the ccache group is written) because the result is unusable.

## Info

### IN-01: `OwnerBackend` keeps the server socket and the owner socket as separate inputs

**File:** `crates/slicecache/src/ccache_helper/owner.rs:46-48, 103-131`; `ccache_helper.rs:87-88`
**Issue:** `server` is `Some` exactly when `owner` is `Ok`, both come from one `HelperSettings`. Two parameters that must agree make `new` easy to call wrongly (a test passes `Some(server)` with `Ok(path)`, another `None` with `Err`). The ccache tests also rebuild the server path by hand (`tests/common/cpp.rs:157-162`), a copy of `config::sccache_socket` that can drift.
**Fix:** Pass `Result<(PathBuf, PathBuf), String>` (owner socket, server socket), or give `HelperSettings` to `new`. Optionally export the path functions for tests.

### IN-02: Only the helper is warmed; the `sccache` that the helper starts is a new file too

**File:** `crates/slicecache/src/setup.rs:321`
**Issue:** The reason for `warm` is the slow first start of a new file on macOS. The helper then starts `sccache --start-server` itself under a 5 s deadline (`start.rs`), and that binary is installed by the same copy loop and not warmed. A slow first start there gives one "did not answer" fault (the start goes on in the background, so it heals). The comment says the first ccache compile can miss; that is true for this reason as well.
**Fix:** Run `warm` for `sccache` too (it ends at once when given no arguments or `--version`), or document that only the helper is warmed.

### IN-03: A test assertion cannot fail for the reason it names

**File:** `crates/slicecache/tests/ccache_helper.rs:354-355`
**Issue:** `assert!(!late.is_finished(), "the owner serves")` is true for any thread that is still waiting on `pending()`. It fails only if the thread panicked (for example the 30 s wait for the marker), and the message does not say so. The thread is never joined, so a panic in it after the helper test ended is lost.
**Fix:** Check the marker with `wait_for_file` and assert on the `Ok(None)` answer only (already done), and drop this line or give the message "the fake owner thread panicked".

### IN-04: `cmake-front.sh` starts the timed server with a `grep -q` pipe under `pipefail`

**File:** `scripts/measure/cmake-front.sh` (the `until "$SCCACHE" --show-stats --stats-format=json | grep -qE ...` loop in `server_start`; the script sets `set -euo pipefail` at line 56)
**Issue:** `grep -q` stops at the first match; if sccache writes the JSON in more than one write, the later write gets EPIPE, sccache exits non-zero, and `pipefail` makes the whole condition false although the server answered. The loop then repeats up to 120 times and dies with "does not start". With the current single `println!` of the whole JSON this is unlikely; it is a latent fault of this idiom (the script comment about `head` already names the same hazard). Not run; judged by reading.
**Fix:** Capture first: `out=$("$SCCACHE" --show-stats --stats-format=json 2>/dev/null) && grep -qE '...' <<<"$out"`.

---

_Reviewed: 2026-12-24_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
