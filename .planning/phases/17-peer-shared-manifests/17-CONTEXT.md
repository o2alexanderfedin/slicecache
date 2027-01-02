# Phase 17: Peer-Shared Manifests - Context

**Gathered:** 2027-01-01 (discuss in `--auto` mode: each gray area was answered with the recommended option, grounded in ROADMAP, REQUIREMENTS PEER-04, `.planning/research/PITFALLS.md` Pitfalls 7, 9 and 15, and the Phase 13, 14 and 16 context and summaries)
**Status:** Ready for planning

<domain>
## Phase Boundary

A machine gets the direct entries (sccache calls them preprocessor cache entries; the research calls them manifests) of its peers when it asks for one on a get, so a machine with an empty cache skips the preprocessor on its first build of a commit that a peer built. A direct entry that a peer sends is untrusted input: a crafted or broken one is at worst a miss or a verified preprocess, never a wrong object. The docs say that until signed entries ship (TRUST-01), each holder of the group key can write a direct entry.

Not in this phase: signed entries (TRUST-01), a new setting, a push or announce of entries, verify-by-sample, a peer ask when a local entry exists but does not match (see Deferred).

Precondition (ROADMAP: "If verify in Phase 16 is not clean, this phase waits"): direct mode is on by default (16-05). With binary fc89176 (16-04c) verify said `pass` on abseil, SQLite and the private C++ project. With the final binary 46fd50e (fork 9a2f485e, `FORMAT_VERSION` 8, 16-04d), smoke-16, SQLite and abseil say `verify: pass`, but the verify run of the private C++ project is still open (planned after 06:00 on 2027-01-02). So the first plan opens with a gate task: `verify: pass` for all three projects with the final Phase 16 binary (or a later one), read from the Phase 16 verify verdicts. If it is not there, execution stops before any code change.

</domain>

<decisions>
## Implementation Decisions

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

### Answers to the research (2027-01-02, `--auto`, recommended options; see 17-DESIGN.md)
- **D-17 (D-12 gap):** The direct key gets a digest of the compiler's whole `-E -v -dM` output (built-in macros, built-in search list, the effect of a default compiler configuration file), so two machines with the same compiler binary but another SDK or configuration file never share direct entries. The fork's `FORMAT_VERSION` goes to 9; every direct entry starts cold one time (result entries are not changed). The release notes and `docs/cpp.md` say so. — **Reversibility:** costly — a later format change makes direct entries cold again, but no data is lost.
- **D-18 (D-04 addition):** A machine that removed a wrong entry in verify mode can still offer the old entry to peers until its tombstone is stored (a short window). Accept this in this phase, because verify shows zero mismatches (precondition); the design note and the docs say so. An offer filter is deferred.
- **D-19 (D-07 addition):** When a merged entry fails `within_bounds` or is over 16 MiB, the storage keeps only the new result (as the fork's "start over"), so a source never misses for ever. `read` recomputes `number_of_entries` from the results and never trusts the stored counter.
- **D-20 (D-10 additions):** Headers are opened with `O_NONBLOCK`; each header read has a size cap and each lookup has a total read budget (values in 17-DESIGN.md); an offer over the copy limit of its namespace is a fault of that peer, and the get goes on with the next offer. No bincode limit (the research shows that a length prefix cannot allocate more than the input, and a limit would change the encoding).
- **D-21 (D-09 detail):** The fallback re-enters the miss branch with the preprocessor (research: `CacheControl::DirectFallback`, in the style of the dist path). A direct hit is counted only when its result is served, so "direct hits" still means "no preprocessor run".

### Claude's Discretion
- Counter and log line names; the exact order of plans; the test layout (follow Phases 13 and 14: fork unit tests, `slicecache-sccache` unit tests with the `Fake` cache, `crates/slicecache/tests/peers.rs` two-daemon tests, virtual-clock tests in `slicecache-core/tests/engine.rs`).
- Where the offer-length limit lives (a per-namespace limit given by the composition root to the engine, or a check in the peer lookup wrap); no global.
- Whether the "preprocess on a missing result" change (D-09) reuses the verify-mode code path of the fork.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Scope and requirement
- `.planning/ROADMAP.md` §"Phase 17: Peer-Shared Manifests" — goal, 4 success criteria, research flag "deep", design note first
- `.planning/REQUIREMENTS.md` — PEER-04 (and TRUST-01 in the later list)

### Research of the milestone
- `.planning/research/PITFALLS.md` — Pitfall 7 (peer manifest is untrusted input, crafted tests), Pitfall 9 (format version over peers of mixed versions), Pitfall 15 (two lookups, merge on put, get-only from peers, slow-peer test)
- `.planning/research/SUMMARY.md` — lines 99, 139-142, 183-185, 195, 231 (merge and trust reconciliation; trust note until TRUST-01)

### Earlier phases
- `.planning/phases/13-local-direct-mode/13-CONTEXT.md` — D-03 (verify removes an entry), D-11, D-12 (pending map, own namespace), D-13 (no timestamps, byte-equal across machines, `FORMAT_VERSION`), D-23 (direct entries local; this phase changes it)
- `.planning/phases/13-local-direct-mode/13-REVIEW.md` — WR-07 (untrusted stored entry: bounds, regular files), IN-04 (one result per entry; this phase changes it)
- `.planning/phases/14-peer-fetch-path/14-CONTEXT.md` — deadlines, breaker, fail over, `[Direct namespace]` regression test (changes here)
- `.planning/phases/16-direct-mode-default-and-speed-matrix/16-CONTEXT.md` — D2 measurement rules, D8 harness knobs for direct and verify, D9 meaning of "zero mismatches"
- `.planning/phases/16-direct-mode-default-and-speed-matrix/16-07-SUMMARY.md` — verify pass on three projects (precondition)

### Code
- `third_party/sccache/src/compiler/preprocessor_cache.rs` (fork, branch `slicecache-linked`) — `PreprocessorCacheEntry::read`, `within_bounds`, `add_result_with_probes`, `lookup_result_digest`, `result_matches`, `FORMAT_VERSION` = 8, `preprocessor_cache_entry_hash_key`
- `third_party/sccache/src/compiler/c.rs` — direct lookup (about line 650), new entry (about line 1120), `read_preprocessor_cache_entry`
- `third_party/sccache/src/compiler/compiler.rs` — direct hit then result get (test `a_direct_hit_whose_result_is_gone_compiles`, about line 2785)
- `third_party/sccache/src/compiler/direct_rules.rs`, `search_list.rs` — rules and shadow check (context only)
- `crates/slicecache-sccache/src/lib.rs` — `SccacheStorage`, `DIRECT_NAMESPACE`, `MAX_DIRECT_ENTRY`, pending map, writer task, tombstone, `removed` set
- `crates/slicecache/src/daemon.rs` — `LocalDirect` (lines 200-270), composition root
- `crates/slicecache-core/src/fetch.rs`, `engine.rs`, `health.rs` — `get_from_peers`, `copy_from_any`, `Offer.len`
- `crates/slicecache/tests/peers.rs` — two-daemon tests (D-23 test at line 286)
- `scripts/measure/cmake-peer.sh`, `scripts/measure/lib.sh` (`measure_gate`), `scripts/measure/cmake-front.sh`

### Docs to change
- `docs/cpp.md` §"Direct mode" (line 180 on; the untrusted-entry paragraph at line 251)
- `README.md` §"Share the cache between machines" and `docs/setup.md` (trust text)

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `PreprocessorCacheEntry::read` already refuses an unknown format, a bad result key and entries over the bounds (review WR-07); `result_matches` already refuses a path that is not a regular file, also through a symbolic link. The plans add tests at the peer level and close the gaps (D-09, offer length, bincode limit, index out of range).
- Engine peer get (`get_from_peers`, `copy_from_any`) with adaptive deadlines, breaker and fail over (Phase 14): a direct get reuses it unchanged once `LocalDirect` lets the key through.
- `scripts/measure/cmake-peer.sh peer PROJECT`: A fills and serves, B builds from the peer in OrbStack machines (Phase 8). Phase 16 D8 knobs write `direct_mode` and `verify_direct` into a sandbox config.

### Established Patterns
- A fault is a miss, never a failed build (DIR-01). Every bound is a constant, not a setting (Phase 14).
- Counters live in `DirectCounters` and are read by both `slicecache stats` and `sccache --show-stats` (review 13 WR-02).
- Fork changes are commits on `o2alexanderfedin/sccache` branch `slicecache-linked`; each slicecache commit moves the submodule pointer.

### Integration Points
- `daemon.rs` `LocalDirect` (peer lookup and peer service wrap).
- `slicecache-sccache` `get_preprocessor_cache_entry` / `put_preprocessor_cache_entry`.
- Fork `c.rs` (merge into the read entry) and `compiler.rs` (D-09).

</code_context>

<specifics>
## Specific Ideas

- The Pitfall 7 test list is the minimum: `/dev/zero`, a FIFO, `../../etc/passwd`, a 1 GiB entry, 10^6 includes, a result key `../x`, a wrong version. Each gives a miss in bounded time and never fails the build.
- The Pitfall 15 tests: a peer that answers after 900 ms (virtual clock), a result evicted with its direct entry kept (now: a preprocess, D-09), two stores for one key (both results findable after a merge).

</specifics>

<deferred>
## Deferred Ideas

- **Peer ask when a local entry exists but does not match ("changed").** After a pull that changes only headers, the direct key is the same and the local entry does not match, so this machine preprocesses; a peer may have the matching result. It needs a peer-only get that does not overwrite the local entry, and a merge of the copy. Measure the count of `direct misses: changed` on a team build first. Candidate for a later phase (owner decision).
- **Preprocess in parallel with the peer ask** (Pitfall 15 item 1) and a short negative memo (item 5): only if a measurement shows that the serial ask makes a cold build slower.
- **Verify by sample of peer entries at a higher rate** (Pitfall 7 item 5): needs the origin of an entry, which the store does not keep. Verify mode checks all hits today.
- **Signed direct entries** — TRUST-01.

</deferred>

---

*Phase: 17-peer-shared-manifests*
*Context gathered: 2027-01-01*
