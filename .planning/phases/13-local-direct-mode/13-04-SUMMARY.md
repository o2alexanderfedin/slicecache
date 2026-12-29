---
phase: 13-local-direct-mode
plan: 04
subsystem: cpp-direct-mode
status: complete
tags: [sccache, direct-mode, key, environment, working-folder, format-version]

requires:
  - phase: 13-local-direct-mode
    plan: 02
    provides: "the .d target rewrite after a direct hit, CACHE_VERSION 15, the d_root object"
provides:
  - "Fork: KEY_ENV_VARS, one const list for the normal and the direct key; the direct key adds DEVELOPER_DIR and SOURCE_DATE_EPOCH (DIRECT_KEY_ONLY_ENV_VARS); in_key_env / in_direct_key_env replace the two LazyLock sets"
  - "Fork: the direct key holds the working folder as the path from the tree root, both resolved (working_folder_in_key, path_from), and the dependency flag names (hash_dependency_flags)"
  - "Fork: a relative include path with .. is joined to the working folder before normalize_path"
  - "Fork: FORMAT_VERSION 3; add_result stores no mtime/ctime and takes no start time; read refuses a result key that is not 64 lowercase hex digits (Error::BadResultKey)"
  - "Fork: golden test a_direct_key_of_fixed_inputs_does_not_change (4746ddba…)"
  - "crates/slicecache/tests/direct_key.rs (5 tests)"
  - "docs/cpp.md: ### What the direct key holds"
affects: [13-05, 13-06, 13-07, 13-08, 13-09, 13-10, 13-11, 16, 17]

actuals:
  tokens: 12541
  tasks: 2
  commits: 5
plan_head_before: 1a40fe9172846df904d52fa5392428177c97f1a8
plan_head_after: 36fcf78e7474b277cc01c4528a6244f1e2a494e3

tech-stack:
  added: []
  patterns:
    - "One const name list read by both keys, with a lookup function; a unit test that each name of the normal list changes the direct key"
    - "Hash a fixed set of presence bytes for flags, so that the order and the values do not change the key"

key-files:
  created:
    - crates/slicecache/tests/direct_key.rs
  modified:
    - third_party/sccache (fork ae3bb769: src/compiler/{c,compiler,gcc,preprocessor_cache}.rs)
    - crates/slicecache/tests/direct_depfile.rs
    - crates/slicecache-sccache/src/lib.rs
    - docs/cpp.md

key-decisions:
  - "The dependency flags are read from the command line that the compiler gets (parsed_args.dependency_args), not from what the user wrote. The parser adds -MT <object> and -MF <object>.d to a -MD/-MMD compile that has none, so '-MD' and '-MD -MT x.o' give one key. The objects are the same; the 13-02 rewrite puts the right target in the .d"
  - "The working folder is the path from the tree root (compilation_tree_root) to it, after both are resolved with canonicalize. Stripping the basedirs (the plan's rule, first commit) made two build folders next to one tree both empty, because CppPaths makes such a folder a basedir; that was a wrong hit. Clones with the same layout keep one key; with no tree root or a folder that cannot be resolved, the whole path is hashed"
  - "add_result takes no start time: with no timestamps stored, the parameter had no use"
  - "The result key check is in PreprocessorCacheEntry::read, so every reader (direct lookup, the client-side put, --debug-preprocessor-cache) refuses a bad entry"
  - "The golden direct key test is #[cfg(unix)]: the key holds paths"

requirements-completed: []
requirements-partial:
  - "DIR-04: the environment and working-folder cases. Plans 13-06 to 13-09 and 13-11 cover the rest (shadowing, #embed, __has_include, PCH, time macros), so REQUIREMENTS.md keeps DIR-04 open"

coverage:
  - id: K1
    description: "A changed MACOSX_DEPLOYMENT_TARGET or CCC_OVERRIDE_OPTIONS is a direct miss, and the object equals a compile without the cache"
    requirement: DIR-04
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/direct_key.rs#a_deployment_target_change_is_a_direct_miss, a_compiler_override_change_is_a_direct_miss"
        status: pass
      - kind: unit
        ref: "fork preprocessor_cache.rs#the_direct_env_covers_the_normal_env"
        status: pass
  - id: K2
    description: "One source compiled from two working folders with -I. is not a direct hit the second time, and the object is right: two folders in one tree (absolute and ../ source spellings) and two build folders next to the tree"
    requirement: DIR-04
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/direct_key.rs#relative_include_from_two_cwds_is_not_a_wrong_hit, a_source_above_the_working_folder_from_two_cwds, two_build_folders_outside_the_tree_are_not_a_wrong_hit"
        status: pass
      - kind: unit
        ref: "fork preprocessor_cache.rs#the_direct_key_has_the_working_folder_from_the_tree_root, the_path_from_a_folder_to_another; c.rs#an_include_above_the_working_folder_is_that_file"
        status: pass
  - id: K3
    description: "The dependency flag names are in the direct key, their values are not"
    requirement: DIR-04
    verification:
      - kind: unit
        ref: "fork preprocessor_cache.rs#the_direct_key_has_the_dependency_flag_names; gcc.rs#test_parse_arguments_md_always_names_a_target_and_a_depfile"
        status: pass
  - id: K4
    description: "Entries hold no timestamps; FORMAT_VERSION 3; golden direct key; a bad result key or another format is a miss"
    requirement: DIR-04
    verification:
      - kind: unit
        ref: "fork preprocessor_cache.rs#an_entry_from_a_copy_of_the_tree_has_the_same_bytes, a_direct_key_of_fixed_inputs_does_not_change, an_entry_with_a_bad_result_key_is_not_read, an_entry_of_another_format_is_not_read"
        status: pass
  - id: K5
    description: "Direct hits in a second folder still work"
    requirement: DIR-06
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/direct_depfile.rs (8 tests)"
        status: pass

duration: 150min
completed: 2026-12-29
---

# Phase 13 Plan 04: What the direct key holds Summary

**The direct key now hashes every variable of the normal key plus `DEVELOPER_DIR` and `SOURCE_DATE_EPOCH` from one const list, the working folder as the path from the project root, and the names of the dependency flags. Direct entries hold no timestamps, `FORMAT_VERSION` is 3 with a golden key test, and an entry that names a result key that is not 64 lowercase hex digits is a miss. On the way, a fork bug was fixed: a relative include path with `..` named the wrong file.**

## Accomplishments

- **One env list (D-10, D-19).** `KEY_ENV_VARS` (13 names) in preprocessor_cache.rs is the list of the normal key. `HashKeyParams::compute` in c.rs reads it through `in_key_env`. The direct key reads it through `in_direct_key_env`, which also takes `DIRECT_KEY_ONLY_ENV_VARS` (`DEVELOPER_DIR`, `SOURCE_DATE_EPOCH`). The two `LazyLock` sets are gone. The old direct list was a subset of the normal list, so the union is the normal list plus the two names. The normal key does not change: it still checks membership in the same order.
- **Working folder (D-21).** `preprocessor_cache_entry_hash_key` takes `cwd`. `working_folder_in_key` hashes the path from the tree root (`compilation_tree_root`) to the working folder, after both are resolved with `canonicalize`, because the input and the working folder can spell the root in other ways (`/tmp` and `/private/tmp`). Two folders of one tree give two keys, and so do two build folders next to the tree. The same folder in two clones with the same layout gives one key, so the out-of-tree clones of 13-02 still share entries. With no tree root, or a folder that cannot be resolved, the key holds the whole path. The first version stripped the basedirs as `hash_arguments` does; see deviation 7.
- **Dependency flags.** `hash_dependency_flags` hashes one byte each for `-MD`, `-MMD`, `-MP`, `-MG`, `-MF`, `-MT` and `-MQ` in `parsed_args.dependency_args`. The value after `-MF`, `-MT` or `-MQ` is skipped, also when it looks like a flag. Neither the order nor the values change the key.
- **Includes above the working folder (Rule 1 fix).** `normalize_path` drops a `..` that has nothing left to pop. So `../src/h.h` (a build folder) became `src/h.h` and then `<cwd>/src/h.h`, which is another file or no file. A relative path with `..` is now joined to the working folder first, and `remember_include_file` also compares the include with the normalized input path.
- **No timestamps (D-13).** `add_result` writes `mtime: None, ctime: None` and no longer takes a start time. The fork call in `generate_hash_key`, three fork tests and the `direct_entry` test helper in slicecache-sccache were updated.
- **FORMAT_VERSION 3 and a golden key.** `a_direct_key_of_fixed_inputs_does_not_change` pins `4746ddba5ddca837896aeccfd96fbe2c22eedbe804ef18a87396762631864d5f` (after the working-folder fix; it was `4f2c1661…` at fork `32d790d9`). At `32d790d9`, with `FORMAT_VERSION` set back to 2, the test failed with `6ba034ea…`. It gives the same value in each run, with another temp folder each time.
- **Result key check.** `PreprocessorCacheEntry::read` returns `Error::BadResultKey` when a result key is not `RESULT_KEY_LEN` (`2 * blake3::OUT_LEN`) lowercase hex digits. `read_preprocessor_cache_entry` turns any `read` error into a miss. Two fork tests used non-hex keys through `read` (`test_preprocessor_cache_entry_roundtrip`, compiler.rs `compile_after_a_direct_hit`); they now use 64-digit keys.
- **Docs.** docs/cpp.md has a new subsection `### What the direct key holds`.

## Task Commits

| # | Commit | Repo | Message |
|---|--------|------|---------|
| 1 | `3f0d718` | slicecache | test(13-04): add failing tests: env and working folder in the direct key (RED) |
| 2 | `bb6cee8a` | fork | Direct key: one env list with the normal key, the working folder and the dependency flags |
| 3 | `92d7007` | slicecache | chore(13-04): move the sccache fork to bb6cee8a (GREEN, Task 1) |
| 4 | `32d790d9` | fork | Direct entries hold no timestamps; FORMAT_VERSION 3; a bad result key is a miss |
| 5 | `f08e68f` | slicecache | feat(13-04): move the sccache fork to 32d790d9; document what the direct key holds (GREEN, Task 2) |
| 6 | `dbdb711` | slicecache | docs(13-04): complete the plan of what the direct key holds |
| 7 | `ae3bb769` | fork | Direct key: the working folder as the path from the tree root |
| 8 | `36fcf78` | slicecache | fix(13-04): two build folders next to one tree get two direct keys |

All three fork commits are on `origin/slicecache-linked`, pushed fast-forward from `f8a551af`.

## TDD Gate Compliance (red results)

| Test | When run red | Red result (actual) | Assessment |
|------|--------------|---------------------|------------|
| `a_deployment_target_change_is_a_direct_miss` | at `1a40fe9` (fork `f8a551af`) | FAILED: `MACOSX_DEPLOYMENT_TARGET=14.0 must not be a direct hit`, `left: 2 right: 1` | Valid red: the 11.0 entry gave a direct hit |
| `a_compiler_override_change_is_a_direct_miss` | same run | FAILED: `CCC_OVERRIDE_OPTIONS=+-DOVR=2 must not be a direct hit`, `left: 2 right: 1` | Valid red |
| `relative_include_from_two_cwds_is_not_a_wrong_hit` | same run | FAILED: `a compile in b must not be a direct hit`, `left: 2 right: 1` | Valid red: folder b got the entry of folder a |
| `a_source_above_the_working_folder_from_two_cwds` (`../common/x.c`) | at `1a40fe9`, run as a variant of the test above | FAILED: `direct_puts is not 1` (the positive control); the server log said `Failed to stat include file …/cwds/a/common/x.c` and `Disabling preprocessor cache mode` | Valid red, but not for the wrong hit: it found the `..` bug (deviation 1) |
| fork `the_direct_env_covers_the_normal_env` | with the new parameters and the old list (a stub) | FAILED: `assertion left != right failed: MACOSX_DEPLOYMENT_TARGET` | Valid red |
| fork `the_direct_key_has_the_dependency_flag_names` | same stub | FAILED: `key(&[]) == key(&["-MD"])` | Valid red |
| fork `the_direct_key_has_the_working_folder_without_basedirs` (now `…_from_the_tree_root`) | same stub | FAILED: `two folders in one tree` | Valid red |
| `two_build_folders_outside_the_tree_are_not_a_wrong_hit` | at `f08e68f` (fork `32d790d9`) | FAILED: `a compile in b must not be a direct hit`, `left: 2 right: 1` | Valid red: the basedir rule made both build folders empty in the key |
| fork `test_parse_arguments_md_always_names_a_target_and_a_depfile` | written after the code | ok | Guard: it pins what docs/cpp.md says about `-MD` and `-MT` |
| fork `an_include_above_the_working_folder_is_that_file` | before the fix | FAILED: the include list was `[…/build/src/h.h, …/build/src/x.c]`, wanted `[…/src/h.h]` | Valid red: the entry named the wrong files |
| fork `an_entry_from_a_copy_of_the_tree_has_the_same_bytes` | at fork `bb6cee8a`, with a start time in the future | FAILED: `the two entries differ` | Valid red: the mtimes were stored |
| fork `an_entry_with_a_bad_result_key_is_not_read` | same run | FAILED at the key `"result"` (read gave Ok) | Valid red |
| fork `an_entry_of_another_format_is_not_read` | same run | FAILED: version byte 2 was read | Valid red |
| fork `a_direct_key_of_fixed_inputs_does_not_change` | same run, with a placeholder | FAILED: `left: "6ba034ea…" right: "GOLDEN"` | A golden test has no real red. The check: with `FORMAT_VERSION` 2 it fails with `6ba034ea…` |

## Test results

- Fork `cargo test --no-default-features --lib`: 734 passed, 0 failed (fork `ae3bb769`). The fork's `cargo fmt -- --check` is clean.
- `cargo test -p slicecache --test direct --test direct_key --test direct_depfile --test cpp`: direct 2/2, direct_key 5/5, direct_depfile 8/8, cpp 28/28.
- `cargo test -p slicecache-sccache`: 7 passed.
- `cargo fmt --all --check` is clean, and so is the fork's `cargo fmt`.
- `cargo clippy --workspace --all-targets -- -D warnings` at `36fcf78`: exit 0. The fork's 11 old warnings (cache.rs, storage.rs, rust.rs, lru_disk_cache, server.rs) are printed as before; none is in a file of this plan.
- `cargo test --workspace` at `36fcf78`: exit 0, 709 passed, 0 failed, 1 ignored (the old `#[ignore]` in slicecache-net-libp2p tests/node.rs), over 56 test binaries. (At `f08e68f` it was 708 passed.)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A relative include path with `..` named a file below the working folder**
- **Found during:** Task 1, when the plan's test spelling (`-I. -c ../common/x.c` in folder `a`) wrote no direct entry.
- **Issue:** `process_preprocessor_line` called `normalize_path` (copied from cargo) on the marker path `../common/x.c`. On a relative path, `normalize_path` drops a leading `..`, which gave `common/x.c`, and `remember_include_file` then joined it to the working folder. When no such file is there, the compile gets no direct entry (a lost hit). When a file of that name is there, for example a build folder that holds `src/h.h`, the entry records the wrong file, and an edit of the real header does not change the lookup: a wrong hit.
- **Fix:** a relative path that has a `..` is joined to the working folder before it is normalized. `remember_include_file` also compares with the normalized input path, so the input is not recorded as an include.
- **Files:** fork src/compiler/c.rs. Test: `an_include_above_the_working_folder_is_that_file`. Integration: `a_source_above_the_working_folder_from_two_cwds`.
- **Commit:** fork `bb6cee8a`, pointer `92d7007`

**2. [Process] The D-21 test uses an absolute source path, and a second test uses the plan's `../common/x.c`**
- With `../common/x.c`, the input path in the key (`a/../common/x.c` and `b/../common/x.c` after the basedir is stripped) already differs between the two folders. So that spelling does not test the working-folder part of the key. `relative_include_from_two_cwds_is_not_a_wrong_hit` uses the absolute source path, which is the same text in both folders. `a_source_above_the_working_folder_from_two_cwds` keeps the plan's spelling. Both share the helper `two_cwds`.

**3. [Rule 1 - Test] direct_depfile `a_result_without_a_depfile_is_a_miss_not_a_failed_build` waited on the wrong state**
- **Found during:** Task 1. It failed with `a direct hit, left: 0 right: 1`.
- **Root cause:** With the dependency flags in the direct key, the `-MD` compile has its own direct key. Its first compile runs the preprocessor (which writes the `.d`) and gets a normal hit on the result without a `.d`. Its direct entry then names that result. Only the next `-MD` compile reaches the result through the direct entry. That compile is the case the test is about: a miss and a compile, never a failed build. The compile after it is a direct hit with a `.d`.
- **Fix:** the test waits for `direct_puts` 2 and checks the steps in that order: the miss (no direct hit, `.d` right, a new put), then the direct hit. The doc comment says why.
- **Commit:** `92d7007`

**4. [Design] Dependency flags from the effective command line**
- The plan says "whether -MF, -MT, -MQ are given". The fork reads `parsed_args.dependency_args`, and the parser adds `-MT <object>` and `-MF <object>.d` to every `-MD`/`-MMD` compile that has none. So `-MD` and `-MD -MT x.o` give one key. The compiler gets the same flags in both cases, so the objects are the same. The 13-02 rewrite puts the target of each compile into the `.d`. docs/cpp.md says this. `-MG` is not in the fork's flag table, so it reaches the key as a common argument as well.

**5. [Process] add_result lost its start parameter**
- With no timestamps stored, the parameter had no use. Its callers changed: fork c.rs (`generate_hash_key` and two tests), compiler.rs (one test), preprocessor_cache.rs (tests), and `direct_entry` in crates/slicecache-sccache (with its now unused `SystemTime` import).

**6. [Process] DIR-04 stays open in REQUIREMENTS.md**
- `requirements.mark-complete DIR-04` checked the box, but DIR-04 also names shadowing, `#embed`, `__has_include`, PCH flags and time macros, which plans 13-06 to 13-09 and 13-11 cover. I reverted that change. This plan covers the environment and working-folder cases of DIR-04.

**7. [Rule 1 - Bug] Two build folders next to one tree shared a direct key**
- **Found during:** review, after the first SUMMARY.
- **Issue:** the first version stripped the basedirs off the working folder. CppPaths makes a build folder outside the project a basedir of its own compile, so `build-a` and `build-b` of one tree both became empty in the key. With `-I.`, the compile in `build-b` got a direct hit with the header of `build-a`: a wrong object. The old key, with no working folder, had the same hit.
- **Fix:** the key holds the path from the tree root to the working folder (`../build-a`, `../build-b`), with both paths resolved.
- **Files:** fork src/compiler/preprocessor_cache.rs; crates/slicecache/tests/direct_key.rs; docs/cpp.md.
- **Commit:** fork `ae3bb769`, pointer `36fcf78`

## Deferred Issues

- **A relative include path outside every basedir gives a wrong direct hit in another clone.** This bug was there before this plan. A probe showed it: with `-I../inc` from `<clone>/build`, where `<clone>/inc` is outside the project and not an extra root, the compile in a second clone was a direct hit with the object of the first clone. The entry records that header by its absolute path and does not pin the result to the tree. See `deferred-items.md` for the case, the cause and a likely fix (pin a result when such an include has a relative spelling). It fits plan 13-08, which changes `ResultEntry` and `FORMAT_VERSION`. DIR-04 stays open.

## Known Stubs

None.

## Threat Flags

None. T-13-11 (one env list and the unit test), T-13-12 (the working folder in the key and the two-folder tests) and T-13-13 (another format and a bad result key read as no entry) are mitigated as planned. The `..` fix closes another case of T-13-12, where an entry named the wrong header. No package was added.

## Next Phase Readiness

- Later plans that change the direct key inputs or the entry format must raise `FORMAT_VERSION` and pin the new golden value in `a_direct_key_of_fixed_inputs_does_not_change`.
- The research's tombstone idea (a 1-byte entry with another version byte) still works: `read` gives `UnknownFormat` for it.
- `FILE_DIGESTS` is still a static. That is plan D-14's work.

## Self-Check: PASSED

- Files: crates/slicecache/tests/direct_key.rs and this SUMMARY are present.
- Commits 3f0d718, 92d7007, f08e68f, dbdb711 and 36fcf78 are ancestors of HEAD. Fork commits bb6cee8a, 32d790d9 and ae3bb769 are on origin/slicecache-linked, and the pointer is ae3bb769.
- All acceptance greps of both tasks give the expected values (`"DEVELOPER_DIR"` 2, the other greps 1).
