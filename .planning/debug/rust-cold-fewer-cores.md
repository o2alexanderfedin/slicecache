---
status: diagnosed
trigger: "slicecache uses fewer cores than expected on a cold Rust build (SliceFS v2.8.2, -j 4, nice 15): 596 s / 2,000 s CPU (3.4 cores) against stock sccache 385 s / 1,831 s (4.8 cores); Phase 15 had raw G wall +6% to +16% against no cache, now +55% against stock"
created: 2027-01-01T17:30:00-08:00
updated: 2027-01-01T18:25:00-08:00
---

## Current Focus

hypothesis: confirmed H1 (no slicecache bug): the gap is the comparator. Stock sccache 0.21.0 lets every rustc use up to 32 tokens (one per CPU of this Mac), over the -j 4 of cargo: its 320 server-run lib compiles get the server pool of 32, and its 270 local test, bin and proc-macro compiles get no jobserver, so rustc makes its own pool of 32; slicecache gives each server rustc cargo's own jobserver (design of 15-07 and 15-11), so the 4 tokens cap all compiles, as with no cache. H2 (fallback) eliminated.
test: done (one PROFILE=1 pair in profile-16c/jp, tiny probes in profile-16c/js)
expecting: -
next_action: none in code; owner decision if slicecache should match stock (a pool over the -j of the build) for cold Rust builds

reasoning_checkpoint:
  hypothesis: "slicecache is slower than stock on a cold Rust build because every stock rustc can use up to 32 tokens and every slicecache server rustc shares cargo's 4 tokens; the big crates on the critical path (storage_engine lib 159 s against 40 s, storage_engine --test 178 s against 53 s) compile at about 1 token in slicecache"
  confirming_evidence:
    - "496 of 496 Rust compiles logged 'the compile uses the jobserver of the build'; 0 dropped descriptors; a probe rustc under the Phase 16 server sees cargo's pipe with the same 3 free tokens as a no-cache rustc"
    - "both arms keep 4 wrappers in flight 73% to 79% of the time; CPU per wrapper second 0.93 (slicecache) against 1.20 (stock)"
    - "same crates: 304 lib compiles 898.5 s (slicecache) against 612.7 s (stock); storage_engine lib 29 s with a 32-token pool (profile-15), 173 to 194 s with one token or cargo's jobserver (15b, 15c, 16), 156 to 165 s with no cache"
    - "slicecache arm CPU is the same in Phase 15 and 16 (1,986 to 2,031 s); wall 557.56 to 596.07 s is run spread of 5% to 10%, not in step with the load"
  falsification_test: "a server rustc that sees fewer free tokens than a no-cache rustc, or fewer jobserver lines than dep-info lines, or a store/lock wait in the server sample on the compile path"
  fix_rationale: "no fix: the -j cap is the intended design; matching stock means giving server rustc tokens beyond the -j of the build (an owner decision)"
  blind_spots: "no no-cache arm in the new pair (the no-cache reference is Phase 15 at another load); the local half of stock (no jobserver, so rustc makes its own 32-token pool) is shown on a tiny build and by the fork's source comment, not on the big build"
  candidate_causes:
    - "code: fork commits after 0fcace0 (close-on-exec check 7a6032d9) stop the fd passing (eliminated: 496 of 496)"
    - "config: direct mode on by default (eliminated: it acts only on the 71 C/asm compiles, 55.5 s against 60.9 s)"
    - "environment: run spread (contributes about 20 points between the two pairs: slicecache 596.07 s at load 121 and 569.65 s at 171, stock 385.06 s at 215 and 421.57 s at 185; not in step with the load)"
    - "data: SliceFS version (eliminated: v2.8.2 in all rows; Cargo.lock of the binary has no change a80da4b..1175b8a)"
    - "comparator: stock uses more tokens than -j 4 (confirmed)"
  and_gate: "no for a slicecache fault; the +55% of the rows pair is the comparator plus spread (the same binaries at near-equal load give +35%)"

## Symptoms

expected: slicecache cold Rust build near plain cargo (about 3.6 to 3.8 CPU s per wall s at -j 4), raw G wall +6% to +16% as in Phase 15
actual: slicecache 596.07 s wall, 2,000.06 s CPU (3.36 cores), mean load 120.61; stock sccache 0.21.0 385.06 s, 1,831.13 s (4.76 cores), mean load 215.23; gap +55%
errors: none
reproduction: profile.sh rust-rows (profile-16c, BIN_COMMIT 1175b8a), steps cold then default-cold, 2027-01-02T00:45Z to 01:02Z
started: seen in Phase 16 rows (docs/measurements/matrix/rust-slicefs-16.jsonl)

## Eliminated

- hypothesis: H2, some or all server rustc of the real build fall back to the one-job pool (fork commits b0c047ac..7a6032d9 after Phase 15)
  evidence: PROFILE=1 cold run with BIN_COMMIT 1175b8a logged "the compile uses the jobserver of the build" for 496 of 496 Rust compiles, 0 "dropped descriptors", 0 "could not send descriptors"; a probe rustc under the Phase 16 server saw cargo's pipe with 3 free tokens, as with no cache; no long 1-in-flight tail (the one-job signature of 15b)
  timestamp: 2027-01-01T17:48:00-08:00
- hypothesis: direct mode on by default slows the Rust build
  evidence: it acts only on the 71 C/asm compiles of the cc crate: compile 55.5 s and key 10.8 s in slicecache against 60.9 s and 8.1 s in stock
  timestamp: 2027-01-01T18:05:00-08:00
- hypothesis: the SliceFS version changed between Phase 15 and 16
  evidence: every row builds SliceFS v2.8.2 (94e990e); Cargo.lock of slicecache has no change a80da4b..1175b8a, so the store crates in the binary are the same
  timestamp: 2027-01-01T17:30:00-08:00
- hypothesis: a serial section (store put or sync, a lock, the compile queue of the server) is on the critical path
  evidence: the compile answer goes out before the cache write (log order); cache write 30.7 s and sync 0.5 s in total; the server sample has no mutex wait (pthread_mutex_lock 10 of 4,021 busy samples); F_FULLFSYNC of the store about 1 s per 30 s on one thread; 4 wrappers in flight 79% of the time, so no compile waits for a token of the server
  timestamp: 2027-01-01T17:48:00-08:00

## Evidence

- timestamp: 2027-01-01T17:30:00-08:00
  checked: docs/measurements/matrix/rust-slicefs-16.jsonl and rust-rows/rust/tmp/stats.json
  found: slicecache misses 565, not_cacheable 25, cpu_build 55.53, cpu_server 1,944.53; stock misses 320, not_cacheable 270 (crate-type 198, bin 47, proc-macro 13, cdylib 1, other 11), cpu_build 1,060.61, cpu_server 770.52
  implication: stock runs 270 test/bin/proc-macro compiles locally under cargo's jobserver and its 320 lib compiles in its server with a pool of one token per CPU; slicecache runs 565 compiles in its server with cargo's jobserver
- timestamp: 2027-01-01T17:30:00-08:00
  checked: rust-rows logs (server-slicecache.out, server-sccache.out) and the profile.sh rust-rows mode
  found: rust-rows runs with PROFILE=0; both server outputs are empty; no server log, no stage records, no client times, no cargo --timings
  implication: the Phase 16 rows cannot say whether a rustc got cargo's jobserver or how many compiles were in flight
- timestamp: 2027-01-01T17:30:00-08:00
  checked: git diff a80da4b..1175b8a (Cargo.lock, crates/, fork pointer 0fcace0..4a62b365)
  found: Cargo.lock has no change (same SliceFS crates in the binary); fork commits b0c047ac, a9b094e9, 0dd08409, aa36b0d8, 7a6032d9 change the fd passing (7a6032d9: the client sends only fds with no close-on-exec)
  implication: the SliceFS version of the store is not a cause; the fd-passing review fixes are a candidate

- timestamp: 2027-01-01T17:35:00-08:00
  checked: tiny sandbox build (profile-16c/js, 2 crates) with a probe RUSTC_WRAPPER, then with the Phase 16 sccache (target-default/release, BIN_COMMIT 1175b8a) and a debug server log
  found: cargo 1.100.1 gives the wrapper CARGO_MAKEFLAGS='-j --jobserver-fds=3,5 --jobserver-auth=3,5', both fds pipes with no close-on-exec; the server log has "the compile uses the jobserver of the build" for 2 of 2 Rust compiles (the 3 probes -vV and --print are not cacheable)
  implication: the close-on-exec check of 7a6032d9 passes for cargo's fds; the Phase 16 client sends them and the server takes them (small build only)
- timestamp: 2027-01-01T17:40:00-08:00
  checked: every cold SliceFS row in docs/measurements (profile/slicefs*.jsonl, matrix/rust-slicefs*.jsonl)
  found: stock sccache cold always beat no cache: 277.63 to 278.25 s at 6.2 to 6.4 cores (2026-12-24) against no cache 345.3 to 481.8 s at 3.3 to 3.6; slicecache with the server pool (89b2258) 341.55 s at 5.6 cores; slicecache with cargo's jobserver (a80da4b) 557.56 and 565.52 s at 3.6 cores against no cache 488.47 and 524.73 s; no cache at mean load 189.82 had 3.16 cores, at 74 to 99 had 3.4 to 3.6, at 52 had 3.84
  implication: Phase 15 compared slicecache with no cache; Phase 16 compares it with stock sccache, which uses more than the -j 4 of cargo; the slicecache arm itself went from 557.56 to 565.52 s (mean load 74 to 93) to 596.07 s (mean load 121), with the same CPU (2,000 against 2,013 to 2,031 s)
- timestamp: 2027-01-01T17:45:00-08:00
  checked: client-times of the Phase 15 raw folders (profile-15c/cold-rust/rust/raw; start = mtime - real), calls of at least 0.5 s
  found: slicecache cold had 4 wrappers in flight 79.5% and 80.1% of the time (mean 3.69 and 3.75); no cache 70.9% and 72.6% (mean 3.53); the wrapper time sum (2,058 to 2,120 s) is close to the CPU (2,013 to 2,031 s), so each wrapper in flight used about 1 CPU
  implication: in Phase 15 the 4 tokens were full with slicecache; the longer wall came from longer compiles (dep-info and file-names runs, server work), not from empty tokens

- timestamp: 2027-01-01T17:50:00-08:00
  checked: the same log line in older raw server logs (profile-15c cold, profile-15b cold, profile-15 cold)
  found: 15c (fd passing, a80da4b): 496 jobserver lines of 496 dep-info lines in both cold runs, no "dropped descriptors" line; 15b (one-job rule) and 15 (server pool): 0 of 496
  implication: the line tells fd passing from the fallback; the one-job run of 15b also shows a long tail with 1 wrapper in flight (13.3% of the time, the last 90 s), which a fallback would show
- timestamp: 2027-01-01T17:50:00-08:00
  checked: birth times of the pack files in rust-rows/rust/store (the only timestamps of the real Phase 16 cold run)
  found: pack files were made in every 30 s window from 0 to 597 s (4 to 35 packs per window); no window without a write
  implication: no stall of 30 s or more in the store writes; packs are not puts, so this does not bound shorter stalls

- timestamp: 2027-01-01T17:48:00-08:00
  checked: new PROFILE=1 cold slicecache arm (profile-16c/jp/raw/cold-20270102T013711Z, BIN_COMMIT 1175b8a, load 186.26 before, 156.32 after)
  found: 569.65 s wall, 1,986.21 s CPU (3.49 cores); 496 "the compile uses the jobserver of the build" lines of 496 "dep-info run took" lines; 0 "dropped descriptors", 0 "could not send descriptors" (sccache::net=debug was on); J = (1,820.41 - 112.2 - 44.5) / 569.65 = 2.92; 4 wrappers in flight 79.2% of the time (mean 3.70), 0.93 CPU per wrapper second; stages: key 126.0 s (mean 222 ms), compile 1,857.6 s, cache write 30.7 s, sync 0.5 s
  implication: every server rustc of the real build got cargo's jobserver (no fallback); the 4 tokens are full as in Phase 15; this run at a higher load was 26 s faster than the rows run (596.07 s), so the run-to-run spread is about 5%
- timestamp: 2027-01-01T17:48:00-08:00
  checked: server sample of the same run (30 s from 120 s, sample.txt top of stack and stacks)
  found: busy 4,021 of 2,579,419 samples; `read` 2,756 samples inside std Command::spawn (the parent waits for the exec of a fork; a pre_exec forces fork instead of posix_spawn) under the compile and hash runs; `fcntl` 1,040 samples = F_FULLFSYNC of File::sync_all in the store (ChunkStore::sync and renew, redb commit); zstd and blake3 below 200 samples each; no mutex wait (pthread_mutex_lock 10 samples)
  implication: no lock or queue holds the compiles; the store syncs run on one thread for about 3.5% of the time and after the compile answer; the spawn waits are about 30 ms per spawn, both arms pay them (the jobserver crate also uses pre_exec)

- timestamp: 2027-01-01T17:56:00-08:00
  checked: new PROFILE=1 cold stock sccache 0.21.0 arm (jp/raw/default-cold-20270102T014655Z, load 143.28 before, 227.20 after, mean 185.24)
  found: 421.57 s wall, 1,878.11 s CPU (4.46 cores); 4 wrappers in flight 72.9% of the time (mean 3.61); 1.20 CPU per wrapper second; server compiles 320, compile sum 612.7 s for 768.1 s of server rustc CPU; client (local rustc) CPU 1,055.36 s
  implication: the pair at near-equal load (171 against 185) gives +35% (569.65 against 421.57 s), not +55%; both arms keep cargo's 4 tokens full; stock gets more CPU out of each token
- timestamp: 2027-01-01T17:58:00-08:00
  checked: "Compiled in" per crate, same crates in both server logs (304 names), and the storage_engine compiles in all raw logs
  found: the 304 lib compiles take 898.5 s in slicecache against 612.7 s in stock (1.47x); storage_engine lib 159.0 s against 40.0 s, slicefs 63.3 against 27.4, storage 31.1 against 7.0; storage_engine lib was 29 s with the server pool (profile-15, 89b2258), 194 s with the one-job rule (15b), 173 to 185 s with cargo's jobserver (15c); the longest no-cache call of 15c (the storage_engine lib, start at about 80 s) took 156 to 165 s at 0.80 to 0.85 CPU per wall second; the 35 test and bin compiles that stock runs locally under cargo's jobserver take 167.2 s against 186.0 s in slicecache (1.11x); C/asm compiles 71 in both, 55.5 against 60.9 s
  implication: the big lib crates on the critical path compile 3 to 4 times faster in stock because its server gives each rustc a pool of 32 tokens (32 CPUs); under cargo's jobserver (slicecache, and also no cache) the same crate gets about 1 token, because the other 3 tokens hold other compiles; direct mode (C only) is not a factor
- timestamp: 2027-01-01T18:02:00-08:00
  checked: free tokens that a rustc sees, with a probe as RUSTC that reads the jobserver pipe with select and writes the bytes back (tiny 2-crate build, -j 4, one unit at a time): no cache (RUSTC_WRAPPER empty) and the sandboxed Phase 16 server
  found: no cache: cargo's pipe, 3 free tokens; Phase 16 server: CARGO_MAKEFLAGS='-j --jobserver-fds=22,23 --jobserver-auth=22,23', both fifos, 3 free tokens; the file-names and dep-info runs get no jobserver (single thread)
  implication: a server rustc gets exactly the jobserver and the free tokens of a no-cache rustc; the fd passing works as designed
- timestamp: 2027-01-01T18:02:00-08:00
  checked: my own control run without RUSTC_WRAPPER (the first try of the no-cache probe)
  found: ~/.cargo/config.toml sets build.rustc-wrapper to the installed slicecache (~/.local/share/slicecache/bin/sccache); that run compiled the 2 tiny crates a and b of profile-16c/js/ws through the owner's installed server (pid 8878, running since 16:26, before this session); the probe showed 31 free tokens there (the installed release still gives the server pool)
  implication: a process slip (the task says RUSTC_WRAPPER= always); the owner's cache got 2 tiny entries; every later call set RUSTC_WRAPPER explicitly

- timestamp: 2027-01-01T18:20:00-08:00
  checked: the probe rustc under stock sccache 0.21.0 (SCCACHE_REF_BIN, own SCCACHE_SERVER_UDS, SCCACHE_DIR and empty SCCACHE_CONF under profile-16c/js/w3), lib a (server-run) and bin b (crate-type bin, not cacheable, run by the client)
  found: lib a: CARGO_MAKEFLAGS='-j --jobserver-fds=3,4 --jobserver-auth=3,4', 31 free tokens (the server pool of 32); bin b: CARGO_MAKEFLAGS='' (no jobserver); the fork's commands.rs says why: `spawn` strips the jobserver from the environment, so a compile that the client runs itself gets none and rustc makes its own pool of one token per CPU
  implication: every stock rustc can use up to 32 tokens: the 320 lib compiles through the server pool, the 270 test, bin and proc-macro compiles through rustc's own pool; this explains the stock storage_engine --test (local, 53 s at 2.76 CPU per wall second with 3.9 calls in flight) and the local test compiles above 1.0 CPU per wall second
- timestamp: 2027-01-01T18:20:00-08:00
  checked: wrapper time not spent in the key or compile stages (client-times against profile.json)
  found: 2,130.9 - 126.0 - 1,857.6 = 147.3 s over 597 calls (0.25 s per call) in the Phase 16 run; 2,095.5 - 118.5 - 1,864.7 = 112.3 s (0.19 s per call) in 15c
  implication: this caps any queue, lock or connect wait of the server, with the client start under load, at 0.25 s per call (about 40 s of wall at 3.7 in flight)

## Resolution

root_cause: no slicecache bug. The +55% is a change of comparator. Phase 15 rated slicecache against no cache, which keeps the -j 4 of cargo, as slicecache does (raw G wall +6% to +16%). Phase 16 rates it against stock sccache 0.21.0, where every rustc can use up to 32 tokens: the 320 server-run lib compiles get the server pool of 32, and the 270 local test, bin and proc-macro compiles get no jobserver, so rustc makes its own pool of 32. So stock uses 4.46 to 4.76 CPU s per wall s (1.20 CPU per wrapper second against 0.93), and the big crates on the critical path compile 3 to 4 times faster there (storage_engine lib 40 s against 159 s, storage_engine --test 53 s against 178 s, slicefs 27 against 63 s), while in slicecache (and with no cache) each gets about 1 token because the other 3 tokens hold other compiles. The gap did not grow between a80da4b and 1175b8a: the 15c slicecache rows (557.56 and 565.52 s) against the Phase 16 stock rows (385.06 and 421.57 s) already give +32% to +47%. The gap opened with the -j cap of plan 15-07: slicecache with the server pool (89b2258) took 341.55 s at 5.6 cores, and stock would fail the J of at most 4.2 of the Phase 15 rules. The slicecache arm has the same CPU in Phase 15 and 16 (1,986 to 2,031 s); its wall (557.56 to 596.07 s) and the stock wall (385.06 and 421.57 s) move with run spread of 5% to 10%, not in step with the load (slicecache 596 s at load 121 and 570 s at 171; stock 385 s at 215 and 422 s at 185). The same binaries at near-equal load give +35% (569.65 against 421.57 s).
fix: none (the -j cap is the design of plans 15-07 and 15-11; a pool over the -j of the build, as stock has, is an owner decision). Side note: the 25 compiles that the slicecache client runs itself also get no jobserver (inherited stock behavior; only fifo jobservers are passed), which breaks the cap only for those few short calls.
verification: PROFILE=1 pair in $HOME/slicecache-measure/profile-16c/jp (raw/cold-20270102T013711Z, raw/default-cold-20270102T014655Z, runs.jsonl; not copied to docs); probes and scripts in $HOME/slicecache-measure/profile-16c/js
files_changed: []
