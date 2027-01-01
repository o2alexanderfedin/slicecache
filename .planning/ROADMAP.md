# Roadmap: slicecache

## Milestones

- ✅ **v1.0 Measurement Spike** — Phases 1-5 (shipped 2026-12-21) — [archive](milestones/v1.0-ROADMAP.md)
- ✅ **v1.1 C/C++ Support** — Phases 6-10 (shipped 2026-12-25, release 0.5.0) — [archive](milestones/v1.1-ROADMAP.md)
- 🚧 **v1.2 Speed** — Phases 11-17 (in progress)

## Phases

<details>
<summary>✅ v1.0 Measurement Spike (Phases 1-5) — SHIPPED 2026-12-21</summary>

- [x] Phase 1: Aged-Cache Dedup Measurement (5/5 plans) — completed 2026-12-18
- [x] Phase 01.1: Target Folder Sharing Test (INSERTED) — completed 2026-12-18
- [x] Phase 2: Local Cache Daemon (4/4 plans) — completed 2026-12-19
- [x] Phase 02.1: Share Target Command (INSERTED, 1/1 plan) — completed 2026-12-19
- [x] Phase 3: Single-Machine sccache Cache — completed 2026-12-21
- [x] Phase 03.1: Cache Test Programs (INSERTED, 1/1 plan) — completed 2026-12-19
- [x] Phase 03.2: Size Limit (INSERTED, 1/1 plan) — completed 2026-12-19
- [x] Phase 03.3: Share Across Folders (INSERTED, 2/2 plans) — completed 2026-12-21
- [x] Phase 4: libp2p Peer Exchange (1/1 plan) — completed 2026-12-19
- [x] Phase 04.1: Simple Setup (INSERTED, 1/1 plan) — completed 2026-12-19
- [x] Phase 5: Two-Machine LAN Spike (1/1 plan) — completed 2026-12-19

Audit: [v1.0-MILESTONE-AUDIT.md](milestones/v1.0-MILESTONE-AUDIT.md) (tech_debt: 32/38 met, 6 partial, no blocker).

</details>

<details>
<summary>✅ v1.1 C/C++ Support (Phases 6-10) — SHIPPED 2026-12-25</summary>

- [x] Phase 6: C/C++ Through the Linked sccache (3/3 plans) — completed 2026-12-21
- [x] Phase 7: C/C++ Launcher Setup (2/2 plans) — completed 2026-12-21
- [x] Phase 8: Real CMake Project Measurement (3/3 plans) — completed 2026-12-23
- [x] Phase 8.1: C/C++ Path Defines Across Folders (INSERTED, 3/3 plans) — completed 2026-12-23
- [x] Phase 9: ccache Storage Helper (6/6 plans) — completed 2026-12-23
- [x] Phase 10: Faults and Documentation (3/3 plans) — completed 2026-12-23

Audit: [v1.1-MILESTONE-AUDIT.md](milestones/v1.1-MILESTONE-AUDIT.md) (passed: 24/24 counted requirements).

</details>

### 🚧 v1.2 Speed (In Progress)

**Milestone Goal:** Make slicecache much faster on cache hits and on misses, for C/C++ and Rust, with no loss of correctness. The main work is direct mode: a C/C++ hit that does not run the preprocessor, as in stock sccache and ccache. Measurement comes first, and a speed gain counts only if the speed matrix shows it at default settings. Output clone and hard link are deferred (OUT-01).

- [x] **Phase 11: Measurement and Profile** - A timing harness with stages; the abseil cold gap, the clang2rust large-entry hit and the Rust hit are explained (completed 2026-12-27)
- [x] **Phase 12: Lazy Durability** - A put answers before the disk sync; a stop syncs first; a crash can lose an entry but never serve wrong bytes (completed 2026-12-28)
- [x] **Phase 13: Local Direct Mode** - A C/C++ hit skips the preprocessor on the same machine, behind a switch, with correctness tests and a verify mode (completed 2026-12-29)
- [x] **Phase 14: Peer Fetch Path** - A peer hit reaches the compiler before the local sync; no double write or double check; a deadline and a breaker per peer (completed 2026-12-30)
- [x] **Phase 15: Rust and Cold Build** - Fix the causes that the profile found for Rust hits and for cold builds, or show that they are noise (completed 2026-12-31)
- [ ] **Phase 16: Direct Mode by Default and Speed Matrix** - Verify shows zero mismatches, direct mode goes on by default, and the matrix proves the gains
- [ ] **Phase 17: Peer-Shared Manifests** - A new machine gets direct-mode manifests from its peers; a bad manifest can never give a wrong object

## Phase Details

### Phase 11: Measurement and Profile

**Goal**: The owner can see where slicecache spends its time on a hit, a miss and a cold build, with numbers that can be trusted, before any speed work starts.
**Depends on**: Phase 10 (v1.1: both C/C++ paths and the speed matrix in `docs/measurements/matrix`)
**Requirements**: MEAS-01, MEAS-02, MEAS-03, MEAS-04
**Success Criteria** (what must be TRUE):
  1. One harness command runs a build and reports the server's own CPU, the client CPU, the compiler CPU and the wall time. It splits each hit and each miss into key, lookup, read, write, sync and peer stages
  2. The harness marks a row as not valid when the load rules in the docs do not hold
  3. The abseil cold build runs on a quiet machine, in turn with stock sccache. The report says if the gap (1,790 s against 1,492 s CPU; 563 s against 370 s wall) repeats, and it names the cause or shows that the gap is noise
  4. The clang2rust warm hit (about 1.23 s of server time for an entry of about 16 MiB) is split into read, check, decode and write times
  5. The Rust warm hit on SliceFS is split into dep-info runs, input hashing and store time

**Plans**: 7/7 plans complete

Plans:
- [x] 11-01-PLAN.md — Stage records: `SLICECACHE_TIMINGS` writer, injected `Timings` part, get lookup and read (tracer)
- [x] 11-02-PLAN.md — Stage records: body, peer, write and sync stages and all outcomes
- [x] 11-03-PLAN.md — Fork stage log lines and `slicecache-measure profile-build` (log join, CPU split, sample split)
- [x] 11-04-PLAN.md — Load rule, measurement gate, client CPU wrapper, method and decision rule in docs/measurements/profile.md
- [x] 11-05-PLAN.md — Harness profile mode, hit-set steps, `profile.sh` driver, tiny smoke run
- [x] 11-06-PLAN.md — The one abseil cold pair and its verdict (MEAS-02)
- [x] 11-07-PLAN.md — Warm clang2rust hit set and warm SliceFS build, with their splits (MEAS-03, MEAS-04)

**Notes**: Run only the builds that the plan needs. The Linux `fsync` measurement belongs to Phase 12 (DUR-04).

### Phase 12: Lazy Durability

**Goal**: A miss and a peer hit no longer wait for the disk sync. A crash can lose an entry, but slicecache never serves wrong or partial bytes.
**Depends on**: Phase 11
**Requirements**: DUR-01, DUR-02, DUR-03, DUR-04
**Success Criteria** (what must be TRUE):
  1. A put answers the compiler before the disk sync. The sync runs later in a batch. A get of the new entry before the sync ends is a hit with the correct bytes
  2. The Phase 11 harness shows no sync wait in the wall time of a miss
  3. After a graceful stop or restart of the daemon, every acknowledged put is a hit
  4. After SIGKILL during a series of puts, each acknowledged key is a hit with the bytes of an acknowledged put of that key, or a miss. No get returns wrong or partial bytes. The daemon counts the lost entries, and the docs state the rule
  5. The sync mode is set in the config. The default is lazy on every OS (owner decision 2026-12-27), and Linux `fsync` is measured before its default is set

**Plans**: 7/7 plans complete

Plans:
- [x] 12-01-PLAN.md — Lazy mode end to end: settings, pending map, lazy loop, read before the sync, SIGTERM drain (tracer); batch rules and back-pressure
- [x] 12-02-PLAN.md — `fsync-bench.py`, the gated Linux (OrbStack) and macOS sync measurements, and the per-OS decision lines in docs/measurements/durability.md
- [x] 12-03-PLAN.md — Lazy reads and peer copies, stop with a full drain, `commit_now`, `Drop for Engine`, commit before a collection, the rule per reopen cause
- [x] 12-04-PLAN.md — Pending log (`PendingLog` trait, file part), the loss count at the start, `lost_puts` and `pending_puts` in stats
- [x] 12-05-PLAN.md — The sccache server keeps lazy puts at `--stop-server` and at its idle end; immediate mode pinned in every test harness
- [x] 12-06-PLAN.md — SliceFS crash tests, real SIGKILL tests (whole loss, never wrong bytes, counted), docs/durability.md
- [x] 12-07-PLAN.md — The default per OS from the measured numbers, README rows, and the gated miss check with the stage records

**Notes**: Owner decision of 2026-12-25: CORE-05 is relaxed for the index under SIGKILL (an acknowledged put can lose its index entry; it is then a miss). redb `Durability::None` is not used for acknowledged puts. Research flag: read the commit and flush order (`reopen`, `begin_collect`) and check SliceFS behaviour after power loss without a sync.

### Phase 13: Local Direct Mode

**Goal**: On the same machine, a C/C++ hit skips the preprocessor, as in stock sccache and ccache. No direct hit gives a wrong object, and a verify mode shows any mismatch.
**Depends on**: Phase 12 (a direct put must not add the sync wait to each miss)
**Requirements**: DIR-01, DIR-03, DIR-04, DIR-05, DIR-06, DIR-07
**Success Criteria** (what must be TRUE):
  1. With the direct-mode switch on, a second compile of an unchanged C/C++ file is a hit with no preprocessor run. The switch is off by default. A fault in the direct get or put is a miss and never fails the build
  2. A direct-mode entry made in one folder is a direct hit when the project is in another folder on the same machine. After the hit, the `.d` file names the headers of the current folder and the correct target, also with a changed `-MT`, and `ninja -n` and `make -q` report no work
  3. Tests show no wrong hit when a new header shadows an old one in the search path, when a file uses `#embed` or `__has_include`, when a PCH flag changes, and when `__TIME__` or `__DATE__` is used
  4. With verify mode on, slicecache preprocesses every direct hit (owner decision 2026-12-28), compares the result key, and reports and counts every mismatch
  5. The fork's file digest memo is an owned value that the composition root injects. No static holds it

**Plans**: 11/11 plans complete (waves 1-10; 13-11 runs in wave 7, before 13-08)

Plans:
- [x] 13-01-PLAN.md — Direct mode end to end behind `direct_mode`: storage methods, entry written after its result is stored, a fault is a miss, direct hit with no preprocessor run (tracer); pending map and ordered writer
- [x] 13-02-PLAN.md — Cherry-pick `1287db4b`, `.d` target rewrite, implicit `-MF`, a lost `.d` is a miss; direct hits in another folder with `make -q` and `ninja -n` clean
- [x] 13-03-PLAN.md — Direct entries stay local: the `sccache-direct` namespace is never asked of or offered to peers
- [x] 13-04-PLAN.md — Direct key: one env list (with `DEVELOPER_DIR`, `SOURCE_DATE_EPOCH`), working folder, dependency flag names, no timestamps, `FORMAT_VERSION` 3 with a golden test
- [x] 13-05-PLAN.md — The fork's file digest memo as an owned `FileDigests` with an injected clock, made at the composition root
- [x] 13-06-PLAN.md — Direct outcome counters in `slicecache stats`; one decision function; PCH/module allow list, implicit PCH, time macros in arguments
- [x] 13-07-PLAN.md — Text rules: time macros, `#embed`, `__has_embed`, `.incbin`, non-literal `__has_include` give no direct hit; system headers stay direct
- [x] 13-08-PLAN.md — Shadow check: search list from the arguments, forced includes and the built-in folders, absent earlier candidates checked on each hit
- [x] 13-09-PLAN.md — Literal `__has_include` and `__has_include_next` probes recorded and checked on each hit, system headers too
- [x] 13-10-PLAN.md — Verify mode (`verify_direct`): every hit checked against the preprocessor, mismatch removes the entry, is logged and counted
- [x] 13-11-PLAN.md — Built-in include folders from one `-E -v` run, in an owned `SearchListMemo` made at the composition root

**Notes**: Upstream `1287db4b` is cherry-picked for the `.d` file. The direct entry is written only after its result is stored. PCH and module flags use an allow list. Research flag: a short experiment on `#embed` in `clang -E` output, the key environment list (`CPATH`, `SDKROOT`) and the PCH flags of the owner's projects comes before the design.

### Phase 14: Peer Fetch Path

**Goal**: A hit from a peer reaches the compiler fast, and a slow or frozen peer cannot hold up a build.
**Depends on**: Phase 12 (same `commit.rs`, `fetch.rs` and `engine.rs` code; do the two phases in order, not in parallel)
**Requirements**: PEER-01, PEER-02, PEER-03
**Success Criteria** (what must be TRUE):
  1. A peer hit is given to the compiler before the local commit and sync end
  2. A fetched chunk that the store already has is not written again. Each fetched chunk is checked by its hash one time. A bad chunk is still rejected and counted
  3. A slow or frozen peer adds at most its deadline to any build step. After repeated faults, a circuit breaker skips that peer for a time, and a test on the virtual clock shows it (closes RES-02)

**Plans**: 8/8 plans complete (waves 1-5)

Plans:
- [x] 14-01-PLAN.md — Tracer: a fetch with no answer ends at `FETCH_CEILING` and shows as "peer timeouts" in `slicecache stats`; then `PeerCounters` from the composition root through `Parts`; four peer counts
- [x] 14-02-PLAN.md — One duplex connection per pair (test), libp2p ping closes a dead connection, dormant members dialed on demand, one retry on a closed connection
- [x] 14-03-PLAN.md — Fork `--show-stats` peer lines from the same counters (zero baseline); docs mapping table and the meaning of "connected"
- [x] 14-04-PLAN.md — Idle close (15 min) and LRU eviction (64 peers) on the injected clock; hard limit of 256 connections
- [x] 14-05-PLAN.md — `BlobWriter::local_len` / `push_known`: one verified read and a link by id for local chunks, one hash for fetched chunks; SliceFS collection safety; SliceFS follow-up issue
- [x] 14-06-PLAN.md — A peer copy is served from its root after one window, in both modes; immediate-mode copy commit in the background
- [x] 14-07-PLAN.md — `PeerHealth`: adaptive find and fetch deadlines, skip after 3 faults, doubling skip with a cap, probe; docs
- [x] 14-08-PLAN.md — Fail over at once: keep every offer and the writer; B2 and B4 bounds; direct-namespace regression test; docs; two-machine checkpoint
**Notes**: On a miss, direct-mode manifest lookups stay local. A collection that runs during a copy must not break the per-chunk check.

### Phase 15: Rust and Cold Build

**Goal**: A Rust build and a cold C/C++ build cost less over no cache, where the profile of Phase 11 shows a cause.
**Depends on**: Phase 11 (MEAS-02, MEAS-04), Phase 12 (DUR-01)
**Requirements**: RUST-01, RUST-02, COLD-01, COLD-02
**Success Criteria** (what must be TRUE):
  1. The cause of the abseil cold gap that MEAS-02 named is fixed, and a cold row shows that the gap is gone. Or the matrix shows that the gap is noise
  2. The ccache-path cold wall time (59 s against 29.6 s for stock ccache) is measured again with lazy puts. A cause that remains is fixed, or the report shows that no cause remains
  3. The Rust cold-build overhead over no cache (+26% CPU on 41 small crates) is measured on SliceFS, and each stage that shows a cause is reduced
  4. If MEAS-04 shows input hashing as a real cost, Rust input digests are reused by file identity (size, mtime, inode) with the racy-timestamp rule, and a file that `include_str!` reads, edited to the same size, is still a miss. If MEAS-04 does not show it, the report gives the numbers and no cache is built

**Plans**: 14/14 plans complete

Plans:
- [x] 15-01-PLAN.md — Pair driver and stop rule: `pair_verdict`, modes cold-ccache, cold-abseil, cold-rust, tests, Phase 15 rules in profile.md (tracer; wave 1)
- [x] 15-02-PLAN.md — Untimed builds: release slicecache 0.7.0 and stock sccache 0.21.0 with symbols in a fixed folder, bin.env (wave 1)
- [x] 15-03-PLAN.md — Arm fixes: ccache helper facts and record check, profiled no-cache Rust arm, one pair smoke run on tiny projects (wave 2)
- [x] 15-04-PLAN.md — COLD-02: SQLite ccache cold pairs by the stop rule, hypotheses H1 to H7, verdict (wave 3)
- [x] 15-05-PLAN.md — RUST-02 and RUST-01: one SliceFS pair, stage table and causes, MEAS-04 numbers, no digest cache (wave 4)
- [x] 15-06-PLAN.md — COLD-01: abseil cold pairs by the stop rule, verdict and cause (wave 5)
- [x] 15-07-PLAN.md — Gap RUST-02: fork fix, each rustc of the server gets one job of the build (own jobserver, no free token), tests on macOS and Linux, pointer bump (gap closure; wave 1)
- [x] 15-08-PLAN.md — Gap RUST-02: untimed release build of the fix commit, bin.env in profile-15b (gap closure; wave 2)
- [x] 15-09-PLAN.md — Gap RUST-02: COLD_RUST_ROWS for profile.sh cold-rust, edit-loop steps and mode edit-rust with tests, gap-closure rules in profile.md before the pair (J, wall rule, fallback design) (gap closure; wave 2)
- [x] 15-10-PLAN.md — Gap RUST-02: one new SliceFS pair and one edit-loop run per arm, conditions J, stage rule and wall rule, report, RUST-02 status (gap closure; wave 3)
- [x] 15-11-PLAN.md — Gap RUST-02 round 2: fork, the client sends cargo's jobserver descriptors with the compile (SCM_RIGHTS), the rustc of the server uses them, one-job fallback, tests on macOS and Linux, pointer bump (gap closure; wave 1)
- [x] 15-12-PLAN.md — Gap RUST-02 round 2: untimed release build of the fd-passing commit, bin.env in profile-15c (gap closure; wave 2)
- [x] 15-13-PLAN.md — Gap RUST-02 round 2: stop rule on G wall rest (COLD_RUST_STOP=rest, up to 3 pairs), round-2 order in the stub harness, round-2 rules in profile.md before the pairs (gap closure; wave 2)
- [x] 15-14-PLAN.md — Gap RUST-02 round 2: 1 to 3 SliceFS pairs and the edit loop, conditions J, stage rule (SliceFS store work reported only) and stop rule, report, RUST-02 status (gap closure; wave 3)
**Notes**: No persisted dep-info memo (RUST-03 is a future requirement) and no Rust direct mode.

### Phase 16: Direct Mode by Default and Speed Matrix

**Goal**: Direct mode is on by default after verify shows no mismatch on the owner's builds, and the speed matrix proves the gains of the milestone at default settings.
**Depends on**: Phase 13, Phase 15
**Requirements**: DIR-02, DIR-08, MEAS-05
**Success Criteria** (what must be TRUE):
  1. Verify mode runs on full builds of abseil, SQLite and clang2rust and reports zero mismatches. Each mismatch found first gets a test and a fix. Only then is direct mode on by default, and the switch can still turn it off
  2. On abseil with a full cache, slicecache CPU is at most stock sccache's CPU plus 10%
  3. The speed matrix has direct-mode and lazy-put rows for abseil, SQLite, clang2rust and SliceFS, with CPU and wall time, against stock ccache and sccache at default settings
  4. Each new row passes the row rules of Phase 11, and no arm uses a ccache sloppiness option or any other setting that is not the default

**Plans**: 4/9 plans executed

Plans:
- [x] 16-01-PLAN.md — Harness knobs DIRECT, VERIFY and STORE_LIMIT in the sandbox config, step default-warm, resumable step list and the modes c-verify, c-rows and rust-rows, tests (tracer; wave 1)
- [x] 16-02-PLAN.md — Untimed release build before the switch (the verify binary), bin-verify.env in profile-16 (wave 1)
- [x] 16-03-PLAN.md — DIR-08 pair mode warm-abseil and its stop rule, verify_verdict, smoke-16, Phase 16 rules in profile.md before any timed build (tracer; wave 2)
- [x] 16-04-PLAN.md — Verify sessions: smoke, then fill, verify warm and verify folder on SQLite, abseil and clang2rust (C2R_TESTS=OFF); the fills are the matrix cold rows; a mismatch becomes a gap (wave 3)
- [ ] 16-05-PLAN.md — Default switch: direct mode on by default, CppSandbox pin plus a test of the real default, docs/setup.md, release build of the switch commit (tracer; wave 4)
- [ ] 16-06-PLAN.md — docs/cpp.md for the new default and the release notes text: all machines of a group change at the same time (wave 4)
- [ ] 16-07-PLAN.md — SQLite and abseil matrix steps at default settings, DIR-08 warm pairs by the stop rule, DIR-08 result (wave 5)
- [ ] 16-08-PLAN.md — clang2rust matrix steps (second day of its builds) and SliceFS matrix steps (wave 6)
- [ ] 16-09-PLAN.md — Phase 16 sections in the matrix docs, the minimal README table at default settings, the speed line of the release notes (wave 7)
**Notes**: Where it can, one measurement session serves the verify runs, DIR-08 and the matrix rows. With direct mode on, the C/C++ result keys differ from those with it off (the preprocessed text keeps its line markers and the `-dI` lines), so peers with the two settings share no C/C++ results (review 13 IN-01). The default switch must change every machine of a group at the same time, and its release notes must say so.

### Phase 17: Peer-Shared Manifests

**Goal**: A new machine skips the preprocessor on its first build, because it gets direct-mode manifests from its peers. A bad manifest from a peer can never give a wrong object.
**Depends on**: Phase 16 (verify shows zero mismatches and direct mode is on by default), Phase 14 (peer deadlines)
**Requirements**: PEER-04
**Success Criteria** (what must be TRUE):
  1. A machine with an empty cache gets direct hits from the manifests of its peer on its first build of the same commit, with no preprocessor run for those hits
  2. A machine gets manifests from a peer only on a get. It never pushes them, and it merges what it receives
  3. A crafted or broken peer manifest (too many entries, long paths, a bad result key, a path that is not a regular file) is at worst a miss or a verified preprocess, never a wrong object. Each case has a test
  4. The docs say that, until signed entries ship (TRUST-01), each holder of the group key can write a manifest

**Plans**: TBD
**Notes**: Research flag: deep. A design note on merge and trust comes first. If verify in Phase 16 is not clean, this phase waits.

## Progress

**Execution Order:**
Phases execute in numeric order: 11 → 12 → 13 → 14 → 15 → 16 → 17. Phases 14 and 15 need only Phases 11 and 12, so they can move before Phase 13 if needed, but Phase 14 must not run in parallel with Phase 12.

| Phase | Milestone | Plans Complete | Status | Completed |
|-------|-----------|----------------|--------|-----------|
| 11. Measurement and Profile | v1.2 | 7/7 | Complete    | 2026-12-27 |
| 12. Lazy Durability | v1.2 | 7/7 | Complete    | 2026-12-28 |
| 13. Local Direct Mode | v1.2 | 11/11 | Complete    | 2026-12-29 |
| 14. Peer Fetch Path | v1.2 | 8/8 | Complete    | 2026-12-30 |
| 15. Rust and Cold Build | v1.2 | 14/14 | Complete    | 2026-12-31 |
| 16. Direct Mode by Default and Speed Matrix | v1.2 | 4/9 | In Progress | - |
| 17. Peer-Shared Manifests | v1.2 | 0/TBD | Not started | - |
