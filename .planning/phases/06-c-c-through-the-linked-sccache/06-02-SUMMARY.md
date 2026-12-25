---
phase: 06-c-c-through-the-linked-sccache
plan: 02
subsystem: sccache-cpp
tags: [sccache, c, cpp, basedirs, file-prefix-map, project-root]
status: complete
requires: ["06-01"]
provides:
  - "Full C/C++ path rule in cpp_paths.rs (root by override, .git, cwd; maps for both spellings; no-root cache buster; off switch)"
  - "sccache_main reads PWD and the user's SCCACHE_BASEDIRS before it changes the environment"
affects: [06-03, phase-07, phase-10]
tech-stack:
  added: []
  patterns: ["pure decide() that returns a Change; before_compile only applies it"]
key-files:
  created: []
  modified:
    - crates/slicecache/src/cpp_paths.rs
    - crates/slicecache/src/sccache_main.rs
    - crates/slicecache/tests/cpp.rs
decisions:
  - "Cache buster format: <user value or empty>:<real cwd>:<real folder of the source>; a folder that cannot be resolved keeps its logical spelling"
  - "A `.git` at `/` ends the search with no root (the cwd case is not tried); an override of `/` is ignored and the search goes on"
  - "A spelling that cannot be a basedir (non-UTF-8, `:`, no real path) for the root or for an outside cwd gives the no-root result"
metrics:
  duration: "about 35 min"
  completed: 2026-12-21
actuals:
  tokens: 14000
  tasks: 2
  commits: 3
plan_head_before: b2afcca
plan_head_after: 2e8a463
requirements-completed: [CPP-02]  # CPP-03 and CPP-04 finished in 06-03 (holds_basedir)
---

# Phase 6 Plan 02: The full C/C++ root and map rule Summary

The C/C++ rule now finds the project root from the source path (override, `.git`, cwd), maps both spellings of the root and of an outside build folder, keeps compiles with no root per folder, and is off when the user sets `SCCACHE_BASEDIRS`; five end-to-end tests prove the layouts and spellings.

## Final decision order (for Phase 10 docs)

1. The user set `SCCACHE_BASEDIRS` (any value, also empty) before slicecache ran: no change. This is the off switch.
2. The line has `--crate-name` or `--crate-name=...` (rustc): no change (D-09, D-10).
3. The line is not one C-family compile: `SCCACHE_BASEDIRS` is set to the empty value, no flag. A C-family compile needs `-c`, no `-E`, no `@file`, and exactly one input whose `-x` language or extension is C-family.
4. The line has a prefix map of the user (`-ffile-prefix-map`, `-fdebug-prefix-map`, `-fmacro-prefix-map`, `-fprofile-prefix-map`, `-fcoverage-prefix-map`, also after `-Xclang`): empty `SCCACHE_BASEDIRS`, no flag.
5. Logical cwd: `PWD` when it is absolute and names the same folder (device and inode) as the cwd, else the cwd. Logical source: the input joined to the logical cwd, `.` and `..` removed lexically.
6. Root: `SLICECACHE_PROJECT_ROOT` (from the compile environment) when it is absolute, not `/`, and holds the source (as written, or real inside real); else the nearest `.git` file or folder above the source (a `.git` at `/` gives no root); else the logical cwd when it holds the source and is not `/`.
7. Root found: `-ffile-prefix-map=<logical>=.` and `-ffile-prefix-map=<real>=.` (always both). When the cwd is outside the root, the cwd gets its two flags too; a folder nested in the other comes after it. `SCCACHE_BASEDIRS` is all spellings joined with `:`.
8. No root, or a spelling that is not UTF-8, holds `:` or cannot be resolved: empty `SCCACHE_BASEDIRS`, no flag, and `SCCACHE_C_CUSTOM_CACHE_BUSTER=<user value or empty>:<real cwd>:<real folder of the source>`.

A variable is set by replacing its entry or adding one, never removed (an absent `SCCACHE_BASEDIRS` gives the server's basedirs).

## `-x` languages accepted

`c`, `c++`, `objective-c`, `objective-c++`, `assembler-with-cpp` (as `-x <lang>` or glued `-x<lang>`), for an input with any extension. Any other language (for example `c-header`, `cuda`) means "not a C-family compile". `-x none` goes back to the extension test: `.c .cc .cp .cpp .cxx .c++ .C .m .mm .S .sx` (case-sensitive).

## Red results

- Task 1 unit tests were written together with the new `decide()` API in one step, so their red state was a build failure of the new API, not a run.
- Task 2: the five new integration tests were run against the 06-01 rule (the two source files checked out at `b2afcca`). Three failed: `a_user_basedir_switches_the_rule_off` (clone two hit), `an_out_of_tree_build_beside_the_clone_is_shared` ("the object names /tmp/slc-.../one/build"), `a_tree_without_git_uses_the_override` (`hits is not 1`). Two passed already on 06-01 code: `a_root_with_two_spellings_is_shared` and `a_tree_without_git_or_override_is_kept_per_folder`.

## Verification

- `cargo test -p slicecache --lib cpp_paths`: 24 passed (each behavior line of the plan has a test).
- `cargo test -p slicecache --test cpp`: 10 passed.
- `cargo test -p slicecache --test sccache`: 34 passed (rustc lines do not change).
- `cargo clippy --workspace --all-targets --locked --no-deps -- -D warnings` and `cargo fmt --all -- --check` are clean.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] clippy `type_complexity` in a unit test**
- **Found during:** Task 2 (clippy gate)
- **Fix:** a local `type Env` alias in `a_root_of_slash_is_no_root`.
- **Commit:** ecc36da

**2. [Rule 2 - Correctness] `-E` with `-c` is no C-family compile**
- The plan lists `-E` among the lines that are not a compile. `c_family_input` refuses a line with `-E` also when `-c` is present, so a preprocess-only line never gets maps.

## Commits

- `0997be3`: feat(06-02): full C/C++ root and map rule, with PWD and the user's basedirs
- `ecc36da`: fix(06-02): a type alias in a test of cpp_paths, for clippy
- `2e8a463`: test(06-02): out-of-tree, two spellings, override, no root and off switch

## Known Stubs

None.

## Self-Check: PASSED
