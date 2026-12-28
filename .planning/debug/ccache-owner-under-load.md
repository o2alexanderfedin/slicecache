---
status: awaiting_human_verify
trigger: "ccache-helper tests fail when the machine is busy (load 80 to 300), pass alone: (1) ccache_helper::owner::tests::a_server_that_ends_during_the_wait_is_started_again, (2) ccache_faults::an_owner_killed_during_a_parallel_build_does_not_stop_it, (3) ccache_faults::a_paused_owner_ends_a_put_before_the_data_timeout (a put took more than 8 s). Owner rule: all bugs must be fixed; no re-run-alone excuse, no timeout bump without the cause."
created: 2026-12-28T00:00:00Z
updated: 2026-12-28T01:25:00Z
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
  falsification_test: "T1: with a wait until the socket refuses, the targeted run (test 1 plus compiler_version, setup::, cpp_paths, ccache_helper::start) must pass 30 of 30 under load; a failure with 'calls 0' would refute it. T2/T3: with the slow compiler run once before the test times anything, 'no remote write' and 'no compile' must not come back in 20 loaded runs. T3: the put wait by the ccache log must stay below 10 s; a value near 10 s would show a product fault."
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
next_action: none; fixes committed and verified under load. A human can confirm with a loaded run of `cargo test -p slicecache --lib --test ccache_faults`.

## Symptoms

expected: the three tests pass on a busy machine as they do alone
actual: under load they fail; test 3 shows a put that takes more than 8 s
errors: (3) assertion "the put took ..." in tests/ccache_faults.rs; (1) and (2) messages not given
reproduction: run the tests while the machine is busy (load 80 to 300); alone they pass
started: seen during the phase 11 measurement work (busy machine)

## Eliminated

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
  checked: test 2 in 13 passing loaded runs (load 210 to 350)
  found: after the kill each run printed "0 errors, 0 timeouts": the helper started a new owner within the request deadline each time. Both failures were "no remote write after 60s", before the kill
  implication: no product fault on the owner-restart path; test 2 failed only by the first-exec stall of the new slow compiler

## Resolution

root_cause: "Three test defects, one shared environment trigger (a busy Mac), and no product defect found. (T1) The unit test passes 2 s of virtual time in a few real milliseconds and assumes that a closed listener refuses at once; a child that another test of the same process forked keeps a copy of the listener until its exec (Rust std forks and execs when a command sets PATH and names the program with no path; under load an exec takes seconds), so the one server check of the request sees a server. (T2, T3) The tests write a new slow-compiler script and use it at once; the macOS first-exec check of a new file takes seconds to more than 60 s under load, longer than the 30 s and 60 s limits of the tests. (T3 put time) The test timed the put with its own polling; by the ccache clock the helper ends the put at 8.001 to 8.008 s."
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
    - "Why did the test meet it? slow_compiler() wrote a new file per sandbox and the test timed its first use; the sandbox warmed only the helper and sccache."
  T3:
    - "Why did it fail? A time limit: 'no compile after 30s' (seen here), or the put time measured by the test (reported)."
    - "Why 'no compile'? The same first exec of the new slow compiler (the whole run took 293 s)."
    - "Why a long measured put? The test measured from its own poll of c.o to its own poll of the ccache exit; on a busy machine its polls are late."
    - "Is the product slow? No: by the ccache log the put waits 8.001 to 8.008 s (PUT_DEADLINE 8 s), 2 s below the 10 s of ccache, at load up to 320; ccache counted no timeout."
    - "Why did the test depend on wall time? It used its own clock for a limit that ccache measures exactly (remote_storage_timeout and its log)."
fix: "(T1) owner.rs test: server_ended() waits in real time until a connect to the fake socket is refused before the virtual clock moves (60 s guard). (T2, T3) tests/common/cpp.rs slow_compiler() runs the new script one time (warm_up) before it returns. (T3) tests/ccache_faults.rs takes the put wait from the ccache log (Storing embedded entry ... from c.o to Remote storage put failed, same pid) and checks 8 s <= wait < 10 s; the counters and the 'did not answer in 8 s' text stay. (Same lib target, same first-exec cause) compiler_version tests: first_run(); cpp_paths FakeGcc and the setup warm test run the new file one time and remove what that run wrote."
product_check: "A real ccache build: compilers are not new files; the put ends at the 8 s deadline (ccache clock 8.001 to 8.008 s at load 320, 0 timeouts); after an owner kill the helper started a new owner within the request deadline in 13 of 13 loaded runs (0 errors, 0 timeouts). No product change. Notes (not changed): a forked child of a dead sccache server can hold its listener for a moment, and then the helper waits one more server check (1 s) and sccache's own bind refuses; setup's warm() kills a first run after 30 s, and setup then warns that the first compiles can miss the cache."
oracle_type: "T1 specified (doc of connect(): a server that ends is started again); T3 specified (ccache's own counter and log clock: the put ends before data-timeout); T2 implicit plus specified (build passes, objects byte-equal, 0 timeouts)."
verification:
  - "T1 targeted (test 1 plus compiler_version, setup::, cpp_paths, ccache_helper::start; one test binary): before the fix 5 of the first 8 runs failed with 'no new start'; after it 0 of 30 failed, load 155 to 435 (01:21 to 01:40)"
  - "lib target through cargo (`cargo test -p slicecache --lib`): 3 of 3 pass, 120 tests each, load 145 to 194; 10 more runs: 10 of 10, load 170 to 195. Before the fixes, at load 200 to 350, most full runs failed (test 1, cpp_paths, setup)"
  - "ccache_faults target through cargo (`cargo test -p slicecache --test ccache_faults`): 3 of 3 pass (7 of 7 tests each), load 245 to 414; 2 more binary runs at load 267 to 340: 2 of 2. Put wait by the ccache clock: 8.002, 8.002, 8.002, 8.001, 8.002 s. Owner kill: 0 or 1 errors, 0 timeouts"
  - "revert check: the 'before' runs above are the same commands without the fixes (T1 5 of 8 failed; T2 3 of 13 failed with 'no remote write'; T3 1 of 11 failed with 'no compile')"
  - "gates: cargo fmt --check clean; cargo clippy --workspace --all-targets -- -D warnings exit 0 (the only warnings are from the sccache fork, a dependency)"
  - "load: the machine load plus 120 `nice -n 19 yes` (killed by PID after the runs)"
files_changed:
  - crates/slicecache/src/ccache_helper/owner.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/ccache_faults.rs
  - crates/slicecache/src/compiler_version.rs
  - crates/slicecache/src/cpp_paths.rs
  - crates/slicecache/src/setup.rs
