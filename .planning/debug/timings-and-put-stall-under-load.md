---
status: awaiting_human_verify
trigger: "(1) tests/timings.rs::timings_the_sccache_server_writes_a_line_per_get fails under load (load 250+) with 'no get line': when the store opens after the gets of the build, no get line is written. (2) Put stall: under load (owner running), several ccache puts took more than 8 s at the same moment in three sandboxes, while gets took about 1 ms; the stats lock of ccache was held 4.3 s for one small write. Owner rule: all bugs must be fixed; five whys; test first; no timeout bump as the only fix."
created: 2026-12-28T03:40:00Z
updated: 2026-12-28T16:45:00Z
---

## Current Focus

hypothesis: "(P1) confirmed and fixed in cc96327. (P2) immediate puts wait for the disk flush of their group (seconds when other processes flush the disk); lazy takes the flush off the put, but in a parallel build a lazy put still waits seconds for the lock of the pending log, which the rewrite of each batch holds across create, rename and reopen"
test: "unit test with a rename that waits: an append during the rename must end; then the j8 cell before (a copy of the old binaries, removed after the measurement) and after the fix"
expecting: "the unit test is red with the old locking (the append waits for the rename) and green after; the lazy j8 put max drops from seconds to the time of one write()"
next_action: "owner check: run a ccache build of a real project beside other work in lazy mode and look at the put times in the ccache log; then decide on the sccache fork change (the server must not end when its notify fails)"

reasoning_checkpoint:
  hypothesis: "a lazy put waits for its pending-log append; the append takes the same mutex that FilePendingLog::rewrite holds across open(O_CREAT), write, rename and reopen; while other processes flush the disk, APFS makes these file calls wait (rename up to 5 s), so in a parallel build a put waits seconds"
  confirming_evidence:
    - "timers, j8 lazy cell with 24 syncers: append mutex wait p95 263 ms, max 1446 ms; rewrite holds the mutex median 1239 ms, max 5158 ms (rename max 4956 ms)"
    - "serial cells: no mutex wait, put tail at most 0.5 s; the store stage is at most 0.5 ms in every cell"
  falsification_test: "with the file calls of the rewrite outside the lock, the j8 lazy put max must drop to the time of one or two write() calls (hundreds of ms at most); if it stays at seconds, another wait is on the put path"
  fix_rationale: "the lock then covers only write() calls (the append, and the snapshot of the rewrite); create, rename and close run outside it. During a rewrite each append writes to the old and the new file, so the file at the path has each line at each moment (a SIGKILL keeps every acknowledged record, as the Phase 12 loss count needs)"
  blind_spots: "a single write() also waits for the disk (append write max 685 ms in the j8 cell); that is not removed. The 02:45 event ran in immediate mode and is not captured again; its cause is consistent with the immediate flush wait, not proven"
  candidate_causes:
    - "code: the lock of the pending log held across slow file calls (confirmed)"
    - "config: the test harness pins immediate mode, so the ccache tests put through the disk flush (seen: immediate put up to 3.4 s)"
    - "environment: APFS makes metadata calls and small writes wait while other processes flush the disk (seen: ccache's stats lock up to 2 s, then 54 s with 8 parallel ccache processes)"
  and_gate: "yes: a put of seconds needs a slow file call (other processes flush the disk) AND an append that comes while a rewrite holds the lock (parallel puts into one store) in lazy mode, or the disk flush itself in immediate mode"

## Symptoms

expected: "(1) the server writes a stage line for each get, also on a busy machine; (2) a put of a small ccache entry ends in much less than the 8 s PUT_DEADLINE of the helper"
actual: "(1) 'no get line' at load 250+; (2) several puts over 8 s at the same moment in three sandboxes (02:45, 7 ccache_faults tests in parallel), gets 1 ms, ccache stats lock held 4.3 s"
errors: "(1) assertion 'no get line' in tests/timings.rs; (2) ccache log 'Remote storage put failed: the store owner did not answer in 8 s' (8.491 s from 'Storing')"
reproduction: "run the tests while the machine is busy (load 250+); add `nice -n 19 yes` processes"
started: "seen in the loaded runs of 2026-12-28 (record ccache-owner-under-load.md, Evidence 02:45 and 03:33)"

## Eliminated

- hypothesis: "(P1) CPU load alone makes the store open late, so the get has no line"
  evidence: "13 of 13 runs passed at load 150 to 196 and with 12 F_FULLFSYNC loops; the store was open 2.85 to 7.2 s after the start, before the get in each run. The trigger needs an open later than PATIENCE (5 s) and a get before it"
  timestamp: 2026-12-28T03:50:00Z

- hypothesis: "(P2) CPU starvation of the server threads makes the put take seconds"
  evidence: "the cells with no disk stress at load 146 to 184 (350 `nice -n 19 yes` plus the machine): lazy put 0.5/21.8/37.0 ms, immediate 324/466/613 ms (all of it the sync); the store stage at most 0.5 ms. Only the disk stress makes puts long"
  timestamp: 2026-12-28T04:45:00Z

- hypothesis: "(P2) a lazy put waits for a lock that the batch holds during its sync (store writer, redb header lock, IndexWrites)"
  evidence: "store stage at most 0.5 ms in all cells while the batch synced every second; redb 5 commit() takes its header lock for each header write and not across storage.flush(); IndexWrites is taken by the batch and the collection only, not by a put or a get"
  timestamp: 2026-12-28T04:45:00Z

- hypothesis: "(P2) a blocking call on the runtime or a wait before the engine (CRSH, LateCache, timings queue) makes the put long"
  evidence: "the ccache put time is the engine total plus 0.5 ms in all cells (no wait outside the engine); the timings writer uses try_send; store and log calls run in spawn_blocking"
  timestamp: 2026-12-28T04:45:00Z

## Evidence

- timestamp: 2026-12-28T03:40:00Z
  checked: ".planning/debug/knowledge-base.md; resolved records"
  found: "no knowledge base file. Related records: put-errors-under-load.md (a slow store open under load: 1.5 s alone, up to 11 s with 45 servers), setup-tests-under-load.md, and ccache-owner-under-load.md on origin/bugfix/ccache-owner-under-load (its Evidence 02:45 and 03:33 are the source of both problems here)"
  implication: "candidate for P1: a slow store open under load (known trigger). Candidate for P2: a put that waits for the sync (immediate mode) or for CPU"

- timestamp: 2026-12-28T03:45:00Z
  checked: "late_cache.rs, sccache_main.rs, daemon.rs engine(), slicecache-core engine.rs Tally"
  found: "LateCache::get waits for the open until PATIENCE (5 s after the start), then answers a miss itself and only counts it in EarlyMisses (the stats add it). The stage records come only from the Tally of the Engine, and the Engine (with its JsonlTimings) is made inside open(). So a get that LateCache answers has no record. A put that LateCache refuses (the open failed or did not end in OPEN_LIMIT) has no record either. The comment in the test says this is known ('a miss with no record')"
  implication: "the records are lost by design, not by a fault of the writer; the stats count the miss but the records do not, so the record file does not match the stats"

- timestamp: 2026-12-28T03:50:00Z
  checked: "tests/timings.rs timings_the_sccache_server_writes_a_line_per_get with a temporary dump of the stats and all records; 4 runs at load 150 to 158 (machine load plus 220 `nice -n 19 yes`), 6 runs at load 185 to 196 (350 yes), 3 runs at load 154 to 186 with 12 F_FULLFSYNC loops beside (each loop: 4 KiB write and F_FULLFSYNC, slowest sync 356 to 510 ms)"
  found: "13 of 13 pass. Each run: 1 lookup (only the library crate is cacheable, SCCACHE_CACHE_LINKED=0), 1 get line 'miss' and 1 put line 'stored'. The get has at_us 2.85 to 7.2 s on the clock that open() makes, so the store was open before the get came. CPU load does not slow the open; the put total is 109 to 191 ms (all of it sync_us) with the yes processes, and 526 to 867 ms with the 12 syncers"
  implication: "the trigger is not CPU load: the open must end more than PATIENCE (5 s) after the server start AND after the get. The recorded trigger is many stores that open at the same time (11 s with 45 servers, put-errors-under-load.md); the failing run of 03:33 was a whole-package run. A natural reproduction is not repeatable here, so the red test makes the open late on purpose"

- timestamp: 2026-12-28T03:58:00Z
  checked: "new test timings_a_get_before_the_store_is_open_writes_a_miss_line: the test holds daemon.lock of the store for the whole build (another process has the store), so the get comes before the open and waits PATIENCE; then it gives the lock back, waits until the server has opened the store (daemon.sock accepts), stops the server and reads the file"
  found: "before the fix: `assertion left == right failed: []`, right 1: sccache counts 1 lookup (a miss), the file has 0 get lines. This is the reported symptom ('no get line') through the same code path (LateCache answers the get itself)"
  implication: "confirmed: a get that LateCache answers has no record. The same holds for a put that LateCache refuses. A dropped get (sccache read timeout, 60 s by default in the fork, compiler.rs:253) would also have none"

- timestamp: 2026-12-28T04:03:00Z
  checked: "the fix (records for the requests that LateCache answers itself; one writer and one clock made in storage() and given to LateCache and to the engine), `cargo test -p slicecache --lib late_cache` and `--test timings` at load 174"
  found: "12 of 12 late_cache unit tests (4 new) and 4 of 4 timings tests pass; the new integration test has 1 get line 'miss' (bytes 0, stages 0) and 1 put line 'error'"
  implication: "each get and each put of the sccache server has one line now, also when the store opens late"

- timestamp: 2026-12-28T04:05:00Z
  checked: "P2 code path of a ccache put: helper OwnerBackend (PUT_DEADLINE 8 s) -> CRSH Server on the runtime of the sccache server -> CacheBackend::put -> LateCache -> Engine::put: store() (chunks into the open pack of SliceFS, in memory; a full 32 MiB pack goes to an upload thread) -> commit_blob. Immediate: GroupCommit::submit waits for the group sync (SliceFS flush with F_FULLFSYNC, then the redb commit with its syncs). Lazy: submit_lazy (pending map) and log_pending (FilePendingLog::append under the file mutex, which FilePendingLog::rewrite of each batch holds across create, write, rename and reopen). The CppSandbox of the tests sets SLICECACHE_DURABILITY=immediate, so the ccache_faults runs of 02:45 had immediate puts (develop has no lazy mode at all)"
  found: "in immediate mode a put waits for the disk flush of its group; in lazy mode the only file I/O before the ack is the append of the pending log, and its wait for a rewrite that holds the same mutex. redb 5 takes its header lock per write, not across the flush of a commit, so a read (the get before a ccache put) does not wait for a commit"
  implication: "candidates: (a) immediate puts wait for F_FULLFSYNC, which a busy disk makes slow; (b) lazy puts can still wait for the file operations of a pending-log rewrite; (c) CPU starvation of the server threads"

- timestamp: 2026-12-28T04:15:00Z
  checked: "driver put_stall.py (not in the repo; a copy is in the temporary folder /tmp/agent-abc-work/storm-logs): 3 sandboxes at the same time, each with its own helper and sccache server (dedicated store, HOME, SCCACHE_DIR, SCCACHE_CONF; the socket comes from the store path), 20 ccache compiles of new C files each after one warm-up compile, so 120 puts (2 per compile); stage records of the server and the ccache log ('Stored <key> in slicecache://local (X ms)', stats.lock hold). Machine load plus 350 `nice -n 19 yes`; stress beside the compiles: none, or N processes that write 4 KiB and F_FULLFSYNC it in a loop"
  found: "values median/p95/max in ms. Immediate, no stress (load 149 to 161): put total 324/466/613, all of it sync_us; ccache 324/466/613. Lazy, no stress (load 146 to 184): put total 0.5/21.8/37.0, the tail in sync_us (submit_lazy plus the pending-log append); ccache 1.0/22.3/37.6. Immediate, 12 syncers (load 194 to 202): put total 1121/1563/1744; ccache stats lock 386/886/1016 (a small write and rename of ccache waits for the disk too). Lazy, 12 syncers (load 160 to 195): put total 37.6/127/479, all in sync_us; stats lock 88/657/1045. No put failed"
  implication: "(a) confirmed: an immediate put is the disk flush of its group, and a busy disk makes it 1 to 2 s with 12 syncers; ccache's own stats write stalls at the same time, as at 02:45 (4.3 s). Lazy removes the flush from the put (median 1121 -> 38 ms), but its tail still grows with the disk stress (max 479 ms): (b) is still open"

- timestamp: 2026-12-28T04:31:00Z
  checked: "the whole series (same driver, 120 puts per cell, values median/p95/max in ms of the put total of the stage records; the ccache time is the same plus 0.5 ms; 0 failed puts in all cells)"
  found: |
    stress        load      immediate put           lazy put            ccache stats lock (imm / lazy, max)
    none          146-184   324 / 466 / 613         0.5 / 21.8 / 37.0   85 / 61
    fsync x12     160-202   1121 / 1563 / 1744      37.6 / 127 / 479    1016 / 1045
    fsync x24     96-155    1758 / 2259 / 2577      47.9 / 234 / 394    1332 / 1361
    fsync x48     97-114    2163 / 2873 / 3443      63.4 / 191 / 353    1438 / 1993
    rename x24    93-153    449 / 688 / 986         0.6 / 20.8 / 62.3   159 / 249
    In all cells the store stage (write_us) is at most 0.5 ms; the time is in sync_us
  implication: "the immediate put grows with the disk stress up to 3.4 s (two group flushes: the one that runs when the put comes, then its own). The 02:45 event is consistent with this (ccache held its stats lock 4.3 s for one small write, about 3 times the 1.4 s here at 48 syncers, so two flushes can pass the 8 s PUT_DEADLINE), but that event itself cannot be captured again. With one compile at a time per store, lazy keeps every put below 0.5 s in the same cells"

- timestamp: 2026-12-28T04:45:00Z
  checked: "temporary timers in FilePendingLog (not committed): mutex wait and write time of each append, and wait, snapshot+create+write, rename, reopen of each rewrite, into pending.log.debug; one lazy cell with 24 syncers (load 134 to 260), 3 servers, 40 appends and 21 rewrites each"
  found: "append mutex wait 0.0 ms in all 120 appends (max 0.0). Append write (one write() of a line of about 150 bytes to an O_APPEND file, no sync) median 40 to 61 ms, p95 170 to 197 ms, max 180 to 296 ms. Rewrite: create+write 61 to 96 ms median, rename 57 to 64 ms median, reopen 52 to 102 ms median, total 223 to 296 ms median, max 836 ms; it never made an append wait"
  implication: "in this workload no append waited for a rewrite, but it cannot show that wait: each store gets one serial compile (a put pair about each 10 s), and the batch and its rewrite come 1 s after the put that started them. The lazy tail here is the write() call itself: APFS makes a small write that grows a file wait while other processes flush the same disk (the same effect holds ccache's stats lock up to 2 s in these cells)"

- timestamp: 2026-12-28T04:57:00Z
  checked: "the same timers, 1 sandbox with 8 ccache compiles at the same time into one store (as `make -j8`), 48 compiles, lazy, 24 syncers (load 54 to 150)"
  found: "append mutex wait median 0, p95 263 ms, max 1446 ms; append write median 68 ms, max 685 ms. Rewrite (each holds the mutex from its start to its end): create+write median 131 ms, max 1004 ms; rename median 484 ms, p95 2090 ms, max 4956 ms; reopen median 70 ms, max 701 ms; total median 1239 ms, max 5158 ms. Put total (with the timers, which add their own file write) median 388 ms, p95 1055 ms, max 1834 ms"
  implication: "(b) confirmed for a parallel build: the rewrite of each batch holds the lock of the appends across create, rename and reopen, and one rename took 5 s; a put whose append comes then waits for all of it. A lazy put can take seconds. The timers made the put totals larger, so the before and after numbers come from runs with no timers"

- timestamp: 2026-12-28T05:13:00Z
  checked: "before the fix, no timers (a copy of the binaries of a832ad3, removed after the measurement): 1 sandbox, 48 ccache compiles, 8 at a time, 24 syncers; lazy cell, then immediate cell"
  found: "lazy (load 82 to 124): put total median 106 ms, p95 549 ms, max 1412 ms; 96 stored, 0 failed. Immediate (load 115 to 132): put total median 2562 ms, p95 6161 ms, max 8100 ms; 3 of 96 ccache puts failed with 'Remote storage put failed: the store owner did not answer in 8 s' (the text of the report); ccache stats lock up to 6.5 s"
  implication: "the reported symptom is reproduced in immediate mode (the mode of the test harness): a put waits for two group flushes of a busy disk and passes the 8 s PUT_DEADLINE. Lazy removes the flush from the put, but a lazy put still takes up to 1.4 s because of the pending-log lock"

- timestamp: 2026-12-28T05:16:00Z
  checked: "new unit test pending_log_an_append_does_not_wait_for_the_rename_of_a_rewrite (a rename that waits until the test lets it go on; an append during it must end), with the rename seam but the old locking"
  found: "FAILED after the 30 s guard: 'the append waited for the rename of the rewrite'. The second new test (a failed rename keeps the old file) passes with the old code"
  implication: "the test reproduces the lock wait without a busy disk"

- timestamp: 2026-12-28T05:23:00Z
  checked: "the fix (FilePendingLog: create, rename and close of a rewrite outside the lock of the appends; during a rewrite each append writes to both files), the same j8 lazy cell with 24 syncers"
  found: "10 of 10 pending_log unit tests pass. j8 lazy after (load 179 to 229, a higher load than before): put total median 60 ms, p95 175 ms, max 337 ms; 96 stored, 0 failed (before: 106 / 549 / 1412 ms). The 5 slowest puts: before 1412, 1291, 956, 643, 553 ms; after 336, 271, 205, 189, 185 ms. In this pair the slowest F_FULLFSYNC of the storm was 1.5 to 2.2 s before and 0.5 to 0.7 s after, so a second pair runs in the other order"
  implication: "with the fix the lazy put is the time of its write() calls only"

- timestamp: 2026-12-28T05:33:00Z
  checked: "a second pair of the same j8 lazy cell in the other order: after first (load 156 to 217), then before (load 153 to 162)"
  found: "after: 63.5 / 230 / 479 ms; before: 63.2 / 272 / 558 ms; 0 failed puts in both. The slowest F_FULLFSYNC of the storm was 0.5 to 0.7 s in both runs"
  implication: "with a moderate disk stall (slowest flush below 1 s) both versions have the same median and a similar tail: the time of the write() calls. The lock wait of the old code adds seconds only when the disk stalls longer (first pair before: slowest flush 1.5 to 2.2 s, put max 1.4 s; timed run: rename 5 s, append wait 1.4 s). The unit test shows the wait without a busy disk"

- timestamp: 2026-12-28T05:42:00Z
  checked: "mutants, one at a time, each with the targeted unit tests (late_cache or pending_log), then `git checkout` of the file"
  found: "4 of 4 killed. P1: the guard records outcome error for a miss (killed by a_get_before_a_slow_open_ends_has_a_miss_record); no hand_over when the cache is open (killed by a_request_to_the_open_cache_has_no_record_of_the_late_cache). P2: no copy of the append to the new file (killed by pending_log_an_append_does_not_wait_for_the_rename_of_a_rewrite: the new file lacks the line); the new file replaces the old one also after a failed rename (killed by pending_log_a_failed_rename_keeps_the_old_file)"
  implication: "the tests check the cause, not only the symptom"

- timestamp: 2026-12-28T05:52:00Z
  checked: "first loaded run of --lib, timings, ccache_faults, durability (load 229 at the start: 500 `nice -n 19 yes` plus the machine, and 24 F_FULLFSYNC loops beside)"
  found: "lib 150/150, durability 5/5, timings 4/4. ccache_faults 5/7: a_paused_owner_ends_a_get_before_the_data_timeout ('the compile took 15.7 s') and an_owner_that_cannot_open_the_store_costs_a_compile_one_wait ('the compile took 17.6 s'), both by the limit of the test on the whole compile (DATA_TIMEOUT + LOADED = 15 s, the clock of the test). The ccache log of the j8 runs at load 229 shows why: ccache took 20 s from its start to 'Compiler type'. The put test already takes its wait from the ccache log (fix of ccache-owner-under-load.md)"
  implication: "a test bug of the same class: the limit is on work that the product does not do (the start of ccache, the compiler), on the clock of the test. The get tests now take the get wait from the ccache log ('Manifest key' to 'Remote storage get failed', same pid): at least GET_DEADLINE for a paused owner, below the 10 s of ccache, and one failed request for the no-store test. Check run: the no-store test passed with 'ccache waited 5.03 s; the compile took 23.0 s'"

- timestamp: 2026-12-28T06:06:00Z
  checked: "the same check run, the paused-get test, at load 430 to 510 (other projects on the machine plus my 500 yes)"
  found: "it failed in start_owner at `sccache --start-server` (line 60, the client of sccache did not get the start of the server). The panic text was cut by my filter, so the cause is not captured; the fork waits SERVER_STARTUP_TIMEOUT (10 s, commands.rs:55) for the server"
  implication: "a load far above the 250 of the report (the outside load alone was 400 to 500 for some minutes). I removed my extra yes processes and run the final runs at about load 250 to 300"

- timestamp: 2026-12-28T06:30:00Z
  checked: "two more runs of --lib, timings, ccache_faults, durability with 24 F_FULLFSYNC loops beside (load 315 to 155 in run 1, 155 to 130 in run 2; slowest flush of the loops 2.0 s and 2.5 s). Logs kept in /tmp/agent-abc-work/storm-logs"
  found: "lib 150/150 and timings 4/4 in both. Run 1: ccache_faults 5/7 (start_owner 'the server does not serve <crsh>' after 30 s; 'no held compile after 60s'), durability 4/5 ('the stop must not wait for the sync interval: Timeout', 20 s). Run 2: ccache_faults 4/7 (start_owner 30 s twice; the no-store test: my first get_wait started at 'Manifest key', which also counts the start of the helper in that compile: 10.7 s, of which the get was 5.7 s), durability 5/5. In none of these runs did a ccache put fail"
  implication: "open findings under this synthetic disk stress, not under the load of the report: the 30 s wait for the CRSH socket (the server opens the store first; the open does several full syncs), the 60 s wait for a held compile, and the 20 s stop of a lazy daemon (its last batch syncs). The durability stop is not attributed: the same HEAD passed it once and failed it once beside the loops, and the old pending log never ran there (later done, see 08:20). No guard was made longer in that step (two were made longer later, in aa2568e, see 08:20 and 08:40). get_wait now starts at the line before the failed get in the same process"

- timestamp: 2026-12-28T06:57:00Z
  checked: "acceptance batch A: 3 runs of --lib, timings, ccache_faults, durability with only `nice -n 19 yes` load (1000 processes) and the outside load, no storm (logs in /tmp/agent-abc-work/storm-logs/accept-a.*.log)"
  found: "run 1 (load 265 at the start): lib 149/150 (compiler_version a_slow_compiler_is_no_and_its_answer_is_not_kept: 'started.elapsed() < 3 s' failed), ccache_faults 6/7 (a_paused_owner_ends_a_get_before_the_data_timeout: `sccache --start-server` stderr 'Timed out waiting for server startup'), durability 5/5, timings 4/4. Run 2 (load 250 to 428): all pass. Run 3 (load 333 to 418): all pass"
  implication: "two more load failures, neither in the code of this fix. (a) The probe test limited the probe to 3 s on the clock of the test, but Rust's spawn waits for the exec of the child, and macOS checks a new script at its first exec; fixed in a19f3d6: the fake compiler writes a file after a 60 s sleep, and the file must not be there when the probe ends (a mutant probe that waits for the compiler fails the test). (b) The sccache client of the fork waits 10 s for the start of its server (SERVER_STARTUP_TIMEOUT, commands.rs:55); when it gives up, the server cannot connect to the notify socket, and `notify_server_startup(...)?` (server.rs:654) makes it end before it serves. So the start fails at once on a busy machine, also for the helper, which starts the owner the same way (ccache_helper/start.rs). The change is in the fork (another agent owns it): the server should go on when its notify fails, so that the next request finds it. Not changed here; the start wait of the fork was not made longer"

- timestamp: 2026-12-28T07:28:00Z
  checked: "acceptance batch B on the final code (a19f3d6): 3 runs of the same targets; my yes load was taken away while the outside load (other projects on the machine) went from 212 to 640 (logs in /tmp/agent-abc-work/storm-logs/acceptb.*.log)"
  found: "run 1 (load 212 at the start, 557 to 640 during durability): lib 150/150, ccache_faults 7/7, durability 4/5 (the 20 s stop again), timings 4/4. Run 2 (load 591 to 640): lib 147/150 (three setup warm tests: 'TimedOut', 13.3 s, a first run 'did not end within 3 s'), ccache_faults 2/7 (three `sccache --start-server` 'Timed out waiting for server startup', two 'the owner has the store socket' from lsof), durability 5/5, timings 4/4. Run 3 (load 591 at the start, then the machine got free): all pass"
  implication: "at 2.5 times the load of the report the limits of the start of programs fail (setup warm limits, the 10 s start wait of the fork, lsof). None is in the code of this fix. The durability stop passed 3 of 3 in batch A (load 250 to 428) with the pending-log fix, and the file calls of a rewrite are not more than before (create, write, rename, and a close instead of a reopen), so the stop failures at load 640 and beside the storm are not attributed to the fix"

- timestamp: 2026-12-28T08:20:00Z
  checked: "the lazy SIGTERM test alone, 8 runs with the daemon of HEAD and 8 with the daemon built from the pending_log.rs of a832ad3 (the code before the fix), in turns, beside 24 F_FULLFSYNC loops; `sample` of the first daemon of each run for 60 s (logs and samples in /tmp/agent-abc-work/storm-logs/dur, a temporary folder)"
  found: "the 20 s stop limit failed 4 of 8 with the old pending log and 4 of 8 with the new one. In the samples, the time of the stop is in SliceFS: SharedDir::write_pack -> rename of the new pack (6.4 to 22.5 s in the runs that failed, in both variants) and ChunkStore::renew -> SharedDir::swap_value -> rename (up to 11 s); the redb sync 0.4 to 0.9 s; FilePendingLog append and rewrite 0.2 to 1.0 s in both variants. Lock waits under the SliceFS writer were at most 17 samples, so the sync did not wait for the renew"
  implication: "the stop failure predates the fix and is not in slicecache code: the test limited the stop, which must sync the store, to 20 s, and a SliceFS rename beside a flush storm takes longer. Test fix in aa2568e: the limit is a tenth of the 3600 s interval (it only tells a stop that waits for the interval from one that does not), and the test prints the stop time. With the fix, 3 runs beside the storm passed; the stop took 3.9 s, 3.0 s and 31.4 s. The slow publish rename is SliceFS speed (upstream)"

- timestamp: 2026-12-28T08:35:00Z
  checked: "the start of the linked sccache with `server_startup_timeout_ms = 1` in a sandbox sccache.conf, so that the client gives up at once (SCCACHE_ERROR_LOG with SCCACHE_LOG=debug)"
  found: "the client said 'Timed out waiting for server startup' (exit 2). The server log: 'server started, listening on /tmp/slicecache-501/<hash>.sock', then 'notify_server_startup(Ok ...)', then 'sccache: error: No such file or directory (os error 2)', and the process ended. The socket file stayed; `sccache --stop-server` then said 'couldn't connect to server: Connection refused'"
  implication: "observed, not only read: when the client stops waiting (10 s by default) before the server is ready, the server cannot reach the notify socket and ends, and leaves its socket files. This explains the 'Timed out waiting for server startup' failures of start_owner and, with the stale daemon.sock, the two 'the owner has the store socket' failures (lsof finds no process). The product exposure: the ccache helper starts the owner the same way (ccache_helper/start.rs), so on a busy machine a start can fail and leave no owner until the next start. The fix belongs in the fork (another agent owns it): a failed notify must not end the server (log it and serve). Not changed here"

- timestamp: 2026-12-28T08:40:00Z
  checked: "the three setup warm tests that failed in batch B run 2 (setup.rs:892, 911, 928)"
  found: "warm_stops_waiting_for_a_slow_helper took 13.3 s with a 300 ms limit; warm_tells_a_helper_that_does_not_start_from_a_slow_one got TimedOut from a 5 s limit on a program that ends at once; a_slow_first_sccache_does_not_take_the_time_of_the_helper_check got a warning ('did not end within 3 s') where it expected an error. warm() starts its clock before the spawn, and the spawn waits for the first exec of the new file, which macOS checks (same class as the probe test of a19f3d6)"
  implication: "test fix in aa2568e: the first test checks that a file which the helper writes after a 60 s sleep is not there; the second gives the program a 120 s guard; the third accepts the warning only when the call took at least two limits (sccache limit plus a full limit of its own for the helper). Mutants: a warm that waits for the end fails the first test (61 s); one time for both checks fails the third (5.3 s, below the 6 s bound). Under heavy load the third test cannot tell that mutant from a slow exec, because both end in the same warning"

- timestamp: 2026-12-28T08:45:00Z
  checked: "tests/ccache.rs (adjacent target, with the immediate pin) one time at HEAD with no added load (outside load about 100)"
  found: "an_owner_that_cannot_start_is_a_fast_error failed two times: the compile took 19.5 s and 13.0 s against an 8 s limit on the clock of the test. In the ccache log of the 13 s run, ccache itself took 2.5 s to find the type of the compiler, and the failed get ('cannot start the store owner: cannot run sccache: No such file or directory') came 0.76 s after the line before it"
  implication: "same class as the get test of ccache_faults: the limit measured the whole compile. Test fix in 32fdfe5: the test checks the text of the start fault (not a deadline) and the get wait by the clock of ccache, below the 5 s get deadline of the helper; the log helpers move to common/cpp.rs. Green at load 105 (11.8 s). A mutant that waits 6 s after a failed start fails the text check (the helper then answers from its deadline)"

- timestamp: 2026-12-28T09:50:00Z
  checked: "tests/sccache.rs lazy_puts_survive_the_idle_end_of_the_server: the poll of the store stats now says what it saw when it fails; 8 runs of the test alone at load 218 to 359, then 3 runs of the whole sccache target at load 200 to 266"
  found: "alone: 8 of 8 pass. Whole target: run 3 failed: 'puts is not 2 after 57.2 s; the last stats that the store gave: null; a server holds the store: false' (no stats at any poll; the server had ended). The sccache server of the fork resets its idle timer only when a request arrives (ShutdownOrInactive, server.rs:2545), not while a compile runs, and waits at most 10 s for open requests after that. A probe with a 1 s idle time (the server ends inside and after the build): the pending log was empty, and the rebuild had hits 2, puts 0, lost_puts 0, entries 2"
  implication: "a test race, not a lost put: with the other 35 tests beside it, the 30 s idle end of the server came before the poll of lazy_build read the stats, and the product kept the lazy puts over the early end. Test fix in 36ed094: a request to the server each second (sccache --show-stats, each one without a wait for the one before) from before the build until the puts are read, then the idle end (10 s). Red/green with a 3 s idle time: without the requests the test fails with the same text (50 s, null, no server); with them it passes 2 of 2"

## Resolution

root_cause:
  - "P1: only the engine wrote stage records, and open() made the engine and its timings writer. The LateCache of the sccache server answers a get itself (a miss) when the store is not open 5 s after the start, refuses a put when the open failed or did not end in time, and drops a request that its caller drops: these requests had no record. When the store opens late (many stores open at the same time under load), the gets of the test build come before the open, and the file has no get line"
  - "P2, immediate mode (the mode that the test harness pins): a put waits for the flush of its group (SliceFS sync with F_FULLFSYNC, then the redb commit). While other processes flush the same disk, a flush takes seconds and a put can wait for two, so it passes the 8 s PUT_DEADLINE of the helper"
  - "P2, lazy mode (the default of this branch): the flush is off the put, but FilePendingLog::rewrite held the lock of the appends across create, rename and reopen. On a busy disk these calls wait for seconds (rename up to 5 s), so in a parallel build a lazy put waited up to 1.4 s for the lock"
five_whys:
  P1:
    - "Why no get line? The get was answered by LateCache before the store was open, and LateCache wrote no record."
    - "Why no record? The records came only from the Tally of the engine, and the engine did not exist before the open."
    - "Why did the engine own the writer? open() made the engine, its clock and its JsonlTimings together, so nothing outside the open could write a line."
    - "Why was the store open late? Under load many stores open at the same time; an open of more than PATIENCE (5 s) makes each get before it a miss of LateCache."
    - "Why did no test catch it? The test assumed a store that opens fast; its comment named the gap ('a miss with no record') but no test checked it, and the stats (which count the early misses) were not compared with the lines."
  P2:
    - "Why did a put take more than 8 s? It waited for the flush of the store (immediate mode), and while other processes flushed the disk one flush took seconds and the put waited for two."
    - "Why immediate mode? The test harness pins immediate so that the tests do not change with the default; develop has no lazy mode."
    - "Why can a lazy put still wait seconds? Its append to the pending log takes the lock that the rewrite of each batch held across create, rename and reopen, and APFS makes these calls wait on a busy disk."
    - "Why did the rewrite hold the lock across them? One lock guarded the open file, so that no line went to a file that a rewrite had replaced; the design did not separate the slow file calls from the writes."
    - "Why was it not seen? The Phase 12 measurements ran one put at a time with no disk stress; the wait needs parallel puts into one store and a slow disk at the same time."
fix:
  - "P1 (cc96327): one timings writer and one clock are made at the composition root (sccache_main.rs storage()) and given to LateCache and to the engine. A guard in LateCache records each request that it answers itself exactly once: a get miss (outcome miss, bytes 0, stages 0), a refused put (error) and a dropped request (error). docs/measurements/profile.md says so"
  - "P2 product (9c9ecf7): FilePendingLog takes its lock only for write() calls. A rewrite makes the new file before the lock; under the lock it takes the snapshot, writes it and starts the copies; it renames and closes outside the lock. During a rewrite each append writes its line to both files, so the file at the path has each line at each moment. Rewrites run one at a time. A failed rename keeps the old file"
  - "P2 tests (76deaad): the ccache fault tests run in the default lazy mode; no test there needs a put that is durable before its ack. Stale comments ('the default depends on the OS') fixed in common/cpp.rs, sccache.rs and timings.rs"
  - "Loaded runs, same class as the put test of ccache-owner-under-load.md (34ba1fb, ddff08c): the paused-get test and the no-store test limited the whole compile to 15 s on the clock of the test; ccache itself took 20 s to find the type of the compiler at load 230. They now take the get wait from the ccache log (from the line before the failed get, same process, to that line): at least GET_DEADLINE for a paused owner, below the 10 s of ccache, and one failed request for the no-store test"
  - "Loaded runs, compiler probe (a19f3d6): the slow-compiler test limited the probe to 3 s on the clock of the test, which also counts the first exec of the new script (macOS checks it); at load 265 that passed 3 s. The fake compiler now writes a file after a 60 s sleep, and the test checks that the file is not there when the probe ends"
  - "Adjacent target, ccache (32fdfe5): the owner-cannot-start test takes the get wait from the ccache log, and checks the text of the start fault"
  - "Adjacent target, sccache (36ed094): the idle test keeps the server awake with a request each second until its puts are read, and the poll of the stats says what it saw when it fails"
  - "Loaded runs, setup and durability (aa2568e): three setup warm tests and the lazy SIGTERM test had limits on exec or disk work outside the code under test; they now check a state, or use a guard far from the normal time (see Evidence 08:20 and 08:40)"
files_changed:
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/tests/timings.rs
  - docs/measurements/profile.md
  - crates/slicecache/src/pending_log.rs
  - crates/slicecache/tests/ccache_faults.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/sccache.rs
  - crates/slicecache/src/compiler_version.rs
  - crates/slicecache/src/setup.rs
  - crates/slicecache/tests/durability.rs
  - crates/slicecache/tests/ccache.rs
oracle_type: "P1 specified: one line per get and per put, and the miss lines agree with the misses of the stats (profile.md; the measure tool's record check). P2 specified: the PendingLog contract (each acknowledged record is in the file at the path, the last root of a key wins), plus the property that an append ends while a rename waits"
not_changed:
  - "A lazy put still does one write() (two during a rewrite) before its ack; on a busy disk a write() waited up to 685 ms. Moving the append after the ack would break the loss count of Phase 12 (the SIGKILL test needs the record before the ack): an owner choice"
  - "Immediate mode keeps its wait for the flush by design; on a disk that other processes flush hard, an immediate put can still pass the 8 s of the helper (then the entry is a miss later, the compile passes)"
  - "tests/ccache.rs keeps the immediate pin and counts store puts; it has the same exposure to a slow flush. Its runs: one with no added load (one failure, fixed in 32fdfe5) and the final loaded batch D"
  - "The sccache fork: the server ends when its startup notify fails (observed, Evidence 08:35). A fork change; another agent owns the fork"
  - "SliceFS: the publish rename of a pack (write_pack) and the lease renew rename take seconds beside a flush storm; upstream speed"
  - "The 02:45 event ran in immediate mode on develop; it is consistent with the flush wait (reproduced: 3 of 96 puts failed with its text), but that event itself cannot be captured again"
verification:
  target_tests: "pass. P1: timings_a_get_before_the_store_is_open_writes_a_miss_line was red before cc96327 (no line for the early gets) and is green after. P2: pending_log_an_append_does_not_wait_for_the_rename_of_a_rewrite was red with the old locking (the append did not end before the 30 s guard) and is green after; pending_log_a_failed_rename_keeps_the_old_file is green"
  mutation_check: "pass, 9 of 9 killed. P1: a miss record with the wrong outcome; no hand_over (two records for one request). P2: no copy of the appends to the new file; the swap of the files also after a failed rename. Loaded-test fixes: a probe that waits for the compiler (65 s); a warm that waits for the helper (61 s); one time for both setup checks (5.3 s, below the 6 s bound, at load about 100); a helper that waits 6 s after a failed owner start (text check). Not covered by a mutant: the new stop limit of the lazy SIGTERM test. For the idle test, a red/green with a 3 s idle time instead: the old test fails with the text of the load failure, the new one passes 2 of 2"
  limits_made_longer: "two, both with a reason in the code: setup.rs warm_tells_a_helper_that_does_not_start_from_a_slow_one 5 s -> 120 s (the program ends at once after its start; the limit is only a guard, and the first exec took more than 5 s at load 600); durability.rs lazy SIGTERM stop 20 s -> 360 s (a tenth of the 3600 s interval; the stop syncs the store, and beside a flush storm it took up to 31.4 s). All other changes replace a time limit with a state check"
  product_numbers: "beside 24 F_FULLFSYNC loops a SIGTERM stop of a lazy daemon took 3.0 s, 3.9 s and 31.4 s (SliceFS publish rename of a pack 6.4 to 22.5 s in the A/B samples). A service manager that kills a daemon some seconds after SIGTERM would turn such a stop into a loss of the pending puts (counted as lost_puts at the next start)"
  no_op_or_deletion: "pass: each fix adds behaviour (records, a second file during a rewrite) or replaces a time limit with a state check; no fix only deletes code or a check"
  revert_and_reconfirm: "pass: the red runs above are the reverted state; the before/after put series used the binaries of a832ad3 and of 9c9ecf7; the stop A/B used the daemon of HEAD and one built from the pending_log.rs of a832ad3"
  adjacent_tests: "cargo fmt --check exit 0 and cargo clippy --workspace --all-targets -- -D warnings exit 0 at 36ed094. tests/setup.rs 23/23 at load 199 to 260 (32fdfe5). tests/sccache.rs 3 of 3 runs 36/36 at load 218 to 340 (36ed094). tests/ccache.rs 11/11 in each run of batch D"
  put_distribution: "serial, 3 sandboxes, 120 puts a cell, median/p95/max ms. Immediate: none 324/466/613, fsync x12 1121/1563/1744, x24 1758/2259/2577, x48 2163/2873/3443, rename x24 449/688/986. Lazy: none 0.5/21.8/37, x12 37.6/127/479, x24 47.9/234/394, x48 63.4/191/353, rename x24 0.6/20.8/62. Parallel j8 lazy with 24 fsync loops: pair 1 before 106/549/1412 (slowest storm flush 1.5 to 2.2 s), after 60/175/337; pair 2 in reverse order after 63.5/230/479, before 63.2/272/558 (slowest flush 0.5 to 0.7 s, no real difference). Immediate j8 before: 2562/6161/8100, 3 of 96 puts failed with 'the store owner did not answer in 8 s'"
  loaded_runs: "batches of 3 runs of --lib, timings, ccache_faults, durability (D also ccache). A (before a19f3d6, 1000 yes, load 250 to 428): run 1 two failures (the probe test, fixed in a19f3d6; the 10 s start wait of the fork), runs 2 and 3 pass. B (a19f3d6, outside load 212 to 640): run 1 the durability stop, run 2 eight failures of program starts, run 3 pass (fixed in aa2568e, except the fork start). C (a19f3d6, 900 yes, load 276 to 374): 3 of 3 pass. D (32fdfe5, 600 to 800 yes, load 219 to 444): 3 of 3 runs pass all five targets (lib 150, ccache 11, ccache_faults 7, durability 5, timings 4). sccache target (36ed094, 750 yes, load 218 to 340): 3 of 3 pass"
  guardrail_verdict: accepted
  open:
    - "the sccache fork: the server ends when its startup notify fails (observed, Evidence 08:35); seen as 'Timed out waiting for server startup' and 'the owner has the store socket' at load 430 to 640. A fork change; not made here"
    - "SliceFS: the publish rename of a pack and the lease renew rename take seconds beside a flush storm (upstream speed); see product_numbers"
