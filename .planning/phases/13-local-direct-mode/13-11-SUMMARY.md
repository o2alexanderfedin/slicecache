---
phase: 13-local-direct-mode
plan: 11
subsystem: cpp-direct-mode
status: complete
tags: [sccache, direct-mode, search-list, composition-root, no-globals]

requires:
  - phase: 13-local-direct-mode
    plan: 07
    provides: "the text rules of direct mode; the fork at e949c2a5"
  - phase: 13-local-direct-mode
    plan: 05
    provides: "the FileDigests injection route (owned memo, default trait method, composition root)"
provides:
  - "Fork: compiler/search_list.rs with BuiltinFolder, BuiltinFolders (quote and angle blocks, framework marks, parse, in_order), SearchListKey, include_args, probe_builtin_folders, SearchListMemo, MAX_SEARCH_LISTS (1024); the module and the memo are exported from the crate root"
  - "Fork: PreprocessorCacheStorage::search_lists (default None); DiskCache owns one; ReadOnlyStorage and MultiLevelStorage forward it; MockStorage::with_search_lists"
  - "slicecache: DirectMemos (file_digests, search_lists); sccache_main::storage makes one SearchListMemo per server; SccacheStorage::search_lists returns it"
affects: [13-08, 16]

actuals:
  tokens: 9400
  tasks: 2
  commits: 2
plan_head_before: 6411a856d091389889ccb358a64c0d30604549c4
plan_head_after: d4399396da0be747fbe3bbc41c18b504b7d49169

tech-stack:
  added: []
  patterns:
    - "An owned, bounded memo with an async get_or_probe: the lock is not held while the probe runs, and only a Some result is kept"
    - "The memos of direct mode travel together (DirectMemos) from the composition root to the storage"

key-files:
  created:
    - third_party/sccache/src/compiler/search_list.rs (fork 1c18461a)
  modified:
    - third_party/sccache (fork 1c18461a: src/compiler/{search_list,mod,gcc,preprocessor_cache}.rs, src/cache/{storage,disk,readonly,multilevel}.rs, src/test/mock_storage.rs, src/lib.rs)
    - crates/slicecache-sccache/src/lib.rs
    - crates/slicecache/src/sccache_main.rs

key-decisions:
  - "BuiltinFolders keeps the quote block (-iquote) apart from the angle block; in_order() gives quote then angle, the order of a quoted include. Because the probe gets the include flags of the compile, the list also holds the user folders that exist; the compiler leaves out folders that do not exist, so 13-08 takes user folders from the arguments"
  - "The parse matches whole lines (the two start lines and End of search list.), strips one leading space and the (framework directory) mark, and keeps relative folders as spelled; any other line inside the list, or no end line, gives None"
  - "The probe arguments are the preprocessor, common and arch arguments, passed through gcc's without_output_files, so -Wp,-MD, -Xpreprocessor -MF and --serialize-diagnostics cannot make the probe overwrite a file of the compile; dependency_args are never passed"
  - "The key holds the compiler digest, the -x language, those arguments, the working folder and the direct-key environment (KEY_ENV_VARS plus DEVELOPER_DIR and SOURCE_DATE_EPOCH), sorted by name; the probe runs with the whole environment of the compile"
  - "A failed run (cannot start, exit not 0, no whole list) gives None and is not kept, so the next compile probes again; two compiles with a new key at the same time can both probe"
  - "SccacheStorage::new takes the two memos as one DirectMemos value: an eighth argument trips clippy::too_many_arguments"

requirements-completed: []

duration: about 45 min
completed: 2026-12-29
---

# Phase 13 Plan 11: The built-in include folders from one `-E -v` run Summary

**The fork can now get the search list of a compile (quote folders, angle folders, framework folders marked) from one `<compiler> <include args> -x <lang> -E -v /dev/null` run, kept in an owned, bounded `SearchListMemo` that `sccache_main::storage` makes and `SccacheStorage::search_lists` gives to the fork. A failed run gives no folders and is not kept. Plan 13-08 uses it for the shadow check.**

## Performance

- **Started:** 2026-12-29T09:35Z
- **Completed:** 2026-12-29
- **Tasks:** 2 of 2
- **Files modified:** 2 in slicecache, 10 in the fork (1 new)

## Accomplishments

- **Fork `compiler/search_list.rs` (Task 1, D-22).**
  - `BuiltinFolders::parse(stderr)`: the folders between `#include "..." search starts here:`, `#include <...> search starts here:` and `End of search list.`, each a `BuiltinFolder { path, framework }`. CRLF line ends give the same list. `in_order()` gives the quote folders, then the angle folders.
  - `SearchListKey::new(compiler_digest, language, args, cwd, env_vars)`: the variables of the direct key only, sorted.
  - `include_args(preprocessor_args, common_args, arch_args)`: the arguments the probe gets, with no flag that writes a file.
  - `probe_builtin_folders(creator, executable, key, env_vars)`: runs the probe through the same `CommandCreatorSync` creator as `preprocess`, in the key's working folder, with the compile's environment; `/dev/null` (`NUL` on Windows). Any failure gives `None` (logged at debug).
  - `SearchListMemo { map: Mutex<HashMap<SearchListKey, Arc<BuiltinFolders>>>, max }`: `new(max)`, `async get_or_probe(key, probe)`, cleared when full, only `Some` kept, not persisted. `MAX_SEARCH_LISTS = 1024`.
  - `PreprocessorCacheStorage::search_lists()` (default `None`: probe every time). `DiskCache` owns one; `ReadOnlyStorage` and `MultiLevelStorage` (first level) forward it, as they forward `file_digests`; `MockStorage::with_search_lists`.
  - `in_direct_key_env` (preprocessor_cache.rs) and `without_output_files` (gcc.rs) are now `pub(super)` so the module reuses them.
- **Composition root (Task 2).** `sccache_main::storage` makes `SearchListMemo::new(MAX_SEARCH_LISTS)` next to the `FileDigests` and passes both as `DirectMemos` to `SccacheStorage::new`; `SccacheStorage::search_lists` returns it. No `static`, `LazyLock` or `OnceLock`.

## Task Commits

| # | Commit | Repo | Message |
|---|--------|------|---------|
| 1 | `1c18461a` | fork | Direct mode: the built-in include folders from one -E -v run per compiler |
| 2 | `db16e51` | slicecache | chore(13-11): move the sccache fork to 1c18461a |
| 3 | `d439939` | slicecache | feat(13-11): the composition root makes the search-list memo and SccacheStorage gives it to the fork |

The fork commit is on `origin/slicecache-linked`, pushed fast-forward from `e949c2a5` (the precondition held: the submodule HEAD was the tip of `origin/slicecache-linked`). The pointer is at `1c18461a`. `commits:` counts the slicecache commits from the ledger (`6411a85..HEAD`, before this SUMMARY), as in 13-05 to 13-07.

## TDD Gate Compliance (red results)

| Test | When run red | Red result (actual) | Assessment |
|------|--------------|---------------------|------------|
| fork `compiler::search_list` tests (`the_builtin_folders_are_read_from_the_verbose_output`, `a_verbose_output_without_a_list_gives_no_folders`, `one_probe_per_key`, `a_failed_probe_is_not_kept`, `the_memo_is_bounded`, `two_memos_share_nothing`, `the_key_holds_only_the_key_environment`, `the_probe_arguments_write_no_file`, `the_probe_runs_the_compiler_with_e_v`, `a_failed_compiler_run_gives_no_folders`) | the test module alone in `search_list.rs`, at fork `e949c2a5` | compile error: `could not compile sccache (lib test) due to 48 previous errors`, among them cannot find `BuiltinFolders`, `BuiltinFolder`, `SearchListKey`, `SearchListMemo`, `include_args_of`, `probe_builtin_folders` | Red by a compile error, as the plan says (the tests name the new API) |
| fork `a_storage_gives_its_memo` | written with the trait method | not run red | Names `with_search_lists` and `search_lists`, which the same change adds |
| `the_storage_gives_the_injected_search_list_memo` | at `db16e51` + the test | compile error: `could not compile slicecache-sccache (lib test) due to 5 previous errors` (cannot find type `SearchListMemo`; `this function takes 7 arguments but 8 arguments were supplied`) | Valid red |

After the change: fork `compiler::search_list` 11 passed; `slicecache-sccache` lib 10 passed.

## Test results

- Fork `cargo test --no-default-features --lib compiler::search_list` (the Task 1 verify): 11 passed at `1c18461a`. The whole fork lib: 773 passed, 0 failed (762 at 13-07; this plan adds 11).
- Fork `cargo check --no-default-features --lib --benches`: exit 0; only the fork's old warnings, none in a changed line.
- Fork `cargo fmt --check` and `cargo fmt --all --check`: clean.
- `cargo test -p slicecache-sccache` (the Task 2 verify): 10 passed.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 at `d439939`. The fork's 11 old warnings are printed as before.
- Direct regressions at `d439939` (fork `1c18461a`), inside the workspace run: `--test direct` 2/2, `--test direct_key` 5/5, `--test direct_depfile` 8/8, `--test direct_rules` 7/7, `--test direct_text` 6/6, `--test cpp` 28/28, `--test stats` 4/4.
- `cargo test --workspace`: exit 0, 725 passed, 0 failed, 1 ignored (the old `#[ignore]` in slicecache-net-libp2p tests/node.rs), over 58 test result lines, at `d439939`. (724 at 13-07; this plan adds 1 slicecache test.) No test server of the run was left.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `SccacheStorage::new` takes `DirectMemos`**
- **Found during:** Task 2 (clippy).
- **Issue:** an eighth argument (`Arc<SearchListMemo>`) failed `clippy::too_many_arguments` under `-D warnings`.
- **Fix:** `pub struct DirectMemos { file_digests, search_lists }`, made in `sccache_main::storage` and owned by `SccacheStorage`. The memo still comes from the composition root and `search_lists()` gives the same value (the test checks `std::ptr::eq`).
- **Commit:** `d439939`

**2. [Rule 2 - Correctness] The probe cannot write a file of the compile**
- **Issue:** the plan says "all preprocessor arguments except input, output and dependency flags", but `preprocessor_args` and `common_args` can hold `-Wp,-MD,<file>`, `-Xpreprocessor -MF <file>` or `--serialize-diagnostics <file>`; a probe with them would overwrite the compile's `.d` or diagnostics file.
- **Fix:** `include_args` passes both lists through gcc's `without_output_files`. Test `the_probe_arguments_write_no_file`.

**3. [Rule 2 - Correctness] `ReadOnlyStorage` and `MultiLevelStorage` forward `search_lists`**
- **Issue:** they forward `file_digests` (13-05); without the same forward, a read-only or multi-level storage would hide the memo.
- **Fix:** both forward it (multi-level: the first level).

**4. [Test] Extra unit tests**
- `a_failed_probe_is_not_kept` (the plan's rule that a failed run keeps nothing), `the_key_holds_only_the_key_environment`, `the_probe_arguments_write_no_file`, `the_probe_runs_the_compiler_with_e_v` (checks the arguments `<args> -x <lang> -E -v /dev/null`), `a_failed_compiler_run_gives_no_folders` (exit 1, no list, cannot start) and `a_storage_gives_its_memo`.

### Process notes

- **Files outside `files_modified`:** fork `src/lib.rs` (exports `search_list`, `SearchListMemo`, `MAX_SEARCH_LISTS`, so slicecache can name them), `src/compiler/gcc.rs` and `src/compiler/preprocessor_cache.rs` (two helpers made `pub(super)`), `src/cache/readonly.rs` and `src/cache/multilevel.rs` (the forwards).
- **`include_args` signature:** it takes the three argument lists, not `&ParsedArguments`: `ParsedArguments` is in a private module, and a public function of an exported module that names it would trip `private_interfaces`. 13-08 calls `include_args(&p.preprocessor_args, &p.common_args, &p.arch_args)`.
- **Fork edits:** the new file and the replacements were written through scripts and files in the job's scratch folder, outside the repository.
- **Requirements:** DIR-04 stays pending: plans 13-08 and 13-09 add more DIR-04 cases.
- No test server was started by the unit tests; the integration tests of the workspace run stop theirs through `CppSandbox`.

## Known limits (for 13-08)

- **A built-in folder made after the probe.** The compiler leaves out folders that do not exist, so a memoized list does not hold, for example, `/usr/local/include` if it is created after the first probe of that key; it stays missing for the life of the server. A header put there later is not seen by the shadow check of 13-08. Restarting the server clears the memo.
- **Multi-arch compiles.** The probe passes every `-arch` of the compile; clang refuses `-E` with several `-arch` values, so the probe gives `None` and 13-08 writes no entry for such a compile (safe, a lost hit only).
- **Concurrent first probes.** Two compiles with the same new key can both run the probe; both get the same folders, and one result is kept.

## Known Stubs

None. Nothing calls `probe_builtin_folders` or `SearchListMemo::get_or_probe` outside tests yet: plan 13-08 calls them when it writes an entry (the plan's stated split).

## Threat Flags

None. T-13-32 (the list comes from the compiler's own run, keyed by compiler digest, flags, working folder and key environment; an output that cannot be parsed gives no folders) and T-13-33 (bound 1024, cleared when full, not persisted; unit test `the_memo_is_bounded`) are mitigated as planned. No new package (T-13-SC).

## Self-Check: PASSED

- Files: fork `src/compiler/search_list.rs` and this SUMMARY: found.
- Commits `db16e51` and `d439939` are ancestors of HEAD; fork `1c18461a` is on `origin/slicecache-linked`, and the pointer names it.
- Acceptance greps: `fn search_lists` once in fork `storage.rs`; `SearchListMemo` twice in `sccache_main.rs`; `fn the_storage_gives_the_injected_search_list_memo` once in `slicecache-sccache/src/lib.rs`.
