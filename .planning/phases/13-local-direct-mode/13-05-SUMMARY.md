---
phase: 13-local-direct-mode
plan: 05
subsystem: cpp-direct-mode
status: complete
tags: [sccache, direct-mode, file-digests, composition-root, no-globals]

requires:
  - phase: 13-local-direct-mode
    plan: 04
    provides: "the direct key with the working folder, FORMAT_VERSION 3, entries with no timestamps"
provides:
  - "Fork: FileClock (trait), SystemFileClock (the wall clock), FileDigests (bound, clear when full, 2 s settle rule) and MAX_FILE_DIGESTS (100,000), exported from compiler/mod.rs and the crate root; the FILE_DIGESTS static is gone"
  - "Fork: PreprocessorCacheStorage::file_digests (default None = hash every file, start time from SystemFileClock); DiskCache owns one; ReadOnlyStorage and MultiLevelStorage forward it; MockStorage::with_file_digests"
  - "Fork: preprocessor_cache_entry_hash_key, lookup_result_digest and result_matches take Option<&FileDigests>; generate_hash_key takes start_of_compilation from the memo's clock"
  - "slicecache: sccache_main::storage makes one FileDigests per server and gives it to SccacheStorage::new; SccacheStorage::file_digests returns it"
affects: [13-11, 16, 17]

actuals:
  tokens: 10859
  tasks: 2
  commits: 5
plan_head_before: bf6ffc3e04eaf6ff1019a1bda16f690af743d7ff
plan_head_after: ecd10ac3fc16c29039d3018ae6b88d9337041267

tech-stack:
  added: []
  patterns:
    - "An owned, bounded memo with an injected clock, given to the fork through a default trait method of the storage (None keeps the old behaviour without the memo)"
    - "A test clock with a side effect (AppendingClock) to pin the order of the clock read and the file read"

key-files:
  created: []
  modified:
    - third_party/sccache (fork 6951d750: src/compiler/{preprocessor_cache,c,compiler,mod}.rs, src/cache/{storage,disk,readonly,multilevel}.rs, src/test/mock_storage.rs, src/lib.rs, benches/preprocessor_cache_bench.rs)
    - crates/slicecache-sccache/src/lib.rs
    - crates/slicecache/src/sccache_main.rs

key-decisions:
  - "DiskCache::new makes its own FileDigests (MAX_FILE_DIGESTS, SystemFileClock), so its seven callers and cache.rs stay as they were; the fork's stock behaviour is the same"
  - "The memo is read through PreprocessorCacheStorage::file_digests; a storage that gives None hashes every file. IpcStorage (client-side mode) and RemoteStorage give None. On the real server path the only wrapper is ReadOnlyStorage, which forwards"
  - "The clock is read before the file is opened, as the old code took SystemTime::now() before file_digest_at"
  - "The production clock is the wall clock, made in sccache_main.rs: the slicecache Clock is a Duration since start (an Instant), which cannot be compared with file times"

requirements-completed: [DIR-07]

coverage:
  - id: M1
    description: "The memo rules hold on a fixed clock with no sleep: unsettled file hashed again, settled file remembered, changed stat hashed again, cleared at its bound, two memos share nothing, clock read before the file"
    requirement: DIR-07
    verification:
      - kind: unit
        ref: "fork preprocessor_cache.rs#an_unsettled_file_is_hashed_again, a_settled_file_is_remembered, a_changed_stat_is_hashed_again, the_memo_is_cleared_at_its_bound, two_memos_share_nothing, the_clock_is_read_before_the_file"
        status: pass
  - id: M2
    description: "The start time of a compile (racy-include rule) comes from the injected clock"
    requirement: DIR-07
    verification:
      - kind: unit
        ref: "fork compiler.rs#the_start_of_a_compile_comes_from_the_injected_clock"
        status: pass
  - id: M3
    description: "The composition root's memo is the one the fork gets"
    requirement: DIR-07
    verification:
      - kind: unit
        ref: "crates/slicecache-sccache/src/lib.rs#the_storage_gives_the_injected_digest_memo"
        status: pass
  - id: M4
    description: "Direct hits through the real server still work"
    requirement: DIR-01
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/direct.rs, direct_key.rs, direct_depfile.rs, cpp.rs"
        status: pass

duration: 45min (an estimate: no start time was recorded)
completed: 2026-12-28
---

# Phase 13 Plan 05: The file digest memo as an owned value Summary

**The fork's `FILE_DIGESTS` static is gone. The memo is now a `FileDigests` value with a size bound and an injected `FileClock`. The composition root (`sccache_main::storage`) makes one per server with the wall clock and gives it to `SccacheStorage`, and the fork reads it through `PreprocessorCacheStorage::file_digests`. The memo rules and the start time of a compile are tested on a fixed clock. Nothing persists the memo.**

## Accomplishments

- **FileDigests (D-14).** In fork `preprocessor_cache.rs`: `FileClock` (`now() -> SystemTime`), `SystemFileClock`, `MAX_FILE_DIGESTS` (100,000) and `FileDigests { map, max, clock }` with `new`, `now` and `file_digest`. The `digest_cache` module keeps `FileStat`, the 2 s settle rule and the "clear when full" bound. It works on a `&FileDigests` and no longer holds a static. `LazyLock` is no longer imported in the file. On Windows the memo remembers nothing, as before.
- **Injection route.** `PreprocessorCacheStorage::file_digests(&self) -> Option<&FileDigests>` returns `None` by default. `generate_hash_key` gets the memo from the storage and passes it to `preprocessor_cache_entry_hash_key` (the input file) and to `lookup_result_digest` and then `result_matches` (the includes). It takes `start_of_compilation` from the memo's clock, or from `SystemFileClock` when there is no memo. Plan 13-11 (D-22) can give its search-list memo to the fork in the same way.
- **Fork storages.** `DiskCache` owns one memo. `ReadOnlyStorage` forwards the memo of its inner storage. `MultiLevelStorage` forwards the memo of its first level, as it does for `preprocessor_cache_mode_config`. `MockStorage::with_file_digests` gives a memo to a test.
- **slicecache.** `SccacheStorage::new` takes an `Arc<FileDigests>`, and `file_digests()` returns it. `sccache_main::storage` makes `FileDigests::new(MAX_FILE_DIGESTS, Arc::new(SystemFileClock))`. A comment there says why the clock is the wall clock and not the slicecache `Clock`.
- **Real server path checked.** `sccache_main::storage` → `sccache::main_with_hooks` → `start_server`. There, the only wrapper is `ReadOnlyStorage` (read-only mode), and it forwards the memo. `IpcStorage` (client-side mode) and `RemoteStorage` give `None`. With `None`, every file is hashed, which is correct but slower.

## Task Commits

| # | Commit | Repo | Message |
|---|--------|------|---------|
| 1 | `d6c1c6ca` | fork | File digest memo: an owned FileDigests with a bound and a clock, not a static |
| 2 | `290f432` | slicecache | chore(13-05): move the sccache fork to d6c1c6ca |
| 3 | `c37d8341` | fork | Export FileDigests, FileClock, SystemFileClock and MAX_FILE_DIGESTS from the crate root |
| 4 | `00b6a3d` | slicecache | feat(13-05): the composition root makes the file digest memo; SccacheStorage gives it to the fork |
| 5 | `d106c9f6` | fork | File digest memo: read the clock before the file, as the old code did |
| 6 | `cf9ea5f` | slicecache | fix(13-05): move the sccache fork to d106c9f6; the memo reads its clock before the file |
| 7 | `22996bc` | slicecache | docs(13-05): complete the plan of the file digest memo as an owned value |
| 8 | `6951d750` | fork | Preprocessor cache bench: the add_result and lookup_result_digest of today |
| 9 | `ecd10ac` | slicecache | fix(13-05): move the sccache fork to 6951d750; the preprocessor cache bench builds again |

All four fork commits are on `origin/slicecache-linked`. They were pushed fast-forward from `ae3bb769`. The pointer is at `6951d750`.

## TDD Gate Compliance (red results)

| Test | When run red | Red result (actual) | Assessment |
|------|--------------|---------------------|------------|
| fork `an_unsettled_file_is_hashed_again`, `a_settled_file_is_remembered`, `a_changed_stat_is_hashed_again`, `the_memo_is_cleared_at_its_bound`, `two_memos_share_nothing` (and the two old memo tests moved to `FileDigests`) | at fork `ae3bb769` with the tests only | compile errors: E0405 `cannot find trait FileClock`, E0425 / E0433 `cannot find type FileDigests`, E0432 `unresolved imports crate::compiler::FileClock, crate::compiler::FileDigests`, E0433 `cannot find type Arc` | Valid red: the tests name the new API |
| fork `the_start_of_a_compile_comes_from_the_injected_clock` | same run (compile error, as above). Afterwards, as a mutation check, `start_of_compilation` was set to `SystemFileClock.now()` even with a memo | FAILED: `an include newer than the start gives none`, `left: 1 right: 0` | Valid red: with the wall clock, the include that the fake clock calls too new got an entry |
| `the_storage_gives_the_injected_digest_memo` | at `290f432` (fork `d6c1c6ca`) | compile errors: E0425 / E0433 `cannot find type FileDigests`, E0432 `unresolved import sccache::FileClock` | Valid red |
| fork `the_clock_is_read_before_the_file` | at fork `c37d8341` | FAILED: digest `d0390756…` (the file before the clock read) != `d21d2fd2…` (the file after it) | Valid red: the clock was read after the file |

## Test results (at `cf9ea5f`, fork `d106c9f6`; `6951d750` changes only the bench)

- Fork `cargo test --no-default-features --lib`: 740 passed, 0 failed. At `ae3bb769` there were 734. This plan adds 6 memo tests and the clock test, and removes `test_file_digest_recent_file_not_cached`.
- `cargo test -p slicecache-sccache`: 8 passed.
- `cargo test -p slicecache --test direct --test direct_key --test direct_depfile --test cpp`: direct 2/2, direct_key 5/5, direct_depfile 8/8, cpp 28/28.
- `cargo check --manifest-path third_party/sccache/Cargo.toml --no-default-features --benches` at fork `6951d750`: exit 0 (only the old fork warnings). The bench is not run.
- `cargo fmt --all --check` and the fork's `cargo fmt -- --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0. The fork's 11 old warnings (cache.rs, storage.rs imports, rust.rs, lru_disk_cache, server.rs) are printed as before. None of them comes from a line that this plan changed.
- `cargo test --workspace` at `cf9ea5f`: exit 0, 710 passed, 0 failed, 1 ignored (the old `#[ignore]` in slicecache-net-libp2p tests/node.rs), over 56 test binaries. (709 at `36fcf78`; this plan adds `the_storage_gives_the_injected_digest_memo`.)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The memo read its clock after the file**
- **Found during:** review after Task 2.
- **Issue:** the first version called `digests.now()` in the settle check, after the open, stat and read. The old code took `SystemTime::now()` before `file_digest_at`. A later clock time makes the 2 s rule (T-13-14) weaker: a file read across the "mtime + 2 s" edge could change in the same timestamp tick and still be remembered. The fixed-clock tests could not see this.
- **Fix:** `let now = digests.now();` is now the first line of `digest_cache::file_digest`. Test: `the_clock_is_read_before_the_file`, which uses a clock that appends to the file when it is read.
- **Commit:** fork `d106c9f6`, pointer `cf9ea5f`

**2. [Rule 3 - Blocking] Root export of the memo types**
- The fork's `compiler` module is private, so slicecache could not name `FileDigests`. `src/lib.rs` now exports `FileClock`, `FileDigests`, `MAX_FILE_DIGESTS` and `SystemFileClock`, as it already does for `PreprocessorCacheEntry`. Fork `c37d8341`.

**3. [Rule 1 - Bug] The fork's preprocessor cache bench did not build**
- **Found during:** a check of the callers outside `src/` after the first SUMMARY.
- **Issue:** `benches/preprocessor_cache_bench.rs` called `add_result` with the start time that 13-04 removed, and `lookup_result_digest` with the arguments from before this plan. Neither the `--lib` tests nor the workspace clippy compile the fork's benches, so no check showed it.
- **Fix:** the bench uses today's `add_result`, and it gives the lookup a `FileDigests` on the wall clock, so it still measures the steady state with remembered digests (its 2.5 s settle wait stays).
- **Commit:** fork `6951d750`, pointer `ecd10ac`

### Process notes

- **Files outside `files_modified`:** fork `src/cache/readonly.rs` and `src/cache/multilevel.rs` (so that the wrappers forward the memo; without this, read-only mode would turn the memo off with no message), `src/compiler/mod.rs` (export), `src/compiler/compiler.rs` (the clock test, next to the other `generate_hash_key` tests) and `src/lib.rs` (deviation 2). `src/cache/cache.rs` did not change, because `DiskCache::new` makes its own memo. Its signature and its seven callers stay the same.
- **`MAX_FILE_DIGESTS`** is a public constant. It replaces the literal 100,000 that the plan gives for `sccache_main.rs`, so that the fork and slicecache use one value.
- **Tests:** `test_file_digest_recent_file_not_cached` (which used the real clock) was removed, because `an_unsettled_file_is_hashed_again` covers the same case on a fixed clock. The two old memo tests (`test_file_digest_cache`, `test_file_digest_cache_through_symlink`) now use a local `FileDigests`. They still use the old helper `rewrite_with_new_ctime`, which waits on a state (the ctime changes) but polls with a 10 ms sleep. The new tests do not sleep. They set an old mtime with `File::set_times` and give the fixed clock a time after the file's ctime.
- **The first workspace test run** (at `00b6a3d`) was stopped before the clock-order fix, so its result was not used. A `share_target` test server that it left (our own test build, parent PID 1) was stopped by its PID.

## Known Stubs

None.

## Threat Flags

None. T-13-14: a digest is reused only when the whole stat is equal and the file was settled for 2 s on the injected clock. The clock is read before the file, and each rule has a test. T-13-15: the bound is 100,000 entries, the memo is cleared when full (unit test), and it is not persisted. T-13-SC: no package was added.

## Next Phase Readiness

- Plan 13-11 (D-22, the search-list memo) can use the same route: an owned value made in `sccache_main::storage`, given to `SccacheStorage::new`, and read by the fork through a `PreprocessorCacheStorage` method with a `None` default.
- A new storage wrapper in the fork must forward `file_digests`, or the memo is off on that path.

## Self-Check: PASSED

- This SUMMARY is present; no new source files were planned.
- Commits 290f432, 00b6a3d, cf9ea5f, 22996bc and ecd10ac are ancestors of HEAD (`git rev-list --count bf6ffc3..HEAD` = 5 before this docs commit). Fork commits d6c1c6ca, c37d8341, d106c9f6 and 6951d750 are on origin/slicecache-linked, and the pointer is 6951d750.
- Acceptance greps: the static memo 0, `pub struct FileDigests` 1, `fn file_digests` in storage.rs 1, `fn two_memos_share_nothing` 1, `FileDigests` in sccache_main.rs 2, `fn the_storage_gives_the_injected_digest_memo` 1.
