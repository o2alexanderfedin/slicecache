---
status: resolved
trigger: "running 3 copies of the tests/cpp.rs test binary at once, 4 of 6 runs failed: wait_for(\"puts\") timed out, and sccache stats showed \"Cache write errors\" >= 1"
created: 2026-12-22T05:11:53Z
updated: 2026-12-24T23:40:00Z
---

## Current Focus

bug_class: Bohrbug with a load-dependent trigger (deterministic once the open takes longer than PATIENCE; load only makes the open slow)

reasoning_checkpoint:
  hypothesis: "Two causes. (A) LateCache::cache() waits only until a fixed deadline, 5 s after the server start. A put after that, while the first open() call still runs, gets Err(Unavailable(\"it starts\")) at once, and sccache counts a write error. (B) sccache makes the storage before it binds its socket, so with parallel server starts a server that loses the bind opens the store in the background, holds the store lock until its open ends (its runtime drop waits for the blocking open), and the winning server gives up after 5 s (State::Failed, next try in 10 s)."
  confirming_evidence:
    - "23 of 24 write errors in a 3-copy run say 'it starts' (State::Opening of the first open call)"
    - "failing timeline: put at 16.9 s, deadline at 14.75 s, open not done; open takes 4.6 to 7.2 s under 3-copy load"
    - "the 24th error says 'another slicecache daemon uses the store folder'; two start_server lines; loser held the lock 49.45 to 57.65; winner went Failed at 53.06"
    - "unloaded cold start of 16 parallel compiles: 13 to 16 servers start; in 2 of 11 runs a loser pid opened the store before the winner (pids 26864 then 26863)"
  falsification_test: "(A) A unit test with an open that blocks past PATIENCE: if the put still fails after the fix, or does not fail before it, A is wrong. Rerun 3 copies: 'it starts' must go to 0. (B) A server that cannot bind (a test listener holds the socket) must not create the store folder; before the fix it must."
  fix_rationale: "(A) A put waits while the open is in progress (State::Opening), bounded by one deadline (OPEN_LIMIT, 60 s after the start), so a slow but working open does not drop entries; a busy or failed store is State::Failed after PATIENCE and still fails at once. (B) Bind first, then make the storage: a server that loses the bind never touches the store."
  blind_spots: "A put that waits for a slow open holds its compile (the client's answer waits for the cache write), at most until OPEN_LIMIT after the start when the first open hangs; gets are unchanged. I have not measured opens of large real stores."
  candidate_causes:
    - "code: LateCache deadline counts from the server start, not from the call, and does not tell a running open from a failed one"
    - "code (fork ordering): storage made before the socket bind"
    - "environment: CPU and fsync contention from 45 servers at once makes the open 3 to 5 times slower (the trigger, not the defect)"
    - "config: PATIENCE 5 s and LATER_RETRIES 10 s are tuned for a store held by another daemon, not for a slow open"
  and_gate: "yes for the symptom: a lost put needs (open or lock hold longer than 5 s) AND (the put arrives in that window). Load supplies the first condition; the code defect makes it lose data. A and B are independent paths to the same symptom."

hypothesis: see reasoning_checkpoint
test: unit test for A in late_cache.rs; integration test for B in tests/cpp.rs
expecting: both fail before the fix and pass after it
next_action: none; both fixes are in and verified. A human can confirm with a cold ninja -j build of a real project (for example clang2rust) on a busy machine: sccache --show-stats must show Cache write errors 0

## Symptoms

expected: each compile through the linked sccache stores its entry; wait_for("puts", n) sees the count
actual: under load (3 copies of the cpp test binary at once), 4 of 6 runs failed; wait_for("puts") timed out; `sccache --show-stats` showed "Cache write errors" >= 1
errors: "Cache write errors" >= 1 in sccache stats (the put to the slicecache store failed; a miss, not a wrong hit)
reproduction: run the tests/cpp.rs test binary 3 times in parallel
started: seen during phase 6 verification; normal runs pass

## Eliminated

## Evidence

- timestamp: 2026-12-22T05:11:53Z
  checked: .planning/debug/knowledge-base.md
  found: no knowledge base exists yet
  implication: no known pattern to test first

- timestamp: 2026-12-22T05:14:00Z
  checked: 3 copies of the cpp test binary at once (SLICECACHE_TEST_REQUIRE_TOOLS=ninja)
  found: reproduced at once. Copies failed 1, 2 and 4 of 15 tests. Each failure is wait_for("puts") with "Cache write errors 1" and "Cache location slicecache: <sandbox>/store" (the store did open later).
  implication: the symptom reproduces on this machine (32 CPUs) in every run of 3 copies

- timestamp: 2026-12-22T05:15:30Z
  checked: server logs (temporary harness change: SCCACHE_LOG=debug, SCCACHE_ERROR_LOG per sandbox); sccache logs the write error at debug level in server.rs ("Error executing cache write")
  found: every write error but one is "Error executing cache write: it starts". "it starts" is the first state of LateCache (crates/slicecache/src/late_cache.rs), State::Opening("it starts"), that is: the first call of open() has not returned yet.
  implication: the put came while the store was still opening, and LateCache refused it at once

- timestamp: 2026-12-22T05:15:30Z
  checked: timeline of a failing server (slc-9ZghVi): start_server 09.751, get "Cache miss in 0.967 s" at 14.818, compile 1.8 s, put at 16.946 fails with "it starts"
  found: LateCache::cache() waits only until patience_ends = start + PATIENCE (5 s). The get waited until 14.75 and was a miss. The put came at 16.9, after the deadline, so timeout_at() ended at once and the put got Err(Unavailable("it starts")). SccacheStorage::save turns every error except Full into an sccache write error.
  implication: a put that comes after the fixed 5-s window, while the first open is still running (slow, not failed), is dropped

- timestamp: 2026-12-22T05:17:00Z
  checked: temporary timing logs in sccache_main::open and daemon::engine
  found: open of a new empty store, one server alone, no other load: 1.5 s (folder 0.24, SliceStore 0.55, redb 0.47, engine start 0.27). One test binary (15 servers at once): 1.4 to 2.1 s. Three binaries (45 servers and their compiles at once): 4.6 to 7.2 s for the slowest.
  implication: the open is slow (fsync-bound) and gets slower under load. Past 5 s, every put until the open ends is lost.

- timestamp: 2026-12-22T05:18:00Z
  checked: the one other write error, "another slicecache daemon uses the store folder /tmp/slc-wn7BUJ/store" (a ninja/make test, two compiles at once)
  found: two sccache servers started at once for one store (two "start_server" lines 6 ms apart; sccache expects this: "AddrInUse: possible parallel server bootstraps"). sccache makes the storage (LateCache::start, which starts the open at once) BEFORE it binds the socket. The losing server B took the store lock first, then lost the socket bind, but its process lived until its open ended (tokio runtime drop waits for the spawn_blocking open): lock held from 49.45 to 57.65. The winning server A retried the lock every 50 ms until its 5-s patience ended (52.76), then went to State::Failed with a 10-s retry, so its put at 54.75 failed, and A had no cache until 04.23 (16 s after start).
  implication: a second, independent way to lose puts: a server that will never serve opens the store and holds the lock

- timestamp: 2026-12-22T05:40:00Z
  checked: new unit test late_cache::tests::a_put_waits_for_an_open_that_is_slow_but_works (open blocks past PATIENCE on a channel, clock moved by hand)
  found: before the fix it fails with "the put did not wait for the open: Some(Err(Unavailable(\"it starts\")))", the same error as in the server logs. After the fix (a put waits while State::Opening, bounded by PUT_LIMIT) it passes. The new test a_put_to_a_store_that_stays_busy_fails_soon_after_the_patience passes before and after: a busy store still fails a put within PATIENCE + 50 ms.
  implication: cause A confirmed and fixed at its site

- timestamp: 2026-12-22T05:45:00Z
  checked: 3 rounds of 3 copies of the cpp test binary after fix A, server logs
  found: "it starts" write errors: 0 (before: 23 in one round). Remaining write errors, all "another slicecache daemon uses the store folder": round 1: 16 + 2, round 2: 16, round 3: 16 + 1. The 16s are the new cold-start test (16 compiles at once, 13 to 16 servers start), the others ninja tests.
  implication: cause A is gone; cause B is now the only source of lost puts under load, and the cold-start test is a good stress test for it under load (it passes unloaded)

- timestamp: 2026-12-22T05:55:00Z
  checked: new test a_server_that_loses_the_socket_never_opens_the_store in tests/cpp.rs (the test binds the server socket, then runs one server in the foreground with SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1)
  found: before the fork change it fails 20 of 20 ("the server opened the store: sccache: error: unix socket is already in use"). After the fork change (start_server binds first, then makes the storage) it passes 20 of 20.
  implication: cause B confirmed and fixed at its site

- timestamp: 2026-12-22T06:00:00Z
  checked: 4 rounds of 3 copies of the cpp test binary after both fixes, with server logs
  found: 12 of 12 runs pass (17 tests each). Write errors: 0. No sandbox has an open by more than one server pid. The load was real: the slowest open per round was 10.2, 9.5, 11.3 and 5.4 s, and 73 opens took more than 5 s (each would have lost puts before fix A). The slowest put took 12.8 s, because it waited for the open.
  implication: the original symptom is gone under the same load that showed it

## Resolution

root_cause: "Two code defects, each made visible when the open of the store takes longer than 5 s (load makes the open slow: 1.5 s alone, up to 11 s with 45 servers at once). (A) LateCache (crates/slicecache/src/late_cache.rs) waited for the store only until a fixed deadline, 5 s after the server start. A put that came after it, while the first open was still running, failed at once with Unavailable(\"it starts\"), and sccache counted a write error. 23 of 24 errors. (B) The sccache fork (third_party/sccache/src/server.rs, start_server) made the storage before it bound its socket. When several clients start servers at once (normal at the start of a parallel build; 13 to 16 servers for 16 compiles), a server that loses the bind opened the store in the background and held the store lock until its open ended, because the drop of its tokio runtime waits for the blocking open. The winning server gave up after 5 s (State::Failed, next try after 10 s) and lost every put meanwhile. 1 of 24 errors before fix A, all of them after it."
fix: "(A) LateCache::put waits until the open has ended (State::Open or State::Failed), but only until OPEN_LIMIT (60 s) after the server start: one deadline for all puts, not 60 s per put. The put itself keeps its own PUT_LIMIT. Gets and stats keep the 5-s patience. A store that another process keeps, or that cannot open, is State::Failed soon after the patience, so a put to it still ends at once. (B) In the fork, start_server binds the listener first (TCP, Unix path, abstract Unix), and only then calls the storage factory and check. A server that loses the address returns AddrInUse and never opens the store."
trade_off: "A put that waits for a slow open holds its compile, because the sccache client gets its answer only after the cache write (server.rs awaits cache_write before Ok(res)). Before, the compile went on at once and the entry was lost. The wait ends at OPEN_LIMIT, 60 s after the server start, for all puts together. So an open that hangs (does not fail) holds the build for at most 60 s in total, and puts after that fail at once as before; before the fix this cost was 5 s. A first version used 60 s per put, which would have held each compile up to 60 s during a long open; review found it, and the test an_open_that_hangs_holds_puts_only_until_a_limit_after_the_start now kills that version."
oracle_type: specified (LateCache doc: a put stores the entry when the cache can open; a server that is not the server never touches the store)
verification:
  - "unit: late_cache::tests::a_put_waits_for_an_open_that_is_slow_but_works fails before fix A with the production error 'it starts', passes after"
  - "unit: late_cache::tests::a_put_to_a_store_that_stays_busy_fails_soon_after_the_patience passes before and after (guards the trade-off: a busy store does not make puts wait 60 s)"
  - "unit: late_cache::tests::an_open_that_hangs_holds_puts_only_until_a_limit_after_the_start: a put during a hung open fails at OPEN_LIMIT after the start, and a later put fails at once; it fails with a per-put deadline (mutation checked)"
  - "integration: tests/cpp.rs a_server_that_loses_the_socket_never_opens_the_store: 0 of 20 before fix B, 20 of 20 after"
  - "smoke: tests/cpp.rs a_parallel_build_from_a_cold_start_stores_each_entry (16 compiles at once, no server): passes unloaded before and after; under 3-copy load it lost all 16 puts in 3 of 3 rounds after fix A alone, and 0 after fix B"
  - "original reproduction: 3 copies of the cpp test binary at once, 4 rounds: 12 of 12 pass, 0 write errors (before: 3 of 3 copies failed in each of 3 rounds). After the OPEN_LIMIT change: 2 more rounds, 6 of 6 pass"
  - "not compiled here: the Linux-only abstract-socket arm of start_server (cfg linux/android); it is the same code moved, but only a Linux build checks it"
  - "fork: cargo test --lib server:: in third_party/sccache: 28 passed; fork clippy and fmt clean"
  - "gates: cargo build --workspace, cargo clippy --workspace --all-targets -- -D warnings, cargo fmt --check, SLICECACHE_TEST_REQUIRE_TOOLS=ninja cargo test --workspace --locked"
harness_note: "Load from 3 test binaries is only the trigger: it makes the open slow. The defects are in the product. A real build hits the same paths when the open is slow (busy machine, slow disk, large store, index repair after a crash) or when several servers start at once (every cold start of a parallel build)."
files_changed:
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/tests/cpp.rs
  - third_party/sccache (fork commit on branch bugfix/put-errors-under-load of o2alexanderfedin/sccache; src/server.rs)

## Resolution

Verified by measurement, not by a person. Both fixes (commits 2c91859 and 32bbce2, 2026-12-21) were in the binaries used for the phase 8 measurements. Cold `ninja -j` builds on a busy machine show 0 cache write errors:
- clang2rust on macOS (`docs/measurements/cmake-front/clang2rust-macos.jsonl`): 10 rows, `cache_write_errors: 0`; the cold c1 row had 377 misses at load 18.9.
- abseil on macOS and Linux, and the C++ matrix: all rows `cache_write_errors: 0`.
