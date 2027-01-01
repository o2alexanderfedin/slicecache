# GSD Debug Knowledge Base

Resolved debug sessions. Used by `gsd-debugger` to surface known-pattern hypotheses at the start of new investigations.

---

## direct-verify-second-folder — the result key of a direct-mode compile holds the folder through the `-dI` line digest
- **Date:** 2027-01-01
- **Error patterns:** verify mismatch only in a second folder, "no input difference found (an input that the entry does not model)", objects equal, direct key equal but result key differs, a compile with no include hits, folder path of another length
- **Root cause(s):** the fork digested each `-dI` include line into the result key with its byte offset in the raw preprocessed text; the line markers before it hold the absolute source path, so the offset (and the line text of an absolute include, and its blanked length) changed with the folder path length
- **Fix:** fork 1ebc07e7: the digest takes the line number; only a line whose include entered its file loses its basedirs; a not-entered taken line with a basedir keeps the folders (it can be a raw string); the taken lines leave the text; FORMAT_VERSION 6 -> 7
- **Files changed:** third_party/sccache/src/compiler/c.rs, search_list.rs, preprocessor_cache.rs, cache/multilevel.rs, cache/readonly.rs, util.rs; crates/slicecache/tests/direct_folder.rs
- **Why not caught:** every cross-folder test used folders of the same path length or relative paths
- **Recurrence guard:** crates/slicecache/tests/direct_folder.rs (longer folder, too_new, unity source, raw-string line, forced include); smoke-16 and c-verify folder builds (16-04c: 0 mismatches on tiny, SQLite, abseil, clang2rust)
---

## direct-dynamic-and-probe-reach — a link flag not on the direct-mode allow list refuses every SQLite compile
- **Date:** 2027-01-01
- **Error patterns:** verify: no fill, direct_puts 0, direct_not_allowed {"flag": N} on every compile, `Cannot use preprocessor cache because of "-dynamic"`, Apple clang on macOS
- **Root cause(s):** the allow list of the fork (direct_rules.rs ARGUMENTS) was made from a compile_commands.json of another SQLite build with no `-dynamic`; the Darwin driver passes no form of it to cc1, so it changes nothing that the preprocessor reads or writes, and it is in the direct key
- **Fix:** fork 4a62b365: ("-dynamic", Allow) as an exact match (-dM, -dI, -dynamiclib stay refused); `-Xarch_<arch>` and the `__has_include` alias refusals stay (owner decision 2027-01-01)
- **Files changed:** third_party/sccache/src/compiler/direct_rules.rs, crates/slicecache/tests/direct_rules.rs
- **Why not caught:** the flag research read a different build of the project; no real-project direct run before 16-04b
- **Recurrence guard:** crates/slicecache/tests/direct_rules.rs: the_dynamic_flag_of_sqlite_stays_direct, a_dynamic_compile_passes_verify; take allow-list flags from the compile lines of the real build (the cold log), not from another build
---

## peer-reconnect-old-connection — a restarted peer is asked on the dead connection of its old process
- **Date:** 2026-12-31
- **Error patterns:** peer timeouts after a restart, breaker skips a restarted peer, 1 of 14 hits after stop and fast restart, hits come back after 20 s, no "not connected" line, two connections of one peer
- **Root cause(s):** after a restart with no close, the other machine keeps the dead QUIC connection of the old process next to the new one (QUIC sees it only after the 10 s idle time; the new process cannot send a stateless reset because its connection-id key is random); libp2p request-response sends request n on connection (n mod count), so every second request waits for its deadline
- **Fix:** 50b7fe0: a hello (sent only by a process that does not have this machine as a member) closes the connections of that peer that opened more than 2 s before the connection of the hello
- **Files changed:** crates/slicecache-net-libp2p/src/node.rs, crates/slicecache-net-libp2p/tests/node.rs
- **Why not caught:** no gate existed for this class: no test restarted a peer with no close; loopback tests saw TCP connections, which the kernel closes at a process end
- **Recurrence guard:** crates/slicecache-net-libp2p/tests/node.rs: a_peer_that_restarts_with_no_close_is_asked_on_its_new_connection, a_peer_that_restarts_with_no_close_after_b_dialed_it_is_asked_at_once, a_second_connection_of_a_live_peer_closes_nothing
---

## peer-reconnect-old-connection (follow-up) — a clean stop of the sccache server tells the peers nothing
- **Date:** 2026-12-31
- **Error patterns:** peer timeouts after a clean stop with no restart, peers 0 only after 10 to 15 s, no "the network stops" line in the server log, stop works in the daemon but not in the sccache server, test passes on macOS once and fails on Linux, node.stop() gives RecvError
- **Root cause(s):** a clean stop sent no close (libp2p-quic's close returns before its packet goes out, and the sccache server drops its runtime); the first stop hook ran at the drop of the late cache, which the writer task of the direct entries keeps until after the last sccache service has gone, so the server had ended its wait and its runtime drop removed the node task during the bye
- **Fix:** 4ecb3b4: Node::stop sends a bye to each member, waits at most 200 ms, closes all connections; a peer that gets a bye forgets the sender; the daemon awaits the stop before the engine stop. 3cadc53: the sccache end hook runs in Drop of SccacheStorage, which the last SccacheService drops before its `info` (the count that the server waits for), so the runtime is whole until the stop ends
- **Files changed:** crates/slicecache-net-libp2p/src/node.rs, crates/slicecache-net-libp2p/src/wire.rs, crates/slicecache/src/daemon.rs, crates/slicecache/src/sccache_main.rs, crates/slicecache/src/late_cache.rs, crates/slicecache-sccache/src/lib.rs
- **Why not caught:** no gate existed for this class; then a single green run of the new sccache test was taken as proof, though the hook raced the runtime drop (the Linux machine run showed it)
- **Recurrence guard:** crates/slicecache/tests/sccache.rs: a_server_that_stops_is_no_peer_of_the_other_server_at_once and a_server_that_ends_when_idle_is_no_peer_of_the_other_server_at_once (20 of 20 under load; red 5 of 5 with the hook on the late cache); crates/slicecache/tests/peers.rs: a_daemon_that_stops_costs_its_peer_no_find_timeout; a warning when the stop result comes back empty. Pattern: async work at the end of the sccache server must run in a drop that comes before the server's wait ends (the drop of the storage), never in a task or a value that a task keeps
---

## peer-reconnect-old-connection (follow-up) — a request whose QUIC connection the other end closes is not sent again
- **Date:** 2026-12-31
- **Error patterns:** "IO error on outbound stream: connection lost", OutboundFailure::Io, a find fails at once when the other side closes, resend does not run over QUIC but runs over TCP
- **Root cause(s):** a QUIC connection that the other end closes fails its pending requests with OutboundFailure::Io "connection lost", not ConnectionClosed, and only ConnectionClosed was sent again; libp2p request-response removes a connection only at ConnectionClosed, so a resend at once can pick the same dying connection
- **Fix:** 4ecb3b4: an I/O error that is not a protocol refusal is sent again one time; while its connection is still open, the resend waits for the close event of that connection or 100 ms
- **Files changed:** crates/slicecache-net-libp2p/src/node.rs, crates/slicecache-net-libp2p/src/wire.rs, crates/slicecache-net-libp2p/tests/node.rs
- **Why not caught:** the resend was accepted on a source reading of the libp2p event order, which holds for TCP but not for QUIC; no test closed a live connection from the other end
- **Recurrence guard:** crates/slicecache-net-libp2p/tests/node.rs: a_find_whose_quic_connection_the_other_end_closes_gets_its_answer (red 6 of 6 before), a_find_whose_tcp_connection_the_other_end_closes_gets_its_answer, a_request_with_no_room_on_an_open_connection_is_sent_again_after_a_short_wait; node.rs unit test a_close_or_a_broken_stream_sends_again_and_a_refused_message_does_not
---

