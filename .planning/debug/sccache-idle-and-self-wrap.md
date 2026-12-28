---
status: investigating
trigger: "Fix two bugs in the slicecache sccache fork (third_party/sccache, branch slicecache-linked), found by .planning/debug/setup-tests-under-load.md: (1) ccache-helper and `slicecache stats` requests to the linked sccache server do not reset its idle timer; (2) a copy of our `sccache` under another file name (e.g. `sccache1`) acts as a compiler wrapper because of its name, sends compiles of itself to the server, and waits forever."
created: 2026-12-28T10:00:00Z
updated: 2026-12-28T10:00:00Z
---

## Current Focus

hypothesis: |
  (1) The idle timer of the sccache server (ShutdownOrInactive in third_party/sccache/src/server.rs) starts again only on a ServerMessage::Request, and only SccacheService::call() sends one. The CRSH socket and the slicecache HTTP socket are served by slicecache code (sccache_main.rs open()) that has no handle to that channel.
  (2) cmdline::try_parse(): when the file stem of argv[0] is not "sccache", it inserts "sccache" in front of the arguments also when PATH has no other program of that name. Then the compiler is this program itself; the server probes it, the probe is again a wrapper run, and so on.
test: |
  (1) integration test: the linked sccache server with SCCACHE_IDLE_TIMEOUT=10 gets only CRSH frames, then only `slicecache stats` calls, each for 1.5 idle times; it must run all that time, then end after the requests stop.
  (2) fork test: a symbolic link `sccache1` to sccache, PATH without another `sccache1`, an overlong SCCACHE_SERVER_UDS (no server can start) and no local fallback: `sccache1 --version` must print the version of sccache.
expecting: (1) red: the server ends about 10 s after its start. (2) red: exit status not 0, "sccache: error" (it tried to compile itself).
next_action: ask the advisor about the plan, then write the failing integration test for (1)

## Symptoms

expected: |
  (1) every request that the linked sccache server serves (ccache helper get/put/exists/remove, `slicecache stats`) starts its idle time again.
  (2) a copy of sccache under another name with no other program of that name on PATH acts as sccache or fails fast; it never sends a compile of itself to the server.
actual: |
  (1) only sccache compile (and other sccache protocol) requests reset the idle time. Evidence in setup-tests-under-load.md (slc-zYF0Kr): server idle end exactly 60 s after its start although ccache used it through CRSH.
  (2) in the earlier debug run, copies `sccache1`/`sccache2` run with `--version` sent compiles of themselves to the real server of the user; 32 + 33 probe processes waited about 66 minutes.
errors: "(1) none: the server logs 'shutting down due to being idle or request'. (2) no error: the processes wait for ever."
reproduction: "(1) start the linked server with SCCACHE_IDLE_TIMEOUT=N, send only CRSH frames or stats calls, the server ends N s after its start. (2) copy sccache to sccache1 (not on PATH), run sccache1 --version."
started: "(1) since the CRSH socket moved into the sccache server. (2) upstream behavior (mozilla/sccache main has the same code in cmdline.rs)."

## Eliminated

## Evidence

- timestamp: 2026-12-28T10:00:00Z
  checked: knowledge base
  found: no .planning/debug/knowledge-base.md; resolved sessions are put-errors-under-load.md and setup-tests-under-load.md. The second is the source of both bugs (open_defect and open_defect_2).
  implication: no known-pattern candidate beyond the source record

- timestamp: 2026-12-28T10:00:00Z
  checked: third_party/sccache/src/server.rs (ShutdownOrInactive, SccacheService::call, start_server, StorageFactory)
  found: the idle sleep is reset only on ServerMessage::Request from the mpsc channel. The only sender is SccacheService::tx, used in call() for each sccache protocol request. StorageFactory is FnOnce(&Config, &Handle) and gets no handle to the channel. The channel is made in SccacheServer::with_listener, after the storage factory ran.
  implication: slicecache code that serves the CRSH and HTTP sockets cannot reset the idle time; a fork change must give the storage a handle

- timestamp: 2026-12-28T10:00:00Z
  checked: crates/slicecache/src/sccache_main.rs open(), daemon::serve_crsh, slicecache-crsh Server/CacheBackend, http.rs
  found: CRSH requests go Server -> Backend (CacheBackend) -> Cache; remove and info do not reach the Cache. HTTP /entry get/put and /stats go to the Cache (get, put, stats).
  implication: a hook on the Cache alone misses CRSH remove and info; the hook must be on the CRSH Backend and on the Cache of the HTTP front

- timestamp: 2026-12-28T10:00:00Z
  checked: third_party/sccache/src/cmdline.rs try_parse(), and the same function on mozilla/sccache main (gh api)
  found: identical in both. Under another name, it searches PATH for that name, skips paths whose canonical path is this program, and uses the first other one as the compiler. It inserts "sccache" in front of the arguments also when none is found, so args[0] (this program) stays the compiler. With no PATH at all it inserts nothing and acts as sccache.
  implication: root cause of (2) is in the fork and in upstream; the fix is to act as sccache when no other program is found, as with no PATH

- timestamp: 2026-12-28T12:00:00Z
  checked: RED run of the new tests ccache_frames_keep_the_sccache_server_alive and stats_calls_keep_the_sccache_server_alive (crates/slicecache/tests/ccache_helper.rs; server as a child with SCCACHE_IDLE_TIMEOUT=30, load 150 to 160)
  found: both FAILED in 42.8 s. CRSH test - 57 frames (put/get/exists/remove every 0.5 s) were served, then "Broken pipe" on request 57; server log "server started 11:58:35", "shutting down due to being idle or request 11:59:05" = exactly 30 s after the start. Stats test - `slicecache stats` answered every 0.5 s, then "no slicecache daemon listens"; the same 30 s idle end.
  implication: hypothesis (1) confirmed by direct observation. Neither CRSH frames nor stats calls reset the idle time; the server ends at start + idle with requests all that time.

- timestamp: 2026-12-28T12:05:00Z
  checked: the fork builds its own `sccache` binary; with the shared CARGO_TARGET_DIR it would replace target/debug/sccache, which the slicecache tests run as the linked program
  found: the fork tests are built in third_party/sccache/target (an APFS clone of the main checkout's fork target), never in the shared target
  implication: a plain upstream sccache never stands in for the linked one in the slicecache tests (a plain one would use port 4226)

- timestamp: 2026-12-28T12:08:00Z
  checked: RED run of the new fork tests test_renamed_sccache_not_on_path_is_sccache and test_renamed_sccache_alone_on_path_is_sccache (tests/sccache_args.rs: symbolic link `sccache1` to sccache, PATH = an empty folder or only the folder of the link, SCCACHE_SERVER_UDS of 200 bytes so no server can start, no SCCACHE_IGNORE_SERVER_IO_ERROR so no local run)
  found: both FAILED in 5.7 s: `sccache1 --version` exited 2 with "sccache: error: path must be shorter than SUN_LEN". A `--version` of sccache never opens the server socket; this run did, because it took itself for the compiler.
  implication: hypothesis (2) confirmed. With a usable socket (the earlier debug run), the same run sends a compile of itself to the server, and the probe of the server repeats it.

- timestamp: 2026-12-28T12:10:00Z
  checked: fork GREEN after the fix - test_renamed_sccache_not_on_path_is_sccache, test_renamed_sccache_alone_on_path_is_sccache, and the server tests of src/test/tests.rs with the new test_server_activity_resets_idle_timeout (load 136)
  found: 2 of 2 and 7 of 7 pass
  implication: the cmdline fix makes a renamed copy with no other program of its name act as sccache; an Activity report resets the idle time of a server

- timestamp: 2026-12-28T12:12:00Z
  checked: mutant of the fix site - Activity::report() made a no-op
  found: test_server_activity_resets_idle_timeout FAILED: "the server ended 3.09s after the first report"; restored
  implication: the fork unit test kills the mutant at the fix site

- timestamp: 2026-12-28T12:19:00Z
  checked: slicecache GREEN - KeepAlive unit tests (2 of 2), then ccache_frames_keep_the_sccache_server_alive and stats_calls_keep_the_sccache_server_alive (load 170 -> 127)
  found: both pass in 93.7 s: the server ran 45 s with only CRSH frames or only stats calls, then ended after its idle time (30 s) with no request
  implication: hypothesis (1) fixed end to end through the linked server

- timestamp: 2026-12-28T12:21:00Z
  checked: new guard test sccache_under_another_name_with_no_such_program_is_sccache (crates/slicecache/tests/cpp.rs): a symbolic link `sccache1` to the linked sccache in a sandbox, SCCACHE_IGNORE_SERVER_IO_ERROR=0, `--version`
  found: passes in 5.9 s: stdout "sccache ...", no server socket for the sandbox store
  implication: the linked program gets the fork fix. Not run red on purpose: before the fix it starts probe chains in the sandbox server; the fork tests showed the red of the same code path safely.

- timestamp: 2026-12-28T12:22:00Z
  checked: other ways in which sccache can run itself as the compiler (by reading cmdline.rs, commands.rs, compiler.rs)
  found: (a) `sccache <copy of sccache>`: the probe runs the copy, which now acts as sccache, fails on `-vV` and ends; no loop. (b) two copies (not links) of sccache under the same name, both on PATH: each finds the other one as "the next program", so they still call each other through the server. Links to one file are skipped, because the canonical path is the same. upstream sccache has the same limit, and ccache too (it detects only links to ccache). A program cannot know cheaply that another file is a copy of it; a guard through a variable would also stop real nested wrappers (nvcc runs a wrapped gcc).
  implication: (b) is not fixed here; it needs a deliberate setup with two copies of one name. Recorded as a known limit.

- timestamp: 2026-12-28T12:25:00Z
  checked: `cargo clippy --workspace --all-targets` with the shared target folder
  found: "missing field `pending_log` in initializer of `slicecache_core::Parts`" in crates/slicecache-store-slicefs/tests/engine.rs - a field that this checkout does not have. The dep-info files of path crates in the shared target hold relative paths (crates/...), and their artifact names do not depend on the checkout, so a build of another checkout (a newer develop) wrote slicecache_core there later than the sources of this checkout, and cargo took it as fresh.
  implication: the shared target can mix crates of two checkouts. The verification runs again in a private target of this worktree (an APFS clone of the shared one, with all sources of the workspace and the fork touched, so each of them compiles again from this checkout).

- timestamp: 2026-12-28T12:50:00Z
  checked: fork checks in its own target (third_party/sccache/target) - cargo fmt --check; the CI clippy command (clippy --locked --all-targets -- -D warnings -A unknown-lints -A clippy::type_complexity -A clippy::new-without-default); cargo test --lib --test sccache_args; tests/system.rs test_symlinked_exe with a sandbox HOME and TMPDIR and PATH=~/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin
  found: fmt clean. clippy found one needless borrow in the new test (`&*helpers::SCCACHE_BIN`), fixed; then clean. lib 778 passed, sccache_args 12 passed, test_symlinked_exe passed (a link named like a compiler on PATH still wraps the real one). No fork server left after the runs.
  implication: the fork change keeps the wrapper of a real compiler, and all fork unit tests pass

- timestamp: 2026-12-28T12:35:00Z
  checked: main workspace `cargo clippy --workspace --all-targets -- -D warnings` in the private target
  found: exit 0 (the earlier pending_log error is gone, so it came from the mixed shared target)
  implication: clippy clean

## Resolution

root_cause: |
  (1) The sccache server ends when no request came for SCCACHE_IDLE_TIMEOUT. Only SccacheService::call() (sccache protocol requests) sends ServerMessage::Request, which starts the idle time again. The linked server also serves ccache frames (CRSH socket) and `slicecache stats`/`put`/`get` (socket of slicecache), but that code runs in slicecache and had no handle to the channel: the StorageFactory got only the config and the runtime, and the channel was made after the storage.
  (2) cmdline::try_parse() takes a program whose name is not "sccache" for a wrapper of the program of that name, and inserted "sccache" in front of the arguments also when PATH had no other program of that name. The compiler was then the program itself: it sent a compile of itself to the server, the server probed it (`-vV`), the probe did the same, and so on until all compile slots of the server waited. upstream (mozilla/sccache main) has the same code.
fix: |
  (1) fork: server::Activity (a sender of the message channel; report() sends ServerMessage::Request as call() does). start_server makes the channel before the storage and gives the StorageFactory an Activity (new third argument); SccacheServer::with_channel builds the server on that channel; with_listener keeps its signature; SccacheServer::activity() for tests. slicecache: keep_alive::KeepAlive wraps the CRSH Backend (get, put, remove, exists, info) and the Cache of the HTTP front (get, put, stats) and calls the pulse (Activity::report) at the start of each request; sccache_main::open() uses it; daemon::serve_crsh takes a Backend.
  (2) fork: insert "sccache" only when another program of that name is found. With none, the program acts as sccache, as it already did with no PATH.
verification: |
  RED before each fix and GREEN after it (see Evidence). Full runs follow in the private target.
files_changed:
  - third_party/sccache/src/server.rs
  - third_party/sccache/src/lib.rs
  - third_party/sccache/src/cmdline.rs
  - third_party/sccache/src/test/tests.rs
  - third_party/sccache/tests/sccache_args.rs
  - crates/slicecache/src/keep_alive.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/tests/ccache_helper.rs
  - crates/slicecache/tests/cpp.rs
