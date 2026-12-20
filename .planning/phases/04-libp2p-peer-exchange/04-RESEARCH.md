# Phase 4: Research

**Date:** 2026-12-19. Sources: the code of libp2p 0.57.1 and its crates in the cargo registry, SliceFS v2.7.0, sccache (our fork), and a probe that compiles with the features below.

## libp2p 0.57.1
- Features: `tokio, quic, tcp, noise, yamux, mdns, request-response, macros, ed25519`. A clean debug build takes 40 s on this Mac. It needs Rust 1.88; we have 1.100.1.
- QUIC brings `aws-lc-sys` (C code) through `quinn-proto`, and `ring`. A C compiler is already needed for zstd.
- `request_response::Behaviour` gives one stream for each request. Its `Codec` is ours, so we set the size limits. Its `Config` has the request timeout (a timer of its own; we use it only as a backstop) and at most 100 streams at a time by default.
- A request to a peer that is not connected makes it dial. So only connected peers may be asked.
- `Swarm` closes idle connections after 10 s. `with_idle_connection_timeout` changes it. QUIC finds a dead peer by itself (keep-alive). TCP does not, so a request that times out must close the connection.
- A dial gets many addresses and takes the first that works, so QUIC and TCP addresses go into one dial.
- mDNS: `mdns::tokio::Behaviour` uses the service name `_p2p._udp.local`, so it also finds other libp2p programs. They do not speak our protocol and must be dropped. It asks at the start and then each 5 minutes; an address lives 6 minutes. It skips loopback addresses. It needs from the swarm only `FromSwarm::NewListenAddr`, so it can run outside of the swarm, behind our `Discovery`.

## SliceFS v2.7.0
- `ChunkStore::read(id)` gives the plain bytes of one object and checks its hash. `put(bytes)` computes the ID. `hasher_by_tag` gives the hash for an ID. A chunk ID is the plain BLAKE3 of the bytes with the tag 0x1e.
- `file::sfm_refs(node)` gives the links of a manifest node, each with its kind. Starting at the root, they give the flat list of chunks.
- A put of bytes that the store has is protected from a collection that runs (tests of Phase 3.2). So the asker puts its local chunks again instead of only naming them.

## sccache
- `SCCACHE_IDLE_TIMEOUT=0` means that the server never stops (`server.rs:165`). The default is 600 s.
- A cache read has a timeout of 60 s, and then sccache compiles.

## Open, for Phase 5
- The macOS Local Network permission for a background process, real Wi-Fi, and how much time the batches cost with a real round trip.
