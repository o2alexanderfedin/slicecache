---
status: verifying
trigger: "Phase 14 two-machine check (14-08 Task 3). Bug 1: after `sccache --stop-server` and an immediate build, the new server says 'another slicecache daemon uses the store folder' and 'slicecache did not start, so nothing is cached'; every compile is a miss and nothing is stored. Bug 2: after a kill -9 of a's server, b's breaker and 'gone', and a's restart, a build of a new N on a and then on b (5 s later) misses all 14 on b with no peer timeouts or faults; b's finds to a are answered with 'nothing'."
created: 2026-12-30T06:30:00Z
updated: 2026-12-30T15:55:00Z
---

## Current Focus

bug_class: Bohrbug with a load-dependent trigger (slow fsync on the OrbStack btrfs disk)
hypothesis: "confirmed - see reasoning_checkpoint and Resolution"
test: "done: red-green tests, full workspace tests, two-machine steps 2-5 with the fix"
expecting: "the user confirms on slicecache-a and slicecache-b"
next_action: "the full gates with no load, then the push. Owner decisions taken: (1) the gets of a server start wait for the open, 3 s in total (GET_BUDGET), puts never wait; (2) the repair after a cut end stays, SliceFS issue o2alexanderfedin/slicefs#904 asks for a way to see a half-done collection; the index is kept as now. Open, with issues: linked test #160, ccache helper test #161"

reasoning_checkpoint:
  hypothesis: "Bug 2: PeerService::offer reads only the committed index, so a lazy put that waits for its batch (interval 1 s plus a sync of seconds on a busy disk) is Missing to peers; a build on b soon after a build on a misses each such entry with no fault. Bug 1: a stopped sccache server keeps the store lock until Engine::drop has committed its pending lazy puts (one sync, minutes on a busy disk); --stop-server returns before that, so the next server finds the store busy, goes Failed after PATIENCE and refuses the puts of the build"
  confirming_evidence:
    - "Bug 2: a with SLICECACHE_SYNC_INTERVAL_MS=120000: 14 pending puts; b 5 s later: misses +14, hits +0, timeouts/faults/breaker +0 (06:46)"
    - "Bug 2: N=504: b missed exactly the 8 puts pending on a; a served them locally"
    - "Bug 2: engine tests red at ecd4c1f: offer None for a pending put; older index entry over a newer pending put"
    - "Bug 1: old pid 4589 log: 'fully shutting down now' 06:35:40, '17 pending puts were committed at the end' 06:39:59; its only busy thread in btrfs sync paths; lock released 06:40:00; new server opened 06:40:10"
  falsification_test: "Bug 2: with the fix, b must get 13/14 while a still shows pending > 0; a miss then disproves it. Bug 1: with the fix, a server started right after --stop-server returns must open the store at once; a lock error then disproves it"
  fix_rationale: "Bug 2: offer reads the pending map first, as Engine::find does, with the same fallback to the older index entry when a reopen dropped the pending blob; a peer checks every chunk by its hash. Bug 1: the stop is the only point that knows a server is ending; waiting there for the store lock removes the race at its start, and a busy store of a serving daemon keeps its fast failure"
  blind_spots: "Bug 2: a read of an unsynced SliceFS blob during a slow flush can wait (then a find timeout, not a miss) - check on the machines under load. Bug 1: an end by signal or idle timeout still leaves the gap; a stop wait has a bound, and a sync longer than the bound still leaves it"
  candidate_causes:
    - "code: offer reads the index only (Bug 2); --stop-server returns before the process ends (Bug 1)"
    - "environment: fsync of the shared btrfs disk takes seconds to minutes under host IO load"
    - "config: lazy durability default with interval 1 s; LATER_RETRIES 10 s"
  and_gate: "yes: both symptoms need a slow sync (environment) AND the code gap. Bug 2 also shows with fast syncs for up to the interval (1 s) after a put"

## Symptoms

expected: "Bug 1: a restart never leaves a server without a cache. Bug 2: after a build on a, b gets 13/14 hits for the same N."
actual: "Bug 1: new server Failed after PATIENCE (5 s), opened 45 s later (06:08:09) when the old process ended; the build in between had 14 misses and 14 refused puts. Bug 2: b missed 14/14 for N=23, 25, 26 (06:03-06:05Z), with fast 'nothing' answers."
errors: "another slicecache daemon uses the store folder ~/.cache/slicecache; slicecache did not start, so nothing is cached"
reproduction: "see trigger; machines slicecache-a/b, ~/phase14/env.sh"
started: "phase 14 two-machine check, 2026-12-29/30"

## Eliminated

- hypothesis: "Bug 2 is caused by the cache key (keys differ between a and b in the bad state)"
  evidence: "b's keys of the failing builds N=23/25/26 (part5 dec39041, bcdb5e64, e72f5a57) are served by a from its local store (served-from-local grows, received-from-peers does not)"
  timestamp: 2026-12-30T06:19:00Z
- hypothesis: "Bug 2 is per-peer libp2p state that survives 'gone' and reconnect; restarting b fixes it"
  evidence: "the same b process (up since 06:00:33Z) went from 14/14 misses (N=26, 06:05:11) to 13/14 hits (N=27, 06:06:28) with no restart; a full rerun of kill -9 / breaker / gone / reconnect (06:20-06:22) gave 13/14 hits for N=503"
  timestamp: 2026-12-30T06:23:00Z
- hypothesis: "Bug 1: the new server never retries the open"
  evidence: "log of server 3214: Failed at 06:07:29, retries at 06:07:39/49/59, open at 06:08:09 (peer connected)"
  timestamp: 2026-12-30T06:10:00Z

## Evidence

- timestamp: 2026-12-30T06:09:00Z
  checked: "a: /tmp/a-sccache.log of server 3214 (started 06:07:24 by a TryCompile)"
  found: "lock error until 06:07:59, store open at 06:08:09; b's log: a's old connection closed 06:07:36"
  implication: "the old process lived about 12 s after the stop with its network, and kept the flock 23-33 s more without it"
- timestamp: 2026-12-30T06:11:00Z
  checked: "idle server stop (3214, 3545)"
  found: "process gone 2.0 s and 0.27 s after --stop-server; new server opened at once"
  implication: "an idle stop does not reproduce bug 1; the old process needs work in progress"
- timestamp: 2026-12-30T06:23:30Z
  checked: "N=504: a builds, 5 s later b builds; a's stats; a thread states"
  found: "b missed exactly part2..part9 (8); a showed 'pending puts 8' at 06:23:30 (22 s after its build); a served two of these keys locally; one tokio worker of a in D state, wchan write_all_supers"
  implication: "peers get Missing for lazy puts that wait for a slow sync; a's local gets see them"
- timestamp: 2026-12-30T06:24:00Z
  checked: "fetch.rs PeerService::offer"
  found: "it reads index.get(key) only; the pending map (GroupCommit::pending_entry) is not read"
  implication: "a pending put is invisible to peers until its batch writes the index"
- timestamp: 2026-12-30T06:25:00Z
  checked: "fsync on a (dd conv=fsync, 1 MiB)"
  found: "1.40 s, 3.47 s, 0.01 s; sync 1.23 s"
  implication: "the disk of the OrbStack machines makes syncs take seconds under host load"

- timestamp: 2026-12-30T06:34:30Z
  checked: "poll of a's pending count every 0.4 s over 5 builds (06:31-06:34), host lightly loaded"
  found: "pending went to 0 within 1-4 s of each build end; D-state waits only in btrfs sync paths (wait_log_commit, write_all_supers, folio_wait_bit_common)"
  implication: "the lazy loop does not stall; the pending time is the interval (1 s) plus the sync time, which depends on the disk load"
- timestamp: 2026-12-30T06:34:40Z
  checked: "engine tests: lazy put on a, offer and peer get from b before the batch (red at ecd4c1f)"
  found: "offer gave None, and the older index entry over a newer pending put"
  implication: "the defect is in the engine, not in libp2p; docs/durability.md and 12-RESEARCH Pitfall 9 say it on purpose ('Phase 14 owns peer changes')"
- timestamp: 2026-12-30T06:40:10Z
  checked: "bug 1 repro on a with two dd conv=fsync writers: build, build (17 pending), --stop-server at 06:35:40.8, build at once; /proc of the old pid 4589 every 0.5 s"
  found: "old pid held daemon.lock until 06:40:00 (4 min 20 s after the stop); its only busy thread was in D state in btrfs sync paths the whole time; main thread futex_wait. New server: lock error at 06:35:48 and every 10 s, store open 06:40:10"
  implication: "a stopped server holds the store until its last sync of the pending lazy puts ends; --stop-server returns before that; the next server has no store for that time"

- timestamp: 2026-12-30T06:46:10Z
  checked: "installed 0.6.0 on a with SLICECACHE_SYNC_INTERVAL_MS=120000; build N=801 on a, 5 s wait, build N=801 on b"
  found: "a: puts 14, pending puts 14. b: misses +14, hits +0; peer timeouts, other peer faults and breaker skips unchanged (16/0/40)"
  implication: "the reported signature (14/14 misses, no fault) comes from pending puts alone; deterministic"
- timestamp: 2026-12-30T06:58:47Z
  checked: "local `slicecache get` of a key of the newest build on a while a batch sync runs under two dd conv=fsync writers"
  found: "each get took 6-11 ms while pending was 14 and a server thread was in wait_log_commit"
  implication: "a read of a pending (unsynced) blob does not wait behind the sync, so an offer of it gives no find timeout"
- timestamp: 2026-12-30T07:05:00Z
  checked: "real-store test crates/slicecache/tests/peers.rs a_lazy_put_goes_to_the_peers_before_its_sync (lazy, interval 1 h)"
  found: "red at ecd4c1f (b.get of the 3 MiB entry was None); green with the fix; peers tests 6/6"
  implication: "the fix works on the SliceFS store, not only on the mem parts"
- timestamp: 2026-12-30T07:06:00Z
  checked: "log of the old server 4589 of the bug 1 repro"
  found: "'ok, fully shutting down now' 06:35:40, then '17 pending puts were committed at the end' 06:39:59"
  implication: "the holder is Engine::drop (commit_now of the pending lazy puts) inside the end of the process, not the batch loop"

- timestamp: 2026-12-30T07:40:00Z
  checked: "sccache.rs lazy_puts_survive_the_end_of_the_server with try_lock of daemon.lock right after --stop-server"
  found: "red 3/3 at 3075aab ('WouldBlock'); green 5/5 with the stop wait"
  implication: "--stop-server returned while the server still had the store; the wait closes that gap"

- timestamp: 2026-12-30T07:35:00Z
  checked: "stop of the installed 0.6.0 server on a (install of the fix), host loaded by a local cargo test run"
  found: "stop 07:29:18, '4 pending puts were committed at the end' 07:34:53; the worker in fsync (btrfs_sync_log, wait_log_commit) the whole time"
  implication: "the long end also comes without the dd load; it depends on the host disk load"
- timestamp: 2026-12-30T07:41:55Z
  checked: "two-machine run with the fix (935bd8d, release build on a, same package on b)"
  found: "step 2 (901): b 13/14 hits while a had 14 pending. Step 3 (kill -9 a, 902 on b): 3.96 s, peer_timeouts 0->5, skipped 9. Step 4 (903 on b): 3.65 s, timeouts stay 5, skipped 9->23. Step 5 (a restart, 110 s wait, 904 on a, 5 s, 904 on b): b 13/14 hits, served from peers grew. Reverse (905 b then a): a 13/14. Long interval on a (906, a pending 14 before and after): b 13/14, no new timeouts. Bug 1 under dd load: 23 pending at stop, stop returned after 82.6 s with the old pid gone, new server 0 lock errors, build 912 puts 14"
  implication: "both fixes work on the real machines; steps 3-5 pass"

- timestamp: 2026-12-30T08:30:00Z
  checked: "owner policy after the first fix (stop waits up to 30 min)"
  found: "the owner: the total stop must take at most 5 s; a lost pending put is only a miss. So: the end sync of the old server gets a bound of about 2 s, --stop-server waits at most 5 s and says it waits after 1 s (also in slicecache setup), and the new server keeps a background retry for the store lock. Fixed constants, no settings"
  implication: "the first Bug 1 fix (wait for the end, up to 30 min) is replaced by a bounded end plus a fast retry"
- timestamp: 2026-12-30T09:10:00Z
  checked: "slicecache-a, two dd conv=fsync writers: kill -9 of a server whose end sync was stuck (thread in D state in write_all_supers / wait_log_commit)"
  found: "the lock was free 0.65 s and 0.73 s after the kill (2 runs); in 2 other runs the server ended by itself before the kill"
  implication: "an end like a SIGKILL frees the lock soon in these runs; later runs (10:46, 11:00) show that it can take longer when a sync of the kernel is in progress"
- timestamp: 2026-12-30T10:00:00Z
  checked: "red runs on macOS (each test without its change)"
  found: "cpp_faults the_stop_waits_at_most_5_s_for_the_end_of_the_server: 'the stop waited 20 s'; a_failed_stop_run_still_waits_for_the_end_of_the_server: old message text; setup setup_says_when_it_waits_for_the_end_of_the_old_server: no waiting line; sccache the_end_of_the_server_has_a_time_limit (hook removed): 'WouldBlock'; late_cache a_busy_store_folder_is_taken_soon_after_it_is_free (10 s interval): fault still set; sccache a_server_takes_the_store_soon_after_it_is_free (no Busy mapping): 'no store 3.097s'. All green with the change"
  implication: "each change has a test that fails before it"
- timestamp: 2026-12-30T10:31:00Z
  checked: "fork: where the StorageFactory runs (advisor question: can a process that is not an ending server drop a LateCache and exit(0))"
  found: "start_server binds the socket before it calls the factory (server.rs: 'Bind before the storage is made'); losers of the start race end before it; the client paths (empty_server_info) use storage_from_config, not the factory"
  implication: "the at_end hook is armed only in a server that serves"
- timestamp: 2026-12-30T10:40:00Z
  checked: "slicecache-a, release build of 04230e9 installed; bounded stop under two dd conv=fsync writers with 13 pending puts (SLICECACHE_SYNC_INTERVAL_MS=600000), 9 timed runs (5001-5021, 6011-6061)"
  found: "--stop-server took 0.66, 2.54, 2.99, 3.14, 3.49, 3.53, 4.22, 5.01, 5.02, 5.02, 5.26 s; the lock was free 0.67 to 22.4 s after the stop began (6.3, 10.3, 11.3 and 22.4 s in the runs that hit the 5 s limit). The waiting line came after 1 s; the limit line when the 5 s passed. With the store still busy the next build was uncached and fast (9.1-9.9 s, no errors) and the new server logged 'has the store now' when the lock went free"
  implication: "the stop holds the 5 s limit; the old process can keep the lock longer while a sync of the kernel ends, and the 0.25 s retry covers that"
- timestamp: 2026-12-30T10:33:00Z
  checked: "update path on slicecache-a: old 0.6.0-era server (no bound) with 13 pending puts under the dd load; `slicecache setup` of the new build"
  found: "setup took 5.15 s and printed 'slicecache: waiting for the old cache server to end' and the 5 s limit line; old process ended 58.9 s after the setup start; the new server logged 'nothing is cached until the store is free; slicecache tries again each 250ms' and 'slicecache has the store now' when the lock went free; the build in between took 9.1 s"
  implication: "the setup line works; the retry takes the store when an old server without the bound ends"
- timestamp: 2026-12-30T10:53:00Z
  checked: "store open of the next server under the dd load: thread wchan samples every 0.25 s until the peer line of daemon::engine (after StoreFolder, SliceStore, RedbIndex and pending log open)"
  found: "after a bounded end (unclean): 10.7 s, more than 120 s, 22.9 s; threads in wait_log_commit, write_all_supers, folio_wait_bit_common, wait_for_commit (btrfs fsync). After a clean end: 4.3 s and 0.4 s. In runs 5001 and 5021 the next build took 62.8 s and 54.7 s: a put waits for an open that is slower than the patience up to OPEN_LIMIT (60 s), and the fork sends CompileFinished only after the cache write (server.rs, cache_write.await)"
  implication: "NOT fixed here (owner decision): the stop is fast, but after a bounded end on a very busy disk the next open needs the redb repair and its syncs, and the compiles of the next build wait for their puts up to 60 s. Options: a put does not wait past the patience, or the fork answers before the cache write"
- timestamp: 2026-12-30T11:02:00Z
  checked: "slicecache-a: bounded stop under load, then the load ends, the store opens, and the same build runs again (3 runs)"
  found: "run 7001: log '13 pending puts were not synced', then hits 13, lost puts 0 (the batch was in a kernel sync, which ended after the exit). Run 7011: log 13, then hits 0, lost puts 13, misses 13. Run 7021: 'took more than 2s' (0 pending), then hits 13. hits + lost puts = 13 in each run"
  implication: "no put is lost without a count, and no wrong entry is served; but the log text 'they are dropped' was too strong, so it now says 'they can be lost'"
- timestamp: 2026-12-30T11:05:00Z
  checked: "full cargo test --workspace --locked --no-fail-fast on macOS (it ran while the release build ran on slicecache-a)"
  found: "854 passed, 2 failed: sccache.rs wrong_settings_do_not_stop_a_build and the_server_of_another_sccache_is_never_used, both 'Compile requests 0' with 'Local disk' (no server answered --show-stats); both pass alone (2/2)"
  implication: "the same kind as the open load failure in server-start-under-load.md; builds_without_a_cache now prints the build stderr; the final full run decides"
- timestamp: 2026-12-30T11:25:00Z
  checked: "full cargo test --workspace --locked --no-fail-fast on the final head (e11d700 + docs), macOS load average 100 to 170 from other work, nothing of this task on slicecache-a"
  found: "856 passed, 0 failed (62 test binaries); clippy --workspace --all-targets --locked --no-deps -D warnings clean; fmt --check clean; scripts/check-architecture.sh 'architecture rules hold'"
  implication: "the two failures of the first run did not come again"
- timestamp: 2026-12-30T12:30:00Z
  checked: "coordinator decision 2: is the slow open after a bounded end the redb repair? RedbIndex::open has a repair callback now, and the engine logs the time of the chunk store, the index and the pending log (de9fcc2); the chunk store logs its clean-up after a kill and its open (8ddd6ea). slicecache-a, release build, two dd conv=fsync writers; the same load before each open"
  found: "after a bounded end: 26.2 s (chunks 26.2, index 0.04 repaired), 22.8 s (chunks 22.7, index 0.08 repaired), 8.8 s (chunks 8.6, index 0.17), 78.6 s (chunks 19.2 = clean-up after a kill 12.4 [waiting open 4.6, old collection 0.08, close 7.7] + open 6.8; index 59.4 repaired), more than 120 s, 25.8 s (chunks 18.7 = clean-up 17.5 [open 11.6, old collection 5.4, close 0.6] + open 1.1; index 7.1 repaired). After a clean end, same load: 12.2 s (chunks 7.3, no clean-up; index 4.9) and 26.1 s (chunks 16.5; index 9.6). end_old_leases took 0.25 ms"
  implication: "not the redb repair alone: each part of the open waits for syncs behind the dd writers, also after a clean end (12 to 26 s). A bounded end adds two things: clean_up_after_a_kill opens and closes the SliceFS chunk store one more time (12.4 s and 17.5 s), and the index needs the redb repair (0.04 to 59 s). Closing the index at the cut would remove only the second part, and its own sync waits behind the same writers. The SliceFS open and close cost belongs to SliceFS (upstream); the clean-up could skip its extra open when no collection was half done, but that needs a SliceFS way to see that. With decision 1 a slow open costs only misses, not compile time"
- timestamp: 2026-12-30T12:35:00Z
  checked: "coordinator decision 3: END_LIMIT 4.5 s from the first line of sccache_main; the run that sends the stop has the same limit (380029a). slicecache-a, under the dd load, stops that reach the limit"
  found: "stop took 4.61 s, 4.52 s, 4.52 s (shell time of sccache --stop-server); lock free 3.67, 10.37, 9.16 s after the stop"
  implication: "the whole stop is 5 s at most"
- timestamp: 2026-12-30T12:50:00Z
  checked: "a new integration test failed one time at its first --stop-server, right after start_server; the reply to --stop-server comes from get_info, which calls current_size, which called LateCache::stats, which waited for the open until 5 s after the start of the server"
  found: "the stop of a server whose open is slow waited for its reply up to the patience; with the limit of the stop run, that run was ended at 4.5 s and the stop gave code 1 (the server had the stop: the fork sends ServerMessage::Shutdown before the reply)"
  implication: "the stats must not wait for the open either: LateCache::stats now answers at once (an error while the store opens). So no request waits for the open: get, put and stats"
- timestamp: 2026-12-30T12:55:00Z
  checked: "coordinator decision 1: LateCache get, put and stats never wait for the open; a put before the open is not stored, returns Unavailable and counts in lost_puts (EarlyMisses has misses and lost_puts); OPEN_LIMIT is gone, no path used it any more"
  found: "late_cache no_request_waits_for_a_slow_open: red on the old LateCache ('the get waited for the open'), green now. cpp_faults a_compile_does_not_wait_for_a_slow_open_of_the_store (the pending log is a FIFO, so the open waits): red on the old LateCache ('the compile waited 60.1s'), green now (8 runs, 4.2 to 12 s)"
  implication: "a slow open costs misses and lost puts, not compile time"
- timestamp: 2026-12-30T13:05:00Z
  checked: "all slicecache tests with a temporary sleep of 1.5 s, then 5 s, in the open of the sccache server (not committed)"
  found: "1.5 s: 19 cpp, 5 cpp_faults, 8 direct_depfile, 6 direct_rules, 5 direct_verify, 3 sccache failed, all with 'puts is not N' or 'hits is not N': the tests counted on the old wait of a put for the open. After the fix of the test sandboxes (they start the server and wait for the open before a build that they count), 5 s: all pass but a_server_takes_the_store_soon_after_it_is_free, whose 3 s limit includes the open (expected with the sleep)"
  implication: "no test counts on a wait for the open any more"
- timestamp: 2026-12-30T13:25:00Z
  checked: "coordinator: sccache.rs lazy_puts_survive_the_idle_end_of_the_server ('hits is not 2 after 17.97 s') and lazy_puts_survive_the_end_of_the_server ('WouldBlock'). lazy-stress.sh: 3 copies of the two tests at once, 4 rounds, under 32 yes (load 150-209), then under 16 yes and 2 F_FULLFSYNC writers of 256 MiB (load 200-212)"
  found: "old code, CPU load only: 24 of 24 ok. Old code, CPU and IO load: 22 of 24 ok; the 2 failures are the idle test with 'hits is not 2' (stats: entries 2, misses 2, puts 2, pending 2; and hits 1, misses 1): the second build ran while the new server opened the store, so its gets were misses although the entries were there. New code (the test opens the store first), the same load (load 103-158): 24 of 24 ok, 2 runs with dropped puts that were counted as lost. WouldBlock did not come in 48 runs (no stop gave up its wait)"
  implication: "the idle test: the test assumed the open ends within the patience of a get. The end test: since e11d700, --stop-server ends with 0 after 'did not end in 4.5 s' while the server can still have the store (wait_for_the_end returns, and the code of the stop run is 0), so an assert that the lock is free after a successful stop is wrong at that limit. The test now waits for the store when the stop says so, and prints the stop stderr if the store is held without it"
- timestamp: 2026-12-30T13:45:00Z
  checked: "slicecache-a, release build of the final head (no request waits for the open, stop limit 4.5 s): stop-measure.sh (13 pending lazy puts, two dd conv=fsync writers, stop, then a build with a new define at once), 3 runs"
  found: "stop 0.63 s, 4.51 s ('did not end in 4.5 s'; lock free 10.15 s after the stop), 1.32 s. Next build 3.53 s, 4.28 s, 3.70 s (before: 54.7 s and 62.8 s in runs 5001 and 5021). Misses 13 in each; lost puts 5, 13 (the store was busy: 'another slicecache daemon uses the store folder'), 13; cache write errors = lost puts. Opens after these ends: 4.2 s (repaired) and 1.6 s"
  implication: "decision 1 holds on the machine: a slow open or a busy store costs misses and lost puts, not build time"
- timestamp: 2026-12-30T13:50:00Z
  checked: "slicecache-a, quiet-measure.sh: no dd load (VM load 9 from other work), a build stores 13 entries, --stop-server, then the same build after make clean starts a new server (4 runs)"
  found: "cold build 3.97 s, 4.55 s, 4.07 s, 2.33 s; hits 0, 0, 0, 5 of 13; lost puts 9, 13, 12, 4. The open of the new server took 2.9 s, more than 3 s ('no daemon listens' 3 s after the build), 3.4 s (index repaired) and 1.5 s. The end of the server before it was cut at 2 s in 2 of the 4 runs ('took more than 2s' after '2 pending puts were committed at the end'); after such a cut end the next open was 19.8 s once (clean-up after a kill 12.4 s, of it the old collection 8.2 s; index 5.5 s repaired)"
  implication: "the cost of decision 1: on this VM the open of the store (1.5 to 3.4 s when quiet) is longer than the gets of a small build, so a build that starts the server gets few or no hits of a warm store; before, its gets waited up to 5 s and hit. Also: even a quiet end of the server often passes 2 s after its last commit (the close of the index and the chunk store), so the next open needs the redb repair and the SliceFS clean-up after a kill. Owner decision needed (see Current Focus)"
- timestamp: 2026-12-30T14:05:00Z
  checked: "coordinator: four failures from the stress of the copy debugger on origin (ec0feb2..7df4a63, without this branch): the_stop_waits_at_most_5_s_for_the_end_of_the_server 13.48 s ('did not end in 5 s'); lazy_puts_survive_the_end_of_the_server hits + lost_puts 0 (2 misses, 2 puts); lazy_puts_survive_the_idle_end_of_the_server hits 1 of 2; linked::a_failure_in_a_cached_test_program_names_its_line 'puts is not 7' with 0 misses, 0 puts and 1 compile request at the server"
  found: "the first three ran on the code before fe4ae8c and 6d88b59: origin END_LIMIT is 5 s counted from the start of the wait, with no limit on the run that sends the stop, and origin lazy_puts_are_hits builds after a server start with no wait for the open (the dropped branch) or no start at all. The linked failure: not reproduced, 16 of 16 green at load 108 to 125 with no server start before the build (a temporary copy of the test that kept cargo's text and the server log on a failure); the old record sccache-idle-and-self-wrap.md lists the same class ('Compile requests 0 to 5 of 8', load 700) as open because the evidence died with the sandbox. Its socket comes from the store of the sandbox (valid config), so it is not the shared no-config server"
  implication: "the three are fixed on this branch; the linked one stays open, and the tests now keep the evidence: a failed count prints the last build's stderr and the log of the servers (SCCACHE_LOG warn,slicecache=info into server.log)"
- timestamp: 2026-12-30T14:15:00Z
  checked: "the stop tests under 16 yes + 2 F_FULLFSYNC writers, 4 x 4 copies (final code)"
  found: "1 of 16 failed in 0.10 s with only 'the sccache server closed the connection without replying' and no wait line. The fake server of the test closes each connection at once. A Python check on macOS: getsockopt(LOCAL_PEERPID) on a unix socket gives the PID before the accept and while the peer keeps the connection, and fails with ENOTCONN after the peer closed it. So when the stop run is descheduled between its connect and the PID read, listener() gets no PID and the stop runs with no wait"
  implication: "a test artifact: a real server keeps a connection until its request comes. Fix: the fake server keeps the first connection (the one that only finds the server) open until its end"
- timestamp: 2026-12-30T14:20:00Z
  checked: "the whole sccache.rs binary after the evidence change"
  found: "the_client_side_mode_of_sccache_works_and_its_entries_stay_apart failed 3 of 3 (hits 2 where 0 was wanted). The fork's config.rs switches the client-side mode off while SCCACHE_LOG is set, so the build went through the server and hit the entries of the first build. Without SCCACHE_LOG it passed"
  implication: "that test removes SCCACHE_LOG from its settings"
- timestamp: 2026-12-30T14:25:00Z
  checked: "slicecache-a, quiet (no dd), strace -f -T -y of the server from its stop to exit_group (end-trace.sh), 3 runs: 0, 1 and 1 pending puts"
  found: "stop to exit 1.6 s, 1.27 s, 1.15 s. The parts in order: the commit of the pending put (index fdatasync 0.08 to 0.14 s); the end of the SliceFS lease (fsync of chunks/temp/lease and chunks/lease, 0.31 to 0.58 s); the close of redb (4 fdatasync and an ftruncate of index.redb, 0.49 to 1.0 s). Each fsync on this VM takes 0.01 to 0.43 s when quiet"
  implication: "a cut at 2 s skips the lease end and the redb close; the next open then pays the clean-up after a kill (up to 17.5 s measured) and the redb repair (1.9 to 59 s). The two closes alone take 0.8 to 1.6 s on a quiet VM and grow with load, so 'close the index first' fits in 2 s only on a quiet disk (see the trace under load below). Owner decision needed: a budget for the data sync and its own time for the two closes (within the 5 s of the stop), or the cut as now"
- timestamp: 2026-12-30T14:50:00Z
  checked: "ccache.rs a_second_compile_gets_a_remote_hit_through_the_helper, which failed in both full workspace runs of this branch (remote_storage_error 2, remote_storage_read_miss 2, remote_storage_write 0, timeout 0: both gets were answered, both puts failed). The CRSH socket serves the engine itself (serve_crsh in open()), not the late cache, so the changes of this branch to the late cache are not on its path"
  found: "alone 3 of 3 green; the single test with 3 F_FULLFSYNC writers 16 of 16 (load 178 to 208); the whole ccache binary in 3 copies under 16 yes and 2 writers 99 of 99 (load 145 to 214). The second full run ran while dd conv=fsync wrote on slicecache-a, whose disk is the disk of this Mac; the test uses immediate durability, so each put syncs, and the helper gives a put 8 s (PUT_DEADLINE)"
  implication: "not reproduced; the likely cause (a put sync over 8 s while other syncs load the disk) is not shown. The test now prints the storage lines of the ccache log and the helper log, which name the fault"
- timestamp: 2026-12-30T14:55:00Z
  checked: "slicecache-a, the same strace of the end (end-trace-load.sh) with two dd conv=fsync writers, 1 pending put; the first run was cut"
  found: "stop run 4.52 s ('did not end in 4.5 s'), lock free 31.0 s after the stop began. From the stop: the commit of the pending put, an index.redb fdatasync, 1.18 s; a SliceFS lease fsync that ran from before the stop, 2.09 s, then the next lease fsync, 2.33 s; then the first fdatasync of the redb close started 1.2 s after the stop and was still in the kernel at the cut (exit_group 2.0 s after the end began); it returned 29.8 s later, and only then did the process end and give back the lock. The quiet runs before: the same two closes 0.8 to 1.6 s in total"
  implication: "measured, not inferred: under this load one fdatasync of the index took 29.8 s, so neither the 2 s cut nor any short budget can hold a clean close of the index; and the cut does not free the store sooner either, because the process keeps the lock until the sync in the kernel returns. The clean close of redb needs its own syncs (4 fdatasync in the quiet traces), so under such load the next open takes the repair whatever the order of the end; what can change is the cost of that repair or of the SliceFS clean-up, or how the index is kept. Owner decision"

- timestamp: 2026-12-30T15:00:00Z
  checked: "owner decisions on (a) and (b)"
  found: "(a) a get may wait for the open, but all gets of one server start share one budget of about 3 s; when it is used up, no get waits again until the open is done; a put never waits. (b) the repair after a cut end is accepted for now; the owner improves the store speed upstream in SliceFS; the index is kept as now"
  implication: "the open after a cut-short end stays slow: 19.8 s on a quiet slicecache-a (clean-up after a kill 12.4 s, of it the old collection 8.2 s; index 5.5 s repaired), and 12.6 s at 15:06 below (chunks 7.8 s, of it the clean-up 6.97 s; index 4.8 s repaired). With the budget, the gets do not wait for such an open beyond 3 s in total: the build loses its hits, not more than 3 s. SliceFS issue: https://github.com/o2alexanderfedin/slicefs/issues/904 (an API that tells whether a collection was half done, so the clean-up after a kill needs no second open; with the measurements)"
- timestamp: 2026-12-30T15:05:00Z
  checked: "late_cache.rs: GET_BUDGET 3 s; the first get that waits sets the end of the budget (a OnceLock in LateCache); a get waits on the state until it is not Opening, at most to that end; no get waits in the Failed state; put and stats as before"
  found: "late_cache a_get_waits_for_an_open_that_ends_within_the_budget red on the old code ('the gets did not wait', 0 ns not 1.5 s), green now; the_gets_wait_for_a_slow_open_at_most_the_budget_in_total red with a budget for each get ('a get waited after the budget', 1.5 s), green now. cpp_faults a_build_that_starts_with_the_server_gets_its_hits_from_an_open_of_1_5_s (the pending log is a FIFO released 1.5 s after a plain --start-server) red on the old code ('hits is not 3'), green now; a_slow_open_of_the_store_costs_the_compiles_at_most_the_budget_in_total (FIFO held until after 3 compiles; sum of the get waits from SLICECACHE_TIMINGS) red with a budget for each get ('the gets waited 9.0 s in total: [3.0, 3.0, 3.0]'), green now"
  implication: "a short open gives hits; a slow open costs the compiles at most 3 s in total"
- timestamp: 2026-12-30T15:10:00Z
  checked: "slicecache-a, release build of 28aadaa, quiet-measure.sh (warm build, --stop-server, make clean, a build that starts the server); 7 runs; VM load 4 to 7 from work outside the VM; the get waits from SLICECACHE_TIMINGS in the last 3 runs"
  found: "hits 13 of 13 in 5 runs (open of the store 0.12 to 1.9 s; no get answered before the open); 8 of 13 in 1 run (open 3.97 s: chunks 2.1, index 1.87; 5 gets answered before the open, each waited at most 3.00 s, together 11.93 s: about 4 parallel gets of make -j4 waited in the same 3 s; cold build 5.35 s); 0 of 13 in 1 run (9601, not a valid sample: the warm build ran while its server still did the clean-up after a kill [11.0 s] left by the server that slicecache setup had replaced, so its puts were likely lost; that server was stopped during its open and its end was cut at 2 s, so the open of the next one took 12.6 s: clean-up after a kill 6.97 s [open 1.26, old collection 5.02, close 0.69], chunks open 0.79 s, index 4.8 s repaired; cold build 9.47 s). Before (13:50): 0, 0, 0 and 5 of 13"
  implication: "decision 1 as changed works on the machine: a warm start now gets its hits when the open ends within the budget; a slow open after a cut end still costs the hits. The budget is on the time of the build, not on each get: parallel gets wait in the same 3 s, so with make -j4 about 4 compiles wait (not one), and the build loses at most 3 s. A get that waits and then reaches the store has the timing line of the store, which does not count its wait (docs/measurements/profile.md)"

- timestamp: 2026-12-30T15:50:00Z
  checked: "coordinator point 3: a short stress of the two open tests with the evidence capture; and the two new cpp_faults tests of the get budget under load"
  found: "ccache a_second_compile_gets_a_remote_hit_through_the_helper: 4 copies x 10 rounds under 8 yes and 3 F_FULLFSYNC writers (load 222 to 341): 40 of 40 passed. sccache linked::a_failure_in_a_cached_test_program_names_its_line: 3 copies x 8 rounds under 16 yes and 1 writer, at the same time (load 212 to 348): 24 of 24 passed. The two budget tests: 4 copies x 4 rounds under 16 yes and 2 writers (load 135 to 206): 32 of 32 passed"
  implication: "not reproduced; one issue for each, with the evidence and the hypothesis: https://github.com/o2alexanderfedin/slicecache/issues/160 (linked: the client does not connect in time and runs rustc itself) and https://github.com/o2alexanderfedin/slicecache/issues/161 (ccache: a put sync over the 8 s PUT_DEADLINE, then FAULT_MEMORY). The branch does not wait for them"

## Resolution

root_cause: "Bug 2: PeerService::offer (crates/slicecache-core/src/fetch.rs) read only the committed index, so acknowledged lazy puts that wait for their batch sync (interval 1 s plus a sync of seconds to minutes on the busy btrfs disk) were 'nothing' to peers, while local gets saw them. Bug 1: the sccache server keeps the store lock until its process ends: first Engine::drop syncs its pending lazy puts, then the rest of the teardown runs (both minutes on the busy disk; run 910: commit 46 s after the stop, process end 36 s later), and `sccache --stop-server` returned before that, so a server that the next build started had no store (Failed after PATIENCE, retries each 10 s). AND-gate: both need the slow sync (environment) and the code gap."
fix: "Bug 2 (3075aab): offer reads the pending put first, as Engine::find does; a pending blob that a reopen dropped falls back to the older index entry. Bug 1 (935bd8d, 3cdeda1, then the bounded stop of branch bugfix/stop-wait): `--stop-server` finds the server PID on its socket, sends the stop with a second run of itself, then waits until the PID has ended or StoreFolder::in_use is false, at most 5 s (END_LIMIT; it was 30 min), with 'slicecache: waiting for the old cache server to end' after 1 s, also shown by `slicecache setup`. The server process ends at most 2 s (END_OF_SERVER) after the drop of its storage, as a SIGKILL would: a thread logs the pending puts and calls exit(0). A server whose store folder is busy retries each 0.25 s (BUSY_RETRIES) in the Failed state, so no compile waits, and takes the store when it is free. While the store opens, the gets of one server start wait for the open at most 3 s in total (GET_BUDGET in late_cache.rs, 28aadaa); a put and the stats never wait."
verification: "red-green tests (engine x3, peers real-store, sccache stop lock, folder in_use, cpp_faults no-wait guard; for the bounded stop: cpp_faults the_stop_waits_at_most_5_s_for_the_end_of_the_server, setup setup_says_when_it_waits_for_the_end_of_the_old_server, sccache the_end_of_the_server_has_a_time_limit and a_server_takes_the_store_soon_after_it_is_free, late_cache a_busy_store_folder_is_taken_soon_after_it_is_free, sccache_main the_end_of_the_server_does_not_wait_for_a_sync_that_hangs); clippy -D warnings and fmt clean; full workspace tests; two-machine steps 2-5, reverse, deterministic long-interval and bug 1 under IO load (see evidence 07:41:55); bounded stop on slicecache-a under IO load: stop 0.66-5.26 s, hits + lost puts = puts (evidence 10:40, 11:02)"
guardrail:
  target_test: { result: pass, tests: "engine.rs a_lazy_put_is_offered_to_peers_before_its_sync, the_newest_pending_put_is_offered_over_an_older_index_entry, a_lost_pending_put_offers_the_older_index_entry; peers.rs a_lazy_put_goes_to_the_peers_before_its_sync; sccache.rs lazy_puts_survive_the_end_of_the_server; folder.rs a_folder_is_in_use_while_it_is_open; cpp_faults.rs a_store_that_slicecache_daemon_has_does_not_stop_a_compile" }
  mutation_check: { result: skipped, reason_if_skipped: "no mutation tool is configured for this Rust workspace; signal 5 covers the fix sites" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a, note: "both fixes add behavior (a pending read in offer; a wait after the stop); nothing is removed" }
  adjacent_tests: { result: pass, note: "cargo test --workspace (62 test binaries) after each fix; clippy --locked --no-deps -D warnings; fmt --check; scripts/check-architecture.sh" }
  revert_and_reconfirm: { result: pass, note: "Bug 2: fix stashed -> peers test and 2 engine tests red; reapplied -> green; on the machines 0.6.0 gave b 14/14 misses with a pending 14, the fix gave 13/14 hits. Bug 1: sccache_main.rs at its old text -> red 3/3 ('WouldBlock'); fix -> green 5/5; on the machines the stop returned with the old pid gone and the new server had 0 lock errors" }
  ci: "no CI run: rust.yml runs only for PRs to develop/main and pushes to develop/main; the new tests ran on macOS; the Linux paths ran on the two machines"
guardrail_verdict: accepted
files_changed:
  - crates/slicecache-core/src/engine.rs
  - crates/slicecache-core/src/fetch.rs
  - crates/slicecache-core/tests/engine.rs
  - crates/slicecache/tests/peers.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache-store-slicefs/src/folder.rs
  - crates/slicecache-store-slicefs/tests/folder.rs
  - crates/slicecache/tests/sccache.rs
  - crates/slicecache/tests/cpp_faults.rs
  - docs/durability.md
  - docs/setup.md
  - docs/cpp.md
  - crates/slicecache-core/src/commit.rs
  - crates/slicecache-core/src/lib.rs
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/src/setup.rs
  - crates/slicecache/tests/setup.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/cpp.rs
  - docs/measurements/profile.md
oracle_type: "specified (docs/durability.md rules; the reported expected behavior)"
