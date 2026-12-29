---
phase: 13-local-direct-mode
reviewed: 2026-12-29T00:00:00Z
depth: standard
files_reviewed: 45
files_reviewed_list:
  - crates/slicecache-api/src/lib.rs
  - crates/slicecache-core/src/engine.rs
  - crates/slicecache-core/tests/engine.rs
  - crates/slicecache-sccache/Cargo.toml
  - crates/slicecache-sccache/src/lib.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/direct.rs
  - crates/slicecache/tests/direct_depfile.rs
  - crates/slicecache/tests/direct_key.rs
  - crates/slicecache/tests/direct_probe.rs
  - crates/slicecache/tests/direct_rules.rs
  - crates/slicecache/tests/direct_shadow.rs
  - crates/slicecache/tests/direct_text.rs
  - crates/slicecache/tests/direct_verify.rs
  - crates/slicecache/tests/peers.rs
  - crates/slicecache/tests/stats.rs
  - docs/cpp.md
  - docs/setup.md
  - third_party/sccache/benches/preprocessor_cache_bench.rs
  - third_party/sccache/docs/Local.md
  - third_party/sccache/src/cache/cache_io.rs
  - third_party/sccache/src/cache/disk.rs
  - third_party/sccache/src/cache/multilevel.rs
  - third_party/sccache/src/cache/readonly.rs
  - third_party/sccache/src/cache/storage.rs
  - third_party/sccache/src/cache/utils.rs
  - third_party/sccache/src/compiler/c.rs
  - third_party/sccache/src/compiler/clang.rs
  - third_party/sccache/src/compiler/compiler.rs
  - third_party/sccache/src/compiler/direct_rules.rs
  - third_party/sccache/src/compiler/gcc.rs
  - third_party/sccache/src/compiler/mod.rs
  - third_party/sccache/src/compiler/preprocessor_cache.rs
  - third_party/sccache/src/compiler/search_list.rs
  - third_party/sccache/src/config.rs
  - third_party/sccache/src/lib.rs
  - third_party/sccache/src/server.rs
  - third_party/sccache/src/test/mock_storage.rs
  - third_party/sccache/src/util.rs
  - third_party/sccache/tests/system.rs
findings:
  critical: 1
  warning: 7
  info: 4
  total: 12
  necessity: 1
status: issues_found
fix_status: all_fixed
fixed_at: 2026-12-29
---

# Phase 13: Code Review Report

**Reviewed:** 2026-12-29
**Depth:** standard
**Files Reviewed:** 45 (23 in slicecache, 22 in the fork `third_party/sccache`)
**Status:** issues_found

## Summary

Scope: `git diff develop...HEAD -- . ':!.planning'` in slicecache (without `Cargo.lock` and the submodule pointer), and the fork from `864067b9` (the pointer on `develop`) to `956c5cbf`. Context: `13-CONTEXT.md` (D-01 to D-23), the 13-* summaries and `deferred-items.md`.

The direct path is careful. The allow list, the text scan, the shadow check, the probe records and the write-after-result order hold for the cases that I traced. I found one wrong-hit path that has no guard: the source file is hashed for the direct key before the preprocessor runs, and nothing checks that it did not change after that (CR-01). ccache has this check.

The two items from the task are confirmed:

- Verify mode counts a failed preprocessor (a killed compiler too) as a verify mismatch and removes the entry (WR-01). The two stats count at different points, so they do not agree on verify checks, mismatches and direct hits (WR-02). My judgement: yes, a separate "verify failed" count is necessary, and both stats must count from one place. Phase 16 can then read `verify mismatches > 0` as "a real key difference".
- `AddAssign for ServerStats` drops `direct_cache_hits` and `direct_cache_misses` (WR-03).

Other wrong-hit paths: a built-in include folder that did not exist when the `-E -v` run happened is never checked (WR-04), and the GCC variables that move the compiler and its include folders are not in the direct key (WR-05). Both need a rare event, but each gives a wrong object, not a miss.

The test files were read for reliability only (waits poll on state with deadlines; no sleep-as-sync found). `necessity-review.md` was read; one necessity item is listed (IN-04).

## Fix Status

All 12 findings are fixed on `feature/phase-13-local-direct-mode`. The fork commits are on `o2alexanderfedin/sccache` branch `slicecache-linked`; each slicecache commit moves the pointer.

| Finding | Status | slicecache commit | Fork commit |
|---|---|---|---|
| CR-01 | fixed | `0d2691d` | `40f8363f` |
| WR-01 | fixed | `137e68b` | `81f8c8cf` |
| WR-02 | fixed | `137e68b`, `f627bc4` | `81f8c8cf` |
| WR-03 | fixed | `61c9d2d` | `c8e8e11f` |
| WR-04 | fixed | `57b0833` | `bcfec195` |
| WR-05 | fixed | `4d41c7f` | `d4ec715b` |
| WR-06 | fixed | `0547409`, `bfbe8df` | none |
| WR-07 | fixed | `01da9de`, `6112a42` | `fb7a1d89`, `ea355cae` |
| IN-01 | fixed (docs and the phase 16 notes) | `0a43b8d` | none |
| IN-02 | fixed | `8061063`, `a8ed6e3` | `189e224e`, `12e0392d` |
| IN-03 | fixed | `a9d7af9` | none |
| IN-04 | fixed (one result key; others dropped and counted) | `a9d7af9` | none |

Checks after the last fix (slicecache `a8ed6e3`, fork `12e0392d`). macOS ran in the worktree; Linux ran in a container (`alexs-ci/rust:latest`, GCC 13.3, `docker run --init`) on the same tree, mounted read-only:

| Check | macOS (Apple Clang) | Linux (GCC 13.3) |
|---|---|---|
| `cargo fmt --all --check`, and `cargo fmt --check` in the fork | clean | not run (same files) |
| `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 | exit 0 |
| Fork `cargo test --no-default-features --lib` | 815 passed | 817 passed (in a writable copy: `test_responsefile_relative_path` writes into its working folder) |
| Fork `cargo check --no-default-features --benches` | OK | OK |
| `cargo test --workspace --no-fail-fast` | 780 passed, 0 failed, 1 ignored | 766 passed, 0 failed, 1 ignored |

The ignored test is `mdns_finds_the_peer` (it needs multicast). On Linux, `a_dependency_file_of_the_environment_is_written_by_each_compile` checked the dependency file (GCC reads `DEPENDENCIES_OUTPUT`). The fork's own clippy warnings are on lines of earlier commits.

## Critical Issues

### CR-01: A source file that changes during the compile gives a wrong direct hit later

**File:** `third_party/sccache/src/compiler/c.rs:556` (key made before the preprocessor), `third_party/sccache/src/compiler/preprocessor_cache.rs:819-825` (the source digest), `third_party/sccache/src/compiler/c.rs:1697-1701` (the input skips the too-new check), `third_party/sccache/src/compiler/c.rs:944-978` (the entry is written)

**Issue:** `preprocessor_cache_entry_hash_key` reads and hashes the source (text A) before `preprocess` runs. The preprocessor reads the source again later. `remember_include_file` returns early for the input file, before `include_is_too_new`, so the input gets no too-new check. `shadows_of` reads the source a third time (`c.rs:1078`) and also does not compare it. Nothing checks again after the real compile.

Scenario:
1. The source has text A. The compile starts, and the direct key `D(A)` is made. It is a miss.
2. The editor saves text B (auto-save, a `git checkout`, a formatter). The preprocessor reads B. The result key is `R(B)`, and the object is the object of B.
3. The entry `D(A) -> R(B)` is stored after `R(B)`.
4. The user goes back to A (undo, `git checkout`, `git stash pop`). The next compile has the key `D(A)`. All headers are unchanged, so it is a direct hit, and the build gets the object of B for the source A. The entry stays until a header changes.

ccache has this check: `source_file_is_too_new(ctx, ctx.args_info.input_file)`, and the same check for each included file, runs after the compiler ran (`src/ccache/ccache.cpp:1443-1450`, in `to_cache`, with a 100 ms margin, `ccache.cpp:1299-1340`). The fork checks includes only when `remember_include_file` hashes them, which is after the preprocessor but before the compile. So a header that changes during the compile step also stores the object of the new header under the result key of the old text. That race also exists in normal mode, but a direct entry that names `R` is now a second way to reach the wrong object.

**Fix:** Refuse the entry when the source or any recorded include changed at or after the start of the compile. Check them again after the compile, before the entry leaves the pending map:
```rust
// c.rs, after process_preprocessed_file and before shadows_of: the source, as for includes.
if preprocessor_key.is_some() {
    let meta = std::fs::metadata(&*absolute_input_path)
        .map(PreprocessorFileMetadata::from);
    if meta.map_or(true, |m| include_is_too_new(&absolute_input_path, &m, start_of_compilation)) {
        refuse_entry(&mut decision, &mut preprocessor_key, direct_rules::TOO_NEW, storage.as_ref());
    }
}
```
Also compare the digest that the key used with a digest of the source taken after the preprocessor ran (the memo makes this cheap when the source is settled). For the after-compile race, let the storage get "the compile succeeded and nothing changed" before it flushes the pending entry. For example, `put_preprocessor_cache_entry` stores the include paths with their sizes and times, and `flush` stats them again, as ccache does at `ccache.cpp:1443`. Add an integration test: a compiler wrapper that rewrites the source between the key and the `-E` run (the `marking_compiler` pattern in `tests/common/cpp.rs`), then restore A and assert "never a direct hit" and the reference object.

**Fix status:** The source digest of the direct key and each input (`DirectInputs`) are checked again after the preprocessor and after the compile, as ccache's `source_file_is_too_new` does. A change refuses the direct entry and the result (`too_new`); a pending entry is withdrawn. Red-first tests: `a_source_changed_before_the_preprocessor_gives_no_wrong_object`, `a_source_changed_before_the_compile_gives_no_wrong_object` (an editing compiler, no sleeps).

## Warnings

### WR-01: Verify mode counts a failed preprocessor as a mismatch (task item 1)

**File:** `third_party/sccache/src/compiler/c.rs:700-713`, `third_party/sccache/src/cache/storage.rs` (`DirectOutcome::VerifyMismatch` doc), `crates/slicecache-sccache/src/lib.rs:187-190`

**Issue:** Any `ProcessError` from `preprocess` after an entry was found counts `VerifyMismatch` and removes the entry. These cases are not a key difference:
- The compiler was killed (a signal, OOM killer, `ulimit`, Ctrl-C of the build), or it ran out of disk space for a temp file. The entry may be right, and it is removed.
- A header changed between `lookup_result_digest` and the preprocessor run. The `too_new` rule refuses the new entry, but the comparison at `c.rs:889-912` still counts a mismatch.

In two other cases nothing is counted:
- A preprocess error that is not a `ProcessError` (the spawn failed, an I/O error). `verify_against` is dropped with no outcome, so this compile has no lookup outcome, which breaks the rule in the `DirectCounters` doc ("each compile has one lookup outcome").
- The error then goes to the `Err` arm of `server.rs` (`compile_fails`), so `sccache --show-stats` counts no verify check and no mismatch. `slicecache stats` counts both.

Phase 16 needs `verify mismatches` to mean "the entry gave another result key". With the current code, one killed compiler sets it above zero.

A preprocessor that exits with a non-zero code after a found entry can also be a real model gap: the direct hit would give an object for a compile that fails (for example an `#error` that an input outside the model reaches). That case must stay visible, but not as a key mismatch.

**Fix:** Add a third verify outcome and count it in both stats:
```rust
pub enum DirectOutcome { /* ... */ VerifyOk, VerifyMismatch, VerifyFailed }
```
- A preprocessor failure after a found entry is `VerifyFailed`. Log the exit code or the signal. Remove the entry only for a non-zero exit code (a possible model gap, as ccache's safety rule). Keep it for a signal or a spawn error.
- A non-`ProcessError` error is also `VerifyFailed`, so each compile has one outcome.
- A mismatch whose compile refused its entry with `too_new` is `VerifyFailed` (inconclusive), not `VerifyMismatch`.
- Add `verify_failed` to `Stats`, `slicecache stats` and the fork's `ServerStats`. In the phase 16 gate, use `verify_mismatches == 0`, and require a log review when `verify_failed > 0`.
- Test: a `counting_compiler` variant that kills itself (`kill -9 $$`) on the second `-E` run. Then assert `verify_failed == 1`, `verify_mismatches == 0`, the same counts in `--show-stats`, and that the entry is still there.

**Fix status:** `DirectOutcome::VerifyFailed` and the count `verify_failed` (`direct verify failed`, `Direct verify failed`). A preprocessor that exits with an error code removes the entry; a signal or a start failure keeps it; an input that changed during the compile refuses the new entry (`too_new`) and keeps the old one. `verify mismatches` counts only a real key difference. Red-first tests: fork `verify_counts_a_failed_preprocessor_as_failed`, `verify_keeps_the_entry_of_a_killed_or_missing_preprocessor`, `verify_counts_a_changed_source_as_failed`; slicecache `a_killed_preprocessor_is_a_failed_check_not_a_mismatch`.

### WR-02: `slicecache stats` and `sccache --show-stats` count direct mode at different points and do not agree (task item 1)

**File:** `third_party/sccache/src/server.rs:1741-1748`, `third_party/sccache/src/server.rs:1778-1786`, `third_party/sccache/src/server.rs:1793-1810`, `third_party/sccache/src/server.rs:1331-1333`; `third_party/sccache/src/compiler/c.rs:642`; `crates/slicecache-sccache/src/lib.rs:175-193`

**Issue:** slicecache counts through `record_direct` in `generate_hash_key`. The fork counts from `DirectCacheType` in the `CacheHit` and `CacheMiss` arms only. Cases where the two give different numbers:
- A verified compile that then ends as `CompileFailed`, `NotCached` or `NotCacheable`, or in the `Err` arm: slicecache counts a check (and maybe a mismatch). The fork counts nothing, because `count_verify` runs only in two arms.
- A direct hit whose result was evicted or cannot be read: slicecache counts `direct hits` +1 (`c.rs:642`). The fork counts `direct_cache_misses` +1 (`server.rs:1778-1785`).
- A preprocessor failure in verify mode (WR-01).
- `sccache --zero-stats` resets `ServerStats` only (`server.rs:1331`). `DirectCounters` are never reset.

`direct_verify.rs::verify_mode_counts_each_hit` passes only because each compile in it succeeds and is cacheable.

**Fix:** Count at one place. The simplest way: make `DirectOutcome` the only source. The fork's server reads the verify, hit and miss counts from the storage (a `direct_counts()` method on `PreprocessorCacheStorage`, which the slicecache adapter answers from `DirectCounters`), and stops counting them from `DirectCacheType`. If the server keeps its own counts, carry `direct_cache_type` in every `CompileResult` arm and in the error path, and count verify outcomes there for every arm. Define "direct hit" the same way in both: either "the entry gave a key" or "the object came from a direct key". Put the definition in `docs/cpp.md`. Let `--zero-stats` reset the storage counters too, or document that it does not. Add a test that ends a verified compile with a failing compile and compares both stats.

**Fix status:** `DirectCounters` of the storage are the one counting point. The server reads them through `PreprocessorCacheStorage::direct_stats` for `--show-stats`, and counts from `DirectCacheType` only for a storage without counts. `--zero-stats` keeps a baseline of the storage counts. docs/cpp.md has the table of both tools. Red-first test: `a_verified_compile_that_fails_counts_the_same_in_both_stats` (sccache showed 0 verify checks, slicecache 1).

### WR-03: `AddAssign for ServerStats` drops the direct hit and miss counts (task item 2)

**File:** `third_party/sccache/src/server.rs:2039-2060` (caller: `merge_stats`, `server.rs:1349-1351`; `commands.rs:853`)

**Issue:** `add_assign` adds `cache_hits`, `cache_misses` and the two new verify counts, but not `direct_cache_hits` and `direct_cache_misses`. The only caller is `merge_stats`, which merges the stats of a client-side compile (`RecordStats`). In that mode every direct hit and miss is lost from `--show-stats`. slicecache does not use client-side mode today, so the effect is latent, but the fork's stats are wrong for any user of that mode. Also, a new field is easy to miss again.

**Fix:**
```rust
self.direct_cache_hits += rhs.direct_cache_hits;
self.direct_cache_misses += rhs.direct_cache_misses;
```
Add a unit test that is red first: two `ServerStats` with one of each count set, summed, then compare each field. To keep later fields safe, destructure `rhs` with `let ServerStats { compile_requests, ..., multi_level } = rhs;` and no `..`, so a new field is a compile error until it is added.

**Fix status:** `AddAssign` names every field (no `..`), so a new field cannot be left out again. Red-first test: `the_sum_of_server_stats_adds_every_count`.

### WR-04: A built-in include folder that did not exist at the `-E -v` run is never checked for shadows

**File:** `third_party/sccache/src/compiler/search_list.rs:82-114` (`BuiltinFolders::parse`), `third_party/sccache/src/compiler/search_list.rs:361-384` (`SearchList::new`), `third_party/sccache/src/compiler/search_list.rs:264-273` (memo, kept until the server stops), `third_party/sccache/src/compiler/preprocessor_cache.rs:648-674` (`nothing_shadows` checks only the stored folders)

**Issue:** GCC and Clang leave a missing built-in folder out of the list and print only `ignoring nonexistent directory "..."` (on this Mac: `.../MacOSX.sdk/usr/local/include` and `.../MacOSX.sdk/Library/Frameworks`; on Debian GCC: `/usr/local/include/x86_64-linux-gnu`, which comes before `/usr/include`). `parse` reads only the list, so such a folder is not in `placed`. It is not a user folder either, so it is not in `unplaced`. An entry records no absent file for it, and a hit does not look there.

Scenario: on Linux, `/usr/local/include/x86_64-linux-gnu` does not exist. A library is installed there later with `zlib.h` (it comes before `/usr/include/x86_64-linux-gnu`/`/usr/include`). The preprocessor would now read the new `zlib.h`, but the entry still matches, and the hit gives the object that was built with the old header. The memo is not refreshed, so new entries also leave out the folder.

**Fix:** Read the `ignoring nonexistent directory "X"` lines in `parse` and put those folders in `SearchList::unplaced`. Unplaced folders are already checked as if they come before every folder, so this can only add misses. Add a unit test on GCC and Clang `-E -v` output that has such lines, and an integration test with a fake compiler whose `-E -v` names a missing folder that the test creates later.

**Fix status:** `BuiltinFolders::missing` from the `ignoring nonexistent directory` lines goes into the unplaced folders. A name that ends in `Frameworks` is kept as a framework and as a plain folder, because the line does not say which. `nothing_shadows` checks each folder one time, so a folder that is still missing costs a hit one `stat`. `FORMAT_VERSION` is 6, so entries without these records are not read. Red-first test: `a_new_header_in_a_builtin_folder_that_was_missing_is_a_miss`.

### WR-05: GCC variables that move the compiler and its include folders are not in the direct key or the search-list key

**File:** `third_party/sccache/src/compiler/preprocessor_cache.rs:678-702` (`KEY_ENV_VARS`, `DIRECT_KEY_ONLY_ENV_VARS`), `third_party/sccache/src/compiler/search_list.rs:173-177` (`SearchListKey` keeps only these variables); `13-RESEARCH.md:131` and `:503` (assumption A1, "not tested")

**Issue:** The research marked `GCC_EXEC_PREFIX` and `COMPILER_PATH` as "need no key entry", as an assumption that was not tested ("no GCC here"). Later plans used GCC 13.3 in a container but did not test these variables. Effects:
- `GCC_EXEC_PREFIX` and `COMPILER_PATH` select `cc1`/`cc1plus` and the GCC-private include folders (`include`, `include-fixed`). The driver binary and its version string do not change, so `executable_digest` and the direct key do not change. The old include paths of the entry still exist and did not change, so the compile is a direct hit and gets the object of the other `cc1` or the other headers. The `SearchListMemo` keeps the old built-in list for the same key.
- `DEPENDENCIES_OUTPUT` and `SUNPRO_DEPENDENCIES` make GCC write a dependency file during preprocessing. A direct hit skips the preprocessor, so that file is not written. A build that reads it misses rebuilds.
- `TOOLCHAINS` selects the toolchain of the macOS `xcrun` shims, as `DEVELOPER_DIR` does. `DEVELOPER_DIR` is in the key, and `TOOLCHAINS` is not.

**Fix:** Add `GCC_EXEC_PREFIX`, `COMPILER_PATH` and `TOOLCHAINS` to `DIRECT_KEY_ONLY_ENV_VARS`. `SearchListKey` then gets them as well through `in_direct_key_env`. With `DEPENDENCIES_OUTPUT` or `SUNPRO_DEPENDENCIES` set, refuse direct mode (a new rule, or `flag`). Bump `FORMAT_VERSION` and the golden key. Add a key test per variable.

**Fix status:** `TOOLCHAINS`, `GCC_EXEC_PREFIX` and `COMPILER_PATH` are in `DIRECT_KEY_ONLY_ENV_VARS` (and so in the search list key). `DEPENDENCIES_OUTPUT` and `SUNPRO_DEPENDENCIES` refuse direct mode with the new rule `dependency_env`. `FORMAT_VERSION` 6 and the pinned key changed. Red-first tests (fork): `the_direct_env_covers_the_normal_env`, `the_key_holds_only_the_key_environment` and `a_refusal_before_the_lookup_is_counted` failed with the old variable list and without the rule. Apple Clang does not read `DEPENDENCIES_OUTPUT`, so the integration test `a_dependency_file_of_the_environment_is_written_by_each_compile` checks the dependency file only where `cc` writes it (GCC on Linux).

### WR-06: A tombstone lost to a full writer queue leaves the wrong entry in the store

**File:** `crates/slicecache-sccache/src/lib.rs:475-484`, `crates/slicecache-sccache/src/lib.rs:353-364`

**Issue:** `remove_preprocessor_cache_entry` uses `try_send`. When the queue is full (1024 entries, which a `-j 64` rebuild of a large tree can reach), the tombstone is dropped with only a `warn!`, and no count. If the new entry of the same compile is dropped too (the same full queue, or a later refusal of the entry), the entry that verify mode found wrong stays in the store. Verify mode checks it again each time, so the build stays right. But phase 16 turns verify mode off and direct mode on, and then that entry gives the wrong object with no further signal. A tombstone whose `put` fails is also only a `warn!` (`lib.rs:358-360`). While a tombstone waits in the queue, other compiles can still read the old entry and count the same mismatch again.

**Fix:** Do not drop a removal. Tombstones are rare, so send them on their own unbounded channel, or `tokio::spawn` a `send().await`. Until the tombstone is written, keep the key in a small "removed" set that `get_preprocessor_cache_entry` checks (answer `None`). Count lost removals in `DirectCounters` (for example `direct_remove_failed`) and show the count in `slicecache stats`, so a later phase can see it.

**Fix status:** One unbounded queue in order; only entries are bounded (`WRITER_QUEUE`), so a tombstone is never dropped. A removed key answers no entry while its tombstone waits, or after the store did not take it, until a later entry of the key is stored. A lost tombstone counts in `direct_remove_failed` (`direct removals lost`). Red-first tests: `a_full_queue_keeps_the_removal`, `a_failed_removal_is_counted_and_the_entry_stays_hidden`.

### WR-07: An entry can name a FIFO or a device, and the lookup reads it with no bound on a runtime thread

**File:** `third_party/sccache/src/compiler/preprocessor_cache.rs:441-494` (`result_matches`), `third_party/sccache/src/compiler/preprocessor_cache.rs:1068-1076` (`digest_cache::file_digest`), `third_party/sccache/src/compiler/preprocessor_cache.rs:197-214` (`read`)

**Issue:** The entry is untrusted (the code says so at `read`). `result_matches` compares only `symlink_metadata(path).len()` with `file_size` and then opens the file and calls `read_to_end`. It does not check that the path is a regular file. An entry that names a FIFO (`len` 0, `file_size` 0) makes `File::open` block until a writer comes. An entry that names `/dev/zero` (character device, `len` 0) makes `read_to_end` run until the memory is gone. Both run synchronously inside the async `generate_hash_key`, so they block a tokio worker of the server. `read` checks the result keys only. The number of results, includes and absent records is bounded only by the 16 MiB entry limit, and each one costs a `stat` per lookup. In phase 13 the entries are local (D-23), so a user would need to write to the store. Phase 17 sends entries between peers, and then this becomes a remote denial of service.

**Fix:** In `result_matches`, require `std::fs::metadata(path)?.is_file()` (after symlinks) before reading, and read at most `file_size + 1` bytes (`Read::take`). In `read`, refuse an entry with more than `MAX_PREPROCESSOR_CACHE_ENTRIES` results or more than `MAX_PREPROCESSOR_CACHE_FILE_INFO_ENTRIES` includes plus absent records in total. Do the lookup in `spawn_blocking`, as the project rule says for blocking I/O.

**Fix status:** `result_matches` opens an include only if it is a regular file (after a symbolic link). A header is read only if the open file is regular, and at most one byte past its length at the open, with the digest memo and without it. `read` refuses more than 101 results or more than 200,000 records (`MAX_ENTRY_RECORDS`). The lookup of a found entry runs in `spawn_blocking`; a join error is a miss. Red-first tests: `an_include_that_is_not_a_file_does_not_match` (`/dev/null`, and a FIFO with a deadline), `an_entry_over_the_bounds_is_not_read`. The bound of the read and the move off the runtime have no own red test: a file that grows during the read and a blocked runtime thread cannot be made to happen on cue.

## Info

### IN-01: With direct mode on, C/C++ result keys differ from those of direct mode off, so mixed peers share no results

**File:** `third_party/sccache/src/compiler/gcc.rs:84-88` and `third_party/sccache/src/compiler/clang.rs:128-137` (no `-P` in direct mode), `third_party/sccache/src/compiler/gcc.rs:918-921` (`-dI`), `third_party/sccache/src/compiler/c.rs:1242-1243` and `:786` (`-dI` digest into `extra_hashes`)

**Issue:** A compile that may use direct mode preprocesses with line markers and `-dI`. Its text and its extra hashes, and so its result key, differ from those of the same compile with direct mode off. In a group where some machines have `direct_mode = true` and others do not, no C/C++ result is shared, and the first build after the switch is cold. This is inherent to the design (stock sccache also drops `-P`), but `docs/cpp.md` "Direct mode" does not say it.

**Fix:** Say it in `docs/cpp.md` and in the phase 16 plan (switch the whole group at the same time).

**Fix status:** docs/cpp.md says to switch direct mode for a whole group at the same time. The phase 16 notes in ROADMAP.md ask the default switch to do that and to say it in the release notes.

### IN-02: Some errors in direct mode can still fail a build

**File:** `third_party/sccache/src/compiler/c.rs:1444-1446` (`bail!("Failed to parse included file path")`), `third_party/sccache/src/compiler/c.rs:556-571` (`preprocessor_cache_entry_hash_key(...)?`), `third_party/sccache/src/compiler/c.rs:760-771` (`process_preprocessed_file(...)?`)

**Issue:** These `?` and `bail!` run only when a direct key exists. An error there goes to the `Err` arm of the server (`retcode -2`, a failed build). The cases are rare (a text that ends right after `# N "`, or an I/O error on the source that the compile would also get), but D-11 says that a fault of direct mode is a miss.

**Fix:** Map these errors to `refuse_entry(..., INCLUDE_NOT_MODELLED)` (and for the key, to `DirectOutcome::Fault`), and continue on the normal path.

**Fix status:** A direct key that cannot be made counts as `DirectOutcome::Fault`, and the compile goes on. An error of `process_preprocessed_file` (also of `include_file_path`) refuses the entry with `include_not_modelled`. Red-first tests: `a_text_that_direct_mode_cannot_read_is_no_failure`, `a_direct_key_that_cannot_be_made_is_a_fault`.

### IN-03: An entry over `MAX_DIRECT_ENTRY` is written at each compile and never read

**File:** `crates/slicecache-sccache/src/lib.rs:487-512`, `crates/slicecache-sccache/src/lib.rs:59`

**Issue:** `get_preprocessor_cache_entry` treats an entry over 16 MiB as a miss, but `put_preprocessor_cache_entry` does not check the size. A very large translation unit with many `-I` folders (absent records per include and folder) writes an entry at each compile, and it is never a hit.

**Fix:** In `put_preprocessor_cache_entry`, drop an entry with `bytes.len() as u64 > MAX_DIRECT_ENTRY` and count it in `dropped` (or as a rule, for example `entry_too_large`).

**Fix status:** An entry longer than `MAX_DIRECT_ENTRY` is not written, and it counts in `direct_dropped`. Red-first test: `an_entry_too_long_to_read_is_not_written`.

### IN-04: Generality without instantiation: the pending map fans out over several result keys

**File:** `crates/slicecache-sccache/src/lib.rs:498-510`
**Category:** necessity

**Issue:** `put_preprocessor_cache_entry` pushes one `Pending` per `entry.result_keys()`. The only writer of an entry makes a new one with one result (`third_party/sccache/src/compiler/c.rs:949`, `PreprocessorCacheEntry::new()` and then one `add_result_with_probes`; no other caller outside tests and the disk-cache test at `third_party/sccache/src/cache/disk.rs:361`). So the loop always runs one time. If it ever ran more times, the first result to arrive would write an entry whose other results may not be stored yet, which breaks the rule in the module doc.

**Fix:** Take the one key (`entry.result_keys().next()`). Treat an entry with zero results or more than one as "not written" and count it. Or keep the loop and document that the entry is written only when all its results are there.

**Fix status:** The storage takes the one result key. An entry with no result or with more is not written, and it counts in `direct_dropped`. Red-first test: `an_entry_without_exactly_one_result_is_not_written`.

---

_Reviewed: 2026-12-29_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
