---
phase: 4
status: fixed
blockers: 1
warnings: 7
info: 1
---
# Phase 4: Code review

An independent reviewer read `7483128..HEAD` and reproduced all findings but W4 and W6. All are fixed in "fix(04): limits for strangers, no group key in errors, and other review findings".

| # | Finding | Fix | Test |
|---|---|---|---|
| B1 | Anyone in the network could open sockets without a handshake until the server had no files left and ended | At most 64 connections that are not encrypted yet, for each direction | `strangers_cannot_use_up_connections_or_keep_a_member_out`; it fails without the limit |
| W1 | A wrong line in the config file showed the group key in the error text | Only the message and the line number | `wrong_network_settings_are_errors_that_do_not_show_the_key` |
| W2 | One damaged entry turned off a healthy peer for 30 s | The peer says "missing" | `peers_exchange_over_quic_and_over_tcp_in_both_directions` |
| W3 | The limit for unproven peers could be passed, and silent strangers could keep a member out | Each peer without a proof gets the time limit; only connections from outside count | The test of B1; it fails with the old count |
| W4 | False mDNS records could cause dials without limit | At most 256 announced peers, and the limit of B1 | None |
| W5 | A name that does not resolve delayed the search for all peers | All names at the same time | None. A stop can still wait some seconds for such a lookup |
| W6 | README said too little about what others can see | New text | - |
| W7 | More than 100 requests at once on a connection were errors, and the peer rested | 256 | `a_very_parallel_build_gets_all_answers`; it fails with 100 |
| I1 | `SLICECACHE_PEERS=""` was an error | Empty items are ignored | None |
