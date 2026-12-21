---
phase: 02-local-cache-daemon
verified: 2026-12-21T19:41:53Z
status: passed
score: 5/5 must-haves verified
covered_files:
  - ".github/workflows/rust.yml"
  - ".planning/phases/02-local-cache-daemon/02-01-PLAN.md"
  - ".planning/phases/02-local-cache-daemon/02-01-SUMMARY.md"
  - ".planning/phases/02-local-cache-daemon/02-02-PLAN.md"
  - ".planning/phases/02-local-cache-daemon/02-02-SUMMARY.md"
  - ".planning/phases/02-local-cache-daemon/02-03-PLAN.md"
  - ".planning/phases/02-local-cache-daemon/02-03-SUMMARY.md"
  - ".planning/phases/02-local-cache-daemon/02-04-PLAN.md"
  - ".planning/phases/02-local-cache-daemon/02-04-SUMMARY.md"
  - "Cargo.lock"
  - "Cargo.toml"
  - "README.md"
  - "clippy.toml"
  - "crates/slicecache-api/Cargo.toml"
  - "crates/slicecache-api/src/lib.rs"
  - "crates/slicecache-core/Cargo.toml"
  - "crates/slicecache-core/src/clock.rs"
  - "crates/slicecache-core/src/commit.rs"
  - "crates/slicecache-core/src/contract.rs"
  - "crates/slicecache-core/src/engine.rs"
  - "crates/slicecache-core/src/fetch.rs"
  - "crates/slicecache-core/src/lib.rs"
  - "crates/slicecache-core/src/mem.rs"
  - "crates/slicecache-core/src/peers.rs"
  - "crates/slicecache-core/src/virtual_clock.rs"
  - "crates/slicecache-core/tests/contract.rs"
  - "crates/slicecache-core/tests/engine.rs"
  - "crates/slicecache-index-redb/Cargo.toml"
  - "crates/slicecache-index-redb/src/lib.rs"
  - "crates/slicecache-index-redb/tests/contract.rs"
  - "crates/slicecache-net-libp2p/src/discovery.rs"
  - "crates/slicecache-net-libp2p/src/node.rs"
  - "crates/slicecache-store-slicefs/Cargo.toml"
  - "crates/slicecache-store-slicefs/src/chunker.rs"
  - "crates/slicecache-store-slicefs/src/clock.rs"
  - "crates/slicecache-store-slicefs/src/folder.rs"
  - "crates/slicecache-store-slicefs/src/lib.rs"
  - "crates/slicecache-store-slicefs/tests/common/mod.rs"
  - "crates/slicecache-store-slicefs/tests/engine.rs"
  - "crates/slicecache-store-slicefs/tests/folder.rs"
  - "crates/slicecache-store-slicefs/tests/reopen.rs"
  - "crates/slicecache-store-slicefs/tests/store.rs"
  - "crates/slicecache/Cargo.toml"
  - "crates/slicecache/src/client.rs"
  - "crates/slicecache/src/config.rs"
  - "crates/slicecache/src/daemon.rs"
  - "crates/slicecache/src/http.rs"
  - "crates/slicecache/src/lib.rs"
  - "crates/slicecache/src/main.rs"
  - "crates/slicecache/tests/common/mod.rs"
  - "crates/slicecache/tests/config.rs"
  - "crates/slicecache/tests/daemon.rs"
  - "crates/slicecache/tests/damage.rs"
  - "crates/slicecache/tests/peers.rs"
  - "crates/slicecache/tests/stats.rs"
  - "scripts/check-architecture.sh"
covered_digest: "v4:sha256:3bf0166d243df1e1cc2cebc1845dad21df09a8bbc46d84903ba8858bb03a202a"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: passed
  previous_score: 5/5
  previous_verified: 2026-12-21T12:35:00Z
  previous_reason_for_recheck: "stale: branch bugfix/out-dir-in-binary (75299bf, efc5b82) changed README.md line 53 (Phase 03.3 OUT_DIR text)"
  earlier_recheck: "2026-12-21T12:35:00Z report (previous_score 27/27 of 2026-12-19) was stale after Phases 3, 03.1, 03.2, 03.3, 4 and 04.1 changed covered files"
  gaps_closed: []
  gaps_remaining: []
  regressions: []
---

# Phase 2: Local Cache Daemon Verification Report

**Phase Goal:** As a developer, I want to run a daemon that stores and returns entries durably on one machine, so that sccache and peers can rely on it.
**Verified:** 2026-12-21 19:41 UTC, commit `efc5b82`, branch `bugfix/out-dir-in-binary`, macOS (re-check). The full evidence below is from the run of 12:35 UTC on `22a6b38` (develop, branch `feature/reverify-early-phases`); "this run" in that text means the 12:35 UTC run
**Status:** passed
**Re-verification:** Yes, twice on 2026-12-21. The second (19:41 UTC) is the re-check below. For the first: the report of 2026-12-19 (`0157ff6`) was stale, because later phases changed 46 files of the daemon crates. This report checks the 5 roadmap criteria again on the current code. It does not carry over the old probes, the memory table or the release-binary flow; the evidence here is from this run.

**Re-check of 2026-12-21 19:41 UTC (branch `bugfix/out-dir-in-binary`, commit `efc5b82`).** The report below (12:35 UTC) became `stale` because the branch changed `README.md`. `git diff 0373129 HEAD --stat` shows that, of the 56 covered files, only `README.md` changed: one line is replaced by one line at `README.md:53` (the Phase 03.3 note on `env!("OUT_DIR")`), so no line moves and the README lines cited below (`:55`, `:115-122`) are the same. That line is not part of the daemon flow and no Phase 2 criterion rests on it. The branch also changed `crates/slicecache/src/sccache_main.rs`, `crates/slicecache/tests/sccache.rs` and the fork (`third_party/sccache` `f1a5e1e` to `7e10a2cf`); none of these is a Phase 2 file. On `efc5b82`, with `RUSTC_WRAPPER=` (empty): `cargo test --workspace --locked` exit 0, 281 passed, 0 failed, 1 ignored (`mdns_finds_the_peer`), 38 test binaries; the 2 tests more than before are the new Phase 03.3 tests. Every Phase 2 test cited below passed again in that run. `cargo clippy --workspace --all-targets --locked -- -D warnings` exit 0 (the 11 warnings are in the fork lib, all on lines older than the Phase 03.3 base `09009b2`). Format and `check-architecture.sh` were not run again: no Phase 2 code file changed. Result: 5/5, no gap.

**Goal format.** `user-story.validate` gives `valid: true`.

**What was run.** On `22a6b38`, with `RUSTC_WRAPPER=` (empty) so that the installed slicecache was not used:

- `cargo test --workspace --locked`: 279 passed, 0 failed, 1 ignored (`mdns_finds_the_peer`, needs multicast; Phase 4). The test that can be flaky under load (`a_build_gets_the_libraries_from_the_server_of_another_machine`) passed in the full run.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo fmt --all --check`: clean. `scripts/check-architecture.sh`: "architecture rules hold".

## User Flow Coverage

Each step of the README flow (`README.md:115-122`) maps to an integration test that runs the real `slicecache` binary on a temporary store. All passed in this run.

| Step | Expected | Evidence (test, this run) | Status |
|------|----------|---------------------------|--------|
| `slicecache daemon` with flags, env or TOML | starts, prints `ready` | `flag_wins_over_environment_over_file_over_default`, `the_default_store_is_in_the_cache_folder_of_the_user` (`tests/config.rs`) | ✓ |
| `put` then `get` | the same bytes | `put_then_get_is_byte_identical_over_the_socket` (`tests/daemon.rs`); it also asserts pack files in `store/chunks/pack` (`tests/daemon.rs:28-29`) | ✓ |
| `get` of an unknown key | miss | `an_unknown_key_is_a_miss` (core), miss counted in `stats_count_hits_misses_puts_and_bytes` | ✓ |
| `kill -9` after put, restart, `get` | the same bytes | `sigkill_after_put_then_restart_returns_the_same_bytes`, `every_acknowledged_put_survives_sigkill_during_puts` | ✓ |
| `stats`, `stats --json` | the same numbers in both forms | `the_text_has_the_same_numbers_as_the_json`, `stats_count_hits_misses_puts_and_bytes` | ✓ |
| Outcome: sccache and peers can rely on it | no acknowledged put lost, no wrong bytes, peers can read it | the SIGKILL tests above, `damage.rs` (3 tests), and `an_entry_comes_from_the_other_daemon_and_a_new_version_moves_only_what_changed` (`tests/peers.rs`, Phase 4 use of this daemon) | ✓ |

## Goal Achievement

### Observable Truths (roadmap success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Developer can start the daemon from flags, environment variables and a TOML file; one composition root builds it, with no globals or static state | ✓ VERIFIED | Flags with `env = "SLICECACHE_*"` in `crates/slicecache/src/config.rs:46-86`; `resolve()` at `config.rs:170`, TOML parse at `config.rs:240`. The composition root is `daemon::engine()` at `crates/slicecache/src/daemon.rs:86-138` (store, index, chunker, transport, peers, clock, eviction) and `serve()` at `daemon.rs:163` (front end). `flag_wins_over_environment_over_file_over_default`, `an_unknown_key_in_the_file_is_an_error` pass. `check-architecture.sh` passes (no `static`/`thread_local!` in any crate `src`); no `OnceLock`/`LazyLock`/`lazy_static`/`once_cell` in `crates/*/src`. The only process-wide item is the `tracing` subscriber set in `daemon::run` (`daemon.rs:50`), as before |
| 2 | An entry put under an opaque tool key comes back byte-identical, and its chunks are in a SliceFS store on disk, used as a library pinned to a git tag (no FUSE mount) | ✓ VERIFIED | `put_then_get_is_byte_identical_over_the_socket` passes and asserts pack files on disk (`tests/daemon.rs:28-29`). `chunk-store`, `storage`, `storage-engine` are git deps with `tag = "v2.7.0"` (`crates/slicecache-store-slicefs/Cargo.toml:10,15,16`); `Cargo.lock:491` pins commit `223f7a66`. No FUSE crate in `Cargo.lock`. The key is opaque bytes (`EntryKey`, `crates/slicecache-api/src/lib.rs:73`) |
| 3 | After a put returns success, the daemon can be killed and restarted, and a get for the same key still returns the same bytes | ✓ VERIFIED | `sigkill_after_put_then_restart_returns_the_same_bytes` and `every_acknowledged_put_survives_sigkill_during_puts` pass. Group commit: `a_put_is_not_acknowledged_before_its_sync_ends`, `puts_submitted_together_share_one_sync_and_one_index_commit`, `a_put_from_an_old_epoch_is_not_acknowledged` (`crates/slicecache-core/src/commit.rs`) pass |
| 4 | Every part the spike uses is a trait with an injected implementation and an in-memory one, and tests run on a virtual clock | ✓ VERIFIED | Traits in `crates/slicecache-api/src/lib.rs`. Implementations: `ChunkStore` real `slicecache-store-slicefs/src/lib.rs:224`, memory `slicecache-core/src/mem.rs:218`; `Chunker` `store-slicefs/src/chunker.rs:27`, `mem.rs:22`; `ActionCache` `slicecache-index-redb/src/lib.rs:119`, `mem.rs:529`; `Frontend` `crates/slicecache/src/http.rs:127`, `mem.rs:699`; `Clock` `slicecache-core/src/clock.rs:18`, `virtual_clock.rs:84`; `Transport` `slicecache-net-libp2p/src/node.rs:244` (Phase 4), `mem.rs:645`; `Discovery` `net-libp2p/src/discovery.rs:20` and `:130` (Phase 4), `mem.rs:596`. `PeerLookup` has one implementation, `AskAllPeers` (`slicecache-core/src/peers.rs:9`); it has no I/O and works over any `Transport`, so the same type serves the daemon and the in-memory tests. This is as planned (CORE-02: "the first version asks all connected peers"). Virtual clock: `the_group_wait_runs_on_the_injected_clock`, `maintenance_runs_on_the_injected_clock`, `the_lease_is_renewed_every_15_seconds_of_the_injected_clock`, `slicefs_reads_the_injected_clock`, `uptime_comes_from_the_injected_clock` pass. Contracts: `the_slicefs_store_follows_the_contract`, `the_in_memory_store_follows_the_contract`, `the_redb_index_follows_the_contract`, `the_in_memory_index_follows_the_contract` pass |
| 5 | `slicecache stats` prints hits, misses, and bytes served from the local store and from peers, in text and in JSON | ✓ VERIFIED | `Stats` command at `crates/slicecache/src/lib.rs:118-126`, text at `lib.rs:132-155`. `stats_count_hits_misses_puts_and_bytes`, `the_text_has_the_same_numbers_as_the_json`, `counters_start_at_zero_after_a_restart_and_the_store_totals_stay` pass. Bytes from peers is now a real counter (`crates/slicecache-core/src/engine.rs:183`), not the fixed 0 of 2026-12-19: `tests/peers.rs:68` asserts `bytes_served_peers == 20 MiB` between two daemons, and it passes |

**Score:** 5/5 truths verified (0 present, behavior-unverified)

### Plan truths checked again (supporting)

The full run had 0 failures (279 passed, 1 ignored: `mdns_finds_the_peer`), so every test in the suite passed. All test names that the report of 2026-12-19 cited for plan truths 6 to 27 still exist, except two that Phase 4 replaced (see "Changes by later phases"). Examples: `second_daemon_on_one_store_is_refused_and_the_first_keeps_working`, `socket_and_folders_are_private`, `a_client_that_disconnects_in_a_put_stores_nothing`, `a_failed_sync_fails_every_put_in_the_group_and_the_next_group_works`, `a_panic_in_the_index_does_not_stop_later_puts`, `a_damaged_chunk_late_in_an_entry_is_a_miss_and_removes_the_entry`, `an_io_error_is_a_miss_and_keeps_the_entry`, `put_memory_does_not_grow_with_the_entry`, `a_lost_lease_opens_the_store_again_and_service_goes_on`, `a_lasting_damage_opens_the_store_again_only_one_time`, `entries_cut_with_different_sizes_live_in_one_store`.

### Changes by later phases (on purpose, not gaps)

| What | Where now | Phase | Note |
|------|-----------|-------|------|
| `PeerLookup::peers_with` renamed to `candidates`; the engine asks it from the peer copy path | `crates/slicecache-core/src/fetch.rs:79` calls `self.parts.peers.candidates(key)`; `peers.rs:10` | 4 (`81ec3a6`) | The 02-02 key link "engine.rs -> peers.rs via `peers_with`" no longer matches its pattern (`verify.key-links` 3/4 for 02-02). The link itself is live, through `fetch.rs` |
| Tests `a_local_miss_asks_the_peers_and_a_hit_does_not` and `no_peers_means_no_transport_call` removed | replaced by `an_entry_of_a_peer_comes_back_and_is_then_here_too`, `a_damaged_entry_comes_again_from_a_peer`, `wrong_answers_are_not_stored_and_the_next_peer_is_tried` and others in `crates/slicecache-core/tests/engine.rs:778-984` | 4 (`81ec3a6`) | The new tests check that a local miss goes to peers, with real data |
| Bytes from peers: fixed 0 became a real counter | `engine.rs:183` | 4 | See truth 5 |
| Real `Transport` and `Discovery` (libp2p, fixed list, mDNS) are injected | `daemon.rs:100-111`, `daemon.rs:149-161` | 4 | Without `network` config the daemon still injects the empty `MemTransport` (`daemon.rs:110`) |
| Eviction policy (`LruLimit`) is injected | `daemon.rs:122-126` | 03.2 | Another trait-based part |
| CLI moved from `main.rs` to `lib.rs`; usual use is now the sccache server inside one process | `crates/slicecache/src/lib.rs:98-129`, `sccache_main.rs` | 3, 04.1 | The `daemon` command stays and is documented (`README.md:55`, `README.md:115`) |
| `Instant::now` in `crates/slicecache/src/late_cache.rs:37,171,184` | binary crate | 3 | The clippy bans do not hold in the binary (`clippy.toml` header); not Phase 2 code |

### Required Artifacts

`verify.artifacts`: 24 of 24 pass (02-01 8/8, 02-02 6/6, 02-03 6/6, 02-04 4/4).

### Key Link Verification

`verify.key-links`: 14 of 15 found. The one not found is the Phase 4 rename above; the live link is `fetch.rs:79 -> peers.rs:10`.

| From | To | Via | Status |
|------|----|-----|--------|
| `slicecache-core/src/engine.rs` (through `fetch.rs`) | `slicecache-core/src/peers.rs` | `PeerLookup::candidates` (was `peers_with`) | WIRED (renamed in Phase 4) |
| `slicecache/src/daemon.rs` | `slicecache-core/src/clock.rs` | `SystemClock` made and injected (`daemon.rs:164`) | WIRED |
| all other 13 plan links | | | WIRED (tool) |

### Data-Flow Trace (Level 4)

| Output | Source | Real data | Status |
|--------|--------|-----------|--------|
| body of a get | `SliceStore` reader | yes | ✓ FLOWING |
| hits, misses, puts, errors, local bytes | engine counters | yes | ✓ FLOWING |
| bytes from peers | `engine.rs:183` counter, set by a peer copy | yes (`tests/peers.rs:68`) | ✓ FLOWING |
| entries, entry bytes, bytes on disk | redb totals and store size | yes | ✓ FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Whole suite | `RUSTC_WRAPPER= cargo test --workspace --locked` | 279 passed, 0 failed, 1 ignored (12:35 UTC, `22a6b38`); 281 passed, 0 failed, 1 ignored (19:41 UTC, `efc5b82`) | ✓ PASS |
| Lints | `RUSTC_WRAPPER= cargo clippy --workspace --all-targets --locked -- -D warnings` | clean on both commits (exit 0) | ✓ PASS |
| Format | `cargo fmt --all --check` | clean | ✓ PASS |
| Architecture | `bash scripts/check-architecture.sh` | "architecture rules hold" | ✓ PASS |

### Probe Execution

Not applicable: the phase declares no `probe-*.sh`.

### Requirements Coverage

| Requirement | Source Plan | Status | Evidence |
|-------------|-------------|--------|----------|
| CORE-01 composition root, settings, no globals | 02-01, 02-04 | ✓ SATISFIED | truth 1 |
| CORE-02 parts are injected traits | 02-01, 02-02 | ✓ SATISFIED | truth 4 |
| CORE-03 SliceFS as a library with a pinned tag | 02-01, 02-03 | ✓ SATISFIED | truth 2 |
| CORE-04 index from an opaque key to the root object | 02-01 | ✓ SATISFIED | truth 2; `RedbIndex` `index-redb/src/lib.rs:119`; `the_redb_index_follows_the_contract` |
| CORE-05 a put survives a restart | 02-01, 02-02, 02-03 | ✓ SATISFIED | truth 3 |
| CORE-06 in-memory parts, virtual clock | 02-02, 02-03 | ✓ SATISFIED | truth 4 |
| CORE-07 stats in text and JSON | 02-04 | ✓ SATISFIED | truth 5 |

REQUIREMENTS.md maps only CORE-01 to CORE-07 to this phase (`.planning/REQUIREMENTS.md:146-152`); no orphaned requirement.

### Anti-Patterns Found

No `TBD`, `FIXME` or `XXX` in the covered files. No stub. Nothing blocks.

### Human Verification Required

None. The phase has only command-line output, and each README step maps to a passing integration test on the real binary.

### Not Tested in This Run

- Linux (CI covers it; not run here).
- The release-binary probes of 2026-12-19 (memory per entry size, 300 puts then `kill -9`, closed stderr, open-file limit). They were not repeated; the integration tests above cover the same truths.
- A real power loss or full disk.

### Gaps Summary

No gaps. The README change of `bugfix/out-dir-in-binary` is one line at `README.md:53`, outside the daemon flow; it breaks no criterion. One plan key link no longer matches its text pattern, because Phase 4 renamed `peers_with` to `candidates` on purpose; the link is live.

---

_Verified: 2026-12-21 (re-checked 19:41:53 UTC on `efc5b82`)_
_Verifier: Claude (gsd-verifier)_
