---
phase: 06-c-c-through-the-linked-sccache
plan: 01
subsystem: sccache-cpp
tags: [sccache, c, cpp, basedirs, file-prefix-map, test-harness]
status: complete
requires: []
provides:
  - "Fork: CompileHook trait, NoHook, main_with_hooks"
  - "slicecache: cpp_paths (FsProbe, RealFs, CppPaths)"
  - "Tests: CppSandbox in tests/common/cpp.rs"
affects: [06-02, 06-03, phase-07, phase-09]
tech-stack:
  added: []
  patterns: ["generic hook in the fork, policy in the slicecache crate", "env_clear test children with sandbox paths only"]
key-files:
  created:
    - third_party/sccache/src/compiler/compile_hook.rs
    - crates/slicecache/src/cpp_paths.rs
    - crates/slicecache/tests/common/cpp.rs
    - crates/slicecache/tests/cpp.rs
  modified:
    - third_party/sccache/src/compiler/mod.rs
    - third_party/sccache/src/lib.rs
    - third_party/sccache/src/commands.rs
    - crates/slicecache/src/lib.rs
    - crates/slicecache/src/sccache_main.rs
    - crates/slicecache/tests/common/mod.rs
    - .github/workflows/rust.yml
decisions:
  - "The hook runs right after the D-10 proc macro remap and before connect_or_start_server, so server mode, client-side mode and the local fallback see the same line"
  - "Each compiler in the same-input test gets its own source, because cc, clang and gcc are one compiler on macOS and share a key"
metrics:
  duration: "about 45 min"
  completed: 2026-12-21
actuals:
  tokens: 9000
  tasks: 2
  commits: 2
plan_head_before: 991f4fd446484f21a6970ac4ef607db32a626c7a
plan_head_after: 484d791
requirements-completed: [HARN-01, HARN-02, CPP-01]
---

# Phase 6 Plan 01: Compile hook, C/C++ tracer and isolated harness Summary

A generic `CompileHook` in the sccache fork, with the slicecache C/C++ rule behind it, lets a second clone get a C object from the cache with `./src/w.c` in it and no path of the first clone; the `CppSandbox` harness isolates every C/C++ test.

## What was built

- **Fork (`slicecache-linked`, commit `1cf6543e`, pushed to `origin`):** `src/compiler/compile_hook.rs` with `pub trait CompileHook` (one method `before_compile(exe, &mut cmdline, &mut env_vars, cwd)`, no `Result`) and `pub struct NoHook`. `lib.rs` has `pub fn main_with_hooks(storage, hook)`; `main_with_storage` passes `NoHook`, so upstream `main()` does not change. `commands::run_command` takes `hook: &dyn CompileHook`; `Command::Compile` calls it right after `cmdline.extend(remap)`.
- **slicecache `cpp_paths.rs`:** `FsProbe` (`exists`, `canonicalize`), `RealFs`, `c_family_input` (needs `-c`, one positional input with a C-family extension, no `--crate-name`, no `@file`), `find_root` (nearest `.git` file or folder above the source), `spellings` (logical, then real; none for non-UTF-8, `:` or a failed canonicalize), and `CppPaths<P>` as the hook: for a root it adds `-ffile-prefix-map=<logical>=.` and `-ffile-prefix-map=<real>=.` (always both) and sets `SCCACHE_BASEDIRS=<logical>:<real>` in `env_vars` (replace or add, never remove).
- **`sccache_main.rs`:** calls `sccache::main_with_hooks(storage, Box::new(CppPaths::new(RealFs)))`. `share_between_folders()` does not change.
- **Harness `tests/common/cpp.rs`:** `CppSandbox` with `new`, `path`, `store`, `env`, `command`, `sccache`, `cc`, `wait_for` (also asserts that `--show-stats` names `slicecache: <sandbox>/store`), `show_stats`, `server_socket`, `require_tool` (CI variable `SLICECACHE_TEST_REQUIRE_TOOLS`), `with_ccache`, `stop` (one time; ccache helpers, then the sccache server, then the store lock), Drop; free functions `holds`, `copy_tree`. Children get only `PATH`, `HOME`, `XDG_*`, `SLICECACHE_STORE`, `SLICECACHE_CONFIG`, `SCCACHE_DIR`, `SCCACHE_CONF`, `TMPDIR` (and `CCACHE_DIR`, `CCACHE_CONFIGPATH` with ccache).
- **Tests `tests/cpp.rs`:** `a_second_clone_gets_a_c_file_that_names_its_path`, `the_same_input_twice_is_a_hit`, `a_compile_never_reaches_another_sccache`, `teardown_leaves_nothing_listening`, `ccache_stays_in_the_sandbox`.
- **CI:** both jobs install ninja and set `SLICECACHE_TEST_REQUIRE_TOOLS: ninja` on the Test step.

## Red result of the tracer (macOS)

Before the hook was wired, `a_second_clone_gets_a_c_file_that_names_its_path` failed with `hits is not 1`: 2 compile requests, 0 hits, 2 misses. `Base directories` showed `/private/tmp/slc-.../one/` (today's cwd basedir, the real spelling), while `__FILE__` held the `/tmp/...` spelling, so the preprocessed text and the key differed. After the wiring it passes.

## Public names for 06-02, 06-03 and Phase 7

`sccache::CompileHook`, `sccache::NoHook`, `sccache::main_with_hooks`; `cpp_paths::{FsProbe, RealFs, CppPaths}`; `common::cpp::{CppSandbox, REQUIRE_TOOLS, holds, copy_tree}`.

## Verification

- `cargo test -p slicecache --test cpp`: 5 passed.
- `cargo test -p slicecache --lib cpp_paths`: 6 passed.
- `cargo test -p slicecache --test sccache`: 34 passed; `git diff --exit-code 58ffb45 -- crates/slicecache/tests/sccache.rs` is clean.
- Fork `cargo test --lib proc_macro_remap` passes; fork `cargo fmt -- --check` is clean.
- `cargo clippy --workspace --all-targets --locked --no-deps -- -D warnings` and `cargo fmt --all -- --check` are clean.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The same-input test used one source for `cc`, `clang` and `gcc`**
- **Found during:** Task 2
- **Issue:** On macOS `cc`, `clang` and `gcc` are the same Apple clang, so the first `clang` compile of `x.c` was already a hit, and the expected put count was wrong.
- **Fix:** each compiler compiles its own source file (`s<n>.c` or `s<n>.cpp`), so each first compile is a miss and each second compile a hit.
- **Files modified:** `crates/slicecache/tests/cpp.rs`
- **Commit:** 484d791

**2. [Order] Clone two is copied before clone one compiles**
- The plan copies after the first compile. A copy of the pristine tree gives the same test and keeps build outputs of clone one out of clone two.

## Commits

- Fork `1cf6543e`: Add CompileHook: the linking program can change a compile
- `1cbd3e4`: feat(06-01): a second clone gets a C file that names its path
- `484d791`: test(06-01): isolated C/C++ harness, same-input hit, ninja in CI

## Known Stubs

None.

## Self-Check: PASSED
