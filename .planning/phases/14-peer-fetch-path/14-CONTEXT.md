# Phase 14: Peer Fetch Path - Context

**Gathered:** 2026-12-29
**Status:** Ready for planning

<domain>
## Phase Boundary

A hit from a peer reaches the compiler fast, and a slow or frozen peer cannot hold up a build (PEER-01, PEER-02, PEER-03; closes RES-02 and the NET-06 gap).

State of the code at the start (checked against `develop` at `2fe0dab`, after phases 12 and 13; the v1.2 research in `.planning/research/ARCHITECTURE.md` 4.4/4.5 and `PITFALLS.md` 18 was written before them):

- PEER-01 is done for lazy mode: `commit_blob(.., Origin::Copy)` returns after `submit_lazy`, `find` reads the pending map first, and the test `a_lazy_peer_copy_is_a_hit_before_its_sync` (`crates/slicecache-core/tests/engine.rs:1139`) shows it. Two gaps remain: (1) immediate mode, where `commit.submit` waits for the sync and the index write; (2) `find(key, true)` after a copy runs `open_checked`, a full read of the entry, before the first byte goes out, and the body then reads it again.
- PEER-02: for each chunk that is here already, `local_chunks` (`fetch.rs:188`) reads it with `read_chunk` (read, decode, hash), and `push_chunk` hashes it again and calls SliceFS `put`, which hashes it a third time. A fetched chunk is hashed by the adapter `push_chunk` (`slicecache-store-slicefs/src/lib.rs:412`), then by SliceFS `put` (`object_id`), then read again by `open_checked`. The re-put is on purpose: the SliceFS collector keeps only what a live writer "stored or found" (`collect.rs` header), and `put` of a known chunk records the find (`State::hit` adds its pack to `hits`); `contains` records nothing. SliceFS v2.9.2 has `FileWriter::push_chunk(store, id, len)`, which links a chunk by id with no bytes, but no public "keep this id for the collector" call.
- PEER-03: `Resting` (`fetch.rs:32`) is a one-fault breaker: any fault but `Missing` skips the peer for `REST` = 30 s. `FIND_WAIT` = 1 s per find. `transport.fetch` has no deadline of its own; only `COPY_WAIT` = 30 s for the whole get and the libp2p `REQUEST_TIMEOUT` = 40 s bound it. A copy that breaks off does not go on with another peer that offered the entry. Nothing counts repeated faults, and no virtual-clock test shows a breaker.

Not in scope: the `wire.rs` change that sends the first chunk batch with the `find` answer (deferred, see below), peer-shared direct manifests (PEER-04, phase 17), output clone (OUT-01).

</domain>

<decisions>
## Implementation Decisions

### Peer hit before the sync (PEER-01)
- Both durability modes give a peer hit to the compiler before the local commit and sync end. In immediate mode the copy is committed in the background, as a lazy copy is: a crash can lose only the copy, which is a later miss, and the peer still has the entry. Immediate mode keeps its guarantee for client puts ("acknowledged means durable"); a copy has no client acknowledgement. Owner choice 2026-12-29.
- After a copy, the get does not run the full `open_checked` read before the first byte: each chunk was checked by its hash when it came in, and length and root were checked at the commit. The served body still comes from the committed (pending or indexed) blob, never from bytes that were not checked.

### Deadlines and breaker values (PEER-03)
- No new settings. The deadlines and the breaker values are fixed in the code, with the deadline adapted per peer from its recent answer times between a floor and a ceiling. — **Reversibility:** costly — a config key is a public contract (flags, env, TOML, `--help`, `docs/setup.md`); a key can be added later, but a removed key breaks configs. Owner choice 2026-12-29.

### Circuit breaker policy (PEER-03)
- A peer is skipped after 3 faults in a row (not after 1 as today). A success resets the count. The skip time grows on each new trip (starting at today's `REST` = 30 s, with a cap), and after the skip one call tests the peer again. `Error::Missing` is not a fault (as today). Owner choice 2026-12-29: a healthy peer with one hiccup stays in use; a frozen peer costs its short adaptive deadline at most 3 times before the skip.

### Stats (PEER-03)
- `slicecache stats` and `sccache --show-stats` get new counter lines for peer faults, at least "peer timeouts" and "peers skipped by the breaker", in the same way as the phase 13 direct-mode lines (both read the same counters). Owner choice 2026-12-29.

### Owner additions (2026-12-29, after discuss)
- Fail over at once: when a peer fails (a find fault, or a fetch fault or deadline during a copy), the get goes on at once with another peer that has the entry. Keep every offer from the parallel finds (not only the first), so the switch needs no new find round; if no other offer is known, ask the remaining peers at once. The chunks already in the writer stay. Measure in a test that the switch adds no wait beyond the failed peer's deadline.
- Keep connections alive and use them in both directions. Today: `with_idle_connection_timeout(u32::MAX)` in `crates/slicecache-net-libp2p/src/node.rs` and request-response on any connection of a peer. The researcher must confirm with code evidence (a) that a connection that peer B dialed to A is also used for A's requests to B (one duplex connection, no second dial), (b) that QUIC keep-alive pings stop a NAT or idle timeout from dropping an idle connection, and (c) how fast a dropped connection is dialed again (`ROUND` = 5 s); and propose fixes for any gap (for example a dial of a member as soon as its connection closes, not at the next round). Add a test where possible.
- Connection lifetime (owner, 2026-12-29): an idle connection may be closed after an idle period, or evicted when a new connection needs room (least recently used first, under a cap on open peer connections). Today the idle timeout is unlimited (`u32::MAX`) and there is no such eviction. Design the idle period and the cap as fixed values (no new settings, as decided above), keep the group members that the build uses most, and dial a closed member again at once when the next get needs it, so a close costs at most one dial and never a miss. Tests on the virtual clock where the transport allows it.

### Owner decisions after research (2026-12-29)
- Local chunks during a copy: one SliceFS read of each chunk that is here (SliceFS checks its hash), then a link by id with no put and no hash on our side (research `local_len` + `push_known`). A read error means "fetch it from the peer", so a broken local chunk heals in the same get. This replaces the "no read" part of the autonomous item [Chunks already here] below; the owner checkpoint of Open Question 1 is answered, so plans need no checkpoint for it.
- Idle close and LRU eviction: either side may close an idle connection (Open Question 6 answered). Accepted cost: a machine that cannot dial back can get a miss until the other side dials again.

### Decided autonomously
- [Chunks already here] Q: "How does a copy use a chunk that is in the store already, without a second write?" → Selected: "Stay on the SliceFS v2.9.2 API: when no collection runs, check presence and link the chunk by id (`FileWriter::push_chunk(store, id, len)`) with no read and no put; while a collection runs (the adapter knows it from `collecting`), use today's read and put. A collection that begins after the check opens a new epoch, so the blob of the copy is refused at the commit (lazy: `commit_blob` epoch check; immediate: `commit` keeps only blobs of the sync epoch). The researcher must confirm that nothing else frees chunks while no collection runs." — local to the adapter and `fetch.rs`; a SliceFS 'keep by id' call can replace it later.
- [Hash once] Q: "How is a fetched chunk checked by its hash one time only?" → Selected: "One hash on our side before the chunk becomes part of the blob, with the result reused by the store write if the SliceFS API allows; no second read of the entry after the copy. A bad chunk never becomes part of an entry, and `bad_chunks` still counts it. If an extra hash inside SliceFS `put` cannot be removed with the v2.9.2 API, record it as a SliceFS follow-up issue, not as a phase blocker." — the check stays in one function; the rule is the same either way.
- [Copy deadline] Q: "How long may one peer take to send its chunks?" → Selected: "Each `transport.fetch` call has a deadline per peer, adapted to that peer's recent batch times, with a floor and a ceiling. A fetch past its deadline is a fault of that peer. `COPY_WAIT` stays as the cap of the whole get." — constants in `fetch.rs`.
- [Next peer] Q: "What happens when a copy from one peer breaks off?" → Selected: "The get goes on with the next peer that offered the entry, inside the same `COPY_WAIT`, and keeps the chunks that are already in the writer." — a loop change in `copy_from_any`.
- [Bound] Q: "What exact bound does the verifier test?" → Selected: "A frozen peer adds at most its find deadline (ceiling `FIND_WAIT` = 1 s) to a get in which it is asked, because finds run in parallel. A peer that freezes during a copy adds at most its fetch deadline before the get goes on with another peer or ends as a miss. No get waits more than `COPY_WAIT` in total. After 3 faults in a row the peer is not asked until its skip time ends, so it adds nothing to those gets. Tests on the virtual clock show each of these sentences." — a test statement, cheap to change.
- [Peer health part] Q: "Where does the per-peer state live?" → Selected: "A small `PeerHealth` part in `crates/slicecache-core` (deadline estimate, fault count, skip until), used by `fetch.rs` and replacing `Resting`; on the injected `Clock`, no globals." — internal type.
- [Tests] Q: "How are the criteria shown?" → Selected: "Virtual-clock tests in `crates/slicecache-core/tests/engine.rs` with the in-memory transport: a frozen find, a frozen fetch, a slow fetch, 3 faults then a skip, a reset after success, a re-test after the skip; a copy with a collection that runs (the chunk stays and the entry is whole, or the copy is a miss, never a damaged hit); an immediate-mode copy that is a hit before its sync; a count of chunk reads and hashes per copy for PEER-02." — test layout only.
- [Direct namespace] Q: "Does a miss in the `sccache-direct` namespace ask peers?" → Selected: "No. `LocalDirect` in `daemon.rs` already keeps it local; add a regression test that a direct lookup miss sends no find to a peer." — test only.

### Claude's Discretion
- Exact floor, ceiling and multiplier of the adaptive deadlines; exact growth and cap of the skip time; the wording of the new stats lines (plain English, in the style of the phase 13 lines).

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/slicecache-core/src/fetch.rs`: `get_from_peers`, `copy_from_any`, `copy`, `local_chunks`, `Resting`, `RestOnDrop`, `within` (deadline on the injected clock).
- `crates/slicecache-core/src/commit.rs`: lazy pending map (`submit_lazy`, `Origin::Copy`), group commit for immediate mode.
- `crates/slicecache-core/src/engine.rs`: `find` (pending map first, `open_checked`), `commit_blob`, counters (`bad_chunks`, `errors`, `refused`), `Tally` stages (`peer`).
- `crates/slicecache-core/src/virtual_clock.rs` and the in-memory transport and store used by `tests/engine.rs`.
- `crates/slicecache-store-slicefs/src/lib.rs`: `Writer::push_chunk`, epochs, `collecting`; `collect.rs` for the collector rules.
- SliceFS v2.9.2 (`b09850e`): `chunk_store::file::FileWriter::push_chunk(store, id, len)`, `ChunkStore::contains`, `storage_engine::Writer::put_as` / `State::hit`.

### Established Patterns
- Every part is a trait injected at the composition root; time comes from `Clock` (virtual clock in tests); blocking store calls go through `blocking`.
- Stats counters live in `Engine` counters and are read by both `slicecache stats` and the sccache fork stats (phase 13 pattern).
- Plain-English comments and doc lines (ASD-STE100).

### Integration Points
- `ChunkStore` / `BlobWriter` traits in `crates/slicecache-api/src/lib.rs` (a by-id push or a presence check needs a trait method, with in-memory and SliceFS implementations).
- `PeerLookup` (`peers.rs`, `AskAllPeers`) for candidate peers; `Transport::find` / `fetch` (`slicecache-net-libp2p/src/node.rs`).
- Stats output in `crates/slicecache/src` and the fork stats mapping table in `docs/cpp.md`.

</code_context>

<specifics>
## Specific Ideas

- Pitfall 18 rules stay: check each chunk before it is part of an entry; commit an entry only when length and root match; write build outputs only from a committed entry. A test with fault injection must show `bad_chunks` > 0 on the new path.
- ROADMAP note: on a miss, direct-mode manifest lookups stay local; a collection that runs during a copy must not break the per-chunk check.
- Timed measurements, if any, only through `measure_gate`, never 00:00-06:00, A/B order with load recorded; the peer VMs are `slicecache-a` and `slicecache-b`.

</specifics>

<deferred>
## Deferred Ideas

- `wire.rs`: send the first chunk batch with the `find` answer (one round trip, not two). It changes the peer protocol against installed 0.6.0 peers and needs a real two-machine measurement first.
- A SliceFS call that keeps a chunk for the collector by id, with no bytes (and a put with a known id). It would let a copy skip the re-put during a collection too. If it is needed, file it as an issue at `o2alexanderfedin/slicefs` for the owner.

</deferred>
