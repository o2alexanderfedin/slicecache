# Phase 14: Peer Fetch Path - Research

**Researched:** 2026-12-29
**Domain:** Rust peer copy path (slicecache-core `fetch.rs`/`engine.rs`/`commit.rs`), SliceFS v2.9.2 store adapter, rust-libp2p 0.57 connection life
**Confidence:** HIGH for code facts (each read this session at `develop` + `c495619`/`243238a`), MEDIUM for the proposed constants, LOW where marked `[ASSUMED]`

## Summary

The phase changes three places. `fetch.rs` gets a per-peer health part (adaptive deadlines and a 3-fault breaker) and a copy loop that keeps every offer and goes on with the next peer. The `BlobWriter` trait gets two methods, so a chunk that is here is read and checked one time and then linked by id, with no second hash and no second write. `get_from_peers` serves the copied root directly (one window, no full `open_checked` read) in both durability modes, and immediate mode commits a copy in the background.

The most important finding is about SliceFS. Linking a chunk by id is **not** "contains only". `FileWriter::push_chunk(store, id, len)` puts no bytes, but when the manifest node that holds the link is put, `ChunkStore::put_kind(K_SFM, ..)` calls `storage_engine::Writer::put_node`, which **pins** each link (`State::hit(id, true)`). A pin records the pack for the collector, just as a re-put does. So the "keep by id" call that CONTEXT defers already exists inside the node put. Two facts limit it: (1) the pin runs when the node closes (up to 4096 links later, or at `finish`), not at the push; (2) `Writer::contains` reads only the writer's own index, and a pin takes a copy that is known to be bad. A stale index heals by itself (a failed pin refreshes it), so (2) matters for one reason: a damaged local chunk that is linked with no read is not checked in this copy, and the locked PEER-01 decision serves the body with no `open_checked` on the ground that "each chunk was checked by its hash when it came in". So this research recommends one verified **read** of each local chunk (no hash on our side, no put, no bytes kept), not a bare `contains`. That differs from the autonomous CONTEXT item "[Chunks already here]" ("with no read"); the planner follows the read path, behind an owner checkpoint (Open Questions 1). The change between the two paths is inside one adapter method (`local_len`).

For the network part: one duplex connection per peer pair is already the case (request-response uses inbound and outbound connections alike). QUIC sends a keep-alive every 5 s and closes after 10 s of silence. TCP has no keep-alive at all. A member whose connection closes is removed from the candidates and is dialed again only at the next discovery round (up to `ROUND` = 5 s), and only if a discovery still lists it. The owner's idle-close and LRU rules need a "dormant member" state and a dial on demand; libp2p 0.57 gives the dial on demand (`send_request_with_addresses`) but no LRU and no idle close on an injected clock, so both are own code in `Task`.

**Primary recommendation:** Build `PeerHealth` + the failover loop in `fetch.rs`, add `BlobWriter::local_len` and `BlobWriter::push_known` (read-verify once, link by id, put only while a collection runs), serve a copy from its root without `open_checked`, commit immediate-mode copies in a spawned task, and give `node.rs` a dormant-member state with dial on demand, own idle/LRU close on the injected clock, and libp2p `ping` for dead-connection detection.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Peer hit before the sync (PEER-01)
- Both durability modes give a peer hit to the compiler before the local commit and sync end. In immediate mode the copy is committed in the background, as a lazy copy is: a crash can lose only the copy, which is a later miss, and the peer still has the entry. Immediate mode keeps its guarantee for client puts ("acknowledged means durable"); a copy has no client acknowledgement. Owner choice 2026-12-29.
- After a copy, the get does not run the full `open_checked` read before the first byte: each chunk was checked by its hash when it came in, and length and root were checked at the commit. The served body still comes from the committed (pending or indexed) blob, never from bytes that were not checked.

#### Deadlines and breaker values (PEER-03)
- No new settings. The deadlines and the breaker values are fixed in the code, with the deadline adapted per peer from its recent answer times between a floor and a ceiling. — **Reversibility:** costly — a config key is a public contract (flags, env, TOML, `--help`, `docs/setup.md`); a key can be added later, but a removed key breaks configs. Owner choice 2026-12-29.

#### Circuit breaker policy (PEER-03)
- A peer is skipped after 3 faults in a row (not after 1 as today). A success resets the count. The skip time grows on each new trip (starting at today's `REST` = 30 s, with a cap), and after the skip one call tests the peer again. `Error::Missing` is not a fault (as today). Owner choice 2026-12-29: a healthy peer with one hiccup stays in use; a frozen peer costs its short adaptive deadline at most 3 times before the skip.

#### Stats (PEER-03)
- `slicecache stats` and `sccache --show-stats` get new counter lines for peer faults, at least "peer timeouts" and "peers skipped by the breaker", in the same way as the phase 13 direct-mode lines (both read the same counters). Owner choice 2026-12-29.

#### Owner additions (2026-12-29, after discuss)
- Fail over at once: when a peer fails (a find fault, or a fetch fault or deadline during a copy), the get goes on at once with another peer that has the entry. Keep every offer from the parallel finds (not only the first), so the switch needs no new find round; if no other offer is known, ask the remaining peers at once. The chunks already in the writer stay. Measure in a test that the switch adds no wait beyond the failed peer's deadline.
- Keep connections alive and use them in both directions. Today: `with_idle_connection_timeout(u32::MAX)` in `crates/slicecache-net-libp2p/src/node.rs` and request-response on any connection of a peer. The researcher must confirm with code evidence (a) that a connection that peer B dialed to A is also used for A's requests to B (one duplex connection, no second dial), (b) that QUIC keep-alive pings stop a NAT or idle timeout from dropping an idle connection, and (c) how fast a dropped connection is dialed again (`ROUND` = 5 s); and propose fixes for any gap (for example a dial of a member as soon as its connection closes, not at the next round). Add a test where possible.
- Connection lifetime (owner, 2026-12-29): an idle connection may be closed after an idle period, or evicted when a new connection needs room (least recently used first, under a cap on open peer connections). Today the idle timeout is unlimited (`u32::MAX`) and there is no such eviction. Design the idle period and the cap as fixed values (no new settings, as decided above), keep the group members that the build uses most, and dial a closed member again at once when the next get needs it, so a close costs at most one dial and never a miss. Tests on the virtual clock where the transport allows it.

#### Decided autonomously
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

### Deferred Ideas (OUT OF SCOPE)
- `wire.rs`: send the first chunk batch with the `find` answer (one round trip, not two). It changes the peer protocol against installed 0.6.0 peers and needs a real two-machine measurement first.
- A SliceFS call that keeps a chunk for the collector by id, with no bytes (and a put with a known id). It would let a copy skip the re-put during a collection too. If it is needed, file it as an issue at `o2alexanderfedin/slicefs` for the owner.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| PEER-01 | A peer hit is served to the compiler before the local commit and sync end | "PEER-01 design": serve from the copied root with one window (no `open_checked`), epoch check before and after the open; immediate mode commits the copy in a spawned task; lazy mode keeps `submit_lazy(.., Origin::Copy)` |
| PEER-02 | A fetched chunk that is already in the store is not written again, and a fetched chunk is checked by hash one time only | "Q1 SliceFS safety" and "Q2 hash once": `local_len` (one verified read) + `push_known` (link by id; pin at node put) for local chunks; one adapter hash + SliceFS `put` for fetched chunks; SliceFS internal put hash is a follow-up issue |
| PEER-03 | A slow or frozen peer has a deadline and a circuit breaker, so it cannot add more than the deadline to any build step (closes RES-02) | "Q4 PeerHealth": find and fetch deadlines (EWMA x4, floor/ceiling), 3-fault breaker with 30 s doubling skip, cap 10 min, one probe; failover loop; bound sentences B1-B7 with virtual-clock tests; stats lines; connection life in `node.rs` |
</phase_requirements>

## Project Constraints (from CLAUDE.md)

- Language Rust; SliceFS crates reused as git dependencies pinned by tag (now `v2.9.2`, `crates/slicecache-store-slicefs/Cargo.toml:11`). Do not modify SliceFS; file issues at `o2alexanderfedin/slicefs`.
- Each part is a trait injected at one composition root; no globals, no static state. `PeerHealth` lives in the `Engine`, not in a static.
- Testing with in-memory parts and a virtual clock. All new timing must run on the injected `Clock` (`slicecache_api::Clock`), never `Instant`/`tokio::time` directly.
- Reusable parts in small crates with stable traits: the new `BlobWriter` methods go into `slicecache-api` with both implementations (`mem.rs`, SliceFS adapter).
- Git-flow; work on `feature/phase-14-peer-fetch-path`, PR into `develop`.
- `ChunkStore` calls block: call them through `blocking` (`engine.rs:729-735`).
- `ring` everywhere (no second crypto provider). No `presets::N0`-style public services.
- Memory rules (user): builds `-j 4` under `nice`; fix every failing test at its root (no "flake" parking); no timed builds outside `measure_gate`; plain English (ASD-STE100) in comments, docs and stats labels.
- GSD workflow: edits only through a GSD command (`/gsd-execute-phase`).

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Peer health (deadlines, breaker) | Core engine (`slicecache-core/src/fetch.rs` + new `health.rs`) | Clock (injected) | Policy over any `Transport`; must be testable with `MemTransport` and `VirtualClock` |
| Failover between offers | Core engine (`copy_from_any`) | — | Uses offers from `Transport::find`; transport-neutral |
| Hash and link of chunks | Store adapter (`BlobWriter` impls) | SliceFS (`FileWriter`, `Writer::pin`) | Only the store knows how to link by id and keep a chunk for its collector |
| Serve before sync | Core engine (`get_from_peers`, `commit_blob`) | Group commit (`commit.rs`) | Durability rules live in the commit part |
| Connection life (duplex, keep-alive, idle/LRU close, re-dial) | Transport (`slicecache-net-libp2p/src/node.rs` `Task`) | libp2p swarm | Only the swarm task owns connections; the engine sees `Transport` calls only |
| Stats lines | Engine counters → `slicecache` CLI and the sccache fork | `slicecache-sccache` storage | Phase 13 pattern: one set of counters, two readers |

## Standard Stack

No new crates for the engine and the store. One new libp2p **feature** for the transport.

### Core (already in the tree)
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| SliceFS `chunk-store` / `storage-engine` | git tag `v2.9.2` (`b09850e`) | `FileWriter::push_chunk`, `put_kind` → `Writer::put_node` → `pin` | Project constraint `[VERIFIED: crates/slicecache-store-slicefs/Cargo.toml:11]` |
| `libp2p` | 0.57.1 | swarm, request-response 0.30.0, quic 0.14.0, tcp 0.45.0, yamux 0.48.0 | `[VERIFIED: Cargo.lock]` |
| `tokio` | 1.x | `spawn` for the background copy commit | in tree |

### Supporting (new feature only)
| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| `libp2p` feature `ping` (pulls `libp2p-ping` 0.48.0) | 0.48.0 | A ping on every connection, so a dead TCP (and QUIC) connection is found without a request | Add `"ping"` to the `features` list of `libp2p` in `crates/slicecache-net-libp2p/Cargo.toml:13`. `[VERIFIED: ~/.cargo/registry/.../libp2p-0.57.1/Cargo.toml:116,216-218]` |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| `libp2p` `ping` for dead TCP connections | OS TCP keep-alive on the socket | `libp2p-tcp` 0.45 `Config` has only `ttl` and `nodelay` `[VERIFIED: libp2p-tcp-0.45.0/src/lib.rs:59-61,141-142]`; setting `SO_KEEPALIVE` needs a socket hook that the builder does not offer, and the OS default keep-alive time is about 2 h `[ASSUMED]` |
| Own idle close in `Task` on the injected clock | `SwarmBuilder::with_idle_connection_timeout(IDLE)` | libp2p's timer runs on real time, so no virtual-clock test; and it closes by its own idea of "idle" (no streams), not by our "not used by a build" rule |
| Own LRU close | `connection_limits::with_max_established` | It only **denies** a new connection over the limit (`check_limit`, `libp2p-connection-limits-0.7.0/src/lib.rs:117`); it never evicts an old one. Keep it as a hard abuse limit only |

**Installation:**
```toml
# crates/slicecache-net-libp2p/Cargo.toml (line 13): add "ping"
libp2p = { version = "0.57", features = ["ed25519", "macros", "mdns", "noise", "ping", "quic", "request-response", "tcp", "tokio", "yamux"] }
```

**Version verification:** `libp2p-ping` max stable 0.48.0, updated 2026-09-11, 17.3M downloads, repo `github.com/libp2p/rust-libp2p` `[VERIFIED: crates.io API]`; `libp2p 0.57.1` declares `libp2p-ping = 0.48.0` optional `[VERIFIED: libp2p-0.57.1/Cargo.toml:216-218]`.

## Package Legitimacy Audit

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| libp2p-ping (via `libp2p` feature `ping`) | crates.io | since 2019-01 | ~166k/wk | github.com/libp2p/rust-libp2p | OK | Approved |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none
Seam output: `gsd-tools query package-legitimacy check --ecosystem crates libp2p-ping` → `"verdict": "OK"`, `"postinstall": null`.

## Architecture Patterns

### System Architecture Diagram

```
compiler -> front end -> Engine::get(key)
                            |
                 find(key) local? --yes--> serve (open_checked, as today)
                            | no
                            v
                 get_from_peers  (whole stage under COPY_WAIT)
                            |
     PeerLookup.candidates(key)   (LocalDirect: sccache-direct -> [] -> miss, no find)
                            |
     PeerHealth.admit(peer): Ask | Probe | Skip  --Skip--> count "skipped by breaker"
                            |
     parallel finds, each under find_deadline(peer) <= FIND_WAIT
                            |   offers kept in a queue as they come (all of them)
                            v
     Copy (one writer, cursor, len):
        for each batch of 256 ids:
          local_len(id)  --verified read, no hash here-->  present -> push_known(id,len)
                          \--Missing/Damaged--> fetch from current peer
          fetch under fetch_deadline(peer) --timeout/fault--> PeerHealth.fault
                 |                                              |
                 v                                              v
          push_chunk(id, bytes): ONE hash, then put       next offer in queue:
                                                           same chunk list -> same writer, same cursor
                                                           other list -> new writer
                                                           none -> wait for pending finds -> else miss
                            |
                      finish -> Blob(root,len,epoch)
                            |
     commit_blob(Origin::Copy):  lazy -> submit_lazy (pending map)
                                 immediate -> tokio::spawn(commit.submit) (background)
                            |
     serve_copy(blob): epoch == blob.epoch -> store.open(root) -> first window -> Hit
                       epoch changed       -> miss (blob refused at commit anyway)
```

### Recommended file layout
```
crates/slicecache-api/src/lib.rs            # BlobWriter::local_len, BlobWriter::push_known; Stats fields
crates/slicecache-core/src/health.rs        # NEW: PeerHealth (replaces Resting)
crates/slicecache-core/src/fetch.rs         # failover loop, Copy struct, deadlines, serve_copy
crates/slicecache-core/src/engine.rs        # Counters, commit_blob (immediate copy in background), stats()
crates/slicecache-core/src/mem.rs           # MemStore impl + read/hash/link counters; MemTransport per-peer counts
crates/slicecache-store-slicefs/src/lib.rs  # Writer::local_len / push_known, collecting flag in Writer
crates/slicecache-net-libp2p/src/node.rs    # dormant members, dial on demand, idle/LRU close, ping
crates/slicecache/src/lib.rs                # stats lines
crates/slicecache-sccache/src/lib.rs        # peer stats to the fork
third_party/sccache/src/{cache/storage.rs,cache/readonly.rs,cache/multilevel.rs,server.rs}  # --show-stats lines
docs/cpp.md (or docs/setup.md)              # stats mapping table rows
```

---

## Q1. PEER-02 safety on SliceFS v2.9.2

### What a link by id does (code evidence)

1. `FileWriter::push_chunk` puts no bytes. It cuts pending bytes, then `push_entry(store, 0, Entry { id, len })` `[VERIFIED: chunk-store/src/file.rs:375-378]`: "Append the chunk `id` of `len` bytes, which is in the store already, as one level-0 entry: its bytes are not read, hashed or cut again."
2. The entry waits in `levels[0]`. A node is put when the level has `LEAF_ENTRIES` entries or at a content cut after `NODE_MIN` `[VERIFIED: file.rs:348-360]`, with `pub const LEAF_ENTRIES: usize = 4096;` and `pub const NODE_MIN: usize = 64;` `[VERIFIED: file.rs:36,40]`. The last node is put at `finish` `[VERIFIED: file.rs:386-404]`.
3. A node put is `store.put_kind(K_SFM, &encode_node(..))` `[VERIFIED: file.rs:380-383]`. `put_kind` parses the links with the `Refs` of the front and calls `w.put_node(data, &links)` `[VERIFIED: chunk-store/src/engine.rs:564-583]`. The front has a `Refs` by default: `refs: Some(Arc::new(crate::file::SfmRefs)),` `[VERIFIED: engine.rs:109]`, and the adapter opens with `..Options::default()` `[VERIFIED: slicecache-store-slicefs/src/lib.rs:122-127]`.
4. `Writer::put_node` calls `self.pin(id)?` for each link `[VERIFIED: storage-engine/src/writer.rs:1743-1751]`. `pin`: "Makes an object that is in the store a part of the next commit, as a put of its bytes does. Missing when it is not there." It runs `State::hit(id, true)`, then `map_hit`, then a `refresh` and a last try, else `Err(Error::Missing(*id))` `[VERIFIED: writer.rs:1753-1771]`.
5. `State::hit` adds the pack to `hits` `[VERIFIED: writer.rs:644-661]`. `State::saved` keeps each condemned pack that has a hit, an own object, or a hold `[VERIFIED: writer.rs:580-586]`, and `renew` reports `saved` and `floor` in the lease `[VERIFIED: writer.rs:2303-2318]`. The adapter's writers never publish, so their `hits` are never pruned (`published` is the only pruning, `writer.rs:2494-2503`).

**Consequence:** a chunk linked by id is kept for the collector from the moment its node is put, exactly as a re-put keeps it. A re-put is not needed for collector safety. What is not covered is the time between the presence check and the node put.

### What can free or hide a chunk while no collection runs

| Candidate | Can it free a chunk? | Evidence |
|-----------|---------------------|----------|
| SliceFS collector rounds (`storage_engine::collect_until`) | Yes. The only deleter | Called only from `rounds` and `end_old_collection` in `collect.rs:155-174,269-283` |
| `end_old_collection` / `clean_up_after_a_kill` | Yes, but only at `SliceStore::open`, before any handle exists, and inside `SliceCollection::run` | `collect.rs:341-360`, called at `lib.rs:129` |
| `begin_collect` | Starts the above; the only reopen that leads to deletes | `lib.rs:318-334`; evictor calls it under `between_puts` (`evict.rs:277-293`) |
| Fault reopen (`writable` on a stale handle: lost lease, failed write/sync, damaged read) | No delete. It drops **unsynced** data of the old handle for new readers; a reader that holds the old `Arc<Handle>` still reads it | `lib.rs:154-189` ("A writer and a reader keep the handle that they began with", `lib.rs:61-62`); `commit.rs:39-47` |
| `maintain` (lease renewal) | No. Renews, or reopens on failure (fault reopen above) | `lib.rs:340-346` |
| Another process | No. `StoreFolder` holds a lock; one process per store | `lib.rs:116-117` |
| Pack joins of small packs | Only inside collector rounds (`SMALL_PACKS`, `collect.rs:43-45,98`) | — |

So: while no collection runs, nothing frees a chunk. `[VERIFIED: the files above]`

### Two traps of a bare `contains`

- **Stale index after a collection.** `Writer::contains` looks only at `fresh` and the writer's own index (`st.index.find`) for a writer that is not lazy `[VERIFIED: writer.rs:1844-1858]`. The index is rebuilt only by `refresh`, and "No code calls it from time to time" `[VERIFIED: writer.rs:1183-1186]`. The current handle after a collection is the one `begin_collect` opened at the **start** of that collection (`lib.rs:318-326`), so its index can still list packs that the collection deleted. Then `contains` says true for a gone chunk. The later pin finds the pack in `excluded` and not noted, refreshes, and returns `Missing` `[VERIFIED: writer.rs:650-656, 1758-1771]`. The refresh rebuilds the writer's index (`st.index = index;`, `writer.rs:1251`), so later `contains` calls on that handle are true again: the stale index costs one failed copy (a miss), not more. But today `Handle::write` makes the handle **stale** on any error `[VERIFIED: lib.rs:73-79]`. A stale current handle reopens at the next write, and every unsynced lazy put of that epoch is lost and counted (`commit.rs:39-47`). A peer copy must never cause that, on either path (see "No stale handle on a lost link").
- **Bad copies.** A pin takes a copy that is known to be bad ("A pin still takes a bad copy", `bad_copies.rs:13`; `hit(id, any=true)` skips the `bad` test, `writer.rs:637-643,651-653`). The index keeps a bad copy when no other copy exists (`writer.rs:671-680`, `add_bad` in `refresh`). So `contains` + link can make an entry with a damaged chunk. With `open_checked` skipped (PEER-01), the body would break after its first byte. Today `local_chunks` reads the chunk, sees `Damaged`, and fetches it from the peer; `push_chunk` then puts the good bytes with `hit(id, any=false)`, which stores a new good copy (test `a_damaged_entry_comes_again_from_a_peer`, `tests/engine.rs:864-872`).

### Recommended design (safe within v2.9.2)

- **Presence = one verified read on the writer's own handle** (new `BlobWriter::local_len`). A SliceFS read checks the hash of the stored object (`check_copied` → `pack::check_into(.., store.hasher, &ids[i], ..)`, `writer.rs` ~3352 by grep), notes a bad copy and tries another, and refreshes when the writer has no place for the object (`writer.rs:1183-1186`). It returns only the length; the bytes are dropped. Our side does not hash. **Error rule (unchanged from today, `fetch.rs:199-202`):** any read error (missing, damaged, I/O) means "not here, fetch it" (`Ok(None)`); `local_len` never ends the get. What a read of an object in a pack that a collection deleted returns (`Missing` or an I/O error) was not read in SliceFS `[ASSUMED]`; with this rule both lead to a fetch.
- **Link = `FileWriter::push_chunk(store, id, len)`** (new `BlobWriter::push_known`) while no collection runs. The pin at the node put keeps the chunk. While a collection runs (`collecting` upgrades), `push_known` reads the chunk again and puts it (today's path; `put` with `any=false` stores a new copy when the old pack is condemned, `writer.rs:1388-1400`). A collection is rare, so the second read there costs nothing in practice.
- **No stale handle on a lost link.** In the copy path, map `chunk_store::Error::Missing` from a node put or from `finish` to `Error::Unavailable("a chunk went away during the copy")` **without** `make_stale`. The SliceFS writer is not damaged by a failed pin (it changes no state but the refresh). All other errors keep today's `Handle::write` rule.
- **Race of the `collecting` check with `begin_collect`.** The check and `begin_collect` are not under one lock, so a collection can begin right after the check says "none". This is safe: (1) `begin_collect` replaces `current` (`lib.rs:323-325`), so the copy's blob has the old epoch and is refused at the commit (lazy `engine.rs:351-361`; immediate `commit.rs:552-571`); (2) the old handle stays alive while the writer holds it, `CollectorClock` renews `old` (`collect.rs:325-328`), so a pin that ran before the round named the pack is saved; a pin after it fails with `Missing` (copy is a miss). The result is a whole entry or a miss, never a damaged hit.
- **How the adapter knows "a collection runs":** `SliceStore::collecting` is a `Mutex<Weak<collect::Handles>>` set in `begin_collect` (`lib.rs:50,324`); the `Weak` upgrades only while `SliceCollection` (which owns `opened: Arc<Handles>`) is alive (`collect.rs:58`). `Writer` holds only `Arc<Handle>` (`lib.rs:375-382`). Change: make the field `Arc<Mutex<Weak<collect::Handles>>>` and give a clone to each `Writer` in `begin` (`lib.rs:225-238`); `push_known` asks `collecting.lock().upgrade().is_some()` per call.

### What a SliceFS "keep by id" API would add (follow-up issue, not a blocker)

The pin exists but is reachable only through a node put. A public `ChunkStore::pin(&ObjectId) -> Result<()>` (a front for `Writer::pin`, `writer.rs:1757`) would let the adapter pin at the presence check, which closes the window between check and node put and would let a copy skip the read-and-put during a collection. Together with "put with a known id" (Q2) this is one SliceFS issue. Per memory rule "ccache: humans only" does not apply to SliceFS (owner's own repo), but the owner files issues there: prepare the text.

## Q2. Hash once

### Every hash and read today

| Step | Chunk that is here already | Fetched chunk | Evidence |
|------|---------------------------|---------------|----------|
| `local_chunks` → `store.read_chunk` | read + decode + SliceFS hash check | read fails, so it is fetched | `fetch.rs:188-207`; `lib.rs:299-303` |
| adapter `push_chunk` | hash #2 (`hasher().id(bytes)`) | hash #1 | `lib.rs:412-430` (hash at 421) |
| SliceFS `put` → `put_as` | hash #3 (`object_id(data)`), then a hit, no write | hash #2, write | `writer.rs:1388-1400` (hash at 1393) |
| `find(key, true)` → `open_checked` | full read + hash #4 | full read + hash #3 | `engine.rs:80, 220, 676-687` |
| body reads | read + hash #5 | read + hash #4 | `engine.rs:691-716` |

### Proposed

| Step | Chunk here | Fetched chunk |
|------|-----------|---------------|
| `local_len` (writer handle) | 1 read + SliceFS hash check | read fails → fetch |
| `push_known` / `push_chunk` | link only (no hash, no put) | **our one hash**, then SliceFS `put` (internal hash, unavoidable in v2.9.2) |
| serve after copy | one window read (SliceFS checks the chunks of that window) | same |
| body | the rest, checked by SliceFS reads | same |

Our side hashes a fetched chunk one time (the adapter check, the only place that counts `bad_chunks` through `Error::Damaged`, `fetch.rs:172-178`). The SliceFS-internal hash in `put_as` (`writer.rs:1393`) cannot be skipped with the v2.9.2 public API: `chunk_store::ChunkStore::put` always goes through `put_with` → `Writer::put` → `put_as` (`engine.rs:536-538, 586-607`), and `put_chunks` is `pub(crate)` (`engine.rs:542`). Record it as a SliceFS follow-up ("put with a known id"). The alternative "drop our hash and compare the id that `put` returns" gives one hash total but stores a wrong chunk as garbage before the check; it breaks Pitfall 18 rule 1 ("check each chunk before it is stored") and the trait doc of `push_chunk` ("nothing of them is stored", `api/src/lib.rs:200-202`). Do not use it.

Body reads always check hashes inside SliceFS; that is the store's own rule, not a check on our side.

### New trait methods (in `slicecache-api`)

```rust
// Source: proposal; names are new, other identifiers are from api/src/lib.rs:196-205
pub trait BlobWriter: Send {
    fn write(&mut self, data: &[u8]) -> Result<()>;
    fn push_chunk(&mut self, id: &ChunkId, bytes: &[u8]) -> Result<()>;   // unchanged: one hash, then store

    /// The length of the chunk `id` when this store has a good copy of it. It reads the chunk
    /// through the opening of this writer, and the read checks the hash. `None` when the chunk
    /// is missing or damaged here: then fetch it and use `push_chunk`.
    fn local_len(&mut self, id: &ChunkId) -> Result<Option<u64>>;

    /// Append the chunk `id` of `len` bytes that `local_len` found. It is not hashed or written
    /// again. When the store lost it since `local_len` (a collection), this is
    /// `Error::Unavailable`, nothing is appended, and the writer must be dropped.
    fn push_known(&mut self, id: &ChunkId, len: u64) -> Result<()>;

    fn finish(self: Box<Self>) -> Result<Blob>;
}
```

SliceFS `Writer` (sketch, `lib.rs:375-443`):
- `local_len`: `Ok(self.handle.store.read(&ObjectId(id.0)).ok().map(|b| b.len() as u64))` (any error → `None`, today's rule). Do not route it through `Handle::write` (no stale). A damaged read today goes through `read_chunk` with no stale marking either (`lib.rs:299-303`).
- `push_known`: `self.cut(true)?`; if a collection runs: read, then `store.put(&bytes)` + `file.push_chunk(store, id, len)` inside `handle.write`; else `file.push_chunk(store, id, len)` with the "Missing is not stale" mapping. Note: `file.push_chunk` itself can put a node (and so pin earlier links), so the mapping must wrap it too, and `finish`.
- `cut(true)` first, as `push_chunk` does today (`lib.rs:424`), so bytes written before keep their cut.

MemStore `Writer` (`mem.rs:353-423`):
- `local_len`: find a chunk with `fault.is_none()` and this id in any blob → `Some(len)`; count it in a new `chunk_reads` counter. No hash (MemStore reads do not hash).
- `push_known`: copy the `Chunk` (its `Bytes` is shared, no copy of data) into `self.chunks`. To model a collection, refuse with `Unavailable` when `state.epoch != self.epoch` (a `begin_collect` happened since `begin`). Count `links`.
- Count every `chunk_id(..)` call in `push_chunk` as `hashes` (new counter), so a test can assert "one hash per fetched chunk, zero per local chunk".

### `fetch.rs` copy loop with the new methods

Per batch of `CHUNKS` = 256 ids (`fetch.rs:28`): (1) one `blocking` call runs `local_len` for each distinct id and returns the lengths and the missing ids (no bytes held for local chunks, so memory goes down); (2) fetch the missing ids from the current peer under its fetch deadline; (3) one `blocking` call pushes in order: local → `push_known(id, len)`, fetched → `push_chunk(id, bytes)`. `len` and offer checks stay (`fetch.rs:155-164, 180-182`).

## Q3. PEER-01: serve before the sync, both modes

### Today
- Lazy: `commit_blob(.., Origin::Copy)` checks the epoch, then `submit_lazy` returns before the sync (`engine.rs:351-371`; `commit.rs:390-449`). Test `a_lazy_peer_copy_is_a_hit_before_its_sync` (`tests/engine.rs:1139-1150`).
- Immediate: `commit_blob` awaits `commit.submit(..)` (sync + index write) (`engine.rs:373-377`).
- Both: `get_from_peers` then calls `find(key, true, ..)`, which runs `open_checked`, a full read (`fetch.rs:80`; `engine.rs:220, 674-687`).

### Recommended
1. **`copy_from_any` returns the `Blob`** (not `bool`).
2. **`commit_blob` for `Origin::Copy` in immediate mode:** do the same epoch check as lazy (`engine.rs:357-361`), then `let done = self.commit.submit(key, blob);` and `tokio::spawn` a task that awaits `done`, sets `space.is_stored = true` on success, and on error writes a warn line and adds to `errors`. `submit` already returns a `'static` future (`commit.rs:375-384`, `use<>`). The space `Held` moves into the task. Client puts (`Origin::Put`) keep awaiting `submit`: "acknowledged means durable" is unchanged.
3. **Serve from the root.** New `Engine::serve_copy(blob, tally)`: in one `blocking` call, check `store.epoch() == blob.epoch`, `store.open(&blob.root)`, check `reader.len() == blob.len`, check `store.epoch() == blob.epoch` again, read the first window with `read_window` (`engine.rs:720-726`); return `Hit { len, body: body(reader, first, tally) }` with outcome `Peer` and the `bytes_served_peers` counting that `find` does today (`engine.rs:250-270`). If the epoch changed, return a miss: the blob is refused at its commit anyway.

Why this is safe without `open_checked`:
- Every chunk of the blob was checked during this copy (local: verified read; fetched: our hash). Length and root are those that `finish` returned and the offer length was checked (`fetch.rs:180-182`).
- With the epoch equal at the open, the reader holds the same `Arc<Handle>` as the writer had (`lib.rs:267-277` takes `current()`), so its pins (`hits`) live as long as the body reads. A collection that begins later has this handle as `old` and renews it (`collect.rs:325-328`), so its pinned packs are saved. In lazy mode the slot is in the pending map before the check, so a later collection also commits it first (`evict.rs:281-283`).
- A damaged byte after the copy still cannot reach the compiler: SliceFS reads check every chunk, so the body breaks (an error), as for any hit after `open_checked` (`engine.rs:691-716`).
- The served root is the one that was copied, not "whatever `find(key)` returns now" (another put of the key cannot change what this get serves).

4. **Stop and restart.** Immediate mode: a copy whose spawned commit runs after `stop` gets `Err(stopped)` (the item is dropped, `commit.rs:381-383`): only the copy is lost, a later miss. `Engine::drop` commits only lazy slots (`engine.rs:428-440`); immediate copies have none. Lazy mode is unchanged.
5. **A second get of the same key while the immediate commit runs** (a window of one group wait plus one sync) finds no index entry and copies again; the second copy finds all chunks local (reads + links only) and its commit writes the same entry. Accept it. A get after the commit ended is a local hit with no find, as today. Do not add an immediate-mode pending map: it would shadow a newer client put of the key in `find` (pending first, `engine.rs:201-211`) and its later index write could replace that put.
5a. **Tests need a deterministic wait for the background commit.** `setup()` is immediate mode (`NO_LIMITS`, `tests/engine.rs:34-38, 51-53`). Keep a count of running background commits in the engine (a `watch::Sender<usize>`, raised before `tokio::spawn`, lowered at the end of the task) and give tests `#[doc(hidden)] pub async fn settled(&self)` that waits for 0. The item is in the commit queue before `submit` returns (`commit.rs:373-384`), so `stop()` also answers it. Tests that read the index, the entry count, or "no new find" after an immediate-mode peer get, and must call `settled()` first: `an_entry_of_a_peer_comes_back_and_is_then_here_too` (`tests/engine.rs:829-848`: `stats.entries == 2` and the second get has no new find), `a_damaged_entry_comes_again_from_a_peer` (`tests/engine.rs:864-872`, reads `b.entry(..)` of its own put only; check), and the peer tests of `tests/timings.rs` (`connect` at `timings.rs:212`). Also grep the other crates' tests for two engines with a peer (`slicecache-net-libp2p/tests`, `crates/slicecache/tests`) before the change. Lazy-mode tests (`LAZY`) are not affected.
6. **Gated on `lazy` being `Some` (unchanged by this design, listed for the planner):** epoch check in `commit_blob` (now also for immediate copies), `commit_pending_locked` before `begin_collect` (`evict.rs:281`), `Engine::drop` → `commit_now` (`engine.rs:428-440`), `GroupCommit::stop` (`commit.rs:486-496`), `pending_puts` (`engine.rs:524`), the 4x back-pressure wait (`commit.rs:404`). None needs to change, because immediate copies do not use the pending map.

## Q4. PEER-03: PeerHealth, deadlines, breaker, failover

### Today
`Resting` skips a peer for `REST` after one fault (`fetch.rs:30-44, 209-215`); `FIND_WAIT` per find (`fetch.rs:96-99`); `transport.fetch` has no deadline (`fetch.rs:153-154`); only `COPY_WAIT` (`fetch.rs:62`) and libp2p `REQUEST_TIMEOUT` (`node.rs:42`) bound it; the loop does not go back to other offers after a failed copy, and finds that come in during a copy are not kept (`fetch.rs:101-124`, a copy runs inside the `while let` and the other finds wait unpolled).

Values read this session: `pub const FIND_WAIT: Duration = Duration::from_secs(1);`, `pub const COPY_WAIT: Duration = Duration::from_secs(30);`, `pub const REST: Duration = Duration::from_secs(30);`, `const CHUNKS: usize = 256;` `[VERIFIED: fetch.rs:17,21,25,28]`; `const REQUEST_TIMEOUT: Duration = Duration::from_secs(40);` `[VERIFIED: node.rs:42]`; `pub(crate) const CHUNK_BYTES: usize = 1 << 20;` `[VERIFIED: wire.rs:23]`; `const MEM_FETCH_BYTES: usize = 20_000;` `[VERIFIED: mem.rs:701]`.

### Proposed constants (Claude's discretion)

| Name | Value | Reason |
|------|-------|--------|
| `FIND_WAIT` (ceiling, kept) | 1 s | Locked bound sentence |
| `FIND_FLOOR` | 250 ms | Covers one dial on a LAN plus a store lookup on a busy peer. The dial-on-demand (below) makes the first find after an idle close slower; see "stale estimate" |
| `FETCH_FLOOR` | 1 s | One batch is up to 1 MiB (`CHUNK_BYTES`) plus a store read of 128 chunks on the peer |
| `FETCH_CEILING` | 10 s | 1 MiB at 1 Mbit/s is ~8 s; leaves room for three tries inside `COPY_WAIT` |
| `MULTIPLIER` | 4 | Same factor as the v1.2 architecture note (4.5) and TCP RTO (`SRTT + 4·RTTVAR`) `[ASSUMED]` |
| EWMA weight | new = old·3/4 + sample/4 | TCP SRTT smoothing `[ASSUMED]` |
| `FAULTS_TO_SKIP` | 3 | Locked |
| `REST` (first skip, kept) | 30 s | Locked start |
| skip growth | x2 per trip: 30, 60, 120, 240, 480, 600 s | |
| `REST_CAP` | 10 min | A peer that comes back is used again within one long build step |
| stale estimate | older than `IDLE_CLOSE` (see Q7) or none → use the ceiling | A first ask (or one that needs a new dial) gets the full deadline |

Deadline: `clamp(MULTIPLIER × avg, FLOOR, CEILING)`; with no sample or a stale one, the ceiling.

### PeerHealth part (new `crates/slicecache-core/src/health.rs`)

```rust
// Source: proposal. Time is a Duration from the injected Clock (Clock::now), as `Resting` uses.
pub(crate) struct PeerHealth(Mutex<HashMap<PeerId, Health>>);

#[derive(Default)]
struct Health {
    find_avg: Option<Duration>,
    fetch_avg: Option<Duration>,
    last_ok: Duration,     // for "stale estimate"
    faults: u32,           // in a row
    trips: u32,            // in a row, for the skip growth
    skip_until: Duration,
    probing: bool,         // one call after the skip
}

pub(crate) enum Admit { Ask, Probe, Skip }

impl PeerHealth {
    fn admit(&self, peer: &PeerId, now: Duration) -> Admit;          // Skip while now < skip_until, or while a probe runs
    fn find_deadline(&self, peer: &PeerId, now: Duration) -> Duration;
    fn fetch_deadline(&self, peer: &PeerId, now: Duration) -> Duration;
    fn found(&self, peer: &PeerId, took: Duration, now: Duration);    // success: faults = 0, trips = 0, probing = false
    fn fetched(&self, peer: &PeerId, took: Duration, now: Duration);  // success, as above
    /// `Missing` is no fault. True when this fault starts a skip.
    fn fault(&self, peer: &PeerId, why: &Error, now: Duration) -> bool;
}
```

- A fault during a probe trips again at once with the next longer skip.
- A get that is dropped in the middle of a copy is a fault of that peer (today's `RestOnDrop`, `fetch.rs:226-240`), but **not** a timeout for the stats. A find whose get no longer waits (another offer won) is dropped with no fault: `FuturesUnordered` keeps it, so only a get that ends early drops it; keep today's rule that only the copying peer is charged.
- `Error::Unavailable` from a connection that **we** closed (idle/LRU, Q7) must not count: the transport retries once on `OutboundFailure::ConnectionClosed` before it answers (see Q7).
- Keep `REST` exported (`lib.rs:21`), add `FETCH_CEILING`, `FIND_FLOOR`, `REST_CAP` exports for tests.

### Failover loop in `copy_from_any`

- Finds run in parallel as today, each under `find_deadline(peer)`. The finds stream is polled **together with** the copy (`select` of the copy future and `asks.next()`), so every offer that comes in is pushed to a queue, in arrival order.
- `Copy` becomes a struct: `writer`, `space`, `offer` (len + chunk list), cursor (index of the next id), `len` so far. `copy.run(peer)` goes on from the cursor.
- **The writer must come back after a bad chunk.** Today the push closure returns the writer only on `Ok`, so an `Err` drops it (`fetch.rs:166-178`). The new closure returns `(writer, pushed, result)`: `pushed` is the number of ids of the batch that are in the writer, and the cursor moves by exactly that many. The bad id and the rest of that batch are fetched again from the next peer; the bytes that the bad peer sent after the bad chunk are dropped. A `push_known` that fails (`Unavailable`, a chunk lost to a collection) is a local fault (`Fault::Here`): drop the writer, the get is a miss.
- On a peer fault (fetch fault, fetch deadline, damaged chunk, wrong count): `health.fault`, then take the next queued offer:
  - same `len` and same `chunks` → same `Copy`, same cursor ("keeps the chunks that are already in the writer");
  - another chunk list (two peers built other bytes for the key) → drop the writer, start a new `Copy` for that offer; the chunks already pushed are now in the store and come back through `local_len` (no refetch);
  - no queued offer and finds still running → wait for the next find answer (each is bounded by its own deadline);
  - nothing left → miss.
- "Ask the remaining peers at once": all admitted candidates are asked at the start, so no peer is left to ask later; skipped (breaker) peers stay out. If the planner wants a probe-only peer to be asked when all others failed, that is an extension, not required.
- `Fault::Here` (local fault) still ends the get at once (`fetch.rs:121`).
- The whole stage stays under `within(COPY_WAIT, ..)` (`fetch.rs:62`).
- Memory: still one batch (256 chunks) of fetched bytes; local chunks are no longer held in memory.

### Bound sentences (verifier text) and their tests

All on `VirtualClock` (`virtual_clock.rs`) with `MemTransport` (`mem.rs:688-757`).

| # | Sentence | Test (new, `tests/engine.rs`) |
|---|----------|------------------------------|
| B1 | A peer that does not answer a find adds at most its find deadline (≤ `FIND_WAIT`) to a get that asks it | Frozen find + no other peer: get is a miss at exactly `now == FIND_WAIT` (fresh peer). Frozen find + good peer: the hit comes at `now == 0` (no wait for the frozen one) |
| B2 | A peer that stops during a copy adds at most its fetch deadline; then the get goes on at once with the next offer (no new find) and keeps the chunks in the writer, or is a miss | Peer A answers batch 1 at once (virtual time 0, so its sample is 0 and its deadline becomes `clamp(4·0) = FETCH_FLOOR`), then freezes on batch 2; B offers the same list. Advance `FETCH_FLOOR`. Hit; `now == FETCH_FLOOR` exactly; `finds_of(B) == 1`; `fetched_of(B)` has no id of A's batch 1. Variant: A freezes on batch 1 (no sample): `now == FETCH_CEILING` |
| B3 | A slow fetch that ends before its deadline is no fault | Peer delays each fetch by 2 s on the clock. Batch 1: no sample, deadline `FETCH_CEILING` (10 s), answer at 2 s. Then avg 2 s → deadline `clamp(8 s)` = 8 s; each later batch at 2 s passes. Hit, no fault, no skip |
| B4 | No get stays in the peer stage longer than `COPY_WAIT` | One peer delays each fetch by 9 s, entry of 5+ batches. Deadline stays `clamp(4·9 s) = FETCH_CEILING` = 10 s, so no batch times out; the get is a miss at `now == COPY_WAIT` (30 s) (today's `a_copy_that_takes_too_long..`, `tests/engine.rs:942-957`, adapted) |
| B5 | After 3 faults in a row the peer is not asked until its skip ends | 3 gets with a frozen find (advance each deadline), 4th get: `finds_of(peer)` unchanged, `peers_skipped == 1`, no clock advance needed |
| B6 | A success resets the count | fault, fault, success, fault, fault → still asked |
| B7 | After the skip one get tests the peer; a fault there skips it again for twice as long | Advance `REST`; one find; fault → skip `2·REST`; advance `REST` → still skipped; advance `REST` more → asked |
| B8 | `Missing` is no fault | Today's `a_peer_that_has_just_removed_the_entry_does_not_rest` (`tests/engine.rs:1011-1020`) stays green |

Test support needed (Wave 0):
- `MemTransport` counts are global (`finds()`, `fetched()`, `mem.rs:712-720`). Add `finds_of(&PeerId)` and `fetched_of(&PeerId)`.
- `BadPeer` (`tests/engine.rs:875-911`) can only answer at once or freeze for ever. Add a `ScriptedPeer` that wraps a real engine (`PeerService`) and the test clock, with a script per call: `Answer`, `Freeze`, `Delay(Duration)` (sleeps on the `VirtualClock`), `Fail(Error)`, and "freeze from fetch call N".
- Timing: wait for `clock.pending(n)` before each `advance`, as current tests do (`tests/engine.rs:920-939`).

## Q5. Stats lines

The phase 13 pattern for direct mode: counters in `DirectCounters` (slicecache-sccache), read by `slicecache stats` through `LateCache::stats` (`late_cache.rs:84-100`) and by the fork through the **sync** `PreprocessorCacheStorage::direct_stats()` (`third_party/sccache/src/cache/storage.rs:263-271`; impl `slicecache-sccache/src/lib.rs:599-601`), with a zero baseline in the server (`server.rs:1340-1375`). Engine counters (for example `bad_chunks`) reach `slicecache stats` only through the async `Cache::stats()` (`engine.rs:499-540`), and the fork shows none of them today.

The engine is opened lazily (`LateCache::start`, `sccache_main.rs:218-223`), so the fork needs a counter handle that exists before the engine. Recommended:
- `crates/slicecache-core`: new `pub struct PeerCounters(Arc<..atomics..>)` (`timeouts`, `faults`, `skipped`, `switches`), `Clone`, created at the composition root and given to the engine through a new `Parts` field (`engine.rs:39-54`); `fetch.rs` adds to it; `Engine::stats` copies it into `Stats`.
- `crates/slicecache-api/src/lib.rs`: `Stats` gets `#[serde(default)] pub peer_timeouts: u64`, `peer_faults`, `peers_skipped`, `peer_switches` (pattern of `lost_puts`, `lib.rs:472-479`).
- `crates/slicecache/src/lib.rs` `stats_text` (`lib.rs:151-197`): under "Peers" (`lib.rs:188-189`) add lines, for example `line("peer timeouts", ..)`, `line("other peer faults", ..)`, `line("skipped by the breaker", ..)`, `line("switched to another peer", ..)`. The label column is 23 characters (`{label:<23}`, `lib.rs:153`); longer labels still get a blank.
- `crates/slicecache/src/daemon.rs` `engine(..)` (`daemon.rs:128-152`) and `crates/slicecache/src/sccache_main.rs` `open(..)` (`sccache_main.rs:245-256`): take a `PeerCounters` from the caller; `sccache_main` creates one next to `DirectCounters` (`sccache_main.rs:206`) and gives a clone to `SccacheStorage::new` (`sccache_main.rs:231-242`).
- Fork: `third_party/sccache/src/cache/storage.rs` new `PeerStats` (like `DirectStats`, `storage.rs:65-93`, with `since`) and `fn peer_stats(&self) -> Option<PeerStats> { None }`; forward in `cache/readonly.rs:107` and `cache/multilevel.rs:881` style; `server.rs`: `ServerStats` fields `peer_timeouts`, `peers_skipped` (plain counts, not per language), the `AddAssign` destructure (`server.rs:2112-2135`, it lists every field on purpose), `Default`/constructor (`server.rs:~3584`), baseline + `since` as for direct (`server.rs:1340-1375`), and `set_stat!(stats_vec, self.peer_timeouts, "Peer timeouts")`, `set_stat!(.., "Peers skipped by breaker")` near `server.rs:2280-2310`.
- `crates/slicecache-sccache/src/lib.rs`: `SccacheStorage` keeps the `PeerCounters` and implements `peer_stats`.
- `third_party/sccache` is a git submodule outside the workspace (`Cargo.toml:13-14`): the fork change is a commit in the submodule, then a submodule bump here (as phase 13 did).
- Tests with a full `Stats` literal must add the fields: `tests/engine.rs:~484`, `slicecache-sccache/src/lib.rs:~1391`.
- Docs: `docs/cpp.md:204-212` has the direct-mode mapping table; add a small "Peer lines" table (slicecache label | `--show-stats` label) there or in `docs/setup.md`.

## Q6. Regression: no peer find for `sccache-direct`

`LocalDirect::candidates` returns `[]` for `DIRECT_NAMESPACE` (`daemon.rs:200-211`), and a unit test checks that (`daemon.rs:377-386`). The missing piece is an engine-level test: in `daemon.rs` tests, start an `Engine` with `Parts.peers = LocalDirect::new(AskAllPeers(transport))` over a `MemTransport` with one connected peer that has the entry in both namespaces; `get(key_in(DIRECT_NAMESPACE, ..))` → `None` and `transport.finds() == 0`; `get(key_in("sccache", ..))` → `Some` and `finds() == 1`. This fails if `fetch.rs` ever stops using `PeerLookup` (for example a failover "ask the remaining peers" that reads `transport.connected()` directly).

## Q7. Connections (owner additions)

### (a) One duplex connection: confirmed
- request-response registers **inbound** connections like outbound ones: `handle_established_inbound_connection` → `preload_new_handler(.., None)` (`libp2p-request-response-0.30.0/src/lib.rs:768-786`), which pushes the connection into `self.connected` (`lib.rs:744-757`).
- `send_request` picks any connection of the peer in `connected`: `let ix = (request.request_id.0 as usize) % connections.len();` (`lib.rs:566-585`). It dials only when there is none (`lib.rs:438-467`).
- Both sides accept requests: `ProtocolSupport::Full` (`node.rs:103`). `on_call` asks `swarm.is_connected` (both directions) and never dials (`node.rs:326-334`); `dial_peer` skips a connected peer (`node.rs:370-374`).
- Existing evidence: `peers_exchange_over_quic_and_over_tcp_in_both_directions` (`tests/node.rs:158-171`): only `b` has a target (`b.look_at`), yet `check_exchange(&b, &a)` lets `a` ask `b`. Add an assert that `a` dialed nothing: a test-only `Node::connections()` count (or count `ConnectionEstablished` with `endpoint.is_dialer()`), expecting 1 connection on each side.

### (b) Keep-alive
- QUIC: `node.rs` uses `.with_quic()` with the default config (`node.rs:119`). Default: `handshake_timeout: Duration::from_secs(5)`, `max_idle_timeout: 10 * 1000`, `keep_alive_interval: Duration::from_secs(5)` `[VERIFIED: libp2p-quic-0.14.0/src/config.rs:91-94]`, applied as `transport.keep_alive_interval(Some(keep_alive_interval)); transport.max_idle_timeout(..)` `[VERIFIED: config.rs:149-150]`. So an idle QUIC connection sends a packet every 5 s, which keeps a NAT UDP mapping open (UDP NAT timeouts are usually 30 s or more `[ASSUMED]`), and a peer that goes silent (sleep, cable) is closed after 10 s.
- The swarm does not close idle connections: `with_idle_connection_timeout(Duration::from_secs(u32::MAX.into()))` `[VERIFIED: node.rs:123-125]`.
- **Gap, TCP:** `libp2p-tcp` 0.45 sets no keep-alive (its `Config` has `ttl` and `nodelay` only, `libp2p-tcp-0.45.0/src/lib.rs:59-61,141-142,206-214`), and yamux sends no ping on an idle connection: "Note `next_ping` does not register a waker and thus if not called regularly (idle connection) no ping is sent." (`yamux-0.14.1/src/connection.rs:404-406`). A NAT or firewall can drop an idle TCP connection silently. The next request then waits until `REQUEST_TIMEOUT` (40 s), which closes the connection (`node.rs:527`). PEER-03 deadlines bound the get, but the peer counts a fault and stays useless until then.
- **Fix:** add `ping: libp2p::ping::Behaviour` to `Behaviour` (`node.rs:62-66`). libp2p says "It is up to the user to implement a health-check / connection management policy based on the ping protocol" `[CITED: docs.rs/libp2p-ping/0.48.0]`, The `ping::Event` has `peer`, `connection` and `result: Result<Duration, Failure>` `[VERIFIED: libp2p-ping-0.48.0/src/lib.rs:87-94, crate downloaded from static.crates.io this session]`, and `Failure` is `Timeout`, `Unsupported` or `Other { error }` `[VERIFIED: libp2p-ping-0.48.0/src/handler.rs:90-99]`. Defaults: `timeout: Duration::from_secs(20)`, `interval: Duration::from_secs(15)` `[VERIFIED: handler.rs:65-66]`. **Rule:** close the connection (`swarm.close_connection(connection)`) on `Failure::Timeout` and on `Failure::Other` (an I/O error of the ping stream); **never** on `Failure::Unsupported`. An installed 0.6.0 peer has no ping protocol: its handler reports `Unsupported` once and then goes inactive (`handler.rs:200-205, 240-251`), so the connection to an old peer stays as today (without ping). Set the values explicitly (interval 15 s, timeout 10 s, both well under `REQUEST_TIMEOUT`). Ping traffic must **not** count as use for the idle rule below.

### (c) Re-dial speed today
- On the last connection's close, the member is removed (`node.rs:463-475`); nothing dials. The discovery loop sends targets every `ROUND` (`pub const ROUND: Duration = Duration::from_secs(5);`, `node.rs:32`; loop `node.rs:192-207`), and `on_round` dials each listed target (`node.rs:345-367`). So the re-dial comes within 0-5 s plus the dial, **and only if a discovery still lists the peer**. A peer that only dialed us (we have no target for it) is never dialed by us; until it dials again, our gets do not ask it (candidates are `members`, `peers.rs:9-12` → `node.rs:245-247`).
- **Fix (both sides, one rule):** keep `addresses: HashMap<PeerId, Vec<Multiaddr>>` in `Task`, filled from targets with a peer id, from `known` (address → peer, `node.rs:302`), from outbound connection endpoints, and from the `send_back_addr` of inbound connections. Both transports dial from the listen port by default, so an inbound remote address is usually the peer's listen address on a LAN: QUIC dials through an eligible listener socket when `PortUse::Reuse` (`libp2p-quic-0.14.0/src/transport.rs:264-285`), and libp2p-tcp binds a dial socket to the listen port for `PortUse::Reuse` (`libp2p-tcp-0.45.0/src/lib.rs:185-217, 281-297`) `[VERIFIED: code path]`; behind a NAT it is not dialable `[ASSUMED]`. On the close of a member's last connection, **for any reason**, keep the member in `members` as **dormant** (do not remove it, do not dial at once). The next call to it dials on demand (below); only a failed dial removes it. `on_round` must skip dormant members in `dial_peer` (`node.rs:370-374`), or each `ROUND` would undo an idle close. This replaces "dial at once when the connection closes": a dial on demand costs one dial in the next get that needs the peer, inside its find deadline, and it does not fight the idle close of the other side.

### Idle close and LRU (owner)

What libp2p 0.57 offers:
- **Idle timeout:** `SwarmConfig::with_idle_connection_timeout` closes a connection that has had no active stream and no handler keep-alive for that time (`libp2p-swarm-0.48.0/src/lib.rs:1495-1510`). Its timer is real time, not our `Clock`.
- **Limits:** `connection_limits` can cap established connections in total, per peer, per direction (`libp2p-connection-limits-0.7.0/src/lib.rs:201-226`); over the cap it **denies** the new connection (`check_limit`, `lib.rs:117`). No eviction.
- **Close one:** `Swarm::close_connection(ConnectionId)` → `start_close` sends `Command::Close` to the connection task (`libp2p-swarm-0.48.0/src/lib.rs:646-663`; `connection/pool.rs:192-201`); `disconnect_peer_id` closes all of a peer (`lib.rs:639-644`).
- **In-flight requests on close:** request-response fails each of them: outbound → `OutboundFailure::ConnectionClosed`, inbound → `InboundFailure::ConnectionClosed` (`libp2p-request-response-0.30.0/src/lib.rs:658-700`). In `node.rs` that becomes `Error::Unavailable` for the caller (`node.rs:512-522`), and the other side's get gets the same. **So close only a connection with no request in flight in either direction.**

Design (own code in `Task`, on the injected clock):
- Track per member peer: `last_use` (set in `on_call` and in `on_request` for `Find`/`Fetch`, not for `Hello` or ping) and `in_flight` (outbound `waiting` entries of the peer + inbound requests being served, decremented in `reply` and on failures).
- **Idle close:** each `ROUND` tick (the discovery loop already wakes `Task` with `targets`, `node.rs:321`), close every member connection with `in_flight == 0` and `now - last_use >= IDLE_CLOSE`, if its addresses are known (a peer we cannot dial again stays open).
- **The other side of a close.** When A closes, B sees a plain `ConnectionClosed` of its member A. By the rule above, B keeps A dormant and dials on demand with the addresses it has (targets, or A's `send_back_addr`). If B has no address for A at all (A only dialed B, through a NAT), B cannot ask A until A dials again (A's next miss asks all members and dials B). That is the one case where a close can cost a miss on the other side. To avoid it, A closes a connection by its idle/LRU rule only when A itself dialed that connection or both sides list each other in discovery; A cannot know B's list, so the simple rule is **only the dialer of a connection may idle-close it**. Open Question 6. Proposed `IDLE_CLOSE` = 15 min (longer than a gap between build steps; shorter than common TCP NAT timeouts `[ASSUMED]`).
- **LRU cap:** on `ConnectionEstablished` of a member when open member peers > `MAX_OPEN_PEERS` (proposed 64), close the least recently used peer with `in_flight == 0` and `now - last_use >= MIN_IDLE_FOR_EVICTION` (proposed 60 s, so a peer the current build uses is never evicted). If none qualifies, keep the new one (soft cap). Keep `connection_limits::with_max_established(Some(256))` as the hard abuse limit.
- **Dormant members:** a member closed by our idle/LRU rule stays in `members` (so `connected()` and `AskAllPeers` still name it) and is marked dormant. `on_call` for a dormant member (not `is_connected`) uses `send_request_with_addresses(peer, request, addresses)`: request-response queues the request, dials, and sends it on the new connection (`libp2p-request-response-0.30.0/src/lib.rs:444-467, 744-757`); a failed dial gives `OutboundFailure::DialFailure` (`lib.rs:704-735`) → remove from `members`, count a fault. On the new connection the member sends no `Hello` (`node.rs:457-461` only for non-members); each request carries its proof (`node.rs:213, 552-557`).
- **A close must not be a fault:** a request that races our own close comes back as `ConnectionClosed`. In `Task`, re-send it once (dial on demand) before answering the caller with an error.
- **Find deadline vs dial:** `PeerHealth` uses the ceiling (`FIND_WAIT`, 1 s) when the estimate is older than `IDLE_CLOSE`, so the first find after an idle close has room for the dial.
- **Thrash risk:** `AskAllPeers` asks every member on every miss. With more members than `MAX_OPEN_PEERS`, each miss dials the dormant ones and evicts others. Open Question 4.

Tests:
- Pure unit tests of a `Lifetimes` helper (last use, in flight, which to close) with plain `Duration`s: idle close only when nothing is in flight; LRU picks the oldest idle; a peer used within `MIN_IDLE_FOR_EVICTION` is never picked; soft cap.
- Loopback integration in `tests/node.rs` with a `VirtualClock` given to `Node::start` (`node.rs:92-97`): connect a and b, advance `IDLE_CLOSE + ROUND` (let the discovery loop tick; it sleeps on the clock, `node.rs:204`), assert the connection count drops to 0 while `members` still has the peer; then `b.find(&a, ..)` succeeds (one new dial). The swarm's own timers stay real time; QUIC's 10 s idle never fires while connected loopback peers ping.
- A test that a closed TCP-only connection is found by ping: needs real time (ping interval); mark it slow or test only that a `ping` failure event leads to `close_connection` with a unit seam.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Keep a linked chunk for the collector | A side list of chunk ids, or a re-put | SliceFS `put_node` → `pin` (already runs at each node put) | The collector protocol (round, `see`, `saved`, renew) already handles it |
| Chunk integrity on read | A hash on our side of local chunks | SliceFS read check (`check_copied`) | It also handles bad copies and refresh |
| Queue a request until a dial ends | Own dial + retry queue | `send_request_with_addresses` | request-response queues and flushes on connect |
| Dead-connection detection | Own heartbeat request | `libp2p::ping` + close on `Err` | Standard, runs on every connection |
| Virtual time | `tokio::time::pause` | `VirtualClock` + `Clock::sleep` | The project rule; all deadlines already use `within` on `Clock` (`fetch.rs:217-223`) |

## Common Pitfalls

### Pitfall 1: A failed pin makes the current handle stale
**What goes wrong:** `Missing` from a node put goes through `Handle::write`, which marks the handle stale (`lib.rs:73-79`); the next write reopens and loses all unsynced lazy puts. **Avoid:** map `Missing` on the copy path to a non-stale `Unavailable`. **Test:** SliceFS adapter test: link by id, run a collection that deletes the chunk's pack, `finish` → error, and `store.epoch()` is unchanged after a following `begin` (only the collection's own reopen).

### Pitfall 2: Trusting `contains` after a collection
**What goes wrong:** the index of the post-collection handle still lists deleted packs (`writer.rs:1183-1186, 1844-1858`). **Avoid:** `local_len` reads, and any read error means "fetch it". **Test:** after a collection that removed the only blob with chunk X, a copy of an entry with X fetches X from the peer and is a hit (what the SliceFS read returns there, `Missing` or an I/O error, is `[ASSUMED]`; the rule makes both a fetch).

### Pitfall 3: Serving a root whose chunks a collection can delete
**What goes wrong:** skipping `open_checked` for a blob of an old epoch. **Avoid:** serve only when `store.epoch() == blob.epoch` before and after the open. **Test:** copy, `begin_collect` before the serve (MemStore `reopen` stands for it), the get is a miss, never a broken body.

### Pitfall 4: Different chunk lists for one key
**What goes wrong:** going on in the same writer with an offer of other bytes gives a root that no peer has and a length mismatch. **Avoid:** compare `len` and `chunks` before reuse. **Test:** A and B offer different bytes for the key; A freezes mid-copy; the hit has B's bytes exactly.

### Pitfall 5: A close or a dial counted as a peer fault
**What goes wrong:** idle/LRU close, or the dial after it, trips the breaker for a healthy peer. **Avoid:** retry once on `ConnectionClosed`; ceiling deadline for a stale estimate. **Warning sign:** "peer timeouts" grow after quiet periods.

### Pitfall 6: `bad_chunks` stays 0 in a fault-injection run
From Pitfall 18: the injection did not reach the new path. **Test:** inject a wrong chunk in the first batch, the last batch, and for a chunk that is also local but damaged here; each case `bad_chunks > 0` only for peer bytes, and the get is a hit from the good peer or a miss.

### Pitfall 7: Background commit errors hidden
**What goes wrong:** the spawned immediate copy commit fails and nobody sees it. **Avoid:** warn line + `errors` counter; update the doc of `Stats::errors` (`api/src/lib.rs:445-447`).

## Code Examples

### Deadline on the injected clock (existing pattern)
```rust
// Source: crates/slicecache-core/src/fetch.rs:217-223
async fn within<T>(&self, d: Duration, call: impl Future<Output = Result<T>>) -> Result<T> {
    match select(pin!(call), self.parts.clock.sleep(d)).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err(Error::Unavailable("no answer in time".into())),
    }
}
```
Use it for each `transport.fetch` with `health.fetch_deadline(peer, now)`. To count timeouts apart from other faults, return a distinct marker (for example a private `Timeout` enum around `Error`), not a string match.

### SliceFS link by id (existing pattern)
```rust
// Source: crates/slicecache-store-slicefs/src/lib.rs:394-398 (today, with a put)
self.handle.write(|store| {
    let id = store.put(chunk)?;
    file.push_chunk(store, id, len as u64)
})?;
// push_known (proposal): no put; pin happens at the node put inside push_chunk/finish
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| v1.2 note: `ChunkStore::has_chunk` via SliceFS `contains` (ARCHITECTURE 4.4.2) | verified read + link by id with pin at node put | this research | `contains` is index-only and stale after a collection; pin takes bad copies |
| v1.2 note: `PeerHealth` behind `PeerLookup` (4.5) | `PeerHealth` inside `Engine` (CONTEXT) | CONTEXT 2026-12-29 | `AskAllPeers` stays a plain lookup |
| Pitfall 18: "a contains check without a lease can lose a chunk" | The pin at the node put is the lease; only the check-to-node window remains, and it ends as a miss | this research | Re-put not needed for safety |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | UDP NAT mappings last 30 s or more, so a 5 s QUIC keep-alive keeps them | Q7 (b) | Idle QUIC connections drop behind strict NATs; ping and re-dial cover it |
| A2 | (resolved: ping defaults read in the downloaded 0.48.0 crate) | — | — |
| A3 | Common TCP NAT idle timeouts are longer than 15 min | Q7 idle close | Dead TCP connections between uses; ping covers it |
| A4 | Proposed constants (FIND_FLOOR 250 ms, FETCH_FLOOR 1 s, FETCH_CEILING 10 s, x4, EWMA 1/4, cap 10 min, IDLE_CLOSE 15 min, MAX_OPEN_PEERS 64, MIN_IDLE_FOR_EVICTION 60 s) | Q4, Q7 | Too short → false faults on WAN; too long → longer stalls. Fixed in code, cheap to change |
| A5 | OS default TCP keep-alive is about 2 h | Alternatives | None (not used) |
| A6 | The SliceFS read path checks the hash of every object it returns (seen by grep of `check_copied` → `pack::check_into(.., store.hasher, &ids[i], ..)`, not read in full) | Q1, Q2 | If a read path skipped the check, `local_len` would need our hash; a SliceFS test can confirm |
| A7 | The inbound remote address (`send_back_addr`) is the peer's listen address on a LAN (port reuse, code path read), but not behind a NAT | Q7 | Behind a NAT the other side cannot dial back after a close; rule "only the dialer idle-closes" covers it |

## Open Questions

1. **RESOLVED (owner, 14-CONTEXT.md "Owner decisions after research": the read path; implemented by plan 14-05).** **Read local chunks or not (differs from the autonomous CONTEXT item "[Chunks already here]", "with no read").**
   - What we know: a bare `contains` can be stale after a collection, but the failed pin refreshes the index, so that costs one miss, not more (once the "no stale handle" mapping is in). The real difference is a damaged local chunk: `contains` says yes and a pin takes a bad copy (`bad_copies.rs:13`), so with no read the chunk is not checked in this copy. The locked PEER-01 decision skips `open_checked` because "each chunk was checked by its hash when it came in"; with no read that is false for local chunks, and a damaged one breaks the body after its first byte (today it is a miss, and the chunk is fetched again from the peer, `tests/engine.rs:864-872`).
   - What the planner follows: the **read path** (`local_len` reads and checks; no hash on our side, no put, no bytes kept). It is the only path that keeps both locked PEER-01 decisions true. Put a `checkpoint:decision` for the owner before the adapter task; if the owner picks "no read", only `local_len` changes (to `contains`), and the get after a copy must then keep a check of the linked chunks.
2. **RESOLVED (plan 14-05 Task 2 files the issue at o2alexanderfedin/slicefs, after a duplicate check, and records its URL).** **SliceFS follow-up text.** One issue: "public `ChunkStore::pin(&ObjectId)` and `put` with a caller-checked id". Owner files it.
3. **RESOLVED (plan 14-06 Task 2: accepted; a comment at the spawn says why no immediate-mode pending map is added).** **Immediate copies and a concurrent second get** copy twice (cheap). Accept, or add a small in-flight map keyed by `EntryKey` that lets the second get wait for the first copy (single-flight). Recommendation: accept for this phase.
4. **RESOLVED (plan 14-04: `MAX_OPEN_PEERS` = 64 as a soft LRU cap, hard limit 256; a subset lookup per key stays future work).** **Large groups vs `AskAllPeers`.** With more members than `MAX_OPEN_PEERS`, every miss dials dormant members. Recommendation: cap 64 (above expected group sizes); a subset lookup per key is future work.
5. **RESOLVED (plan 14-01: `slicecache stats` lines "peer timeouts", "other peer faults", "peers skipped by breaker", "switched to another peer"; plan 14-03 gives the `--show-stats` lines).** **Stats line wording.** Proposed `slicecache stats`: "peer timeouts", "other peer faults", "skipped by the breaker", "switched to another peer"; `--show-stats`: "Peer timeouts", "Peers skipped by breaker". Owner may trim.
6. **RESOLVED (owner, 14-CONTEXT.md "Owner decisions after research": either side may close; implemented by plan 14-04).** **Who may idle-close.** Recommended: only the side that dialed a connection closes it by the idle/LRU rule, so the other side (which may have no address to dial back, for example behind a NAT or with a one-sided static list) never loses a member through a close. Cost: a machine that is only dialed (never dials) keeps its connections until the dialer closes them. The owner may prefer "either side closes"; then a one-sided config can cost a miss on the other side until the next dial.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo / rustc | build, tests | ✓ | 1.100.1 | — |
| SliceFS v2.9.2 checkout | adapter build (read-only) | ✓ | `b09850e` | — |
| libp2p-ping source | `ping` feature | not in local registry yet; on crates.io | 0.48.0 | `cargo fetch` (network) |
| cargo-nextest | faster tests | ✗ (not found) | — | `cargo test` |
| Peer VMs `slicecache-a`, `slicecache-b` | optional real-LAN check | not probed | — | skip; no timed builds needed |

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust built-in tests (`#[test]`, `#[tokio::test]`) |
| Config file | none |
| Quick run command | `export PATH=$HOME/.cargo/bin:$PATH; RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/target nice -n 15 cargo test -p slicecache-core` |
| Full suite command | same prefix, `cargo test --workspace --locked -j 4` (CI: `.github/workflows/rust.yml:55`). The fork is a git submodule outside the workspace (`Cargo.toml:13-14` `exclude = ["third_party"]`): `cd third_party/sccache && cargo test --lib --locked -j 4` (CI `rust.yml:102`); a fork change needs its own commit in the submodule and a submodule bump |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| PEER-01 | lazy copy is a hit before its sync | integration (mem) | `cargo test -p slicecache-core --test engine a_lazy_peer_copy_is_a_hit_before_its_sync` | ✅ |
| PEER-01 | immediate copy is a hit before its sync; index entry after release | integration (mem) | `... --test engine an_immediate_peer_copy_is_a_hit_before_its_sync` | ❌ Wave 0 |
| PEER-01 | copy served with one window (MemStore `read_bytes` ≤ WINDOW before first body poll) | integration (mem) | `... --test engine a_copy_is_served_without_a_full_read` | ❌ |
| PEER-01 | epoch change between copy and serve → miss, never broken body | integration (mem) | `... --test engine a_copy_of_an_old_epoch_is_not_served` | ❌ |
| PEER-02 | per copy: local chunks 1 read 0 hash 0 put; fetched 1 hash | integration (mem counters) | `... --test engine a_copy_reads_each_local_chunk_once_and_hashes_each_fetched_chunk_once` | ❌ |
| PEER-02 | bad chunk still rejected and counted on the new path (first, last batch, damaged local) | integration (mem) | `... --test engine wrong_answers_are_not_stored_and_the_next_peer_is_tried` (extend) | ✅ extend |
| PEER-02 | SliceFS: link by id kept by a collection, or copy fails; handle not stale | unit (adapter, tempdir) | `cargo test -p slicecache-store-slicefs a_linked_chunk_survives_a_collection_or_the_copy_fails` | ❌ |
| PEER-02 | SliceFS: a chunk that a collection removed is not linked; `local_len` gives `None` and the copy fetches it | unit (adapter) | `cargo test -p slicecache-store-slicefs a_collected_chunk_is_fetched_not_linked` | ❌ |
| PEER-02 | SliceFS: a failed link (`Missing` at a node put) does not make the handle stale (no reopen, lazy puts kept) | unit (adapter) | `cargo test -p slicecache-store-slicefs a_lost_link_does_not_reopen_the_store` | ❌ |
| PEER-02 | SliceFS: put counts (`SliceFs::put_counts`, engine.rs:697) do not grow for linked chunks | unit (adapter) | `cargo test -p slicecache-store-slicefs a_known_chunk_is_linked_not_put` | ❌ |
| PEER-03 | B1-B8 bound sentences | integration (virtual clock) | `... --test engine peer_health` (group by name prefix) | ❌ |
| PEER-03 | PeerHealth unit: EWMA, clamp, trip, doubling, cap, probe | unit | `cargo test -p slicecache-core health::` | ❌ |
| PEER-03 | stats lines present in `slicecache stats` text and JSON | unit | `cargo test -p slicecache stats_text` | ❌ |
| PEER-03 | `--show-stats` lines and zero baseline | unit (fork) | `cd third_party/sccache && cargo test --lib peer_stats` | ❌ |
| PEER-03 | direct namespace: no find | integration (daemon tests) | `cargo test -p slicecache --lib a_direct_miss_sends_no_find_to_a_peer` | ❌ |
| Owner (a) | one connection, both directions | integration (loopback) | `cargo test -p slicecache-net-libp2p --test node one_connection_carries_requests_both_ways` | ❌ (extend existing) |
| Owner (c)/idle | idle close keeps member; next find dials once | integration (loopback + VirtualClock) | `... --test node an_idle_member_is_closed_and_dialed_again_on_use` | ❌ |
| Owner LRU | LRU picks oldest idle, never in-flight | unit | `cargo test -p slicecache-net-libp2p lifetimes::` | ❌ |

### Sampling Rate
- **Per task commit:** the crate of the task (`-p slicecache-core`, or `-p slicecache-store-slicefs`, or `-p slicecache-net-libp2p`).
- **Per wave merge:** `cargo test --workspace -j 4` under `nice -n 15`.
- **Phase gate:** full suite green, clippy clean (`cargo clippy --workspace --all-targets --locked --no-deps -- -D warnings`, as CI `rust.yml:34`), before `/gsd-verify-work`.

### Wave 0 Gaps
- [ ] `mem.rs`: `MemTransport::finds_of`, `fetched_of`; `MemStore` counters `chunk_reads`, `hashes`, `links`; `MemStore` `local_len`/`push_known` impl.
- [ ] `tests/engine.rs`: `ScriptedPeer` (answer / freeze / delay on the clock / fail / freeze from call N).
- [ ] `slicecache-core/src/lib.rs`: export new constants (`FETCH_CEILING`, `FETCH_FLOOR`, `FIND_FLOOR`, `REST_CAP`).
- [ ] `tests/node.rs`: a `connections()` test hook on `Node` (test-only) and a `VirtualClock` machine helper.
- [ ] `Engine::settled()` (test hook) and `settled()` calls in the immediate-mode peer tests listed in Q3 5a.
- [x] Owner checkpoint before the adapter task: read path vs no-read path (Open Question 1), and who may idle-close (Open Question 6). Answered in 14-CONTEXT.md; no checkpoint in the plans.

## Security Domain

### Applicable ASVS Categories
| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | yes (peers) | Group-key proof per request (`node.rs:552-557`), unchanged; a dial on demand still sends proofs |
| V3 Session Management | no | — |
| V4 Access Control | yes | `LocalDirect` keeps direct entries local (`daemon.rs:200-232`) |
| V5 Input Validation | yes | offer length ≤ `max_entry_bytes` (`fetch.rs:135-138`), chunk size 1..max (`lib.rs:414-420`), count checks (`fetch.rs:155-164`), our hash before store |
| V6 Cryptography | yes | BLAKE3/SHA-256 via SliceFS hasher; no new crypto |

### Known Threat Patterns
| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Peer sends wrong bytes | Tampering | Hash before store (`push_chunk`), `bad_chunks`, fault in `PeerHealth` |
| Peer answers slowly forever (slowloris) | DoS | Per-call deadlines, breaker, `COPY_WAIT` |
| Peer offers other chunk lists to stall failover | DoS | New writer only on another list; every step under `COPY_WAIT` |
| Connection exhaustion | DoS | `MAX_PENDING`, `MAX_UNPROVEN`, per-peer 4, hard `with_max_established` |
| Idle-close used to force re-dials | DoS | Close only by our own rule; dial failure removes the member |

## Sources

### Primary (HIGH confidence, read this session)
- slicecache at `243238a`: `crates/slicecache-core/src/{fetch,engine,commit,evict,mem,peers,virtual_clock}.rs`, `tests/engine.rs`; `crates/slicecache-api/src/lib.rs`; `crates/slicecache-store-slicefs/src/{lib,collect}.rs`; `crates/slicecache-net-libp2p/src/{node,wire}.rs`, `tests/node.rs`; `crates/slicecache/src/{lib,daemon,late_cache,sccache_main}.rs`; `crates/slicecache-sccache/src/lib.rs`; `third_party/sccache/src/{server.rs,cache/storage.rs}`; `docs/cpp.md`.
- SliceFS `b09850e` (v2.9.2): `chunk-store/src/{engine,file}.rs`, `storage-engine/src/{writer,bad_copies}.rs`.
- Registry sources: `libp2p-request-response-0.30.0/src/lib.rs`, `libp2p-swarm-0.48.0/src/{lib.rs,connection/pool.rs}`, `libp2p-quic-0.14.0/src/config.rs`, `libp2p-tcp-0.45.0/src/lib.rs`, `yamux-0.14.1/src/connection.rs`, `libp2p-connection-limits-0.7.0/src/lib.rs`, `libp2p-0.57.1/Cargo.toml`.
- crates.io API: `libp2p-ping` 0.48.0.

### Secondary (MEDIUM)
- docs.rs `libp2p-ping` 0.48.0 index (health-check policy sentence; build of the page failed, no defaults shown).

### Tertiary (LOW)
- NAT timeout figures, TCP smoothing constants (training knowledge, see Assumptions).

## Metadata

**Confidence breakdown:**
- SliceFS safety (Q1, Q2): HIGH for the call chain and the stale-index and bad-copy facts; MEDIUM for "read checks hashes" (grep only, A6).
- PEER-01 design: HIGH for the code facts; MEDIUM for the design (needs the planned tests).
- PeerHealth constants: MEDIUM/LOW (discretion; fixed in code).
- libp2p facts: HIGH (source read); keep-alive NAT behavior LOW.

**Research date:** 2026-12-29
**Valid until:** 2027-01-28 (or the next SliceFS pin change)
