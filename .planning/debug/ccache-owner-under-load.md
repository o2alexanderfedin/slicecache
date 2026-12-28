---
status: awaiting_human_verify
trigger: "ccache-helper tests fail when the machine is busy (load 80 to 300), pass alone: (1) ccache_helper::owner::tests::a_server_that_ends_during_the_wait_is_started_again, (2) ccache_faults::an_owner_killed_during_a_parallel_build_does_not_stop_it, (3) ccache_faults::a_paused_owner_ends_a_put_before_the_data_timeout (a put took more than 8 s). Owner rule: all bugs must be fixed; no re-run-alone excuse, no timeout bump without the cause."
created: 2026-12-28T00:00:00Z
updated: 2026-12-28T03:05:00Z
---

## Current Focus

bug_class: Bohrbug with a load-dependent trigger (each test is deterministic once its trigger comes: a descriptor copy in a forked child, or a slow first exec of a new file)

reasoning_checkpoint:
  hypothesis: "(T1) After the test drops the fake sccache listener, a child of another test in the same test process, between its fork and its exec, still has a copy of the listening socket, so a connect works for a short real time. The test passes 2 s of virtual time in a few real milliseconds and does not wait until the socket refuses, so the one server check of the request (step 20) sees a server and starts nothing. (T2, T3) The tests write a new slow-compiler script and use it at once; macOS checks a new program file at its first exec, and under load that check takes seconds to more than a minute, so the time limits of the tests ('no remote write after 60s', 'no compile after 30s') run out before any cache request. (T3 put time) The helper answers the put at 8.001 to 8.008 s by the clock of ccache; the rest of the time that the test measures is its own polling, so a wall-clock limit on the put checks the scheduler of the test, not the product."
  confirming_evidence:
    - "T1: at the failure, calls 0 and a connect still works; the children of the test process at that moment are forked but not yet exec'd: '(slicecache-fd42b)', '(sh)', '(bash)'; the connect stops working within milliseconds after that"
    - "T1: Rust std uses fork+exec, not posix_spawn, when a command sets PATH and names the program with no path (std unix.rs: env_saw_path() && !program_is_path()); a python fork+exec probe kept a closed close-on-exec listener alive 0.3 s during a slow first exec"
    - "T1: 0 of 40 alone, 8 of 19 in the full suite, 2 of the first 2 with only the modules that start children"
    - "T2/T3: ccache log: 4 ccache processes 'Executing .../slow/cc -g -E' and nothing for 58 s; no marker; first exec of a new script 2.4 to 8.8 s, second 0.04 s"
    - "T3: 7 loaded runs (6 in parallel at load 320): ccache 'Storing embedded entry' to 'Remote storage put failed' = 8.001 to 8.008 s; the test measured 8.0 to 9.1 s"
  falsification_test: "T1: with a wait until the socket refuses, the targeted run (test 1 plus compiler_version, setup::, cpp_paths, ccache_helper::start) must pass 30 of 30 under load; a failure with 'calls 0' would refute it. T2/T3: with the slow compiler run once before the test times anything, 'no compile' did not come back; 'no remote write' came back once (02:45) with the held compiler, from the time-window design and a stall with puts over 8 s at the same moment, so the kill tests no longer wait for a write. T3: the put wait by the ccache log must stay below 10 s; a value near 10 s would show a product fault."
  fix_rationale: "T1: the test waits for the state that it needs (the fake server refuses connects) before it moves the virtual clock; the product already checks the server once per second of real time, so a short copy in a child costs it at most one check. T2/T3: run the new script once before the timed part (as the sandbox already does for the helper and sccache), so the first-exec check is over. T3: take the put wait from the ccache log (the clock of ccache), and keep the exact oracles: remote_storage_timeout unchanged, remote_storage_error up, 'did not answer in 8 s' in the log."
  blind_spots: "Production: a forked child of the sccache server could hold its listener after the server dies; the helper then waits for one more server check (1 s). sccache's own bind also refuses while a copy accepts. setup's warm() kills a first run after 30 s; on a very busy Mac the first compiles after setup can then miss the cache (setup prints a warning). Not changed here."
  candidate_causes:
    - "code (test): virtual time runs far ahead of real time while a real kernel state (socket refuses) is assumed"
    - "code (product): server_answers takes any accepted connect as a live server"
    - "environment: macOS first-exec check of new files is slow under load; fork+exec children hold all descriptors until exec"
    - "config: PUT_DEADLINE 8 s vs ccache data-timeout 10 s too tight on a busy machine (refuted: 8.001 to 8.008 s measured by ccache)"
  and_gate: "yes for T1: it needs (a fork+exec child of another test in the window) AND (the one server check of the request falls in that window). For T2/T3: (a new program file) AND (a busy machine that makes its first exec slow)."

hypothesis: see reasoning_checkpoint
test: targeted loaded runs after each fix
expecting: T1 30 of 30; T2 and T3 no 'no remote write' / 'no compile'; put wait < 10 s by the ccache log
next_action: none; fixes committed and verified under load. A human can confirm with a loaded run of `cargo test -p slicecache --no-fail-fast --lib --test ccache_faults --test cpp_faults`.

## Symptoms

expected: the three tests pass on a busy machine as they do alone
actual: under load they fail; test 3 shows a put that takes more than 8 s
errors: (3) assertion "the put took ..." in tests/ccache_faults.rs; (1) and (2) messages not given
reproduction: run the tests while the machine is busy (load 80 to 300); alone they pass
started: seen during the phase 11 measurement work (busy machine)

## Eliminated

- hypothesis: "T1: the listener copy is held by a child that posix_spawn started and that waits in its slow first exec"
  evidence: "python posix_spawn probe, 3 runs with exec stalls of 2.1 to 13.2 s: connects to the closed close-on-exec listener were refused at once. Only fork + exec children held it (1 of 4), and Rust std uses fork + exec for a program name with a PATH of its own"
  timestamp: 2026-12-28T00:55:00Z

- hypothesis: "T2/T3: the preprocessor (`cc -E` through xcrun) is slow because the sandbox TMPDIR is new and empty"
  evidence: "3 runs of `cc -g -E` with a new empty TMPDIR at load 229: 0.08, 0.33, 0.08 s. The stall is the first exec of the new script file (2.4 to 8.8 s), not cc"
  timestamp: 2026-12-28T00:36:00Z

- hypothesis: "T3: PUT_DEADLINE 8 s leaves too little time before the 10 s of ccache on a busy machine (a product fault)"
  evidence: "ccache log clock: the put ends at 8.001 to 8.008 s in 7 runs (load up to 320), 8.001 to 8.002 s in 5 more after the fix (load up to 414), and 8.000 to 8.061 s in the later batches; remote_storage_timeout stayed 0 each time. The slowest answer seen: 8.491 s (02:45, a whole-machine stall, see Evidence), still 1.5 s below the 10 s of ccache"
  timestamp: 2026-12-28T00:57:00Z

- hypothesis: "T3: ccache sends a second put (the manifest) after the first fails, so a put part can wait 2 x 8 s"
  evidence: "ccache 4.14.3 log: 'Marking remote storage backend for slicecache as failed' and 'Not putting in slicecache://local since it failed earlier' right after the first failed put"
  timestamp: 2026-12-28T00:47:00Z

## Evidence

- timestamp: 2026-12-28T00:00:00Z
  checked: .planning/debug/knowledge-base.md
  found: no knowledge base file. The resolved record put-errors-under-load.md (sccache path) is related: a slow store open under load (1.5 s alone, up to 11 s with 45 servers) was the trigger there.
  implication: candidate: a slow open of the store by a new owner under load is a trigger on the ccache path too

- timestamp: 2026-12-28T00:30:00Z
  checked: lib unit suite 15 + 19 runs at load 200 to 350 (120 extra `nice 19 yes`)
  found: test 1 fails often in the full suite ("no new start", owner.rs:919): 8 of 19 runs; 0 of 40 when it runs alone. Two other unit tests also fail under load: setup::tests::warm_runs_the_helper_one_time_with_no_variables (TimedOut after 30 s for a script that only echoes) and cpp_paths::tests::a_new_gcc_gets_the_map_and_is_probed_one_time.
  implication: test 1 needs the other tests of the process; it is not a pure virtual-clock problem

- timestamp: 2026-12-28T00:42:00Z
  checked: test 1 with a debug dump at the failure (temporary)
  found: "calls 0, server answers true": after `sccache.abort()`, settle and 2 s of virtual time, a connect to the fake sccache socket still works, so the request never sees the server end and never starts one
  implication: something still holds the listening socket after the test dropped its listener

- timestamp: 2026-12-28T00:28:00Z
  checked: test 2 at load 210 to 350: 2 of 3 runs failed, later 1 of 8; message "no remote write after 60s" (before the kill). Temporary dump at 58 s: ccache stats all 0, store misses 4, puts 0; ccache log: the 4 ccache processes log "Executing /tmp/slc-.../slow/cc -g -E src/s0N.c" at 00:27:59.69 and nothing after for 58 s; no marker file (no `-c` compile started)
  implication: the stall is in the first runs of the new slow-compiler script, before any cache request; not in the helper or the owner

- timestamp: 2026-12-28T00:38:00Z
  checked: first and second exec of 6 new `#!/bin/sh` files (same text, new files) at load 290, nice 15
  found: first exec 2.4 to 8.8 s, second exec 0.04 to 0.05 s. Same content in each file, so the check is per file, not per content
  implication: macOS checks a new program file at its first exec; under load the check takes seconds (once more than 58 s). The tests write a new slow compiler in each sandbox and time it at once

- timestamp: 2026-12-28T00:40:00Z
  checked: python probe: a close-on-exec listener, a child in its slow first exec, the listener closed in the parent
  found: connects fail at once (refused) while the child still waits in its first exec
  implication: the slow first exec does not hold close-on-exec descriptors; only a descriptor that is not yet close-on-exec can leak

- timestamp: 2026-12-28T00:44:00Z
  checked: test 3 at load 250 to 300, 4 runs with the ccache log printed
  found: one run failed "no compile after 30s" (the first exec of the new slow compiler again; the whole test took 293 s). Passing runs: put 8.0 to 8.3 s after the compile. ccache 4.14.3 marks the backend failed after the first put error ("Not putting in slicecache://local since it failed earlier"), so only one put waits
  implication: a second 8-s put wait is not the cause; the first-exec stall is one cause of test 3 failures

- timestamp: 2026-12-28T00:55:00Z
  checked: python probe with plain fork + exec of a new script (the listener closed in the parent 0.2 s after the fork)
  found: in 1 of 4 runs a connect to the closed close-on-exec listener still worked until 0.52 s, while the child was in its slow first exec
  implication: a forked child can hold a copy of a close-on-exec socket during a part of its slow exec

- timestamp: 2026-12-28T00:56:00Z
  checked: Rust std (library/std/src/sys/process/unix/unix.rs, posix_spawn path)
  found: posix_spawn is not used when `self.env_saw_path() && !self.program_is_path()`; then std forks and execs. The lib tests and the code they test run `sh`, `bash`, `gcc` by name with a PATH of their own
  implication: the lib test process has forked children that hold all its descriptors until their exec

- timestamp: 2026-12-28T00:59:00Z
  checked: test 1 with a temporary dump at the failure; runs with only test 1 and the modules that start children (compiler_version, setup::, cpp_paths, ccache_helper::start)
  found: failures in runs 1, 2, 5, 6, 8 of the first 8. At each failure: calls 0; children of the test process at that moment: '(slicecache-fd42b)', '(sh)', '(bash)' (forked, not yet exec'd), and new scripts; the fake socket then accepted for only 65 to 67 us more
  implication: confirmed: a short real-time copy of the listener in a forked child; the test passes 2 s of virtual time (its one server check) inside that real-time window

- timestamp: 2026-12-28T00:57:00Z
  checked: ccache log timestamps of 7 loaded runs of test 3 ('Storing embedded entry ... from c.o' to 'Remote storage put failed')
  found: 8.003, 8.001, 8.008, 8.002, 8.001, 8.002, 8.001 s; from the failed put to 'CCACHE DONE' 0.002 to 0.044 s; the test's own measure was 8.006 to 9.120 s
  implication: the product answers the put at its 8 s deadline, with 2 s to the 10 s of ccache even at load 320. The extra time is the polling of the test. A real ccache build does not count a timeout here

- timestamp: 2026-12-28T00:58:00Z
  checked: test 2 in 14 passing loaded runs before the fix (load 210 to 350)
  found: after the kill each run printed "0 errors, 0 timeouts": the helper started a new owner within the request deadline each time. All 3 failures (of 17) were "no remote write after 60s", before the kill
  implication: no product fault seen on the owner-restart path; test 2 failed only by the first-exec stall of the new slow compiler

- timestamp: 2026-12-28T01:32:00Z
  checked: test 2 after the fix, cargo run 3 at load 414
  found: "an owner killed: 1 errors, 0 timeouts"; the test passed. The cause of the one error was not captured (no log print then). A temporary print of the ccache 'failed' lines was added for the next batch
  implication: open: 1 error after a kill can be the request in flight at the kill (a link error, expected) or a restart slower than the deadline (a product case)

- timestamp: 2026-12-28T02:14:00Z
  checked: the temporary print in 15 cargo runs (01:50 to 02:16), runs 8, 12 and 14 with errors after the owner kill
  found: each error is "Remote storage get failed: the store owner: unexpected end of file", then "Marking remote storage backend for slicecache as failed" and "Not putting ... since it failed earlier" in the same ccache process; no "did not answer", no "cannot start the store owner"
  implication: closed: the errors are requests that were in flight at the kill (the link ends with EOF). The helper started a new owner for the next requests each time (0 timeouts). Expected, no product fault

- timestamp: 2026-12-28T02:25:00Z
  checked: cpp_faults::a_server_killed_during_a_parallel_build_does_not_stop_it, which failed in 2 of 12 cargo runs at load 312 to 392 ('puts is not 1 or more'); a temporary print of the marker and stderr; an A/B of the binary with and without the warm-up of the slow compiler
  found: at the kill the marker had 20 lines for 16 sources, and after make no server ran (stats null) with 4 'compiling locally': the kill came after the last compile had started, so no later compile started a new server. One run had 0 'compiling locally': the kill came after the build. `lsof` took 1.0 to 1.2 s at load 300, and the first put was seen late. A/B: the base (no warm-up) failed 2 of 6, the fixed one 2 of 5, 4 of 4 with a second copy of the test beside it
  implication: a fourth test defect of the same kind: the kill had to fall inside the 2 s sleep of a compile, and the test saw its trigger late. Not caused by the warm-up. The product did what it should: the clients compiled locally, the build passed

- timestamp: 2026-12-28T02:41:00Z
  checked: a held compiler (a compile after the first batch waits while a hold file is there), with `$$ $PPID $*` in the marker (temporary)
  found: run 1 'no put after 60s': sccache runs `cc -fno-integrated-as -Wa,--version -x assembler -c - -o -` once per server start (and per parallel first request), so that `-c` run took free places of the first batch and all real compiles waited. After the count took only compiles of a `.c` file: the order was s00 to s03 free, s04 to s07 held in the server, the kill, 4 local compiles, s08 to s15 in a new server; the test passed (put seen at 19.5 s, kill at 26.8 s, at load 140 to 180)
  implication: the marker counts only compiles of C files. The 20 lines for 16 sources were 4 assembler probes

- timestamp: 2026-12-28T02:45:00Z
  checked: the ccache_faults binary with the held compiler, all 7 tests in parallel, load 130 to 160 plus 100 `nice 19 yes`
  found: (a) the paused-put test failed before its pause: the first compile of a.c (plain cc, owner not paused) got 'Remote storage put failed: the store owner did not answer in 8 s' (8.491 s from 'Storing'); its gets took 1393 ms (helper start) and 0.92 ms. In the same ccache process the stats lock was held 4.27 s for one small write, and ccache took 3.1 s from its start to 'Compiler:'. (b) helper kill: 'no remote write after 60s' (it waited for a write from the 4 free compiles; the cause was not captured). (c) owner kill: 8 errors, 0 timeouts
  implication: a stall of the whole machine at that moment (a small file write under a lock took 4.3 s). The helper log of the helper-kill failure and the texts of the 8 owner-kill errors were not read before the logs were deleted. It is a candidate reproduction of the reported text 'a put took more than 8 s': the first-write check of the test can fail this way. A put waits for the store sync (commit.rs: data, sync, index entry, success); `origin/feature/phase-12-lazy-durability` makes lazy durability the default and is not in develop. The kill tests no longer wait for a write (the first batch has used the helper and the owner when a compile is held)

- timestamp: 2026-12-28T02:58:00Z
  checked: an F_FULLFSYNC probe on a 4 KiB file in /tmp every 0.2 s at nice 15 (565 samples) beside 2 runs of the ccache_faults binary at load 310 to 413
  found: the slowest sync 0.125 s; both runs 7 of 7 (put wait 8.001 and 8.061 s; owner kill 0 errors; helper kill 4 errors, the 4 held compiles whose helper link ended)
  implication: at that time the store sync was not slow. Whether the 02:45 stall was sync or CPU was not captured; the probe runs beside the final runs too

- timestamp: 2026-12-28T01:55:00Z
  checked: batch of cargo runs (lib + ccache_faults + cpp_faults) while another workload pushed the load to 580 to 694 (2 times the range of the report)
  found: run 1 (load 677): 5 of 7 ccache_faults tests failed: 4 with 'the owner has the store socket' (start_owner waited for the CRSH socket and then read the PID from daemon.sock, which the server binds after it: a race in the test), 1 with setup 'cannot read the version of ccache' (setup gives `ccache --version` 5 s, CCACHE_LIMIT). Run 2 (load 694): 1 failure, the same race. Run 3 (load 583, with a poll for daemon.sock): 'no owner on daemon.sock after 30s'. Runs 4 to 7 (load 102 to 310): all pass
  implication: start_owner now polls for the PID on daemon.sock (the state it needs). At load near 600 to 700 the machine starves processes for tens of seconds (a plain `ps` took more than 120 s); setup's 5 s limit for `ccache --version` then fails setup with a wrong text ('needs 4.13 or later'). That is a product finding outside the three tests; fixed later in 11d6aca (the text names the timeout; the limit is 30 s). The poll at load 583 was replaced by a wait for the daemon.sock file and one lsof (the cause of that one failure was not captured)

- timestamp: 2026-12-28T03:33:00Z
  checked: one run of the whole package (`cargo test -p slicecache --no-fail-fast`, 03:14 to 03:31, load from about 300 down to 26, no extra load)
  found: all targets pass but two, which this branch does not touch: (a) tests/setup.rs the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start: 'warning: a first run of .../bin/sccache did not end within 30 s; the first compile can miss the cache' (the test wants no warning). The first exec of a new copy of the 96 MB sccache took 2.23 s at load 26 (the second 0.10 s); under load the same macOS first-exec check passed setup's WARM_LIMIT of 30 s. (b) tests/timings.rs timings_the_sccache_server_writes_a_line_per_get: 'no get line'; the test notes that a get before the store is open is a miss with no record, so a slow store open under load can leave no get line. Both pass at load 24 (03:34)
  implication: two more load-triggered failures, same class (a first exec or a store open that is slower than the window of the test), not caused by this branch (it changes neither file nor the code they test). Open for the owner: (a) needs a product choice (a longer warm limit, or a test that accepts the warning under load); (b) the test must wait until the store is open before its build

## Resolution

root_cause: "Test defects with one environment trigger (a busy Mac), and no product defect in the three tests. (T1) The unit test passes 2 s of virtual time in a few real milliseconds and assumes that a closed listener refuses at once; a child that another test of the same process forked keeps a copy of the listener until its exec (Rust std forks and execs when a command sets PATH and names the program with no path; under load an exec takes seconds), so the one server check of the request sees a server. (T2, T3) The tests wrote a new slow-compiler script and used it at once; the macOS first-exec check of a new file takes seconds to more than 60 s under load, longer than the 30 s and 60 s limits of the tests. (T2, T3, and the sibling cpp_faults server kill) A fault had to fall inside the 2 s sleep of a compile after a trigger that the test sees late on a busy machine. (T3 put time) The test timed the put with its own polling; by the ccache clock the helper ends the put at 8.00 to 8.06 s. (Seen at the same time, outside the three tests) start_owner read the owner PID once just after the CRSH socket came, before the server bound daemon.sock; and setup named a `ccache --version` that did not end in 5 s as an unreadable version."
five_whys:
  T1:
    - "Why did it fail? The request started no new server ('no new start', calls 0)."
    - "Why no start? At its server check a connect to the fake sccache socket still worked."
    - "Why did it work after the test closed the listener? A forked child of another test in the same process had a copy of the listening socket (children '(slicecache-fd42b)', '(sh)', '(bash)' at the failure)."
    - "Why a copy for that long? Rust std uses fork + exec (not posix_spawn) for a program name with a PATH of the command, and the child has all descriptors until its exec ends; under load the exec of a new script takes seconds."
    - "Why did that decide the test? The test does not wait for the state it needs (the socket refuses); the virtual clock puts the one check inside that real-time window. The product checks once per real second, so it retries after a short copy."
  T2:
    - "Why did it fail? 'no remote write after 60s'."
    - "Why no write? No compile ended: the 4 ccache processes waited for 'slow/cc -g -E' for 58 s."
    - "Why did the preprocessor run hang? It is the first exec of the new script file that the test wrote."
    - "Why is a first exec slow? macOS checks a new program file at its first exec; at load 290 it took 2.4 to 8.8 s per file (0.05 s for the second exec) and more than 58 s at the failure."
    - "Why could the test still fail after a warm-up? It waited for a write and then for a new compile, and the kill had to come while compiles were left: a time window. The held compiler removes the window."
  T3:
    - "Why did it fail? A time limit: 'no compile after 30s' (seen here), the put time measured by the test (reported), or the first-write check before the pause (seen once at 02:45, 'did not answer in 8 s' with the owner not paused)."
    - "Why 'no compile'? The same first exec of the new slow compiler (the whole run took 293 s)."
    - "Why a long measured put? The test measured from its own poll of c.o to its own poll of the ccache exit; on a busy machine its polls are late."
    - "Is the product slow? With the owner paused, the put waits 8.00 to 8.06 s by the ccache log (PUT_DEADLINE 8 s), below the 10 s of ccache; ccache counted no timeout. Once (02:45) a first write with the owner running took 8.49 s, while ccache itself held its stats lock 4.3 s for one small write; the cause was not captured. A put waits for the store sync, so the sync is one candidate (phase 12 lazy durability, not in develop, takes it off the put); CPU starvation of the owner is the other."
    - "Why did the test depend on wall time? It used its own clock for a limit that ccache measures exactly, and its pause had to fall inside a 2 s sleep."
fix: "(T1) owner.rs test: server_ended() waits in real time until a connect to the fake socket is refused before the virtual clock moves (60 s guard). (T2, T3, cpp server kill) tests/common/cpp.rs held_compiler() replaces slow_compiler(): it runs the new script one time before it returns (warm_up), writes a line per compile of a C file, and holds each compile after the first `free` while a hold file is there; the tests add the fault while a compile is held and then remove the file. The kill tests wait for a held compile, not for a write. The cpp server kill waits for the compiles that the killed server started before it compares objects. (T3) the put wait comes from the ccache log ('Storing <kind> entry ... from c.o' to 'Remote storage put failed', same pid) and must be 8 s <= wait < 10 s; the counters and the 'did not answer in 8 s' text stay. (start_owner) wait for the daemon.sock file, then one lsof. (Same lib target, same first-exec cause) compiler_version tests: first_run(); cpp_paths FakeGcc and the setup warm test run the new file one time. (Product, setup) ccache_version() names a `--version` that did not end in time; CCACHE_LIMIT 5 s -> 30 s."
product_check: "A real ccache build: compilers are not new files; the put ends at the 8 s deadline (ccache clock 8.00 to 8.06 s, 0 timeouts); after an owner kill the helper starts a new owner for the next requests (0 timeouts in every run; 0 to 2 errors, each an EOF of a request in flight at the kill). Product changes: setup only (wrong text and 5 s limit at load 677). Open, not changed here: (1) once (02:45, 7 tests in parallel, 1-minute load 128) puts with the owner running passed 8 s in three sandboxes at the same moment while gets took 1 ms; the helper answered an error below the 10 s of ccache, the compile passed, the entry was lost (a miss later). The cause was not captured: the APFS tx_flush lines of the kernel log for 02:45:20 to 02:45:40 show flushes of 20 to 40 ms (close up to 54 ms), no stall of seconds; no F_FULLFSYNC probe ran then (later probes: slowest 0.125 s). A put waits for the store sync (commit.rs), so the sync is one candidate, and phase 12 lazy durability (origin/feature/phase-12-lazy-durability, not in develop) takes it off the put; CPU starvation is the other candidate. The paused-put test can still fail at its first-write check when this comes back. (2) A forked child of a dead sccache server can hold its listener for a moment; the helper then waits one more server check (1 s), and sccache's own bind refuses meanwhile. (3) setup's warm() kills a first run after 30 s; setup then warns that the first compiles can miss the cache, and tests/setup.rs the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start fails on that warning under load. (4) tests/timings.rs timings_the_sccache_server_writes_a_line_per_get fails under load ('no get line') when the store opens after the gets of its build."
oracle_type: "T1 specified (doc of connect(): a server that ends is started again); T3 specified (ccache's own counter and log clock: the put ends before data-timeout); T2 implicit plus specified (build passes, objects byte-equal, 0 timeouts)."
verification:
  - "T1 targeted (test 1 plus compiler_version, setup::, cpp_paths, ccache_helper::start; one test binary): before the fix 5 of the first 8 runs failed with 'no new start'; after it 0 of 30 failed, load 155 to 435 (01:21 to 01:40)"
  - "lib target through cargo (`cargo test -p slicecache --lib`): 3 of 3 pass, 120 tests each, load 145 to 194; 10 more runs: 10 of 10, load 170 to 195. Before the fixes, at load 200 to 350, most full runs failed (test 1, cpp_paths, setup)"
  - "ccache_faults target through cargo (`cargo test -p slicecache --test ccache_faults`): 3 of 3 pass (7 of 7 tests each), load 245 to 414; 2 more binary runs at load 267 to 340: 2 of 2. Put wait by the ccache clock: 8.002, 8.002, 8.002, 8.001, 8.002 s. Owner kill: 0 or 1 errors, 0 timeouts"
  - "revert check: the 'before' runs above are the same commands without the fixes (T1 5 of 8 failed; T2 3 of 17 failed with 'no remote write after 60s'; T3 1 of 14 failed with 'no compile after 30s'. The reported T3 text 'a put took more than 8 s' has one candidate reproduction: the first-write check at 02:45, with a put of 8.49 s and the owner running. The old put-time limit (15 s) was never passed: the largest put that the old test measured was 9.12 s)"
  - "batch with the warm-up only (01:50 to 02:16, 15 cargo runs of lib + ccache_faults + cpp_faults, load 98 to 694): runs 1 to 3 at load 583 to 694 failed in ccache_faults (start_owner x6: 5 one-shot PID reads and 1 poll that ran out at load 583; setup 5 s limit x1; cpp_faults did not run, cargo stops at the first failed target); runs 4 to 15 at load 102 to 470: lib and ccache_faults 12 of 12, cpp_faults 10 of 12 (server kill, see Evidence 02:25)"
  - "final code (commits 48aeef9, dd729bf, 11d6aca), `cargo test -p slicecache --no-fail-fast --lib --test ccache_faults --test cpp_faults`, 6 runs 03:02 to 03:11, load 257 to 442 (1-minute average, machine load plus 100 `nice -n 19 yes`): 6 of 6 pass, each 121 + 7 + 9 tests. Put wait by the ccache clock: 8.002, 8.002, 8.002, 8.017, 8.007, 8.002 s. Owner kill: 0 errors, 0 timeouts. Helper kill: 4 errors (the 4 held compiles, whose helper link ended), 0 timeouts. An F_FULLFSYNC probe beside them: 2702 samples, slowest 0.118 s"
  - "setup: a_ccache_that_does_not_answer_in_time_is_named_so (a fake ccache that sleeps on --version, a 1 s limit) and the other setup unit tests pass"
  - "whole package once (03:14 to 03:31, load about 300 falling to 26): all targets pass except tests/setup.rs (1 of 23) and tests/timings.rs (1 of 3), both load-triggered and outside this branch (see Evidence 03:33); both pass at load 24"
  - "gates: cargo fmt --check clean; cargo clippy --workspace --all-targets -- -D warnings exit 0 (the only warnings are from the sccache fork, a dependency)"
  - "load: the machine load plus 100 to 120 `nice -n 19 yes` (killed by PID after the runs)"
files_changed:
  - crates/slicecache/src/ccache_helper/owner.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/ccache_faults.rs
  - crates/slicecache/src/compiler_version.rs
  - crates/slicecache/src/cpp_paths.rs
  - crates/slicecache/src/setup.rs
  - crates/slicecache/tests/cpp_faults.rs
