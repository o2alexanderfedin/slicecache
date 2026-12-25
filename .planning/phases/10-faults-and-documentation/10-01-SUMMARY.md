---
phase: 10-faults-and-documentation
plan: 01
subsystem: tests
tags: [faults, sccache, cpp, tests]
status: complete
requires: []
provides:
  - "crates/slicecache/tests/cpp_faults.rs: the fault matrix of the C/C++ launcher path (8 tests)"
  - "crates/slicecache/tests/common/cpp.rs: pub prefix_maps, pid_on, slow_compiler, Paused, CppSandbox::wait_at_least and CppSandbox::stats, for plan 10-03"
affects: [10-03]
tech-stack:
  added: []
  patterns:
    - "A slow fault comes from real means: a store lock that the test holds, SIGSTOP of a real peer server, a slow compiler script"
    - "The pause guard is declared after the sandboxes, so it sends SIGCONT before the teardown"
key-files:
  created:
    - crates/slicecache/tests/cpp_faults.rs
  modified:
    - crates/slicecache/tests/common/cpp.rs
    - .planning/phases/10-faults-and-documentation/10-CONTEXT.md
decisions:
  - "No product change: all 8 fault tests are green at HEAD (after two test bugs were fixed in the tests)"
  - "The slow compiler script has the name cc, because slicecache adds its path maps only for a compiler with the name of GCC or Clang"
  - "pid_on asks lsof, and ss on Linux when lsof is absent (the OrbStack VM has no lsof)"
metrics:
  duration: "about 55 min"
  completed: 2026-12-22
actuals:
  tokens: 7200
  tasks: 3
  commits: 5
plan_head_before: 4983e84decd26afb58fe583f326750864df99fdd
plan_head_after: cd850f3eb44193ee109957cb3aa9dcead7b617e4
requirements-completed: []  # CFLT-01 only on the sccache path; 10-03 finished it
---

# Phase 10 Plan 01: C/C++ Faults on the sccache Path Summary

Eight fault tests in `crates/slicecache/tests/cpp_faults.rs` prove CFLT-01 on the sccache (launcher) path: when slicecache is stopped, slow or full, the C compile or the parallel make build exits with 0, each object is byte-equal to a plain `cc` compile with the two `-ffile-prefix-map` flags of slicecache, and a sign shows that the fault fired. No product code changed.

## Tests

"Red or green at HEAD" is the result of each test against the product code of HEAD (D-10). No test needed a product fix.

| Test | Fault (D-02) | At HEAD | Fix | Sign of the fault |
|---|---|---|---|---|
| `a_server_killed_during_a_parallel_build_does_not_stop_it` | stopped: `kill -9` of the server while `make -j4` compiles 16 files | green (first run red from a test bug, see Deviations) | none | `compiling locally` in the stderr of make; the next build gets hits |
| `a_store_that_slicecache_daemon_has_does_not_stop_a_compile` | stopped: `slicecache daemon` has the store | green | none | `slicecache: none, because` and `another slicecache daemon` in `--show-stats` |
| `a_store_folder_that_others_can_open_does_not_stop_a_compile` | stopped: store folder of mode 0755 | green | none | `slicecache: none, because` and `chmod 700` |
| `a_compile_runs_locally_when_no_server_can_start` | stopped: `TMPDIR=/no/such/folder` | green | none | `compiling locally` |
| `with_the_path_swap_and_no_server_a_program_finds_its_data` | stopped: option P on, no server | green | none | `compiling locally`; the program prints the padded path (the swap fired), and its canonical form is `<root>/data` |
| `a_full_store_does_not_stop_a_compile_and_stores_nothing` | full: `SLICECACHE_MAX_STORE_BYTES=1` | green | none | `refused` 1, then 2; `entries` 0; `hits` 0 |
| `a_store_that_is_busy_at_the_start_holds_a_compile_for_a_short_time` | slow: the test holds `<store>/daemon.lock` | green | none | `another slicecache daemon uses the store folder`; compile < 15 s; after the lock is free, the store opens again within 25 s and the next compile is stored |
| `a_paused_peer_holds_a_compile_for_a_short_time` | slow: the peer server is paused with SIGSTOP | green (first run red from a test bug, see Deviations) | none | compile < 10 s, `hits` 0, received bytes do not change |

A limit of 1 byte refuses the first entry, so the full test needs no other value.

Runs: macOS (all 8, also three runs of the tracer) and Linux on the OrbStack VM `slicecache-a` (Ubuntu 24.04, gcc, all 8 pass in 15.6 s). `tests/cpp.rs` (23), `tests/sccache.rs` (34) and the `late_cache` unit tests (7) pass with no change to those files. `Cargo.lock` has no change.

## Docs to update

None. No time limit changed: `PATIENCE` 5 s, `LATER_RETRIES` 10 s, `FIND_WAIT` 1 s, `COPY_WAIT` 30 s, `PUT_LIMIT` 60 s and the fork's 60 s cache read limit are as before.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the test] The slow compiler had the wrong name**
- **Found during:** Task 1
- **Issue:** The plan names the script `slowcc`. slicecache adds its `-ffile-prefix-map` flags only for a compiler with the name of GCC or Clang (`MAP_COMPILERS` in `cpp_paths.rs`), so the objects held absolute paths and differed from the references.
- **Fix:** `slow_compiler` writes the script as `<dir>/cc`, outside `PATH`, and the script runs the `cc` of `PATH`.
- **Files modified:** `crates/slicecache/tests/common/cpp.rs`, `crates/slicecache/tests/cpp_faults.rs`
- **Commit:** 21898c1

**2. [Rule 1 - Bug in the test] Received bytes of a peer are not 0 before the fault**
- **Found during:** Task 3
- **Issue:** The plan asks for `bytes_received` = 0 on machine two. The counter counts all peer messages (`Traffic` in `slicecache-net-libp2p/src/wire.rs`), and the two servers exchange 75 bytes before the pause.
- **Fix:** The test reads `bytes_received` after the pause and asserts that the paused compile does not change it.
- **Commit:** 5f72c63

**3. [Rule 1 - Test strength] Option P: the test checks that the swap fired**
- **Found during:** Task 2
- **Issue:** With a relative source (`src/p.c`) and no `PWD` (the sandbox has an empty environment), the hook saw only the real spelling of the root (`/private/tmp/...` on macOS), and the define holds `/tmp/...`, so the swap did not fire and the test proved nothing about option P.
- **Fix:** The test uses an absolute source, as CMake does, and asserts that the printed path differs from the define (the padded path).
- **Commit:** 1fe1b63

**4. [Rule 3 - Blocking] `pid_on` on a Linux host without `lsof`**
- **Found during:** the Linux check on `slicecache-a`
- **Issue:** The VM has no `lsof` (GitHub runners have it).
- **Fix:** `pid_on` asks `ss -xlpn` when `lsof` cannot run.
- **Commit:** cd850f3

**5. [Task text] The first commit of the range is the owner decisions in 10-CONTEXT.md**
- Commit 3592bdd records C9-01, C9-02, C9-15, D-06 and D-08 as owner decisions of 2026-12-22, CPATH-06 in backlog issue #67, and the request to make the opt-in path swap safer. It is in the commit range of this plan.

The plan names `pid_on`'s refusal of a PID outside a sandbox: the function asserts that the socket path is below `/tmp` and holds `/slc-`, and that the PID is not the test process.

## Follow-up after review

Commit 5c56107 (after the recorded range): the paused-peer test now first proves the peer path. Machine one also stores `b.c`, machine two gets it as a hit with `bytes_served_peers` above 0, and only then is one paused. The miss of `a.c` (hits stay 1, received bytes do not change) thus comes from the pause. The same commit limits the sentence in `docs/cpp.md` to the faults that the tests check.

## Observations for the owner

- **Option P and relative sources.** With a relative source and no `PWD` in the environment, and a project root that is reached through a symbolic link (`/tmp` on macOS), the hook does not see the spelling of the root that the `-D` value holds, and the swap does not fire. The compile is then correct, but stays in its own folder. A build tool that gives relative sources and clears `PWD` therefore gets no sharing from option P. This is one item for "make the opt-in path swap safer". It is not a fault of CFLT-01: the object is right.
- **Double writer after a kill.** The plan names the risk that the orphaned compiler of a killed server and the local compile of the client write the same object. No wrong object came in any run on macOS (Apple clang) or Linux (gcc).

## Threat Flags

None. The tests signal only a PID that `pid_on` finds on a socket in a sandbox; `Paused` sends SIGCONT on drop.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: crates/slicecache/tests/cpp_faults.rs
- FOUND: crates/slicecache/tests/common/cpp.rs
- FOUND commits: 3592bdd, 21898c1, 1fe1b63, 5f72c63, cd850f3
