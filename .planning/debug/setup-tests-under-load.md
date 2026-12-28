---
status: awaiting_human_verify
trigger: "5 tests in crates/slicecache/tests/setup.rs fail when the machine is busy (load 80 to 300) and pass alone: (1) setup_ccache_stops_when_the_helper_cannot_start and the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start: a first run of a new program copy takes more than 30 s; (2) one_command_gives_all_projects_one_cache_and_one_command_stops_it and cmake_uses_the_launcher_and_a_rebuild_gets_hits: the wait for server stats gets nothing back; (3) setup_ccache_gives_remote_hits_and_off_removes_the_lines: one stats read with no wait gives zeros"
created: 2026-12-28T08:00:21Z
updated: 2026-12-28T09:20:00Z
---

## Current Focus

bug_class: Bohrbug with a load-dependent trigger. Deterministic once the macOS first-start scan of a new program takes longer than a fixed time; load only makes the scan slow.

reasoning_checkpoint:
  hypothesis: |
    Three causes.
    (A, product) install() in src/setup.rs computes one deadline (start + WARM_LIMIT 30 s) for all warm runs. The warm run of the new sccache waits for the macOS scan of a new program (XprotectService; one `ps` reading showed priority 4, so probably a low priority) and can use all 30 s; the helper check then has 0 s, gets Warm::TimedOut, and a TimedOut Required helper is only a warning. So setup --ccache passes with a helper that cannot run, and says that the helper "did not end within 30 s".
    (B, test) The tests read the counts from the live server with the newly installed `slicecache`, whose first start also waits for the scan (72 to 106 s at load 260). The test environment sets SCCACHE_IDLE_TIMEOUT=60, and only sccache requests reset that time (not CRSH or `stats` requests), so the server ends before the first `stats` call can run; each call then fails with "no slicecache daemon listens".
    (C, test) Machine::stats() turns a failed call into {"hits":0,"misses":0,"puts":0}, so the failure looks like a count of 0. The product `stats` exits 2 with the error on stderr; it never prints zeros.
  confirming_evidence:
    - "warm log: every sccache warm TimedOut at 30 s, every helper check after it 'had 0.00s left' (the 4-byte fake helper ends in 0.02 s by itself)"
    - "first start of new copies: 23 s (load 186) for a debug sccache; XprotectService +2.6 s CPU per start; a non-Mach-O file is not scanned"
    - "slc-TlCpPQ: puts stored at +2.7 s and +4.5 s, first stats call took 106.54 s, server idle end exactly 60 s after the last compile"
    - "slc-zYF0Kr: server idle end exactly 60 s after its start although ccache used it through CRSH; the one stats call took 72.34 s and failed"
    - "src/client.rs and src/lib.rs: no time limit and no default value; a failure is exit 2 with empty stdout"
  falsification_test: "(A) a unit test: install a fake sccache that never ends, then a helper that cannot run, with HelperUse::Required and a 3 s limit. With one deadline it must pass (red); with one deadline per program it must fail setup (green). (B, C) with the installed slicecache run once before the waits, an idle end far above a test run, and waits that show the stderr of the last call, the 3 integration tests must pass under load 200+; if a stats call still fails, its stderr shows why."
  fix_rationale: "(A) the deadline belongs to one run: a slow scan of one program must not take the time of the check of another. warm() takes a limit and starts its own clock, so no caller can share a deadline again. WARM_LIMIT stays 30 s: a real install (release copies, 3.5 to 10.8 s at load 240 to 266) has a 3x margin, and a kill does not stop the scan. (B) the test waits for the state it needs: the new program can run (warm_up waits with no limit), the server lives until Drop stops it, and the wait ends when the counts are there. (C) a failed call is an error with its text, not a count."
  blind_spots: "The idle time of a real sccache server ignores ccache (CRSH) and `stats` requests; a server that a cargo build started (idle 600 s) can end during a ccache-only build, and the helper then starts a new one. Not fixed here: it needs a hook in the sccache fork (submodule). I have not measured the scan on Linux (no XProtect; the Linux path is unchanged)."
  candidate_causes:
    - "code (product): one deadline shared by the warm runs of different programs"
    - "environment: macOS scans each new executable at its first exec (XprotectService, probably at a low priority: one `ps` reading showed priority 4); the test binary starts about 70 new debug copies at once"
    - "config (test): SCCACHE_IDLE_TIMEOUT=60 in the test environment, shorter than the first start of a new program under load"
    - "code (test): Machine::stats() invents zeros for a failed call; waits count calls, not the state"
    - "code (product, not a cause of these failures): CRSH and stats requests do not reset the idle time of the server"
  and_gate: "yes for (B): a lost server needs (idle end 60 s) AND (a gap of more than 60 s with no sccache request, which the slow first start of the new slicecache makes). (A) needs (shared deadline) AND (a first sccache start longer than the limit)."

hypothesis: see reasoning_checkpoint
test: unit test for (A) red then green; then the 5 integration tests under load
expecting: red before the product fix, green after; integration tests pass 3 times under load
next_action: none in code. A human can confirm on a real install: run install.sh (or `slicecache setup --ccache`) on a busy Mac; a helper that works must give no "did not end" line, and `slicecache stats` must answer after the first build.

## Symptoms

expected: all tests in tests/setup.rs pass at any load
actual: under load 80 to 300 (32 CPUs), 5 tests fail; alone (quiet machine) they pass
errors: |
  (1) setup --ccache with a helper that cannot run does not fail, or its stderr has "did not end"
      (seen in PR #140: "a first run of a newly copied program takes more than 30 s")
  (2) wait_for / wait_until: "puts is not 2: null" or "not all misses put: {...0...}"
  (3) assert!(machine.stats()["puts"] >= 2) fails: stats() gives all zeros
reproduction: cargo test -p slicecache --test setup on a machine with load 80 to 300
started: seen in PR #140 (2026-12); also on develop before PR #140

## Eliminated

- hypothesis: the store open is slow under load, so the stats socket (bound after the open) is not there in time
  evidence: slc-TlCpPQ stored its 2 puts 2.7 s and 4.5 s after the server start; slc-IDxlgx its 4 puts within 8 s. The store was open long before the first stats call.
  timestamp: 2026-12-28T08:31:30Z

- hypothesis: the product `slicecache stats` gives zeros when it is slow or times out
  evidence: src/client.rs has no time limit and no default value; every failed call in the logs is exit 2 with "no slicecache daemon listens" on stderr and empty stdout. The zeros came from the test helper Machine::stats().
  timestamp: 2026-12-28T08:32:30Z

- hypothesis: the first start is slow because the pages of the new file come from the disk
  evidence: a full copy with `cat` (pages in the cache) was as slow as an APFS clone (1.08 s and 1.42 s against 1.32 s and 1.58 s); a second hard link to a checked inode was fast (0.24 s).
  timestamp: 2026-12-28T08:11:00Z

- hypothesis: the 4-byte fake helper itself is slow to start under load
  evidence: through execvp and /bin/sh it ended with 126 in 0.02 s at load 70; in the warm log it ended in 0.01 to 0.17 s and was TimedOut only because it "had 0.00s left"; 25 of 25 runs of the new unit test (3 s limit) passed at load 337 to 399.
  timestamp: 2026-12-28T08:12:30Z

## Evidence

- timestamp: 2026-12-28T08:00:21Z
  checked: .planning/debug/knowledge-base.md
  found: no knowledge base file. A resolved session exists: put-errors-under-load.md (LateCache put refused while the open runs; bind before storage). Related area (slow store open under load), not the same symptom.
  implication: one candidate - the store open under load is slow, and the slicecache socket binds only after the open

- timestamp: 2026-12-28T08:00:21Z
  checked: crates/slicecache/src/client.rs (stats), src/lib.rs (Command::Stats)
  found: the client has no time limit. `stats --json` prints the stats or fails (exit 2, empty stdout, error on stderr). It never prints zeros.
  implication: the zeros of symptom (3) come from the test helper Machine::stats(), which turns any failed or empty output into {"hits":0,"misses":0,"puts":0}. The product does not report a failure as 0.

- timestamp: 2026-12-28T08:00:21Z
  checked: crates/slicecache/src/sccache_main.rs open()
  found: in the sccache server, the slicecache socket (the one `stats` uses) is bound only after the store open ends (after serve_crsh). Before that, `stats` fails with "no slicecache daemon listens on ...".
  implication: a slow open makes `stats` fail for the whole open time; a test that polls a fixed 200 x 50 ms sees only failures

- timestamp: 2026-12-28T08:00:21Z
  checked: crates/slicecache/src/setup.rs install(), check_helper(), warm()
  found: one deadline `end = now + WARM_LIMIT (30 s)` is shared by the warm run of sccache and by the check of the helper. check_helper() returns Ok on Warm::TimedOut also when the helper is Required (`--ccache`): only a warning "did not end within 30 s".
  implication: when the sccache warm run takes most of 30 s, the helper check gets little or no time, times out, and `setup --ccache` succeeds with a helper that cannot run. This is the failure of symptom (1).

- timestamp: 2026-12-28T08:10:00Z
  checked: first and second start of fresh copies of target/debug/sccache (96 MB) and ccache-storage-slicecache (7.6 MB), `env -i`, script /tmp/slc-dbg-scripts/first_run.sh (copy keeps the name; a copy named `sccache1` acts as a compiler wrapper because of its name and sent compile requests to the real server - that first try was wrong and its processes were killed by PID)
  found: load 80 - sccache first 4.19 s, second 0.06 s; helper first 2.78 s, second 0.05 s. Load 90 - sccache first 2.7 to 3.2 s. Load 186 (posix_spawn test) - first 23.25 s, second 0.02 s.
  implication: only the first start of a new file is slow, and the cost grows with the load

- timestamp: 2026-12-28T08:11:00Z
  checked: copy kind (cp = APFS clone, cat = full copy with pages in the cache, ln = hard link)
  found: cp 1.32 s, cat 1.08 s, link 1.37 s first; a second hard link to the same inode 0.24 s
  implication: not disk page-in (a full copy is as slow); the cost is per file (inode). A file that was checked one time is fast through any name.

- timestamp: 2026-12-28T08:12:00Z
  checked: CPU time of system daemons before and after 3 first starts of new sccache copies (ps TIME)
  found: XprotectService +7.93 s CPU (about 2.6 s per start), syspolicyd +2.68 s; amfid, trustd, mds near 0. XprotectService runs at priority 4 (background QoS) and has 2557 min of CPU in 11 days of uptime.
  implication: macOS scans each new executable file at its first exec (syspolicyd -> XprotectService). The scan runs at background priority, so on a loaded machine it waits behind all other work, and behind the scans of the new binaries of other builds.

- timestamp: 2026-12-28T08:12:30Z
  checked: a new 4-byte "program" (the fake helper of the tests) through execvp: libc falls back to /bin/sh
  found: 0.02 s first and second run, status 126, at load 70
  implication: a non-Mach-O file gets no scan. The fake helper itself is never slow; in the helper tests the slow part is the sccache warm run before it, which shares one deadline with the helper check

- timestamp: 2026-12-28T08:13:00Z
  checked: posix_spawn of a new sccache copy (python os.posix_spawn), times of the spawn call and the wait
  found: posix_spawn returns after 0.01 s; the child ends 23.25 s later (load 186); second run 0.02 s
  implication: the scan holds the child, not the spawn call. The deadline in warm() counts the scan time.

- timestamp: 2026-12-28T08:14:00Z
  checked: kill a new copy 1 s after its start (during the scan), then start it again at once, or after 30 s
  found: the kill ends the process at once (1.01 s). At once after: 13.3 s (it waits for the scan). After 30 s: 0.03 s.
  implication: a kill does not stop the scan; it goes on in the background and its result stays. So the kill at the end of WARM_LIMIT does not waste the scan; it only makes setup print a warning.

- timestamp: 2026-12-28T08:23:00Z
  checked: baseline, full `cargo test -p slicecache --test setup` on develop 14d1035, load 224 -> 242
  found: 18 passed, 5 failed (the same 5), 338 s. (1) setup_ccache_stops_when_the_helper_cannot_start: setup --ccache exits 0; stderr "a first run of .../sccache did not end within 30 s" AND "a first run of .../ccache-storage-slicecache did not end within 30 s" - the 4-byte fake helper, which ends in 0.02 s, is reported as slow. (2) the_installed_...: the plain setup prints "a first run of .../sccache did not end within 30 s". (3) one_command_...: "puts is not 2: null". (4) cmake_...: "not all misses put: {hits:0,misses:0,puts:0}" (the zeros of the helper fallback). (5) setup_ccache_gives_remote_hits_...: `machine.stats()["puts"] >= 2` false.
  implication: reproduced on the first try. Symptom (1) is confirmed as the shared deadline: the helper check got no time left after the sccache warm used all 30 s, and Warm::TimedOut of a Required helper is only a warning, so setup --ccache passed with a helper that cannot run.

- timestamp: 2026-12-28T08:31:00Z
  checked: run 1 with temporary logs (SCCACHE_LOG=debug + SCCACHE_ERROR_LOG per sandbox, each `stats --json` call timed with its stderr, each warm run timed), load 232 -> 266
  found: the same 5 fail. Warm runs - every sccache warm TimedOut at 30 s; every helper check after it "had 0.00s left" and got TimedOut (the 4-byte fake too, in 0.02 s).
  implication: symptom (1) mechanism confirmed by direct measurement

- timestamp: 2026-12-28T08:31:30Z
  checked: one_command_... (sandbox slc-TlCpPQ) server log and stats log
  found: server start 08:28:12.25; [one] "Stored in cache successfully" 08:28:14.92; [two] 08:28:16.72 (both puts done 4.5 s after the start; the store open was fast). The first `slicecache stats --json` started 08:28:16.9 and took 106.54 s (the first start of the new 67 MB `slicecache` copy). Server "shutting down due to being idle" 08:29:16.10 = 60 s after the last compile (SCCACHE_IDLE_TIMEOUT=60 from Machine::command). The stats call ended 08:30:03 - "no slicecache daemon listens"; the 199 calls after it (34 s) got the same.
  implication: the puts happened. The test lost the server: its idle end came before the slow first start of the new slicecache program ended. `null` is the result of the stats call that failed, not of a slow open.

- timestamp: 2026-12-28T08:32:00Z
  checked: cmake_... (slc-IDxlgx)
  found: same pattern. 4 puts stored by 08:28:38.6; first stats call started 08:28:40, took 104.19 s; server idle end 08:29:38.2
  implication: same cause as one_command_...

- timestamp: 2026-12-28T08:32:30Z
  checked: setup_ccache_gives_remote_hits_... (slc-zYF0Kr)
  found: server started by hand 08:29:51.7 (idle 60 s); the two ccache compiles went through the CRSH socket; the one stats call started 08:29:53.6 and took 72.34 s (first start of the new slicecache); server idle end 08:30:51.9 = 60 s after its start, although ccache had used it. The call failed ("no slicecache daemon listens"), and Machine::stats() turned the failure into puts = 0.
  implication: (a) the product `stats` does not give zeros: the test helper invents them. (b) CRSH (ccache) requests do not reset the idle time of the sccache server; only sccache requests do. (c) the test starts the owner by hand with idle 60; the product helper starts it with SCCACHE_IDLE_TIMEOUT=0 (src/ccache_helper/start.rs), and the test comment "the helper starts it only from plan 09-03 on" is out of date.

- timestamp: 2026-12-28T08:38:00Z
  checked: first start of RELEASE copies (what a real install copies) at load 240 to 266, with no test run
  found: sccache (26 MB) 3.48 s, 7.24 s, 8.33 s; helper (3.5 MB) 10.80 s, 4.60 s; second runs 0.05 s
  implication: a real install at this load stays below the 30 s WARM_LIMIT, with about 3x margin. The tests use debug copies (3.7x larger) and start about 70 new copies at once (23 tests x 3 programs), all queued at the one XprotectService; that is why the tests pass 30 s and a real install does not (yet).

- timestamp: 2026-12-28T08:40:00Z
  checked: side effects of the first (wrong) experiment on the real user state
  found: ~/.local/state/slicecache has no file newer than the experiment and no file that names slc-warm; the real server (pid 13467) still runs. The probe requests were "CannotCache(missing input)", so nothing was stored. Also, `spctl developer-mode enable-terminal --help` ran the action: "Terminal added as a developer tool. Enable in the Privacy & Security Settings." (it adds Terminal to the list; it is not on until a person switches it on)
  implication: no real cache or state change from the slicecache side; one macOS list entry was added by mistake and is left for the owner to remove or keep

- timestamp: 2026-12-28T09:16:00Z
  checked: processes after the 3 runs
  found: the loop of the first (wrong) experiment had gone on to a copy named `sccache2` after the kill of the `sccache1` processes: its shell (pid 15538) and 33 `sccache2` processes waited for the real server for about 66 minutes (sleeping, no CPU). All killed by PID; /tmp/slc-warm-SVuS removed; the real server (13467) still runs.
  implication: during that hour these clients waited on the real server of the user; they did not store anything ("CannotCache(missing input)")

- timestamp: 2026-12-28T08:46:00Z
  checked: new unit test setup::tests::a_slow_first_sccache_does_not_take_the_time_of_the_helper_check (fake sccache `exec /bin/sleep 30`, 4-byte helper, HelperUse::Required, limit 3 s) on install_from() with the old shared deadline
  found: RED - "the helper cannot run: ()": install_from returned Ok(())
  implication: the shared deadline alone lets a helper that cannot run pass setup --ccache; no load is needed to show it

- timestamp: 2026-12-28T08:49:00Z
  checked: same test after the fix (warm() takes a limit and starts its own clock)
  found: GREEN, 10 of 10 setup unit tests pass
  implication: hypothesis (A) confirmed

## Resolution

root_cause: |
  (A, product, src/setup.rs) install() used one deadline (start + 30 s) for all warm runs. On macOS the first start of a new program waits for a scan of the file by XprotectService, which runs at background priority; on a busy machine the scan of the new sccache used all 30 s. The helper check after it then had 0 s, got TimedOut, and a TimedOut helper is only a warning, also with --ccache. So setup --ccache passed with a helper that cannot run, and said that the helper "did not end within 30 s".
  (B, test) the tests read the live server numbers with the newly installed `slicecache`, whose first start waited 72 to 106 s for the same scan. The test set SCCACHE_IDLE_TIMEOUT=60, and only sccache requests reset that time (ccache and `stats` requests do not), so the server ended before the first `stats` call could run.
  (C, test) Machine::stats() turned the failed call ("no slicecache daemon listens") into hits/misses/puts = 0. The product does not do that: `slicecache stats` exits 2 with the error on stderr.
  (D, test) the_installed_... required no sccache line on stderr after a new install; when the scan of the new debug sccache takes more than 30 s, the product correctly prints the "did not end within 30 s" warning.
fix: |
  Product: warm() takes a limit and starts its own clock; install_from() (the source folder and the limit are parameters, so a unit test can call it) gives each program its own WARM_LIMIT; sccache_fault() is the warning of the sccache warm run as a small function. WARM_LIMIT stays 30 s.
  Tests: SCCACHE_IDLE_TIMEOUT 1800 (only a backstop; Drop stops the server); Machine::stats() gives Err(status + stderr) for a failed call; wait_until() runs the installed slicecache once with no limit (warm_up), then waits up to 150 s for the state (the server gives up a put at the latest 120 s after its start) and shows the last error; wait_for() uses it; setup_ccache_gives_remote_hits_... waits for 2 puts; the_installed_... allows only the "did not end within" line about sccache; the out-of-date comment about plan 09-03 is replaced.
verification:
  reproduction_before_fix: "baseline on 14d1035 at load 224 to 242: the same 5 tests failed; run with logs at load 232 to 266: the same 5 failed, with the times above"
  target_test: { result: pass, note: "unit test setup::tests::a_slow_first_sccache_does_not_take_the_time_of_the_helper_check green; 25 of 25 runs at load 337 to 399 while the setup binary ran; the 3 failing integration groups pass under load (below)" }
  mutation_check: { result: skipped, reason_if_skipped: "no Stryker or cargo-mutants in this Rust workspace", mutant_killed: "by hand: the fix-site mutant (one deadline for all warm runs) is the code before the fix, and the driving test was red on it" }
  no_op_deletion: { result: flagged, deletion_justified_by_rca: true, note: "the product diff adds behavior (own clock per run). The test diff narrows one assertion in the_installed_...: it allowed no line about sccache, and now allows only the 'did not end within' warning, which the product prints by design when the scan is slower than 30 s (cause A'); a new unit test a_new_sccache_that_runs_gets_no_warning keeps 'silent when it works'. The test diff also removes the zero default of Machine::stats(), which makes failures visible (stronger)." }
  adjacent_tests: { result: pass, suites_run: ["cargo test -p slicecache --lib (122 passed)", "cargo test -p slicecache --test setup (23 passed, 4 runs under load)", "cargo fmt --check", "cargo clippy --workspace --all-targets -- -D warnings"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, note: "the driving unit test ran first on install_from with the shared deadline (red), then with the fix (green); no git revert run, because the test came in the same commit as the fix" }
  loaded_runs_committed_tree: |
    run 1 (f0dc1d0): load 291.76 before, 295.72 after: 23 passed, 0 failed (267 s)
    run 2 (f0dc1d0): load 279.26 before, 417.26 after: 23 passed, 0 failed (269 s)
    run 3 (f0dc1d0): load 435.95 before, 281.61 after: 23 passed, 0 failed (260 s)
    run 4 (f0dc1d0, with the 25-run unit loop at the same time): load 398.76 before: 23 passed, 0 failed (277 s)
  leftovers: "no test server from /tmp/slc-* after the runs (the idle backstop is now 1800 s, so this was checked)"
  oracle_type: "specified (setup --ccache must fail when the helper cannot run; stats gives the numbers or the error)"
  guardrail_verdict: accepted
files_changed: [crates/slicecache/src/setup.rs, crates/slicecache/tests/setup.rs]
five_whys: |
  (A) setup_ccache_stops_when_the_helper_cannot_start, product
    1. Why did `setup --ccache` succeed with a helper that cannot run? check_helper() got Warm::TimedOut, and TimedOut is only a warning, also for a Required helper.
    2. Why TimedOut, when the fake helper ends in 0.02 s? Its warm run had 0.00 s left: install() made one deadline (start + 30 s) for all warm runs.
    3. Why was no time left? The warm run of the new sccache before it took all 30 s.
    4. Why did that run take 30 s? macOS scans each new executable file at its first start (XprotectService: +2.6 s CPU per start of the debug sccache); on a busy machine the scan waits for CPU, and the test binary starts about 70 new copies at once.
    5. Why could one program take the time of another? The deadline belonged to the install, not to the run. Root cause: a shared deadline; the scan is only the trigger.
  (A') the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start, test
    1. Why did it fail? stderr of the plain setup had a line about sccache.
    2. Why? The warm run of the new sccache did not end within 30 s, and setup printed its warning.
    3. Why did it not end? The macOS scan of the new 96 MB debug copy took longer than 30 s at load 230+, with about 70 other new copies in the queue.
    4. Why is that not a product fault? A real install copies release programs (26 MB sccache: 3.5 to 8.3 s at load 240 to 266), and the warning is correct when the scan is slower; the kill does not stop the scan.
    5. Why did the test fail then? It required silence, which depends on the speed of the machine. Root cause: an assertion on wall-clock speed; silence when the warm run works is now a unit test.
  (B) one_command_... and cmake_..., test
    1. Why "puts is not 2: null"? Each of the 200 `stats` calls failed: "no slicecache daemon listens".
    2. Why no daemon? The server had ended: "shutting down due to being idle", 60 s after the last compile.
    3. Why 60 s with no request? The first `slicecache stats` call took 104 to 106 s: the first start of the newly installed `slicecache` waits for the macOS scan.
    4. Why did the server not see the stats calls? Only sccache requests reset the idle time; requests on the slicecache socket do not, and the call was still in its first start.
    5. Why did the test depend on that time? It set SCCACHE_IDLE_TIMEOUT=60 as a guard against leftover servers, shorter than one first start under load, and it counted calls instead of waiting for the state. Root cause: a test time limit below the time of a first start; the puts were stored 2.7 to 8 s after the server start.
  (C) setup_ccache_gives_remote_hits_..., test
    1. Why was puts < 2? Machine::stats() gave the default {hits, misses, puts = 0}.
    2. Why the default? The call failed (exit 2, "no slicecache daemon listens"), and the helper turned any failure into zeros.
    3. Why did it fail? The server, started by hand with idle 60 s, ended 60 s after its start, while the first start of the new `slicecache` (72 s) still ran.
    4. Why did the ccache compiles not keep it? They go through the CRSH socket, which does not reset the idle time of sccache.
    5. Why did the test read once? It took one sample with no wait, and the helper hid the error. Root cause: a test helper that turns an error into a count, plus the idle time of (B).
open_defect: |
  The idle time of the sccache server (SCCACHE_IDLE_TIMEOUT; default 600 s when a cargo or CMake build starts the server) is reset only by sccache requests. ccache requests on the CRSH socket and requests on the slicecache socket (`stats`, `put`, `get`) do not reset it (evidence: slc-zYF0Kr, idle end 60 s after the start although ccache used the server). A user whose server a cargo build started, and who then builds only with ccache for more than 600 s, loses the server during the build; the helper then starts a new one (src/ccache_helper/owner.rs), which opens the store again, and requests in that time can miss. Not fixed here: it needs a hook in the sccache fork (third_party/sccache) so that slicecache can report activity to the server, and this task may not push the submodule. The helper starts its own server with SCCACHE_IDLE_TIMEOUT=0, so a ccache-only user is not hit.
open_defect_2: |
  A copy of our `sccache` with another file name (for example `sccache1`) acts as a compiler wrapper because of its name (sccache treats argv[0] that is not "sccache" as the compiler). Its `--version` call then sends a compile of itself to the running server; the server probes the "compiler" with `-vV`, which is the same program again, and so on. In the wrong first experiment, 32 probe processes (then 33 of `sccache2`) waited below the real server with no time limit, about 00:06 to 01:16 local time (08:06 to 09:16 UTC). They used no CPU, but they probably held compile slots of the real server (32 on this 32-CPU machine); a real client (`sccache .../clang++`, pid 1128) had run for 15:57 at the second kill and ended after it. Builds and timed measurements of other work on this machine in that time can be slower than normal. Not fixed here (sccache fork).
