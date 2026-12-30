---
status: awaiting_human_verify
trigger: "Phase 14 two-machine check (14-08 Task 3). Bug 1: after `sccache --stop-server` and an immediate build, the new server says 'another slicecache daemon uses the store folder' and 'slicecache did not start, so nothing is cached'; every compile is a miss and nothing is stored. Bug 2: after a kill -9 of a's server, b's breaker and 'gone', and a's restart, a build of a new N on a and then on b (5 s later) misses all 14 on b with no peer timeouts or faults; b's finds to a are answered with 'nothing'."
created: 2026-12-30T06:30:00Z
updated: 2026-12-30T07:55:00Z
---

## Current Focus

bug_class: Bohrbug with a load-dependent trigger (slow fsync on the OrbStack btrfs disk)
hypothesis: "confirmed - see reasoning_checkpoint and Resolution"
test: "done: red-green tests, full workspace tests, two-machine steps 2-5 with the fix"
expecting: "the user confirms on slicecache-a and slicecache-b"
next_action: "wait for the human check; then archive this file to resolved/ and add the knowledge-base entry"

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

## Resolution

root_cause: "Bug 2: PeerService::offer (crates/slicecache-core/src/fetch.rs) read only the committed index, so acknowledged lazy puts that wait for their batch sync (interval 1 s plus a sync of seconds to minutes on the busy btrfs disk) were 'nothing' to peers, while local gets saw them. Bug 1: the sccache server keeps the store lock until its process ends: first Engine::drop syncs its pending lazy puts, then the rest of the teardown runs (both minutes on the busy disk; run 910: commit 46 s after the stop, process end 36 s later), and `sccache --stop-server` returned before that, so a server that the next build started had no store (Failed after PATIENCE, retries each 10 s). AND-gate: both need the slow sync (environment) and the code gap."
fix: "Bug 2 (3075aab): offer reads the pending put first, as Engine::find does; a pending blob that a reopen dropped falls back to the older index entry. Bug 1 (935bd8d): `--stop-server` finds the server PID on its socket, sends the stop with a second run of itself, then waits until the PID has ended or StoreFolder::in_use is false, at most 30 min after 3cdeda1 (5 min before; message after 1 s)."
verification: "red-green tests (engine x3, peers real-store, sccache stop lock, folder in_use, cpp_faults no-wait guard); clippy -D warnings and fmt clean; full workspace tests; two-machine steps 2-5, reverse, deterministic long-interval and bug 1 under IO load (see evidence 07:41:55)"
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
oracle_type: "specified (docs/durability.md rules; the reported expected behavior)"
