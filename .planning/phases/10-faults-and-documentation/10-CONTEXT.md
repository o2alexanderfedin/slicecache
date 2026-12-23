# Phase 10: Faults and Documentation - Context

**Gathered:** 2026-12-22 (discuss in auto mode: each gray area got the recommended option, "accepted by default 2026-12-22, owner may override")
**Status:** Ready for planning. The sccache part can run now. The ccache part waits for Phase 9.

<domain>
## Phase Boundary

On both C/C++ paths, a fault of slicecache never breaks a build: a stopped, slow or full slicecache makes the compile a miss, the build ends with success, and the objects are correct (CFLT-01). With a slow slicecache, a `get` from ccache gives up before the 10 s `data-timeout` of ccache (CFLT-01). A user can read how to set up C/C++ caching (the CMake launcher and ccache), that objects and debug info hold paths relative to the project root, that all peers need the same toolchain, and the limits (CFLT-02).

**The ccache path (Phase 9) is not built yet.** There are no Phase 9 plans or code: no helper program, no `setup --ccache`, no CRSH socket. So the work splits in two parts, in the owner's order of 2026-12-21 (6+7, then release 0.4.0, then 8, then the sccache part of 10, then 9, then the ccache part of 10):

1. Now: the fault matrix of the sccache path, and the docs of the launcher path.
2. After Phase 9: the fault matrix of the ccache path, the ccache part of the docs, and a last check of the fault texts against the test results.

CFLT-01 and CFLT-02 stay open until the second part is done.

Not in this phase: new product features, a change of the size limit defaults, a client deadline for a hung sccache server (deferred), Windows and MSVC, CUDA, direct mode (CPP-06), the `crsh:` URL form.

</domain>

<decisions>
## Implementation Decisions

### Owner decisions (2026-12-22)

These come from the owner. They are decisions, not defaults, and they replace the "accepted by default" status where they touch an item below.

- **C9-01:** the ccache URL uses the helper form.
- **C9-02:** the helper starts the store owner by itself.
- **C9-15:** `remote_only = true`.
- **D-06:** a hung sccache server is a documented limit for v1.1 (no client deadline).
- **D-08:** a missing helper program that fails the build is a documented limit (it follows from C9-01).
- **CPATH-06** moves to the backlog, issue #67 (v1.2).
- The opt-in path swap (option P, `SLICECACHE_CPP_PATH_SWAP`) must be made safer before it stays in the product.

### Order and split
- **D-01 (accepted by default 2026-12-22, owner may override):** Three plans. Plan 10-01 (sccache-path faults) and plan 10-02 (launcher docs) run now, in parallel, with no shared file. Plan 10-03 (ccache-path faults, ccache docs and the last check of the fault texts) runs only after Phase 9 is complete; each of its tasks has a precondition on a Phase 9 artifact, because a `depends_on` cannot name a Phase 9 plan that does not exist yet. CFLT-01 and CFLT-02 stay open until plan 10-03 ends.

### What the three faults mean
- **D-02 (accepted by default 2026-12-22, owner may override):** "Stopped" means that no process of slicecache answers. "Slow" means that a part answers late or does not answer while its process still exists. "Full" means that the store refuses a put at its size limit. The cases:

| Fault | sccache path (plan 10-01) | ccache path (plan 10-03) |
|-------|---------------------------|--------------------------|
| Stopped | the server is killed during a parallel build; `slicecache daemon` holds the store; the store folder cannot be used; no server can start; option P is on and no server can start | the store owner is killed during a parallel build; the helper is killed during a parallel build; the owner cannot start (the store folder cannot be used) |
| Slow | the store lock is held by another process for longer than the start patience (5 s); a peer server is paused (`SIGSTOP`) | the store owner is paused during a `get`, and during a `put` |
| Full | `max_store_bytes` is smaller than one entry, so each put is refused | the same limit, through the `@config` file of the helper |

  A real full disk (no space left on the device) is not tested end to end: it needs a small volume, and on Linux that needs root. The engine already handles a write error (Phase 2: the store opens again on the next write).

### What each fault test proves
- **D-03 (accepted by default 2026-12-22, owner may override):** Each fault test checks four things:
  1. The compile or the build exits with 0.
  2. Each object is byte-equal to the object of the same compile line without any cache. On the sccache path, that is the plain compiler with the two `-ffile-prefix-map` flags that slicecache adds (the `prefix_maps()` pattern of `tests/cpp.rs`), in the same folder. On the ccache path, it is the plain compiler with the same line.
  3. The fault fired, and the test shows it with a sign that the fault gives: `compiling locally` on stderr, `slicecache: none, because` in `sccache --show-stats`, `refused` above 0 in `slicecache stats --json`, a miss where a hit would come without the fault, or `remote_storage_error` of `ccache --print-stats`.
  4. For a slow fault: a time limit on the compile.

### How a slow fault is made
- **D-04 (accepted by default 2026-12-22, owner may override):** No fault-injection variable, cargo feature or wrapper is added to product code. Tests make slowness with real means:
  - a lock on `<store>/daemon.lock` that the test process holds (the store open then fails with "another slicecache daemon uses the store folder");
  - `kill -STOP` and `kill -CONT` of a real process (a peer server on the sccache path, the store owner on the ccache path), with a guard whose drop sends `SIGCONT` before the teardown of the sandbox;
  - a compiler wrapper script in the sandbox that sleeps before it runs `cc` for a `-c` compile, so that a kill or a pause falls inside a compile;
  - the existing unit tests with a paused clock in `crates/slicecache/src/late_cache.rs` for the limits.

### Time limits on the sccache path
- **D-05 (accepted by default 2026-12-22, owner may override):** The limits stay as they are: the start patience 5 s (`PATIENCE`), the retry after a failed start 10 s (`LATER_RETRIES`), the peer find 1 s (`FIND_WAIT`), the peer copy 30 s (`COPY_WAIT`), the put 60 s (`PUT_LIMIT`), and the cache read timeout of the fork, 60 s (`SCCACHE_CACHE_READ_TIMEOUT_SECS`), as the outer limit of a get. No new get deadline: sccache has no 10 s limit as ccache has, and a large entry from a peer can need up to 30 s. A test that shows a longer wait is a bug, to fix in the code, not by a change of a constant. If plan 10-01 changes a limit, its SUMMARY lists it under "Docs to update", and plan 10-03 corrects the docs.

### A hung sccache server
- **D-06 (OWNER DECISION 2026-12-22):** A paused or hung sccache server process is not one of the faults of CFLT-01. The sccache client has no deadline for the answer of its server (stock sccache is the same), and a deadline there would also cut long compiles that the server runs. The docs give it as a limit; a deadline for the first answer of the server is a deferred idea.

### The ccache path matrix
- **D-07 (accepted by default 2026-12-22, owner may override):** Phase 9 already plans tests for a missing helper, a helper that exits at start, the owner down, a slow `get`, `put` replace and 12 parallel compiles (09-CONTEXT "Tests"). Plan 10-03 adds the rest: a paused owner during a `put`, a full store, the owner killed during a build, the helper killed during a build, and an owner that cannot start. For success criterion 2, a test pauses the owner and checks that `remote_storage_timeout` of ccache stays 0 and `remote_storage_error` goes up (so the helper answered before the 10 s `data-timeout` of ccache), and that each compile ends in less than 10 s. When a Phase 9 test already covers a row, plan 10-03 names it and adds only the checks of D-03 that it lacks.
- **D-08 (OWNER DECISION 2026-12-22):** A missing helper program is a build error with the helper form of the URL (Phase 9 decision C9-01, decided by the owner on 2026-12-22). This is against the phase goal as worded. Phase 10 does not fix it: the docs give it as a limit (run `slicecache setup --off` before you delete the programs; shells that are open, IDE and CI settings that copied the variables still fail). If Phase 9 has no test for it, plan 10-03 adds one: a new shell that sources the env file after the helper is gone builds with plain ccache, because of the guard of C9-14. The owner accepted this limit on 2026-12-22 (it follows from C9-01).

### Tests
- **D-09 (accepted by default 2026-12-22, owner may override):** New test files: `crates/slicecache/tests/cpp_faults.rs` (sccache path, plan 10-01) and `crates/slicecache/tests/ccache_faults.rs` (ccache path, plan 10-03). Helpers that both need (the pause guard, the PID of the process on a socket, the reference compile, the slow compiler wrapper) go into `crates/slicecache/tests/common/cpp.rs`. The isolation of Phase 6 stays (`CppSandbox`: an empty environment, own store, config, socket and `SCCACHE_DIR`; teardown stops what the test started; no test reaches port 4226, the user's config or `~/Library/Caches`). A ccache test skips when ccache is absent or older than 4.13, unless `SLICECACHE_TEST_REQUIRE_TOOLS` names `ccache` (the macOS CI job does).
- **D-10 (accepted by default 2026-12-22, owner may override):** Tests first, and honest about it. Each fault test is written and run against the code of HEAD before any fix, and the SUMMARY records for each test whether it was red or green at HEAD. A test that is green at HEAD is an acceptance test of behavior that exists. A red test gets the smallest fix in product code (`crates/slicecache/src/late_cache.rs`, `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache/src/sccache_main.rs`, or the Phase 9 helper), never a weaker test. A fix that needs a change in the fork `third_party/sccache` stops the plan and is recorded for the owner.

### Docs
- **D-11 (accepted by default 2026-12-22, owner may override):** One new user page, `docs/cpp.md` ("C and C++ builds"), and a short C and C++ part in `README.md` (the status line, the install paragraph and table, a link). The page links `docs/cpp-relocatable-paths.md`, `docs/measurements/path-defines.md` and `docs/measurements/cmake-front.md` and does not repeat them. Plain English (ASD-STE100), in the voice of the README.
- **D-12 (accepted by default 2026-12-22, owner may override):** The launcher part of the page (plan 10-02) has:
  - Switch on: `slicecache setup`, the env file `~/.local/share/slicecache/env.sh`, the marked line in the shell profile (`.zshenv` for zsh), the line to run in shells that are open, CMake 3.17 or later, new build folders only.
  - Switch off: `slicecache setup --off`, the `unset` line for open shells, programs stay on disk.
  - Make without CMake: put the path of the linked `sccache` in front of the compiler (`CC = <sccache> cc`).
  - Paths: objects, `__FILE__` and debug info hold paths relative to the project root (`-ffile-prefix-map=<root>=.` for both spellings of the root); the root is `SLICECACHE_PROJECT_ROOT`, else the nearest `.git` above the source, else the build folder when it holds the source; with no root the compile stays per folder; a debugger finds the sources from the project root; a user value of `SCCACHE_BASEDIRS` (also empty) switches the path rule off; path defines: links only.
  - Same toolchain on all peers: the same compiler file, system headers and SDK, and the same flags; else no hits, never wrong ones.
  - Limits: GCC 8 and Clang 10 or later (an older compiler fails on the flag; the off switch is the way out); an IDE that does not read the shell profile, with the `-DCMAKE_C_COMPILER_LAUNCHER=... -DCMAKE_CXX_COMPILER_LAUNCHER=...` route for it; a build folder keeps the launcher of its first configure, also after `--off`; a CMake cache copied to another machine keeps an absolute path; setup sees only the environment of its own shell; each hit still runs the preprocessor (no direct mode); no MSVC, Windows or CUDA; a hung server (D-06).
  - Faults: what a stopped, slow or full slicecache does on the launcher path, with the limits of D-05, and where to see it (`sccache --show-stats`, `slicecache stats`).
- **D-13 (accepted by default 2026-12-22, owner may override):** The ccache part (plan 10-03) has: `slicecache setup --ccache` and what it writes, compression off, `remote_only` (one copy, so a fault is a miss and there is no local copy), ccache 4.13 or later, the missing-helper limit (D-08), what a fault costs (less than 10 s for each compile, and the `ccache --print-stats` counters), the stop of old helpers after an upgrade, and "do not use the launcher and ccache in one build" (two caches). The texts follow what Phase 9 built (its SUMMARYs), not the working names of 09-CONTEXT.
- **D-14 (accepted by default 2026-12-22, owner may override):** The last task of plan 10-03 compares each fault sentence of `docs/cpp.md` and `README.md` with what the tests of plans 10-01 and 10-03 proved (their SUMMARYs), or an existing test that the SUMMARY names (for example the fork's unit test of the default cache read timeout), and corrects the text, so the docs give only tested behavior.
- **D-15 (accepted by default 2026-12-22, owner may override):** The docs add no data of the owner's private project: no name, path, file name or number that the published pages do not already have.

### Carried forward from Phases 6 to 9 (not re-asked; no task of their own)
- No fault of slicecache may stop a build (sccache_main.rs module comment; `SCCACHE_IGNORE_SERVER_IO_ERROR` is on by default).
- Owner decisions of 2026-12-21: debug paths are relative and shared; the project root is the basedir; the override variable is `SLICECACHE_PROJECT_ROOT`; the off switch of the path rule is a user value of `SCCACHE_BASEDIRS` (Phase 6). Setup edits the shell profile with a marked line, and `--off` removes it; the env file is `~/.local/share/slicecache/env.sh` (Phase 7). sccache before ccache (Phase 8 order).
- Phase 6 known limit for these docs: GCC 8 and Clang 10 are the floor of `-ffile-prefix-map`; an older compiler fails, and the off switch is the way out.
- Phase 7 items for these docs: CMake 3.17 as the minimum; setup sees only the environment of its own shell; GUI IDEs (`launchctl setenv` and CMake presets are deferred); a CMake cache copied to another machine; an existing build folder keeps its launcher, also after `--off`.
- Phase 8 and 8.1: the privacy rule for the owner's private project (aggregates only), and the published pages `docs/measurements/cmake-front.md`, `docs/measurements/path-defines.md` and `docs/cpp-relocatable-paths.md`.
- Phase 9 (owner decisions of 2026-12-22 that the docs of plan 10-03 will publish): C9-01 helper form of the URL, C9-02 the helper starts the store owner, C9-15 `remote_only = true`. Also C9-07 (`err` at once when the owner is down), C9-08 (helper deadlines below 10 s for `get` and `put`), C9-16 (setup checks ccache 4.13 and the helper; `--off` removes the ccache lines and keeps the helper).
- Test isolation of Phase 6 (HARN-01, HARN-02) for every new test.

### Claude's Discretion
- Names of tests, helpers and the wrapper script; the number of sources in the parallel builds; the time margins of the limits (each margin is written next to its assert).
- The order of sections of `docs/cpp.md`, and the exact words, within D-11 to D-13.
- Whether the debugger hint gives commands: only if a run on this machine shows that they work.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Requirements and roadmap
- `.planning/ROADMAP.md` (Phase 10) — goal and success criteria 1 to 3
- `.planning/REQUIREMENTS.md` — CFLT-01, CFLT-02

### Earlier phases
- `.planning/phases/06-c-c-through-the-linked-sccache/06-CONTEXT.md` — root rule, flag injection, compiler floor, test isolation
- `.planning/phases/07-c-c-launcher-setup/07-CONTEXT.md` — env file, profile line, `--off`, conflict warnings, items for the docs
- `.planning/phases/08-real-cmake-project-measurement/08-CONTEXT.md` — privacy rule; the fault run deferred to Phase 10
- `.planning/phases/08.1-c-c-path-defines-across-folders/08.1-CONTEXT.md` — rule K, option P
- `.planning/phases/09-ccache-storage-helper/09-CONTEXT.md` and `09-SPIKE.md` — the ccache fault answers (X2, X3, X6, X9), deadlines, PENDING OWNER items

### Code
- `crates/slicecache/src/sccache_main.rs` — `SWITCHED_ON` (`SCCACHE_IGNORE_SERVER_IO_ERROR`), `server_socket()`, `storage()`, `open()`
- `crates/slicecache/src/late_cache.rs` — `PATIENCE`, `LATER_RETRIES`, `PUT_LIMIT`, `OPEN_LIMIT`, the paused-clock tests
- `crates/slicecache-core/src/fetch.rs` — `FIND_WAIT`, `COPY_WAIT`, `REST`
- `crates/slicecache-store-slicefs/src/folder.rs` — the store lock (`try_lock` on `daemon.lock`)
- `third_party/sccache/src/compiler/compiler.rs` — `DEFAULT_CACHE_READ_TIMEOUT`, `cache_read_timeout()`; `third_party/sccache/src/commands.rs` — `Command::Compile`, the hook call before the connect, the local compile after `failed to connect to or start server` and `no answer from the server`
- `crates/slicecache/tests/common/cpp.rs` (`CppSandbox`), `crates/slicecache/tests/cpp.rs` (`prefix_maps()`, `make_flow`), `crates/slicecache/tests/sccache.rs` (Rust fault tests: `a_killed_server_does_not_stop_a_build`, `a_store_that_another_daemon_has_does_not_stop_a_build`, `a_build_compiles_when_no_server_can_start`, the two-server peer test)

### Docs
- `README.md` — status line, install table, "What to know"
- `docs/cpp-relocatable-paths.md`, `docs/measurements/path-defines.md`, `docs/measurements/cmake-front.md` — link, do not repeat

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `CppSandbox` (`tests/common/cpp.rs`): `command`, `cc`, `sccache`, `wait_for` (exact value), `show_stats`, `server_socket`, `require_tool`, `stop`; `with_ccache()` for the ccache variables and teardown.
- `prefix_maps(root)` in `tests/cpp.rs`: the two flags that slicecache adds; the reference compile of `an_unused_path_define_is_shared_and_equals_a_build_without_the_cache`.
- `make_flow` in `tests/cpp.rs`: a Makefile with `CC = <linked sccache> cc`.
- `Sandbox::store(name).start()` gives a `slicecache daemon` (`Daemon`, killed on drop).
- `common::GROUP_KEY`, `common::free_port()`, and the two-server peer test of `tests/sccache.rs`.
- `kill -9 $(lsof -t <store>/daemon.sock)` in `a_killed_server_does_not_stop_a_build` finds the server process.

### Established Patterns
- The local compile after a fault uses the command line after the hook, so it also has the `-ffile-prefix-map` flags: its object equals the object of a working cache.
- A busy store: `try_lock` fails, the open is retried for `PATIENCE`, a get waits at most until then, later retries come every `LATER_RETRIES`.
- `sccache --show-stats` shows `slicecache: none, because <why>` in the line `Cache location` while the server has no store.
- Docs: README voice, short sentences, a "What to know" list; measurement pages have Method and Limits sections.

### Integration Points
- Plan 10-01: new `tests/cpp_faults.rs`, helpers in `tests/common/cpp.rs`; fixes, if any, in `late_cache.rs`, `slicecache-sccache` or `sccache_main.rs`.
- Plan 10-02: new `docs/cpp.md`, `README.md`.
- Plan 10-03: new `tests/ccache_faults.rs`, helpers in `tests/common/cpp.rs`, the Phase 9 helper (fix surface), `docs/cpp.md`, `README.md`.

</code_context>

<specifics>
## Specific Ideas

- The fault run that Phase 8 deferred ("stop the daemon in the middle of a build") is the tracer of plan 10-01: kill the server while a parallel C build runs.
- The ccache check for success criterion 2 is a counter, not only a clock: `remote_storage_timeout` stays 0 when the helper answers first.
- The page tells the reader what they see in each fault, so a fault is not a mystery: the line `Cache location` of `sccache --show-stats`, `not stored (full)` of `slicecache stats`, `remote_storage_error` of ccache.

</specifics>

<deferred>
## Deferred Ideas

- A deadline in the sccache client for the first answer of its server (a hung server, D-06).
- A test with a real full disk (a small volume).
- `launchctl setenv` or CMake presets for GUI IDEs on macOS; the ccache settings in `ccache.conf` for IDE builds.
- The `crsh:` URL form, so that a missing helper is a miss and not a build error.
- A compiler version check before `-ffile-prefix-map` is added.
- Windows, MSVC, CUDA, direct mode.

</deferred>

---

*Phase: 10-faults-and-documentation*
*Context gathered: 2026-12-22*
