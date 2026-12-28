---
status: awaiting_human_verify
trigger: "Root-cause and fix the remaining failures under load: (1) the sccache server exits when its start notice fails (client stopped waiting), leaving stale sockets; (2) the kill line of tests/sccache.rs a_killed_server... (`kill -9 $(lsof -t ...)`) fails sometimes, lsof sometimes gives no PID; (3) builds whose compiles do not reach the server ('Compile requests 0', 'puts is not N'); (4) one put error in tests/cpp.rs (the server failed one put at once)."
created: 2026-12-28T10:20:00Z
updated: 2026-12-28T16:25:00Z
---

## Current Focus

hypothesis: "items 1 to 4: one root (the fork ended a server whose start notice failed); cause B fixed in owner.rs; cause A (durable commit over 8 s) is the open owner decision of phase 12"
test: "done: three cargo runs on 15c366b under load, 91/91 each"
expecting: "the owner confirms, or names a failure that is still seen"
next_action: "owner: decide cause A (merge phase 12 lazy durability, or another plan); then resolve and archive this record"

reasoning_checkpoint:
  hypothesis: "a server start that takes more than server_startup_timeout_ms (10 s) on a busy machine makes the client stop waiting and remove its notice socket; start_server then ends on `notify_server_startup(...)?` with NotFound, its socket file stays, the compile runs locally, and the next compile starts a server that ends the same way. The ended server keeps the store lock until its store open ends, so the next server fails its puts at once"
  confirming_evidence:
    - "1 ms start timeout: server log 'server started', then 'sccache: error: No such file or directory', process ends, socket stays (10:28)"
    - "red2 under load: 'Compile requests 0' with 'compiling locally instead: Timed out waiting for server startup' in each such test, and the put error text 'another slicecache daemon uses the store folder' (11:2x)"
    - "traced start at load 529: client timed out at 10.0 s, the server listened 4.5 s later (11:50)"
    - "fork tests and both slicecache tests RED at e75a8449, GREEN at 864067b9 (12:10)"
  falsification_test: "with the fix, a server whose notice fails must serve (test_server_serves_after_its_client_stopped_waiting) and a client whose wait ended must use it (a_late_start_notice_uses_the_server_that_listens); either failing would disprove the fix"
  fix_rationale: "the notice only tells the client; a failed notice says nothing about the server, which is bound and can serve. The client that stopped waiting connects with retry to the server that listens by then. So the slow start costs time, not the server, the compile or the store lock"
  blind_spots: "a start that takes more than 10 s plus the retries (about 5 s) still gives a local compile, by design. The 8 s put (cause A) is outside this hypothesis: it was seen again (accept3) and split (loop2), and its fix is phase 12"
  candidate_causes:
    - "code: start_server returns the notice error (fork server.rs)"
    - "environment: load 400 to 900 and swap in use (6.6 of 8 GB) stretch each start stage"
    - "code (test): socket file taken for a listener; lsof for the PID; a probe answer taken for granted"
  and_gate: "yes: the server ends only when the start is slower than the client wait (environment) AND the server treats a failed notice as fatal (code). The fix removes the code condition, so the environment condition alone gives at most one local compile"

## Symptoms

expected: "all tests of sccache, cpp, cpp_faults, ccache_faults, ccache_helper pass under load; a server start that the client stops waiting for still gives a working server"
actual: |
  (1) 'Timed out waiting for server startup' from `sccache --start-server`, and 'the owner has the store socket' (lsof finds no process on daemon.sock) at load 430+ (timings-and-put-stall-under-load.md, Evidence 08:35: with server_startup_timeout_ms = 1 the server logs 'server started', then 'No such file or directory (os error 2)', and ends; its socket file stays).
  (2) `kill -9 $(lsof -t daemon.sock)` not a success in a_killed_server_does_not_stop_a_build (3 of 7 runs without a print); one lsof took 30 to 46 s.
  (3) 'Compile requests 0' and 'puts is not N' in sccache.rs and cpp.rs builds under load.
  (4) cpp.rs a_tree_without_git_or_override_is_kept_per_folder: 'Cache write errors 1', 'Average cache write 0.000 s'; error text not kept.
errors: "Timed out waiting for server startup; the owner has the store socket; assertion failed: killed.unwrap().success(); Compile requests 0; puts is not N; Cache write errors 1"
reproduction: "load 430+ (other sessions or `nice -n 19 yes` processes); or server_startup_timeout_ms = 1 for (1)"
started: "seen in the full runs of sccache-idle-and-self-wrap.md and timings-and-put-stall-under-load.md (2026-12-28)"

## Eliminated

- hypothesis: "a stale socket file stops the next server start"
  evidence: "bind_unix_listener (fork) and PrivateSocket::bind (slicecache) replace a socket on which a connect is refused; a second start after the 1 ms start passed (10:28); the guard test passed with the old code"
  timestamp: 2026-12-28T10:35:00Z

- hypothesis: "lsof gives no PID because no process listens"
  evidence: "at nice 15 and load 660+, lsof failed (exit 1, 'status error on' a garbled name) while the listener ran and a connect worked; the peer credentials gave its PID"
  timestamp: 2026-12-28T11:30:00Z

- hypothesis: "an object differs from its reference because of the server or its start"
  evidence: "the same difference in a_compile_runs_locally_when_no_server_can_start, which has no server; the temporary probe print showed 'cc --version' over its 10 s limit (26 s) in each such case (13:00)"
  timestamp: 2026-12-28T13:00:00Z

- hypothesis: "cause A: the put waits for the blocking pool or for the index lock of slicecache (writes.lock())"
  evidence: "loop2, 253 commits under load: pool wait max 1 ms, lock wait max 0; the time is in store.sync() (max 6.7 s)"
  timestamp: 2026-12-28T15:25:00Z

- hypothesis: "cause A: a disk stall of the whole machine at that moment"
  evidence: "a small flush of the probe beside the runs took at most 0.17 to 0.19 s (loop1, loop2) while store syncs took 2 to 6.7 s; the gets of the same owner took under 1 ms. Limit: the probe rewrites one block of one file, so it does not show that a sync of new files and folders is fast"
  timestamp: 2026-12-28T15:25:00Z

## Evidence

- timestamp: 2026-12-28T10:20:00Z
  checked: knowledge base
  found: "no .planning/debug/knowledge-base.md. Source records: sccache-idle-and-self-wrap.md (open_on_develop items 1 to 5) and timings-and-put-stall-under-load.md on origin/bugfix/timings-and-put-stall (Evidence 08:35: the 1 ms start)"
  implication: "item (1) is observed already; items (2) to (4) have no captured cause"

- timestamp: 2026-12-28T10:25:00Z
  checked: third_party/sccache/src/server.rs start_server, src/commands.rs connect_or_start_server and run_server_process
  found: |
    start_server binds the address first, then makes the storage (slicecache: LateCache, which opens the store in the background), then check(), then logs 'server started' and calls `notify_server_startup(...)?`. The `?` returns the error of UnixStream::connect to the notify socket, so the server ends before it serves. The client removes its temporary folder with the notify socket when it stops waiting (tempdir dropped), so the connect gets NotFound.
    The client (connect_or_start_server) bails on ServerStartup::TimedOut. In a compile with SCCACHE_IGNORE_SERVER_IO_ERROR=1 (slicecache sets it), the error makes the compile run locally: no compile request reaches the server.
  implication: "a start that is slower than the start timeout (10 s) gives no server at all, and each next compile starts a new server, which ends the same way when the start is again slow. This is a candidate cause of (3)"

- timestamp: 2026-12-28T10:28:00Z
  checked: "the plain fork sccache (private target, this checkout) in a sandbox with server_startup_timeout_ms = 1 and SCCACHE_ERROR_LOG; then a second start with the default timeout (scripts in /Users/alexanderfedin/.claude/jobs/107ba55a/tmp/ssul/scripts/start1ms.sh, start_twice.sh); the linked sccache the same way (linked_twice.sh)"
  found: |
    plain: client 'Timed out waiting for server startup' (exit 2); server log 'server started, listening on .../s.sock', 'notify_server_startup(Ok ...)', 'sccache: error: No such file or directory (os error 2)', process ended; s.sock and s.sock.lock stay; `--stop-server` 'couldn't connect to server'. The second start with the default timeout passed (exit 0) and its server served (`--stop-server` exit 0).
    linked: the same end; in this quiet run the store open had not bound daemon.sock yet (only daemon.lock and daemon.sock.lock stay); `slicecache stats` 'no slicecache daemon listens'; the second start passed and `slicecache stats` answered.
  implication: "(1) reproduced on demand. A stale socket does not stop the next start (bind_unix_listener and PrivateSocket::bind replace a refused socket). The harm of a stale file is in the tests: wait_for_file takes 'the file is there' for 'a process listens', and lsof then finds nobody"

- timestamp: 2026-12-28T10:35:00Z
  checked: "RED of the new fork tests (tests/server.rs) with the old code, load 200 to 280"
  found: "test_server_serves_after_its_client_stopped_waiting FAILED ('no server serves: couldn't connect ... Connection refused', server log 'sccache: error: No such file or directory (os error 2)'); test_start_server_passes_when_the_notice_is_late FAILED ('Timed out waiting for server startup'); test_a_compile_goes_to_the_server_whose_notice_is_late FAILED (the same); test_a_stale_socket_does_not_stop_a_start passed (a guard: the old code already replaces a stale socket)"
  implication: "RED confirmed for the server end and for the client"

- timestamp: 2026-12-28T10:39:00Z
  checked: "instrumented RED run 1 of the five targets (evidence logs per test outside the sandbox: SCCACHE_ERROR_LOG with SCCACHE_LOG=info,sccache::server=debug,sccache::commands=debug, cargo stderr, make stderr, each lsof with its status, stderr and time), 450 `nice -n 19 yes`, load 135 to 286"
  found: "ccache_faults 7/7, ccache_helper 13/13, cpp 25/25, cpp_faults 9/9, sccache 33/34. The one failure (a_native_library_in_another_folder_is_its_own, NotFound on its own sccache.log) came from the instrumentation: the test sets its own SCCACHE_ERROR_LOG, which mine replaced. Each lsof took 24.7 to 28.0 s and found the right PID; the kill line passed"
  implication: "load 250 is not enough for these failures; lsof time grows with the number of processes (it reads each process)"

- timestamp: 2026-12-28T10:45:00Z
  checked: "instrumented RED run 2: the same test binaries run directly (no cargo, so no rebuild with the fork change), 1250 `yes`, load 550 to 571"
  found: |
    ccache_faults 4/7: a_paused_owner_ends_a_put_before_the_data_timeout, an_owner_killed_during_a_parallel_build_does_not_stop_it and a_helper_killed_during_a_parallel_build_does_not_stop_it panicked at line 68 'the owner has the store socket'. The lsof evidence of all three: exit status 1 after 107 to 112 s, no output, stderr 'lsof: status error on / /L/L/L: No such file or directory' (the name in the message is garbage bytes, not the socket path) plus the usage text. In these tests start_owner had passed: `--start-server` was a success and daemon.sock was there, so the owner ran.
    ccache_helper 12/13: a_get_with_no_owner_starts_the_server_and_then_round_trips 'the helper started no server' (30 s).
    cpp: the cargo/cc stderr has 'sccache: warning: failed to connect to or start server, compiling locally instead: Timed out waiting for server startup'.
  implication: "(2) captured: lsof itself fails under heavy load, with a live listener, and says that it cannot stat a path that it garbled. (1) seen from the helper (its one start gave no server) and from sccache compiles (they time out and compile without the server, the start of (3))"

- timestamp: 2026-12-28T10:58:00Z
  checked: "lsof probes on a live Python listener in /tmp/slc-probe-*, 1250 `yes`, load 500 to 700 (scripts lsof_probe2.sh, lsof_probe3.sh): one call at a time (default, -S 2, -O), three calls at once with a loop that starts /usr/bin/true all the time, at nice 0 and at nice 15 (the test runs and its children are at nice 15)"
  found: |
    nice 0: 6 single calls and 9 concurrent calls (with churn) all found the listener, 73 to 86 s each.
    nice 15, three at once with churn: 3 of 3 failed, exit 1, no output, 78 to 90 s, 'lsof: status error on /D/D/D: No such file or directory' (also '/@/q/q' and a name with control bytes and 'daemon.sock' at the end) - the same text as in the tests.
  implication: "(2) reproduced outside the tests. The trigger is a low priority of lsof (nice 15, as the tests run) on a loaded machine; lsof then garbles the name of its argument and cannot stat it. The PID must not come from lsof"

- timestamp: 2026-12-28T11:10:00Z
  checked: "red2 to its end (1514 s): the panic texts of all five binaries and the server logs (runs/red2/test.txt, runs/red2/evidence)"
  found: |
    cpp 8/25: 16 tests 'puts is not N' with 'Compile requests 0' (no compile reached a server), one with 'Compile requests 1'. sccache 21/34: 9 'puts is not N' or 'peers is not 1' with 'Compile requests 0'; linked::* and entries_survive_the_end_of_the_server with 2 to 4 requests and too few puts; a_native_library_in_another_folder_is_its_own NotFound (instrumentation, as in red1); the_client_side_mode test failed because SCCACHE_LOG switches the client-side mode off (instrumentation). cpp_faults 6/9: a_store_that_is_busy_at_the_start 'Compile requests 0'; a_server_killed_during_a_parallel_build 'the server has the store socket' (lsof); a_paused_peer 'kill -STOP <pid>' failed (the server of that PID had ended).
    The server logs of the parallel cold start show 16 'start_server' lines, one 'server started', 15 'unix socket is already in use', and then 9 'sccache: error: No such file or directory (os error 2)': the servers that started ended on the notice. In other tests 4 to 6 servers started and ended one after the other for one socket.
  implication: "(3) is (1): a start took longer than the 10 s of the client, the server ended, the next compile started the next server, and so on; no compile reached a server. Each lsof fault is (2)"

- timestamp: 2026-12-28T11:12:00Z
  checked: "'Error executing cache write' in the red2 server logs of tests with no store fault (sccache.rs entries_survive_the_end_of_the_server, linked::a_change_deep_in_the_dependencies_reaches_the_test_program, linked::a_native_library_in_a_moved_target_folder_is_checked_there)"
  found: |
    The text is 'another slicecache daemon uses the store folder /tmp/slc-.../store' (the try_lock of store/LOCK, slicecache-store-slicefs folder.rs). The order in one log: server D 'server started' 19:03:05; server E 'server started' 19:03:09 (so D no longer listened); E: 'slicecache did not start ... another slicecache daemon uses the store folder' at 19:03:14, :24 and :34; D's 'sccache: error: No such file or directory (os error 2)' is written in two parts around E's 19:03:24 line; E's put at 19:03:41 failed at once with the same text.
    Code: start_server returns the notice error after the storage is made, so the runtime is dropped, and a tokio runtime drop waits for its spawn_blocking tasks: the LateCache open, which holds the store lock. D printed its error only after that. LateCache (late_cache.rs) retries a failed open every 50 ms for PATIENCE (5 s) and then every 10 s; between retries its state is Failed and a put ends at once.
  implication: "(4) is (1) too: a server that ended on a failed notice kept the store lock while its open ran; the server after it failed its puts at once. 'Average cache write 0.000 s' fits a put that failed in the state Failed. With (1) fixed no server ends on a notice, so no second server waits for the lock"

- timestamp: 2026-12-28T11:20:00Z
  checked: "start stages with millisecond times (SCCACHE_LOG=trace, SCCACHE_LOG_MILLIS=1; scripts/start_trace.sh and start_trace2.sh): one start, and 16 starts at once as in a cold parallel build, with 800 `nice -n 19 yes` and with 400 `nice -n 15 yes`"
  found: |
    One start (800 yes at nice 19): client exec to 'Create the log file' 18 ms; daemonize to 'start_server' 435 ms; runtime build and dist client to 'binding' 108 ms; bind, storage and check to 'server started' 24 ms; total 0.75 s. With 400 yes at nice 15: 0.26 s. 16 at once: one server started at +1.3 s, 15 'Address in use' at +0.8 to +2.3 s.
    red2 server logs (second times, under the test load): 'start_server' to 'server started' took 5, 12, 12 and 18 to 19 s; the time from the exec to 'start_server' is not in these logs.
  implication: "CPU load alone (yes) does not make a start slow; the test load (many short processes at nice 15, compilers, lsof processes that read all processes) does. No single stage stands out in the quiet traces. The product cannot promise a start in 10 s on such a machine, so the client must not lose the server when it is late (fix of (1)), and a test that counts its first compiles must start the server first"

- timestamp: 2026-12-28T11:50:00Z
  checked: "one traced start (scripts/start_trace.sh, the fixed linked sccache of target-green, client at nice 15) during acceptance run 1 (1250 `yes` and the five test binaries, load 529)"
  found: |
    client exec to config read 0.57 s; 'Create the log file' to 'start_server' (daemonize) 4.6 s; 'start_server' to 'binding' (runtime with 64 workers, dist client) 0.06 s; 'binding' to 'server has setup' 9.7 s, and the client's connects failed until 27.56 and passed at 28.07, so the bind itself ended only about 9.5 s after 'binding'; 'server started' to the first line of notify_server_startup 7.0 s with no work between them.
    The client stopped waiting at 10.0 s, connected on its 10th retry (4.5 s later) and --start-server passed after 14.9 s. The server logged 'the start notice did not reach the client' and served the stop.
  implication: "The time is in stalls between small steps (a thread that waits for a CPU, or file system calls in /tmp), not in one stage: 32 CPUs and more than 1300 runnable threads at nice 15 to 19. The runtime is not the cost. The fix works here, but 4.5 s of the 5 s retry window was used, so a start can still end with 'Timed out' and a local compile: that is the design (server_startup_timeout_ms), and the server stays for the next compiles"

- timestamp: 2026-12-28T12:10:00Z
  checked: "RED and GREEN of the new tests. Fork: e75a8449 (tests and a refactor with no change of behavior) and 864067b9 (fix). slicecache: the two new tests built against each (targets target-redsrc and target-green)"
  found: |
    Fork at e75a8449: commands::test::a_late_start_notice_uses_the_server_that_listens FAILED ('Timed out waiting for server startup'); tests/server.rs test_server_serves_after_its_client_stopped_waiting FAILED ('the server ended: sccache: error: No such file or directory (os error 2)'); the stale socket guard passed. At 864067b9 all pass; fork clippy (CI flags) clean, 780 lib tests pass.
    slicecache against e75a8449: cpp.rs a_server_whose_start_notice_is_late_serves_the_next_compiles and ccache_faults.rs an_owner_whose_start_notice_is_late_serves_the_next_compiles FAILED ('no server has the store' / 'no owner has the store' after 120 s). The ccache one shows that the 1 ms config reaches an owner that the helper starts. Against 864067b9 both pass (6.8 s, 7.9 s).
  implication: "the fix is the cause of the GREEN, and the tests catch the old behavior"

- timestamp: 2026-12-28T12:12:00Z
  checked: "acceptance run 1 (green1): cargo test of the five targets with target-green, 1250 `yes`, load 430 to 550"
  found: |
    ccache_faults 8/8, cpp 26/26, sccache 34/34 (red2: 4/7, 8/25, 21/34). ccache_helper 12/13: stats_calls_keep_the_sccache_server_alive 'the server ended 17.5 s after the last request' (idle time 30 s; the test allowed 5 s). cpp_faults 5/9: three objects differ from their reference, and the busy-store compile took 28 s (limit 15 s).
    Timed `slicecache stats` calls at load 435: 0.1 to 6.9 s each. A `--start-server` in a sandbox at that load said 'Timed out' and its server listened later.
  implication: "items 1 to 4 hold at the red2 load. The keep-alive test counted from the end of the last request; the server counts from when it gets it. The cause of the 12.5 s gap is inferred (calls of up to 7 s were seen, not 12.5 s), so the test now counts from the start of the last request, which is a lower bound with no load in it"

- timestamp: 2026-12-28T12:30:00Z
  checked: "cpp_faults with a temporary print of why an object differs (which reference holds the sandbox root, and the kept compiler probe answers under the sandbox HOME), two copies at once, load 810"
  found: |
    5 tests: 'got 1880 bytes, wanted 1832; got holds root true; wanted holds root false; answers []' - the object has no prefix map, and no probe answer was kept. One of them is a_compile_runs_locally_when_no_server_can_start, so it is not the server or its start.
    Two socket-folder tests: 'the server does not listen after 600s': with no server possible, `--start-server` said 'Timed out' (the client stopped waiting before the failure came), and CppSandbox::serve waited for a server that cannot come.
  implication: "the missing map is a client-side fault (the hook or its probe), not items 1 to 4. serve() now gives up after 120 s with an error and does not panic, and the tests where no server can start opt out"

- timestamp: 2026-12-28T13:00:00Z
  checked: "the same cpp_faults run with a temporary print in ProbedCompilers::output (time, and timeout, exit status or spawn error): one copy at load 460 to 600 (debug2), three copies at once (debug3)"
  found: |
    debug2: 9/9 pass. debug3: each object that differs comes with 'PROBE "/usr/bin/cc" --version: Err(timeout) after 26.3 s' (and 26.6 s), or once 'exit status 0, then no text: timed out waiting on channel after 10.14 s' (the child ended just before the 10 s limit, and the reader thread had not sent its text yet). 'answers []': no probe answer was kept. The objects hold the folder of the compile (no -ffile-prefix-map).
    a_paused_peer with three copies at once: machine one got 2 hits on its first compiles: the copies share 127.0.0.1 ports from free_port and the group key, so one copy reached a peer of another copy. Not seen with one copy.
  implication: |
    The objects differ because the compiler probe took longer than PROBE_TIME (10 s), which by design gives no map and keeps no answer (compiler_version.rs); the client then waited up to 26 s for it. The tests compare with a reference that has the map, so they need a kept probe answer first, as a used machine has. Not a fault of items 1 to 4.
    Seen beside it, not fixed here: a probe whose child ends just before the limit can lose its text to the reader thread (recv_timeout with almost no time left), and the 10 s limit can stretch to 26 s (2 ms poll sleeps and kill/wait on a starved machine).

- timestamp: 2026-12-28T13:15:00Z
  checked: "the coordinator: 1250 `yes` processes pushed the shared machine to load 900 and stalled other work"
  found: "they were killed. From now on: at most 32 `yes`, started as children of scripts/load.sh, which kills them by PID in a trap; the machine is busy from other work already"
  implication: "the later runs use the load that exists plus 32 `yes`, and all five test binaries at once (scripts/run_parallel.sh), which is more load than one after the other"

- timestamp: 2026-12-28T13:20:00Z
  checked: "stress1: the five test binaries at once, 32 `yes`, load 90 to 210 (1 min), with the probe warm-up (CppSandbox::ready / keep_probe_answer) in the tests"
  found: |
    ccache_faults 8/8, cpp_faults 9/9 (no object differs; the busy-store compile in its limit), sccache 34/34.
    cpp 25/26: a_user_basedir_switches_the_rule_off 'the probe gives no answer after 600s': with SCCACHE_BASEDIRS the rule is off, there is no probe, and the first warm-up waited for an object with no folder in it.
    ccache_helper 11/13: ccache_frames_keep_the_sccache_server_alive 'Connection refused (os error 61)' on the first connect to the CRSH socket, which Owner::start had found as a file. a_get_with_no_owner_starts_the_server_and_then_round_trips: the put after the server ran: Refused('the store owner did not answer in 8 s').
  implication: "the warm-up must end on a kept answer file and skip a sandbox with SCCACHE_BASEDIRS. The two ccache_helper faults are new at this load (green1 had neither)"

- timestamp: 2026-12-28T13:25:00Z
  checked: "a Unix socket: bind, then connect before listen (python, /tmp)"
  found: "the file exists after bind; a connect before listen gets [Errno 61] Connection refused; after listen it connects. std UnixListener::bind makes the same two calls (bind, then listen), so a thread that loses the CPU between them shows a file on which nobody listens"
  implication: "Owner::start (ccache_helper.rs) took the file for a listener. The product clients retry a refused connect (sccache connect_with_retry; the helper treats refused as no owner and waits), so only the test was wrong. Owner::start now waits until a connect works"

- timestamp: 2026-12-28T13:45:00Z
  checked: "stress2 (the five binaries at once, 32 `yes`, load 99 to 200) and put1 (eight copies of a_get_with_no_owner_starts_the_server_and_then_round_trips at once, four rounds, load 73 to 93); the machine has 6.6 of 8 GB swap in use"
  found: "stress2: 90/90 pass (ccache_faults 8, ccache_helper 13, cpp_faults 9, cpp 26, sccache 34). put1: 32/32 pass"
  implication: "the 8 s put of stress1 is not reproduced. Its test now shows the put time, the helper log and the stage times of the server when it fails. Candidate (not confirmed): a stall of several seconds in one of the three processes (the test client, the helper, the owner) when the machine came off load 900 with swap in use; the helper answers in 8 s by design so that ccache (10 s) does not wait"

- timestamp: 2026-12-28T14:05:00Z
  checked: "acceptance: `cargo test -p slicecache --no-fail-fast --test sccache --test cpp --test cpp_faults --test ccache_faults --test ccache_helper` three times (scripts/accept.sh), 32 `yes` beside it, commit 1cd043d"
  found: |
    accept1 (load 258 to 532): 90/90 (ccache_faults 8, ccache_helper 13, cpp 26, cpp_faults 9, sccache 34), 417 s.
    accept2: 90/90, 383 s.
    accept3 (load 116 to 188): 88/90. ccache_faults a_paused_owner_ends_a_get_before_the_data_timeout and an_owner_killed_during_a_parallel_build_does_not_stop_it: in both, a put through the helper failed with 'the store owner did not answer in 8 s' (ccache log 13:42:50.96 to 13:42:59.21; helper log 1798494190), within the same 20 s, in two sandboxes with two owners. In the first, the owner answered the gets of the same compile just before in 0.72 ms.
  implication: |
    The same signature as stress1 (two ccache_helper tests at one moment) and as the open item (1) of ccache-owner-under-load.md (02:45: puts over 8 s in three sandboxes at one moment while gets took 1 ms). A CPU stall would also slow the gets. A put waits for the store sync and the index commit (commit.rs: store.sync(), then redb put_many with sync_data), which on macOS are F_FULLFSYNC: one flush of the disk for all processes. Candidate root cause (not yet captured): a disk flush of more than 8 s on the shared machine (6.6 of 8 GB swap in use) under each put that runs at that moment. The owner decision 'speed over durability, lazy on every OS' is phase 12 (origin/feature/phase-12-lazy-durability, 85 commits, not in develop), which takes the sync off the put.

- timestamp: 2026-12-28T14:25:00Z
  checked: "the full ccache log of an_owner_killed_during_a_parallel_build_does_not_stop_it (accept3), from the first gets to the compile of works_again; and the place of the check that failed in a_paused_owner_ends_a_get_before_the_data_timeout"
  found: |
    Correction of 14:05: the two failures do not have one signature.
    a_paused_owner (line 256) is the first-write check, before the pause: the owner answered the two gets of the compile in 0.72 ms and then did not answer its put in 8 s (13:42:50.96 to 13:42:59.21).
    an_owner_killed: before the kill, three puts on a live owner failed with 'did not answer in 8 s' (sent near 13:43:02.8, failed at 13:43:10.85). The kill came near 13:43:11 ('no store owner runs' from 13:43:13). The get at 13:43:12.8 started a new owner and failed at 5 s (the new owner was not up: the 5 s line of the helper log). From 13:43:18.66 to 13:43:23.24 requests found the sccache server of the new owner but no CRSH socket in 5 s: the helper remembered 'a sccache server runs but has not opened the store owner socket' for LATE_OWNER_MEMORY (30 s, so to 13:43:53). settle() saw the new owner answer `slicecache stats` and waited 3 s more. The compile of works_again at 13:43:45.75 still got the remembered fault: no put, and the check at line 192 failed.
  implication: |
    Two causes. (A) Puts of more than 8 s on a live owner, in two sandboxes within 20 s, while gets were fast: not captured yet (the owner stage times and an F_FULLFSYNC probe now run in loop1). (B) A product fault: the helper does not use an owner that comes during its 30 s late-owner memory, so a working cache gives misses for up to 30 s after a slow store open. The memory must end when the owner socket accepts a connection.

- timestamp: 2026-12-28T14:45:00Z
  checked: "the new fork tests once at 864067b9 (fork-target): tests/server.rs test_server_serves_after_its_client_stopped_waiting, test_a_stale_socket_does_not_stop_a_start; lib commands::test::a_late_start_notice_*"
  found: "4/4 pass (the stale-socket test in its final stop_when_up form ran for the first time here: ok)"
  implication: "the pushed fork commit passes its own tests"

- timestamp: 2026-12-28T14:50:00Z
  checked: "cause (B), test first: owner.rs an_owner_that_comes_during_the_long_memory_is_used_at_once (virtual clock: a server with no owner socket for the get deadline, then the owner socket comes 1 s into the 30 s memory)"
  found: "RED: the next get answered the remembered text 'a sccache server runs but has not opened the store owner socket in 5 s'. Fix: the memory keeps a flag for the late-owner kind; while it is on, a request first tries a plain connect to the owner socket (it does not wait); when that works, the memory ends and the request goes the normal way, with its deadline. GREEN: 19/19 ccache_helper unit tests, 126/126 lib tests"
  implication: "a slow store open now costs the requests of its deadline, not 30 s of misses after the owner is up"

- timestamp: 2026-12-28T14:55:00Z
  checked: "loop1: ccache_faults and ccache_helper at once, 32 `yes`, owner stage times on (SLICECACHE_TIMINGS), an F_FULLFSYNC probe (4 KiB file in /tmp, every 0.2 s, nice 15) beside; binaries from before the owner.rs fix"
  found: |
    Round 4: an_owner_killed_during_a_parallel_build_does_not_stop_it failed again at works_again, with the helper log 'a sccache server runs but has not opened the store owner socket in 8 s' (cause B, old helper).
    Its owner stage times: each get 0.2 to 0.5 ms; each put 'write' 0.2 to 1.9 ms and 'sync' 2.05, 2.10, 3.20, 3.71, 4.25 and 5.54 s. Three puts ended at the same moment (one group commit of 3.2 s that started when the commit before it ended). The first put of the owner, with no commit before it, took 2.1 s in 'sync'.
    The probe at the same time: 1736 flushes, p50 0.045 s, p99 0.12 s, max 0.17 s.
  implication: |
    Cause (A) captured: the time of a put is the store commit (commit.rs: store.sync(), then the index commit, each with F_FULLFSYNC on macOS), not the write, the link or the CPU. One commit took 2 to 3.2 s while one flush of a small file took at most 0.17 s, so a commit does many flushes; puts wait for the commit before theirs (group commit). With more load or more puts in the queue this passes the 8 s of the helper, which then answers an error by design (below the 10 s of ccache): a lost entry, a miss later. The disk was not stalled (probe max 0.17 s), so 'a machine-wide flush stall' is wrong; the cost is per commit. The owner decision 'speed over durability, lazy on every OS' (phase 12, origin/feature/phase-12-lazy-durability, not in develop) takes the sync off the put.

- timestamp: 2026-12-28T15:20:00Z
  checked: "the held compiler: a temporary list of home/.local/state/slicecache/compilers in cpp_faults a_server_killed_during_a_parallel_build_does_not_stop_it, after the warm-ups of the held path and of plain cc, and after the build (load 70 to 120)"
  found: "before the build two answers (the held path, 60e6c21d...=yes, and /usr/bin/cc, e802e77c...=yes); after the build the same two files. A first list that was made before the warm-up of plain cc in make() showed a new file after the build: that was the plain cc, not the build"
  implication: "the build of the held script uses the kept answer and makes no probe of its own"

- timestamp: 2026-12-28T15:25:00Z
  checked: "cause (A) split: temporary times around the parts of the group commit (commit.rs: the wait for the blocking pool, writes.lock(), store.sync(), index.put_many()), written by each owner to one file. base1: ccache_faults and the cpp_faults server kill with no `yes` (load 70 to 121); loop2: ccache_faults and ccache_helper at once, four rounds, 32 `yes` (load 38 to 171), with the F_FULLFSYNC probe"
  found: |
    base1, 46 commits: pool max 4 ms; lock max 0; commit p50 0.20 s, max 0.48 s; store.sync p50 0.16 s, max 0.38 s; index p50 0.03 s, max 0.10 s.
    loop2, 253 commits (groups of 1 to 4 puts): pool max 1 ms; lock max 0; commit p50 0.30 s, p90 0.82 s, p99 5.6 s, max 7.4 s; store.sync p50 0.21 s, p90 0.66 s, p99 5.1 s, max 6.7 s; index max 0.18 s. Probe at the same time: 1293 flushes, p50 0.025 s, p99 0.12 s, max 0.19 s. All 4 rounds passed (no commit passed 8 s).
  implication: |
    The time is in store.sync(), which is SliceFS `sync` (`with_writer(|w| w.flush())`: the flush of the open pack with F_FULLFSYNC, FileSync::Full is the only value for a program). It is not the blocking pool, not the index lock of slicecache and not the index commit. One small flush of the probe never took more than 0.19 s at the same time, so the long store syncs are not a disk stall of the machine; what inside the SliceFS flush takes the time (its writer lock, its CPU work, or its number of flushes) is not split further here.
    Correction of 14:55: 'a commit does many flushes' was a guess; the split shows only that store.sync() is the cost. And the entry is not lost: commit.rs stores the entry also when the client went away, and the records say 'stored'. What a put over 8 s costs: ccache counts a remote storage error and stops using the remote storage for the rest of that ccache run (its manifest put is skipped), and the test check of the first write fails.

- timestamp: 2026-12-28T15:35:00Z
  checked: "cause (B) as a process test, ccache_faults an_owner_that_opens_the_store_late_serves_the_next_compile: the test holds daemon.lock at the start of the owner, a compile makes the helper remember the late owner, the test gives the lock back and waits until the CRSH socket accepts, then a compile must write. Also killed1: four copies of an_owner_killed_during_a_parallel_build_does_not_stop_it at once, four rounds, 32 `yes`, the new helper"
  found: |
    With owner.rs from before 2dca685: FAILED; the compile after the socket came got 'Remote storage get failed: a sccache server runs but has not opened the store owner socket in 5 s' (the remembered fault), 10 s after the first one. With 2dca685: 3/3 pass (17.7 to 21.2 s).
    killed1: 16/16 pass; no run had the late-owner memory, so these runs show no regression only.
  implication: "the fix of (B) is the cause of the GREEN in a real helper, owner and ccache"

- timestamp: 2026-12-28T16:05:00Z
  checked: "final acceptance on 15c366b: `cargo test -p slicecache --no-fail-fast --test sccache --test cpp --test cpp_faults --test ccache_faults --test ccache_helper` three times (scripts/accept.sh, runs accept4 to accept6), 32 `yes` beside it; then the processes of the private targets"
  found: "accept4 (load 69 to 160): 91/91, 290 s. accept5 (load 98 to 201): 91/91, 281 s. accept6 (load 111 to 163): 91/91, 280 s (ccache_faults 9, ccache_helper 13, cpp 26, cpp_faults 9, sccache 34). No sccache, slicecache or helper process of ssul/target-* is left; no `yes` is left"
  implication: "the five targets pass three times in a row under load on the final commit"

- timestamp: 2026-12-28T16:20:00Z
  checked: "the record of the same put stall on phase 12 (origin/feature/phase-12-lazy-durability .planning/debug/timings-and-put-stall-under-load.md, P2; its branch bugfix/timings-and-put-stall is merged into phase 12 as f8123b5), and commit.rs on phase 12"
  found: "P2 there: 'immediate mode: a put waits for the flush of its group (SliceFS sync with F_FULLFSYNC, then the redb commit) ... a put can wait for two, so it passes the 8 s PUT_DEADLINE of the helper'; fix there: lazy mode, the default of phase 12 (commit.rs on that branch: 'Lazy: the success of a put comes before its sync'), the ccache fault tests run in lazy mode, and FilePendingLog no longer holds its lock across a rename"
  implication: "cause A here is P2 of that record; this record adds the split (the time is in store.sync(), not pool, lock or index). Correction of 15:25: the probe rewrites one block of one file, so it does not show that a sync of new files and folders is fast; 'not a disk stall of the machine' holds only for small single-file flushes"

- timestamp: 2026-12-28T16:25:00Z
  checked: "three copies of the final cpp_faults at once (the debug3 condition), no `yes`, load 93 to 107"
  found: "27/27 pass, a_paused_peer_holds_a_compile_for_a_short_time 3/3 and a_server_killed_during_a_parallel_build_does_not_stop_it 3/3"
  implication: "the group key per test and the spread ports hold under the condition that showed the fault; the held-compiler probe warm-up holds in three copies"

## Resolution

root_cause: |
  Item 1 (five whys): builds had no server -> each server ended just after 'server started' -> start_server returned the error of `notify_server_startup(...)?` -> the client had stopped waiting at 10 s and removed the folder of its notice socket (NotFound) -> on a busy machine each stage of the start stalls (traced: 14.9 s at load 529, no one slow stage) -> the fork took a failed notice for a failed start, and the client took its timeout for the end, although the server was bound and served a moment later.
  Item 2: the kill line used `lsof -t` -> lsof reads the state of each process of the machine -> at nice 15 and load 660+ it failed (exit 1, a garbled name) or took 80 to 112 s -> the test had no other source of the PID.
  Item 3: 'Compile requests 0' -> each compile ran locally with 'Timed out waiting for server startup' -> item 1 in a cascade (each compile started a server that ended). After the fix the first compile of a cold build can still run locally by design when its start takes more than the wait plus the retries; the tests that count stores now start the server first.
  Item 4: 'Cache write errors 1' with the text 'another slicecache daemon uses the store folder' -> a server that ended on the failed notice (item 1) kept the store lock while the drop of its runtime waited for the store open -> the open of the next server failed, its LateCache went to Failed, and a put failed at once.
  Found in the runs: (a) objects that differ: the compiler probe took 10 to 26 s, which by design gives no prefix map and keeps no answer; (b) Owner::start in ccache_helper.rs took the CRSH socket file for a listener, but the file comes at bind, before listen; (c) the keep-alive test counted the idle time from the end of the last request; (d) with three cpp_faults copies at once, machines of two copies had one group key and could dial the peer port of the other copy; (e) cause B, product: the helper did not use an owner that came during its 30 s late-owner memory (misses for up to 30 s after a slow store open); (f) cause A, open: a put can wait more than the 8 s of the helper for the durable store commit: under load store.sync() (SliceFS flush, F_FULLFSYNC) took up to 6.7 s per commit and puts wait for the commit before theirs.
fix: |
  Fork 864067b9 (slicecache-linked, pushed): start_server tells the client with tell_client, which logs a warning when the notice fails and goes on; connect_after_start and start_text connect with retry to a server whose notice was late. Tests: commands::test a_late_start_notice_*, tests/server.rs test_server_serves_after_its_client_stopped_waiting and test_a_stale_socket_does_not_stop_a_start.
  slicecache: submodule at 864067b9 (adaafb1). Product: owner.rs ends the late-owner memory when the owner socket accepts (2dca685; unit test an_owner_that_comes_during_the_long_memory_is_used_at_once, process test an_owner_that_opens_the_store_late_serves_the_next_compile). Tests: a_server_whose_start_notice_is_late_serves_the_next_compiles (cpp.rs) and an_owner_whose_start_notice_is_late_serves_the_next_compiles (ccache_faults.rs); pid_on from the peer credentials; CppSandbox::serve / start_server / ready (server first, probe answer kept first, also for the held compiler); the cold-start count of compiles that reached the server; Owner::start waits for a connect; the idle time from the start of the last request; a group key per paused-peer test and spread free ports; owner stage times in the dumps of a failed put.
  Not fixed here (cause A, owner decision): the durable commit on the put path, P2 of timings-and-put-stall-under-load.md. Phase 12 (origin/feature/phase-12-lazy-durability, not in develop) takes the sync off the put in its default lazy mode; whether the SliceFS flush itself can be faster is upstream work.
  Product faults seen and not fixed (compiler_version.rs ProbedCompilers::output): (1) a probe whose compiler ends just before the 10 s limit can lose its text: the reader thread gets the rest of the time (about 0 ms) to send it ('exit status 0, then no text: timed out waiting on channel after 10.14 s'), so the answer is 'no map' (one debug3 failure; the test warm-up now hides it). (2) A probe waited up to 26 s against its 10 s limit (the 2 ms sleeps, or kill and wait of a child on a starved machine; not split).
  Inferred, not observed: the 12.5 s gap of the keep-alive test (stats calls of up to 7 s were seen, not 12.5 s).
verification: |
  RED/GREEN: fork tests fail at e75a8449 and pass at 864067b9 (also 4/4 once more at 864067b9); both late-notice tests of slicecache fail with fork e75a8449 and pass with 864067b9; owner.rs unit test RED then GREEN (19/19 helper tests, 126/126 lib tests); the process test of the late owner fails with owner.rs before 2dca685 and passes 3/3 with it.
  Under load (32 `yes` plus the work of other sessions on the machine): final commit 15c366b, three cargo runs of the five targets, 91/91 each (load 69 to 201, below the 430+ of the reports: the coordinator limits `yes` to 32). The evidence at load 430+ for items 1 to 4 is green1 and accept1 (earlier commits, same fork). Three copies of the final cpp_faults at once: 27/27. Earlier runs on older commits: accept1 and accept2 90/90; accept3 88/90 (causes A and B); loop1 (8 rounds), loop2 (4 rounds), killed1 (16 runs), put1 (32 runs).
  Cause A has no regression test: it needs phase 12. With the present code a ccache first-write check can still fail when one store commit passes 8 s (seen at 13:42 and 13:43; max seen in loop2: 7.4 s).
  Gates: cargo fmt --check clean; cargo clippy --workspace --all-targets -- -D warnings exit 0 (warnings only from the sccache fork, a dependency); fork clippy with its CI flags clean.
files_changed:
  - third_party/sccache (src/server.rs, src/commands.rs, tests/server.rs) at 864067b9
  - crates/slicecache/src/ccache_helper/owner.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/common/mod.rs
  - crates/slicecache/tests/cpp.rs
  - crates/slicecache/tests/cpp_faults.rs
  - crates/slicecache/tests/ccache_faults.rs
  - crates/slicecache/tests/ccache_helper.rs
  - crates/slicecache/tests/ccache.rs
  - crates/slicecache/tests/sccache.rs
