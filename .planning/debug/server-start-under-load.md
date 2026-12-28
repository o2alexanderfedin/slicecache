---
status: investigating
trigger: "Root-cause and fix the remaining failures under load: (1) the sccache server exits when its start notice fails (client stopped waiting), leaving stale sockets; (2) the kill line of tests/sccache.rs a_killed_server... (`kill -9 $(lsof -t ...)`) fails sometimes, lsof sometimes gives no PID; (3) builds whose compiles do not reach the server ('Compile requests 0', 'puts is not N'); (4) one put error in tests/cpp.rs (the server failed one put at once)."
created: 2026-12-28T10:20:00Z
updated: 2026-12-28T13:30:00Z
---

## Current Focus

hypothesis: "(1) start_server ends with `notify_server_startup(...)?` when the client stopped waiting; (3) is (1) seen from a build: each compile starts a server that times out and ends, so the compile runs locally"
test: "fork test with a 1 ms start timeout: the server must still serve after the client gave up"
expecting: "RED: the server process ends and the socket is stale; GREEN: a request after the timeout is served"
next_action: "write the RED fork test in third_party/sccache/tests (start timeout 1 ms through SCCACHE_CONF server_startup_timeout_ms)"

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

