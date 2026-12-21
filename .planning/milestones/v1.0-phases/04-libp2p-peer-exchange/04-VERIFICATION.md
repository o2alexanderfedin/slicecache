---
phase: 04-libp2p-peer-exchange
verified: 2026-12-19
status: passed
score: 5/5 criteria met
---
# Phase 04: Verification

Checked by the session that built the phase, not by an independent verifier. An independent review is in `04-REVIEW.md`. CI passed on `3be0d90`.

| # | Success criterion | Status | Evidence |
|---|---|---|---|
| 1 | QUIC, TCP when QUIC is blocked, same peer ID after a restart | Met | `tcp_is_used_when_quic_does_not_answer`, `a_peer_that_restarts_is_connected_again_and_has_the_same_id` |
| 2 | mDNS and a fixed list, each switchable in config | Met | Settings `mdns` and `peers`; `tests/peers.rs` uses the list. The two machines of phase 5 found each other with mDNS only |
| 3 | Peers are asked first, only missing chunks move, stats show the bytes | Met | `only_chunks_that_are_not_here_are_fetched_and_each_one_time`; phase 5: 1,417 MB served from a peer, 243 MB received |
| 4 | A slow peer does not hold a get past the deadline | Met | `a_peer_that_does_not_say_what_it_has_holds_up_one_get_only`, `a_copy_that_takes_too_long_is_a_miss_and_gives_its_space_back` |
| 5 | A wrong chunk is rejected, counted and not stored | Met | `wrong_answers_are_not_stored_and_the_next_peer_is_tried` |

**Limits:** CI does not run the mDNS test. Three fixes of the review (W4, W5, I1) have no test.
