# Requirements: slicecache

**Defined:** 2026-12-25
**Core Value:** The same bytes are stored and sent one time across builds, versions and machines, with no cache service to run: a machine gets what it lacks from its peers, and every chunk is checked by its hash.

**Milestone:** v1.2 Speed. Research: `.planning/research/SUMMARY.md` (and STACK, FEATURES, ARCHITECTURE, PITFALLS).

**Rule for every requirement:** speed must not cost correctness. No ccache "sloppiness" options, no stat-only trust of file contents, no wrong object on any hit. A speed gain counts only if the speed matrix shows it at default settings.

## v1.2 Requirements

### Measurement (MEAS)

- [x] **MEAS-01**: A timing harness reports, per build, the server's own CPU, the client CPU, the compiler CPU and the wall time, and splits a hit and a miss into stages (key, lookup, read, write, sync, peer). It runs on a quiet machine, and a row is valid only if the load rules in the docs hold
- [x] **MEAS-02**: The abseil cold-build gap (slicecache 1,790 s CPU against 1,492 s; 563 s against 370 s wall) is reproduced or shown to be noise, and its cause is named
- [x] **MEAS-03**: The clang2rust warm hit (1.23 s server time per hit, entries of about 16 MiB) is split into read, check, decode and write stages
- [x] **MEAS-04**: The Rust warm hit is split into dep-info runs, input hashing and store time (`SCCACHE_LOG=trace` or equal)
- [ ] **MEAS-05**: The speed matrix gets direct-mode and lazy-put rows for abseil, SQLite, clang2rust and SliceFS against stock ccache and sccache at default settings, with CPU and wall time

### Lazy durability (DUR)

- [x] **DUR-01**: A put answers the compiler before the disk sync. The sync runs later in a batch, and a read of the new entry works before the sync ends
- [x] **DUR-02**: A graceful daemon stop (or restart) syncs every acknowledged put first, so CORE-05 holds for a restart. (Phase 14 decision: the sccache server ends at most 2 s after a stop, so `sccache --stop-server` can lose lazy puts; each loss is only a miss. See docs/durability.md.)
- [x] **DUR-03**: After SIGKILL, an acknowledged put can be lost only as a whole index entry, which is then a miss. No wrong or partial bytes are ever served: a get gives the bytes of an acknowledged put of that key, or a miss. The daemon counts such losses, and the docs state the rule (owner decision 2026-12-25: relax CORE-05 for the index under SIGKILL)
- [x] **DUR-04**: The sync mode is configurable. The default is `lazy` on every OS (owner decision 2026-12-27). The measured sync times (macOS `F_FULLFSYNC`, Linux `fsync`) are the reason, and the docs give them

### C/C++ direct mode (DIR)

- [x] **DIR-01**: The slicecache store implements the fork's direct-mode storage (manifest get and put in its own namespace). The put is detached and the get returns a miss on every fault, so direct mode never fails a build
- [x] **DIR-02**: Direct mode is behind a switch and off by default until DIR-05 shows zero mismatches on the owner's builds (abseil, SQLite, clang2rust); then it is on by default
- [x] **DIR-03**: A direct hit writes a `.d` file that names the current folder's headers and the correct target (cherry-pick of upstream `1287db4b`; tests for a second folder, a changed `-MT`, `ninja -n` and `make -q`)
- [x] **DIR-04**: Direct mode does not give a wrong hit when a new header shadows an old one in the search path, when a file uses `#embed` or `__has_include`, when a PCH flag changes, or when `__TIME__`/`__DATE__` is used. Each case has a test
- [x] **DIR-05**: A verify mode preprocesses every direct hit (owner decision 2026-12-28), compares the result key, and reports every mismatch
- [x] **DIR-06**: Direct-mode entries keep working when the project is in another folder on the same machine (sharing across folders, as in v1.1)
- [x] **DIR-07**: The fork's file digest memo is an owned value injected from the composition root, not a static
- [x] **DIR-08**: On abseil with a full cache, slicecache CPU is at most stock sccache's CPU plus 10%

### Peer path (PEER)

- [x] **PEER-01**: A peer hit is served to the compiler before the local commit and sync end
- [x] **PEER-02**: A fetched chunk that is already in the store is not written again, and a fetched chunk is checked by hash one time only
- [x] **PEER-03**: A slow or frozen peer has a deadline and a circuit breaker, so it cannot add more than the deadline to any build step (closes RES-02)
- [ ] **PEER-04**: After DIR-05 shows zero mismatches, direct-mode manifests are shared with peers (get-only from peers, merged on receive). A peer's manifest can at worst cause a miss or a verified preprocess, never a wrong object

### Rust (RUST)

- [x] **RUST-01**: Rust input digests are cached by file identity (size, mtime, inode) with the racy-timestamp rule, if MEAS-04 shows hashing as a real cost
- [x] **RUST-02**: The Rust cold-build overhead over no cache (+26% CPU on 41 small crates) is measured on SliceFS and reduced where a stage shows a cause
  - Note (Phase 15): the 41-crate workspace no longer exists (.planning/research/ARCHITECTURE.md, section 3.6); the overhead was measured on SliceFS (docs/measurements/profile.md, RUST-02).
  - Note (Phase 15 gap closure): after the jobserver fix of the fork, the new pair (docs/measurements/profile/slicefs-15b.jsonl) gives J = 2.68 and G wall +14.5%; not met: condition 2 (cache write shows a cause) and condition 3 (G wall rest +8.08%) fail (docs/measurements/profile.md, RUST-02 after the jobserver fix).
  - Note (Phase 15 gap closure round 2): with the jobserver of cargo for the rustc of the server, 2 pairs (docs/measurements/profile/slicefs-15c.jsonl) give J = 3.05 and 3.06 and G wall rest +3.5%; met: conditions 1, 2 and 3 hold (docs/measurements/profile.md, RUST-02 with the jobserver of cargo).

### Cold build (COLD)

- [x] **COLD-01**: The cause found in MEAS-02 is fixed, or shown to be noise in the matrix
- [x] **COLD-02**: The ccache-path cold wall gap (59 s against 29.6 s for stock ccache) is measured after DUR-01 and fixed if a cause remains

## Future Requirements

- **OUT-01**: Write outputs by clone (reflink) instead of copy. Deferred by owner decision 2026-12-25: a C object copy costs under 4 ms, and the store keeps chunks, so a clone needs a second whole copy. Revisit only if MEAS-03 shows output writes cost real time
- **RUST-03**: A persisted Rust dep-info memo shared across server restarts
- **SPIKE-01**: Compile from the already preprocessed text on a miss (removes the second preprocessor run)
- **CPATH-06** (#67, GitHub milestone v1.3): `CARGO_MANIFEST_DIR` handling

## Out of Scope

| Feature | Reason |
|---------|--------|
| ccache sloppiness options (`file_stat_matches`, `system_headers`, `time_macros`) | Trade correctness for speed |
| Stat-only trust of file contents, file-system watchers | Can give wrong hits |
| Hard links to store files | Store keeps chunks; a link would let a build change cached bytes |
| ccache depend mode | Lower hit rate than direct mode |
| `SCCACHE_CLIENT_SIDE` mode | Breaks chunk dedup |
| Patched compilers (`-fdepscan`) | Not available to users at default settings |
| Hash or chunking tuning without a profile | Research found no cost there (zstd level 1, read under 3 ms) |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| MEAS-01 | Phase 11 | Complete |
| MEAS-02 | Phase 11 | Complete |
| MEAS-03 | Phase 11 | Complete |
| MEAS-04 | Phase 11 | Complete |
| MEAS-05 | Phase 16 | Pending |
| DUR-01 | Phase 12 | Complete |
| DUR-02 | Phase 12 | Complete |
| DUR-03 | Phase 12 | Complete |
| DUR-04 | Phase 12 | Complete |
| DIR-01 | Phase 13 | Complete |
| DIR-02 | Phase 16 | Complete |
| DIR-03 | Phase 13 | Complete |
| DIR-04 | Phase 13 | Complete |
| DIR-05 | Phase 13 | Complete |
| DIR-06 | Phase 13 | Complete |
| DIR-07 | Phase 13 | Complete |
| DIR-08 | Phase 16 | Complete |
| PEER-01 | Phase 14 | Complete |
| PEER-02 | Phase 14 | Complete |
| PEER-03 | Phase 14 | Complete |
| PEER-04 | Phase 17 | Pending |
| RUST-01 | Phase 15 | Complete |
| RUST-02 | Phase 15 | Complete |
| COLD-01 | Phase 15 | Complete |
| COLD-02 | Phase 15 | Complete |

**Coverage:**
- v1.2 requirements: 25 total
- Mapped to phases: 25
- Unmapped: 0

---
*Requirements defined: 2026-12-25*
*Last updated: 2026-12-25 after the v1.2 roadmap (phases 11 to 17)*
