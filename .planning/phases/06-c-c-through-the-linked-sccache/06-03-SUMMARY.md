---
phase: 06-c-c-through-the-linked-sccache
plan: 03
subsystem: sccache-cpp
tags: [sccache, c, cpp, basedirs, depfiles, ninja, make, direct-mode]
status: complete
requires: ["06-02"]
provides:
  - "Fork c.rs holds_basedir: a basedir left in the preprocessed text keeps the key per folder and writes no preprocessor cache entry"
  - "Tests: path text the map does not change, ninja and make after a hit from another clone, direct mode stays off"
affects: [phase-07, phase-08, phase-10]
tech-stack:
  added: []
  patterns: ["server-side check beside strip_basedirs with the same boundary rule"]
key-files:
  created: []
  modified:
    - third_party/sccache/src/compiler/c.rs
    - crates/slicecache/tests/cpp.rs
decisions:
  - "holds_basedir applies to every C compile with basedirs, also basedirs the user set: it only turns a would-be wrong hit into a miss"
  - "The path-text test also covers an unquoted -D made into a string and a header path inside the root, because the plan's quoted -D and bare root path already missed without the fix"
metrics:
  duration: "about 30 min"
  completed: 2026-12-21
actuals:
  tokens: 9000
  tasks: 3
  commits: 2
plan_head_before: 53cb261
plan_head_after: 7236270
---

# Phase 6 Plan 03: Path text, dependency files and the phase gate Summary

A small server-side check in the fork (`holds_basedir` in `c.rs`) keeps the key per folder when a root path stays in the preprocessed text after the prefix map, and ninja and make find no work after a hit from another clone, with direct mode still off on slicecache storage.

## What was built

- **Fork `c.rs` (`slicecache-linked`, commit `f9267824`, pushed):** `fn holds_basedir(preprocessor_output, basedirs) -> bool`, next to `hash_arguments`. It finds each basedir with `memchr::memmem::find_iter`, counts a match only by the boundary rule of `strip_basedirs` (start, ASCII whitespace, `"` or `<` before it), and only when the first non-blank byte of its line is not `#`. In `generate_hash_key`, when it is true: a `debug!` line, an empty basedir list for `HashKeyParams::with_basedirs`, and `preprocessor_key = None`, so no preprocessor cache entry is written. Unit tests: `holds_basedir_finds_a_path_in_a_string`, `holds_basedir_ignores_mapped_paths_hash_lines_and_other_folders`.
- **Tests in `tests/cpp.rs`:** `a_path_in_a_define_or_header_keeps_the_key_per_folder`, `ninja_finds_no_work_after_a_hit_from_another_clone`, `make_finds_no_work_after_a_hit_from_another_clone`, `direct_mode_stays_off` (with the local helpers `ninja_flow`, `make_flow`, `make_has_no_work`, `direct_cache_hits`, `run`).

## Red result of Task 1

The plan's shape did not go red on the 06-02 code: `d.c` with the quoted `-DDATA_DIR="<root>/data"` already missed, because `strip_basedirs_from_arg` does not strip a path after `="` in the argument, so the argument kept the key per folder. A `config.h` with only `#define ROOT_DIR "<root>"` also misses, because the basedir has a trailing `/` and does not match the bare root. The test then got two more cases that are stripped from the key in both the argument and the text:

- `e.c`: `-DDATA_DIR=<root>/data` (no quotes), made into a string by `#x`.
- `h.c`: `config.h` with `#define DATA_FILE "<root>/data/x.txt"`, as CMake writes `${CMAKE_SOURCE_DIR}/data/x.txt`.

On the 06-02 code this test failed with `puts is not 7`: clone two had 3 hits (`plain.c`, `e.c`, `h.c`) and 1 miss (`d.c`), so `e.o` and `h.o` of clone two were the objects of clone one. With `holds_basedir` it passes: 1 hit (`plain.c`), 3 misses, and `d.o`, `e.o`, `h.o` of clone two name only clone two.

## Dependency files of clone two

Make (in tree), `src/a.o.d` after the hit:

```
src/a.o: src/a.c include/h.h
```

Ninja (out of tree), `ninja -t deps` after the hit:

```
a.o: #deps 2, deps mtime ... (VALID)
    /tmp/slc-.../ninja/two/proj/src/a.c
    /tmp/slc-.../ninja/two/proj/include/h.h
```

No `.d` content holds a path of clone one: the `.d` comes from the local preprocessor run, and the prefix map does not change it (no red signal).

## Phase gate (Task 3)

- `RUSTC_WRAPPER= cargo build --workspace`: passes.
- `RUSTC_WRAPPER= cargo clippy --workspace --all-targets -- -D warnings`: clean (the fork's 11 rustc warnings with `default-features = false` are warnings of a path dependency, not errors, and were there at `7360c1d3`).
- `cargo fmt --check` (parent) and `cargo fmt -- --check` (fork): clean.
- `SLICECACHE_TEST_REQUIRE_TOOLS=ninja RUSTC_WRAPPER= cargo test --workspace --locked`: 319 passed, 0 failed, 1 ignored.
- Fork `cargo test --lib` (with its own `SCCACHE_DIR`, `SCCACHE_CONF`, `SCCACHE_SERVER_UDS`): 752 passed (750 at the phase base plus the 2 new tests).
- Fork `cargo clippy --lib --tests -- -D warnings`: clean. No pre-existing fork clippy warning was found with this command.
- `git diff --exit-code 58ffb45 -- crates/slicecache/tests/sccache.rs`: no diff; `tests/sccache.rs` passes (34 tests).
- `git -C third_party/sccache rev-parse HEAD` = `f9267824b203dbe1ed0ccc4f8045b0b2d53c010b` = the gitlink in `HEAD`, and it is on `origin/slicecache-linked`.

## Fork commits on `slicecache-linked`

- `1cf6543e`: Add CompileHook: the linking program can change a compile (06-01)
- `f9267824`: Keep the key per folder when a basedir stays in the preprocessed text (06-03)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the test] The red test of Task 1 did not go red with the plan's shapes**
- **Found during:** Task 1
- **Issue:** the quoted `-D` and the bare root in `config.h` are not stripped from the key, so they missed already; the test could not show the wrong hit.
- **Fix:** kept the quoted `d.c` (it must still miss) and added `e.c` (unquoted `-D` made into text) and a header path inside the root (`DATA_FILE`). Expected counts are now 1 hit and 3 misses.
- **Files modified:** `crates/slicecache/tests/cpp.rs`
- **Commit:** dfbdb54

## Commits

- `dfbdb54`: fix(06-03): a path in a define or header keeps the key per folder (with the gitlink to `f9267824`)
- `7236270`: test(06-03): no work after a hit from another clone, direct mode stays off

## Known Stubs

None.

## Self-Check: PASSED
