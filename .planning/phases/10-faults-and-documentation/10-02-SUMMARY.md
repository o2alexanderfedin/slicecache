---
phase: 10-faults-and-documentation
plan: 02
subsystem: docs
tags: [docs, cpp, cmake, launcher]
status: complete
requires: []
provides:
  - "docs/cpp.md: the user page for C and C++ builds (switch on and off, Make, paths, toolchain, limits, faults)"
  - "README.md: the status line, install sentence, install table and What to know link docs/cpp.md"
affects: [10-03]
tech-stack:
  added: []
  patterns:
    - "Each quoted setup text and each time limit is checked with grep against the code"
key-files:
  created:
    - docs/cpp.md
  modified:
    - README.md
decisions:
  - "The page states D-06 (a hung server) and D-08 (a missing ccache helper fails a compile) as limits, by the owner decision of 2026-12-22. The D-08 item says that the ccache path is planned and quotes no command that does not exist today"
  - "The fault part says that tests in crates/slicecache/tests/cpp_faults.rs check each case: plan 10-01 proved all of them in the same wave"
  - "No debugger commands: none were run on this machine"
metrics:
  duration: "about 25 min"
  completed: 2026-12-22
actuals:
  tokens: 2700
  tasks: 2
  commits: 2
plan_head_before: cd850f3eb44193ee109957cb3aa9dcead7b617e4
plan_head_after: b5e8e51b6791e9653fd1315678e78c21b7b002e9
requirements-completed: []  # CFLT-02 without the ccache part; 10-03 finished it
---

# Phase 10 Plan 02: C and C++ Docs of the Launcher Path Summary

The new page `docs/cpp.md` ("C and C++ builds") tells a user how to switch the CMake launcher on and off, how to use it with Make, what slicecache does to paths, that all peers need the same toolchain, the limits, and what a stopped, slow or full slicecache does. `README.md` links the page from the status line, the install sentence, the install table and "What to know".

## What the page has

1. Opening: the linked `sccache` as the CMake launcher; one sentence of numbers with a link to `measurements/cmake-front.md`.
2. Switch it on: `env.sh`, the marked profile line and a table of the profile file of each shell (from `setup/launcher.rs`), CMake 3.17, the reconfigure text that setup prints, and the four conflict warnings (from `setup/conflicts.rs`).
3. Switch it off: `setup --off`, the `unset` line that setup prints, programs stay, build folders keep the launcher.
4. Make and other build tools: the `CC = .../sccache cc` line, and the compiler names that get the path maps.
5. Paths: the two `-ffile-prefix-map` flags, the root rule, the debugger hint (no commands), the `SCCACHE_BASEDIRS` off switch, the user maps that stop the rule, and links for path defines.
6. Share with other machines: same compiler, headers, SDK and flags; no hits otherwise, never a wrong object.
7. Limits: GCC 8 and Clang 10, CMake 3.17, IDEs (with the two `-D` flags), build folders after `--off`, a copied CMake cache, the environment of setup, the preprocessor on each hit, no MSVC, Windows or CUDA, a hung server (D-06), and the planned ccache path with the missing-helper limit (D-08).
8. When slicecache fails: stopped, no store, slow (5 s, 1 s, 30 s, 60 s), full.

Each quoted setup text was found with grep in `crates/slicecache/src/setup.rs`. Each time was checked against its constant: `PATIENCE` 5 s and `LATER_RETRIES` 10 s (`late_cache.rs`), `FIND_WAIT` 1 s, `COPY_WAIT` 30 s and `REST` 30 s (`fetch.rs`), `DEFAULT_CACHE_READ_TIMEOUT` 60 s (fork, `compiler.rs`).

## Deviations from Plan

**1. [Task text] D-08 on the page.** The plan keeps ccache out of this page. The task text asks that `docs/cpp.md` state the D-06 and D-08 limits. The page has one "ccache (planned)" limit item: in that mode a missing helper fails a compile, so run `slicecache setup --off` before you delete the programs; open shells, IDE and CI settings still fail. It quotes no command or output that the code does not have today. Plan 10-03 replaces it with the ccache part.

**2. [Rule 2 - Correctness] The user maps.** The plan lists four prefix-map flags that stop the rule. The code (`USER_MAPS` in `cpp_paths.rs`) has five, so the page also names `-fcoverage-prefix-map`.

**3. [Addition] Compiler names.** The page says that the path maps come only for a compiler with the name of GCC or Clang. Plan 10-01 found this rule (its slow compiler script needed the name `cc`), and a Make user who names a wrapper script needs to know it.

## Known Stubs

None. The "ccache (planned)" item is intentional; plan 10-03 rewrites it after Phase 9.

## Threat Flags

None. No data of the owner's private project is on the page (the verify line checks the names).

## Self-Check: PASSED

- FOUND: docs/cpp.md
- FOUND: README.md links `(docs/cpp.md` 4 times
- FOUND commits: 960587e, b5e8e51
