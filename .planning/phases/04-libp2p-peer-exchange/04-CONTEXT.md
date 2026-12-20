# Phase 4: libp2p Peer Exchange - Context

**Gathered:** 2026-12-19
**Status:** Ready for planning

<domain>
## Phase Boundary

A local miss is answered by a peer. Nodes find each other by mDNS or a fixed list, prove a shared group key, and send each other only the chunks that the asker lacks. Two nodes on one host are enough here; two machines are Phase 5.

Not here: DHT, rendezvous, NAT traversal, relays, signed entries, object stores, a list of allowed machine IDs.

</domain>

<decisions>
## Implementation Decisions

### Locked by the user
- The peer layer is **rust-libp2p** (QUIC, TCP when QUIC does not work). `.claude/CLAUDE.md` still names iroh and says not to use libp2p; that text is old and does not apply.
- **Who may join: a shared group key** (asked on 2026-12-19). One random key in the config of each machine. With no key there is no network at all: no socket, no mDNS. — **Reversibility:** costly — it is a config contract and part of the protocol.
- mDNS and a fixed list only. Each is a `Discovery` that the composition root injects and config switches on or off. Peer lookup is a part of its own.
- Work goes to the branch `feature/phase-04-libp2p-peer-exchange`; the user approves the merge.

### Protocol
- Asker sends the entry key. The answer is a miss, or the entry length and a **flat list of chunk IDs**. The asker then asks for the chunks it lacks, in batches. SliceFS manifest nodes (SFM1) do not go over the wire.
- The group key is proven by a keyed BLAKE3 over a fixed label, the sender's and the receiver's libp2p peer ID. Noise and TLS prove the peer IDs, so a proof cannot be used by another peer. Each request has a proof, and the answerer checks it before it looks at the store. After each new connection both sides send a hello; a peer is asked for entries only after its answer to the hello had a right proof. A connection with no right proof is closed.
- The key is 32 random bytes as 64 hex characters. A shorter or guessable one is refused, because a peer that connects can test guesses offline.
- The protocol name has a version. The hash of a chunk ID is in its tag byte. The receiver limits the size of each message and the length of each chunk. A large entry is never one message.

### Storing a fetched entry
- The asker writes the entry again through the normal put path, from local chunks and fetched chunks, in order: `Room` space, `BlobWriter`, `GroupCommit`, then the normal local read. So durability, the size limit and the collector need no new rules. A chunk that it has locally is put again, as a duplicate put does, so a collection that runs cannot delete it.
- Each fetched chunk is hashed and compared with its ID **before** it goes near the store. SliceFS would store wrong bytes under their true ID.
- The root is not in the answer. The chunk list decides the bytes, and it comes from a member of the group. The total length must match.
- If the cache is full, the get is a miss.

### Time
- A deadline for each answer of a peer, on the injected `Clock`. Only connected peers are asked, so a dead address in the fixed list costs nothing.
- A peer that misses a deadline is not asked for a while (about 30 s). If not, each miss of a build waits for it.
- If one peer fails during a fetch, the next one that has the entry is tried.

### Where it runs
- In `daemon::engine()`, not in `serve()`: in real builds the sccache server owns the store.
- The sccache server stops after 10 minutes with no build, and then its machine gives nothing to others. With a group key, the program sets `SCCACHE_IDLE_TIMEOUT=0`, unless the user set a value.
- The libp2p identity key is a file in the store folder with mode 0600. It stays the same after a restart.

### Statistics
- `bytes_served_peers`: entry bytes that a get answered from a peer (as its doc says now).
- New: bytes received from peers (what went over the network, for SPIKE-02), bytes sent to peers, chunks refused because of their hash, and the peers that are connected now.

### Programs (the open question from Phase 3.1)
- Linked programs keep the full path in their key. Two machines share them when the folder has the same path on both. Libraries have no such limit. A change to this is not in Phase 4; Phase 5 uses equal paths and measures it.

### Two machines (user, 2026-12-19)
- Two OrbStack machines are the two machines: `slicecache-a` and `slicecache-b` (Ubuntu 24.04, x86-64). Multicast from one to the other works (tested), so mDNS can be tested there. Use no other OrbStack machine.
- They use the same CPU and memory, and their network is virtual. So a time measurement needs a limited network speed (`tc`), and builds one after the other. They do not test Wi-Fi or the macOS Local Network permission. sccache caches no linked programs on Linux.

### Decided autonomously
- [Code] libp2p goes into one new crate, `slicecache-net-libp2p`; the core knows only traits. `scripts/check-architecture.sh` covers the crate. — a crate boundary inside the workspace
- [Tests] Required tests use in-memory parts, the virtual clock, and the fixed list on loopback. A test with real mDNS is `#[ignore]`d in CI, because runners may block multicast. — tests only

### Claude's Discretion
Batch sizes, deadlines, names of settings, the shape of the traits (marked unstable for this phase).

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `slicecache-core/src/engine.rs`: `Engine::store` is the put path; `get` calls `peers_with` after a miss and drops the answer.
- `slicecache-core/src/peers.rs`: `AskAllPeers` over `Discovery` and `Transport`; `MemDiscovery`, `MemTransport` in `mem.rs`.
- `slicecache-store-slicefs/src/lib.rs`: the writer already does `store.put(chunk)` + `FileWriter::push_chunk`, which is what a fetched chunk needs.
- SliceFS `chunk_store::file::sfm_refs` (public) gives the links of a manifest node.

### Established Patterns
- `clippy.toml` bans clocks, sleeps, timeouts, env reads and global state in library crates.
- One contract test for both implementations of a part (`slicecache-core/src/contract.rs`).
- Each fault is a miss for the tool.

### Integration Points
- `slicecache/src/daemon.rs::engine` (composition root), `config.rs`, `sccache_main.rs`, `lib.rs::stats_text`, README.

</code_context>

<specifics>
## Specific Ideas

- The user wants the smallest thing that works, then daily use.
- Explain each setting in the README in plain words: how to make a key, how to add a machine, what another machine can see.

</specifics>

<deferred>
## Deferred Ideas

- Allowed machine IDs, signed entries (TRUST-01..05); DHT and rendezvous (NET-03, NET-04).
- The macOS Local Network permission: one host cannot test it. Phase 5.
- Programs shared between different paths.

</deferred>
