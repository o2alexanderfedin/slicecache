---
phase: 14-peer-fetch-path
plan: 03
subsystem: sccache-front
tags: [peer, stats, show-stats, PeerCounters, fork, docs]

requires:
  - "14-01: slicecache_api::PeerCounters and the four slicecache stats peer lines"
  - "14-02: dormant members (what 'connected' counts)"
provides:
  - "Fork: sccache::cache::PeerStats (timeouts, faults, skipped, switches; since)"
  - "Fork: CacheStorage::peer_stats (default None), forwarded by ReadOnlyStorage and MultiLevelStorage"
  - "Fork: ServerStats::{peers_counted, peer_timeouts, peer_faults, peers_skipped, peer_switches}, SccacheService::peer_baseline, ServerStats::add_peer"
  - "Fork: --show-stats lines Peer timeouts, Other peer faults, Peers skipped by breaker, Switched to another peer"
  - "SccacheStorage::new takes a PeerCounters (last parameter); impl CacheStorage::peer_stats"
  - "docs/cpp.md section Slow or broken peers; docs/setup.md stats example of today and the meaning of connected"
affects: [14-07, 14-08]

actuals:
  tokens: 6900     # chars/4 over the realized diff (fork 4 files + slicecache 4 files, about 27,500 chars)
  tasks: 2
  commits: 4
plan_head_before: 94e63c29a608d164ba84e79318b9707dbcb95365
plan_head_after: b128a6939b6094fa666dbfd5f7380af36a3f7c15
fork_commits: [4ad502651d2003437944fea523fffc4169be9a1a, 5c9481ef3ec2282a186e2f65a59f466125af4101]

tech-stack:
  added: []
  patterns:
    - "One set of counters, two readers: the storage gives a sync snapshot (peer_stats), the server keeps a baseline for --zero-stats, as for direct_stats"
    - "A presence flag (peers_counted) in ServerStats: the peer lines show only for a storage that counts peers"

key-files:
  created: []
  modified:
    - third_party/sccache/src/cache/storage.rs
    - third_party/sccache/src/cache/readonly.rs
    - third_party/sccache/src/cache/multilevel.rs
    - third_party/sccache/src/server.rs
    - third_party/sccache/src/test/mock_storage.rs
    - third_party/sccache
    - crates/slicecache-sccache/src/lib.rs
    - crates/slicecache/src/sccache_main.rs
    - docs/cpp.md
    - docs/setup.md

key-decisions:
  - "ServerStats has a fifth field peers_counted (serde default false): add_peer sets it and the printer shows the four peer lines only when it is true. So a storage that is not slicecache shows no new line, and slicecache shows the lines with 0 after --zero-stats"
  - "peer_stats is on CacheStorage, not on PreprocessorCacheStorage, because it is about the cache and not about direct mode"
  - "SccacheStorage::new has 8 parameters; it gets #[allow(clippy::too_many_arguments)] with a reason, not a new struct"

requirements-completed: [PEER-03]

coverage:
  - id: D1
    description: "PeerStats::since gives each count minus the earlier one, never below 0"
    requirement: PEER-03
    verification:
      - kind: unit
        ref: "third_party/sccache/src/server.rs#peer_stats_since_subtracts_each_count"
        status: pass
    human_judgment: false
  - id: D2
    description: "--show-stats prints the four peer lines with their counts"
    requirement: PEER-03
    verification:
      - kind: unit
        ref: "third_party/sccache/src/server.rs#peer_stats_are_printed_with_their_labels"
        status: pass
    human_judgment: false
  - id: D3
    description: "A storage that asks no peers shows no peer line; a storage that counts peers shows them also with 0"
    requirement: PEER-03
    verification:
      - kind: unit
        ref: "third_party/sccache/src/server.rs#peer_stats_of_a_storage_with_no_peers_are_not_printed"
        status: pass
    human_judgment: false
  - id: D4
    description: "The sum of ServerStats adds the four peer counts and the flag"
    requirement: PEER-03
    verification:
      - kind: unit
        ref: "third_party/sccache/src/server.rs#the_sum_of_server_stats_adds_every_count"
        status: pass
    human_judgment: false
  - id: D5
    description: "SccacheStorage::peer_stats reads the PeerCounters handle that the engine adds to"
    requirement: PEER-03
    verification:
      - kind: unit
        ref: "crates/slicecache-sccache/src/lib.rs#peer_stats_read_the_shared_counters"
        status: pass
    human_judgment: false
  - id: D6
    description: "get_info shows the peer counts since the last zero_stats or take_stats; the storage keeps its counts; a storage with no peers gives none"
    requirement: PEER-03
    verification:
      - kind: unit
        ref: "third_party/sccache/src/server.rs#peer_stats_count_from_the_last_zero"
        status: pass
    human_judgment: false

duration: 70min
completed: 2026-12-30
status: complete
---

# Phase 14 Plan 03: Peer counts in sccache --show-stats Summary

**`sccache --show-stats` now shows "Peer timeouts", "Other peer faults", "Peers skipped by breaker" and "Switched to another peer". The server reads them from the same `PeerCounters` handle that `slicecache stats` reads, and keeps a baseline for `--zero-stats`, as for the direct-mode lines. The docs map each line and show the stats output of today.**

## Accomplishments

- Fork (`o2alexanderfedin/sccache`, branch `slicecache-linked`, commits `4ad50265` and `5c9481ef`, fast-forwards from `12e0392d`):
  - `PeerStats` with `since` (saturating) in `cache/storage.rs`; `CacheStorage::peer_stats() -> Option<PeerStats>`, default `None`.
  - `ReadOnlyStorage` forwards it to the inner storage; `MultiLevelStorage` to the first level, as `direct_stats`.
  - `ServerStats`: `peers_counted`, `peer_timeouts`, `peer_faults`, `peers_skipped`, `peer_switches` (all `#[serde(default)]`), in the `AddAssign` destructure and in `stats_of_each`. `add_peer` beside `add_direct`.
  - `SccacheService::peer_baseline` (set in all three constructors). `get_info` (through `peers_since_zero`), `zero_stats` and `take_stats` read `peer_stats` the same way as `direct_stats`.
  - The four `set_stat!` lines after "Cache timeouts", only when `peers_counted` is true.
  - Test support: `MockStorage::with_peers` gives peer counts that a test can change (second fork commit).
- slicecache: `SccacheStorage::new(.., memos, peers: PeerCounters)`; `impl CacheStorage::peer_stats` copies the four counts. `sccache_main::storage` gives it the `peer_counters` handle of 14-01, whose clone goes to the engine.
- docs/cpp.md: "### Slow or broken peers" under "Share with other machines", with the table `slicecache stats` / `sccache --show-stats` and the `--zero-stats` rule. No deadline values (plan 14-07 writes them).
- docs/setup.md: the `slicecache stats` example now has every line of `stats_text` (lost puts, the direct lines, the four peer lines, pending puts), made with the `{label:<23}` format of the code, so the labels longer than 23 characters have one blank. A short key under the example links to durability.md, the direct mode docs and the new section, and says what `connected` counts. The group key list no longer says "shows the number of connected peers".

## Task Commits

1. Task 1, fork: `4ad50265` on `origin/slicecache-linked` ("Show the peer counts of the storage in --show-stats")
2. Task 1, pointer: `c0e7bf9` chore(14-03): move the sccache fork to 4ad50265
3. Task 1, slicecache: `8a55f3a` feat(14-03): sccache --show-stats reads the peer counts of slicecache stats
4. Task 2: `58e177c` docs(14-03): peer lines of the stats, and what connected counts
5. Task 1, fork test of the baseline: `5c9481ef` on `origin/slicecache-linked` ("Test the --zero-stats baseline of the peer counts")
6. Task 1, pointer: `b128a69` chore(14-03): move the sccache fork to 5c9481ef

## TDD red results (test first, each seen failing before the code)

- Fork, tests only (`peer_stats` filter): did not compile, 13 errors: `cannot find struct PeerStats` (5), `ServerStats has no field named peers_counted / peer_timeouts / peer_faults / peers_skipped / peer_switches` (5), `no method named add_peer` (2), and one follow-on type error.
- slicecache-sccache, tests only (`peer_stats` filter): did not compile, 7 errors: `cannot find type PeerCounters` (3), `cannot find PeerStats` (1), `this function takes 7 arguments but 8 arguments were supplied` (3).

## Test results (after the rebase onto 14-04)

- Fork `cargo test --no-default-features --lib peer_stats`: 4 passed (with `peer_stats_count_from_the_last_zero`).
- Fork `--lib the_sum_of_server_stats_adds_every_count`: 1 passed; fork `--lib server::`: 31 passed.
- `cargo test -p slicecache-sccache`: 22 passed (lib), 0 failed.
- `cargo test -p slicecache --test stats`: 4 passed.
- `cargo clippy -p slicecache-sccache -p slicecache --all-targets --locked --no-deps -- -D warnings`: exit 0 (the fork's own old rustc warnings stay, as in 14-01).
- `cargo fmt --all -- --check` and `cargo fmt --manifest-path third_party/sccache/Cargo.toml -- --check`: clean. `Cargo.lock` did not change (T-14-SC).

## Deviations from Plan

**1. [Rule 2 - Correctness] A presence flag `peers_counted` in `ServerStats`**
- Found during: Task 1 (before the code)
- Issue: the action prints the four lines always, but the must-have says a storage that is not slicecache "shows no peer counts and changes nothing in --show-stats". Four plain `u64` fields cannot tell 0 from "this storage asks no peers". "Print when not 0" would break the other must-have: after `--zero-stats` the lines must read 0.
- Fix: a fifth `#[serde(default)]` field `peers_counted`. `add_peer` sets it, `AddAssign` ORs it, and the printer shows the lines only when it is true. A third fork test, `peer_stats_of_a_storage_with_no_peers_are_not_printed`, shows both cases.
- Files: `third_party/sccache/src/server.rs`. Commit: fork `4ad50265`.
- The text of `--show-stats` does not change for other storages. Its JSON form (`--stats-format=json`) has the five new keys for every storage, with `false` and `0` when the storage asks no peers. This is the same as the phase 13 fields `direct_verify_*`. The slicecache tests that read the JSON (`sccache_count` in `crates/slicecache/tests/common/cpp.rs`, `timings.rs`) read keys by name, so new keys do not change them.

**2. [Rule 3 - Blocking] `#[allow(clippy::too_many_arguments)]` on `SccacheStorage::new`**
- Found during: Task 1 (clippy with `-D warnings`)
- Issue: the new last parameter gives 8 parameters, over the clippy limit of 7.
- Fix: the allow, with a comment. A struct of the parts would only move the list and change every caller.
- Commit: `8a55f3a`.

**3. [Rule 2 - Test] A service-level test of the `--zero-stats` baseline**
- The plan has no test for the zero baseline (must-have 2), but 14-VALIDATION.md says the `peer_stats` filter covers it. The fork has the harness for it (`MockService::mock_with_storage`).
- Fix: `MockStorage::with_peers` and the test `peer_stats_count_from_the_last_zero` (it passes on the first run, because it tests code of the first fork commit). Fork commit `5c9481ef`, pointer `b128a69`.

**4. Fork tests in `server.rs`, not in `storage.rs`**
- The plan does not name the file of the fork tests. They are in the `server.rs` tests module, so that `grep -c "fn peer_stats" src/cache/storage.rs` stays 1.
- In `crates/slicecache-sccache/src/lib.rs`, `grep -c "fn peer_stats"` gives 2, not 1: the method and the required test `peer_stats_read_the_shared_counters` both match. The code was not bent to the grep.

**5. docs/setup.md: more than the four lines** (orchestrator note)
- The example also lacked the lines of phases 12 and 13. It now has every line of today's `stats_text`, and a short key to them.

## Known gaps

- `IpcStorage` (the client-side storage of the fork) does not forward `peer_stats`; slicecache does not use the client-side mode.

## Self-Check: PASSED

- FOUND: third_party/sccache/src/cache/storage.rs (PeerStats, fn peer_stats), src/test/mock_storage.rs (with_peers), readonly.rs, multilevel.rs, server.rs (peer_baseline x7, "Peers skipped by breaker")
- FOUND: crates/slicecache-sccache/src/lib.rs (fn peer_stats, peer_stats_read_the_shared_counters)
- FOUND: docs/cpp.md "### Slow or broken peers"; docs/setup.md "peers skipped by breaker"; "shows the number of connected peers" count 0
- FOUND: 4ad50265 and 5c9481ef on origin/slicecache-linked; the pointer of HEAD names 5c9481ef
- FOUND: commits c0e7bf9, 8a55f3a, 58e177c, b128a69 in HEAD
