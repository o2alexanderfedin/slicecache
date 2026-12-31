---
phase: 13-local-direct-mode
plan: 06
subsystem: cpp-direct-mode
status: complete
tags: [sccache, direct-mode, stats, allow-list, pch, time-macros]

requires:
  - phase: 13-local-direct-mode
    plan: 05
    provides: "the file digest memo as an owned value; the fork at 6951d750"
provides:
  - "Fork: DirectOutcome (Hit, NoEntry, Changed, Fault, NotAllowed(rule), EntryRefused(rule)) and the default method PreprocessorCacheStorage::record_direct; ReadOnlyStorage and MultiLevelStorage forward it; MockStorage records the outcomes and counts the direct gets"
  - "Fork: compiler::direct_rules (exported from the crate root): the Decision value (allowed, then refused by the first rule, never back), the rule names, the const allow list ARGUMENTS, argument_allowed, holds_time_macro, has_implicit_pch"
  - "Fork: generate_hash_key records one lookup outcome per compile with direct mode on, and EntryRefused for a refusal after the preprocessor; process_preprocessed_file and remember_include_file return the rule (Kept = Result<(), &'static str>)"
  - "Fork: the GCC/Clang parser keeps the first argument that is not on the allow list in too_hard_for_preprocessor_cache_mode"
  - "slicecache: Stats.direct_hits, direct_misses_no_entry, direct_misses_changed, direct_misses_not_allowed, direct_misses_fault, direct_not_allowed (map per rule); DirectCounters::record; slicecache stats prints them"
affects: [13-07, 13-08, 13-09, 13-10, 13-11, 16, 17]

actuals:
  tokens: 17206
  tasks: 2
  commits: 4
plan_head_before: 27a5e788f4482a7f9be5e42ce10103a9c2cd81b2
plan_head_after: 21e40089ed5d7c77b30fa0555227815bd12b2f9a

tech-stack:
  added: []
  patterns:
    - "A decision value that can only go down; the first refusal records once (refuse() returns true only the first time)"
    - "A sorted const table of (text, kind) where the longest matching text wins, so a deny prefix (-fpch-) beats an allow prefix (-f)"
    - "A never-direct integration test waits for the direct entry of a sibling compile between the two trigger compiles: the writer is ordered, so a wrong entry of the trigger would be stored by then"

key-files:
  created:
    - third_party/sccache/src/compiler/direct_rules.rs (fork)
    - crates/slicecache/tests/direct_rules.rs
  modified:
    - third_party/sccache (fork a6e9ac71: src/cache/{storage,readonly,multilevel}.rs, src/compiler/{c,compiler,gcc,mod}.rs, src/test/mock_storage.rs, src/lib.rs)
    - crates/slicecache-sccache/src/lib.rs
    - crates/slicecache-api/src/lib.rs
    - crates/slicecache/src/late_cache.rs
    - crates/slicecache/src/lib.rs
    - crates/slicecache/tests/stats.rs
    - crates/slicecache-core/src/engine.rs
    - crates/slicecache-core/tests/engine.rs
    - docs/cpp.md

key-decisions:
  - "DirectOutcome has a sixth variant, EntryRefused(rule), for a refusal after the preprocessor. The storage is shared by concurrent compiles, and rules such as path_define and time_macro occur on both sides, so NotAllowed alone could not tell the counters whether the compile already has a lookup outcome"
  - "A compile that a rule refuses before the lookup preprocesses as with direct mode off (with -P), so its result key is the one of direct mode off. Before, rule K and a time macro in the source kept the line markers"
  - "Direct mode is for GCC and Clang only (other compiler kinds: rule flag), and only for the languages C, C++, Objective-C, Objective-C++ and assembler-with-cpp (a header or module build, also a .h input with no -x: rule flag)"
  - "-gcc-toolchain is denied, although the research list allows -g*: it is not a debug flag, and it changes the toolchain"
  - "A forced recache (cache_control is not Default) does no lookup, so it records no lookup outcome; a later refusal still counts under its rule"
  - "The offload-bundle case of process_preprocessed_file counts as include_not_modelled"
  - "The stats text closure is now `{label:<23} {number}`: the old lines print the same, and a longer label (direct misses, not allowed; direct not allowed: <rule>) keeps a blank before its number"

requirements-completed: []

duration: about 75 min
completed: 2026-12-29
---

# Phase 13 Plan 06: Direct outcome counts and the decision function Summary

**Each compile with direct mode on now counts one outcome in `slicecache stats` (hit, no entry, changed, not allowed, fault), and each refusal counts under its rule. One decision value in the fork refuses PCH and module flags, any `-Xclang`, each flag that is not on a const allow list, an implicit PCH next to an `-include`, and a time macro in an argument, before any direct read or write. The flags of a typical CMake build still give direct hits.**

## Performance

- **Started:** 2026-12-29T07:00:33Z
- **Completed:** 2026-12-29
- **Tasks:** 2 of 2
- **Files modified:** 10 in slicecache (1 new), 10 in the fork (1 new)

## Accomplishments

- **Counters (Task 1, D-04).** The fork's `PreprocessorCacheStorage::record_direct(DirectOutcome)` has an empty default. `generate_hash_key` records exactly one lookup outcome per compile with direct mode on:
  - `NotAllowed(rule)` when a rule refuses the compile before the lookup (`off`, `flag`, `time_macro`, `pch`, `path_define`);
  - `Fault` for an error of the direct get (the fault branch of 13-01), `NoEntry` for no entry or an entry that cannot be read, `Changed` when the entry's includes do not match, `Hit` before the hit returns.
  - A rule after the preprocessor (`too_new`, `time_macro` in an include, `incbin`, `include_not_modelled`, `path_define` on the text, `basedir_in_text`) records `EntryRefused(rule)` once, through `refuse_entry`.
- **slicecache side.** `DirectCounters` has `hits`, `misses_no_entry`, `misses_changed`, `misses_not_allowed`, `misses_fault` and a `Mutex<BTreeMap<&'static str, u64>>` per rule inside the owned counters. `NotAllowed` adds to `misses_not_allowed` and to its rule; `EntryRefused` only to its rule. The doc comment of `DirectCounters` states this. `SccacheStorage::record_direct` calls it. `Stats` has six new `#[serde(default)]` fields; `Counted` fills them; `slicecache stats` prints five lines and one line per rule (`direct not allowed: <rule>`).
- **Decision function (Task 2, D-05).** `compiler::direct_rules::Decision` starts allowed and keeps the first rule. Every existing refusal goes through it. A refused compile reads no entry and writes none (fork unit test `each_refused_compile_skips_the_read_and_the_write`).
- **Allow list (D-07).** `ARGUMENTS` is a sorted `const` table of (text, kind) with `Allow`, `AllowPrefix`, `Deny`, `DenyPrefix`, `IncludeDir` (no `.hmap`) and `Language` (`-x` values). The longest matching text wins; no match is a refusal. The GCC/Clang parser calls `allowed_in_direct_mode` for each argument and keeps the first refused one in `too_hard_for_preprocessor_cache_mode`. An `@file` argument is refused before it is read. This replaces the old check of `-Xpreprocessor` and `-Wp`, which a later `-stdlib=` or other preprocessor argument could clear.
- **Time macros in arguments (D-09, D-18)** and **implicit PCH (PITFALLS 6):** `holds_time_macro` over all argument lists, and `has_implicit_pch` for each `-include F` with `F.pch` or `F.gch` (file or folder) next to it.
- **Docs.** docs/cpp.md has `### When a compile does not use direct mode`: the allow list, the PCH and module flags, `-Xclang`, the implicit PCH, the time macro, and how to read the reasons in `slicecache stats`.

## Task Commits

| # | Commit | Repo | Message |
|---|--------|------|---------|
| 1 | `97513d9` | slicecache | test(13-06): add failing tests of the direct outcome counts and the direct-mode rules (RED) |
| 2 | `50c8a274` | fork | Direct mode: count the outcome of each compile, through one decision value |
| 3 | `a611e62` | slicecache | feat(13-06): count each direct outcome in slicecache stats; move the sccache fork to 50c8a274 (GREEN, Task 1) |
| 4 | `034c51d4` | fork | Direct mode: an allow list of flags, time macros in arguments and an implicit PCH |
| 5 | `da4017f` | slicecache | feat(13-06): the allow list of direct mode; move the sccache fork to 034c51d4 (GREEN, Task 2) |
| 6 | `a6e9ac71` | fork | Direct mode: a header map in any search folder is refused; a test of a refusal after the preprocessor |
| 7 | `21e4008` | slicecache | test(13-06): wait for the trigger's result in never_direct; check the rule lines of slicecache stats; move the sccache fork to a6e9ac71 |

The three fork commits are on `origin/slicecache-linked`, pushed fast-forward from `6951d750`. The pointer is at `a6e9ac71`. The `commits: 4` of the frontmatter counts the slicecache commits from the ledger (`27a5e78..HEAD`), as in 13-05; the fork commits are listed here.

## TDD Gate Compliance (red results)

| Test | When run red | Red result (actual) | Assessment |
|------|--------------|---------------------|------------|
| `the_stats_count_each_direct_outcome` | at `27a5e78` (fork `6951d750`) | FAILED: panicked at common/cpp.rs:257, `direct_misses_no_entry is not 1` | Valid red: the field did not exist |
| `pch_and_module_flags_are_never_direct` | same run (second red run, with the sibling wait) | FAILED: `["-Xclang", "-include-pch", "-Xclang", "inc/cfg.h.pch", …] must never be a direct hit`, `left: 2 right: 1` | Valid red: a direct hit with a PCH flag |
| `a_cmake_pch_build_gets_no_direct_hit` | same run | FAILED at the direct-hit check, `left: 2 right: 1` | Valid red: `main.c` with `-Xclang -include-pch` was a direct hit after `ninja -t clean` |
| `implicit_pch_beside_an_include_is_never_direct` | same run | FAILED: `["-include", "inc/cfg.h", …] must never be a direct hit`, `left: 2 right: 1` | Valid red |
| `a_time_macro_in_a_define_is_never_direct` | same run | FAILED: `["-DSTAMP=__TIME__", …] must never be a direct hit`, `left: 2 right: 1` | Valid red: the second compile would get the time of the first |
| `an_unknown_flag_is_never_direct` | same run | FAILED: `["-ansi", …] must never be a direct hit`, `left: 2 right: 1` | Valid red |
| `typical_build_flags_stay_direct` | same run | FAILED: `direct_misses_not_allowed`, `left: Null right: 0` | Red only by the missing field; both direct hits already worked. It is the positive control of the allow list |
| fork `a_direct_fault_is_counted` | written with the API (a run at HEAD is a compile error, INVALID_RED) | Mutation check: the Err arm recording `NoEntry` gave `left: [NoEntry] right: [Fault]` | Valid by mutation |
| fork `each_refused_compile_skips_the_read_and_the_write`, gcc `test_too_hard_for_preprocessor_cache_mode` (extended) | at fork `50c8a274` with the allow list switched off (`allowed_in_direct_mode` returning true) | FAILED: `["-ansi", "-c", "foo.c", "-o", "foo.o"] reads no entry`, `left: 1 right: 0`; and `left: None right: Some("-Xpreprocessor")` | Valid red by mutation |
| fork `a_refusal_after_the_preprocessor_is_counted_by_its_rule` | at `a6e9ac71` with the `EntryRefused` record of `refuse_entry` removed | FAILED: `left: [NoEntry] right: [NoEntry, EntryRefused("too_new")]` | Valid red by mutation: the path after the preprocessor is driven through `generate_hash_key` |
| fork `a_compile_with_no_entry_is_counted`, `an_unreadable_entry_is_counted_as_no_entry`, `a_refusal_before_the_lookup_is_counted`, `an_argument_file_is_not_direct`, direct_rules `each_allowed_family_passes`, `each_denied_form_is_refused`, `a_decision_only_goes_down`, `a_time_macro_in_an_argument_is_found`, `a_pch_beside_an_include_is_found`, `the_table_is_sorted_and_has_each_text_once`; slicecache-sccache `record_direct_counts_each_outcome` | written with the code | not run red: the API did not exist, so a red run would only be a compile error | No valid red; the integration reds above cover the behaviour |

**The first red run** (before the test fix in deviation 3) failed all five never-direct tests on the rule counter, not on the hit: at HEAD the second trigger compile was no direct hit because the writer had not stored the first trigger compile's entry yet.

## Test results

- Fork `cargo test --no-default-features --lib` (the whole lib): 753 passed, 0 failed (fork `a6e9ac71`). `compiler::` only: 518 passed at `034c51d4`, 511 at `50c8a274`.
- `cargo check --manifest-path third_party/sccache/Cargo.toml --no-default-features --benches`: exit 0 (the bench is not run).
- `cargo test -p slicecache --test direct_rules`: 7 passed at `21e4008` (the CMake test ran: cmake and ninja are on PATH, no skip line).
- Direct regressions (at `034c51d4` and again at `a6e9ac71`): `--test direct` 2/2, `--test direct_key` 5/5, `--test direct_depfile` 8/8, `--test cpp` 28/28, `--test stats` 4/4.
- `cargo test -p slicecache-sccache -p slicecache-api`: slicecache-sccache 9 passed. `cargo test -p slicecache --lib late_cache`: 12 passed.
- `cargo fmt --all --check` and the fork's `cargo fmt --check`: clean (at `21e4008`).
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 (at `21e4008`). The fork's 11 old warnings (cache.rs, storage.rs import of `CacheRead`, rust.rs, lru_disk_cache, server.rs) are printed as before; none is in a line that this plan changed.
- `cargo test --workspace` at `da4017f` (before the test-only follow-up `21e4008`, whose test binaries were run again above): exit 0, 718 passed, 0 failed, 1 ignored (the old `#[ignore]` in slicecache-net-libp2p tests/node.rs), over 57 test result lines. (710 at `cf9ea5f`; this plan adds 7 integration tests and the slicecache-sccache unit test.) No test server of the run was left.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A sixth outcome, `EntryRefused(rule)`**
- **Found during:** Task 1 design.
- **Issue:** The plan gives `DirectOutcome { Hit, NoEntry, Changed, Fault, NotAllowed(&'static str) }` and says that a refusal after the preprocessor adds only to the rule count. With one `NotAllowed`, the counter cannot tell the two cases apart: the storage serves concurrent compiles, and `path_define` and `time_macro` occur before and after the lookup.
- **Fix:** `NotAllowed(rule)` stays the pre-lookup outcome (the name that plans 13-07 to 13-09 use). `EntryRefused(rule)` is the refusal after the preprocessor. This is now part of the contract of `record_direct`.
- **Commit:** fork `50c8a274`

**2. [Rule 1 - Test] `-fmodules` has no direct outcome**
- **Issue:** The plan expects `direct_not_allowed.flag` to grow by 2 for the `-fmodules` pair. sccache refuses `-fmodules` (and `-fmodules-cache-path=`, `-fcxx-modules`, `-fimplicit-modules`, `-fbuiltin-module-map`, `-fprebuilt-module-path`, `--embed-dir=`, `-save-temps`) as `TooHard`: such a compile is not cached at all and never reaches `generate_hash_key`. The red run confirmed that `-fmodules` was no direct hit at HEAD either.
- **Fix:** For that pair, the test asserts no direct hit and no change of the five outcome counts. The flags stay in the allow-list table as denied, and the fork unit test covers them. They were not made cacheable.
- **Files:** crates/slicecache/tests/direct_rules.rs

**3. [Rule 1 - Test] The never-direct helper waits on state between the two trigger compiles**
- **Found during:** the first red run.
- **Issue:** The direct entry of the first trigger compile is stored by the detached writer. The second trigger compile could run before that, so a regression could pass the test unseen.
- **Fix:** Between the two, the helper compiles a new sibling source with no trigger and waits until `direct_puts` grows. The writer stores in order, so a wrong entry of the trigger would be stored by then. The second red run then failed on the hit, as planned. In `21e4008` the helper also waits, before the sibling, until the trigger compile stored or found its result (`puts + hits` grows): the direct entry goes to the writer only with a stored result, so under load the sibling's entry could otherwise come first. A wait on `puts` alone failed for the `-fmodules` pair, which is not cached, and for a second trigger that finds the result of the first.
- **Commits:** `97513d9`, `21e4008`

**4. [Rule 2 - Correctness] Other compilers and header or module languages are refused**
- The allow list is a list of GCC and Clang flags. The MSVC, Diab, TASKING, CICC and other parsers never use it, so without this rule their compiles would pass every flag. Now a compiler kind other than GCC or Clang, and a language other than C, C++, Objective-C, Objective-C++ and assembler-with-cpp, is refused with rule `flag`. The language rule also covers a `.h` input with no `-x`, which is a PCH build.
- **Commit:** fork `034c51d4`

**5. [Rule 2 - Correctness] An `@file` argument is checked before it is read**
- sccache reads an argument file and parses its contents, so the `@` never reaches the table. The parser now looks at the raw arguments first. Test: `an_argument_file_is_not_direct`.

**6. [Rule 2 - Correctness] A header map in any search folder is refused**
- Xcode gives header maps with `-iquote` as well as `-I`. `-iquote`, `-isystem` and `-idirafter` have the same `.hmap` check as `-I` now (fork `a6e9ac71`).

**7. [Rule 1 - Bug] The old `-Xpreprocessor`/`-Wp` check could be cleared**
- The old code set `too_hard_for_preprocessor_cache_mode` again for each preprocessor argument, so `-Xpreprocessor -M -stdlib=libc++` gave `None`. The new check keeps the first refused argument.

### Process notes

- **Files outside `files_modified`:** fork `src/cache/readonly.rs` and `src/cache/multilevel.rs` (they forward `record_direct`; without this, read-only mode would lose the counts), `src/lib.rs` (export of `direct_rules`, which also keeps the rule names that later plans use from a dead-code warning), `src/compiler/compiler.rs` (the unit tests next to the other `generate_hash_key` tests); slicecache `crates/slicecache-core/src/engine.rs`, `crates/slicecache-core/tests/engine.rs` and `crates/slicecache/tests/stats.rs` (the `Stats` literals and the exact stats tests).
- **gcc parser test:** it uses `-emit-pch` and not `-include-pch`, because the plain GCC table of that test does not know `-include-pch` (the value becomes a second input). The Clang path of `-include-pch` is in `each_refused_compile_skips_the_read_and_the_write` and the integration tests.
- **Requirements:** DIR-04 and DIR-05 stay pending. Plans 13-07 to 13-09 and 13-11 add more DIR-04 cases, and plan 13-10 adds the verify counters of DIR-05.
- **Stats text:** each never-direct case checks the line `direct not allowed: <rule>` of `slicecache stats` against the JSON count.
- **Test servers:** each integration test stops its server through `CppSandbox` (drop). No test server of this plan was left running.

## Known Stubs

None. The rule names `embed` and `probe` are defined and exported but not used yet; plans 13-07 and 13-08 use them.

## Threat Flags

None. The plan's threats T-13-16 (allow list, not a deny list), T-13-17 (time macros in `-D` values) and T-13-18 (each refusal counted by rule) are mitigated as planned; no new network, auth or file-access surface.

## Self-Check: PASSED

- Files: fork `src/compiler/direct_rules.rs`, `crates/slicecache/tests/direct_rules.rs`, this SUMMARY: found.
- Commits `97513d9`, `a611e62`, `da4017f`, `21e4008` are ancestors of HEAD; fork `50c8a274`, `034c51d4`, `a6e9ac71` are on `origin/slicecache-linked`.
- Acceptance greps: `fn record_direct` in fork storage.rs, `direct_not_allowed` in slicecache-api, the three named tests in direct_rules.rs, the heading in docs/cpp.md: found.
