---
gsd_state_version: "1.0"
milestone: v1.2
milestone_name: Speed
current_phase: 16
current_phase_name: Direct Mode by Default and Speed Matrix
status: executing
stopped_at: "Gap round 4 done (16-04d, 16-07b); clang2rust c-verify after 06:00"
last_updated: "2027-01-02T07:08:36.531Z"
last_activity: 2027-01-01
last_activity_desc: Phase 15 complete, transitioned to Phase 16
state_head: e610a8b01a71478bab3b4684ac51aafe692ca4b7
progress:
  total_phases: 7
  completed_phases: 5
  total_plans: 56
  completed_plans: 55
  percent: 71
---

# Project State

## Project Reference

See: .planning/PROJECT.md (updated 2026-12-25)

**Core value:** The same bytes are stored and sent one time across builds, versions and machines, with no cache service to run: a machine gets what it lacks from its peers, and every chunk is checked by its hash.
**Current focus:** Phase 11: Measurement and Profile (milestone v1.2 Speed)

## Current Position

Phase: 16 of 17 (Direct Mode by Default and Speed Matrix)
Plan: 7 of 9
Status: Ready to execute
Last activity: 2027-01-01 — gap round 4 (16-04d, 16-07b): verify: pass on SQLite and abseil with 46fd50e; DIR-08 met (G cpu +7.85%); clang2rust verify waits for 2027-01-02 after 06:00

Progress: [███████░░░] 71%

## Performance Metrics

**Velocity:**
- Total plans completed: 77
- Average duration: -
- Total execution time: 0.0 hours

**By Phase:**

| Phase | Plans | Total | Avg/Plan |
|-------|-------|-------|----------|
| 1 | 5 | - | - |
| 2 | 4 | - | - |
| 02.1 | 1 | - | - |
| 6 | 3 | - | - |
| 7 | 2 | - | - |
| 08.1 | 3 | - | - |
| 10 | 3 | - | - |
| 8 | 3 | - | - |
| 9 | 6 | - | - |
| 11 | 7 | - | - |
| 12 | 7 | - | - |
| 13 | 11 | - | - |
| 14 | 8 | - | - |
| 15 | 14 | - | - |

**Recent Trend:**
- Last 5 plans: -
- Trend: -

*Updated after each plan completion*
**Per-Plan Metrics:**

| Plan | Duration | Tasks | Files |
|------|----------|-------|-------|
| Phase 1 P01 | 5 min | 3 tasks | 13 files |
| Phase 1 P02 | 29 min | 3 tasks | 7 files |
| Phase 1 P03 | 20 min | 2 tasks | 5 files |
| Phase 1 P04 | 15 min | 2 tasks | 5 files |
| Phase 1 P05 | 40 min | 3 tasks | 20 files |
| Phase 02 P01 | 12 min | 3 tasks | 24 files |
| Phase 02 P02 | 18 min | 3 tasks | 14 files |
| Phase 02 P03 | 25 min | 3 tasks | 18 files |
| Phase 02 P04 | 12 min | 3 tasks | 22 files |
| Phase 03.3 P01 | 35min | 2 tasks | 7 files |
| Phase 03.3 P02 | 3h | 3 tasks | 10 files |
| Phase 09 P01 | 50min | 2 tasks | 16 files |
| Phase 09 P02 | 35min | 3 tasks | 8 files |
| Phase 09 P04 | 45min | 3 tasks | 11 files |
| Phase 09 P03 | 70min | 3 tasks | 7 files |
| Phase 09 P05 | 40min | 3 tasks | 5 files |
| Phase 10 P01 | 55 min | 3 tasks | 3 files |
| Phase 10 P02 | 25 min | 2 tasks | 2 files |
| Phase 10 P03 | 45min | 3 tasks | 6 files |
| Phase 08 P03 | 73min | 4 tasks | 8 files |
| Phase 09 P06 | 50min | 3 tasks | 6 files |
| Phase 13 P01 | 38min | 2 tasks | 20 files |
| Phase 13 P03 | 30min | 2 tasks | 2 files |
| Phase 13 P02 | 75min | 3 tasks | 12 files |
| Phase 13 P04 | 60min | 2 tasks | 6 files |
| Phase 13 P05 | 45min | 2 tasks | 12 files |
| Phase 13 P06 | 75 min | 2 tasks | 20 files |
| Phase 13 P07 | about 70 min | 2 tasks | 7 files |
| Phase 13 P11 | 45 min | 2 tasks | 12 files |
| Phase 13 P08 | 3h | 2 tasks | 10 files |
| Phase 13 P09 | 6h | 2 tasks | 14 files |
| Phase 13 P10 | 65min | 3 tasks | 22 files |
| Phase 15 P01 | 8min | 3 tasks | 4 files |
| Phase 15 P03 | 31min | 3 tasks | 5 files |
| Phase 15 P04 | 25 min | 2 tasks | 3 files |
| Phase 15 P05 | 18 min | 3 tasks | 4 files |
| Phase 15 P06 | 20min | 2 tasks | 4 files |
| Phase 15 P09 | 35 min | 3 tasks | 5 files |
| Phase 15 P07 | 38min | 3 tasks | 5 files |
| Phase 15 P08 | 12 min | 2 tasks | 1 files |
| Phase 15 P10 | 50 min | 3 tasks | 5 files |
| Phase 15 P13 | 15min | 3 tasks | 4 files |
| Phase 15 P11 | about 4 h | 3 tasks | 16 files |
| Phase 15 P12 | 10min | 2 tasks | 1 files |
| Phase 15 P14 | 57 min | 3 tasks | 6 files |
| Phase 16 P01 | 20 min | 2 tasks | 4 files |
| Phase 16 P03 | 32 min | 3 tasks | 4 files |
| Phase 16 P04 | 264 min (16-04c) | 3 tasks | 7 files |
| Phase 16 P06 | 25 min | 2 tasks | 2 files |
| Phase 16 P05 | 50 min | 3 tasks | 7 files |
| Phase 16 P07 | 90 min | 3 tasks | 4 files |

## Accumulated Context

### Decisions

Decisions are logged in PROJECT.md Key Decisions table.
Recent decisions affecting current work:

- [v1.2 Roadmap]: Seven phases, 11 to 17: measurement first (11), then lazy durability (12) before direct mode (13), because a durable put adds about 110 ms to every direct miss. Peer fetch (14) and Rust/cold build (15) need only 11 and 12. Direct mode goes on by default and the speed matrix is measured in 16. Peer-shared manifests come last (17), only after local verify is clean
- [v1.2 Roadmap]: Direct mode is split in two phases: local direct mode with its switch, tests and verify mode (13); the verify runs on abseil, SQLite and clang2rust, the default flip, DIR-08 and the matrix (16). DIR-06 (other folder) is in 13, because DIR-03 already tests a second folder
- [v1.2 Roadmap]: Rust (RUST-*) and cold build (COLD-*) are one phase (15). Each item is fixed only where the Phase 11 profile shows a cause; a measured "no cause" or "noise" closes it
- [Owner 2026-12-25]: CORE-05 is relaxed for the index under SIGKILL (research option B): an acknowledged put can lose its index entry, which is then a miss; no wrong or partial bytes; losses are counted and documented (DUR-03)
- [Owner 2026-12-25]: Direct mode stays off by default until verify shows zero mismatches on abseil, SQLite and clang2rust (DIR-02)
- [Owner 2026-12-25]: Direct-mode manifests are local first; peers get them only in Phase 17, get-only and merged on receive (PEER-04)
- [Owner 2026-12-25]: Output clone and hard link are deferred (OUT-01); the fork's static digest memo moves into an owned type (DIR-07); the sync default per OS waits for measured numbers, Linux included (DUR-04)
- [v1.1 Roadmap]: Five phases, 6 to 10, in the order of the research: tests in isolation with the sccache C/C++ path, setup, measurement on a real CMake project, the ccache path (spike first), then faults and docs. The test harness (HARN) is a part of Phase 6, not a phase of its own
- [v1.1 Roadmap]: Measurement (Phase 8) comes before the ccache path (Phase 9); its result tells how much the ccache path is worth
- [Owner 2026-12-21]: Debug info is relative and shared: for C/C++, slicecache adds `-ffile-prefix-map=<root>=.` for both spellings of the root and uses the project root as the basedir (same rule as D-10). This replaces the research advice "do not inject by default" (SUMMARY.md, Conflicts 5 and 6)
- [Owner 2026-12-21]: CUDA is deferred (CUDA-01): no Linux host with the toolkit, and nothing shows that nvcc works with our storage
- [Owner 2026-12-21]: sccache before ccache: the clang2rust project needs the sccache C/C++ path ASAP. Order is 6+7 (parallel) -> release 0.4.0 -> 8 (also measured on clang2rust) -> 10 (sccache part) -> 9
- [Owner 2026-12-21]: root override variable is SLICECACHE_PROJECT_ROOT; setup edits the shell profile by default with a marked line that --off removes; env file ~/.local/share/slicecache/env.sh

From v1.0:

- [Roadmap]: Offline aged-cache measurement comes first; it needs no daemon or network and can change the design
- [Roadmap]: libp2p (QUIC, TCP fallback) for v1, with mDNS, rendezvous and Kademlia behind `Discovery`; this replaces research's "TCP for the spike, iroh later"
- [Roadmap]: All discovery methods land before the spike; v1 has no static peer list, so rendezvous and Kademlia bootstrap are the config-addressed fallback if mDNS fails on the LAN
- [Roadmap]: Phase 1 bench calls the pinned SliceFS crates directly; the `ChunkStore` adapter (CORE-03) is built in Phase 2
- [Phase 1]: Accounting fields E, F, G are signed (i64) so a negative value fails an identity instead of panicking
- [Phase 1]: check_store_path resolves the nearest existing ancestor of --store, so a not-yet-created store inside the cache is refused
- [Phase 1]: [Phase 1] Fill uses persistent target/ between commits; range is 20 first-parent develop commits ending 7cc309de (tree equals v2.7.0), not main
- [Phase 1]: [Phase 1] Measurement scripts run sccache only on dedicated ports (4297, 4301, 4302) and delete only under ~/slicecache-measure; aged cache stays read-only
- [Phase 1]: Decoded-mode ratios keep orig_bytes as denominator; whole_entry_dups_canonical is an extra column beside the BLAKE3-of-bytes figure; decode_limits are recorded in the JSON
- [Phase 1]: MEAS-04: same commit built twice gives 249/387 byte-identical sccache entries; all 138 differing entries differ only in zip member order (same members, same stored bytes)
- [Phase 1]: compare verdict order_only requires equal per-member unix modes; otherwise header_only
- [Phase 1]: Aged matrix runs used --jobs 2; fresh runs used 4. parallel_jobs is recorded in each run file.
- [Phase 1]: tool_tree is identical in all 13 runs (9e4c7f73); tool_git_sha differs between fresh (8afa9f2) and aged (b931141) because only scripts and JSON were committed between them.
- [Phase 1]: Phase 1 result: decoded mode is 19.1% smaller than raw on the aged cache and 10.9% smaller on the fresh cache at 4/8/32; 4/8/32 is within 1.2% of the smallest profile in all four cases.
- [Phase 02]: StoreFolder::default_socket takes a path, because a client finds the socket without a lock on the folder
- [Phase 02]: The daemon checks the socket path and its folder before it makes anything (check_private)
- [Phase 02]: CORE-01 and CORE-02 stay open after 02-01: Clock and network traits come in 02-02, environment and TOML in 02-04
- [Phase 02]: Group commit: one task takes all queued puts, then syncs, then writes the index; an item of another store epoch is an error
- [Phase 02]: A get reads the whole entry one time before the first byte, so a late fault is a miss; entries over 1 MiB are read two times
- [Phase 02]: After SIGTERM open requests have 5 s on the injected clock, then the daemon ends them
- [Phase 02]: A store sync counts only when its handle is still in use after the flush; a reopen holds the lock from the pack list to the swap
- [Phase 02]: Each write, sync or renewal error makes the store open again on the next write; each damaged root does it at most one time
- [Phase 02]: store.json is format 1; a folder with other files and no header is refused and not changed
- [Phase 02]: The whole config file must be valid, also when a flag or a variable replaces the wrong value
- [Phase 02]: An empty or relative HOME counts as absent, like the XDG variables
- [Phase 02]: Bytes on disk in the stats is the allocated space of chunks/ and index.redb, read at each call
- [Phase 03.3]: D-09: a worktree is another machine. slicecache sets SCCACHE_BASEDIRS to the cwd and keeps every env! value in the key except OUT_DIR (upstream strips that one). The remap, oso prefix and store guard of plans 03.3-01/02 are dropped (tag attempt/remap-folders)
- [Phase 03.3]: Link records name a path by role (the longest basedir that holds the cwd, or the build root), whichever is longest; a record path left absolute in another basedir counts as changed
- [Phase 03.3]: D-10: proc-macro compiles get --remap-path-prefix when basedirs are set (their keys do not change)
- [Phase 09]: CRSH socket of a store owner: /tmp/slicecache-<uid>/<store hash>.crsh, from the store path only
- [Phase 10]: 10-01: all 8 sccache-path fault tests green at HEAD; no product fix needed
- [Phase 10]: ccache fault tests check ccache's own remote_storage_timeout counter (must stay 0) for the 10 s data-timeout; wall-clock limits get 5 s for a loaded machine
- [Phase 10]: ccache test references compile the same line through ccache with no remote storage (GCC records ccache's -fdiagnostics-urls flag)
- [Phase 10]: ccache test sandboxes set XDG_RUNTIME_DIR so the helper endpoint is in the sandbox
- [Phase 08]: Phase 8 verdict: finish Phase 9 as planned, no larger; C/C++ chunk dedup pays only across versions, second folder and peer work (peer 0.16 of entry bytes)
- [Phase 08]: clang2rust on Linux (D-28) not measured, by the time rule of the 08-03 run; Linux stays abseil only
- [Phase 09]: 09-06: the ccache arm follows docs/cpp.md (base_dir plus -ffile-prefix-map, hash_dir at its default), not CCACHE_NOHASHDIR
- [Phase 09]: 09-06: ccache-cold/-warm/-folder run ccache with slicecache storage; the stock ccache single steps are ccache-ref-cold/-warm/-folder
- [Phase 13]: direct_mode is a no-flag setting read by the sccache server at start; it is in SERVER_SETTINGS
- [Phase 13]: Direct counters live in slicecache-sccache and reach slicecache stats through the Counted wrapper
- [Phase 13]: A direct entry waits in a bounded pending map (1024) until its result is stored or found; one ordered writer stores it
- [Phase 13]: 13-03: LocalDirect at the composition root keeps sccache-direct local (no peer candidates, no offer); the engine owns it, it keeps a Weak of the engine
- [Phase 13]: 13-02: the -MQ target of a restored .d is quoted as Clang and GCC quote it, not as ccache escapes it, so a hit writes the bytes the compiler writes on a miss
- [Phase 13]: 13-02: the implicit .d (-MD without -MF) is an output for GCC and Clang only
- [Phase 13]: 13-02: an output fault on a direct hit is a miss; a missing object stays a DecompressionFailure, and nothing is written before every object is known
- [Phase 13]: 13-04: dependency flags in the direct key come from the command line the compiler gets; -MD and -MD -MT x.o share a key
- [Phase 13]: 13-04: the working folder enters the direct key through strip_basedirs_from_arg, so clones and out-of-tree build folders keep one key
- [Phase 13]: 13-04: PreprocessorCacheEntry::read refuses a result key that is not 64 lowercase hex digits; any read error is a miss
- [Phase 13]: 13-05: the file digest memo is an owned FileDigests (bound MAX_FILE_DIGESTS, injected FileClock) made in sccache_main::storage and read by the fork through PreprocessorCacheStorage::file_digests; the clock is read before the file
- [Phase 13]: 13-06: DirectOutcome has EntryRefused(rule) for a refusal after the preprocessor; NotAllowed(rule) is only the refusal before the lookup
- [Phase 13]: 13-06: a compile refused before the lookup preprocesses as with direct mode off (-P), so its result key equals the direct-off key
- [Phase 13]: 13-06: direct mode is for GCC and Clang and the languages C, C++, ObjC, ObjC++, assembler-with-cpp only; the allow list is a sorted const table where the longest match wins
- [Phase 13]: 13-07: one scan of the whole text of each file (source and includes, system headers too) refuses direct mode for a time macro, #embed/__has_embed on a directive line, or a non-literal __has_include; the scan is kept with each remembered digest
- [Phase 13]: 13-07: the date and timestamp digest adjustment is gone; all three time macros refuse (only ignore_time_macros, never set by slicecache, turns the time rule off)
- [Phase 13]: 13-07: __has_include or __has_embed in an argument refuses direct mode; ccache's .incbin rule and a quote-or-backslash .include rule run on the preprocessed text
- [Phase 13]: 13-11: BuiltinFolders keeps the -iquote block apart from the angle block; the list holds the user folders that exist, so 13-08 takes user folders from the arguments
- [Phase 13]: 13-11: the -E -v probe gets the preprocessor, common and arch arguments through without_output_files, so it cannot overwrite a .d or diagnostics file
- [Phase 13]: 13-11: a failed -E -v run gives None and is not kept in SearchListMemo; the caller writes no direct entry
- [Phase 13]: 13-11: SccacheStorage::new takes FileDigests and SearchListMemo together as DirectMemos
- [Phase 13]: 13-08: the shadow check takes splits from line markers and from the literal includes of each file, because an include that a guard skips leaves no marker
- [Phase 13]: 13-08: the fallback split matches the normalized and the resolved (canonicalize) folder, because the client's working folder is /private/tmp where -I says /tmp
- [Phase 13]: 13-08: an include outside every basedir that a marker spells relative pins its result to its tree (fixes the 13-04 item)
- [Phase 13]: 13-08: FORMAT_VERSION 4; absent candidates per include, folders stored relative to the working folder, the tree root, or absolute
- [Phase 13]: 13-09: a literal __has_include probe records its folders and answers and is rechecked on every hit (system headers too, FORMAT_VERSION 5)
- [Phase 13]: 13-09: an angle probe in a #define body is recorded only when no identifier of its name can be a macro (parameters, #define names, -D/-U names, -dM predefined macros); quoted, include_next, alias and pasted probe names are rule probe
- [Phase 13]: 13-09: computed includes are read from -dI lines; their digest goes into the result key
- [Phase 13]: 13-09: a header build (PCH) preprocesses with -dD so a macro edit changes the key (bug also in 0.6.0, GCC PCH normal mode)
- [Phase 13]: Verify mode checks every found direct entry (D-02): the compile uses the key of the preprocessor output; verify_direct reaches the fork only with direct_mode on
- [Phase 13]: A verify mismatch removes the direct entry with a one-byte tombstone on the ordered writer (the store has no delete), before the new entry; a remove also drops pending entries of its key
- [Phase 13]: A failed preprocessor for a found entry counts as a verify mismatch; DirectCacheType::Verified { mismatch } is neither a direct hit nor a direct miss in sccache --show-stats
- [Phase 15]: Phase 15 stop rule is pair_verdict in lib.sh: G below -5% is no gap (COLD-01, COLD-02); pairs 1/2/3 with one/mean/median, never more than 3; COLD-02 on wall G alone
- [Phase 15]: Phase 15 rules committed in profile.md (025b164) before any timed build; RUST-02 measures SliceFS, one pair, no cache first; RUST-01 builds no digest cache
- [Phase 15]: 15-03: stock sccache 0.21.0 rebuilt with rustc 1.101.0, the compiler of the slicecache programs
- [Phase 15]: 15-03: the sync stage of a put record includes the pending-log append; in a put burst on a busy disk its p50 can be above 1 ms while puts are lazy (smoke helper row 14.41 ms)
- [Phase 15]: COLD-02: the SQLite ccache cold gap was noise (pair 1, G wall +1.9%); no cause remains; the 2026-12-24 gap came from the immediate put, which DUR-01 removed
- [Phase 15]: RUST-02: dep-info run (5.56% CPU) reported only; file-names run (2.27% estimated CPU) is a gap; RUST-02 stays open
- [Phase 15]: RUST-01: no digest cache; BLAKE3 in the key of the cold row is 0.13% of the CPU
- [Phase 15]: COLD-01: the abseil cold gap was noise (one pair, G cpu -3.6%, G wall -4.0%); the put sync left the wall path with DUR-01
- [Phase 15]: 15-09: COLD_RUST_ROWS is checked before the work folder; the gap-closure rules name the fork commit of 15-07 by role, not by sha
- [Phase 15]: 15-07: a rustc compile that the sccache server runs gets a jobserver of its own with no free token (one job); the build caps concurrent compiles, so each build keeps its -j, also with several builds on one server
- [Phase 15]: 15-07: the fork test reads free tokens with jobserver::Client::available (FIONREAD); try_acquire is Unsupported on a Client::new client in jobserver 0.1.35
- [Phase 15]: 15-08: the programs for the new SliceFS pair (15-10) are in profile-15b with BIN_COMMIT 67d63c8; profile-15 and its bin.env (BIN_COMMIT 89b2258) stay for the old rows
- [Phase 15]: 15-10: RUST-02 stays Pending after the jobserver fix: condition 1 holds (J = 2.68), condition 2 fails (cache write 2.13% of the cold CPU), condition 3 fails (G wall rest +8.08%)
- [Phase 15]: cold-rust-rest is an opt-in pair_verdict mode (COLD_RUST_STOP=rest); old rows keep pair_mode cold-rust and their verdict text
- [Phase 15]: Round 2 runs pair 1 (ba), the edit loop, then pair 2 (ab) and pair 3 (ba) as the G wall rest rule names them
- [Phase 15]: 15-11: sccache socket renamed to <stem>-2.sock (request generation 2) so new clients never send jobserver descriptors to an older server; --stop-server also stops the server at the previous name
- [Phase 15]: 15-12: the programs for the new SliceFS pairs (15-14) are in profile-15c with BIN_COMMIT a80da4b; profile-15 and profile-15b stay for their rows
- [Phase 15]: 15-14: RUST-02 met with 2 SliceFS pairs: J 3.05 and 3.06 (limit 4.2), no rated stage shows a cause, combined G wall rest +3.5% (limit +5%); the one-job rule of 15-07 with the fd passing of 15-11 is the shipped design
- [Phase 16]: 16-01: c-rows direct-hit check stops before the stock steps; the next call goes on with them (as after a row that is not valid)
- [Phase 16]: 16-01: step_run writes .built only after exit 0 with rows; an inner gate refusal with no row removes .started
- [Phase 16]: pair_verdict warm-abseil checks the fill before any pair, also with no pair, so pair_run stops before the gate
- [Phase 16]: verify_verdict gives no verify row when the verify-folder row is missing (pass needs both rows)
- [Phase 16]: smoke-16 refuses a dry run; its socket check uses +26 (rust/sccache-default.sock)
- [Phase 16]: smoke-16 runs its rust steps in <run>/r, so the socket paths fit the profile-16 root (101 of 103 bytes)
- [Phase 16]: 16-04c: keep the -Xarch_x86_64 refusal (fork reads the value as arch-free) and the __has_include refusal (ccache 4.14.3 gives a stale object); the Phase 16 root is profile-16c
- [Phase 16]: 16-06: the upgrade text says the C/C++ cache starts empty one time also with direct mode on in 0.7.0 (direct entry format 7, -dI digest by line number)
- [Phase 16]: 16-05: direct mode is on by default; direct_mode = false or SLICECACHE_DIRECT_MODE=false turns it off
- [Phase 16]: 16-05: the release build of the switch commit is in profile-16c/target-default; profile-16c/bin-default.env names it (BIN_COMMIT 1175b8a)
- [Phase 16]: 16-07: DIR-08 not met after pair 1 (G cpu +96.74%; server CPU 161.37 s against 10.12 s; stock sccache 439 direct hits, slicecache 175); gap item for /gsd-plan-phase 16 --gaps
- [Phase 16]: 16-07: matrix rows in the -16c files (fills of 16-04c there); pair rows in abseil-warm-16.jsonl
- [Phase 16]: 16-04d: verify: pass on smoke-16, SQLite and abseil with binary 46fd50e (fork 9a2f485e, format 8; abseil 436 direct entries, 0 mismatches)
- [Phase 16]: 16-07b: DIR-08 met (G cpu +7.85%, 3 usable pairs, binary 46fd50e); stock ccache and the new stock SQLite rows of profile-16d not shipped; stock rows of the -16c files stay

### Pending Todos


### Blockers/Concerns

- [Phase 12]: Research flag: read the commit and flush order (`reopen`, `begin_collect`) and check SliceFS behaviour after power loss without a sync before the lazy default is set
- [Phase 13]: Research flag: a short experiment on `#embed` in `clang -E` output, the key environment list (`CPATH`, `SDKROOT`) and the PCH flags of the owner's projects before the design; the direct-mode hit rate on abseil and clang2rust is unknown until eligibility is counted
- [Phase 16]: The direct-mode default flip and Phase 17 wait for zero verify mismatches on abseil, SQLite and clang2rust (met 2027-01-01, 16-04c: 0 mismatches on all three)
- [Phase 17]: Research flag: deep. Until TRUST-01 ships, any holder of the group key can write a manifest; a design note on merge and trust comes first
- [v1.2]: Measurement scope is one Mac with one run per row at load 17 to 65; the matrix cannot show a gain under about 10%, so each gain claim needs a same-session A/B
- [Phase 6]: Open for planning: the root detection is a function in the slicecache client, or it comes from a merge of upstream sccache v0.22.0 (`SCCACHE_BASEDIRS_GIT_ROOT`; the dry merge conflicts in `src/compiler/compiler.rs` and `src/compiler/rust.rs`). Both routes must read the path of the source file, not only the cwd. The merge must not block Phase 6 if the client function is used
- [Phase 8]: Chunk dedup for C/C++ entries is a hypothesis until the abseil-cpp runs. Each experiment so far used Apple clang on macOS; the first GCC result comes in Phase 8
- [Phase 9]: Open until the spike (CCH-01): which process hosts and starts the store owner when only ccache runs; `crsh:` or `helper=` in `remote_storage`; `err` or `noop` for a fault; whether a `put` replaces an entry; which capabilities the greeting lists. Until the decision, setup must not start the daemon silently
- [Phase 5]: The two machines were the OrbStack machines `slicecache-a` and `slicecache-b` (user, 2026-12-19). Wi-Fi and the macOS Local Network permission stay untested
- [Milestone 1]: Entries are unsigned (trust is v2); use only on a trusted LAN
- [Roadmap]: Research measurement-hygiene items are not v1 requirements, so not success criteria: commit script and raw output, measurement plan before the run, hit-count gate before timing, 5+ runs with median and spread, byte-diff of non-identical entries, written design decision. Add as requirements if wanted
- Phase 16 plan 04 done (16-04c, profile-16c, BIN fc89176): smoke-16, SQLite, abseil and clang2rust say verify: pass (0 mismatches). Plan 16-05 can start. The Phase 16 root is $HOME/slicecache-measure/profile-16c, not profile-16: the work folders c-sqlite, c-abseil, c-clang2rust (stores, verify-verdict.txt, .copied markers) and the staging rows rows/matrix/*-16.jsonl are there (docs copies *-16c.jsonl). Plans 16-05, 16-07 and 16-08 name profile-16 in their preconditions and PROFILE_ROOT: read profile-16c instead (16-04-SUMMARY.md, 16-04c, "For plans 16-05 to 16-08"). Do not remove these folders.
- DIR-08 met on abseil in round 4 (16-07b, binary 46fd50e, profile-16d): G cpu +7.85% (median of 3 pairs; round 1 of 16-07 was +96.74%). The Phase 16 root is now $HOME/slicecache-measure/profile-16d (env files bin-verify.env and bin-default.env, driver run.sh); matrix rows per 16-07-SUMMARY 16-07b table
- [Phase 16]: clang2rust verify run with binary 46fd50e is not done (cannot end before 00:00 on 2027-01-01); run it after 06:00 on 2027-01-02: profile-16d/run.sh bin-verify.env c-verify-clang2rust c-verify PROJECT=clang2rust (16-04-SUMMARY 16-04d). Plan 16-08 Task 1 (clang2rust matrix rows, open) uses its fill; the SliceFS rows of 16-08 Task 2 keep binary 1175b8a

### Roadmap Evolution

- Phase 03.3 inserted after Phase 3: Cache keys by file hashes, not by folder: worktrees, clones and other home folders share entries (user request 2026-12-20)
- v1.1 roadmap created 2026-12-21: Phases 6 to 10 map all 20 v1.1 requirements; CUDA-01, CPP-06 and CPP-07 stay future requirements
- v1.2 roadmap created 2026-12-25: Phases 11 to 17 map all 25 v1.2 requirements; OUT-01, RUST-03, SPIKE-01 and CPATH-06 stay future requirements

## Deferred Items

Items acknowledged and deferred at milestone close, most recent first:

| Category | Item | Status | Deferred At | Milestone |
|----------|------|--------|-------------|-----------|
| *(none)* | | | | |

## Session Continuity

Last session: 2027-01-02T07:08:34.878Z
Stopped at: Gap round 4 done (16-04d, 16-07b); next: clang2rust c-verify in profile-16d after 06:00
Resume file: None

### Quick Tasks Completed

| # | Description | Date | Directory |
|---|-------------|------|-----------|
| 261221-fcy | Do not share a crate that keeps its OUT_DIR as data | 2026-12-21 | [261221-fcy](./quick/261221-fcy-do-not-share-a-crate-that-keeps-its-out-/) |
| 261221-lto | Check bitcode for OUT_DIR, keep recache per checkout | 2026-12-21 | [261221-lto](./quick/261221-lto-check-bitcode-for-out-dir-keep-recache-per-checkout/) |
| 20261222 | Default size limit follows the free disk space | 2026-12-22 | [20261222](./quick/20261222-size-limit-by-free-space/) |
| 20261223 | Two v1.1 audit findings: ccache setup text, helper server settings | 2026-12-23 | [20261223](./quick/20261223-audit-fixes/) |
| 20261224 | README tables from the apples-to-apples matrix | 2026-12-24 | [20261224](./quick/20261224-apples-to-apples/) |

## Operator Next Steps


- Plan Phase 11 with /gsd-plan-phase 11 (or /gsd-discuss-phase 11 first)
