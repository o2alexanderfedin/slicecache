---
status: awaiting_human_verify
trigger: "cargo test --workspace --locked failed once in crates/slicecache/tests/peers.rs a_lazy_put_goes_to_the_peers_before_its_sync: daemon a showed peers: 0 after 61 s with zero bytes sent and received. It passed 16 times after that. Logs were not kept then (c92b8c5 keeps them now). Unproven hypothesis: free_port() probes 127.0.0.1 and gives the port back; the daemon binds 0.0.0.0 later, and another process can take the port in the gap; then the daemon logs 'this machine shares nothing with others'."
created: 2026-12-30T09:37:00Z
updated: 2026-12-30T11:40:00Z
---

## Current Focus

bug_class: "Bohrbug with a concurrency trigger (a child process that starts during a port probe keeps a copy of the probe socket)"
hypothesis: "confirmed - two causes of the signature; see reasoning_checkpoint"
test: "done: regression test red/green, forced cross-process collision red/green, full workspace tests, clippy, fmt"
expecting: "the owner confirms that the peers tests no longer wait 60 s for a peer"
next_action: "owner: confirm in normal work; then archive the session. Open, not in this session: cpp_faults a_paused_peer_holds_a_compile_for_a_short_time and sccache a_server_waits_for_the_store_of_one_that_ends under load (see verification, signal 4)"

reasoning_checkpoint:
  hypothesis: "free_port() bound TCP+UDP 127.0.0.1:p to probe it; a process that another test thread started during the probe kept a copy of the UDP socket (until exec, or for its life when FD_CLOEXEC was not set yet); the daemon that got p failed its QUIC bind on 0.0.0.0:p with EADDRINUSE and ran with no network, so peers stayed 0 with no traffic. Second path: two test processes at the same time with overlapping pid*1009 windows give the same p to two daemons"
  confirming_evidence:
    - "fdleak: 0 failures with no spawner threads, 297/39953 with spawners; lsof names the 'sleep' child that holds UDP 127.0.0.1:p after 500 ms"
    - "held.py: a held UDP port gives exactly peers 0, bytes_sent 0, bytes_received 0 and the WARN 'shares nothing ... AddrInUse'"
    - "regression test in peers.rs with the old probe: red in every run; with no spawner threads green; with the new probe green"
    - "collide.sh: two peers copies with overlapping windows: 3/3 rounds red without the port lock, with the same signature; 3/3 green with it"
  falsification_test: "if the probe that binds nothing still shows held ports while threads spawn, the copy does not come from the probe socket"
  fix_rationale: "a probe whose sockets are on system-given ports cannot leave a copy that holds p, whatever child gets it; a lock file per port keeps two concurrent test processes from giving p to two daemons"
  blind_spots: "the original failure log is gone, so which of the two holders hit that run is not observed; a non-test process that binds UDP p on a specific LAN address in the gap is not covered; the ICMP-based UDP probe is checked on macOS only (on Linux a rate limit would only skip ports)"
  candidate_causes:
    - "code (test harness): the probe binds the port it gives out (confirmed)"
    - "environment: a concurrent test process with an overlapping pid*1009 window (confirmed by a forced collision; covered by the lock)"
    - "code (daemon): dial timing, idle close, dormant logic, WR-05 count (eliminated: zero traffic needs a dead node)"
  and_gate: "no - either holder alone makes the bind fail; the two fixes are for two OR causes"

## Symptoms

expected: both daemons of the pair count 1 peer within seconds
actual: daemon a showed peers 0 for 61 s; bytes_sent and bytes_received 0 (no group proof either way)
errors: wait_for_peers assertion after 60 s
reproduction: once in a full cargo test --workspace --locked run; not again in 16 runs
started: seen on feature/phase-14-peer-fetch-path

## Eliminated

- hypothesis: "only a concurrent test process (another worktree or agent) can take the port"
  evidence: "a probe of the same process leaks its socket into a child that another test thread starts (Evidence 09:50, 09:52); inside one cargo test run the test binaries run one after the other"
  timestamp: 2026-12-30T09:55:00Z
  note: "a concurrent test process stays a second cause (OR, not AND): pid*1009 windows overlap with p ~ 0.2 % per pair of live runs"

- hypothesis: "dial timing, idle close/LRU, dormant/dial-on-demand logic or WR-05 'connected' make peers 0"
  evidence: "zero bytes_sent on a means a never had an established connection to a non-member (each one gets a Hello at once); with both nodes alive, b dials a at its first round and a listens before 'ready'. Only a node that is not running (one of the two) gives 0 traffic for 60 s. held.py gives this exact signature"
  timestamp: 2026-12-30T09:55:00Z

## Evidence

- timestamp: 2026-12-30T09:38:00Z
  checked: libp2p-tcp 0.45.0 do_listen and libp2p-quic 0.14.0 create_socket (cargo registry source)
  found: "the TCP listen socket has SO_REUSEADDR and SO_REUSEPORT; the QUIC UDP socket has no reuse option. Node::start listens QUIC first, then TCP, and returns Err on a failed bind; daemon.rs then logs 'this machine shares nothing with others' and uses MemTransport (peers 0, traffic 0)"
  implication: "a port that another socket holds for UDP makes the daemon run with no network and no error to the test"

- timestamp: 2026-12-30T09:39:00Z
  checked: macOS bind rules with a Python probe (scripts/bindsem.py)
  found: "UDP 0.0.0.0:p held -> bind UDP 127.0.0.1:p fails (EADDRINUSE 48); UDP 127.0.0.1:p held -> bind UDP 0.0.0.0:p fails; two TCP listeners on 0.0.0.0:p with SO_REUSEPORT both succeed"
  implication: "a held port always shows on the QUIC bind"

- timestamp: 2026-12-30T09:40:00Z
  checked: sysctl net.inet.ip.portrange
  found: "ephemeral ports are 49152-65535, so the OS does not give 20000-32767 to other sockets by itself"
  implication: "only a process that picks ports in that range itself can take one"

- timestamp: 2026-12-30T09:41:00Z
  checked: "cargo test runs the test binaries of a workspace one after the other; free_port spreads ports by pid*1009 mod 12000"
  found: "inside one cargo test run only the threads of one binary use free_port at the same time, and NEXT keeps their ports apart"
  implication: "a cross-process collision needs a second run at the same time (another worktree or agent)"

- timestamp: 2026-12-30T09:42:00Z
  checked: "scripts/held.py: hold UDP 127.0.0.1:29873 in another process, start the debug slicecache daemon with --peer-port 29873 and a group key"
  found: "the daemon prints 'ready'; stats: peers 0, bytes_sent 0, bytes_received 0; log: WARN slicecache::daemon: this machine shares nothing with others: the network: ... AddrInUse 'Address already in use'"
  implication: "the exact failure signature of the test (peers 0, no traffic) comes from a held port; the daemon gives no sign to the test, which waits 60 s"

- timestamp: 2026-12-30T09:47:00Z
  checked: "stress: 8 rounds of 3 parallel copies of the peers test binary (24 runs)"
  found: "24 of 24 passed"
  implication: "a natural reproduction is rare; a directed reproduction of the trigger is needed"

- timestamp: 2026-12-30T09:50:00Z
  checked: "scripts/fdleak/main.rs (rustc -O): threads spawn children with std::process::Command; one thread probes like free_port() (TCP+UDP bind on 127.0.0.1:p, drop) and binds UDP 0.0.0.0:p at once"
  found: "no spawner threads: 0 of 3000 probes fail. 4 spawners (sleep 0.3 children): 297 of 39953 probes fail; held <10 ms 270, <100 ms 6, <1 s 21. 2 spawners (sleep 2 children): 101 of 59944 fail; 15 held >= 1 s; lsof at 500 ms: 'sleep 87610 ... 3u IPv4 UDP 127.0.0.1:33703' (also pids 88128, 88546)"
  implication: "a child that another thread starts during the probe keeps a copy of the probe socket, bound to the probed port: until its exec (ms; longer when exec is slow) or for its whole life (the socket had no FD_CLOEXEC yet: on macOS std makes a socket with socket() and sets close-on-exec in a second call)"

- timestamp: 2026-12-30T09:52:00Z
  checked: "peers.rs: six tests start together; each probe runs while other threads spawn daemons and the 'stats --json' client every 100 ms (wait_for_peers)"
  found: "a daemon of another test that gets a copy holds UDP 127.0.0.1:p for its whole test; the daemon that gets p then fails its QUIC bind (EADDRINUSE, Evidence 09:39) and runs with no network (Evidence 09:42)"
  implication: "one cargo test run can fail with no other process on the machine"

- timestamp: 2026-12-30T09:53:00Z
  checked: "python probe: connected UDP socket to 127.0.0.1:p, send 1 byte, recv with timeout"
  found: "free port -> ConnectionRefused at once; port held on 0.0.0.0 or 127.0.0.1 -> timeout; 600 probes in 0.11 s, all refused (no ICMP limit on loopback)"
  implication: "a probe can see a held TCP or UDP port with sockets on ephemeral ports only, so a copy in a child never holds the probed port"

- timestamp: 2026-12-30T09:56:00Z
  checked: "regression test a_port_probe_leaves_no_copy_in_a_process_that_starts_at_the_same_time (first form, ports near the free_port window + 6000): two threads start 'true' processes; the main thread probes ports with common::unused and binds UDP 0.0.0.0 on each free one at once"
  found: "old probe (bind TCP+UDP 127.0.0.1): 5 of 5 runs red, 70-130 held ports each; same test with no spawner threads: 3 of 3 green; new probe (TCP connect refused + connected UDP refused): 10 of 10 green"
  implication: "the probe socket is the holder; a probe that binds no socket to p cannot leave one"

- timestamp: 2026-12-30T10:13:00Z
  checked: "scripts/collide.sh: two copies of the peers test binary, released at the same moment, with process IDs 333 apart (pid*1009 mod 12000 windows 3 ports apart); 3 rounds with the binary of fix 1 only (93ed461), 3 rounds with fix 2 (21001a4)"
  found: "fix 1 only: 3 of 3 rounds fail in both copies (4 tests each, a_lazy_put_goes_to_the_peers_before_its_sync among them at peers.rs:27 with bytes_received 0 and bytes_sent 0; daemon logs: 'shares nothing with others ... AddrInUse'). Fix 2: 3 of 3 rounds pass in both copies (7 of 7 tests)"
  implication: "the cross-process path is real and gives the same signature; the port lock closes it"

- timestamp: 2026-12-30T10:40:00Z
  checked: "the first form of the regression test bound UDP 0.0.0.0 on about 3000 ports of 20000-31999 with no port lock while it started processes"
  found: "such a check socket can leak in the same way and hold a port that another test process probes and gives to a daemon"
  implication: "the test now checks 32000-32767 (free_port never gives them; the system gives 32768 and up), with lock_port around the probe and the check. Old probe: 5 of 5 red (7-16 held of 767); new probe: 10 of 10 green, and 5 of 5 with two copies at once"

- timestamp: 2026-12-30T11:05:00Z
  checked: "mixed stress on the fixed ports (stress3: 2 rounds of peers x2 + cpp_faults + sccache; stress4: A/B base f5bfc7a vs final, 3 rounds; load 60-190 from other sessions)"
  found: "a_daemon_goes_on_when_its_peer_is_killed_and_finds_it_again failed 3 of 7 final runs (0 of 3 base runs, not a significant split) at peers.rs:141 'Option::unwrap() on a None value': b missed 'one' after the kill of a. No other peers test failed; no 'shares nothing'"
  implication: "a second, separate failure of the same test file; the daemon binary is the same in base and final"

- timestamp: 2026-12-30T11:15:00Z
  checked: "engine.rs commit_blob (Origin::Copy) and a temporary test that kills a right after b's first get of 'one'"
  found: "since 832116b a copy from a peer is served at once and committed in the background in immediate mode; a get before the end of that commit asks the peers again. Kill right after the copy: b's next get misses 5 of 5 runs with no added load; stats at the kill: entries 0, errors 0; 2 s later entries 1, errors 0. Line 141 is from 0641121 (phase 04), older than 832116b"
  implication: "the test expected the copy in b's store at once; under load the commit comes after the 20 gets of unknown keys. No commit fault (errors 0), so the test, not the product path, is wrong"

- timestamp: 2026-12-30T11:35:00Z
  checked: "the test waits for b's stat entries == 1 before the kill and gets 'one' right after the kill (96158e8); red without the wait, green with it; then stress5: 4 rounds of peers x2 + cpp_faults + sccache"
  found: "without the wait 5 of 5 red; with it 5 of 5 green. stress5: peers 8 of 8 pass; cpp_faults 3 of 4 (a_paused_peer 'the compile took 12.56 s'); sccache 2 of 4 (a_server_waits_for_the_store_of_one_that_ends 'puts is not 2 after 16.5 s', misses 2, puts 0). Neither of these two tests calls a changed function (free_port, unused, claim, lock_port); a sccache binary of another job (target-stop) ran at the same time"
  implication: "the peers failures are gone under the stress; the two other failures are load-bound and open"

## Resolution

root_cause: "Two proven causes of the signature (peers 0, no traffic, 'shares nothing ... AddrInUse'); which one hit the original run is not observed. 1) free_port() in crates/slicecache/tests/common/mod.rs probed a port by binding TCP and UDP on 127.0.0.1:p. A process that another test thread started during the probe got a copy of the UDP socket and kept p (until its exec, or for its life: on macOS std sets FD_CLOEXEC in a second call after socket()). The daemon that got p could not bind QUIC on 0.0.0.0:p and ran with no network. 2) Two test processes at the same time with overlapping pid*1009 windows can both probe p as free and give it to two daemons."
fix: "1) unused(p): TCP connect must be refused and a datagram on a connected UDP socket must get 'port unreachable'; no socket binds p. 2) claim(p): an flock on /tmp/slicecache-test-ports-<uid>/<p>, held until the process ends, so concurrent test processes never share a port. free_port stops after 1000 tries. The regression test checks ports that free_port never gives, under lock_port."
verification: |
  signal 1 (repro gone): regression test a_port_probe_leaves_no_copy_in_a_process_that_starts_at_the_same_time: old probe red in 10 of 10 runs (both forms), new probe green in 20 of 20 runs plus 5 of 5 with two copies at once. Forced collision (collide.sh, pids 333 apart): fix 1 only 3/3 rounds red in both copies with the exact signature; fix 1+2 3/3 rounds green in both copies. Natural stress (24 runs before the fix) was 0 failures, so it cannot show the change; the directed pairs do.
  signal 2 (mechanism): fdleak + lsof name the child that holds UDP 127.0.0.1:p; a control with no spawner threads has 0 held ports.
  signal 3 (revert): the red runs are the reverted state (old probe in unused(); fix-1 binary without claim()).
  signal 4 (regressions): cargo fmt --all --check clean; cargo clippy --workspace --all-targets --locked -D warnings clean; cargo test --workspace --locked --no-fail-fast run 2 (before the change of the regression test range): 851 passed, 0 failed; run 3 (port fixes final): 851 passed, 0 failed. stress5 (final): peers 8 of 8. After the rebase onto 518c489 (e11d700 changed the end of the sccache server): fmt and clippy clean; full run 855 passed, 2 failed, both in sccache.rs tests that e11d700 changed and that call no changed function (lazy_puts_survive_the_end_of_the_server 'WouldBlock' on the store lock, lazy_puts_survive_the_idle_end_of_the_server 'hits is not 2 after 17.97 s', load 48-79); the two tests passed 3 of 3 alone with this tree and 3 of 3 with 518c489, and the whole sccache binary passed 38 of 38 on a rerun at load 137-142. Run 1 stopped at one other failure that stays open: cpp_faults a_paused_peer_holds_a_compile_for_a_short_time 'the compile took 10.14 s' (budget 10 s: FIND_WAIT 1 s + 9 s) at a 15-minute load average of 108 from other sessions; it passed in run 2 and in two parallel rounds. The timed window does not hold the compiler probe (ready() keeps the probe answer before the timer); it holds the find to the paused peer (at most 1 s) and the local compile. The ports only name the two machines, so the port change is not in that path. No server log was kept, so the slow stage is not known.
  signal 5 (oracle): specified - the port that free_port gives must be bindable for UDP on 0.0.0.0 right after the probe, as the daemon binds it.
oracle_type: specified
guardrail_verdict: accepted for the two peers failures; cpp_faults a_paused_peer_holds_a_compile_for_a_short_time, sccache a_server_waits_for_the_store_of_one_that_ends, and the two sccache lazy_puts_survive_the_* failures after e11d700 stay open (load-bound, not in the changed code)
also_fixed: "a_daemon_goes_on_when_its_peer_is_killed_and_finds_it_again (found by the stress): it killed a before b had committed its copy of 'one' (background commit since 832116b), so b's next get asked the dead peer and missed. The test now waits for entries == 1 before the kill (96158e8)."
files_changed: [crates/slicecache/tests/common/mod.rs, crates/slicecache/tests/peers.rs]
