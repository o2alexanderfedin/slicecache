# Phase 17: Peer-Shared Manifests - Research

**Researched:** 2027-01-02 (night: code read only; no build, no test, no script, no measurement)
**Domain:** sccache fork direct mode (preprocessor cache entries), slicecache engine peer get, untrusted input
**Confidence:** HIGH for the code paths (read with line numbers); MEDIUM for the proposed bounds (values are [ASSUMED]); LOW for the real-build numbers (need the D-15 run)

**Companion:** `17-DESIGN.md` (the design note of D-01). It has the file:line evidence for each question. This file gives the planner the stack, the plan split, the tests and the risks. Each plan must cite `17-DESIGN.md`.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

### Design note first
- **D-01:** The research step writes a design note on merge and trust (`17-DESIGN.md`, or a section of `17-RESEARCH.md`) before any plan. Each plan cites it. It must answer with code evidence: where a received entry goes, how it merges, what a crafted entry can and cannot do, and why each rule below keeps "no wrong object".

### When a machine asks its peers (get only, never push)
- **D-02:** A direct get asks the peers only when the local store has no entry for the direct key (the engine's normal get path: local miss, then the Phase 14 find and copy with its adaptive deadlines and breaker). There is no push, no announce and no put to a peer. A put of a direct entry stays local; a test shows that a direct put sends no message to any peer.
- **D-03:** The `LocalDirect` wrap in `crates/slicecache/src/daemon.rs` (D-23 of Phase 13, test `tests/peers.rs` line 286) changes: peers are asked for direct keys (`candidates`), and peers are offered direct entries (`offer`). The D-23 test is turned around: B gets A's direct entry on a get. Keep one place (the composition root) that decides this.
- **D-04:** A key that verify mode removed on this machine is never asked of peers: the `removed` set of `slicecache-sccache` answers "no entry" before any get, and a stored tombstone is a local hit (so no peer ask). A test shows that a removed key sends no find to a peer.
- **D-05:** No new setting (Phase 14 rule: a config key is a public contract). `direct_mode = false` stops direct entries, so also their sharing. — **Reversibility:** reversible — a setting can be added later if the owner wants local direct mode without peer entries.

### Merge
- **D-06:** Merge in the fork, as stock sccache and ccache do: when a lookup of a read entry (local, or copied from a peer) finds no matching result, the compile runs the preprocessor and adds its new result to the entry that it read, instead of a new empty entry (today `c.rs` makes `PreprocessorCacheEntry::new()` each time, review 13 IN-04). The bounds of the fork stay: more than 100 results or 10,000 file infos means "start over" with the new result only; a merged entry must pass `within_bounds`. An entry that `read` refused is not merged (start from empty).
- **D-07:** The storage (`slicecache-sccache` `put_preprocessor_cache_entry`) accepts an entry with more than one result. It waits in the pending map only for the new result key (the one that the compile stores now). The rule "a direct entry never names a result that is not stored" becomes a speed rule, not a correctness rule, because of D-09. IN-04's test changes with it. The storage cannot tell from the entry which result is new, so the fork's storage trait call (`put_preprocessor_cache_entry`) must give the new result key too (a trait change in the fork; the research names the exact signature).
- **D-08:** A received entry is stored by the engine copy under its key (the local store had none, D-02). Races (a local put and a copy of the same key at the same time) end with the last commit; the cost is a lost result, which is a later miss. Several peers with different entries for one key: the first offer is copied (Phase 14 order); the merge at the next local write keeps its results. The design note states this and a test shows "two machines, one key, both results findable after a merge" (Pitfall 15 test).

### Trust and "never a wrong object"
- **D-09 (new correctness rule):** (The research confirms from `c.rs` and `compiler.rs`, not only from the test name, under which key the object is stored after a direct hit with a missing result.) A direct hit whose result entry is missing or cannot be used goes to the preprocessor path, and the result is stored only under the key of the preprocessed text. Today the fork compiles and stores the object under the result key of the direct entry (`compiler.rs` test `a_direct_hit_whose_result_is_gone_compiles`). With entries from peers, that key is untrusted: a crafted key would make this machine store the object of one source under the result key of another compile. Change the rule for all direct entries (local ones too: after a copy, the store does not know where an entry came from). Test: a crafted entry that names a well-formed result key with no entry gives a preprocess, and nothing is stored under the crafted key.
- **D-10:** Structural checks of a received entry (each case has a test, at the fork level and, where the case goes through the store, at the peer level in `crates/slicecache/tests/peers.rs` or `slicecache-sccache`):
  - too many results (over 101), too many records (over 200,000): a miss (the fork's `read` refuses it today);
  - an entry over 16 MiB (`MAX_DIRECT_ENTRY`): a miss, and the engine checks the offer length of a peer against this limit before it fetches any chunk (a crafted 1 GiB offer costs no copy);
  - a bad result key (`../x`, wrong length, uppercase, not hex): a miss;
  - a well-formed result key with no entry: a preprocess (D-09);
  - a path that is not a regular file (FIFO, `/dev/zero`, a folder, a symbolic link to a FIFO): a miss, the file is not opened;
  - a very long path, a path with NUL, a folder index out of range in the stored folders or probes: a miss, never a panic;
  - an unknown `FORMAT_VERSION`, truncated bytes, a bincode length prefix that claims a very large size: a miss, with no large allocation (the research checks whether `bincode::deserialize` needs a byte limit);
  - the tombstone (`[0]`) from a peer: no entry.
  - the hash work that one entry can cause (Pitfall 7 item 3, "bounded time"): the entry names files by size, and the lookup hashes each file of that size. The design note either adds a bound (for example a cap on the total bytes that one lookup hashes, over which the lookup is a miss) or shows from code why the existing bounds (200,000 records, the digest memo) are enough.
  Every case is a miss or a verified preprocess, never a failed build and never a wrong object.
- **D-11:** A well-formed entry that names a wrong but existing result (a group-key holder can write one) cannot be found by a check on this machine. This has the same power as a wrong result entry, which any holder of the group key can already write today. It stays so until TRUST-01. The docs (`docs/cpp.md` direct-mode part and the sharing part of `README.md` or `docs/setup.md`) say: "Until signed entries ship (TRUST-01), each holder of the group key can write a direct entry that other machines use." Verify mode (`verify_direct`) checks every direct hit, also hits of entries from peers; the docs say so.
- **D-12:** Version safety: the fork's `FORMAT_VERSION` is in the direct key and in the value, so machines of different formats never share direct entries (a miss, no error). A test reads an entry of format 7 under a key: a miss. The design note confirms from code that every input that differs between machines and changes the preprocessed text (compiler digest, built-in include folders, env list of D-19, SDK) is in the direct key or checked on the hit.

### Cost of a peer ask (Pitfall 15)
- **D-13:** The peer ask on a direct miss runs before the preprocessor, one after the other (no parallel preprocess in this phase). Its cost is bounded by the Phase 14 adaptive find deadline (ceiling `FIND_WAIT` = 1 s) and the breaker. A virtual-clock test shows that a slow peer (answer after 900 ms) adds at most its find deadline to a direct miss, and that a skipped peer adds nothing. No negative memo in this phase.

### Stats
- **D-14:** New counters in `slicecache stats` and `sccache --show-stats` (same counters, Phase 13 pattern): `direct entries from peers` (direct gets that a peer copy served) and `direct entries refused` (read refused: bad format, bounds, result key). Exact names are Claude's discretion.

### Proof on real builds
- **D-15:** Criterion 1 is shown by counts on a real build, not by time: machine A fills abseil (direct mode on, default settings); machine B, with an empty store, builds the same commit with A as its only peer. B's stats show direct hits, `direct entries from peers` about the number of A's direct entries, and the compiles of those hits ran no preprocessor (a compiler wrapper or the log counts `-E` runs). Then the same with `verify_direct` on B: `verify_mismatches` = 0 and `verify_checks` about the number of entries. Use the OrbStack machines `slicecache-a` and `slicecache-b` through `scripts/measure/cmake-peer.sh peer` (a real second kernel and network, Phase 8 pattern), with a knob for direct and verify mode as in Phase 16 D8. If the machines are not there, two sandboxes on the Mac with loopback peers and different folders. `cmake-peer.sh` forwards only the variables listed in its header: the direct and verify knobs must be added to that list. By default B builds three times from the peer and then from its local store and with no cache; the plan cuts this to the builds it needs (for example `PEER_LOCAL=0 PEER_NOCACHE=0` and one run from the peer per mode), and it shows where `measure_gate` runs before the driver.
- **D-16:** Every build of this phase follows the Phase 16 D2 rules: `scripts/measure` `measure_gate EXPECT_MIN --no-wait` before it, never from 00:00 to 06:00, `-j 4` at nice 15, never the user's installed slicecache, store, config, `~/.cargo/config.toml` or sccache port 4226, `RUSTC_WRAPPER` and `SCCACHE_*` set explicitly per sandbox. A timed pair is not needed for the criteria; a plan adds one only with a reason and under the same rules.

### Claude's Discretion
- Counter and log line names; the exact order of plans; the test layout (follow Phases 13 and 14: fork unit tests, `slicecache-sccache` unit tests with the `Fake` cache, `crates/slicecache/tests/peers.rs` two-daemon tests, virtual-clock tests in `slicecache-core/tests/engine.rs`).
- Where the offer-length limit lives (a per-namespace limit given by the composition root to the engine, or a check in the peer lookup wrap); no global.
- Whether the "preprocess on a missing result" change (D-09) reuses the verify-mode code path of the fork.

### Deferred Ideas (OUT OF SCOPE)
- **Peer ask when a local entry exists but does not match ("changed").** After a pull that changes only headers, the direct key is the same and the local entry does not match, so this machine preprocesses; a peer may have the matching result. It needs a peer-only get that does not overwrite the local entry, and a merge of the copy. Measure the count of `direct misses: changed` on a team build first. Candidate for a later phase (owner decision).
- **Preprocess in parallel with the peer ask** (Pitfall 15 item 1) and a short negative memo (item 5): only if a measurement shows that the serial ask makes a cold build slower.
- **Verify by sample of peer entries at a higher rate** (Pitfall 7 item 5): needs the origin of an entry, which the store does not keep. Verify mode checks all hits today.
- **Signed direct entries** — TRUST-01.

### Precondition (from CONTEXT.md)
The first plan opens with a gate task: `verify: pass` for all three projects with the final Phase 16 binary (46fd50e, fork 9a2f485e). SQLite and abseil pass. The verify run of a private C++ project is still open (it was to run after 06:00 on 2027-01-02). If it is not `pass`, the phase stops.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| PEER-04 | "After DIR-05 shows zero mismatches, direct-mode manifests are shared with peers (get-only from peers, merged on receive). A peer's manifest can at worst cause a miss or a verified preprocess, never a wrong object" (`REQUIREMENTS.md:43`) | Get path: `17-DESIGN.md` 1, 9. Merge: 3. "Never a wrong object": 2 (D-09 poison path, proven), 4 (crafted cases), 5 (bounds), 6 (trust). Cost: 8. Proof: 11 |

ROADMAP success criteria (`ROADMAP.md:220-224`):
1. "A machine with an empty cache gets direct hits from the manifests of its peer on its first build of the same commit, with no preprocessor run for those hits"
2. "A machine gets manifests from a peer only on a get. It never pushes them, and it merges what it receives"
3. "A crafted or broken peer manifest (too many entries, long paths, a bad result key, a path that is not a regular file) is at worst a miss or a verified preprocess, never a wrong object. Each case has a test"
4. "The docs say that, until signed entries ship (TRUST-01), each holder of the group key can write a manifest"

TRUST-01 is not in `REQUIREMENTS.md`. It is named in `PROJECT.md:62` ("Trust: action-cache entries are signed (Ed25519) ... (TRUST-01 to TRUST-05). Today each machine with the group key is trusted"). It is out of scope here.
</phase_requirements>

## Summary

**Verdict: good; the phase is feasible with no new package. But four safety gaps must close in the fork before the composition root opens the direct namespace to peers.** Opening the namespace is a small change (remove `LocalDirect`). The work is in the fork.

1. **D-09 is real and worse than a wrong hit.** After a direct hit, the fork does `storage.get(&key)` with the result key from the entry (`compiler.rs:666`). Every miss arm (gone, `.d` not restorable, read error, timeout, extract error) goes to the compile and then `storage.put(&key, ...)` (`compiler.rs:964`) under that key. With peer entries, a group-key holder can plant a well-formed key of a compile that nobody stored yet, and B fills it with the object of another source, then offers it to all peers. Fix: a new `CacheControl::DirectFallback` and a re-entry at the top of the `Miss` arm (pattern of the dist path at `compiler.rs:836-855`).
2. **The merge (D-06) uses an untrusted counter.** `number_of_entries` is a field of the stored bytes. `read` does not check it, and the add does `-=` and `+` with it (`preprocessor_cache.rs:404`, `:418`). Fix: `read` recomputes it. A merged entry can also break the 200,000-record bound or 16 MiB; the storage must then keep only the new result, or the key stays "changed" for ever.
3. **Hash work is not bounded in memory.** A header is read whole into a `Vec` (`preprocessor_cache.rs:1192-1198`), and no cap limits the recorded size. An entry that names a large regular file with its exact size can use all memory of the server. Fix: a per-header size cap in `within_bounds` and a per-lookup read budget.
4. **The offer length is checked after the copy** for the direct namespace (`lib.rs:419`). The engine already refuses `offer.len > max_entry_bytes` before any fetch (`fetch.rs:235-238`), but with the global limit. Fix: a per-namespace copy limit in `Limits`, set by the composition root.

Two smaller items: open headers with `O_NONBLOCK` (a FIFO that replaces a file after the `stat`; `libc` is already a fork dependency), and a D-12 gap: a compiler default configuration file that adds `-D`, and a built-in search list that differs between machines with one compiler binary, are not in the key and not checked (owner question).

**Primary recommendation:** five plans in order: (1) gate plus fork hardening, (2) fork D-09, (3) fork merge plus trait change, (4) open the peer path with the copy limit and counters, docs in parallel, (5) the real-build proof in day time. Never open the peer path in a commit that does not have 1 to 3.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Decide that direct keys are asked of peers | Composition root (`crates/slicecache/src/daemon.rs` `engine()`) | — | D-03: one place. Used by the daemon and the sccache server (`sccache_main.rs:504`) |
| Per-namespace copy limit | Engine (`slicecache-core` `Limits`, `fetch.rs` `begin_copy`) | Composition root gives the value | The engine is the only part that sees an offer before chunks |
| Peer find and copy, deadlines, breaker | Engine (`fetch.rs`, `health.rs`) | Transport (`slicecache-net-libp2p`) | No change beyond the limit |
| Origin of a hit (`from_peer`) | Engine (`Engine::hit`) | API type `Hit` | The engine knows `Outcome::Peer` |
| Removed set, tombstone, pending map, counters | Front end (`slicecache-sccache`) | — | Already there |
| Read checks, bounds, lookup budget, O_NONBLOCK | Fork (`preprocessor_cache.rs`) | — | The only code that parses the entry |
| D-09 fallback, merge base, outcomes | Fork (`compiler.rs`, `c.rs`, `cache/storage.rs`) | — | The only code that knows the compile |
| Stats text and JSON | `slicecache` (`late_cache.rs`, `lib.rs` `stats_text`), fork `server.rs` | `slicecache-api` `Stats` | Phase 13 pattern |
| Real-build proof | `scripts/measure/cmake-peer.sh`, `cmake-front.sh` | OrbStack machines | Phase 8 and 16 pattern |

## Project Constraints (from CLAUDE.md)

- Language Rust; SliceFS crates reused as dependencies. No change to SliceFS in this phase.
- Each part is a trait; one composition root injects implementations from config; **no globals, no static state**. The copy limit goes into `Limits` from `daemon.rs`, not a `static`. (`const` values are fine.)
- Testing with in-memory parts and a virtual clock (`VirtualClock`, `MemTransport`, `MemStore`).
- Git-flow: feature branch into `develop` by PR. The fork commits go on branch `slicecache-linked` of the fork; the slicecache repo moves the submodule pointer.
- GSD workflow: changes go through `/gsd-execute-phase`.
- User rules for this phase (from the request and memory): builds and measurements only in day time, through `measure_gate EXPECT_MIN --no-wait`, `-j 4` at nice 15, never the installed slicecache, its store, `~/.cargo/config.toml` or port 4226. Plain English in docs. Do not name the private C++ project in public files. Every failing test gets a root-cause fix (no "flaky" label).

## Standard Stack

No new dependency. All work uses crates that are in the tree now.

| Crate | Version in tree | Use in this phase | Evidence |
|-------|-----------------|-------------------|----------|
| `bincode` | 1.3.3 (fork) | decode of the entry; **no option change** | [VERIFIED: `~/.cargo/registry/src/*/bincode-1.3.3/src/lib.rs:177-184`, `deserialize` = "DefaultOptions::new().with_fixint_encoding().allow_trailing_bytes()"] |
| `serde` / `serde_core` | 1.0.230 | `size_hint::cautious` caps preallocation at 1 MiB | [VERIFIED: `serde_core-1.0.230/src/private/size_hint.rs:12-23`] |
| `libc` | 0.2.153+ (fork `Cargo.toml:75`, "libc = \"0.2.153\"") | `O_NONBLOCK` in `custom_flags` | [VERIFIED: fork `Cargo.toml:75`; `server.rs:114` ".custom_flags(libc::O_NOFOLLOW)"] |
| `tokio` `test-util` | as in tree | virtual-clock tests exist with `VirtualClock` | [VERIFIED: `crates/slicecache-core/src/virtual_clock.rs:43-62` has `new`, `advance`, `pending`] |

### Alternatives Considered

| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| `CacheControl::DirectFallback` re-entry | Reuse `ForceRecache` | `ForceRecache` skips the get of the true key (`compiler.rs:655-664`), so a peer's true result is never used. Rejected |
| Per-namespace limit in `Limits` | A check in a `PeerLookup` wrap | `PeerLookup` sees only candidates, not offers. Not possible |
| Per-namespace limit in `Limits` | A `Transport` wrap that filters offers by length | Works, but a second place that knows the direct namespace. Rejected (D-03 "one place") |
| Recompute `number_of_entries` in `read` | `with_limit` on bincode | Different problem; a limit adds no bound here (4.3 of the design) |
| Byte budget per lookup | A time budget on a clock | The fork has only a wall `FileClock`; a byte budget is exact and testable. Prefer bytes |

## Package Legitimacy Audit

No package is installed in this phase. `libc` is already a direct dependency of the fork (`Cargo.toml:75`). No audit rows.

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Architecture Patterns

### System Architecture Diagram

```
compile on B
   |
   v
fork c.rs: direct key ----> SccacheStorage.get_preprocessor_cache_entry
                              | key in removed set? --yes--> None (no store call, no peer)
                              v
                           Engine.get(sccache-direct, key)
                              | local hit? --yes--> bytes (tombstone [0] -> None)
                              v no
                           copy_from_any: finds to admitted peers (deadline <= 1 s, breaker)
                              | offer.len > copy limit (16 MiB)? --yes--> peer fault, skip, next offer
                              |                                          (no offer left: miss, no chunk)
                              v
                           fetch chunks, hash check, commit (Origin::Copy), Hit{from_peer}
                              |
                              v
fork: read (format, bincode, result keys, bounds, size cap, recount)
   | refused --> outcome Unreadable --> preprocess path (start from empty)
   v
lookup (stat, size, regular file, O_NONBLOCK open, read budget, digest, shadows, probes)
   | no match --> outcome Changed --> preprocess --> add result to READ entry (merge)
   |                                                   --> put(key, entry, new_result_key)
   |                                                   --> pending until new result stored
   v match: result key K from the entry
compiler.rs: storage.get(K)   (may also come from a peer)
   | hit and outputs written --> record Hit, done (no preprocessor)
   v any miss
record ResultGone --> re-enter with DirectFallback: no entry read, preprocess,
                      get(true key), compile if needed, put ONLY under the true key,
                      new entry from empty
```

### Recommended file layout of the change

```
third_party/sccache/src/compiler/preprocessor_cache.rs  # read recount, bounds, size cap, budget, O_NONBLOCK, keep_only
third_party/sccache/src/compiler/compiler.rs             # CacheControl::DirectFallback, re-entry, Hit record
third_party/sccache/src/compiler/c.rs                    # merge base, Unreadable, Hit record moves out
third_party/sccache/src/cache/storage.rs                 # DirectOutcome, DirectStats, trait signature
third_party/sccache/src/cache/{disk,multilevel,readonly,ipc_storage}.rs, protocol.rs, server.rs, test/mock_storage.rs
crates/slicecache-api/src/lib.rs                         # Hit.from_peer, Stats fields
crates/slicecache-core/src/{engine,fetch}.rs             # Limits.max_copy_bytes, hit origin
crates/slicecache-sccache/src/lib.rs                     # put with new key, counters, MAX_DIRECT_ENTRY pub
crates/slicecache/src/{daemon,late_cache,lib,keep_alive}.rs
crates/slicecache/tests/{peers,sccache,stats}.rs
docs/cpp.md, docs/setup.md, README.md
scripts/measure/cmake-peer.sh
```

### Pattern 1: re-entry with a `CacheControl` value (D-09)
**What:** `get_cached_or_compile` calls itself with another `CacheControl` to take another path. **When:** a direct hit that does not give the object.
**Example (in-tree precedent):** [VERIFIED: `compiler.rs:843-855`, the dist path calls `self.get_cached_or_compile(..., CacheControl::ForceRecache, pool)`]. The design note section 2.3 has the code for the new arm.

### Pattern 2: a per-namespace map from the composition root
**What:** the engine takes a table keyed by namespace; `daemon.rs` fills it. **Precedent:** [VERIFIED: `crates/slicecache-core/src/engine.rs:27-37`, `Chunkers { default, by_namespace: HashMap<String, Arc<dyn Chunker>> }` with `for_namespace`]. For `Limits` use a `&'static [(&'static str, u64)]` so that `const NO_LIMITS` (`tests/engine.rs:36`) stays a `const`.

### Pattern 3: one counting place (WR-02)
New outcomes go through `DirectOutcome` to `DirectCounters::record`. That match has no wildcard arm:
[VERIFIED: `crates/slicecache-sccache/src/lib.rs:209-213`]
```rust
    pub fn record(&self, outcome: DirectOutcome) {
        let counter = match outcome {
            DirectOutcome::Hit => &self.0.hits,
            DirectOutcome::NoEntry => &self.0.misses_no_entry,
            DirectOutcome::Changed => &self.0.misses_changed,
```
**Consequence for the plan split:** a fork commit that adds a `DirectOutcome` variant does not build in the workspace until `slicecache-sccache` handles it. So the fork change, the submodule pointer move and the `slicecache-sccache` arm go in the same PR of the slicecache repo. The fork CI job runs `cargo test --lib --locked` in `third_party/sccache` (`.github/workflows/rust.yml:100-102`); the workspace job runs `cargo test --workspace --locked` (`:55`).

### Anti-Patterns to Avoid
- **Opening the peer path first.** The D-23 wrap is what makes D-09 harmless today. Remove it only after D-09 and the hardening are merged.
- **Recording `Hit` at the lookup.** It then counts fallbacks as hits, and the D-15 proof ("direct hits ran no preprocessor") is false.
- **Merging after a verify mismatch.** The later put wins over the removal (trait doc `storage.rs:307-311`), so a merged entry would put the wrong result back.
- **`bincode::DefaultOptions::new().with_limit(..)`** as a "fix": it changes the int encoding to varint and breaks every stored entry.
- **A counting compiler wrapper on B only** in the real build: it changes the compiler digest (`c.rs:281`, `Digest::file(executable)`), and B then shares nothing with A.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Peer find, deadlines, breaker for direct keys | A direct-only peer ask | The engine get (`fetch.rs:148-231`) | D-02; Phase 14 tests already hold it |
| A cap on the decode allocation | A custom bincode reader | The slice reader and `size_hint::cautious` | Already bounded by the input length |
| A virtual clock for the 900 ms test | `tokio::time::pause` in new code | `VirtualClock` + a delayed `PeerService` (as `ScriptedPeer` in `tests/engine.rs`) | Project rule and Phase 14 pattern |
| Counting `-E` runs in a hermetic test | A new wrapper | `counting_compiler` and `preprocessor_runs` (`tests/common/cpp.rs:766-795`) | Exists |
| Two peer servers in a test | New harness | `two_peer_servers` (`tests/sccache.rs:738-765`) | Exists |
| Measurement gate, quiet hours | New checks | `measure_gate` in `scripts/measure/lib.sh:371-450` | Project rule |

## Common Pitfalls

### Pitfall 1: the fallback loses the true result at a peer
**What goes wrong:** the fallback uses `ForceRecache` and compiles although a peer has the true result. **Avoid:** `DirectFallback` does the normal get. **Warning sign:** `direct misses, result gone` is high and B's peer bytes are low.

### Pitfall 2: a merged entry that grows until every put drops it
**What goes wrong:** the entry passes the fork's add bounds (10,000 includes, 101 results) but not `within_bounds` (200,000 records) or 16 MiB. The storage drops it, the old entry stays, and each compile of that source is "changed". **Avoid:** `keep_only(new_result_key)` in the storage. **Warning sign:** `direct entries dropped` grows with `direct misses, changed`.

### Pitfall 3: underflow of `number_of_entries`
**What goes wrong:** a crafted count of 0 and the `Occupied` path at `preprocessor_cache.rs:418` panics in test builds, wraps in release. **Avoid:** recompute in `read`; reset at `:414`.

### Pitfall 4: memory use by a crafted include size
**What goes wrong:** the entry names a 20 GB file by its size; the lookup reads it into memory. **Avoid:** `MAX_INCLUDE_BYTES` in `within_bounds`, a read budget. Test with sparse files (`File::set_len`), which use no disk.

### Pitfall 5: the stats "direct hits" changes meaning
**What goes wrong:** old rows (Phase 16) counted `Hit` at the lookup. After the move, a hit whose result was gone is `ResultGone`. **Avoid:** state this in the summary of the plan; compare only rows of the same binary.

### Pitfall 6: a verify-removed entry is still offered
**What goes wrong:** the engine offer reads the index, not the `removed` set (`fetch.rs:528-567`). Until the tombstone is stored, peers can copy it. **Status:** accepted for this phase (precondition: zero mismatches); documented in `17-DESIGN.md` 6.1. See Open Questions.

### Pitfall 7: the real-build run fails on provision
**What goes wrong:** `cmake-peer.sh provision` runs `git submodule update --init` in machine A (`cmake-peer.sh:117`). A fork commit that is not pushed is not found. **Avoid:** push the fork branch before the run; a gate task checks `git -C third_party/sccache branch -r --contains HEAD`.

### Pitfall 8: the quiet-hours gate in the machine uses another clock
`measure_gate` uses `date +%H:%M` (`lib.sh:441`) of the machine it runs in. **Avoid:** gate on the Mac before each driver call; the gate task records the machine time zone.

### Pitfall 9: two servers with different default compiler configuration
See `17-DESIGN.md` 7.3. On the OrbStack machines both are provisioned the same way, so the D-15 run does not show this gap. It is a real-world risk only.

## Code Examples

All examples are in `17-DESIGN.md`: the D-09 arm (2.3), the trait signature (3.4), `Limits` with `max_copy_bytes` (4.2), `open_regular` with `O_NONBLOCK` (4.5). The trait signature, for the planner to copy:

```rust
async fn put_preprocessor_cache_entry(
    &self,
    _key: &str,
    _preprocessor_cache_entry: PreprocessorCacheEntry,
    _new_result_key: &str,
) -> Result<()> {
    Ok(())
}
```

In-repo values that the plans use, quoted from the source:
- [VERIFIED: `third_party/sccache/src/compiler/preprocessor_cache.rs:65`] `const FORMAT_VERSION: u8 = 8;`
- [VERIFIED: `crates/slicecache-sccache/src/lib.rs:49`, `:59`, `:69`] `pub const DIRECT_NAMESPACE: &str = "sccache-direct";`, `const MAX_DIRECT_ENTRY: u64 = 16 << 20;`, `const TOMBSTONE: &[u8] = &[0];`
- [VERIFIED: `third_party/sccache/src/compiler/compiler.rs:1654-1662`] `pub enum CacheControl { Default, ForceNoCache, ForceRecache }` (derive `Copy, Clone, Debug, PartialEq, Eq`)
- [VERIFIED: `crates/slicecache-core/src/health.rs:28`] `pub const FIND_FLOOR: Duration = Duration::from_millis(250);`; [VERIFIED: `health.rs:38`, `:41`] `pub(crate) const FAULTS_TO_SKIP: u32 = 3;`, `pub(crate) const MULTIPLIER: u32 = 4;`; `FIND_WAIT` is 1 s (`fetch.rs:22`)
- [VERIFIED: `crates/slicecache-net-libp2p/src/wire.rs:34-42`] `enum Request { Hello, Bye, Find(EntryKey), Fetch(Vec<ChunkId>) }`
- [VERIFIED: `third_party/sccache/src/cache/storage.rs:38-62`] `pub enum DirectOutcome { Hit, NoEntry, Changed, Fault, NotAllowed(&'static str), EntryRefused(&'static str), VerifyOk, VerifyMismatch, VerifyFailed }`; the doc of `NoEntry` is "No entry, or an entry that cannot be read." (the new `Unreadable` splits it)
- [VERIFIED: `crates/slicecache-core/src/mem.rs:859`, `:864`] `pub fn finds(&self) -> usize`, `pub fn fetched(&self) -> Vec<ChunkId>` (for the "no push" tests)

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| Direct entries local only (D-23) | Get-only from peers | this phase | B skips the preprocessor on its first build |
| One result per entry, new empty entry each write (IN-04) | Merge into the read entry (stock sccache and ccache behavior) | this phase | Two trees or machines with one direct key keep both results |
| A direct hit whose result is gone compiles into the entry's key | Preprocess and store under the true key | this phase | Closes the poison path |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | `MAX_INCLUDE_BYTES` = 256 MiB is above every real header | Design 5.3 | A real compile is always a direct miss (no wrong object). The D-15 run logs the largest header |
| A2 | `MAX_LOOKUP_READ_BYTES` = 1 GiB is above the reads of a real lookup | Design 5.3 | Some lookups are misses; safe. The plan logs the largest lookup read in the D-15 run |
| A3 | A path with an inner NUL gives `InvalidInput` and a long path `ENAMETOOLONG` from `std::fs` on macOS and Linux | Design 4.4 | A test shows it; if wrong, the result is still `false` (any error) |
| A4 | A clang default configuration file or a GCC specs file can add `-D` with no change of the binary or of `__VERSION__` | Design 7.3 | If wrong, the D-12 gap does not exist |
| A5 | abseil A fills about 437 direct entries (from 16-07b warm hits, 437 of 439) | Design 11.3 | Only the expected number; the run gives the real one |
| A6 | Two `cmake-front.sh` sandboxes can run side by side on the Mac with loopback peers | Design 11.5 | The fallback of D-15 needs a dry check by day |
| A7 | The OrbStack machines `slicecache-a` and `slicecache-b` exist and work | Design 11.5 | Use the fallback |

## Open Questions (RESOLVED)

Both questions were answered in `--auto` mode with the recommendation (17-CONTEXT.md D-17 and D-18). The owner can still change them before execution.

1. **D-12 gap: compiler default configuration files.**
   - What we know: the direct key has the compiler file digest and `__VERSION__` (`c.rs:276-295`, `compiler.rs:2188`). The `-E -v -dM` run keeps only macro names (`search_list.rs:67-72`). An explicit `--config` refuses direct mode (`clang.rs:1508`); a default file does not.
   - Also: a hit does not compare B's built-in search list with the writer's list (for example two SDKs and different xcode-select links with one compiler binary). [ASSUMED] that this can give a wrong object; see `17-DESIGN.md` 7.3.
   - What is unclear: whether the owner wants option (a) hash a digest of the whole `-E -v -dM` output (search list and macro text) into the key (`FORMAT_VERSION` 9, one cold start of all direct entries, one more compiler run before the first lookup of each flag set per server) or (b) a docs rule "all machines of a group use the same compiler, SDK and compiler configuration files".
   - RESOLVED: D-17 chose (a); plan 17-04 carries it.
   - Recommendation: (a), in plan 17-03 (it goes with the format change of the merge if a bump is needed). If the owner chooses (b), the docs text goes into plan 17-05.
2. **A verify-removed entry that peers can still copy** (Pitfall 6).
   - RESOLVED: D-18 accepts it; plans 17-06 and 17-07 carry it.
   - Recommendation: accept for this phase (the precondition is zero mismatches), document it, and add an issue for a later phase. If the owner wants it now: the composition root passes a "hidden keys" filter to the engine's offer; about one day of work.

## Environment Availability

Not probed (night rule: no script; `orb` is a tool call that the plan gates).

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Rust toolchain 1.101.0 | all plans | not probed | — | — |
| OrbStack machines `slicecache-a`, `slicecache-b` | D-15 | not probed | — | two sandboxes on the Mac (Design 11.5) |
| abseil checkout at `ABSEIL_COMMIT` in the machines | D-15 | not probed | — | `cmake-peer.sh` fetches it |
| Fork branch pushed to its remote | `provision` | the plan checks | — | push first |

**Missing dependencies with no fallback:** none known.
**Missing dependencies with fallback:** OrbStack (loopback sandboxes).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | `cargo test` (Rust built-in), `cargo nextest` optional |
| Config file | none (workspace `Cargo.toml`; CI `.github/workflows/rust.yml`) |
| Quick run command | fork: `cd third_party/sccache && cargo test --lib --locked <name>`; slicecache: `cargo test -p <crate> <name> --locked` |
| Full suite command | `cargo test --workspace --locked` and `cd third_party/sccache && cargo test --lib --locked` |
| Build rule | day time only; `CARGO_BUILD_JOBS=4 nice -n 15`; `RUSTC_WRAPPER=` empty (never the installed sccache on port 4226) |

### Phase Requirements to Test Map

| Criterion or decision | Behavior | Type | Test (file :: name) | Exists? |
|---|---|---|---|---|
| SC1, D-15 | B gets A's entries, hits with no `-E` run | integration (two servers) | `crates/slicecache/tests/sccache.rs` :: `a_new_machine_gets_direct_hits_from_its_peer` (both servers use the same `counting_compiler`; B: `preprocessor_runs == 0`, direct hits = sources) | new |
| SC1, D-03 | B copies A's direct entry on a get | integration (two daemons) | `crates/slicecache/tests/peers.rs` :: `direct_entries_come_from_the_peer` (replaces `direct_entries_stay_local`, `:290`) | change |
| SC1, D-03 | a direct miss copies the entry of a peer | unit (in-memory) | `crates/slicecache/src/daemon.rs` tests :: `a_direct_miss_copies_the_entry_of_a_peer` (replaces `a_direct_miss_sends_no_find_to_a_peer`, `:446`) | change |
| SC1, D-15 | real build counts | manual run, day time | `cmake-peer.sh peer abseil` (Design 11) | new knobs |
| SC2, D-02 | a direct put sends nothing | unit | `daemon.rs` tests :: `a_direct_put_sends_nothing_to_a_peer` (`finds() == 0`, `fetched()` empty) | new |
| SC2, D-04 | a removed key makes no store get | unit | `crates/slicecache-sccache/src/lib.rs` tests :: `a_removed_key_makes_no_cache_get` | new |
| SC2, D-04 | a stored tombstone sends no find | unit | `daemon.rs` tests :: `a_stored_tombstone_sends_no_find` | new |
| SC2, D-06 | a changed lookup adds to the read entry | unit (fork) | `compiler.rs` tests :: `a_changed_entry_gets_the_new_result_added` (MockStorage records the put entry: two results) | new |
| SC2, D-06 | a refused read is not merged | unit (fork) | `compiler.rs` tests :: `an_unreadable_entry_is_not_merged` | new |
| SC2, D-06 | a verify mismatch writes from empty | unit (fork) | `compiler.rs` tests :: `a_verify_mismatch_does_not_merge` | new |
| SC2, D-06 | 101 results start over; over 200,000 records keep only the new | unit (fork) | `preprocessor_cache.rs` tests :: `a_merge_over_the_bounds_keeps_only_the_new_result` | new |
| SC2, D-06 | crafted `number_of_entries` | unit (fork) | `preprocessor_cache.rs` tests :: `a_read_recounts_the_entries` (0 and `usize::MAX`; merge of a same and a new key; no panic) | new |
| SC2, D-07 | pending waits for the new key only | unit | `slicecache-sccache` tests :: `a_merged_entry_waits_for_its_new_result_only` (replaces `an_entry_without_exactly_one_result_is_not_written`, `lib.rs:1339`) | change |
| SC2, D-07 | new key not in entry | unit | `slicecache-sccache` tests :: `an_entry_that_does_not_name_its_new_result_is_not_written`, `an_empty_entry_is_not_written` | new |
| SC2, D-07 | over 16 MiB after merge | unit | `slicecache-sccache` tests :: `a_merged_entry_over_the_limit_keeps_only_its_new_result` | new |
| SC2, D-07 | IPC carries the key | unit (fork) | existing IPC round trip test in `protocol.rs`/`ipc_storage.rs`, extended with `result_key` | change |
| SC2, D-08 | two machines, one key, both results findable | integration | `tests/sccache.rs` :: `two_machines_with_one_direct_key_keep_both_results` (A builds tree 1; B, with one header changed, builds the same source; B's entry has two results; a third build of each variant on B is a direct hit) | new |
| SC3, D-09 | result gone gives a preprocess, no put under the entry key | unit (fork) | `compiler.rs` tests :: `a_direct_hit_whose_result_is_gone_preprocesses` (replaces `..._compiles`, `:2785`) | change |
| SC3, D-09 | crafted key never a store key | unit (fork) | `compiler.rs` tests :: `a_crafted_result_key_is_never_a_store_key` | new |
| SC3, D-09 | each miss arm falls back | unit (fork) | `compiler.rs` tests :: `a_fallback_after_each_kind_of_miss` (depfile `Ok(false)`, read error, timeout) | new |
| SC3, D-09 | outputs not writable: no failed build | unit (fork) | `compiler.rs` tests :: `a_direct_hit_that_cannot_write_its_outputs_compiles` (`:2801`, key check added) | change |
| SC3, D-09 | crafted key, copy and compile together | unit (fork) + unit (`Fake`) | The compile side is the fork test `a_crafted_result_key_is_never_a_store_key`; the copy side is `slicecache-sccache` `a_direct_get_from_a_peer_is_counted`. An integration test adds nothing: `get_preprocessor_cache_entry` gives the fork the same bytes for a local entry and for a copy | new |
| SC3, D-09 | result gone after a real peer copy | integration (optional) | `tests/sccache.rs` :: `a_peer_entry_whose_result_is_gone_is_a_preprocess`. Mechanism to find in the plan: a way to drop one result from A's store while its direct entry stays (for example a store limit that evicts). If no reliable way exists, the plan keeps the fork-level test only and says so | new |
| SC3, D-10 | over 101 results / 200,000 records | unit + peer | fork `an_entry_over_the_bounds_is_not_read` (`:2293`, exists); peer: `slicecache-sccache` :: `a_copied_entry_over_the_bounds_is_a_miss` | exists + new |
| SC3, D-10 | 10^6 includes | unit (fork) | `preprocessor_cache.rs` :: `an_entry_with_a_million_includes_is_not_read` | new |
| SC3, D-10 | 1 GiB offer: no chunk fetched | unit (engine) | `crates/slicecache-core/tests/engine.rs` :: `an_offer_over_the_namespace_limit_fetches_nothing` (one peer offers 1 GiB: a miss, `fetched()` empty, the peer has one fault); `an_offer_over_the_namespace_limit_does_not_hide_an_honest_offer` (two peers, one offers 1 GiB, one a valid entry: the valid entry is copied) | new |
| D-05 | no new setting | review check | the plan's verify step: `git diff` of the phase shows no new field in the config type of `crates/slicecache/src` and no new `SLICECACHE_*` name | check |
| SC3, D-10 | bad result key (`../x`, length, uppercase, not hex, empty) | unit (fork) | `an_entry_with_a_bad_result_key_is_not_read` (`:2866`, exists) | exists |
| SC3, D-10 | FIFO, `/dev/null`, `/dev/zero`, folder, symlink to FIFO | unit (fork) | `an_include_that_is_not_a_file_does_not_match` (`:2270`) extended with `/dev/zero`, a folder and a symlink to a FIFO | change |
| SC3, D-10 | file swapped to FIFO after stat | unit (fork) | `preprocessor_cache.rs` :: `a_fifo_opens_without_a_block` (`read_regular_file(fifo)` returns an error in under 10 s) | new |
| SC3, D-10 | `../../etc/passwd` as an include | unit (fork) | `preprocessor_cache.rs` :: `an_include_outside_the_tree_with_a_wrong_digest_does_not_match` (no wrong object: a size or digest mismatch is a miss; a match would be the D-11 case) | new |
| SC3, D-10 | long path, NUL path | unit (fork) | `preprocessor_cache.rs` :: `an_include_with_a_nul_or_a_long_path_does_not_match` | new |
| SC3, D-10 | folder index out of range | unit (fork) | `preprocessor_cache.rs` :: `a_folder_index_out_of_range_is_a_miss` (absent record and probe with `u32::MAX`) | new |
| SC3, D-10, D-12 | format 2 and format 7 | unit (fork) + storage | fork `an_entry_of_another_format_is_not_read` (`:2895`) plus format 7; `slicecache-sccache` :: `an_entry_of_format_7_is_a_miss` | change + new |
| SC3, D-10 | truncated bytes, huge length prefix | unit (fork) | `preprocessor_cache.rs` :: `a_truncated_entry_is_not_read`, `a_huge_length_prefix_is_not_read` | new |
| SC3, D-10 | tombstone from a peer | unit | `daemon.rs` or `slicecache-sccache` :: `a_copied_tombstone_is_no_entry` | new |
| SC3, D-10 | hash bound: header over cap | unit (fork) | `preprocessor_cache.rs` :: `an_include_over_the_size_cap_is_not_read` (sparse file) | new |
| SC3, D-10 | hash bound: lookup budget | unit (fork) | `preprocessor_cache.rs` :: `a_lookup_stops_at_its_read_budget` | new |
| SC3, D-14 | refused read counted | unit (fork) | `an_unreadable_entry_is_counted_as_unreadable` (renames `compiler.rs:3576`) | change |
| SC3, D-14 | from-peers counter | unit | `slicecache-sccache` :: `a_direct_get_from_a_peer_is_counted` (the `Fake` returns `from_peer: true`) | new |
| SC3, D-14 | stats keys and lines | unit | `crates/slicecache/tests/stats.rs` key lists (`:72-73`, `:117-118`) extended | change |
| D-13 | 900 ms peer bounded | unit (virtual clock) | `daemon.rs` :: `a_direct_miss_with_a_peer_that_answers_after_900_ms`, `a_direct_miss_with_a_fast_peer_that_goes_slow_costs_its_deadline`, `a_direct_miss_with_a_skipped_peer_costs_nothing` | new |
| D-12 | key holds FORMAT_VERSION | unit (fork) | `a_direct_key_of_fixed_inputs_does_not_change` (`:2833`, golden; changes only if the format goes to 9) | exists |
| SC4, D-11 | docs text | doc check | `grep -n "Until signed entries ship (TRUST-01)" docs/cpp.md docs/setup.md` | new text |

### Sampling Rate
- **Per task commit:** the quick command of the test that the task adds (day time only).
- **Per plan:** fork `cargo test --lib --locked` and `cargo test --workspace --locked`.
- **Phase gate:** both full suites green, then the D-15 run.

### Wave 0 Gaps
- [ ] `MockStorage` records the keys of `put` and `get` and the `new_result_key` of a direct put (`third_party/sccache/src/test/mock_storage.rs`; today `put` ignores its key, `:180`).
- [ ] A delayed `PeerService` on `VirtualClock` for the `daemon.rs` tests (copy the `ScriptedPeer` idea from `crates/slicecache-core/tests/engine.rs`, about `:1440-1495`).
- [ ] A helper that writes a crafted `PreprocessorCacheEntry` as bytes for the integration tests (fork is a dependency of `slicecache-sccache`, so `PreprocessorCacheEntry::serialize_to` is available).

## Security Domain

`security_enforcement: true`, ASVS level 1 (`.planning/config.json:49-51`).

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no change | group key proof per request (Phase 4) |
| V3 Session Management | no | — |
| V4 Access Control | yes | get only; no push (wire has no put, `wire.rs:34-42`); removed keys never asked |
| V5 Input Validation | **yes, main** | `read` checks (format, result key, bounds, recount, size cap), offer length before copy, lookup budget, `O_NONBLOCK`, regular files only |
| V6 Cryptography | no change | chunk BLAKE3 check on copy (`fetch.rs` `push_chunk`); signing is TRUST-01 |
| V12 Files and Resources | yes | no open of a non-regular file; no path from an entry is written; reads bounded |

### Known Threat Patterns

| Pattern | STRIDE | Mitigation |
|---------|--------|-----------|
| Planted result key (D-09) | Tampering | `DirectFallback`: store only under the true key |
| Wrong but existing result (D-11) | Tampering | Accepted until TRUST-01; verify mode checks all hits; documented |
| Large offer, large entry | Denial of service | Per-namespace copy limit; `load_at_most`; `within_bounds` |
| Crafted counter (merge) | Denial of service (panic) | recount in `read` |
| Header of huge size | Denial of service (memory) | size cap, read budget |
| FIFO or device as header | Denial of service (block) | `is_file` before open, `O_NONBLOCK` on open |
| Header paths visible to peers | Information disclosure | Documented (Design 6.1); same holders can read result entries today |
| Peer that stalls | Denial of service (time) | find deadline <= 1 s, breaker (Phase 14) |

## Suggested Plan Split

Each fork change is a commit on `slicecache-linked` in `third_party/sccache`. The slicecache PR of the same plan moves the submodule pointer and adapts the slicecache crates, so each PR builds (see Pattern 3). No plan opens the peer path before plans 17-01 to 17-03 are merged.

### Wave 1: 17-01 Gate and fork hardening (read side)
- **Task 1 (gate, first):** read the three Phase 16 verify verdicts (`tail -n 1` of each `verify-verdict.txt` in the Phase 16 profile root). All must be `pass` with binary 46fd50e. Else stop the phase.
- **Fork commits:** `read` recounts `number_of_entries`; reset at the 10,000 clear (`:414`); `MAX_INCLUDE_BYTES` in `within_bounds`; lookup read budget; `open_regular` with `O_NONBLOCK`; `keep_only` method (used by 17-03).
- **Tests:** the fork rows of the D-10 map (format 7, truncated, huge prefix, million includes, NUL and long path, index out of range, FIFO open, `/dev/zero`, folder, symlink to FIFO, size cap, budget, recount).
- **Files:** `third_party/sccache/src/compiler/preprocessor_cache.rs`; submodule pointer. No slicecache crate changes (no new enum variant here).
- **Docs:** `docs/cpp.md` line 251 sentence on the caps (can also go to 17-05).

### Wave 2: 17-02 Fork D-09 and outcomes
- **Fork commits:** `CacheControl::DirectFallback`; re-entry at the top of the `Miss` arm; extract-error condition extended; `record_direct(Hit)` moves to the served hit; `DirectOutcome::ResultGone` and `DirectOutcome::Unreadable`; `DirectStats` fields; `server.rs` stat lines; `MockStorage` key recording.
- **slicecache side (same PR):** `DirectCounters` arms and fields (`slicecache-sccache/src/lib.rs`), `slicecache-api` `Stats` fields with `#[serde(default)]`, `late_cache.rs`, `lib.rs` `stats_text`, `tests/stats.rs`.
- **Tests:** the D-09 rows, `an_unreadable_entry_is_counted_as_unreadable`, stats keys.

### Wave 3: 17-03 Fork merge and trait change
- **Fork commits:** merge base in `c.rs`; `put_preprocessor_cache_entry(key, entry, new_result_key)` in all implementations and callers (table in `17-DESIGN.md` 3.4), IPC field; over-bound check after the add. If the owner chooses option (a) of Open Question 1: the `-dM` digest in the key and `FORMAT_VERSION` 9 here.
- **slicecache side (same PR):** `slicecache-sccache` `put_preprocessor_cache_entry` with the new key, `within_bounds`, `keep_only` over 16 MiB; module doc; IN-04 test changes.
- **Tests:** the D-06 and D-07 rows.

### Wave 4a: 17-04 Open the peer path (after 17-01..03 are merged)
- `Limits.max_copy_bytes` and its check in the offer loop of `copy_from_any` before `begin_copy` (skip and fault, next offer; `slicecache-core/src/{engine,fetch}.rs`); `Hit.from_peer` (`slicecache-api`, `engine.rs`, `keep_alive.rs`, test constructors); `MAX_DIRECT_ENTRY` `pub`; `direct_from_peers` counter; remove `LocalDirect` (`daemon.rs`); turn around the D-23 tests.
- **Tests:** SC1 and SC2 integration rows, D-13 virtual-clock tests, no-push and tombstone tests, peer-level crafted tests, the two-machine merge test, the crafted-key-through-a-peer test.
- **Files:** `crates/slicecache-core/src/{engine,fetch}.rs`, `crates/slicecache-core/tests/engine.rs`, `crates/slicecache-api/src/lib.rs`, `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache/src/{daemon,keep_alive,late_cache,lib}.rs`, `crates/slicecache/tests/{peers,sccache,stats}.rs`, `crates/slicecache-crsh/tests/protocol.rs`.

### Wave 4b: 17-05 Docs (parallel to 17-04; different files)
- `docs/cpp.md` (new subsection, bullet at line 187, stats table, caps), `docs/setup.md` line 55, `README.md` line 102. Text in `17-DESIGN.md` 6.2. Stats names must match 17-02.

### Wave 5: 17-06 Real-build proof (day time)
- `scripts/measure/cmake-peer.sh`: forward `DIRECT` and `EXPECT_MIN` in `front_env` (`:64-75`) and the header list; new `PEER_VERIFY_B` knob (second B `peer` call with `DIRECT=true VERIFY=true PEER_RUNS=1` before `unserve`).
- **Gate tasks:** push the fork branch; `orb list` has both machines (else the fallback of `17-DESIGN.md` 11.5); record the machine time zone; `measure_gate EXPECT_MIN --no-wait` on the Mac before `provision` and before each `peer` call; never 00:00-06:00.
- **Run:** `provision`, then `PEER_RUNS=1 PEER_LOCAL=0 PEER_NOCACHE=0 PEER_VERIFY_B=1 cmake-peer.sh peer abseil` (3 builds).
- **Check:** A `direct_puts`; B `direct_hits` + B `direct misses, changed` about A's `direct_puts` (the `changed` part is results pinned to A's tree, because the work folders differ; do not set `PEER_EXTRA_ROOTS`); B `direct_from_peers` about A's `direct_puts`; `direct_misses_result_gone` near 0; `direct_misses_refused` 0; verify row `verify_mismatches` = 0, `verify_checks` about A's entries. Log the largest lookup read and header size (A1, A2).
- **Files:** `scripts/measure/cmake-peer.sh`, the summary; rows under the usual measure output folder.

## Risks

| Risk | Effect | Mitigation |
|------|--------|-----------|
| The private C++ project's verify verdict is not `pass` | Phase waits | Gate task in 17-01 |
| The peer path opens before D-09 is merged | Poison path live | Plan order; 17-04 depends on 17-02 and 17-03 |
| Serial peer ask slows a cold build with a slow peer | Up to 1 s per direct miss until the breaker skips | Phase 14 bounds; a measurement would decide the deferred parallel preprocess |
| Double ask after a gone result (the true key equals the gone key) | One more find per such compile | Accepted; count `ResultGone` in the D-15 run |
| Merged entries drop more results at the 10,000-include bound on large C++ sources | More "changed" misses | Stock behavior; the D-15 rows show it |
| Stats meaning of "direct hits" changes | Old rows not comparable | Note in the 17-02 summary |
| OrbStack machines missing or the fork not pushed | D-15 cannot run | Gate tasks; loopback fallback |
| D-12 configuration-file gap | A wrong object on machines with different default compiler configuration | Owner decision (Open Question 1) |

## Sources

### Primary (HIGH confidence, code read this session)
- Fork `third_party/sccache` at `9a2f485e`: `src/compiler/preprocessor_cache.rs`, `src/compiler/compiler.rs`, `src/compiler/c.rs`, `src/compiler/search_list.rs`, `src/compiler/linked.rs`, `src/cache/storage.rs`, `src/server.rs`, `src/test/mock_storage.rs`, `Cargo.toml`.
- slicecache at `dc52fce`: `crates/slicecache-sccache/src/lib.rs`, `crates/slicecache/src/daemon.rs`, `crates/slicecache-core/src/{engine,fetch,health,commit,mem,virtual_clock}.rs`, `crates/slicecache-core/tests/engine.rs`, `crates/slicecache-api/src/lib.rs`, `crates/slicecache-net-libp2p/src/wire.rs`, `crates/slicecache/tests/{peers,sccache,stats}.rs`, `crates/slicecache/tests/common/cpp.rs`, `scripts/measure/{cmake-peer,cmake-front,lib}.sh`, `.github/workflows/rust.yml`, docs.
- `bincode-1.3.3` and `serde_core-1.0.230` sources in the local cargo registry.
- Planning: `17-CONTEXT.md`, `ROADMAP.md:215-227`, `REQUIREMENTS.md:43`, `PROJECT.md:62`, `research/PITFALLS.md` (7, 9, 15), `research/SUMMARY.md`, Phase 13, 14 and 16 summaries and reviews.

### Secondary / Tertiary
- None (no web search; all providers off in `.planning/config.json`).

## Metadata

**Confidence breakdown:**
- Code paths and gaps: HIGH (read with line numbers; D-09 path traced through all five miss arms).
- Proposed bounds and names: MEDIUM (values [ASSUMED]; names are Claude's discretion).
- Real-build expectations: LOW until the D-15 run.

**Research date:** 2027-01-02
**Valid until:** the next change of `third_party/sccache` on `slicecache-linked` or of `fetch.rs`/`daemon.rs` (re-check line numbers then).
