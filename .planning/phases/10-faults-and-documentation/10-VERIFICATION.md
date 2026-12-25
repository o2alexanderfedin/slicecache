---
phase: 10-faults-and-documentation
verified: 2026-12-25T06:18:22Z
status: passed
score: 16/16 must-haves verified (the option P must-have dropped by owner decision)
verified_head: edb1b1975023f5398f509539ee072e93da94c6b3
covered_files:
  - .planning/phases/10-faults-and-documentation/10-01-PLAN.md
  - .planning/phases/10-faults-and-documentation/10-01-SUMMARY.md
  - .planning/phases/10-faults-and-documentation/10-02-PLAN.md
  - .planning/phases/10-faults-and-documentation/10-02-SUMMARY.md
  - .planning/phases/10-faults-and-documentation/10-03-PLAN.md
  - .planning/phases/10-faults-and-documentation/10-03-SUMMARY.md
  - README.md
  - crates/slicecache-core/src/fetch.rs
  - crates/slicecache-store-slicefs/src/folder.rs
  - crates/slicecache/src/ccache_helper/owner.rs
  - crates/slicecache/src/compiler_version.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/cpp_paths.rs
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/ccache_faults.rs
  - crates/slicecache/tests/ccache_helper.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/cpp_faults.rs
  - docs/cpp.md
covered_digest: "v4:sha256:b36bac1bbb6c703af3794d1da4f9cf8ebc76131280b860d9a46b622baeeb4092"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: passed
  previous_score: 16/16
  previous_head: 90a535bcf34d41f1d6a46d2b42d7201677f85103
  mode: delta (docs/cpp.md only; no cargo run)
  gaps_closed: []
  gaps_remaining: []
  regressions: []
  advisories_closed:
    - "docs/cpp.md did not tell about the socket folder refusal of PR #121: closed by the new Limits bullet 'The socket folder' (l.151)"
    - "docs/cpp.md named only ~/.local/state for the compiler answers, and l.112 said 'each compile': closed by l.142 ($XDG_STATE_HOME first) and l.112 ('a compiler that is new enough for it')"
dropped:
  - must_have: "10-01: with SLICECACHE_CPP_PATH_SWAP=all and no server able to start, a program built from a path define runs and prints a path that names the same folder as the define"
    requirement: CPATH-03
    by: owner decision 2026-12-23 (REQUIREMENTS.md lines 46 and 89; PR #72, merged 2026-12-23T08:53:29Z)
    reason: "Option P was removed from the code (commit ccc15ab), and its fault test went with it. The verifier did not accept this; it follows the recorded owner decision, as 08.1-VERIFICATION.md did. The owner may review it. This still holds at 90a535b and edb1b19: REQUIREMENTS.md line 46 and line 89 still record CPATH-03 as dropped."
advisory:
  - finding: "docs/cpp.md l.151 says 'The ccache helper does the same check on this folder'. The helper check (owner.rs open_folder, l.385) uses std::fs::metadata, which follows a symbolic link; the sccache check (sccache_main.rs own_private_dir) uses symlink_metadata and refuses a link. So a link to a private folder of this user passes the helper but not sccache."
    category: other
    reason: "Precision only. The security result that the sentence gives holds: a folder that another user owns, or that group or other users can open, is refused by both checks, and the helper then sends no request (owner.rs l.258, l.267; test an_owner_socket_in_a_folder_that_others_can_open_gets_no_request). A link to a private folder of this user gives another user no place to listen. Either say 'a similar check', or use symlink_metadata in open_folder."
    evidence_status: "code read; no test run"
  - finding: "The cpp_faults.rs list of 'When slicecache fails' (docs/cpp.md l.158) still does not name the socket folder case, although cpp_faults.rs has two tests for it. The case is now described under Limits (l.151)."
    category: other
    reason: "Rest of the PR #121 advisory. The fault behavior is described; only the test list is short by one kind."
    evidence_status: "doc and test read"
---

# Phase 10: Faults and Documentation Verification Report

**Phase Goal:** On both C/C++ paths, a slicecache fault never breaks a build, and a user can read how to set up C/C++ caching and what its limits are.
**Verified:** 2026-12-25T06:18:22Z, delta re-verification at develop edb1b19 (worktree branch `bugfix/v1.1-final-audit`). The full check before it was at develop 90a535b.
**Status:** passed
**Re-verification:** Yes. The prior report (head 26b3cc3) was a pass with no gaps. Code, tests and docs changed after it (PRs #97 to #121), so each must-have was loaded again from the three PLANs and the ROADMAP, and checked against the files at this head.

## Delta re-verification at edb1b19 (2026-12-25T06:18:22Z)

`git diff 90a535b edb1b19` changes only one file of this phase: `docs/cpp.md` (5 lines). The other changes are `.github/workflows/rust.yml` (a new fork unit-test job), `crates/slicecache/tests/setup.rs` (one new phase 7 test), `docs/measurements/path-defines.md` and `.planning` files. No code file of this phase changed, so the fault tests of the full check at 90a535b still apply. No cargo run, measurement or VM was used for this delta. Submodule `third_party/sccache` is still at 2c5d2d4d.

Each new sentence of `docs/cpp.md`, checked against the code:

| Doc line | Sentence | Code | Result |
|----------|----------|------|--------|
| l.112 | The map goes on each compile "of a compiler that is new enough for it (GCC 8, Clang 10 or Apple clang 13 or later)" | `compiler_version.rs` l.21-27: `GCC_FLOOR = 8`, `CLANG_FLOOR = 10`, `APPLE_CLANG_FLOOR = 13`; `cpp_paths.rs` l.418 adds the map only when `takes_prefix_map` is true | MATCHES |
| l.142 | The answers are kept in `$XDG_STATE_HOME/slicecache/compilers`, or in `~/.local/state/slicecache/compilers` when `XDG_STATE_HOME` is not set | `sccache_main.rs` l.40: `config::state_folder().join("compilers")`; `config.rs` l.265-267: `XDG_STATE_HOME`, else `HOME/.local/state`, then `slicecache`. (A relative `XDG_STATE_HOME` is also ignored, `config.rs` l.431-433, as the XDG rules say) | MATCHES |
| l.151 | The sccache socket is in `/tmp/slicecache-<uid>` | `config.rs` l.176-181 `sockets_folder()`; l.194 `sccache_socket` | MATCHES |
| l.151 | The folder must be a real folder (not a symbolic link) of this user, with no access for group and other users | `sccache_main.rs` l.137-150 `own_private_dir`: `symlink_metadata`, `is_dir()` and `uid == geteuid`; then `private_dir` / `check_private` (`folder.rs` l.195-214): `mode & 0o077 == 0` | MATCHES ("mode 700" is the usual case of "no access for group and other users") |
| l.151 | When the folder is not like this, each compile runs without the cache | `sccache_main.rs` l.122-134 `usable()`: the socket becomes `/dev/null/slicecache.sock`, so no server starts and sccache compiles locally. Tests `a_socket_folder_that_others_can_open_is_not_used` and `a_socket_in_a_folder_that_others_can_open_gets_no_connect` (`cpp_faults.rs`), passed in the full check at 90a535b | MATCHES |
| l.151 | stderr names the folder and the fix: `chmod 700 <folder>`, or "that user or root must remove it" | `sccache_main.rs` l.130 prints `slicecache: sccache compiles without the cache: {why}`; `folder.rs` l.209 gives "... or run: chmod 700 <folder>"; `sccache_main.rs` l.144-147 gives "... that user or root must remove it" | MATCHES |
| l.151 | The ccache helper does the same check on this folder, does not use a socket in a bad folder, and ccache compiles without the remote cache | `config.rs` l.186 `crsh_socket` is in the same folder. `owner.rs` l.385-400 `open_folder`: owner uid and `mode & 0o077`; l.258 and l.267 give a `Fault` before and after the connect, so no request goes out and ccache gets an error answer (a miss). Test `an_owner_socket_in_a_folder_that_others_can_open_gets_no_request` | MATCHES in result. One precision point: `open_folder` uses `metadata`, which follows a symbolic link, so it is not exactly "the same check" (see Advisory). Not a gap: each folder that another user can use is refused by both |

CFLT-01 is not contradicted: each new case ends in an uncached or unmapped compile, not a build error. CFLT-02 is not contradicted: the page now also tells the socket folder limit and the `XDG_STATE_HOME` folder, which closes both advisories of the 90a535b check. Truths SC3, 13 and 14 still hold. Line numbers after l.150 of `docs/cpp.md` moved down by one (Limits now ends at l.153, "When slicecache fails" starts at l.155); the old numbers in the tables below are from 90a535b.

Result: status passed, score 16/16, no gaps, 2 small advisories (see frontmatter).

## What changed since the prior verdict

`git diff 26b3cc3 90a535b` touches these files that bear on the phase:

- `crates/slicecache/src/compiler_version.rs` (new, PR #120): slicecache asks each compiler for its version (`--version`, and `-dumpversion` for GCC) and adds `-ffile-prefix-map` only for GCC 8, Clang 10 or Apple clang 13 or later. A good answer is kept in a file. A probe that fails, takes more than 10 s, or gives an unknown text means "no map", and is not kept. Errors when the answer is written are ignored (`keep()` only logs). So a probe fault can not stop a compile.
- `crates/slicecache/src/sccache_main.rs` (PR #121): `usable()` checks the socket folder. When the folder is not a real folder of this user (a symbolic link is refused), or other users can open it (`check_private`: mode & 0o077), the socket becomes `/dev/null/slicecache.sock`. A connect to it fails at once, so sccache starts no server and compiles without the cache. One stderr line says why.
- `crates/slicecache/tests/cpp_faults.rs` (+43): two new tests, `a_socket_folder_that_others_can_open_is_not_used` and `a_socket_in_a_folder_that_others_can_open_gets_no_connect`.
- `crates/slicecache/src/ccache_helper/owner.rs`: a server that runs but does not bind the owner socket in the request deadline is remembered for `LATE_OWNER_MEMORY` (30 s), so each later request is an error at once. A request does not start a second server while one runs. `GET_DEADLINE` 5 s, `PUT_DEADLINE` 8 s and `FAULT_MEMORY` 2 s are unchanged (`owner.rs:19-24`).
- `crates/slicecache/tests/ccache_helper.rs`: two new bind tests; the late-bind test is renamed `a_server_that_binds_late_is_waited_for_and_not_started_again` and now also checks that no second start ran.
- `crates/slicecache/tests/common/cpp.rs`: socket paths now come from `slicecache::sccache_socket` and `slicecache::crsh_socket` (no copy of the hash); teardown waits for the store lock with `wait_for_unlock`; `warm_up` panics on a start error that is not "Text file busy" (review WR-01 fixed).
- `docs/cpp.md` (+9/-9): the compiler floor text (GCC 8, Clang 10, Apple clang 13, the probe and its folder), the percent-encoded URL, `--ccache --off`, the `hash_dir` config file search, "when ccache is on `PATH`" for `--stop-storage-helpers`, the 30 s late-owner memory, and the refusals of `setup --ccache`.
- `README.md`: one measurement number changed (review IN-02 fixed).
- `crates/slicecache/tests/ccache_faults.rs` is unchanged since 26b3cc3. Fork pin of `third_party/sccache` is 2c5d2d4d.

None of these changes weakens a fault path. The two new code paths (compiler probe, socket folder refusal) each end in an uncached or unmapped compile, not in a build error.

## Goal Achievement

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| SC1 | On the sccache path and on the ccache path, a stopped, slow or full slicecache makes the compile a miss: the build ends with success and gives correct objects | ✓ VERIFIED | Orchestrator gate at this HEAD (`cargo test --workspace --locked --no-fail-fast -j 4`, log `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/reverify-test.log`): 505 passed, 0 failed, 1 ignored (`mdns_finds_the_peer`, multicast). `tests/cpp_faults.rs` 9 passed, `tests/ccache_faults.rs` 7 passed. cmake, ninja and ccache were on `PATH`, so the tool tests ran. Each fault test asserts exit 0, byte-equal objects, and a sign that the fault fired (the two PR #121 tests do this through `compile_a`, which calls `cc` (asserts success) and compares the object with a reference) |
| SC2 | With a slow slicecache, a `get` from ccache gives up before the 10 s data timeout of ccache | ✓ VERIFIED | `a_paused_owner_ends_a_get_before_the_data_timeout` passes. `GET_DEADLINE` 5 s, `PUT_DEADLINE` 8 s (`owner.rs:19,21`), both below 10 s. The late-owner wait stays inside the request deadline (unit tests `a_get_ends_at_its_deadline_and_a_put_at_its_own`, `an_owner_that_binds_late_and_hangs_is_a_slow_owner` pass) |
| SC3 | The documentation tells how to use the C/C++ launcher and ccache, says that objects and debug info hold paths relative to the project root, says that all peers need the same toolchain, and gives the limits (GUI IDEs, existing build trees) | ✓ VERIFIED | `docs/cpp.md`: Switch it on (l.5), Switch it off (37), Make (47), ccache (58), Paths in objects and debug info (110), Share with other machines (128), Limits (140: compiler floors, CMake 3.17, IDE, build folders, copied CMake cache, setup environment, preprocessor, systems, hung server, missing helper, helper that does not start), When slicecache fails (154). README links the page at l.5, 53, 57, 58, 97, 261 |
| 1 | 10-01: server killed by `kill -9` during `make -j4`: make exits 0, objects byte-equal, `compiling locally` | ✓ VERIFIED | `a_server_killed_during_a_parallel_build_does_not_stop_it` passes |
| 2 | 10-01: store held by `slicecache daemon`, store folder mode 0755, no server can start: exit 0, byte-equal | ✓ VERIFIED | `a_store_that_slicecache_daemon_has_does_not_stop_a_compile`, `a_store_folder_that_others_can_open_does_not_stop_a_compile`, `a_compile_runs_locally_when_no_server_can_start` pass |
| 3 | 10-01: option P (`SLICECACHE_CPP_PATH_SWAP=all`) with no server | DROPPED (owner decision) | CPATH-03 dropped by the owner on 2026-12-23: `REQUIREMENTS.md` line 46 and line 89. Code and test removed. Not counted in the score |
| 4 | 10-01: `SLICECACHE_MAX_STORE_BYTES=1`: exit 0, `refused` >= 1, no stored entry, byte-equal | ✓ VERIFIED | `a_full_store_does_not_stop_a_compile_and_stores_nothing` (cpp_faults.rs) passes |
| 5 | 10-01: store lock held: compile < 15 s, byte-equal, busy store named in `--show-stats`; after release a new compile is stored | ✓ VERIFIED | `a_store_that_is_busy_at_the_start_holds_a_compile_for_a_short_time` passes; `PATIENCE` 5 s and `LATER_RETRIES` 10 s at `late_cache.rs:14,16` |
| 6 | 10-01: peer server paused with SIGSTOP: compile < 10 s, no new hit, byte-equal; `SIGCONT` at teardown | ✓ VERIFIED | `a_paused_peer_holds_a_compile_for_a_short_time` passes; `FIND_WAIT` 1 s, `COPY_WAIT` 30 s, `REST` 30 s in `slicecache-core/src/fetch.rs:16,20,24` |
| 7 | 10-01: `tests/cpp.rs` and `tests/sccache.rs` still pass | ✓ VERIFIED | cpp 21 passed, sccache 34 passed. The one filtered cpp test (`a_compile_never_reaches_another_sccache`, port 4226) passed in CI run 51730354642: `gh run view` gives conclusion `success`, headSha `90a535bcf34d41f1d6a46d2b42d7201677f85103` |
| 8 | 10-03: owner paused during a get: exit 0 in < 10 s, timeout counter unchanged, `remote_storage_error` up | ✓ VERIFIED | See SC2 |
| 9 | 10-03: owner paused between get and put: put part < 10 s, timeout counter unchanged | ✓ VERIFIED | `a_paused_owner_ends_a_put_before_the_data_timeout` passes |
| 10 | 10-03: `max_store_bytes = 1` in the `@config` file: exit 0, `refused` >= 1, no remote hit next time | ✓ VERIFIED | `a_full_store_does_not_stop_a_compile_and_stores_nothing` (ccache_faults.rs) passes |
| 11 | 10-03: owner killed and helper killed during a parallel ccache build: make exits 0, objects byte-equal | ✓ VERIFIED | `an_owner_killed_during_a_parallel_build_does_not_stop_it`, `a_helper_killed_during_a_parallel_build_does_not_stop_it` pass |
| 12 | 10-03: owner cannot open the store (mode 0755): exit 0, `remote_storage_error` >= 1 | ✓ VERIFIED | `an_owner_that_cannot_open_the_store_costs_a_compile_one_wait` passes |
| 13 | 10-03: docs/cpp.md ccache part: `setup --ccache`, what it writes, compression off, `remote_only`, 4.13+, missing-helper limit, fault cost, old helpers after an upgrade, not two caches | ✓ VERIFIED | `docs/cpp.md` l.58 to 108, Limits l.151, 152. Each new sentence checked against code below |
| 14 | 10-03: each fault sentence of docs/cpp.md and README.md agrees with what the tests of plans 10-01 and 10-03 proved | ✓ VERIFIED | Each time value in "When slicecache fails" matches the constants above and `LATE_OWNER_MEMORY` (30 s, `owner.rs:28`), and each fault kind of the plan tests is described. The socket folder refusal of PR #121 is a later case that no sentence describes (see Advisory) |

Plan 10-02 truths (README link, on/off texts, paths, toolchain, limits, links resolve) are covered by SC3, rows 13 and 14, and the doc and link checks below. The 10-02 limits truth names "GCC 8 and Clang 10 or later": the page now says GCC 8, Clang 10 or Apple clang 13, and that an older or unknown compiler gets no map and still compiles. That matches `compiler_version.rs` and is a better text than the plan asked for.

**Score:** 16/16 truths verified (17 rows less the dropped row 3). 0 present, behavior-unverified. SC2, rows 8, 13 and 14 overlap SC2 and SC3 and count as separate rows, as in the prior report.

### Docs against code (re-checked at this head)

| Doc text | Code | Match |
|---|---|---|
| l.142: map only for GCC 8, Clang 10, Apple clang 13 or later; `--version`, and `-dumpversion` for GCC; answer kept; older or unknown compiler gets no map, key per folder | `compiler_version.rs:21-31` (floors, `PROBE_TIME` 10 s), `takes_map`, `keep`; `sccache_main.rs` passes `ProbedCompilers::new(state_folder()/compilers)` to `CppPaths::new`; `cpp_paths.rs:418` filters the map by `takes_prefix_map`, and a "no" goes to `per_folder` (no map, key per folder). Tests pass: `the_floors_decide`, `a_slow_compiler_is_no_and_its_answer_is_not_kept`, `a_program_that_is_not_found_is_no`, `cpp_paths::tests::a_gcc_older_than_8_gets_no_map_and_its_compile_works` (a fake GCC 7 that fails on the flag), `a_new_gcc_gets_the_map_and_is_probed_one_time` | yes (folder is `$XDG_STATE_HOME/...` when that is set; see Advisory) |
| l.68: URL paths percent-encoded | `setup::ccache::tests::paths_are_percent_encoded` passes | yes |
| l.62: setup refuses when ccache is absent or older than 4.13, or the `--config` file is not there; stops when the helper cannot start | `setup_ccache_refuses_and_changes_nothing`, `setup_ccache_refuses_a_config_file_that_is_not_there`, `setup_ccache_stops_when_the_helper_cannot_start` pass | yes |
| l.72: a later setup keeps the group as it is | `a_plain_setup_keeps_the_ccache_group` passes | yes |
| l.92: `hash_dir = false` warning, config file search order | `setup::conflicts::tests::the_config_file_of_ccache_is_found_as_ccache_finds_it`, `hash_dir_false_in_the_config_file_is_off_too`, `hash_dir_false_in_the_config_file_of_ccache_is_a_warning` pass | yes |
| l.96: `setup --ccache --off` removes only the ccache group | `setup_ccache_off_removes_only_the_ccache_group` passes | yes |
| l.78: the helper's server gets five `SLICECACHE_*` settings | `config::SERVER_SETTINGS` (`config.rs:104`, five names); `the_server_that_the_helper_starts_gets_the_sharing_settings` passes | yes |
| l.76: the helper's server does not stop after 10 minutes idle | `start.rs:38` pushes `SCCACHE_IDLE_TIMEOUT=0` | yes |
| l.165: busy store "about 5 seconds"; peer 1 s / 30 s / 30 s | `late_cache.rs:14`, `fetch.rs:16-24` | yes |
| l.171-172: helper get 5 s, put 8 s, 2 s fault memory, 30 s after a server that does not bind | `owner.rs:19-28` | yes |
| l.151: D-08 missing helper fails each compile; a new shell is safe | `a_missing_helper_path_is_a_build_error`, `a_new_shell_builds_with_plain_ccache_when_the_helper_is_gone` pass (ccache binary 11 passed) | yes |

### Advisory (new scope, not blocking)

| # | Finding | Category | Why advisory |
|---|---------|----------|--------------|
| 1 | PR #121 socket folder refusal is not in `docs/cpp.md` or `README.md`. The compile runs uncached and sccache prints `slicecache: sccache compiles without the cache: ...` with the fix (`chmod 700 <folder>`, or "that user or root must remove it"). The `cpp_faults.rs` list on l.158 does not name this case. The texts of l.163, l.164 and README l.93 (a new server, retry every 10 s, `--show-stats` says why) are about other cases and do not describe this one: here no server starts | other | The page's rule "a fault does not stop a build" holds for it (the two tests assert exit 0 and a byte-equal object). The must-haves name stopped, slow and full faults. A one-line bullet under "With the launcher" closes it |
| 2 | l.142 names `~/.local/state/slicecache/compilers`; with `XDG_STATE_HOME` set the folder is `$XDG_STATE_HOME/slicecache/compilers`. l.112 says the map goes on "each compile"; since PR #120 that holds only for the compilers of l.142 | other | Precision only; the default path and the rule are correct |

### Required Artifacts

`verify.artifacts`: 10-01 2/2, 10-02 2/2, 10-03 3/3.

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `crates/slicecache/tests/cpp_faults.rs` | launcher-path fault matrix | ✓ VERIFIED | 9 tests (7 of the plan, 2 from PR #121), 9 passed |
| `crates/slicecache/tests/ccache_faults.rs` | ccache-path fault matrix | ✓ VERIFIED | unchanged since 26b3cc3; 7 passed |
| `crates/slicecache/tests/common/cpp.rs` | shared helpers (`Paused`, `pid_on`, `slow_compiler`, `warm_up`, ...) | ✓ VERIFIED | wired from both fault files; socket paths now from the library |
| `crates/slicecache/tests/ccache_helper.rs` | helper tests, including the late-bind test | ✓ VERIFIED | 11 passed |
| `docs/cpp.md` | the C and C++ page | ✓ VERIFIED | all sections present |
| `README.md` | links to `docs/cpp.md` | ✓ VERIFIED | l.5, 53, 57, 58, 97, 261 |

### Key Link Verification

`verify.key-links`: 10-01 3/3, 10-02 3/3, 10-03 3/3.

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| cpp_faults.rs / ccache_faults.rs | common/cpp.rs | `CppSandbox::new`, `with_ccache` | WIRED | |
| cpp_faults.rs | sccache_main.rs | `compiling locally` | WIRED | |
| cpp_faults.rs | late_cache.rs | `another slicecache daemon` | WIRED | |
| ccache_faults.rs | `src/bin/ccache-storage-slicecache.rs` | `CCACHE_REMOTE_STORAGE` | WIRED | |
| README.md | docs/cpp.md | relative links and `#ccache` | WIRED | `## ccache` at l.58 |
| docs/cpp.md | docs/cpp-relocatable-paths.md, measurements | relative links | WIRED | every relative link of README.md and docs/cpp.md resolves (script check) |
| docs/cpp.md | README `#share-the-cache-between-machines` | link at l.138 | WIRED | README l.120 |
| docs/cpp.md | setup.rs | `unset CMAKE_C_COMPILER_LAUNCHER CMAKE_CXX_COMPILER_LAUNCHER` | WIRED | |
| sccache_main.rs | compiler_version.rs | `ProbedCompilers::new(state_folder()/compilers)` into `CppPaths::new` | WIRED | |
| OwnerBackend | sccache server socket | `Sockets { owner, server }` | WIRED | unit test `a_failed_start_waits_for_a_server_that_runs_and_binds_late` still exists and passes |

### Data-Flow Trace (Level 4)

Not applicable: tests and documentation, no rendered dynamic data.

### Behavioral Spot-Checks

The orchestrator ran the gate once on this HEAD. This verification did not run cargo, as the task rules require; it read the log.

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Workspace gate | `cargo test --workspace --locked --no-fail-fast -j 4 -- --skip a_compile_never_reaches_another_sccache` (orchestrator) | 505 passed, 0 failed, 1 ignored; `cpp_faults` 9, `ccache_faults` 7, `ccache_helper` 11, `ccache` 11, `cpp` 21, `sccache` 34, `setup` 22 | ✓ PASS |
| Port-bound test | `a_compile_never_reaches_another_sccache` | not run locally (port 4226 reserved); `gh run view 51730354642 --json conclusion,headSha` gives `success` at 90a535b (Linux and macOS jobs per the orchestrator) | ✓ PASS (CI) |

### Probe Execution

No probes declared; none apply.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| CFLT-01 | 10-01, 10-03 | On both paths, a stopped, slow or full slicecache makes the compile a miss, never a build error, and a `get` gives up before ccache's 10 s data timeout | ✓ SATISFIED | SC1, SC2, rows 1 to 12. The one build error (a missing ccache helper with the helper URL) is owner decision D-08, documented as a limit |
| CFLT-02 | 10-02, 10-03 | Docs: launcher and ccache use, debug-path rule, same toolchain, limits (GUI IDEs, existing build trees) | ✓ SATISFIED | SC3, rows 13, 14; doc table above |

Plan frontmatter: 10-01 `[CFLT-01]`, 10-02 `[CFLT-02]`, 10-03 `[CFLT-01, CFLT-02]`. `REQUIREMENTS.md` lines 53, 54, 98 and 99 map both to Phase 10 as Complete. No orphaned requirements.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (none) | | `TBD`, `FIXME`, `XXX` | | no match in README.md, docs/cpp.md, the four test files, `compiler_version.rs`, `sccache_main.rs` or `owner.rs` |

### Code review, security and validation records

- `10-REVIEW-DISPOSITION.md`: WR-01, IN-01, IN-02, IN-03 all `fixed`, 0 open. The fixes are in the code at this head (`warm_up` panics on other start errors; the late owner thread is joined; README has one number; docs/cpp.md says "when ccache is on `PATH`" and shows the percent-encoding).
- `10-SECURITY.md`: `status: verified`, `threats_open: 0`.
- `10-VALIDATION.md`: `status: validated`, `nyquist_compliant: true`.

### Human Verification Required

None.

### Gaps Summary

No gaps. Both C/C++ paths keep a full fault matrix, and all 16 of its tests pass at 90a535b in a 505-test gate with 0 failures. The new code of PR #120 (compiler version floors) and PR #121 (socket folder refusal) ends in an unmapped or uncached compile, never a build error, so CFLT-01 still holds. `docs/cpp.md` matches the code for the compiler floors, the ccache setup, the settings list and every time limit. One advisory: the page does not yet tell about the socket folder refusal of PR #121. The build goes on, as the page says, and the stderr line names the fix, but the launcher fault texts (new server, retry every 10 s, `--show-stats`) do not describe this case. The option P truth stays dropped by owner decision, recorded in `REQUIREMENTS.md`; the owner may review it.

---

_Verified: 2026-12-25T05:36:17Z (full, at 90a535b); 2026-12-25T06:18:22Z (delta, at edb1b19)_
_Verifier: Claude (gsd-verifier)_
