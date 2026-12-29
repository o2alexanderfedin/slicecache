---
status: awaiting_human_verify
trigger: "Fix two bugs in the slicecache sccache fork (third_party/sccache, branch slicecache-linked), found by .planning/debug/setup-tests-under-load.md: (1) ccache-helper and `slicecache stats` requests to the linked sccache server do not reset its idle timer; (2) a copy of our `sccache` under another file name (e.g. `sccache1`) acts as a compiler wrapper because of its name, sends compiles of itself to the server, and waits forever."
created: 2026-12-28T10:00:00Z
updated: 2026-12-28T15:50:00Z
---

## Current Focus

hypothesis: both bugs confirmed and fixed (see Resolution). The five failures of full run 1 are test defects of one kind (a time window that a loaded machine does not keep), fixed in the tests. The failures that remain under the load of other sessions are on develop too (A/B), and stay open there.
test: done - full run 2 and a two-round A/B against develop at the same time
expecting: n/a
next_action: owner check (human verify) of the two fixes in a real cargo + ccache workflow, and an owner decision on the open items under known_limits and open_on_develop

reasoning_checkpoint:
  bug_1:
    hypothesis: "the server ends while ccache or `slicecache stats` use it, because only SccacheService::call() sends ServerMessage::Request, the one message that starts the idle time again, and the CRSH and HTTP sockets are served by slicecache code with no handle to that channel"
    confirming_evidence:
      - "RED: with CRSH frames or stats calls every 0.5 s, the server log says 'shutting down due to being idle' exactly 30 s (SCCACHE_IDLE_TIMEOUT) after 'server started'"
      - "server.rs: the channel had one sender (SccacheService::tx), made after the StorageFactory ran"
    falsification_test: "if a request through KeepAlive did not reach ShutdownOrInactive, the GREEN tests would see the same 30 s end; the mutant with a no-op report() fails the fork test"
    fix_rationale: "Activity sends the same message that call() sends, from each request of the other two sockets; so all requests that the server serves count, not only those of sccache"
    blind_spots: "a request that is in flight for longer than the idle time (a put of a huge entry) still counts only at its start, as sccache requests do"
    candidate_causes:
      - "code: the idle timer listens only to the sccache protocol (confirmed)"
      - "config: SCCACHE_IDLE_TIMEOUT too short for ccache builds (eliminated: with any value the server ends during a ccache-only build longer than it)"
    and_gate: "no: one condition (no reset from the other sockets) is enough"
  bug_2:
    hypothesis: "a renamed sccache with no other program of its name on PATH takes itself for the compiler, because try_parse() inserts 'sccache' also when the search finds nothing"
    confirming_evidence:
      - "RED: `sccache1 --version` with PATH of an empty folder tried the server socket ('path must be shorter than SUN_LEN'); --version of sccache never opens it"
      - "cmdline.rs: args.insert(0, 'sccache') was outside the `if let Some(full_path)` branch; mozilla/sccache main has the same code"
    falsification_test: "if another path made the run a compile, the GREEN fork tests would still fail; they pass, and test_symlinked_exe (a link named like a compiler on PATH still wraps the real one) passes"
    fix_rationale: "with no other program of that name there is nothing to wrap, so the program is sccache, as it already was with no PATH"
    blind_spots: "two copies (not links) of one name, both on PATH, still find each other (known limit, below)"
    candidate_causes:
      - "code: try_parse() fallback (confirmed)"
      - "environment: a PATH that holds the copy itself (eliminated as a cause on its own: the canonical-path check skips links to this program)"
    and_gate: "yes for the endless wait: the self-wrap AND a server that probes the compiler by running it; the fix removes the first, which is enough"
  test_failures_of_the_full_run:
    hypothesis: "each failed because a time window of the test was shorter than the same step on a loaded machine: the store open (restart tests, timings) longer than the 5 s patience of a get, or a limit on the whole ccache compile instead of on the get"
    confirming_evidence:
      - "marked run: open after kill -9 took 8.31 s, early miss 6.7 s after the start; first opens of 34 tests at once took 8.5 to 10.5 s"
      - "ccache log: helper part 0.06 to 0.27 s of a 0.39 to 1.43 s compile; at load 340 compiles took 15.3 and 18.7 s"
    falsification_test: "if the open were slow in one step (a redb repair after a kill), that step would stand out; it did not (index 0.13 s after kill -9)"
    fix_rationale: "the tests now wait for the state they count (store open; get time by the clock of ccache) instead of a time that load changes"
    blind_spots: "the ccache log of the 13.6 s failure was deleted; its split is inferred from its counters and from later logs"
    candidate_causes:
      - "code: this branch (eliminated by the A/B at the same load: develop 12 failures, the branch 7, the same kinds)"
      - "environment: CPU starvation by other sessions (load 150 to 726, 200 to 500 `yes` processes) (confirmed as the trigger)"
    and_gate: "yes: a tight window in the test AND a loaded machine"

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

- hypothesis: the failures under load come from this branch (KeepAlive or the cmdline change)
  evidence: the A/B at the same time and load (15:10 entry): develop 12 failures, the branch 7, in the same kinds, none only on the branch. Also the marked runs show the store open as the slow part, and the paused-owner and refused-store tests run no request through KeepAlive.
  timestamp: 2026-12-28T15:10:00Z

- hypothesis: the store open after kill -9 is slow because redb repairs its file
  evidence: after kill -9 the index opened in 0.13 s in the marked run; the 7.1 s of the slow open were spread over all steps, as in the first opens of all tests at once
  timestamp: 2026-12-28T13:27:00Z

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

- timestamp: 2026-12-28T13:04:00Z
  checked: the full `cargo test -p slicecache --no-fail-fast` in the private target (12:36 to 13:04, base 73012ed, load from 160 to 57)
  found: all targets pass but four, with five tests - sccache.rs entries_survive_the_end_of_the_server (hits 1, misses 1 after a restart; wanted hits 2) and a_killed_server_does_not_stop_a_build (hits 0, misses 2, "Average cache write 17.344 s"); ccache.rs an_owner_that_cannot_start_is_a_fast_error (13.6 s, limit 8 s; its counters were right: 1 error, 0 timeouts); cpp_faults.rs a_server_killed_during_a_parallel_build_does_not_stop_it; timings.rs timings_the_sccache_server_writes_a_line_per_get ("no get line"). ccache_helper.rs (13 of 13, with the two new tests), cpp.rs (25 of 25, with the new test), setup.rs (23 of 23) and all others pass.
  implication: five failures to explain, each with its own cause

- timestamp: 2026-12-28T13:12:00Z
  checked: origin/develop (e2b9a24) against the base 73012ed; then the branch rebased on it; the five tests alone, by name (load 150 to 230)
  found: develop gained the held compiler of cpp_faults (dd729bf), whose record (ccache-owner-under-load.md, 02:25) gives the cause of the cpp_faults failure: the kill had to fall inside the 2 s sleep of a compile, and the test saw its trigger late. The same record lists the timings failure as open ("the test must wait until the store is open before its build"). After the rebase, all five pass alone.
  implication: the trigger is load; each still needs its mechanism. cpp_faults has its cause and fix in develop already.

- timestamp: 2026-12-28T13:27:00Z
  checked: temporary marks (eprintln with times, removed after) in sccache_main::open(), daemon::engine() and LateCache, a server log per sandbox, and the stats in the panic text; the whole sccache.rs binary twice (34 tests at once, load 150 to 180)
  found: run 1 - a_killed_server failed again. The first server of the test opened its store in 3.97 s. The second one (after kill -9) took 8.31 s (folder 0.25 s, then 7.1 s in daemon::engine); an "early miss" came 6.7 s after its start, at the end of the 5 s patience of a get. Run 2 - all restart tests passed: the first opens of all tests at once took 8.5 to 10.5 s in each step (folder 0.8 to 1.3 s, store 1.6 to 3.0 s, index 1.4 to 2.2 s, Engine::start 0.2 to 0.5 s, and 1.7 to 3.0 s to bind the sockets); the restarts, with fewer tests beside them, took 0.13 to 0.61 s. No step is slow on its own: after kill -9 the index opened in 0.13 s (no long repair).
  implication: the store open is slower than PATIENCE (5 s) when the machine is busy, and then the gets of the next build are misses by design (late_cache.rs: an early get is a miss, so that a build never waits for the store). The restart tests and the timings test assumed an open in less than 5 s. A test defect, not a product fault: they must wait until the store is open before the build whose hits or records they count.

- timestamp: 2026-12-28T13:28:00Z
  checked: the_client_side_mode_of_sccache_works_and_its_entries_stay_apart, which failed in both marked runs and passed in the full run
  found: config.rs turns client-side mode off when SCCACHE_LOG is set ("Logging always writes to stderr in the client process"). The marks set SCCACHE_LOG=info for all commands, so the "client-side" build ran in the server and hit the entries of the first build (hits 2, puts 2).
  implication: caused by the temporary marks, not by the code. No fix.

- timestamp: 2026-12-28T13:43:00Z
  checked: ccache.rs an_owner_that_cannot_start_is_a_fast_error with a temporary print of the ccache log; three copies of the ccache binary at once (load 145 to 160)
  found: the helper part (from "Manifest key" through the helper start to "Remote storage get failed") took 0.06 to 0.27 s; the whole compile took 0.39 to 1.43 s. The 8 s limit was on the whole compile: the start of ccache, `cc -E`, `cc -c` and the stats files. The ccache log of the 13.6 s run was deleted with its sandbox, so its split is not known; its counters (1 error, 0 timeouts) show that ccache did not wait 10 s for the helper.
  implication: a test defect of the same kind as the put wait that develop fixed in 0eb2376: the time of the helper must come from the clock of ccache, not from the time of the whole compile.

- timestamp: 2026-12-28T13:53:00Z
  checked: the five changed test binaries (ccache, ccache_faults, cpp_faults, sccache, timings) after the first fixes, at load 340 to 726 (another session ran 500 `yes` processes)
  found: ccache 11 of 11; cpp_faults 9 of 9 (the held compiler of develop); ccache_faults 5 of 7 - a_paused_owner_ends_a_get_before_the_data_timeout ("the compile took 15.3 s") and an_owner_that_cannot_open_the_store_costs_a_compile_one_wait ("the compile took 18.7 s"), both with the limit DATA_TIMEOUT + LOADED = 15 s on the whole compile. This branch does not change these tests or the code that they run (the paused owner serves nothing; the refused store serves no CRSH frame).
  implication: the same test defect: a limit on the whole compile, not on the get. Both use the new get_wait (ccache clock) with the limit DATA_TIMEOUT, which is what their names say; LOADED is not used any more.

- timestamp: 2026-12-28T14:25:00Z
  checked: the second full run (rebased on develop, with the test fixes), 14:10 onward, while another session ran 200 to 350 `yes` processes (load 150 to 400)
  found: ccache.rs 9 of 11 - the_first_compile_after_a_cold_start_starts_the_owner and a_manifest_put_replaces_the_old_one; ccache_faults.rs - a_paused_owner_ends_a_get_before_the_data_timeout, a_paused_owner_ends_a_put_before_the_data_timeout and a_helper_killed_during_a_parallel_build_does_not_stop_it at their first-write checks (line 199 in works_again, line 221), and an_owner_killed_during_a_parallel_build_does_not_stop_it with "no held compile after 60s" (the poll of common/cpp.rs; ccache alone took 5 to 6.5 s to start at that load). In each log of the first five the failed step is "Remote storage put failed: the store owner did not answer in 8 s" with the owner running (not paused); ccache took 5 to 6.5 s from its start to "Found remote storage helper". ccache_helper.rs 13 of 13 (the two new idle tests pass at this load).
  implication: the text matches open defect (1) of ccache-owner-under-load.md on develop ("puts with the owner running passed 8 s ... the paused-put test can still fail at its first-write check when this comes back"; candidates: the store sync of a put, or CPU starvation; phase 12 lazy durability takes the sync off the put). It was seen there before this branch existed (02:45, load 128). The put path of this branch adds only the pulse, a send on a channel that never waits. Whether this branch changes the rate is for the A/B below to say.

- timestamp: 2026-12-28T14:45:00Z
  checked: the end of the second full run (14:10 to 14:45; at the start 200, later 350, then 1000 `yes` processes of another session; load 150 to 400)
  found: failed only ccache.rs (2), ccache_faults.rs (4) and cpp.rs (1, a_tree_without_git_or_override_is_kept_per_folder - "puts is not 1", sccache "Cache write errors 1", "Average cache write 0.000 s": a put in the sccache server failed at once; the server log, which would give its error text, was deleted with the sandbox). All others pass: lib 125, ccache_helper 13 (with the two new idle tests), config 11, cpp_faults 9, daemon 19, damage 3, peers 4, sccache 34 (with start_server in the restart tests), setup 23, share_target 12, stats 4, timings 3 (with start_server).
  implication: the fixed restart and timings tests pass at load 150 to 400. The seven others need the A/B to say if this branch makes them more frequent. The cpp.rs put error is not the 8 s path of the helper (the sccache server failed the put itself at once); its cause is not known.

- timestamp: 2026-12-28T15:10:00Z
  checked: A/B - origin/develop (e2b9a24, fork 8e29192c, own target /tmp/slc-ab-develop/target, all sources touched so that nothing came from the branch) and this branch, the same four binaries (ccache, ccache_faults, cpp, sccache) at the same time, two rounds (06:47 to 07:01 with 1000 then 650 `yes` processes, load 240 to 400; 07:01 to 07:10 with 650, load 170 to 290). The test of a_killed_server here is the one of the last commit (a build still meets the dead server).
  found: |
    develop round 1 - 9 failed: ccache an_owner_that_cannot_start_is_a_fast_error (the old whole-compile limit, line 173), stop_storage_helpers_ends_our_helper (line 34); ccache_faults a_paused_owner_ends_a_put_before_the_data_timeout ("the owner has the store socket"), a_helper_killed_during_a_parallel_build_does_not_stop_it ("the helper has its endpoint"); cpp 5 tests "puts is not N" (common/cpp.rs:123). sccache 34 of 34.
    branch round 1 - 5 failed: ccache_faults 4 tests "the owner has the store socket" (line 68); sccache a_killed_server_does_not_stop_a_build "assertion failed: killed.unwrap().success()" (`kill -9 $(lsof -t daemon.sock)` found no PID). ccache 11 of 11, cpp 25 of 25.
    develop round 2 - 3 failed, all sccache: wrong_settings_do_not_stop_a_build and the_server_of_another_sccache_is_never_used ("Compile requests 0" in builds_without_a_cache), a_build_gets_the_libraries_from_the_server_of_another_machine ("peers is not 1").
    branch round 2 - 2 failed, both sccache: a_killed_server_does_not_stop_a_build (the same `kill` with no PID), a_build_gets_the_libraries_from_the_server_of_another_machine ("hits is not 2").
  implication: develop 12 failures, the branch 7, in the same kinds: a PID from `lsof -t` that does not come (develop ccache_faults lines 70 and 431, branch line 68 and the kill; the kill line is the same on develop), builds whose compiles do not reach the server or count later than the waits ("Compile requests 0", "puts is not N"), and the peer test. No kind fails only on the branch. The branch does not add failures under load; the remaining ones are open on develop.

- timestamp: 2026-12-28T15:17:00Z
  checked: `lsof -t` on a Unix socket that a small listener holds, at load 150 to 565 with 650 `yes` processes; a first probe (12 runs) and a second one (10 runs) with a listener that outlives the runs
  found: the first probe was not valid: its listener ended (a 240 s sleep) during run 7, so runs 7 to 12 found nothing for that reason. In the second probe lsof found the live listener 10 of 10 times; each run took 30 to 37 s.
  implication: lsof did not miss a live process in this probe. The other candidate for the missing PID in the tests is that no process had the socket at the moment of the 30 s scan (an owner that ended or was not on it yet). Not captured; stays open on develop.

- timestamp: 2026-12-28T15:47:00Z
  checked: a_killed_server_does_not_stop_a_build of this branch (the version of eb781e9) alone - 2 runs as committed, then 8 runs with a temporary print of the lsof output, the ps line of each PID and the kill text (load 170 to 634)
  found: as committed, 1 of 2 failed at the kill (`kill -9 $(lsof -t daemon.sock)` not a success, load 634) and 1 passed. With the print, 8 of 8 passed; lsof gave exactly one PID, the sandbox server (age 6 s to 73 s), in 1 to 46 s. The new part after the kill (a build that meets the dead server, the wait for the open store, the hits of one more build) passed in all 9 runs that reached it.
  implication: the kill line failed 3 times in 7 runs without the print (2 in the A/B, 1 alone) and 0 times in 8 with it, and 0 of 2 on develop in the A/B; that line is the same on develop. The cause is not captured: a run with the print never failed. Open; the print is the next step for whoever sees it again.

## Resolution

root_cause: |
  (1) The sccache server ends when no request came for SCCACHE_IDLE_TIMEOUT. Only SccacheService::call() (sccache protocol requests) sends ServerMessage::Request, which starts the idle time again. The linked server also serves ccache frames (CRSH socket) and `slicecache stats`/`put`/`get` (socket of slicecache), but that code runs in slicecache and had no handle to the channel: the StorageFactory got only the config and the runtime, and the channel was made after the storage.
  (2) cmdline::try_parse() takes a program whose name is not "sccache" for a wrapper of the program of that name, and inserted "sccache" in front of the arguments also when PATH had no other program of that name. The compiler was then the program itself: it sent a compile of itself to the server, the server probed it (`-vV`), the probe did the same, and so on until all compile slots of the server waited. upstream (mozilla/sccache main) has the same code.
fix: |
  (1) fork: server::Activity (a sender of the message channel; report() sends ServerMessage::Request as call() does). start_server makes the channel before the storage and gives the StorageFactory an Activity (new third argument); SccacheServer::with_channel builds the server on that channel; with_listener keeps its signature; SccacheServer::activity() for tests. slicecache: keep_alive::KeepAlive wraps the CRSH Backend (get, put, remove, exists, info) and the Cache of the HTTP front (get, put, stats) and calls the pulse (Activity::report) at the start of each request; sccache_main::open() uses it; daemon::serve_crsh takes a Backend.
  (2) fork: insert "sccache" only when another program of that name is found. With none, the program acts as sccache, as it already did with no PATH.
  Tests of the full run: the restart tests of sccache.rs and the timings test start the server and wait until its store is open before the build that they count; three ccache tests time the get by the clock of ccache (get_wait in tests/common/cpp.rs) instead of the whole compile.
five_whys:
  bug_1:
    - "Why did a ccache-only build lose its server? It ended after SCCACHE_IDLE_TIMEOUT while ccache used it."
    - "Why? The idle time starts again only on ServerMessage::Request."
    - "Why did ccache requests not send it? Only SccacheService::call() sends it, and ccache frames go through the CRSH socket, which slicecache code serves."
    - "Why could that code not send it? The StorageFactory got only the config and the runtime; the channel was made after the storage."
    - "Why was that not seen? The CRSH socket moved into the sccache server later than the idle logic was written, and no test kept a server busy with ccache or stats requests alone."
  bug_2:
    - "Why did `sccache1 --version` wait for ever? It sent a compile of itself to the server, and the server probe of that compiler did the same."
    - "Why did it compile itself? try_parse() made `sccache1` a wrapper of the program `sccache1` and kept itself as that program."
    - "Why? It inserted 'sccache' in front of the arguments also when the PATH search found no other `sccache1`."
    - "Why was that not caught? upstream has the same code; its tests cover a link named like a real compiler (test_symlinked_exe), not a name with no program."
    - "Why did it matter here? setup and earlier debug runs make copies of sccache under other names."
  test_failures:
    - "Why did five tests fail in the full run? A time window of each test closed before the step it waited for ended."
    - "Why did the step take longer? The machine was loaded (60 to 726, other sessions with 200 to 500 `yes` processes); the store open took up to 10.5 s, a ccache compile up to 18.7 s."
    - "Why did that change the result? A get before the store is open is a miss by design (5 s patience), and three ccache limits were on the whole compile."
    - "Why were the tests written so? On a quiet machine the open ends in less than 1 s and the compile in less than 1.5 s."
    - "Why not caught before? Develop found the same class in other tests (ccache-owner-under-load.md); these five were in its open list (timings) or not yet run under load."
verification: |
  bug 1: RED (both idle tests end at exactly 30 s with requests all that time), GREEN (both run 45 s and end after the idle time), fork unit test with the mutant (a no-op report() fails it), KeepAlive unit tests 2 of 2.
  bug 2: RED (fork tests: `sccache1 --version` exits 2 trying the socket), GREEN (2 of 2), cpp.rs guard test passes (no server socket), fork test_symlinked_exe passes (a real compiler is still wrapped).
  fork: fmt clean; CI clippy clean; lib 778 passed, sccache_args 12 passed (run in the fork's own target; no files written below the default sccache folders of the real HOME, checked with find -newermt).
  main: fmt clean; clippy --workspace --all-targets -D warnings exit 0 (private target).
  full run 1 (base 73012ed, before the rebase): 5 failures, all explained above; the changed binaries again at load 340 to 726: ccache 11 of 11, cpp_faults 9 of 9, timings 3 of 3, ccache_faults 5 of 7 (the two whole-compile limits, then fixed), sccache 11 of 34 (load 700: the builds' compiles did not reach the server, "Compile requests" 0 to 5 of 8 or more per build, so the puts that the tests wait for never came. Open: the cause is not known; the evidence that would show it (cargo stderr with the client's text, the server log) was not kept. At load 150 to 400 in full run 2, sccache.rs passed 34 of 34).
  full run 2: 7 failures in ccache, ccache_faults and cpp; all other targets pass (see Evidence).
guardrail_verdict: the two fixes pass RED/GREEN and the mutant. The regression signal (the whole package) is not green at the loads of 150 to 1000 that other sessions made; the A/B against develop at the same time gives develop 12 failures and the branch 7, of the same kinds, so none is assigned to this branch. Accepted with that note; the owner decides on the open_on_develop items.
open_on_develop:
  - "`lsof -t <socket>` gives no PID under heavy load: `pid_on` (tests/common/cpp.rs) and the kill in sccache.rs a_killed_server_does_not_stop_a_build fail with 'the owner has the store socket', 'the helper has its endpoint' or a `kill` with no argument. Both sides of the A/B. One `lsof` took 30 to 34 s at load 150 to 270. In a probe lsof found a live listener 10 of 10 times, so the candidate left is that no process had the socket at the moment of the scan; not captured."
  - "builds under heavy load whose compiles do not reach the server, or whose puts come later than the 200 x 50 ms waits of the tests ('Compile requests 0', 'puts is not N', cpp.rs and sccache.rs). Both sides. Cause not captured (cargo stderr and server logs are deleted with the sandboxes)."
  - "puts through the ccache helper that pass the 8 s deadline with the owner running (ccache-owner-under-load.md open defect 1). Seen in full run 2."
  - "sccache.rs a_killed_server_does_not_stop_a_build fails at its kill line (`kill -9 $(lsof -t daemon.sock)`), unchanged on develop: 3 of 7 runs on the branch without a print, 0 of 8 with a print of the lsof output, 0 of 2 on develop in the A/B. Not attributed: no failing run was captured."
  - "cpp.rs a_tree_without_git_or_override_is_kept_per_folder: one put failed at once in the sccache server ('Cache write errors 1', 0.000 s). Seen once, on the branch, in full run 2; not in the A/B. Error text not kept."
known_limits:
  - "two copies (not links) of sccache under one name, both on PATH, still call each other through the server; upstream and ccache have the same limit; a guard through a variable would stop real nested wrappers (nvcc runs a wrapped gcc). Owner decision."
  - "a build that starts with a new server on a loaded machine misses the cache for the gets before the store is open (5 s patience). By design (late_cache.rs); not changed."
  - "the shared CARGO_TARGET_DIR can mix crates of two checkouts (relative dep-info paths, same artifact names): verify a branch in its own target."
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
  - crates/slicecache/tests/sccache.rs
  - crates/slicecache/tests/timings.rs
  - crates/slicecache/tests/ccache.rs
  - crates/slicecache/tests/ccache_faults.rs
  - crates/slicecache/tests/common/cpp.rs
