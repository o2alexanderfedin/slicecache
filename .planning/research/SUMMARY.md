# Project Research Summary

**Project:** slicecache
**Domain:** Speed of a content-addressed build cache for C/C++ and Rust (milestone v1.2 Speed)
**Researched:** 2026-12-25
**Confidence:** MEDIUM

## Executive Summary

slicecache already stores each chunk one time and shares it between machines. Its speed problem is clear. On a C/C++ hit it runs the preprocessor every time. Stock sccache and ccache skip this step with "direct mode". The sccache fork that slicecache uses already has the direct mode code. It is off because `SccacheStorage` does not store the direct entries. On abseil this is most of the gap: 144 s of server CPU against 8 s for stock sccache. Turning on direct mode is the main work of v1.2.

Three other costs are measured. A miss waits 105 to 120 ms for a durable put, because macOS `F_FULLFSYNC` is slow. A peer hit pays the same wait (131 ms per small entry). A Rust hit costs about 330 ms, mostly in the two `rustc` runs that read dependency information, not in the store. The abseil cold-build CPU gap (1,790 s against 1,492 s) is not explained. The matrix does not show it, and an A/B on SQLite did not repeat it. Measure it before any cold-build work is planned.

The recommended order is: measure first (Phase 11), then make puts lazy (Phase 12), then add local direct mode behind a switch with a verify mode (Phase 13). Peer fetch (Phase 14) can run after Phase 12. Peer-shared manifests (Phase 16) wait until local direct mode shows zero verify mismatches. Output clone and hard link are not in v1.2 (see decisions). Do not copy ccache sloppiness options or stat-only trust. They trade correctness for speed, and the project rule forbids that.

The main risks are wrong objects, not slow builds. A direct hit can return an old object after a header is shadowed, after a `#embed` change, after a `.d` target changes, or after a PCH flag changes. Each risk has a test in the phase plan. A lost put that is acknowledged early can also break the CORE-05 promise, so that promise needs an owner decision.

## Key Findings

### Recommended Stack (mechanisms, no new crate)

This milestone adds no new crate. The work uses mechanisms that upstream sccache and ccache already have.

| Mechanism | Decision | Size |
|-----------|----------|------|
| sccache direct mode on the slicecache store (`SccacheStorage` implements the two entry methods and the config) | Adopt. This is the milestone | M |
| Cherry-pick upstream `1287db4b` (`.d` stored without the tree root). One conflicted file | Adopt, prerequisite | M |
| Rewrite the target of a restored `.d` (ccache does; sccache does not) | Write the test first; code only if it fails | S |
| ccache "include directory exists" bit in the direct key | Adopt (but see Pitfall 1: not enough alone) | S |
| Detached, non-durable put for the direct entry | Required. A durable put adds about 100 ms to every direct miss | S |
| In-process file digest cache (`FILE_DIGESTS`) | Keep. Do not persist it | 0 |
| Stat-keyed digest cache for Rust externs and sources | Measure first, then adopt if hashing shows | S to M |
| Persisted Rust dep-info memo | Defer | L |
| ccache depend mode (`-MD`, no preprocessor) | Do not adopt. Lower hit rate | - |
| ccache raw files, `file_clone`, `hard_link` | Do not adopt in v1.2 | - |
| `SCCACHE_CLIENT_SIDE` mode | Do not adopt now. Breaks chunk dedup; upstream may make it the only mode | - |

### Probe numbers (from STACK.md, one synthetic file, n=20)

| Setup | One warm hit |
|-------|--------------|
| Our fork, direct mode off | 385 ms |
| Stock sccache 0.21.0, direct mode on | 65 ms |
| ccache 4.14.3, direct mode, local storage | 58 ms |
| `clang++ -E -P` alone | 365 to 447 ms |

### Expected Features

**Table stakes** (stock tools do it):
- Direct mode (HIT-T1). Fork engine exists; wiring is missing.
- Stat-keyed digest memo and racy-timestamp rule. Both exist in the fork.
- Plain entries (done in v1.0). Group commit (exists; does not remove the wait).

**Differentiators** (would beat both stock tools):
- Write-behind put (MISS-D1): about 110 ms of wall per miss. Ordered first among the miss items.
- Serve a peer hit before its local commit (PEER-D2).
- Large-entry read path (HIT-D6): clang2rust costs 1.23 s of server CPU per hit for 16 MiB entries. Profile first.
- Server lifetime (HIT-D5): keep memos hot. One line in `sccache_main.rs`.
- C/C++ link cache (HIT-D1): only if the `.ninja_log` split shows that links dominate the "other" 127 s of abseil.
- Rust dep-info memo (HIT-D2): only if the profile shows rustc dep-info dominates.

**Anti-features** (fast but unsafe or against project rules):
- Stat-only trust (`file_stat_matches`, `include_file_*`).
- Skip system headers. Ignore `__TIME__`/`__DATE__`.
- Hard links into the store. File-system watcher to skip stat.
- Skip the chunk hash check on a peer copy.

**Defer:** clone write-out (HIT-D4), depend mode, client-side mode, persisted digest memo, PEER-D3 to D6 (no data shows transfer is the limit).

### Architecture Approach

Where the time goes (MEASURED on one Mac, load 40 to 58):

| Step | Cost |
|------|------|
| C/C++ hit, SQLite: client start | 6 to 9 ms CPU |
| C/C++ hit: preprocessor | 88 to 102 ms CPU per file |
| C/C++ hit: store get and BLAKE3 check | 0.2 ms mean |
| C/C++ miss: durable put | 105 to 120 ms (`F_FULLFSYNC` 21 ms each) |
| Peer hit (loopback, small entries) | 131 ms (the same sync) |
| Frozen peer | 1 s once, then 30 s rest; misses are not blocked after that |
| Rust hit, fresh server | 330 ms; stock 275 ms |

Components to change:
- `crates/slicecache-sccache/src/lib.rs`: direct namespace `sccache-direct`, activated config, two entry methods.
- `crates/slicecache-core/src/commit.rs` and `engine.rs`: durability mode (`Immediate` or `Lazy`), dropped-put counter.
- `crates/slicecache-core/src/fetch.rs`: `has_chunk` instead of a read per chunk; one read after copy; per-peer deadline.
- Fork `preprocessor_cache.rs`: write include timestamps as `None` (so entries from two machines are byte-equal).
- `crates/slicecache/src/sccache_main.rs`: longer idle timeout.

Patterns to follow: inject durability mode and peer health through the composition root; new entry kinds are new namespaces; write the direct pointer after its result is stored; keep the BLAKE3 check on every read.

### Critical Pitfalls

1. **A new header that shadows an old one** (sccache #3110, #2863). A manifest lists only files that were opened. Store the spelling and search list. On a hit, stat each candidate path in each earlier directory. The directory-exists bit from ccache is not enough by itself.
2. **A wrong hit that nobody sees.** Build a verify mode (`SLICECACHE_VERIFY_DIRECT`). It preprocesses on a hit and compares the keys. One decision function decides "direct allowed" and is final. Count mismatches. The matrix must show zero.
3. **The `.d` after a direct hit** (sccache #3248, #360). Write `.d` before the object. Compare bytes with the compiler's own `-MD` output. Test `ninja -n` and make after a hit.
4. **PCH and module flags.** Use an allow list, not a deny list. `-emit-pch`, `-include-pch`, `-fpch-*`, `-fmodules*` go to the normal path.
5. **A peer manifest is untrusted input.** Cap entry count, path length and size. Result keys must be hex of a fixed length. Open files with `O_NONBLOCK`; regular files only. Any failure is a miss.
6. **Static state.** The fork's `FILE_DIGESTS` is a `static`. The project rule says no globals. Move it into a type that the composition root owns, with an LRU bound and a clock.
7. **Clone changes the mtime.** On APFS the clone keeps the source's mtime, so `ninja -n` stays dirty (EXP). Hard links share the inode with the store. Neither is used in v1.2.

## Implications for Roadmap

Suggested phases (numbering continues at 11).

### Phase 11: Measurement and profile
**Rationale:** Every other item depends on numbers. The matrix cannot resolve a gain under about 10%.
**Delivers:** A timing harness with per-step times from `SCCACHE_LOG`; server own CPU (`ps`); `sample` recipe; `.ninja_log` per-edge split; micro-benchmark of one compile (hit and miss, median of 30); fresh and warm server rows; a row-validity script (load, release build, counters, `ninja -n` clean). Explains the abseil cold gap and the clang2rust large-entry read cost. Measures the Rust split (dep-info, hashing, store). Measures Linux `fsync` cost. Counts direct-mode eligibility per project (`no preprocessor cache:` lines). Also the one-line server idle timeout change (HIT-D5, 4.7).
**Uses:** `SCCACHE_LOG=trace` hashing lines; `tracing` spans; `ps`; `sample`.
**Avoids:** Pitfall 19 (measurement that gives the wrong answer).
**Research flag:** Standard. No new research.

### Phase 12: Lazy durability for puts
**Rationale:** The put wait is paid on every miss, every peer hit and every direct entry put. It must go before direct mode, or direct mode adds 110 ms to each miss.
**Delivers:** `Lazy` durability mode in `commit.rs` (design A from ARCHITECTURE): acknowledge after the data is written; a timer or stop-path sync; then the index entry. Dropped-put counter. `Immediate` stays the default for tests and `slicecache put`. Lazy default only after the owner decides CORE-05 (decision 4).
**Addresses:** MISS-D1, PEER-D2 (design shared with Phase 14).
**Avoids:** Pitfall 13 (durability). Do not use redb `Durability::None` for acked puts (lost on SIGKILL).
**Research flag:** Needs a read of the commit and flush code, `reopen` and `begin_collect` ordering. Needs a SliceFS check of power-loss behaviour without fsync (open question).

### Phase 13: Local direct mode (C/C++ hit without the preprocessor)
**Rationale:** The largest hit gain (about 136 s of 273 s on abseil). The fork engine exists. The work is wiring, correctness rules and tests.
**Delivers:** `SccacheStorage` implements the direct methods with `sccache-direct` namespace and activated config; direct entry written detached and only after its result is stored (pending-entry map); fork timestamps off in entries; cherry-pick `1287db4b` and a `.d` target test; include-dir-exists bit and search-list `stat` check (shadow case); allow-list flags; `#embed` and `.incbin` rule with a test; `FORMAT_VERSION` bump and golden key test; verify mode behind an env switch; direct-mode counters by reason; the fork's `direct_mode_stays_off` test rewritten. Default off until verify shows zero mismatches on abseil, SQLite and clang2rust.
**Addresses:** HIT-T1; the "direct miss then preprocess hit" counter.
**Avoids:** Pitfalls 1, 2, 3, 4, 5, 6, 8, 9, 10 (for local folders).
**Research flag:** Key rules (`CPATH`, `SDKROOT`, `-v` output) and the `#embed` behaviour of `clang -E` need a short experiment before design. Otherwise standard.

### Phase 14: Peer fetch path and peer deadlines
**Rationale:** A peer copy pays the sync and reads each chunk to learn it exists. Cheap once Phase 12 is in.
**Delivers:** `ChunkStore::has_chunk` (SliceFS `contains`); no second full read after a copy; per-peer deadline and simple breaker (RES-02, closes NET-06); manifest lookups stay local (guard for direct mode, MISS-D4).
**Avoids:** Pitfall 18 (keep the per-chunk check; test bad chunks at each stage; run a collection during a copy).
**Research flag:** Standard. Touches `fetch.rs` and `engine.rs` as Phase 12; do them in order, not in parallel.

### Phase 15: Direct-mode hardening and matrix arms
**Rationale:** Second folder, extra roots, symlinked checkouts, PCH and fault cases are where a wrong hit or a lost hit shows up.
**Delivers:** Second-folder tests (relative `-I`, two cwd values, symlink, extra root); PCH test (CMake `target_precompile_headers`, macro-only edit); fault matrix with 16 parallel compiles for the direct get and put; `ninja -n` and `make -q` after a hit; direct rows added to the speed matrix (CPU and wall against stock sccache and ccache, default settings); the owner's cache sloppiness is not used in any arm.
**Research flag:** Standard for tests. Matrix design follows Phase 11.

### Phase 16: Peer-shared manifests (only after decision 1)
**Rationale:** Needed so a new machine skips the preprocessor on its first build (PEER-D1; abseil on machine B used 158.7 s CPU against 104.3 s for ccache). It is unsafe until local verify is clean.
**Delivers:** A manifest namespace that peers serve on get, merged on receive (not pushed); cap of 100 results per manifest; include check by content digest only (no mtime or ctime on peers); trust note in docs until TRUST-01 ships.
**Research flag:** Deep. Needs a design note on merge and trust. Needs the crafted-manifest tests (Pitfall 7) and the virtual-clock slow-peer test (Pitfall 15).

### Phase 17: Rust speed (after measurement)
**Rationale:** Rust hits already beat stock (233 s against 1,214 s). The gain is in the rustc dep-info runs and in hashing. Build only what Phase 11 shows.
**Delivers:** Stat-keyed digest cache for externs, sources and link inputs (no dep-info skip; no persisted memo). Keep the `include_str!` same-size edit test. Output clone only if Phase 11 shows output write time for large Rust artifacts; then with a counted, evictable budget and a temp-name-then-rename write.
**Research flag:** Deep for anything beyond the hash cache (a Rust direct mode needs its own phase).

### Phase 18 (optional): Compile on the preprocessed text on a miss
**Rationale:** The only candidate that cuts cold CPU for every tool (about 9% of abseil cold CPU). It changes diagnostics and `.d` handling.
**Delivers:** Opt-in switch and a byte-compare gate on objects and stderr for SQLite and abseil.
**Research flag:** Deep.

### Phase Ordering Rationale

- Phase 11 first: the matrix cannot show gains under 10%, and the abseil cold gap is unexplained.
- Phase 12 before 13: direct mode adds one awaited put per direct miss unless puts are lazy (or a pending-entry map is used).
- Phase 13 before 14 and 16: a peer manifest is only as safe as the local rule set. Verify mode must show zero mismatches first.
- Phase 14 shares `fetch.rs` and `engine.rs` with Phase 12: sequence them.
- Phase 17 waits for numbers. Phase 18 is optional and independent.

### Research Flags

Needs deeper research during planning:
- **Phase 12:** commit and flush ordering; SliceFS guarantees after power loss without fsync.
- **Phase 13:** `#embed` and `.incbin` in preprocessed text; key environment list; `.d` target behaviour; PCH flags on the owner's projects.
- **Phase 16:** merge rule for a mutable list; trust until TRUST-01.
- **Phase 17:** any Rust direct mode.
- **Phase 18:** byte-compare gate design.

Standard patterns (skip research-phase):
- **Phase 11:** measurement method is written down (ccache performance page; ARCHITECTURE section 9).
- **Phase 14:** pipelined fetch and per-peer deadline are well known.
- **Phase 15:** the fault matrix and the second-folder tests exist in `cpp_faults.rs` and `cpp.rs`.

## Where the Research Agrees and Disagrees

| Topic | Agreement | Disagreement and reconciliation |
|-------|-----------|----------------------------------|
| Clone or hard link | FEATURES, ARCHITECTURE, PITFALLS, STACK all defer or reject | The milestone target text says "clone or hard link". FEATURES estimates a clone gain under 1 s on abseil and defers it. ARCHITECTURE rejects it for C objects on evidence (extraction under 4 ms). PITFALLS adds the mtime defect. **Reconciled: not in v1.2.** Owner must change the target text (decision 2). |
| Durability | All agree the put wait is the main miss and peer cost | STACK says detached put. ARCHITECTURE design A (ack after write, index after timer sync) keeps data before index and needs no redb change. PITFALLS says `Durability::None` breaks SIGKILL survival, and CORE-05 needs acked puts to survive SIGKILL. **Reconciled:** `Durability::None` is rejected. Design A still breaks CORE-05 for the index entry (an acked put can lose its entry on SIGKILL). The loss is a miss, never wrong bytes. Owner decides the promise (decision 4). |
| SliceFS change for lazy durability | ARCHITECTURE: none needed for same-handle reads (checked in `writer.rs`) | PITFALLS: needs a check of power-loss behaviour. **Reconciled:** no change for reads in the same handle. Power-loss behaviour is unverified (Phase 12 research flag). |
| Manifest write policy | STACK and ARCHITECTURE: blind overwrite first, as upstream | PITFALLS and FEATURES: merge on put, or accept lost updates. **Reconciled:** overwrite first; add merge only if the second-folder direct-miss count shows ping-pong. Write the merge test now. |
| Peer-shared manifests | STACK: share entries with peers, short deadline. FEATURES: same milestone, second phase | ARCHITECTURE: local first. PITFALLS: never push a manifest; receiver merges. **Reconciled:** local first (Phase 13); peer phase 16 with get-only sharing. Owner decides (decision 1). |
| Peer lookup cost | PITFALLS fears one sync and one second lookup per miss | ARCHITECTURE measured it: peers are asked in parallel, so a frozen peer costs 1 s once per 30 s. FEATURES: manifests local only on a miss. **Reconciled:** the cost is small; keep manifests local on a miss (MISS-D4). |
| Shadow headers | STACK: adopt the directory-exists bit (S) | PITFALLS: the bit does not catch a new header in an existing directory. **Reconciled:** add the search-list `stat` check. Effort is larger than STACK's S. |
| `.d` file | STACK: cherry-pick, then test the target | PITFALLS: generate the `.d` from the manifest list. **Reconciled:** cherry-pick and test first (smaller change). Generate from the manifest only if the target test fails for a modelled flag set. |
| Static digest cache | STACK: keep as is, no work | PROJECT constraint and PITFALLS: no static state. **Reconciled:** move it into a composition-root type (small work). Owner confirms (decision 5). |
| Verify mode | PITFALLS requires it before default-on | STACK and FEATURES do not mention it. **Reconciled:** adopt PITFALLS' rule. Owner decides the default (decision 3). |
| Rust | All agree: measure, then hash cache; defer memo and skip | None material. |
| Client-side mode | All reject | None. |

## Decisions the Owner Must Make

1. **Peer-shared manifests.** Local only in v1.2, with peers in Phase 16? Or share with peers in v1.2? Recommendation: local first; share with get-only and merge on receive once verify is clean.
2. **Clone and hard link.** Drop from v1.2 or defer? Recommendation: defer. Change the milestone target text in `PROJECT.md`.
3. **Verify mode default.** Build verify mode and run it on the owner's own builds (abseil, SQLite, clang2rust). Keep direct mode off by default until zero mismatches, then on. Recommendation: confirm this path.
4. **CORE-05 under lazy durability.** Option A: keep "an acked put survives SIGKILL" by writing an append-only intent record before the ack (PITFALLS). Option B: relax it for the index only. An acked put can lose its index entry on SIGKILL; the entry is then a miss; no wrong bytes are served. Recommendation: option B for the cache, with the loss counted; state it in the docs.
5. **Static digest cache.** Move `FILE_DIGESTS` into an owned type (project rule) or keep the fork's static (faster to ship). Recommendation: move it.
6. **Linux default for lazy durability.** Linux `fsync` is not measured. Keep the mode configurable; set the default per OS after Phase 11 measures Linux.

## Open Questions

- **abseil cold gap.** Matrix: 1,790 s against 1,492 s CPU; wall 563 s against 370 s. Not repeated on SQLite. Not explained. Phase 11 must run abseil cold with server own CPU and `sample`, in turn with stock sccache.
- **clang2rust large-entry read path.** Server 1,405 s for 1,141 hits (1.23 s each; 16 MiB entries). ccache's share is about 405 s if links cost the same. Profile the read, check, decode and copy steps (Phase 11).
- **Rust cost split.** Dep-info runs against hashing against store. Use `SCCACHE_LOG=trace` on a warm build (Phase 11).
- **Direct-mode eligibility of the fork.** Rule K and basedir-in-text may drop compiles that stock keeps. Count per project in Phase 13.
- **`#embed` in `clang -E` output.** ccache turns direct mode off for LLVM headers because of `#embed`. Whether our scan is exact is unknown.
- **`.d` target on a direct hit.** Does `-MT` or the object path change the key? Test in Phase 13.
- **Precompiled headers.** Whether the fork caches them at all; may explain ccache's 306 of 1,141 direct hits on clang2rust.
- **ccache path cold wall.** 59 s against 29.6 s for stock ccache (matrix). Hypothesis: the same put sync. Test after Phase 12.
- **Linux `fsync` cost.** Decides the lazy default on Linux.
- **SliceFS power-loss behaviour without fsync.** Needed before Phase 12 sets the default.

## Confidence Assessment

| Area | Confidence | Notes |
|------|------------|-------|
| Stack (mechanisms) | HIGH | Source of sccache v0.21.0, fork `2c5d2d4d`, and ccache v4.14.4 read at named tags. Gains are MEDIUM (one machine, one run each) |
| Features | MEDIUM | Local numbers and fork code HIGH. Outside gains (ccache docs, Mozilla bug) MEDIUM or LOW. Miss and peer paths have no stage data |
| Architecture | MEDIUM | HIGH for the C/C++ hit path and the put wait (measured). LOW for abseil-size cold builds, Linux, large Rust artifacts and real LAN peers |
| Pitfalls | MEDIUM-HIGH | Issue text and local source read directly. Some items are reasoning only (marked REASON in PITFALLS.md) |

**Overall confidence:** MEDIUM. The direct-mode decision is solid. Its size, the cold-build gap and the Rust split are not.

### Gaps to Address

- **Abseil cold gap:** Phase 11 must reproduce it on a quiet machine before any cold-build item is planned.
- **Direct-mode hit rate on large projects:** unknown until Phase 13 counts eligibility on abseil and clang2rust. Do not promise a number before that.
- **Shadowed headers and `#embed`:** accepted holes must be documented as ccache does, with counters, unless tests show a miss.
- **Peer manifest trust:** until TRUST-01 ships, any holder of the group key can write a manifest. Say so in the docs.
- **Measurement scope:** one Mac, one run per row, load 17 to 65. Every gain claim needs a same-session A/B with the no-cache row.

## Sources

Primary (HIGH for what the code does):
- sccache v0.21.0 (`3d067ceb`) and fork `2c5d2d4d`: `src/compiler/{c,gcc,compiler,rust,preprocessor_cache}.rs`, `src/cache/{storage,cache_io}.rs`, `src/server.rs`, `docs/Local.md`, `docs/Architecture.md`. Upstream `1287db4b`, `ac807247`, `46129f57`, `9889982c`, `c72ff6c8` read via `git show` and `merge-tree`.
- ccache v4.14.4: `src/ccache/{ccache,hashutil,inodecache,depfile}.cpp`, `core/{manifest,resultretriever}.cpp`, `doc/manual.adoc`, `doc/news.adoc`.
- slicecache: `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache-core/src/{engine,commit,fetch,peers}.rs`, `crates/slicecache-index-redb/src/lib.rs`, `crates/slicecache/src/{sccache_main,daemon}.rs`; redb 5.0.1 `transactions.rs`; SliceFS `v2.8.0` `writer.rs`.
- Repo measurements: `docs/measurements/matrix/{c-cpp,rust}.md`, `docs/cpp.md`, `.planning/PROJECT.md`.

Secondary (MEDIUM):
- ccache manual and performance page (ccache.dev); Mozilla bug 1863497; buildcache benchmark (2021, old ccache).
- GitHub issues of ccache and sccache (tracker text, read 2026-12-25).

Tertiary (LOW, not relied on alone): clang CAS RFC, Xcode 26 reports, zccache self-report, distcc pump-mode claims, Bazel and Go cache notes, OpenZFS block-cloning reports.

---
*Research completed: 2026-12-25*
*Ready for roadmap: yes, after the six owner decisions above*
