---
status: resolved
trigger: "Two-machine re-check at a9a449f (14-08-SUMMARY, step 5b): after `sccache --stop-server` on a and a fast restart and build on a, b builds at once and gets 1 of 14 hits; peer timeouts 5 to 9 (1 s find deadline each), then the breaker skips a. b logs no 'not connected' line for this stop. If b waits 20 s, hits come back (13/14)."
created: 2026-12-30T18:10:00Z
updated: 2026-12-31T02:45:00Z
---

## Current Focus

bug_class: Bohrbug (deterministic once the old connection is dead and a new one is open; the trigger is a restart faster than the QUIC idle time). The follow-ups: the clean stop (Bohrbug on Linux, a race on macOS) and the QUIC close as an I/O error (Bohrbug)
hypothesis: "confirmed - see reasoning_checkpoint and Resolution (three causes, three fixes)"
test: "red-green tests in crates/slicecache-net-libp2p/tests/node.rs, crates/slicecache/tests/peers.rs and crates/slicecache/tests/sccache.rs; then the stop check and step 5b on slicecache-a/b"
expecting: "a clean stop of a costs b no find timeout; step 5b gives 13 of 14; the bye lines show on both machines"
next_action: "none: the hello rule was confirmed by the coordinator; the two follow-up bugs are fixed, tested and checked on the machines"

reasoning_checkpoint:
  hypothesis: "After a restart of a with no close, b has two connections to a: the dead one of the old process and the new one. libp2p request-response sends request n on connection (n mod count), so every second request of b goes on the dead connection and waits until the find deadline (1 s). Three such faults in a row open the breaker. b sees the dead QUIC connection only after the QUIC idle time (10 s) or the ping (15 s + 10 s)."
  confirming_evidence:
    - "libp2p-request-response 0.30.0 try_send_request: connections[request_id % len]"
    - "red tests, both directions: b has 2 connections after the restart and find 0 times out after 1 s"
    - "quinn-proto 0.11.19: the new endpoint drops packets of the old connection ids (random CID generator key), so no stateless reset closes the old connection"
    - "the sccache server drops its runtime at the end and never stops the engine: no CONNECTION_CLOSE is sent at a clean stop; b's log has no 'not connected' line for the stop in 5b"
    - "machine logs: 5b old a-2 connected 17:36:56, stopped 17:37:09, a-3 connected 17:37:09, b breaker 17:37:14"
  falsification_test: "with the fix, the red tests must pass with no change, and a second connection of a live peer must close nothing; on the machines step 5b must give 13/14 with no new peer timeouts and b's log must show the close line at a's restart. A timeout or a missing close line disproves it"
  fix_rationale: "Only a process that does not have this machine as a member says hello (node.rs sends Hello only in ConnectionEstablished when !member): a process that started again, or one that forgot this machine after it lost all its connections to it (forget runs only with no connection). So the connections of that peer that opened more than DIAL_RACE (2 s) before the connection of the hello are of no use to it, and this machine closes them, locally, at once. A live peer that opens one more connection (dial_any of an address it never dialed) says no hello, so no connection that it uses closes. The 2 s window keeps two connections that a new process opens at the same moment (a fixed list and mDNS)."
  blind_spots: "(1) If b dialed the old a and the new a does not dial b, no new connection opens and no hello comes; b's rounds do not dial a (known and is_connected), so the dead connection stays until the 10 s QUIC idle time. (2) A restart less than 2 s after the old connection opened keeps the old one until the idle time. (3) A stop with no restart still costs finds until the idle time or the breaker; a close of the connections at a clean stop would help only there (a clean stop still sends no close). (4) Observation, not fixed: when the other end closes a live connection, a request on it fails with OutboundFailure::Io ('connection lost'), not ConnectionClosed, so the one resend does not run; and a resend at that moment can go to the same dying connection, because request-response removes it only at ConnectionClosed."
  candidate_causes:
    - "code: request-response spreads requests over all connections of a peer, and the node keeps a dead connection next to a new one"
    - "code: the sccache server ends with no close of the network (the runtime drop)"
    - "config/library: QUIC idle time 10 s, ping 15 s + 10 s; the CID generator key is random per process, so no stateless reset"
    - "environment: a restart faster than the idle time (the stop takes 0.05 to 0.24 s)"
  and_gate: "yes: the failure needs a dead connection that b cannot see (no close at stop AND no stateless reset AND idle time not over) AND a new connection next to it AND round-robin choice of the connection. Removing the dead connection when the new one opens breaks the chain in all cases where the restarted peer dials again"

## Symptoms

expected: "a peer that restarts is used again at once (its new connection is used, or the old dead one is dropped quickly); a find on a dead connection does not cost repeated 1 s timeouts"
actual: "after a clean stop and fast restart of a, b gets 1 of 14 hits (timeouts 5 to 9, then breaker skips); after 20 s wait 13/14"
errors: "none; counters `peer timeouts` and `peers skipped by breaker` grow"
reproduction: "slicecache-a/b, step 5b of 14-08: stop on a, build N on a, b builds N at once"
started: "seen at a9a449f re-check; the code path exists since phase 4 (two connections of one peer are allowed, MAX_CONNECTIONS_OF_A_PEER = 4)"

## Eliminated

- hypothesis: "fix rule 1 (commit 821563f, not pushed): when any new connection of a peer opens, close its connections that are older than 2 s, on both ends, because a machine dials a peer only when it has no connection to it"
  evidence: "the premise is false: dial_any dials an address that the machine never dialed, also while it is connected to that peer (two machines that list each other; a server that starts at a build gets a dial back up to one ROUND later). Test a_find_on_a_live_connection_... (later a_second_connection_of_a_live_peer_closes_nothing): b dialed a, a find of b waits on a, then a dials b; both ends closed the first, live connection, and the find failed after 36 ms with 'a request to a peer failed: IO error on outbound stream: connection lost' (OutboundFailure::Io, so no resend; calls stayed 1). Step 5b passed with rule 1 too (23:32 and 23:33 UTC, N=1502 and 1503), but rule 1 makes a find fail in normal use"
  timestamp: 2026-12-30T23:55:00Z
- hypothesis: "b, as the QUIC client of the old connection, gets a stateless reset from the new a (same key, same reset key) and closes the old connection on its first packet"
  evidence: "quinn-proto drops a short packet whose connection id its own generator did not make (random key per process) before it sends a reset; the red test with b as the dialer of the old connection failed the same way"
  timestamp: 2026-12-30T18:35:00Z

- hypothesis: "the stop of the network at the drop of the late cache (at_end of LateCache, 4ecb3b4) runs while the runtime of the sccache server is whole"
  evidence: "on slicecache-a the old server logged 'ok, fully shutting down now' and no 'the network stops' line, and b no 'stops' line (N=1602, and one stop with no compile). A probe on the Mac: at_end ran on a tokio worker, the node logged 'the network stops: 1 peers are told', and 1 ms later node.stop() gave Err(RecvError): the runtime had dropped the node task. The writer task of the direct entries (slicecache-sccache, write_direct_entries) keeps a clone of the cache until the storage drops its sender, so the last drop of the cache comes after the last service has dropped its `info`; the server then ends its wait and drops its runtime. The Mac test had passed once by chance and then failed 2 of 2"
  timestamp: 2026-12-31T01:50:00Z

## Evidence

- timestamp: 2026-12-30T18:00:00Z
  checked: "libp2p-request-response 0.30.0 src/lib.rs try_send_request"
  found: "the connection is `connections[request_id % connections.len()]`; connections are in order of establishment"
  implication: "with one dead and one live connection to a peer, every second request goes to the dead one"
- timestamp: 2026-12-30T18:00:00Z
  checked: "libp2p-quic 0.14.0 config.rs"
  found: "max_idle_timeout 10 s, keep_alive_interval 5 s; stateless reset key derived from the keypair (same in the new process)"
  implication: "b finds the dead connection only after 10 s or more of no packets, or by the 15 s ping (+10 s timeout); a stateless reset of the new process can be checked by b only when b was the QUIC client (a client gets no reset token for the server-side handshake CID per RFC 9000; a client sends none)"
- timestamp: 2026-12-30T18:00:00Z
  checked: "sccache server end (third_party/sccache server.rs run, Engine::drop comment)"
  found: "the server returns from `run` and drops its runtime; it never stops the engine; the Node is dropped with the runtime, so no task is polled after that"
  implication: "a clean stop sends no QUIC CONNECTION_CLOSE: b sees nothing, as with a crash"
- timestamp: 2026-12-30T18:00:00Z
  checked: "node.rs ConnectionClosed handler"
  found: "'not connected' is logged only when num_established reaches 0"
  implication: "when the new a connects before the old connection times out, b never logs it: matches the symptom"

- timestamp: 2026-12-30T18:25:00Z
  checked: "machine logs of the re-check (a: /tmp/a-sccache-{1..5}.log, b: /tmp/b-sccache-1.log)"
  found: "5a: b logged 'not connected' at 17:36:54, 2 s before the new a started (17:36:56); 5b: old a-2 connected 17:36:56 and stopped 17:37:09, a-3 connected 17:37:09, b has no 'not connected' line, b's breaker skip 17:37:14; the same for a-4 (17:38:28, skip 17:38:33)"
  implication: "a dead QUIC connection where b is the listener cannot be seen at once, so the 5a connection was very probably TCP (the kernel closes TCP at a kill -9). The 5b stop sent no close (else b would log 'not connected' before a-3 connected)"
- timestamp: 2026-12-30T18:30:00Z
  checked: "quinn-proto 0.11.19 endpoint.rs handle() and cid_generator.rs"
  found: "a short packet for an unknown connection gets a stateless reset only when local_cid_generator.validate(dst_cid) passes; HashedConnectionIdGenerator has a random key per endpoint, so the new process drops the packets of the old connection ('dropping packet with invalid CID')"
  implication: "the deterministic reset key of libp2p-quic does not help: in neither direction does the new process reset the old connection. b sees it dead only after the 10 s QUIC idle time or the ping"
- timestamp: 2026-12-30T18:35:00Z
  checked: "red tests (tests/node.rs): old a in its own current-thread runtime and thread, ended by dropping the runtime (no task runs again, as at a process end); new a with the same key and port dials b; b on a virtual clock, old connection aged 60 s"
  found: "both directions (a dialed b; b dialed a): 'connections of b after the restart: 2', and find 0 of b times out after 1 s"
  implication: "reproduced in process: b keeps the dead connection next to the new one and sends requests on it"
- timestamp: 2026-12-30T23:20:00Z
  checked: "fix rule 1 (821563f, not pushed, see Eliminated): libp2p crate tests; mutant with the 2 s window removed"
  found: "both restart tests green; all 20 tests of tests/node.rs green; the mutant fails connections_of_a_dial_at_the_same_moment_both_stay (b and a never reach 2 connections)"
  implication: "rule 1 removes the dead connection (its flaw shows only with a second connection of a live peer, see Eliminated)"
- timestamp: 2026-12-30T23:33:30Z
  checked: "slicecache-a/b, release build of rule 1 (821563f, same bytes on both), step 5b with N=1502 and 1503"
  found: "b 13 of 14 hits both times (1.21 s, 1.30 s); peer timeouts 0 to 0; skips 0 to 0; b's log has the close line at each restart of a (23:32:12 two lines, 23:33:17 one line) and no 'not connected' line"
  implication: "the old connections were QUIC and dead (no close seen), and rule 1 closed them when the new a connected"
- timestamp: 2026-12-31T00:05:00Z
  checked: "fix rule 2 (50b7fe0): close the older connections at a hello, on the end that gets the hello; crate tests and three mutants"
  found: "all 21 tests of tests/node.rs green, also a_second_connection_of_a_live_peer_closes_nothing (2 connections stay on both ends, the held find gets its answer, calls 1). Mutants: the trigger of rule 1 (close at each new connection) fails that test; no close at a hello fails both restart tests; no 2 s window fails connections_of_a_dial_at_the_same_moment_both_stay"
  implication: "rule 2 removes the dead connection of a restarted peer and closes no connection that a live peer uses"
- timestamp: 2026-12-31T00:10:31Z
  checked: "slicecache-a/b, release build of 50b7fe0 (same bytes on both), step 5b with N=1512 and 1513"
  found: "b 13 of 14 hits both times (1.18 s, 1.06 s); peer timeouts 0 to 0; skips 0 to 0; b's log: at 00:10:10 two lines and at 00:10:25 one line 'an older connection to the peer ... closes: the peer said hello on a new one'; no 'not connected' line"
  implication: "the old connections were dead QUIC connections (no close seen), and the hello of the new a closed them before b's build"

- timestamp: 2026-12-31T01:00:00Z
  checked: "follow-up bug 2: a test where the other end closes a live connection while a find waits there (tests/node.rs, QUIC and TCP)"
  found: "QUIC: red 6 of 6 ('the find comes again: Elapsed'): the request fails with OutboundFailure::Io 'connection lost', which was not sent again. TCP: green 6 of 6 (the close comes as ConnectionClosed). libp2p-request-response 0.30.0 removes a connection only at ConnectionClosed, so a resend at once could pick the same dying connection"
  implication: "an I/O error that is not a protocol refusal must be sent again too, and the resend must wait for the close event of its connection (or 100 ms when the connection stays open)"
- timestamp: 2026-12-31T01:10:00Z
  checked: "follow-up bug 1: tests of a peer that stops (tests/node.rs), of a daemon that stops (tests/peers.rs) and of a sccache server that stops (tests/sccache.rs)"
  found: "before the fix: find 0 of b gave Err(Elapsed); the daemon test gave 3 peer timeouts and 17 skips; the sccache test saw 'peers 0' only after 14.6 s"
  implication: "a clean stop sent no close and no word to the peers"
- timestamp: 2026-12-31T01:43:00Z
  checked: "slicecache-a/b at 4ecb3b4 (same bytes): baseline N=1601 and step 5b N=1602"
  found: "b 13 of 14 both times and 0 timeouts, but through the hello rule only: a's old log has no 'the network stops' line and b's log no 'stops' line"
  implication: "the bye of the sccache server did not go out on Linux (see Eliminated)"
- timestamp: 2026-12-31T01:54:00Z
  checked: "the end hook moved to Drop of SccacheStorage, with probes and SCCACHE_LOG=info (Mac test)"
  found: "at_end at .154, 'the network stops: 1 peers are told' at .155, the other server 'stops: it is not asked any more' at .157, stop Ok at .159, sccache 'ok, fully shutting down now' at .170"
  implication: "SccacheService declares storage before info, so the last service drops the storage (and runs the hook) before the server can end its wait; the runtime is whole meanwhile"
- timestamp: 2026-12-31T02:20:00Z
  checked: "3cadc53: the stop test and a new idle-end test, 20 runs at a host load of 70 to 96; mutants"
  found: "20 of 20 green. No stop call: both red; the hook back on the late cache: the stop test red 5 of 5. A first form of the idle test failed 3 of 12 because its 3 s idle time ended before the stats saw the two servers connected (the bye itself came in 2 to 3 ms); the other server now starts first and the idle time is 6 s"
  implication: "the sccache stop and idle paths send the bye every time"
- timestamp: 2026-12-31T02:26:30Z
  checked: "slicecache-a/b at 3cadc53 (same bytes): baseline N=1611; stop a with no restart and build N=1612 on b at once; step 5b N=1613 and 1614"
  found: "baseline 13 of 14 in 1.27 s. After the stop (0.072 s) b had connected 0 and built locally in 4.78 s (14 misses; a's local build 5.62 s), peer timeouts 0 to 0, skips 0 to 0; a logged 'the network stops: 1 peers are told' and b 'the peer ... stops: it is not asked any more' in the same second. Step 5b: 13 of 14 in 1.12 s and 1.06 s, timeouts 0, skips 0, the bye lines on both sides at each stop, no 'older connection' line"
  implication: "both follow-up bugs are fixed on real machines"

## Resolution

root_cause: "Three causes. (1) After a peer restarts with no close, the other machine keeps the dead QUIC connection of the old process next to the new one (QUIC sees it dead only after the 10 s idle time, and the new process cannot send a stateless reset); libp2p request-response sends request n on connection (n mod count), so every second find waited for its 1 s deadline and the breaker opened. (2) A clean stop sent no close and no word to the peers: libp2p-quic's close returns before its packet goes out, and the sccache server drops its runtime; the first stop hook (4ecb3b4) ran at the drop of the late cache, which the writer task of the direct entries keeps until after the server has begun to drop its runtime, so the node task was dropped during the bye. (3) When the other end closes a live QUIC connection, a request on it fails with OutboundFailure::Io 'connection lost', not ConnectionClosed, so the one resend did not run"
fix: "(1) 50b7fe0: a hello (sent only by a process that does not have this machine as a member) closes the connections of that peer that opened more than 2 s before the connection of the hello. (2) 4ecb3b4: Node::stop sends a bye (a hello with one more byte) to each connected member, waits at most 200 ms, closes all connections and answers at the last close event; a peer that gets a bye forgets the sender; the daemon awaits stop_network (at most 500 ms) before the engine stop. 3cadc53: the sccache end hook runs at the drop of the sccache storage, which the last service drops before the count that the server waits for, so the runtime is whole until the stop ends; an empty stop result logs a warning. (3) 4ecb3b4: an I/O error that is not a protocol refusal is sent again one time, as a close is; while its connection is still open, the resend waits for the close event of that connection or 100 ms"
verification:
  target_test: { result: pass, tests: "restart: a_peer_that_restarts_with_no_close_is_asked_on_its_new_connection, a_peer_that_restarts_with_no_close_after_b_dialed_it_is_asked_at_once; stop: a_peer_that_stops_costs_no_find_timeout, a_peer_that_stops_while_a_find_waits_there_ends_the_find_at_once, a_daemon_that_stops_costs_its_peer_no_find_timeout, a_server_that_stops_is_no_peer_of_the_other_server_at_once, a_server_that_ends_when_idle_is_no_peer_of_the_other_server_at_once; resend: a_find_whose_quic_connection_the_other_end_closes_gets_its_answer, a_find_whose_tcp_connection_the_other_end_closes_gets_its_answer, a_request_with_no_room_on_an_open_connection_is_sent_again_after_a_short_wait" }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; manual mutants instead", mutant_killed: "hello rule: no close at a hello, close at each new connection, no 2 s window; stop and resend: no resend of an I/O error, no wait for the close event, no 100 ms timer, a refused message sent again, no bye, no forget, no close, no refusal while stopping, no check of the close count; sccache end: no stop call (both sccache tests red), the hook back on the late cache (stop test red 5 of 5)" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: "yes: LateCache::at_end and its Drop were removed because the hook moved to SccacheStorage (cause 2)", note: "the rest of the diffs add code" }
  adjacent_tests: { result: pass, note: "cargo test --workspace --locked, clippy --workspace --all-targets --no-deps -D warnings, fmt --check, check-architecture.sh at 3cadc53; the sccache stop tests 20 of 20 at a host load of 70 to 96" }
  revert_and_reconfirm: { result: pass, note: "each target test was red before its fix (QUIC close test 6 of 6; stop tests Elapsed, 3 timeouts, 14.6 s; the sccache stop test 5 of 5 with the hook on the late cache) and green with it" }
  machines: "slicecache-a/b: step 5b at 50b7fe0 (13 of 14 twice); at 3cadc53 the stop of a with no restart cost b no peer timeout (b built locally, connected 0, 4.78 s) and step 5b gave 13 of 14 twice, with the bye lines on both machines"
  oracle_type: specified
  guardrail_verdict: accepted
files_changed:
  - crates/slicecache-net-libp2p/src/node.rs
  - crates/slicecache-net-libp2p/src/wire.rs
  - crates/slicecache-net-libp2p/tests/node.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache-sccache/src/lib.rs
  - crates/slicecache/tests/peers.rs
  - crates/slicecache/tests/sccache.rs
