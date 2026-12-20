# Summary 04-01: machines share the cache

Machines with the same group key find each other and share their caches. After a local miss, a machine asks its peers, gets only the chunks that it does not have, checks each one by its hash, and stores the entry like a local put. Without a key, nothing listens.

New crate: `slicecache-net-libp2p` (QUIC, TCP as the fallback, mDNS, a fixed list). The core knows only traits. No change in SliceFS was necessary.

## Different from the plan
- A window has 256 chunks, not 512.
- The answer has no root ID. The machine that asks makes the root itself when it stores the entry.
- The space for a copy is taken for the whole entry at the start, not for each window. With a nearly full cache, a large entry can therefore be refused although many of its chunks are here already.
- `SCCACHE_IDLE_TIMEOUT` is 0 with a key, because a server that ends cannot help others. A value of the user stays.

## Checks
All 262 tests of the workspace, clippy and the architecture script. Review: `04-REVIEW.md`. Two machines: `04-VERIFICATION.md`.

## Known limits
- Each machine with the key is trusted. Entries are not signed (TRUST-01, later).
- IPv4 only. Machines in different networks need a port that the others can reach.
- `slicecache get` has no time limit of its own.
- A damaged local pack is not repaired from a peer.
- After a wrong key, a machine is not tried again for 5 minutes.
- `aws-lc-sys` (C code) is new in the build. Of the four release targets, only Linux x86-64 was built in release mode. The next release builds the others for the first time.
- The real mDNS test does not run in CI, because runners can block multicast.
