---
status: verifying
trigger: "wrong_settings_do_not_stop_a_build and the_server_of_another_sccache_is_never_used (crates/slicecache/tests/sccache.rs) failed in a full workspace run with 'Compile requests 0' and 'Cache location Local disk' in builds_without_a_cache; both passed alone. Coordinator: root-cause fix, never 'flaky'; stress them, see server-start-under-load.md."
created: 2026-12-30T11:45:00Z
updated: 2026-12-30T12:20:00Z
---

## Current Focus

bug_class: Bohrbug with an environment trigger (two test runs of one user at the same time)
hypothesis: "confirmed - see Evidence 12:00 to 12:20"
test: "stress: two copies of the two tests at the same time, 6 rounds, with the fix"
expecting: "0 failures"
next_action: "full gates on the final head"

reasoning_checkpoint:
  hypothesis: "server_socket names the socket of a server without a usable config only by the error text, in /tmp/slicecache-<uid>, so two environments with the same error share one server; the --stop-server of one ends the server of the other, and its --show-stats finds no server"
  confirming_evidence:
    - "one copy of the two tests: 5 of 5 rounds green; two copies at the same time: one copy failed in 5 of 5 rounds, with 'Compile requests 0' and 'Local disk' and a good build"
    - "by hand: sandbox a starts a server with SLICECACHE_CONFIG=/no/such/file; sandbox b (other HOME and store) shows that server's stats and its --stop-server prints a's base directory; a then shows 'Local disk'"
  falsification_test: "with the fix, two copies at the same time must not fail; the new test must fail without the fix"
  fix_rationale: "a server is per store; with a broken config there is no store, so the next best identity is each input of the config (SLICECACHE_ variables, HOME, XDG_CONFIG_HOME, XDG_CACHE_HOME) with the error"
  blind_spots: "a user with two shells that differ only in an unrelated SLICECACHE_ variable now gets two no-cache servers; each ends after its idle time"
  candidate_causes:
    - "code: socket name from the error text only (server_socket)"
    - "environment: two test runs of one user at the same time (the parallel debugger, or develop and branch rounds)"
  and_gate: "yes: the shared name (code) AND two runs with the same error at the same time (environment)"

## Symptoms

expected: "builds_without_a_cache finds 'slicecache: none, because <reason>' in --show-stats after a build"
actual: "--show-stats printed the empty stats of the client (Compile requests 0, Cache location Local disk: <sandbox>/sccache-dir)"
errors: "assertion at crates/slicecache/tests/sccache.rs:758 in both tests"
reproduction: "full cargo test --workspace run on macOS at 11:05 on 2026-12-30 (load 100-170); also seen in develop round 2 of sccache-idle-and-self-wrap.md"
started: "seen at least since 2026-12-28"

## Eliminated

## Evidence

- timestamp: 2026-12-30T11:45:00Z
  checked: "sccache_main.rs server_socket and config::sockets_folder"
  found: "with a config error the socket is /tmp/slicecache-<uid>/<socket_stem(error text)>.sock, a folder that all processes of the user share; the store socket is per store, but this one depends only on the error text"
  implication: "two sandboxes with the same config error share one server"
- timestamp: 2026-12-30T11:45:00Z
  checked: "sccache-idle-and-self-wrap.md develop round 2"
  found: "the same two tests failed with 'Compile requests 0' in a round where develop and the branch ran at the same time"
  implication: "fits the shared-socket hypothesis: two runs of the same tests at the same time"
- timestamp: 2026-12-30T12:00:00Z
  checked: "two-tests.sh: the two tests in one process, 5 rounds; then two processes at the same time, 5 rounds (binary of 518c489)"
  found: "one process: 10 of 10 ok. Two processes: in each round one process failed both tests ('Compile requests 0', 'Cache location Local disk', the build itself passed with no 'compiling locally')"
  implication: "the failure needs a second run of the same tests at the same time"
- timestamp: 2026-12-30T12:03:00Z
  checked: "by hand: two folders a and b with other HOME and SLICECACHE_STORE, both SLICECACHE_CONFIG=/no/such/file"
  found: "a --start-server listened on /tmp/slicecache-501/262048d5da2dd986.sock; b --show-stats showed that server ('none, because the config file /no/such/file does not exist'); b --stop-server printed the stats of a (base directory .../a/); a --show-stats then said 'Local disk'"
  implication: "confirmed: one server for both, and the stop of one ends the server of the other"
- timestamp: 2026-12-30T12:10:00Z
  checked: "new test a_server_without_a_config_is_not_shared_with_other_settings"
  found: "red before the fix ('the server of the first folder ended', Local disk); green after it; the two old tests green"
  implication: "the test covers the cause"
- timestamp: 2026-12-30T12:20:00Z
  checked: "two-tests.sh with the fix: two processes at the same time (rounds 5 and 6 of an earlier run are not valid: a red run of another test rebuilt the sccache binary at the old code meanwhile)"
  found: "rounds 1 to 6: 4 of 4 tests ok in each round; failed processes 0; no server of the stress was left (pgrep found none)"
  implication: "the fix holds under the stress that failed 5 of 5 rounds before"

## Resolution

root_cause: "server_socket (crates/slicecache/src/sccache_main.rs) named the socket of a server without a usable config only by the error text, in /tmp/slicecache-<uid>. The errors of these tests have no sandbox path, so two test runs of one user at the same time shared one such server, and the --stop-server in one (in the test or in Drop for Project) ended the server of the other. AND-gate: the shared name AND two runs with the same error at the same time."
fix: "no_config_socket: the name comes from the error and from each variable that the config comes from (SLICECACHE_ variables except SLICECACHE_OLD_SERVER_SOCKET, HOME, XDG_CONFIG_HOME, XDG_CACHE_HOME)"
verification: "new test red before and green after; two-tests.sh with two processes at the same time: 0 failures with the fix, against 5 of 5 rounds failed before"
files_changed:
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/sccache.rs
