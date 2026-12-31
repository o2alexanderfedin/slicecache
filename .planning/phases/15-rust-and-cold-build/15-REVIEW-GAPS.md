---
phase: 15-rust-and-cold-build
reviewed: 2026-12-31T00:00:00Z
depth: deep
files_reviewed: 18
files_reviewed_list:
  - third_party/sccache/src/client.rs
  - third_party/sccache/src/commands.rs
  - third_party/sccache/src/compiler/rust.rs
  - third_party/sccache/src/jobserver.rs
  - third_party/sccache/src/mock_command.rs
  - third_party/sccache/src/net.rs
  - third_party/sccache/src/server.rs
  - third_party/sccache/src/test/utils.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/cpp.rs
  - crates/slicecache/tests/sccache.rs
  - docs/setup.md
  - scripts/measure/lib.sh
  - scripts/measure/profile.sh
  - scripts/measure/rust-matrix.sh
  - scripts/measure/test-lib.sh
findings:
  critical: 0
  warning: 5
  info: 6
  total: 11
  necessity: 0
status: issues_found
fix_status: all_fixed
---

# Phase 15: Code Review Report (gap closure)

**Reviewed:** 2026-12-31
**Depth:** deep
**Files Reviewed:** 18
**Status:** issues_found

## Fix status

All 11 findings are fixed (2026-12-31). Fork commits are on `o2alexanderfedin/sccache` branch `slicecache-linked`. The parent commits are on `feature/phase-15-rust-cold-build`, with the submodule pointer bump `6707038`.

| Finding | Status | Commits |
|---------|--------|---------|
| WR-01 | fixed | fork `b0c047ac` |
| WR-02 | fixed | fork `7a6032d9` |
| WR-03 | fixed | `73ae664` |
| WR-04 | fixed | `97dd02f`, `d471e3d` |
| WR-05 | fixed | fork `b0c047ac`, `0be62467` |
| IN-01 | fixed | fork `b0c047ac` |
| IN-02 | fixed (Linux and Android; no check is possible on macOS and the BSDs) | fork `0dd08409` |
| IN-03 | fixed | fork `aa36b0d8` |
| IN-04 | fixed (not built on the BSDs or illumos here) | fork `a9b094e9` |
| IN-05 | fixed | `566c942`, `82e52a0` |
| IN-06 | fixed | `cec5322` |

Verification, all in the main checkout of this worktree:

- Fork, macOS: `cargo test --locked` (all 905 lib tests and the integration tests pass). `cargo clippy --all-targets -- -D warnings` fails on 4 lints in `src/util.rs`, `src/cache/multilevel.rs`, `src/cache/readonly.rs` and `src/compiler/preprocessor_cache.rs`. These files are the same at `0fcace09`, so the base fails too; they are not changed here.
- Fork, Docker Linux (`rust:1.100.0-bookworm`, 4 CPUs): the changed tests (`cargo test --locked --lib jobserver` and `net::`) pass, 18 and 3 tests. On Linux the mixed pipe ends of IN-02 are refused.
- Workspace, macOS: `cargo test --workspace --locked` (890 passed, 0 failed, 1 ignored), `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo fmt --all --check` pass. Each new test of WR-03, WR-04 and WR-05 was also run on the code before its fix, and failed there. The stop tests (`the_stop_waits*`, `a_failed_stop_run*`, `*previous_release*`, `*socket_name`) passed 8 runs in a row.
- `bash scripts/measure/test-lib.sh`: all 341 cases pass. The changed `edit_rebuild` cases (a partial rebuild, 0 units, no log, a full rebuild) were also run directly with stub `build` and `row`, because test-lib.sh replaces `rust-matrix.sh` with a stub.

## Summary

Scope:

1. The fork `third_party/sccache` from `5c9481ef` to `0fcace09`. This is the jobserver (the token pipe of the build) for each rustc. The client sends the two pipe descriptors of cargo with the compile request (SCM_RIGHTS on the Unix socket). The server reads them with `recvmsg` and gives them to rustc.
2. `crates/slicecache` and `docs/setup.md` since `2876c99`: the socket name `<stem>-2.sock`, and the stop of a server on the previous name.
3. `scripts/measure` since `2876c99`.

Branch `feature/phase-15-rust-cold-build` at `dbf214b`.

The fd (file descriptor) code is careful. All received descriptors become an `OwnedFd` at once. The send buffer has the correct size and alignment. Partial `sendmsg` writes continue with `write_all`. `EINTR` is retried on send. `EAGAIN` on the non-blocking server socket goes back to tokio correctly. On Linux, `MSG_CMSG_CLOEXEC` removes the fork/exec window. The keep rule (first read only, exactly two FIFOs, correct access modes, `Compile` only) agrees with `server.rs:1358-1362`. The `pre_exec` closure calls only `fcntl`. The `Acquired` value holds the `Arc<BuildJobserver>` until the child is reaped. All compile tasks use `AbortOnDropHandle`, so the descriptors close when the client goes away.

Main concerns:

- **macOS:** when the control part is cut (`MSG_CTRUNC`), the descriptors past the buffer stay open in the server. They do not close and they do not have close-on-exec. This was measured on this machine (WR-01). The test for this case cannot see the leak (WR-05).
- **The client can send its own private pool.** The client makes its private jobserver pipe before it reads the environment. When the descriptors that the environment names are closed, the new pipe can get the same numbers (WR-02).
- **Update without setup:** a previous-generation server keeps the store, and the new server runs with no cache. With a group key this does not end (WR-03).

Ways of the check:

- The macOS leak was measured with a Python `socketpair` probe on Darwin 25.2. There is no Rust test run for it.
- The Linux and Windows statements come from a read of the code. They were not built or run here, because no Windows target and no Linux host were available.
- These claims were checked and are not findings: `jobserver-0.1.35` `windows.rs` accepts `Client::new(0)` (it makes a semaphore with one slot and takes it). Rust binaries ignore SIGPIPE, so `SEND_FLAGS = 0` on macOS is safe.
- `scripts/measure/test-lib.sh` ran: all 341 cases pass.
- `recvmsg` `EINTR` is not a finding: the socket is non-blocking, and tokio's own read path does the same.

## Warnings

### WR-01: macOS keeps the descriptors past a cut control part open in the server

**File:** `third_party/sccache/src/net.rs:228-233`, `third_party/sccache/src/net.rs:306-346`
**Issue:** The receive buffer has room for `MAX_FDS = 8` descriptors (`CMSG_SPACE(32)` = 44 bytes on macOS). XNU (the macOS kernel) puts all descriptors of the message into the process table first. Then it copies the control part and cuts it. The descriptors past the buffer are open in the server, and no code knows their numbers. The comment at lines 226-227 ("the read drops all") and the fix at line 334 do not close them. The fix only stops a read of garbage numbers. Measured on this machine (Darwin 25.2) with the same 44-byte buffer:

| Sent | Received | Left open in the receiver | FIFO | Close-on-exec |
|------|----------|---------------------------|------|---------------|
| 9    | 8        | 1                         | yes  | no            |
| 10   | 8        | 2                         | yes  | no            |
| 200  | 8        | 192                       | yes  | no            |

Each connection can thus put about 250 descriptors in the server for all of its life. These descriptors do not have close-on-exec, so each child that the server starts later gets them too (rustc, cc, the linker). A program that connects to the socket can use up the descriptor limit of the server. Then accept, store files and spawns fail. In slicecache only the same user can connect: `usable`/`own_private_dir` (`crates/slicecache/src/sccache_main.rs`) refuse a socket folder that other users can open. The bare fork gives no such guarantee. The sccache client sends exactly two descriptors, so a normal build does not cause the leak. A buggy or hostile process of the same user can cause it.
**Fix:** Make the receive buffer large enough that the kernel never cuts it. Linux allows at most 253 descriptors per message (`SCM_MAX_FD`). XNU limits control data to `MCLBYTES` (2 KiB) after its expansion. A 4 KiB buffer covers both. Keep `MAX_FDS` only for the send side:

```rust
/// Room for the control part of any SCM_RIGHTS message that the kernel accepts
/// (Linux SCM_MAX_FD = 253; XNU limits control data to MCLBYTES), so `recvmsg`
/// never cuts it. On macOS a cut leaves the cut descriptors open in this process.
#[repr(C, align(8))]
struct RecvControlBuffer([u8; 4096]);
// recv_with_fds: msg.msg_controllen = size_of::<RecvControlBuffer>() as _;
```

Then treat `MSG_CTRUNC` as "should not occur", and log it at `warn!`.

**Fix status:** fixed (fork `b0c047ac`). The control buffer of `sendmsg`/`recvmsg` is 4 KiB, so the kernel does not cut the control part; a cut (`MSG_CTRUNC`) is logged at `warn!`. Each received descriptor gets close-on-exec before the next one is taken, and each one that is not kept closes. Test: `build_jobserver_other_descriptors_are_dropped` sends 9 and 32 descriptors.

### WR-02: The client can send its own private jobserver as the jobserver of the build

**File:** `third_party/sccache/src/commands.rs:1097`, `third_party/sccache/src/client.rs:62`, `third_party/sccache/src/jobserver.rs:353-362`
**Issue:** `commands.rs:1097` calls `Client::new()` before the connection. This calls `jobserver::Client::new(num_cpus)`, which makes a pipe with `num_cpus` tokens. A new pipe gets the lowest free descriptor numbers. `request_compile` (`client.rs:62`) then calls `pipe_jobserver_of_env()`. This function checks only that the numbers in `CARGO_MAKEFLAGS`/`MAKEFLAGS` are open and are FIFOs. The numbers can be in the environment while the descriptors are closed. For example, GNU make 4.2-4.3 closes the jobserver descriptors for a recipe with no `+`, but `MAKEFLAGS` still names `--jobserver-auth=3,4`. Then the private pool pipe gets exactly 3 and 4, in read/write order. The client sends that pipe. The server keep rule accepts it, because it is a correct pipe pair. For a rustc that make runs directly through sccache, the server rustc then gets `num_cpus` free tokens for each compile. This is the oversubscription that the change prevents. For a C/C++ compile the server drops the pair (`server.rs:1708`), so there is no effect.
**Fix:** Read and check the jobserver of the environment before the process makes any descriptor. For example, call `pipe_jobserver_of_env()` first in the compile branch, before `Client::new()`, and give the result to `request_compile`. Another way is to make the private pool only on the local-compile path. As a second guard, `pipe_jobserver_of_env` can refuse descriptors that have `FD_CLOEXEC` set. Inherited jobserver descriptors never have it, and the pipe of `jobserver::Client::new` always has it.

**Fix status:** fixed (fork `7a6032d9`). The compile path reads the jobserver descriptors of the environment first, before it makes any descriptor, and gives them to the connection (`ServerConnection::send_build_jobserver`). Also, a named descriptor with close-on-exec is refused: an inherited descriptor never has it. Test: `build_jobserver_env_names_only_inherited_pipes`. The end-to-end test `a_rustc_of_the_server_uses_the_jobserver_of_cargo` passes, so the pipe of cargo is still sent.

### WR-03: After an update with no setup, the new server has no store while the old server keeps it

**File:** `crates/slicecache/src/config.rs:444-458`, `crates/slicecache/src/sccache_main.rs:84`, `crates/slicecache/src/sccache_main.rs:102`
**Issue:** Before this change, a new client after an update used the server that already ran. Now a new client connects only to `<stem>-2.sock`. The previous-generation server keeps the lock of the store and of `<stem>.crsh`. The first build after the update starts a new server, and this server opens no store: all compiles are misses and nothing is stored. Only `--stop-server` stops the old server (`sccache_main.rs:84`). With no group key, the old server ends after its idle time (10 min). With a group key, `SCCACHE_IDLE_TIMEOUT=0` is set (`sccache_main.rs:102`), so the old server never ends. The cache stays off until the user runs `slicecache setup`. The user gets no message about it. `docs/setup.md:31` tells the user to run setup, but an update that only replaces the binary does not do it.
**Fix:** Stop the old servers also on the server-start path, not only on `--stop-server`. For example, call `stop_old_servers` (or a version with no wait) before `run_server_process`, or in the server when `StoreFolder::in_use` is true at its start. At least make the server with no store say why in each `CompileFinished` warning or in `--show-stats` ("the store is in use by the server of an older release; run `slicecache setup`").

**Fix status:** fixed (`73ae664`). The server stops the servers on the older socket names of its store when it makes its storage. It uses the same quiet stop runs and the same 4.5 s limit as `--stop-server`, on a thread of its own. The late cache takes the store when it is free. Tests: `a_new_server_stops_the_server_of_the_previous_release_and_gets_the_store` (cpp_faults.rs), and `a_new_client_never_uses_a_server_under_the_previous_socket_name` (cpp.rs) now checks that the stop is the only request that the old server gets. The cpp_faults.rs test failed on the code before WR-03 (`puts is not 0`). The final form of the cpp.rs test failed on the code of `97dd02f`, which has WR-04 but not WR-03 (`the new server sent no stop`). After an update, the first new server thus stops a running server on the previous socket name of its store, also an installed one.

### WR-04: `--stop-server` can return while the old server still has the store, and a slow old server takes the time of the current stop

**File:** `crates/slicecache/src/sccache_main.rs:222-250`, `crates/slicecache/src/sccache_main.rs:279-308`
**Issue:** Trace of the documented update case, where a previous-generation server and a current server both listen:

1. `stop_old_servers` stops the old server and waits only for the stop run (the reply). Then it returns its pid.
2. `stop_and_wait_for_the_end` finds the current listener, so it does not use `old` (it uses `old` only in the branch at line 287). It waits on the current pid (line 305). The loop at line 328 ends when the current server ends. The current server never had the store, so it ends fast. The old server can still sync for up to `END_OF_SERVER` (2 s) with the lock held, so `--stop-server` exits while the store is in use. The doc comment of the function says the opposite.
3. All stops share one `END_LIMIT` (4.5 s) from `start`. When the old server answers late, `wait_for_the_run` uses the full budget on it. Then the current stop run is killed on its first `try_wait` (line 259), the current server gets no stop, and the exit code is 1.
4. When two old servers (the 0.4.0 name and the previous name) both listen, the function returns only the last pid (line 246).

**Fix:** Collect all old pids. Give them to `stop_and_wait_for_the_end`, and wait in one loop until each pid has ended or the store is free. Start each stop run first, and wait for all of them together, so that one slow server does not use the budget of the others:

```rust
fn wait_for_the_end(pids: &[Pid], store: &Path, start: Instant) {
    while pids.iter().any(|p| rustix::process::test_kill_process(*p).is_ok())
        && StoreFolder::in_use(store)
    { /* same limit and message as now */ }
}
```

**Fix status:** fixed (`97dd02f`, test `d471e3d`). All stop runs (old and current) start first and share one budget (4.5 s from the start, 5 s in total). The wait ends only when each signalled server has ended or the store is free. All pids are kept, and the exit code is the code of the current stop run. Test: `the_stop_waits_for_an_old_server_that_still_has_the_store`. Its fake old server listens only after the current server has started, so only `--stop-server` stops it (with WR-03 the current server stops it at its start). The test failed on the code before WR-04.

### WR-05: `TestPool::assert_closed` cannot see an open copy of the read end, so the leak test passes with a leak

**File:** `third_party/sccache/src/test/utils.rs:327-348`, `third_party/sccache/src/net.rs:728-740`
**Issue:** `assert_closed` drops the write end of the test and waits for EOF. This shows only that no copy of the **write** end is open. In `build_jobserver_other_descriptors_are_dropped`, the descriptor list `nine` is `[r, w, r, w, r, w, r, w, r]`. On macOS the 9th descriptor (a read end) stays open in the test process (WR-01), and `pool.assert_closed(2)` at line 740 still passes. The doc comment says "The server stream closes at once all descriptors that are not the two ends of a pipe", and on macOS the test does not prove this. All other `assert_closed` calls have the same gap for the read end.
**Fix:** Count the open descriptors before and after (`/dev/fd` on macOS, `/proc/self/fd` on Linux) in the tests that send descriptors. Assert an equal count. Alternatively, make the 9th descriptor a write end, so that `assert_closed` sees it. The count is the stronger check.

**Fix status:** fixed (fork `b0c047ac`, `0be62467`). `TestPool::assert_closed` now also checks with `/dev/fd` (macOS) or `/proc/self/fd` (Linux) that no descriptor of the test process has the `(dev, ino)` of an end of the pool. The check counts only this pipe, so tests in other threads have no effect on it. On the old 128-byte buffer, the test failed on macOS (`descriptors [60] of this process are an end of the pool`).

## Info

### IN-01: macOS close-on-exec window after `recvmsg`

**File:** `third_party/sccache/src/net.rs:348-359`
**Issue:** macOS has no `MSG_CMSG_CLOEXEC`. A received descriptor has no close-on-exec until the `fcntl` at line 357. In that window, a child that another server thread starts (std uses `posix_spawn` when there is no `pre_exec`, and `posix_spawn` keeps all descriptors that do not have close-on-exec) gets a copy of the cargo pipe ends. The copy stays open for the full life of that child, for example a rustc or cc of another build. The child does not know the numbers, so it takes no tokens. The only effect: the pipe of that build stays open after cargo ends, until the child ends. The result of `fcntl` is not checked. A failed `F_SETFD` leaves the descriptor open for each later child.
**Fix:** Accept and record this in the comment (no portable fix exists on macOS). Log a `warn!` when `F_GETFD`/`F_SETFD` fails. On failure, drop the descriptor instead of keeping it.

**Fix status:** fixed (fork `b0c047ac`). The window on macOS is now written in the comment of `recv_with_fds`. A failed `F_GETFD`/`F_SETFD` logs a `warn!` and closes the descriptor, and the read then keeps no jobserver.

### IN-02: `keep` accepts the read end of one pipe and the write end of another

**File:** `third_party/sccache/src/net.rs:383-391`
**Issue:** The rule checks "both FIFOs, correct modes". It does not check "same pipe". With two different pipes, rustc takes tokens from one pool and gives them back to the other. The sccache client always sends what cargo named, so this needs a wrong environment or a hostile peer of the same user.
**Fix:** On Linux, compare `(st_dev, st_ino)` of the two ends (a pipe has one inode). On macOS each end has its own inode (see `TestPool::write_identity`), so record that no check is possible there.

**Fix status:** fixed (fork `0dd08409`). On Linux and Android, `keep` compares `(st_dev, st_ino)` of the two ends. On macOS and the BSDs each end has its own inode, so there is no check there (written in `one_pipe`). The test records both results.

### IN-03: `names_fifo` and `pipe_jobserver_auth` read mixed flags in different ways

**File:** `third_party/sccache/src/jobserver.rs:379-401`
**Issue:** `names_fifo` is true if **any** argument is `--jobserver-auth=fifo:`. `pipe_jobserver_auth` takes the **last** `--jobserver-auth=` value. For `--jobserver-auth=fifo:/x --jobserver-auth=3,4`, the client sends the pipe 3,4. The server path at `mock_command.rs` then sees a fifo jobserver (`names_fifo_jobserver`) and keeps the environment of the client as it is. That environment names descriptors that the child does not have, and the received pipe is not used. The `jobserver` crate uses the last value, so the "any" rule is the odd one. This was already in the code before, but the new code now depends on both rules.
**Fix:** Make `names_fifo` use the same last-value rule as `pipe_jobserver_auth` (one parser for both).

**Fix status:** fixed (fork `aa36b0d8`). One parser (`jobserver_auth`, the rule of the `jobserver` crate: the last value wins) is used by `names_fifo`, `pipe_jobserver_auth` and `mock_command::names_fifo_jobserver`.

### IN-04: The other BSDs take the slow path for close-on-exec and SIGPIPE

**File:** `third_party/sccache/src/net.rs:249-252`, `third_party/sccache/src/net.rs:290-293`
**Issue:** FreeBSD, NetBSD, OpenBSD and illumos have `MSG_CMSG_CLOEXEC`, and FreeBSD/NetBSD/OpenBSD have `MSG_NOSIGNAL`. The `cfg` gates give them only to Linux and Android, so these systems get the IN-01 window too.
**Fix:** Widen the `cfg` to `any(target_os = "linux", "android", "freebsd", "netbsd", "openbsd", "dragonfly", "illumos", "solaris")` for `RECV_FLAGS`, and do the same for `SEND_FLAGS` where `MSG_NOSIGNAL` exists.

**Fix status:** fixed (fork `a9b094e9`). `MSG_CMSG_CLOEXEC` on FreeBSD, DragonFly, NetBSD, OpenBSD and illumos; `MSG_NOSIGNAL` on these and Solaris (the targets that libc 0.2.191 has the constants for). Not built on these targets here.

### IN-05: `edit_revert` removes all local changes in the edited file and gives it a new mtime

**File:** `scripts/measure/rust-matrix.sh:232-238`
**Issue:** `git checkout -- "$EDIT_FILE"` removes all uncommitted changes in the file, not only the line that the script added. It also changes the mtime of the file, so the next build in the same target folder compiles that crate again. `src_prepare` uses `checkout -qf` of a tag, so the tree has no other changes today. The behavior is still not written down.
**Fix:** Remove only the added line (copy the file first, and on revert move the copy back, which also keeps the mtime). Or write the current behavior in the comment.

**Fix status:** fixed (`566c942`, `82e52a0`). The edit loop copies the file outside the source tree (`$WORK/tmp`) and writes the copy back. Other changes in the file stay. The file gets a new mtime on purpose: the target folder holds the outputs of the edit, so the next build there must compile that crate again.

### IN-06: An edit rebuild that compiled 0 units passes the check

**File:** `scripts/measure/rust-matrix.sh:559`, `scripts/measure/rust-matrix.sh:565-578`
**Issue:** `[ "${units:-0}" -lt "$full" ]` passes when the rebuild compiled 0 units, or when the log is missing (`units_of` then prints nothing). This can occur if `edit_file` chose a member that the default build does not compile. The row is then stored as a valid edit measurement of a no-op build.
**Fix:** Also require `units -ge 1`, and fail when the log is missing:
`[ -n "$units" ] && [ "$units" -ge 1 ] && [ "$units" -lt "$full" ] || die ...`.

**Fix status:** fixed (`cec5322`). The edit rebuild must have a log, compile at least one unit, and compile fewer units than the full build. The row is written only after these checks.

---

_Reviewed: 2026-12-31_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: deep_
