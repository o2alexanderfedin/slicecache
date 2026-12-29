---
phase: 13-local-direct-mode
plan: 02
subsystem: cpp-direct-mode
status: complete
tags: [sccache, direct-mode, depfile, make, ninja, cherry-pick]

requires:
  - phase: 13-local-direct-mode
    provides: "13-01: direct mode behind the switch direct_mode, direct_sandbox and the direct test helpers"
provides:
  - "Fork: upstream 1287db4b cherry-picked (mangle_depfile, unmangle_depfile, write_output, CACHE_VERSION 15)"
  - "Fork: Compilation::depfile_target (c.rs): the -MT value, the -MQ value quoted for make, or the -o path"
  - "Fork: with_depfile_target puts this compile's target in a restored .d (the ccache rule)"
  - "Fork: -MD/-MMD without -MF registers the .d as the output \"d\" (GCC and Clang)"
  - "Fork: an output fault on a direct hit is a miss; CacheRead::missing_object, so no output is written before every object is known"
  - "Fork: a .d whose tree root make must escape is pinned to that root (object d_root); in another root it is a miss"
  - "Fork: -MP with no -MD or -MMD registers no .d output"
  - "crates/slicecache/tests/direct_depfile.rs (8 tests)"
  - "docs/cpp.md: ### The .d file after a direct hit"
affects: [13-04, 13-05, 16, 17]

actuals:
  tokens: 19000
  tasks: 3
  commits: 9
plan_head_before: 4e44100f3ecf397762f4482a1baf10093d099493
plan_head_after: 6d6a787912fe0fa60349ae6eab52c600002d5583

tech-stack:
  added: []
  patterns:
    - "Rewrite the first target of a restored .d (text before the first \": \") with the target that the compiler was given"
    - "Check that an entry holds every needed object before the first output is written"

key-files:
  created:
    - crates/slicecache/tests/direct_depfile.rs
  modified:
    - third_party/sccache (fork f8a551af: src/compiler/{compiler,c,gcc,preprocessor_cache}.rs, src/cache/{cache_io,utils}.rs, src/util.rs, docs/Local.md, tests/system.rs)
    - docs/cpp.md

key-decisions:
  - "The target rewrite needed code: the target test was red also after the cherry-pick (b.d named a.o)"
  - "-MQ quoting follows Clang's QuoteTarget and GCC's munge ($ -> $$, # -> \\#, a space or tab gets a backslash and the backslashes before it are doubled), not ccache's escape_filename, so a hit writes the same bytes as the compiler on a miss"
  - "The implicit .d is registered only for GCC and Clang, whose default path (output with the extension .d) is known; nvcc and others keep their old outputs"
  - "depfile_target is None for MSVC: its -MT picks a runtime library"
  - "A tree root that make must escape is pinned, not mangled: compilers escape it in different ways, so the stored .d keeps the root and only a compile in that root restores it"
  - "A missing object is reported as DecompressionFailure (as get_object already did), so a normal hit stays a miss for it; only a direct hit turns other output errors into a miss"

requirements-completed: [DIR-03, DIR-06, DIR-01]

coverage:
  - id: D1
    description: "After a direct hit in a second folder, each .d names that folder's headers, make -q has no work, and an edit of a header there makes work"
    requirement: DIR-03
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/direct_depfile.rs#make_finds_no_work_after_a_direct_hit_in_another_folder"
        status: pass
      - kind: integration
        ref: "crates/slicecache/tests/direct_depfile.rs#a_project_root_without_git_shares_direct_entries"
        status: pass
  - id: D2
    description: "Out-of-tree ninja in a second folder: direct hits, ninja -n has no work, ninja -t deps lists that folder's headers"
    requirement: DIR-06
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/direct_depfile.rs#ninja_finds_no_work_after_a_direct_hit_in_another_folder"
        status: pass
  - id: D3
    description: "The .d target after a direct hit is the -o path, the -MT value or the quoted -MQ value; -MD without -MF writes the .d"
    requirement: DIR-03
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/direct_depfile.rs#the_depfile_names_this_target_after_a_direct_hit"
        status: pass
      - kind: integration
        ref: "crates/slicecache/tests/direct_depfile.rs#an_implicit_depfile_is_written_on_a_direct_hit"
        status: pass
      - kind: unit
        ref: "fork compiler.rs#the_target_of_a_depfile_is_rewritten, a_restored_depfile_names_this_target; c.rs#the_dependency_target_is_the_last_target_flag"
        status: pass
  - id: D4
    description: "A direct hit never fails the build: a result without a needed .d, a result that is gone, or an output fault is a miss and a compile"
    requirement: DIR-01
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/direct_depfile.rs#a_result_without_a_depfile_is_a_miss_not_a_failed_build"
        status: pass
      - kind: unit
        ref: "fork compiler.rs#a_direct_hit_whose_result_is_gone_compiles, a_direct_hit_that_cannot_write_its_outputs_compiles, a_missing_object_writes_no_output"
        status: pass
  - id: D6
    description: "A tree root that make must escape never gives a .d that names another folder; -MP alone is still cached"
    requirement: DIR-03
    verification:
      - kind: unit
        ref: "fork compiler.rs#a_depfile_of_a_root_that_needs_escaping_stays_in_its_tree; gcc.rs#test_parse_arguments_mp_alone_has_no_depfile"
        status: pass
  - id: D5
    description: "Guards: a header under an extra root stays right in another folder; the .d is not newer than the object"
    requirement: DIR-06
    verification:
      - kind: integration
        ref: "crates/slicecache/tests/direct_depfile.rs#a_header_under_an_extra_root_stays_right_in_another_folder, the_depfile_is_written_before_the_object"
        status: pass

duration: 135min
completed: 2026-12-29
---

# Phase 13 Plan 02: The .d file after a direct hit Summary

**A direct hit now writes a `.d` that names the headers of its own folder and its own target (`-o`, `-MT` or quoted `-MQ`), also for `-MD` with no `-MF`. Any fault while it writes its outputs is a miss and a compile, never a failed build. This uses upstream `1287db4b`, cherry-picked into the fork, plus two fork commits.**

## Performance

- **Started:** about 2026-12-29T02:30Z
- **Completed:** 2026-12-29T04:45Z
- **Tasks:** 3 of 3
- **Files:** 9 in the fork, 3 in slicecache (1 test file, docs/cpp.md, deferred-items.md)

## Accomplishments

- **Cherry-pick of `1287db4b`.** It is fork commit `738bfe7c`, made with `-x`. The `.d` is stored with the tree root replaced by a marker, and the root of the restoring compile is put back. `write_output()` and `replace_basedirs()` are new. `CacheRead`'s outputs are written with the `.d` first. `CACHE_VERSION` is now 15. The golden test `keys_of_fixed_inputs_do_not_change` now expects `cd7b0b33…`, `4804b999…` and `036f8025…`.
- **Target rewrite (Task 2).** `Compilation::depfile_target()` is new in c.rs. It gives the last `-MT` or `-MQ` of `dependency_args`, and the argument parser always adds `-MT <output>` when a `-MD`-style flag has no target. `with_depfile_target` in compiler.rs puts that target before the first `": "` of the restored `.d`, as ccache's `write_dependency_file` does.
- **Implicit `.d` (Task 2).** gcc.rs registers `<output>.d` as the output `"d"` when `-MD` or `-MMD` has no `-MF`, for GCC and Clang (sccache #3248).
- **Never a failed build (Task 3).** On a `DirectCacheType::Hit`, an extraction error that is not a `DecompressionFailure` is now `Miss(CacheReadError)`, with a debug line. `extract_outputs` first calls `CacheRead::missing_object`, so it writes no output unless every needed object is in the entry.
- **A root that make must escape (review fix).** A compiler writes a root that has a space, a tab, `#` or `$` in escaped form, so `mangle_depfile` cannot find it. Such a root is now stored next to the `.d` as the object `d_root` (`root_kept_in_depfile`). Only a compile in the same root restores that `.d`, and in another root the compile is a miss.
- **`-MP` alone (review fix).** The implicit `.d` is registered only when `-MD` or `-MMD` is present. `-MP` by itself writes no `.d`, and registering one would have kept such compiles out of the cache.
- **Docs.** docs/cpp.md has the new subsection `### The .d file after a direct hit`.

## Conflict resolution of the cherry-pick

The conflict list was taken again with `git diff --name-only --diff-filter=U` after the cherry-pick, not from the research simulation. Only `src/compiler/compiler.rs` had conflicts, in 3 hunks. All other files merged on their own, including the fork's 13-01 changes in c.rs and preprocessor_cache.rs.

1. **The `use` lines.** I kept both `out_dir::OutDirCheck` and `preprocessor_cache::{mangle_depfile, unmangle_depfile}`.
2. **The hit extraction.** I kept the fork's `extract_start` timing and its debug line. The call is now `extract_outputs(entry, filtered_outputs, depfile_root.clone(), …)`, and the result goes through `match extracted`. I kept upstream's `Ok(false)` miss branch. `filtered_outputs.extend(link_objects)` still runs before the extraction.
3. **The miss put.** I kept the fork's `async` block with `link_report` and `out_dir_check`. Its first call is now `outputs_to_cache_entry(outputs, storage.plain_entries(), depfile_root, &pool)`.
4. **Semantic conflict.** `outputs_to_cache_entry` takes the new parameter `plain: bool` and passes it to `CacheWrite::from_objects(outputs, plain, pool)`. I updated upstream's three depfile tests to match.

The commit keeps its upstream author. The committer is the fork owner. The `-x` line is in the message, and the `Co-Authored-By` trailer comes last.

## Task Commits

| # | Commit | Repo | Message |
|---|--------|------|---------|
| 1 | `44043a4` | slicecache | test(13-02): add failing tests for the .d file after a direct hit in another folder (RED) |
| 2 | `738bfe7c` | fork | Improve basedir support for dependency files (#3087), cherry-pick of `1287db4b` |
| 3 | `cb78e34` | slicecache | chore(13-02): move the sccache fork to 738bfe7c (GREEN, Task 1) |
| 4 | `b5751bc` | slicecache | test(13-02): add failing tests for the .d target and the implicit .d after a direct hit (RED) |
| 5 | `cad87bf2` | fork | A dependency file from the cache names this compile's target; -MD without -MF writes it |
| 6 | `4fc8ad9` | slicecache | chore(13-02): move the sccache fork to cad87bf2 (GREEN, Task 2) |
| 7 | `c64d0d7` | slicecache | test(13-02): a result without a .d is a miss for a compile that wants one (guard) |
| 8 | `f604b198` | fork | A direct hit that cannot write its outputs is a miss, never a failed build |
| 9 | `c2953a9` | slicecache | feat(13-02): pointer to f604b198 and the docs/cpp.md subsection (GREEN, Task 3) |
| 10 | `5161aff` | slicecache | style(13-02): format tests/direct_depfile.rs |
| 11 | `061443b` | slicecache | docs(13-02): complete the plan of the .d file after a direct hit |
| 12 | `f8a551af` | fork | A .d of a root that make must escape stays in its tree; -MP alone has no .d |
| 13 | `6d6a787` | slicecache | fix(13-02): pointer to f8a551af, the docs bullet, deferred-items.md removed |

All four fork commits are on `origin/slicecache-linked`, pushed fast-forward. Each fork commit holds its own unit tests and its fix, as in 13-01. The red runs of those unit tests came before the fixes; see the table below.

## TDD Gate Compliance (red results)

| Test | When run red | Red result (actual) | Assessment |
|------|--------------|---------------------|------------|
| `make_finds_no_work_after_a_direct_hit_in_another_folder` | at `5f59a40` (fork `38048d8e`) | FAILED: `it names /tmp/slc-…/make/one` (each `.d` named folder one) | Valid red. The `make -q` step after the touch was not reached |
| `a_project_root_without_git_shares_direct_entries` | same run | FAILED: `it names /tmp/slc-…/make/one` | Valid red |
| `ninja_finds_no_work_after_a_direct_hit_in_another_folder` | same run | FAILED: `ninja -t deps` lists no header of folder two | Valid red |
| `a_header_under_an_extra_root_stays_right_in_another_folder` | same run | ok | Guard, as planned |
| `the_depfile_is_written_before_the_object` | same run | ok | Guard, as planned |
| `the_depfile_names_this_target_after_a_direct_hit` | at HEAD, and again after the cherry-pick (fork `738bfe7c`) | FAILED both times: `left: "a.o" right: "b.o"` | Valid red. D-15: the target rewrite needed code |
| `an_implicit_depfile_is_written_on_a_direct_hit` | at HEAD, and after the cherry-pick | FAILED: `…/implicit/w.d: No such file or directory` | Valid red |
| `a_result_without_a_depfile_is_a_miss_not_a_failed_build` | at HEAD, and before the Task 3 code | ok | **Not red.** Research finding 5 does not hold at this fork. `get_object` turns a missing name into `DecompressionFailure`, and the hit path already maps that to `Miss(CacheReadError)`. It stays as a guard |
| fork `a_missing_object_writes_no_output` | before the Task 3 code | FAILED: `the .d of an entry with no object` (the `.d` was written, then the missing `obj` failed) | Valid red: a miss left a stale `.d` |
| fork `a_direct_hit_that_cannot_write_its_outputs_compiles` | before the Task 3 code | FAILED: `failed to persist temporary file: Is a directory (os error 21)` from `get_cached_or_compile` | Valid red: the error was returned, which the server answers with retcode -2 |
| fork `a_direct_hit_whose_result_is_gone_compiles` | before the Task 3 code | ok | Guard. A result miss after a direct hit already compiles |
| fork `a_depfile_of_a_root_that_needs_escaping_stays_in_its_tree` | at fork `f604b198` | FAILED: `another tree must miss` (the `.d` of root `a b` was restored in root `b`, naming the first tree) | Valid red |
| fork `test_parse_arguments_mp_alone_has_no_depfile` | with the `-MD`/`-MMD` guard taken out | FAILED: `outputs contains 2 elements, expected 1` | Valid red |
| fork `the_target_of_a_depfile_is_rewritten`, `a_restored_depfile_names_this_target`, `the_dependency_target_is_the_last_target_flag` | written with the function | not run red; the functions did not exist yet, so a red run would only be a compile error | No valid red. The integration test above is the red for this code |

## Test results

- Fork `cargo test --no-default-features --lib`: 724 passed, 0 failed at `f8a551af`. At `f604b198` the counts were 722, with `compiler::` 488 and `cache::` 124.
- `cargo test -p slicecache --test direct_depfile --test direct --test cpp --test sccache`: direct_depfile 8/8, direct 2/2, cpp 28/28, sccache 36/36.
- `cargo fmt --all --check` is clean, and the fork's `cargo fmt --check` is clean.
- `cargo clippy --workspace --all-targets -- -D warnings` exits 0. The fork still has its 11 old warnings (cache.rs, storage.rs, rust.rs, mock_storage.rs). None is in a file that this plan changed.

## Workspace run

After the rebase on 13-03 and the review fix (HEAD `6d6a787`, fork `f8a551af`):

- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
- `cargo test --workspace`: 704 passed, 0 failed, 1 ignored (the old `#[ignore]` in slicecache-net-libp2p tests/node.rs), over 46 test binaries. This includes 13-03's `peers` tests and `direct_depfile` 8/8.

## Decisions Made

- **The target rewrite needed code.** The target test was red at HEAD and again after the cherry-pick.
- **`-MQ` quoting.** It follows the compiler (Clang's `QuoteTarget`, GCC's `munge`), not ccache's `escape_filename`. ccache also escapes `\` and `:`, so its bytes would differ from what the compiler writes on a miss. The `-o` path is used as written, because the fork gives it to the compiler as `-MT <output>`.
- **The implicit `.d` is for GCC and Clang only.** Their default path is known. nvcc maps `-MD` to its own flags, so its outputs do not change.
- **Missing objects.** A missing object is still a `DecompressionFailure`. Thus a normal hit behaves as before (a miss), but now writes nothing first.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Correctness] The pre-check went into cache_io.rs, which Task 3 does not list**
- **Found during:** Task 3
- **Issue:** Before any write, the pre-check must know whether the entry holds an object. `is_path_null` and the zip archive are private to cache_io.rs.
- **Fix:** I added `CacheRead::missing_object(&self, &[FileObjectSource])`, which uses `ZipArchive::index_for_name`.
- **Commit:** fork `f604b198`

**2. [Rule 1 - Bug] depfile_target is off for MSVC**
- **Found during:** Task 2
- **Issue:** For MSVC, `-MT` selects a runtime library, not a make target.
- **Fix:** `CCompilation::depfile_target` returns None when the kind is Msvc.
- **Commit:** fork `cad87bf2`

**3. [Process] The Task 3 integration test is a guard, not a red**
- See the TDD table. The red for Task 3 comes from the two fork unit tests.

**4. [Process] The tests of each task were committed in that task**
- The whole test file was run once at HEAD to record the reds. The tests of Tasks 2 and 3 were then held back, so that the verify command of each task (`--test direct_depfile`) passes when its task ends.

**5. [Process] Rebase on 13-03**
- 13-03 pushed while this plan ran. My 7 commits were rebased on `4e44100` with no conflict. `plan_head_before` is that new base.

**6. [Rule 1 - Bug] A root that make must escape kept its path in a stored `.d`**
- **Found during:** review, after the first SUMMARY
- **Issue:** `mangle_depfile` looks for the raw root, but the `.d` holds the escaped root (`a\ b`). A direct hit in another folder then wrote a `.d` that named the first folder. That breaks must-have 1 and T-13-05.
- **Fix:** I added `root_kept_in_depfile` and the entry object `d_root`. `extract_outputs` gives `Ok(false)`, a miss, when this compile's root is not the stored one. Fork test: `a_depfile_of_a_root_that_needs_escaping_stays_in_its_tree`.
- **Commit:** fork `f8a551af`, pointer `6d6a787`

**7. [Rule 1 - Bug] `-MP` alone was registered as writing a `.d`**
- **Found during:** review
- **Issue:** The arm for `NeedDepTarget` also matches `-MP`, which writes no `.d`. The new implicit output made the put fail, so such a compile was never cached.
- **Fix:** The flag `writes_depfile` is set only by `-MD` or `-MMD`. Test: `test_parse_arguments_mp_alone_has_no_depfile`.
- **Commit:** fork `f8a551af`

**8. [Process] STATE.md plan position edited by hand**
- `state.advance-plan` could not read `Plan: Not started`. I set it to `Plan: 3 of 11` (3 of the 11 plans have a SUMMARY) and ran the command again. It now reads `Plan: 4 of 11`.

## Deferred Issues

None. The escaped-root item that the first SUMMARY deferred is fixed (deviation 6), so deferred-items.md was removed.

## Known Stubs

None.

## Threat Flags

None. The plan's threat model covers the changed surfaces: T-13-05 (the target rewrite), T-13-06 (an extraction fault is a miss) and T-13-07 (an escaped root gives None). The cherry-pick adds no dependency (`git show 1287db4b -- Cargo.toml` is empty).

## Next Phase Readiness

- Plan 13-04 pins the golden key test. It must use the new `CACHE_VERSION` 15 values above.
- The direct key does not include the names of the dependency flags yet (plan 13-04). The target test uses the same flag names in each pair, so it stays a direct hit after that change.

## Self-Check: PASSED

- Files: crates/slicecache/tests/direct_depfile.rs, docs/cpp.md and this SUMMARY are present.
- Commits 44043a4, cb78e34, b5751bc, 4fc8ad9, c64d0d7, c2953a9, 5161aff, 061443b and 6d6a787 are ancestors of HEAD. Fork commits 738bfe7c, cad87bf2, f604b198 and f8a551af are on origin/slicecache-linked, and the pointer is f8a551af.
- All acceptance greps of the three tasks give the expected values.
- `.planning/WINDOWS.md` did not take the deferred item: `gsd-tools windows append` reported that its table disagrees with its JSON entries. That ledger is best-effort, so I did not edit it. The item is now fixed, so nothing is left to record there.
