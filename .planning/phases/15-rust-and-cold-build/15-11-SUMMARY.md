---
phase: 15-rust-and-cold-build
plan: 11
subsystem: sccache fork (jobserver, Unix socket), slicecache sccache launcher
tags: [jobserver, scm_rights, recvmsg, unix-socket, cargo, rustc, sccache]
status: complete

requires:
  - phase: 15-rust-and-cold-build
    provides: "plan 15-07: the one-job pool of a rustc that the server runs (fork cedc5c97)"
provides:
  - "The sccache client sends cargo's pipe jobserver (two descriptors, SCM_RIGHTS) with the first bytes of the compile request; the bytes do not change"
  - "The server reads its Unix socket with recvmsg, keeps only a valid pair from the first read, and gives it only to the rustc of the first request when that is a compile"
  - "One-job fallback when no descriptors come (Windows, TCP, no pipe jobserver, older client)"
  - "The sccache server socket is `<stem>-2.sock` (request generation 2); `sccache --stop-server` also stops a server at the previous name"
affects: [15-12, RUST-02]

actuals:
  tokens: 26700    # chars/4 over the parent diff (32,833) and the fork diff (74,147)
  tasks: 3
  commits: 2       # git rev-list --count d612f3b..42ad467; the docs commits come after plan_head_after
plan_head_before: d612f3b1f60b5fb190aa41a243fa2ced0c00421e
plan_head_after: 42ad4671fc940bf96d95a4d84c9fb7b8d172b2ab

tech-stack:
  added: []
  patterns:
    - "Descriptor passing with libc::sendmsg/recvmsg; each received descriptor is an OwnedFd at once"
    - "Socket name carries the generation of the client/server requests"

key-files:
  created:
    - .planning/phases/15-rust-and-cold-build/15-11-SUMMARY.md
  modified:
    - third_party/sccache (fork 0fcace09: src/jobserver.rs, net.rs, client.rs, commands.rs, server.rs, mock_command.rs, compiler/rust.rs, test/utils.rs)
    - crates/slicecache/src/config.rs
    - crates/slicecache/src/sccache_main.rs
    - crates/slicecache/src/lib.rs
    - crates/slicecache/tests/sccache.rs
    - crates/slicecache/tests/cpp.rs
    - docs/setup.md
    - .planning/phases/15-rust-and-cold-build/15-11-PLAN.md (T-15-42)

key-decisions:
  - "Option B of the coordinator: the sccache socket gets a new name (`<stem>-2.sock`) so a new client never sends descriptors to an older server, because on macOS a plain-reading server keeps them open until it ends"
  - "The server drops its copy of the request service right after the call returns, so a C/C++ compile closes the pair at once"

requirements-completed: []  # RUST-02 stays open on purpose (plan 15-12 measures it)
---

# Phase 15 Plan 11: rustc of the sccache server uses cargo's jobserver Summary

The sccache client now sends the read and write descriptors of cargo's jobserver pipe with the first bytes of each compile request (SCM_RIGHTS on the Unix socket). The server gives them to the rustc of that compile, so that rustc takes the free jobs of the build as it does with no cache. With no descriptors, the one-job pool of plan 15-07 stays. The socket has a new name, so a new client never talks to a server of an older release.

## Commits

| Repo | Commit | Message |
|------|--------|---------|
| fork `slicecache-linked` | `0fcace0914a3caf14c4f49918c03f1ba9649ef47` | A compiler that the server runs uses the jobserver of the build (author and committer `77516945+o2alexanderfedin@users.noreply.github.com`, fast-forward from `cedc5c97`) |
| slicecache | `e4a1e67` | feat(15-11): the sccache server socket has a new name for request generation 2 |
| slicecache | `42ad467` | fix(15-11): the rustc of the sccache server uses the jobserver of cargo (pointer -> `0fcace09`; plan 15-12 builds from this commit) |
| slicecache | (this commit) | docs(15-11): complete plan |

The plan ledger `d2ec31c` is not the base any more: `git pull --rebase` put the five 15-13 commits under the 15-11 commits. `plan_head_before` is `d612f3b`, the top of the branch after the rebase.

## Results

- **End-to-end test, unchanged code (red):** `a_rustc_of_the_server_uses_the_jobserver_of_cargo` failed with `left: "0:18403941290723695613"` (build script) and `right: "0:17084747849206472321"` (rustc of the server): the server gave rustc a new pipe.
- **End-to-end test after the change:** 1 passed (macOS).
- **Fork, macOS, filtered** (`--no-default-features --lib -- build_jobserver mock_command:: jobserver:: commands::test::local_compile`): 26 passed, 0 failed, of which 8 `build_jobserver` tests (run 3 times).
- **Fork, macOS, CI command** (`cargo test --lib --locked`, default features): 904 passed, 0 failed.
- **Fork, Docker Linux** (`rust:1.100.0-bookworm`, `--cpus 4`): `cargo test --lib --locked --no-run` passed; the filtered no-default-features run: 26 passed, 0 failed, all 8 `build_jobserver` tests.
- **cargo check** of the fork with default and no default features: no new warnings. `rustfmt --edition 2024 --check` on the changed fork files: clean. Fork `Cargo.toml` and `Cargo.lock`: unchanged.
- **slicecache:** `cargo clippy --workspace --all-targets -- -D warnings`: `Finished`, no warnings of the workspace. `cargo fmt --all -- --check`: clean. Full `cargo test --workspace --locked`: 62 test binaries, 888 passed, 0 failed, 1 ignored (the existing `mdns_finds_the_peer`, which needs a network with multicast), exit 0.
- **New slicecache tests:** `a_new_client_never_uses_a_server_under_the_previous_socket_name` and the changed `stop_server_also_stops_a_server_under_the_old_socket_name`: 2 passed. `socket_names_come_from_a_fixed_hash_of_the_store_path`: passed.
- **CI:** no PR for `feature/phase-15-rust-cold-build` is open. The local CI-command run and the Docker run above are the check.

## Platform note of the plain-reader test

`build_jobserver_plain_reader_releases_the_descriptors` has a shell in a child process read the request with plain reads.
- **Linux:** the kernel releases the descriptors when the bytes that carry them are read.
- **macOS:** the kernel puts the descriptors into the process of the reader, where they stay open until that process ends. A Python check showed two new descriptors in the reader after a plain `read()`, and no EOF on the pipe while the reader lived.

So an older server on macOS would keep two of cargo's pipe descriptors for each compile. Decision B of the coordinator makes that case unreachable: the socket of this release is `<stem>-2.sock` (`config::SERVER_GENERATION`). A new client never connects to the previous name (`config::previous_sccache_socket`). `sccache --stop-server`, which setup runs, stops a server there within the 4.5 s limit. T-15-42 in the plan says this.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A cut control part closed descriptor 0 on macOS**
- **Found during:** Task 2 (option B rework). A shell child of another test printed "read: read error: 0: Bad file descriptor".
- **Issue:** with `MSG_CTRUNC`, macOS keeps the whole `cmsg_len`. The receive code read a ninth number past the numbers that came; the zeroed buffer gave 0, and its `OwnedFd` closed the stdin of the process.
- **Fix:** read only the numbers inside the returned `msg_controllen`. Regression check in `build_jobserver_other_descriptors_are_dropped`: descriptor 0 has the same state before and after the nine-descriptor case (red without the fix: "the read closed descriptor 0").
- **Commit:** fork `0fcace09`.

**2. [Rule 4 - decided by the coordinator] Older servers on macOS keep the descriptors**
- **Found during:** Task 2. The plan said an old server drops the descriptors in the kernel. That holds on Linux and is false on macOS (see the platform note).
- **Decision:** option B. New socket name `<stem>-2.sock`, also for a server without a config. `stop_old_servers` stops the servers at the 0.4.0 name and at the previous name, with the time limit of the stop. When only an old server ran, the stop waits for its end. New test in `tests/cpp.rs`.
- **Commit:** `e4a1e67`.

**3. [Rule 1 - Bug] Test fixes found on the way**
- On macOS each end of a pipe has its own `st_ino`, so the kept-pair test compares the write end with the write end of the pool.
- A tokio timeout was made outside the runtime.
- dash (`/bin/sh` on Debian) cannot redirect descriptors above 9, so the child scripts open the pool through `/dev/fd`.

**4. [Rule 2] The pair drops at once for a compile that is not rustc**
- `bind` drops its copy of the request service as soon as the call returns. So only the rustc compile keeps the pair, as the plan says ("Other compiler kinds drop it").

**5. docs/setup.md**
- The bullet has the text of the plan, plus one sentence: after an update, `slicecache setup` (or `sccache --stop-server`) stops the server of the old release, which listens on another socket.

### Test-first record (Task 2)

Of the new tests, only `build_jobserver_other_descriptors_are_dropped` failed on the Task 1 code, at "two descriptors of a file". The keep rule of Task 1 only counted the descriptors. The other failures of the first run were the test bugs of item 3 and the macOS plain-reader result.

## Known Stubs

None.

## Threat Flags

None outside the threat model. T-15-42 is updated (see above).

## Self-Check: PASSED

- Fork commit `0fcace09` is on `origin/slicecache-linked`; slicecache commits `e4a1e67` and `42ad467` are on HEAD and on `origin/feature/phase-15-rust-cold-build`.
- Grep criteria: end-to-end test 1, `struct BuildJobserver` 1, log text 1, `fn build_jobserver_` 11 (criterion >= 8: 8 tests and 3 `build_jobserver_slot` functions), `MSG_CMSG_CLOEXEC` 2, `MSG_CTRUNC` 3, `shared_jobserver_has_no_free_token` 1, setup note 1 and old note 0.
