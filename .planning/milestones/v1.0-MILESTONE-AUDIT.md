---
milestone: v1
audited: 2026-12-21
status: tech_debt
scores:
  requirements: 32/38 satisfied, 6 partial, 0 unsatisfied (SHARE-04 dropped by D-09, not counted)
  phases: 11/11 passed
  integration: no blocker; 5 warnings
  flows: 6/6 wired
gaps:
  requirements: []
  integration: []
  flows: []
partial:
  - id: SCC-06
    phase: "03.1"
    evidence: "4 tests in crates/slicecache/tests/sccache.rs"
    missing: "Programs are cached on macOS only (the test is cfg-gated)"
  - id: OPS-05
    phase: "04.1"
    evidence: "tests/setup.rs: on, off, share, join, refusal"
    missing: "The install URL (releases/latest) works only from release 0.2.0; install.sh tested locally only"
  - id: NET-02
    phase: "4"
    evidence: "Phase 5 runs on two virtual machines found each other by mDNS"
    missing: "mdns_finds_the_peer is #[ignore] (needs multicast), so CI does not run it"
  - id: NET-06
    phase: "4"
    evidence: "FIND_WAIT 1 s per peer (fetch.rs:16); batches in copy"
    missing: "COPY_WAIT 30 s (fetch.rs:20) is one deadline for the whole get, not one per peer"
  - id: SPIKE-01
    phase: "5"
    evidence: "runs.jsonl: a-fill, then 9 builds on B, all exit 0"
    missing: "Two virtual machines on a virtual network, not two machines on one LAN (owner's choice)"
  - id: SPIKE-04
    phase: "5"
    evidence: "05 VERIFICATION row 4 records the controls"
    missing: "No cold page cache and no wired LAN vs Wi-Fi run (virtual network, owner's choice)"
tech_debt:
  - phase: 01-aged-cache-dedup-measurement
    items:
      - "Review items IN-01 to IN-05 open by design"
  - phase: 02-local-cache-daemon
    items:
      - "mdns_finds_the_peer ignored; release-binary probes not repeated"
  - phase: 03.1-cache-test-programs
    items:
      - "Programs cached on macOS only"
      - "Limit 'no hits between folders' is stale: 03.3 added test_programs_come_from_slicecache_in_another_folder"
  - phase: 03.2-size-limit
    items:
      - "Near the limit, new entries are not stored; space returns slowly"
      - "LRU tests run on the in-memory store; real-store evidence is a manual measurement"
  - phase: 03.3-share-across-folders
    items:
      - "A value computed from OUT_DIR at compile time is not found"
      - "A proc macro that reads its folder with std::env::var is not covered"
      - "Relative -L or .. link paths can miss; outputs keep absolute paths"
  - phase: 04-libp2p-peer-exchange
    items:
      - "Review fixes W4, W5, I1 have no test; at most 256 announced peers (W4); W5 may delay a stop"
      - "NET-06: copy deadline is per get, not per peer"
      - "NET-07: the hash check on received chunks is tested on the in-memory store only"
  - phase: 04.1-simple-setup
    items:
      - "Install URL live only from release 0.2.0"
  - phase: 05-two-machine-lan-spike
    items:
      - "Virtual machines and network; no cold page cache"
  - phase: cross-phase
    items:
      - "W-1: setup stops the server; machine A serves peers only after its next build starts a server"
      - "W-2: the sccache integration tests set RUSTC_WRAPPER themselves; only tests/setup.rs covers the installed path"
      - "W-3: TrustPolicy and Backend are named as parts in CLAUDE.md but do not exist (v2 work)"
      - "W-4: Chunkers.by_namespace is always empty in production"
      - "SCC-03: a hanging put can hold a build up to PUT_LIMIT (60 s) before it is a miss"
nyquist:
  compliant_phases: ["04"]
  partial_phases: []
  not_validated_phases: ["01", "02"]
  missing_phases: ["01.1", "02.1", "03", "03.1", "03.2", "03.3", "04.1", "05"]
  overall: partial
---

# Milestone 1 (v1) audit

Milestone 1 is a measurement spike: measure the dedup of an aged sccache cache, then build enough of slicecache to repeat the question on real builds on one machine and on two. All 11 phases are verified, and no requirement is unsatisfied. Six requirements are met only in part, and each of those limits was recorded and accepted in its phase. So the status is `tech_debt`, not `gaps_found`.

## How requirements were checked

Three sources for each ID: the phase VERIFICATION.md, the SUMMARY.md, and the traceability table of REQUIREMENTS.md.

- 21 IDs are named in a passing VERIFICATION.md (phases 1, 01.1, 2, 02.1, 03 for SCC-05, and 03.3).
- 18 IDs are not named in any VERIFICATION.md, because phases 3, 03.1, 03.2, 4, 04.1 and 5 verified the roadmap success criteria, not IDs. The integration check mapped each of them to its criterion and to code and tests (table below).
- Most SUMMARY.md files after phase 02.1 have no `requirements-completed` frontmatter. This is a bookkeeping gap, not a code gap.

## Requirements

| ID | Phase | Status | Evidence |
|---|---|---|---|
| MEAS-01…04 | 1 | Satisfied | 01-VERIFICATION 12/12 |
| MEAS-05, 06 | 01.1 | Satisfied | 01.1-VERIFICATION 3/3 |
| CORE-01…07 | 2 | Satisfied | 02-VERIFICATION 5/5 |
| DISK-01…03 | 02.1 | Satisfied | 02.1-VERIFICATION 4/4 |
| SCC-01 | 3 | Satisfied | `sccache_main.rs` storage(); `SccacheStorage`; `a_second_clean_build_gets_the_libraries_from_slicecache` |
| SCC-02 | 3 | Satisfied | `plain_entries()` is true; PLAIN namespace for put and get |
| SCC-03 | 3 | Satisfied | `a_killed_server_does_not_stop_a_build`, `a_store_that_cannot_open_does_not_stop_a_build`, `wrong_settings_do_not_stop_a_build` |
| SCC-04 | 3 | Satisfied | 1,246 MB of entries in 321 MB of disk (03-VERIFICATION row 3) |
| SCC-05 | 3 | Satisfied | SliceFS: 334 of 334 hits warm and in another folder (03-VERIFICATION, 2026-12-21) |
| SCC-06 | 03.1 | Partial | 4 tests; macOS only |
| SHARE-01…03 | 03.3 | Satisfied | 03.3-VERIFICATION 8/8 |
| SHARE-04 | 03.3 | Dropped | Decision D-09 |
| EVICT-01 | 03.2 | Satisfied | `LruLimit`; `far_from_the_limit_nothing_is_collected`, `a_build_that_is_larger_than_the_limit_keeps_its_first_entries`; 03.2 real-store runs |
| EVICT-02 | 03.2 | Satisfied | `only_the_data_that_no_live_blob_needs_is_freed`, `a_missing_chunk_late_in_an_entry_is_a_miss_and_removes_the_entry` |
| OPS-05 | 04.1 | Partial | `tests/setup.rs`; install URL live only from release 0.2.0 |
| NET-01 | 4 | Satisfied | `tcp_is_used_when_quic_does_not_answer`, `peers_exchange_over_quic_and_over_tcp_in_both_directions`, `a_peer_that_restarts_is_connected_again_and_has_the_same_id` |
| NET-02 | 4 | Partial | mDNS shown on two virtual machines in phase 5; the test is ignored in CI |
| NET-05 | 4 | Satisfied | `FixedList` and `Mdns` are separate `Discovery` impls, each switched by config |
| NET-06 | 4 | Partial | 1 s per peer to answer; the copy has one 30 s deadline per get |
| NET-07 | 4 | Satisfied | `push_chunk` hashes each chunk; `wrong_answers_are_not_stored_and_the_next_peer_is_tried` |
| NET-08 | 4 | Satisfied | `FixedList(network.peers)`; `tests/peers.rs` |
| SPIKE-01 | 5 | Partial | Two virtual machines, not two machines on one LAN (owner's choice) |
| SPIKE-02 | 5 | Satisfied | 243 MB moved against 1,417 MB raw |
| SPIKE-03 | 5 | Satisfied | Time table in 05-01-SUMMARY.md |
| SPIKE-04 | 5 | Partial | Controls recorded; no cold page cache, no LAN vs Wi-Fi run |

## Integration

The main chain is wired end to end: the sccache fork gets `SccacheStorage` from the composition root, which opens one engine (SliceFS store, redb index, FastCDC chunker, peer lookup, LRU eviction, transport). On a local miss the engine asks its peers, copies only the chunks it lacks, and checks each one by its hash. `setup` installs both programs and the cargo switch. Sharing across folders (including the `OUT_DIR` check) and cached programs are active on the installed path. The fork is pinned at `1cdfeecb`.

Warnings (no blocker): W-1 to W-4 in the frontmatter, and the 60 s put limit of SCC-03.

## End-to-end flows

| Flow | Status | Tests |
|---|---|---|
| Cold build, put, warm hit | Wired | `a_second_clean_build_gets_the_libraries_from_slicecache`; SliceFS 334/334 |
| Another clone or folder hits | Wired | `a_build_in_another_folder_gets_the_libraries_from_slicecache`, `another_folder_never_runs_the_code_of_the_first` |
| Machine B gets entries from A | Wired (W-1) | `an_entry_comes_from_the_other_daemon_and_a_new_version_moves_only_what_changed`, `a_build_gets_the_libraries_from_the_server_of_another_machine` |
| A failure or timeout is a miss | Wired | `a_killed_server_does_not_stop_a_build`, `a_copy_that_takes_too_long_is_a_miss_and_gives_its_space_back` |
| Size limit evicts, GC collects | Wired | `a_build_that_is_larger_than_the_limit_keeps_its_first_entries`, `only_the_data_that_no_live_blob_needs_is_freed` |
| Setup on, off, share, join | Wired (W-5) | `one_command_gives_all_projects_one_cache_and_one_command_stops_it`, `share_makes_one_private_key_and_join_takes_it` |

## Nyquist coverage

Only phase 4 has a compliant VALIDATION.md. Phases 1 and 2 have drafts, and 8 phases have none. `/gsd-validate-phase <N>` would fill these in; it is a coverage note, not a blocker.

Code markers: no `TODO`, `FIXME`, `todo!` or `unimplemented!` in `crates/`.
