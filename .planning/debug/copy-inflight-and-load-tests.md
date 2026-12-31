---
status: awaiting_human_verify
trigger: "1) immediate mode: a copy from a peer that is committed in the background is not found by a second local get (since 832116b); 2) cpp_faults a_paused_peer_holds_a_compile_for_a_short_time took 10.14 s and 12.56 s vs a 10 s budget at load 108-117; 3) sccache a_server_waits_for_the_store_of_one_that_ends: 'puts is not 2 after 16.5 s' (misses 2, puts 0) in 2 of 4 runs under mixed load"
created: 2026-12-30T12:30:00Z
updated: 2026-12-30T12:30:00Z
---

## Current Focus

bug_class: "1: Bohrbug (deterministic with a held commit); 2, 3: load-bound, classify after logs"
hypothesis: "confirmed for all three; see Resolution. Was - 1: commit_blob (engine.rs) spawns the commit of a copy and keeps the blob nowhere that find() reads, so a get before the end of that commit misses locally and asks the peers again. 2: unknown stage; the timed window has the preprocess, the get (find to the paused peer <= 1 s), cc and the immediate put with its sync. 3: the puts were refused: after PATIENCE (5 s) late_cache.rs is Failed while the store is busy, and a put then fails at once"
test: "1: engine test with held syncs, second get, finds() unchanged. 2, 3: keep the sccache server log and the timings file, run under the present load, read the stage times"
expecting: "1: red before the fix (finds +1), green after. 2: the slow stage is local work (cc, sync), not the peer wait. 3: the daemon ended or the store opened later than server start + 5 s"
next_action: "owner: confirm in normal work. Open, other areas (not changed here): cpp_faults the_stop_waits_at_most_5_s_for_the_end_of_the_server 13.48 s (s1 r1); sccache linked::a_failure_in_a_cached_test_program_names_its_line 'puts is not 7' (s1 r2); sccache lazy_puts_survive_the_end_of_the_server and lazy_puts_survive_the_idle_end_of_the_server (s2 r3, r4)"

reasoning_checkpoint:
  hypothesis: "1: find() did not read an immediate-mode copy whose commit ran, so a second get asked the peers. 2: the 10 s bound timed the sync of the immediate put, not the hold of the paused peer. 3: the test needed daemon end + store open before the first put of the build; under load the end took 6.8 s (past the 5 s patience) and the open 5.9 s, and a put during an open in the Failed state is refused"
  confirming_evidence:
    - "1: engine test red (finds 2 vs 1) before, green after; peers killed-peer test 3/3 red unfixed, 5/5 + 4/4 green fixed"
    - "2: timings records: get 0.28-0.39 s, put sync 0.8-3.6 s (17.1 s in another run); 8 s deadline mutant red with the new test, green with the old"
    - "3: server log of the failed run (EVOPEN/EVPUT lines); forced path red with misses 2, puts 0"
  falsification_test: "1: a slot-first lookup or no epoch rule must fail a guard test (both do). 2: a long find deadline must fail the test (it does). 3: the new form must pass when every put of build 1 is refused (it does)"
  fix_rationale: "1: the slot is the missing state; index-first keeps client puts visible. 2: measure the one stage the fault can hold. 3: count stores over two builds, true under both late-cache rules"
  blind_spots: "1: offer() does not offer a copy whose commit runs (a third peer asks the first one). 2: the bound is still a time bound on one stage (FIND_WAIT + 4 s); no run of 10 s or more was caught. 3: not run on the uncommitted late_cache.rs of the other agent"
  candidate_causes:
    - "code: engine lookup (1), test bound (2), test expectation (3)"
    - "environment: disk sync time and daemon end time under load (2, 3)"
  and_gate: "1: no. 2: no. 3: yes - slow daemon end AND slow store open in the Failed state"

## Symptoms

expected: "1: a second get of a key whose copy is being committed is a local hit. 2: a paused peer adds at most its find deadline to a compile. 3: the server takes the store after the daemon ends and the build's 2 puts are stored"
actual: "1: the second get asks the peers again; with a dead peer it is a miss (peers.rs a_daemon_goes_on_when_its_peer_is_killed_and_finds_it_again, 3 of 7 runs). 2: 10.14 s and 12.56 s. 3: misses 2, puts 0 after 16.5 s"
errors: "1: peers.rs:141 Option::unwrap() on a None value. 2: 'the compile took 12.56 s'. 3: 'puts is not 2 after 16.5 s'"
reproduction: "1: an engine with held syncs. 2, 3: the test binaries beside other test binaries at load 100+"
started: "1: 832116b (plan 14-06). 2, 3: seen in stress5 of .planning/debug/peers-test-no-peers.md"

## Eliminated

- hypothesis: "2: the paused peer holds the get longer than its find deadline"
  evidence: "peer stage 0.275-0.387 s in 3 runs (timings records); the slow stage was the sync of the immediate put"
  timestamp: 2026-12-30T13:10:00Z

- hypothesis: "3: the store test fails only because the daemon holds the store too long"
  evidence: "r3: the daemon ended at 13:01:25.685, but the refused put came at 13:01:28.344, during the 5.9 s open after it; both times were needed (AND)"
  timestamp: 2026-12-30T13:20:00Z

## Evidence

- timestamp: 2026-12-30T12:45:00Z
  checked: "engine.rs commit_blob (Origin::Copy, immediate) and find()"
  found: "the copy is submitted and a task awaits its commit; find() reads only the lazy pending map (None in immediate mode) and the index. The comment at commit_blob says a pending map for copies 'would hide a newer client put of the key from find' - so it was left out on purpose"
  implication: "a get between the serve of a copy and its index write misses locally and asks the peers. The hazard of a newer client put must be closed by the lookup rule"

- timestamp: 2026-12-30T12:50:00Z
  checked: "new engine test a_copy_whose_commit_runs_is_a_local_hit on the unfixed tree (hold_syncs, first get copies, second get)"
  found: "red: 'the second get asked the peers again' finds 2 vs 1. Guards a_copy_whose_commit_runs_is_not_read_after_a_reopen and a_put_during_the_commit_of_a_copy_is_found_after_its_ack are green before the fix (as they must be)"
  implication: "the bug reproduces deterministically at the engine level"

- timestamp: 2026-12-30T13:00:00Z
  checked: "fix 1 (slot per copy in Engine.copies, read before the index, used only when the index has no entry; epoch rule of serve_copy) - cargo test -p slicecache-core"
  found: "all core tests pass (72 + 3 + 94 + 12), the red test is green. Mutation: no epoch rule in open_copy -> a_copy_whose_commit_runs_is_not_read_after_a_reopen red (errors 2 vs 1). Mutation: slot before the index (slot-first) -> a_put_during_the_commit_of_a_copy_is_found_after_its_ack red 30 of 30"
  implication: "both guards bite; the lookup rule closes the newer-put hazard without a change to the put path"

- timestamp: 2026-12-30T13:05:00Z
  checked: "stress s1 round 1 (load 119-123): paused-peer test alone beside cpp_faults/sccache/peers binaries"
  found: "paused compile 1.88 s (pass). Store test pass: daemon ended 0.7 s after SIGTERM, build 43 s. Other failure in cpp_faults: the_stop_waits_at_most_5_s_for_the_end_of_the_server 13.48 s ('server closed the connection without replying', 'old cache server did not end in 5 s') - the stop mechanism of the other agent (their unpushed 380029a 'the whole stop of the sccache server takes 5 s at most')"
  implication: "report the stop failure to the other agent; do not change it"

- timestamp: 2026-12-30T13:10:00Z
  checked: "stress s1 rounds 1-3 (load 99-130): the paused compile with SLICECACHE_TIMINGS and the sccache debug log (millis) of machine two"
  found: "whole compile 1.88 s, 5.65 s, 2.48 s. Get (miss): total 0.275 / 0.309 / 0.388 s, of it peer 0.275 / 0.309 / 0.387 s ('a fault of the peer ...: no answer in time'; the find deadline had adapted below FIND_WAIT). cc: 0.29 / 0.99 / 0.35 s. Put (immediate): sync_us 0.80 / 3.59 / 1.01 s ('Cache write finished in 0.804 / 3.618 / 1.073 s'); sccache answers the compile only after the cache write (server.rs: cache_write.await before Ok(res))"
  implication: "the paused peer holds the compile < 0.4 s, well inside FIND_WAIT. The slow stage is the sync of the immediate put on a loaded disk, which the pause does not touch; the sandbox uses immediate mode on purpose. The 10 s bound on the whole compile measured disk load, not the property. Product is not too slow; the test bound is wrong"

- timestamp: 2026-12-30T13:12:00Z
  checked: "peers.rs a_daemon_goes_on_when_its_peer_is_killed_and_finds_it_again with the wait_for(entries) line removed (original order: get right after kill)"
  found: "fixed engine: 5 of 5 pass at load ~100. Unfixed engine (HEAD engine.rs, same test): 3 of 3 red at peers.rs:139 (the get right after the kill misses, bytes_served_local 0)"
  implication: "the fix makes the test workaround unnecessary; end-to-end red/green"

- timestamp: 2026-12-30T13:14:00Z
  checked: "other failures in the stress s1 load binaries"
  found: "r1 cpp_faults the_stop_waits_at_most_5_s_for_the_end_of_the_server: 13.48 s ('server closed the connection without replying', 'old cache server did not end in 5 s'). r2 sccache linked::a_failure_in_a_cached_test_program_names_its_line: 'puts is not 7 after 32.87 s', the store's engine had uptime 33 s, misses 0, puts 0; --show-stats: compile requests 1 (unsupported compiler 1), compilations 0 - the server that served the build was not the one that held the store at the end"
  implication: "both are in the server stop/start area of the other agent; report with evidence, no change here"

- timestamp: 2026-12-30T13:20:00Z
  checked: "stress s2 (4 rounds planned; 2 copies of the store test beside whole cpp_faults, sccache, peers; load 62-130) with local-only EVOPEN/EVGET/EVPUT info lines in late_cache.rs (not committed) and the server log"
  found: "r1, r2 (4 runs): pass; daemon end 0.7-2.4 s after SIGTERM; the open after the lock took 0.93-1.46 s within the patience. r3 store1 FAILED with the same kind of signature (puts 1, misses 2; the first report had puts 0): SIGTERM 13:01:18.884; open attempts Busy every ~0.1 s from 13:01:19.418; patience over -> 13:01:24.474 'state Failed: another slicecache daemon uses the store folder'; daemon ended 13:01:25.685 (6.8 s after SIGTERM); next attempt 13:01:25.744 got the lock and the open ran 5.89 s (to 13:01:31.634) with the state still Failed; meanwhile 2 gets were early misses and the put of 'two' at 13:01:28.344 was refused at once ('EVPUT refused', sccache 'Cache write errors 1'); the put of 'one' came at 13:01:32.7 after the open and was stored, but its cache write took 17.1 s (sync on the loaded disk). Final stats: misses 2, puts 1"
  implication: "AND of two load-bound times: the graceful end of the daemon (6.8 s) passed the 5 s patience of the late cache, and the store open after it (5.9 s) ran while the state was Failed, so a put did not wait for that open. The test needs daemon end + open to finish before the first put of the build; on a loaded disk that is a race. The late cache rule is the area of the other agent, whose uncommitted late_cache.rs makes it explicit: no request waits for the open, and a put before it is a lost put. So puts == 2 is wrong under both designs"

- timestamp: 2026-12-30T13:45:00Z
  checked: "stress s3: final forms of the paused-peer and store tests, each in its own process, beside cpp_faults, sccache, peers binaries; 3 rounds at load 176-197"
  found: "3 of 3 rounds: all 5 processes exit 0 (paused test, store test, rest of cpp_faults, rest of sccache, peers)"
  implication: "the final tests hold under heavier load than the failures"

- timestamp: 2026-12-30T13:50:00Z
  checked: "mutant: find deadline fixed at 8 s in fetch.rs (FIND_WAIT not changed), paused-peer test alone"
  found: "red: 'the get took 8.002209s (the whole compile 8.816393464s)', peer_us 8001906. The old assertion (whole compile < 10 s) would have passed this mutant"
  implication: "the new assertion measures the property; it is stronger than the old one, not weaker"

- timestamp: 2026-12-30T14:00:00Z
  checked: "forced path of issue 3, local-only tests (not committed): the daemon holds the store for all of build 1 and ends after it, so each put of build 1 comes while the store is busy"
  found: "old form (one build, then puts == 2): red, 'puts is not 2 after 19.09 s', misses 2, puts 0, lost_puts 0, sccache 'Cache write errors 2' - the exact first signature. New form (build, end, open_stats, build, puts == 2): green"
  implication: "the new assertion holds on the failing path; the old one cannot"

- timestamp: 2026-12-30T14:05:00Z
  checked: "the other failures of the stress binaries, in detail"
  found: "s2 r3 lazy_puts_survive_the_end_of_the_server: 'the end of the server dropped puts', then hits + lost_puts = 0 (left 0, right 2) with entries 2, misses 2, puts 2, pending_puts 2, uptime 18 s. s2 r3 and r4 lazy_puts_survive_the_idle_end_of_the_server: 'hits is not 2' with entries 2, hits 1, misses 1, puts 1, pending_puts 1. s1 r2 linked::a_failure_in_a_cached_test_program_names_its_line: store stats misses 0, puts 0, uptime 33 s (about the start of the stats poll), a server holds the store; --show-stats of the live server: compile requests 1 (unsupported 1), compilations 0, cache location the sandbox store. Not the signature of broken-config-tests-share-server.md (that one is 'Compile requests 0' and 'Local disk')"
  implication: "the lazy_puts failures have index entries but gets that missed: gets before the store open of the next server (the late-cache area of the other agent). The linked failure looks like the build's server was replaced by a new one before the stats poll; cause not established, no owner"

## Resolution

root_cause: "1) engine.rs commit_blob (since 832116b): an immediate-mode copy from a peer was served at once and committed by a background task, but kept nowhere that find() reads, so a get of the key before the end of that commit missed locally and asked the peers again (a second transfer; a miss when the peer had died). 2) Not a product fault: the 10 s bound covered the whole compile, and in this sandbox (immediate mode) sccache answers a compile only after its put, which waits for a sync; on the loaded disk the sync took 0.8-3.6 s (17.1 s for one put in s2), while the paused peer held the get 0.28-0.39 s. 3) AND of two load-bound times against a test that needed both to end before the first put of the build: the graceful end of the daemon took 6.8 s, past the 5 s patience of the late cache (state Failed), and the store open after it took 5.9 s; during an open that starts in the Failed state a put does not wait (late_cache.rs), so the put of 'two' was refused (puts 1 of 2). The other agent's coming late_cache.rs makes this the rule: no request waits for the open"
fix: "1) Engine.copies: a slot per key for each copy whose commit runs, taken before submit and dropped (a guard with a sequence number, also on abort) after the commit ends. find() reads the slot before the index and uses it only when the index has no entry of the key, so an acknowledged client put is never hidden; open_copy reads it with the epoch rule of serve_copy (a reopen is a plain miss, no second error). peers.rs: the wait for entries == 1 before the kill (96158e8) is removed. 2) The test reads the stage record of the get (SLICECACHE_TIMINGS) and asserts total < FIND_WAIT + 4 s; the server log (sccache=debug, millis) is in the failure message. 3) The test builds two times and asserts puts == 2: each library is stored one time, in build 1 or build 2, under both late-cache designs; open_stats() between the builds shows that the server took the store"
verification: |
  signal 1 (repro gone): a_copy_whose_commit_runs_is_a_local_hit red before (finds 2 vs 1), green after; peers killed-peer test without the workaround: unfixed engine 3 of 3 red at peers.rs:139, fixed 5 of 5 green alone and 4 of 4 in s2 beside the other binaries (load 62-130).
  signal 2 (mechanism): the slot-first mutant fails a_put_during_the_commit_of_a_copy_is_found_after_its_ack 30 of 30; the no-epoch mutant fails a_copy_whose_commit_runs_is_not_read_after_a_reopen (errors 2 vs 1).
  signal 3 (revert): see signal 1.
  signal 4 (regressions): cargo test --workspace --locked --no-fail-fast: 860 passed, 0 failed (load 120 at the start, 37 at the end); clippy --workspace --all-targets -D warnings clean; fmt --check clean; check-architecture.sh holds. Stress s3 (final tests, load 176-197): 3 of 3 rounds, all 5 test processes pass.
  signal 5 (oracle): specified - a get after a copy is a local hit with no find; derived - the newest acknowledged put wins; implicit - no extra error after a reopen.
oracle_type: specified
guardrail_verdict: accepted for 1, 2 and 3; the four failures of other tests in the stresses stay open (Evidence 13:14 and 14:05)
files_changed: [crates/slicecache-core/src/engine.rs, crates/slicecache-core/src/fetch.rs, crates/slicecache-core/tests/engine.rs, crates/slicecache/tests/peers.rs, crates/slicecache/tests/cpp_faults.rs, crates/slicecache/tests/common/cpp.rs, crates/slicecache/tests/sccache.rs, docs/durability.md]
