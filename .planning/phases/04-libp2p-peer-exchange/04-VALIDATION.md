---
phase: 4
nyquist_compliant: true
---
# Phase 4: Validation

| Requirement | Test |
|---|---|
| NET-01 | `slicecache-net-libp2p` tests: QUIC, TCP when QUIC is dead, the ID after a restart |
| NET-02 | `mdns` test (by hand: `cargo test -p slicecache-net-libp2p -- --ignored`), and the two OrbStack machines with no fixed list |
| NET-05 | Config tests; `Discovery` in memory, `FixedList`, `Mdns` |
| NET-06 | Engine tests for batches, missing chunks only, deadlines; two daemons |
| NET-07 | `check_chunk_store` (wrong hash), engine test with a lying peer |
| NET-08 | Two daemons with a fixed list |

Quick: `cargo test -p slicecache-core`. Full: `cargo test --workspace --exclude sccache`.
