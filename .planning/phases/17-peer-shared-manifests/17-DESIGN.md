# Phase 17: Peer-Shared Manifests - Design Note on Merge and Trust

**Written:** 2027-01-02 (research step, code read only; no build, no test, no measurement)
**Code read:** slicecache `feature/phase-17-peer-manifests` at `dc52fce`; fork `third_party/sccache` at `9a2f485e` (branch `slicecache-linked`, `FORMAT_VERSION` 8)
**Decisions:** `17-CONTEXT.md` D-01 to D-16. This note says HOW. It re-opens no decision, but section 12 lists three places where the code shows that a decision needs more than the text says.

**Superseded by the plans (2027-01-02):** where this note and the plans differ, the plans win. (1) §11.2: `cmake-peer.sh` forwards `VERIFY` (plan 17-09, CONTEXT D-15). (2) §11.4: after D-17 (plan 17-04) the compiler probe runs once per flag set per server before its first direct lookup, also on a build with only hits, not only when an entry is written. (3) CONTEXT D-15 "a compiler wrapper or the log counts `-E` runs": on the real build the proof is the counters (a direct hit counts only when its result is served, D-21); the two-daemon tests of plan 17-08 count preprocessor runs with a shared counting compiler.

## Verdict

**Good, with four gaps that the plans must close before sharing goes on.** The Phase 14 peer get carries a direct entry with no change. The fork already refuses most crafted entries. But today:

1. A direct hit whose result is missing compiles and stores the object under the result key of the entry (`compiler.rs:964`). With entries from peers, that key is untrusted. This is the D-09 poison path, and it is real (section 2).
2. A merge (D-06) would do arithmetic on `number_of_entries`, a field that comes from the peer's bytes, with no check (`preprocessor_cache.rs:404`, `:418`). A crafted value panics in test builds and wraps in release (section 3.3).
3. A lookup reads each named header whole into memory, and no bound limits the size of one header or the bytes of one lookup (`preprocessor_cache.rs:1192-1198`). A crafted entry that names a large regular file can use all memory (section 5).
4. The open of a header blocks on a FIFO that replaced a regular file after the `stat` (`preprocessor_cache.rs:1295`, `:1188`). The fix is `O_NONBLOCK` (section 4.5).

Next action: plan the fork changes first (D-09, hardening, merge), then open the peer path (remove `LocalDirect`), then docs and the real-build proof.

Words: a *direct entry* is what sccache calls a preprocessor cache entry and the research calls a manifest. A *result* is the normal cache entry (the object files). The *result key* is the key of the preprocessed text.

---

## 1. The flow of a direct get, today and after the change (question 1)

### 1.1 Today

| Step | Code | What happens |
|---|---|---|
| 1. Direct key | `c.rs:579-595`, `preprocessor_cache.rs:944-1025` | The fork hashes the compiler, flags, env list, working folder, dependency flag names, source path and source text. |
| 2. Direct get | `c.rs:652` calls `get_preprocessor_cache_entry` | `slicecache-sccache` `lib.rs:646-658`: a key in the `removed` set is `Ok(None)` (`:650-652`). Else `load_at_most(DIRECT_NAMESPACE, key, MAX_DIRECT_ENTRY)` (`:653-655`), which calls the engine `Cache::get`. A tombstone `[0]` becomes `None` (`:656`). |
| 3. Engine get | `engine.rs:664-690` | Local find (`:666`). On a local miss, `get_from_peers` (`:678`, `fetch.rs:99-134`). |
| 4. Peer ask | `fetch.rs:148-231` | `self.parts.peers.candidates(key)` (`:149`). Today the peers part is `LocalDirect` (`daemon.rs:154`), which returns no candidate for `sccache-direct` (`daemon.rs:242-249`). So a direct miss asks no peer. |
| 5. Length check | `lib.rs:419-422` | An entry longer than 16 MiB is a miss. This check runs after the engine get, so after a copy. |
| 6. Read | `c.rs:659`, `c.rs:1428-1444`, `preprocessor_cache.rs:210-228` | An unreadable entry is `None`, recorded as `DirectOutcome::NoEntry` (`c.rs:660`). |
| 7. Lookup | `c.rs:664-676` (in `spawn_blocking`), `preprocessor_cache.rs:439-464` | Each result is checked, last key first (`:454`, note: this is the reverse order of the keys, not of age). |
| 8a. Hit | `c.rs:697-743` | `record_direct(Hit)` (`:699`). `HashResult { key: <result key of the entry>, is_locally_preprocessed: false }` returns before the preprocessor (`:725-743`; the preprocessor runs at `:759`). |
| 8b. Changed | `c.rs:745-748` | `DirectOutcome::Changed`. **The read entry is dropped here.** |
| 9. Miss path | `c.rs:759-1150` | Preprocess, normal key (`:988-1004`), shadow check, then a **new empty entry** (`c.rs:1120`) with one result (`:1135-1142`), put at `:1144-1146`. |
| 10. Pending | `lib.rs:686-722` | The entry waits until its one result is stored (`put`, `lib.rs:563-569`) or found (`get`, `lib.rs:544-553`), then the writer task stores it (`lib.rs:509-536`). |
| 11. After a direct hit | `compiler.rs:666`, `:707-825` | `storage.get(&key)` with the entry's key. A hit writes the outputs. Any miss compiles (section 2). |

### 1.2 After the change

| Step | Change | Where |
|---|---|---|
| 4 | The engine asks the peers for a direct key too. `LocalDirect` goes (section 9.3). | `daemon.rs:154`, `:202-270` |
| 4a | Before it makes room or fetches a chunk, the engine checks the offer length against a per-namespace copy limit (16 MiB for `sccache-direct`). A longer offer is a peer fault and is skipped; the next offer is tried. | `fetch.rs:180-200` (the loop of `copy_from_any`, before `begin_copy`) |
| 4b | The copy is committed to the local store under the same key (`fetch.rs:220`, `Origin::Copy`). The next get of that key is a local hit. | no change |
| 5 | The storage learns that the bytes came from a peer (`Hit.from_peer`) and counts `direct entries from peers`. | `slicecache-api` `lib.rs:463-468`, `engine.rs:436-455`, `lib.rs:646-658` |
| 6 | A refused read is a new outcome, `Unreadable` (counted as `direct entries refused`). | `c.rs:660` |
| 6a | `read` recomputes `number_of_entries` and refuses a header over a size cap. | `preprocessor_cache.rs:210-248` |
| 7 | The lookup has a read budget, and opens with `O_NONBLOCK`. | `preprocessor_cache.rs:469-563`, `:1187-1198`, `:1282-1316` |
| 8a | `Hit` is recorded only when the result is served. A miss of the result goes to the fallback (section 2). | `c.rs:699` moves to `compiler.rs:759`; new branch at `compiler.rs:831` |
| 8b | The read entry is kept as the merge base. | `c.rs:745-748`, `:1120` |
| 9 | The new result is added to the merge base (D-06). | `c.rs:1120-1142` |
| 10 | The put names the new result key. The pending map waits for that key only (D-07). | fork `storage.rs:287`, `lib.rs:686-722` |

What is committed to the local store on B after a peer direct hit: the copy of A's direct entry (step 4b) and, after the result get, the copy of A's result (same peer path). B writes no new direct entry for that compile. On a Changed lookup, B writes the merged entry (A's results plus B's) when B's result is stored.

---

## 2. D-09: a direct hit whose result is missing (question 2)

### 2.1 Proof from the code: today the object goes under the entry's key

1. The direct hit returns `HashResult { key, .. }`, where `key` is the result key that `lookup_result_digest` took from the entry (`c.rs:684`, `:697`, `:725-726`). The compilation has `is_locally_preprocessed: false` (`c.rs:729`).
2. `get_cached_or_compile` takes that `key` (`compiler.rs:627-643`, `:651`) and calls `storage.get(&key)` (`compiler.rs:666`).
3. Each of these arms gives `CacheLookupResult::Miss(..)`:
   - `Cache::Miss` (`compiler.rs:784-791`): the result is gone or never existed.
   - `Ok(false)` after a hit (`compiler.rs:760-766`): the stored `.d` needs a basedir that this compile cannot put back.
   - an extraction error with `direct_cache_type == DirectCacheType::Hit` (`compiler.rs:771-777`).
   - `Ok(Err(_))`, a cache read error (`compiler.rs:808-816`).
   - `Err(_)`, the cache read timeout (`compiler.rs:817-824`).
4. The `Miss` arm compiles (`compiler.rs:858-868`) and then runs `storage.put(&key, entry?)` (`compiler.rs:964`) with the same `key`.

So the object of this compile goes under the result key that the entry named. The test `a_direct_hit_whose_result_is_gone_compiles` (`compiler.rs:2785-2797`) asserts exactly this: `CacheMiss(MissType::Normal, ..)` and `f.wait()` on the store future. `MockStorage::put` ignores its key (`test/mock_storage.rs:180`), so the test does not show the key, but the code does.

### 2.2 The poison path with a crafted key

- Machine P (holds the group key) writes, under the direct key `D` of source `S`, an entry whose one result names `K_X`: the well-formed result key of another compile `X` that no machine has stored yet (or whose result was evicted). The include list names headers that exist on B with the right sizes and hashes (P knows them: same toolchain).
- B compiles `S`: direct get `D` misses locally, the peer get copies P's entry, the lookup matches, and the fork returns `K_X`.
- `storage.get(K_X)` misses (also at the peers). B compiles `S` and stores `object(S)` under `K_X`.
- Later, each machine that compiles `X` and preprocesses it gets `K_X` as its normal key, and gets `object(S)`. A wrong object, and not only for B: B offers `K_X` to all peers.

This needs no existing result, so it is worse than D-11 (a wrong but existing result): a planted key waits for a future compile.

### 2.3 The change (fork, `compiler.rs` and `c.rs`)

Rule: **after a direct hit, the key of the entry is used only to read.** Every miss after a direct hit goes to the preprocessor path, and the compile stores only under the key of the preprocessed text.

1. A new variant of `CacheControl` (`compiler.rs:1654-1662`): `DirectFallback`, "do the normal lookup and store, but do not read a direct entry".
   - `c.rs:628` and `c.rs:648` compare with `CacheControl::Default`, so with `DirectFallback` the direct lookup is skipped and `direct_attempted` is false. The key and the entry write still happen (`c.rs:579`, `:1113`), as for `ForceRecache` today.
   - `compiler.rs:653-655` compare with `ForceNoCache` and `ForceRecache`, so `DirectFallback` takes the `else` branch: it does `storage.get` of the new key. This matters: the true key can be a hit (also at a peer).
   - `server.rs:1764-1768` makes only the three old variants, so `DirectFallback` is internal.
2. At the start of the `CacheLookupResult::Miss(miss_type)` arm (`compiler.rs:831`, before the dist branch at `:835`):
   ```rust
   // D-09: the key came from a direct entry, which can be a peer's. Never compile into it.
   if direct_cache_type == DirectCacheType::Hit {
       storage.record_direct(DirectOutcome::ResultGone);
       return self
           .get_cached_or_compile(service, dist_client, creator, storage, arguments, cwd,
               env_vars, CacheControl::DirectFallback, pool)
           .await;
   }
   ```
   The variables are still owned at this point: the dist branch (`compiler.rs:843-855`) passes the same ones. Because the check is at the top of the arm, it covers all five miss arms of 2.1.
3. In the fallback pass, an extraction error of a hit of the true key must still not fail the build (DIR-01): extend the condition at `compiler.rs:771` to `direct_cache_type == DirectCacheType::Hit || cache_control == CacheControl::DirectFallback`. Then that case compiles and stores under the true key, which is trusted (it was made from the preprocessed text on this machine).
4. Move `storage.record_direct(DirectOutcome::Hit)` from `c.rs:699` to `compiler.rs:759` (`Ok(true)` with `direct_cache_type == DirectCacheType::Hit`). So "direct hits" keeps its meaning "the entry gave the result and the preprocessor did not run", which D-15 depends on. Each compile still records one outcome: `Hit`, or `ResultGone` (a miss kind).
5. The fallback pass starts its direct entry from empty: it did not read the entry (the lookup is skipped). The new entry replaces the stored one when its result is stored, so a crafted result leaves the entry. Other results of the old entry are lost: a later miss at worst.
6. In verify mode a found entry never gives `DirectCacheType::Hit` (`c.rs:686-696` gives `Verified`, and the compile uses the preprocessed key, `c.rs:1011-1068`). So verify mode is already safe from D-09, and the fallback never runs there.

### 2.4 Can the verify-mode code be used? (D-09 discretion)

No. Verify mode acts at the lookup (`c.rs:686-696`), before the result get. The D-09 case is known only after the result get (`compiler.rs:666`). The fallback uses the re-entry pattern of the dist path (`compiler.rs:836-855`) with its own `CacheControl` variant. It does not use `ForceRecache`: that variant skips the get of the true key (`compiler.rs:655-664`).

### 2.5 Cost

One preprocess, plus a get of the true key. When the true key equals the gone key (an honest entry whose result was evicted), that get asks the peers again. A healthy peer answers "missing" in its own answer time. A peer that does not answer costs its find deadline (at most `FIND_WAIT` = 1 s, `fetch.rs:22`), and the breaker skips it after 3 faults (`health.rs:38`). No memo in this phase (D-13).

### 2.6 Tests (fork, `compiler.rs` tests)

`MockStorage` gets a record of the keys of `put` and `get` (today `put` ignores its key, `test/mock_storage.rs:180`).

- `a_direct_hit_whose_result_is_gone_preprocesses` (replaces `a_direct_hit_whose_result_is_gone_compiles`): an entry that names `"d".repeat(64)`, whose result get misses. The mock sees one preprocessor run. The put keys do not hold `"d".repeat(64)`; they hold the key of the preprocessed text. Outcomes: `[ResultGone]`.
- `a_crafted_result_key_is_never_a_store_key`: the same, with the true key a hit in the second get: no compile, no put, the object is the one of the true key.
- `a_direct_hit_that_cannot_write_its_outputs_compiles` (kept, changed): first get a hit that cannot be written, then the fallback preprocesses, its get of the true key is the same hit, the write fails again, and the compile runs. The put key is the true key. The build does not fail.
- `a_fallback_after_each_kind_of_miss`: `Ok(false)` (depfile), read error, timeout: each gives one preprocessor run and no put under the entry's key.

---

## 3. Merge (D-06, D-07) (question 3)

### 3.1 Keep the read entry in `c.rs`

- Add `let mut merge_base: Option<PreprocessorCacheEntry> = None;` before the lookup (near `c.rs:638`).
- In the `None` arm of `found` (`c.rs:745-748`), set `merge_base = Some(preprocessor_cache_entry)`, as `VerifyAgainst` keeps it at `c.rs:690-694`.
- A read that failed (`c.rs:660`) and a lookup join error (`c.rs:677-683`, which makes `PreprocessorCacheEntry::new()`) leave `merge_base` empty: D-06 "an entry that `read` refused is not merged".
- Verify outcomes (`c.rs:1031-1065`):
  - `VerifyOk`: no write (`preprocessor_key = None`, `c.rs:1033`). No change.
  - `VerifyMismatch`: the entry is removed (`c.rs:1063`). The new entry starts from empty. It must not hold the removed result, because the later put of the same key wins over the removal (trait contract, `storage.rs:307-311`). So `merge_base` stays `None` in the verify path.
  - `VerifyFailed`: no write (`refuse_entry`, `c.rs:1042-1047`).
- At `c.rs:1120` use `let mut preprocessor_cache_entry = merge_base.unwrap_or_default();`.
- The D-09 fallback pass (section 2.3) reads no entry, so it starts from empty.

### 3.2 What the "start over" bounds of the fork do

In `add_result_with_probes`:
- More than 100 results before the add (`preprocessor_cache.rs:318`): all results go, the count is 0 (`:337-338`), then the new one is added. So an entry has at most 101 results after an add, and `within_bounds` allows 101 (`:234`).
- More than 10,000 includes in total with the new result (`:404-415`): all results go (`:414`). **The count is not set back to 0 there**, so it stays too high for the rest of the call (upstream code). Fix: set `self.number_of_entries = 0` at `:414`.
- The 10,000 bound counts includes only. The 200,000-record bound of `within_bounds` (`:243`) also counts absent places and probes, and `add_result_with_probes` does not check it. So a merged entry can pass the add and still be one that `read` refuses. Add a check after the add in `c.rs`:
  ```rust
  if preprocessor_cache_entry.within_bounds().is_err() {
      preprocessor_cache_entry.keep_only(&key); // new method: drop every other result
  }
  ```
- Effect for large C++ sources: at about 2,000 headers per result, an entry holds about 5 results before the 10,000 bound clears it. The merge helps most for small and middle sources. This is stock behavior and is safe (a lost result is a later miss).

### 3.3 `number_of_entries` is untrusted (new gap that the merge opens)

`number_of_entries: usize` is a field of the stored bytes (`preprocessor_cache.rs:83`). `read` does not check it (`:210-228`). The merge then runs:
- `includes.includes.len() + self.number_of_entries` (`:404`): overflow with `usize::MAX`.
- `self.number_of_entries -= entry.get().includes.len()` (`:418`) in the `Occupied` branch (the compile makes a result key that the entry already has): underflow with 0.

The workspace sets no profile, so overflow checks are on in test and debug builds (a panic in the server task) and off in release (a wrong count). Today this code never runs on a read entry, because `c.rs:1120` makes a new one. **Fix in `read`:** after the decode, set `entry.number_of_entries` to the sum of `includes.len()` over all results. Test: an entry with a crafted `number_of_entries` of 0 and of `usize::MAX`, merged with a result of the same key and of a new key: no panic, and the count equals the real sum.

### 3.4 How the storage learns the new result key: the trait change

The storage cannot see which result is new: the entry is a `BTreeMap` with no order of age (`preprocessor_cache.rs:87`). Change the trait method (fork `src/cache/storage.rs:284-294`):

```rust
/// Insert a preprocessor cache entry at the given preprocessor key, overwriting the entry if
/// it exists. `new_result_key` names the result that this compile stores now; it is one of
/// the results of the entry. The other results were read from the cache (a local entry, or
/// a copy of a peer's entry) and may not be stored: a direct hit of such a result is a
/// preprocess (see `get_cached_or_compile`).
async fn put_preprocessor_cache_entry(
    &self,
    _key: &str,
    _preprocessor_cache_entry: PreprocessorCacheEntry,
    _new_result_key: &str,
) -> Result<()> {
    Ok(())
}
```

Every implementation and caller changes (the compiler finds each):

| File | Line | Change |
|---|---|---|
| `src/cache/storage.rs` | 287 | the default, above |
| `src/compiler/c.rs` | 1144-1146 | pass `&key` (the result key of this compile) |
| `src/cache/disk.rs` | 267; test 361 | take and ignore the new argument |
| `src/cache/multilevel.rs` | 916, 934 | pass it to each level |
| `src/cache/readonly.rs` | 132; test 230 | take and ignore |
| `src/cache/ipc_storage.rs` | 194-218 | send it |
| `src/protocol.rs` | 35 | `StoragePutPreprocessorEntry { key, entry_bytes, result_key: String }` |
| `src/server.rs` | 1153-1162 | pass `&result_key` |
| `src/test/mock_storage.rs` | impl | record it |
| `src/cache/multilevel_test.rs` | 984, 1389 | test impl and call |
| `src/cache/cache.rs` | 483, 506 | test calls |
| `crates/slicecache-sccache/src/lib.rs` | 686-722 and tests | see 3.5 |

The IPC protocol is between a client and a server of the same binary, so the new field needs no version step. `IpcStorage` (client-side mode) does not forward `remove` or `withdraw` today; slicecache does not use that mode (`lib.rs:571-572`).

The doc of `result_keys` (`preprocessor_cache.rs:259-260`) says the storage waits for each result; change it to "for the new result".

### 3.5 The pending map and IN-04 in `slicecache-sccache`

New `put_preprocessor_cache_entry(key, entry, new_result_key)`:
1. If `new_result_key` is not in `entry.result_keys()`, or the entry has no result: drop and count (`dropped`). This replaces the IN-04 rule "exactly one result" (`lib.rs:691-696`).
2. If `entry.within_bounds()` fails: `keep_only(new_result_key)`. A storage writes no entry that `read` refuses (doc at `preprocessor_cache.rs:232`).
3. Serialize. Over `MAX_DIRECT_ENTRY` (`lib.rs:702`): `keep_only(new_result_key)` and serialize again. Still over: drop and count (today's rule). Without this step a merged entry that grows over 16 MiB would be dropped at each put, the old entry would stay, and the key would be "changed" on every compile, for ever.
4. `Pending { result_key: new_result_key, direct_key, bytes }`. `flush` (`lib.rs:441-458`), `withdraw` (`lib.rs:676-680`, called with the compile's key at `compiler.rs:917`) and `drop_pending` (`lib.rs:461-464`) work on `result_key` and need no change.

The module doc (`lib.rs:7-9`) and `DirectCounters::dropped` doc (`lib.rs:131-132`) change: "a direct entry is stored only after its new result is stored; the older results of a merged entry may be gone, and a hit of such a result is a preprocess (D-09)". The rule is now a speed rule, as D-07 says.

IN-04 test `an_entry_without_exactly_one_result_is_not_written` (`lib.rs:1335-1361`) becomes:
- `a_merged_entry_waits_for_its_new_result_only`: entry with `r1` and `r2`, new `r2`. `put("r1")` writes nothing; `put("r2")` writes the entry with both results.
- `an_entry_that_does_not_name_its_new_result_is_not_written`: new `r3` not in the entry: dropped, counted.
- `an_empty_entry_is_not_written`: kept from the old test.
- `a_merged_entry_over_the_limit_keeps_only_its_new_result`: two results of about 9 MiB each: the written entry has `r2` only.

### 3.6 Verify removal and a merged entry

`remove_preprocessor_cache_entry(key)` (`lib.rs:664-672`) drops every pending entry of the key, queues a tombstone, and marks the key `removed`. The compile then puts its new entry (from empty, 3.1), which waits for its result and goes into the writer queue after the tombstone. So the order is tombstone, then new entry. No change is needed for the merge: the verify path never merges.

### 3.7 Several peers and races (D-08)

- First offer wins: `copy_from_any` copies the first offer that comes (`fetch.rs:181-201`).
- A local put and a copy of the same key: each goes through the commit, and the last commit wins (`commit.rs`, `Origin::Copy` and `Origin::Put` in the same queue). The cost is a lost result: a later miss.
- Two machines, one key: A has `{R_A}`. B copies it, the lookup is Changed (B's headers differ), B preprocesses, B writes `{R_A, R_B}`. On B both results are findable: `R_A` through its result copy from A, `R_B` locally. This is the Pitfall 15 test (section 11 of the research file).

---

## 4. Structural checks of a received entry (D-10, question 4)

### 4.1 Inventory

| Case | Today | Code | Existing test | Gap and change |
|---|---|---|---|---|
| More than 101 results | refused at read | `preprocessor_cache.rs:234-236` | `an_entry_over_the_bounds_is_not_read` (`:2293`) | none; add a peer-level test (through the storage) |
| More than 200,000 records | refused at read | `:237-245` | same | none |
| Entry over 16 MiB | a miss, but after the copy | `lib.rs:419-422` | `a_body_fault_of_the_direct_get_is_an_error_and_a_long_entry_is_a_miss` (`lib.rs:1078`) | **gap**: the engine must check the offer length before it fetches a chunk (4.2) |
| Bad result key (`../x`, wrong length, uppercase, not hex, empty) | refused at read | `:222-224`, `is_result_key` `:1582-1584` | `an_entry_with_a_bad_result_key_is_not_read` (`:2866`) | none |
| Well-formed result key with no result | compile into that key | `compiler.rs:964` | `a_direct_hit_whose_result_is_gone_compiles` (asserts the bad behavior) | **gap**: D-09 (section 2) |
| FIFO, `/dev/zero`, `/dev/null`, a folder | a miss, not opened | `:486-503` (`symlink_metadata`, then `metadata` for a symlink, `is_file`) | `an_include_that_is_not_a_file_does_not_match` (`:2270`, `/dev/null` and a FIFO) | add a folder and a symlink to a FIFO to the test |
| Symlink to a regular file that becomes a FIFO after the check | the open blocks | `:1295` (`File::open`), `:1188` | none | **gap**: open with `O_NONBLOCK` (4.5) |
| Path with a NUL byte | a miss (std gives `InvalidInput`) [ASSUMED: Rust std behavior] | `:486`, `:504-511` | none | add a test |
| Very long path | a miss (`ENAMETOOLONG`) [ASSUMED: OS behavior] | same | none | add a test (a path of 64 KiB) |
| Folder index out of range (absent list or probe) | a miss, no panic | `LookupFolders::new` sizes `folders` like `result.folders` (`:747`); `file_at` returns `None` on `folders.get_mut(index)?` (`:763`) before the index at `:766`; `nothing_shadows` and `probes_unchanged` turn `None` into `false` (`:706-708`, `:570-573`); `explain` uses `folders.get` (`:692`) | none | add a test (index `u32::MAX` in an absent record and in a probe) |
| Unknown `FORMAT_VERSION` | refused at read | `:216-217` | `an_entry_of_another_format_is_not_read` (`:2895`, format 2) | add format 7 at the storage and peer level (D-12) |
| Truncated bytes | refused at read (bincode EOF) | `:219` | `an_unreadable_entry_is_counted_as_no_entry` (`compiler.rs:3576`) | its outcome becomes `Unreadable` (D-14) |
| bincode length prefix that claims a very large size | an error, no large allocation | 4.3 | none | add a test; do **not** change the options |
| `number_of_entries` crafted | not checked | `:83`, `:404`, `:418` | none | **gap** (3.3) |
| A header whose size is very large | read whole into memory | `:1192-1198` | none | **gap** (section 5) |
| Tombstone `[0]` from a peer | `None` | `lib.rs:656`; `TOMBSTONE` `lib.rs:69` | `a_removed_direct_entry_reads_as_no_entry` (`lib.rs:1117`), `a_full_queue_keeps_the_removal` (`:1223`), both local | add a peer-level test: B copies A's tombstone, the fork sees no entry, B preprocesses and writes its own entry |

Every case ends as a miss or a preprocess. None can fail the build: a read error is `None` (`c.rs:1437-1443`), a lookup error is `false`, a join error is a miss (`c.rs:677-683`).

### 4.2 The offer length before the copy

Today `begin_copy` refuses `offer.len > self.limits.max_entry_bytes` (`fetch.rs:235-238`) before `reach(&mut space, offer.len)` (`:243`) and before any fetch. The limit is global (the config value). Change: a per-namespace copy limit, injected by the composition root (no global):

```rust
pub struct Limits {
    pub max_entry_bytes: u64,
    /// A copy from a peer of an entry in one of these namespaces has at most this many
    /// bytes. A longer offer is a fault of its peer and is skipped before any chunk is
    /// fetched; the next offer is tried. A local put keeps `max_entry_bytes`: the front end
    /// checks its own limit.
    pub max_copy_bytes: &'static [(&'static str, u64)],
    pub commit_wait: Duration,
    pub durability: Durability,
}
```

- A static slice keeps `const NO_LIMITS` (`tests/engine.rs:36-40`) a `const` and `Limits` cheap.
- `begin_copy` takes `min(max_entry_bytes, the namespace value)`. The check stays before `reach()`.
- `daemon.rs` passes `&[(DIRECT_NAMESPACE, MAX_DIRECT_ENTRY)]`. `MAX_DIRECT_ENTRY` (`lib.rs:59`) becomes `pub`.
- Only copies: a local put of a long direct entry is refused by the storage already (`lib.rs:702-709`), and a daemon-level test must be able to put a 17 MiB entry on A to test B's refusal.
- Behavior on an over-limit offer: **skip that offer and try the next one**. Do not keep today's `Err(TooLarge)` from `begin_copy` for this case: `self.begin_copy(key, offer).await?` (`fetch.rs:199`) ends the whole get, so one crafted peer would hide the honest offers of the same key. Offers of one direct key can differ (D-08: peers can hold different entries for one key). So the namespace check goes into the loop of `copy_from_any`, after the offer is taken (`fetch.rs:181-190`) and before `begin_copy`: over the limit, record a peer fault (`asked.fault(&peer, Part::Copy, ..)`, the same call as `fetch.rs:225`; the exact `PeerFault` value is the plan's choice) and `continue`. An honest peer never offers a direct entry over 16 MiB, because its storage does not write one (`lib.rs:702-709`), so the fault is correct, and after 3 faults the breaker skips that peer (`FAULTS_TO_SKIP`, `health.rs:38`). The global `max_entry_bytes` check in `begin_copy` stays as it is (existing tests depend on it).
- A `PeerLookup` wrap cannot see offers, so the check cannot live in `LocalDirect`.

The find answer itself is bounded: `MAX_ANSWER` = 16 MiB on the wire and after decompression (`wire.rs:20`). A 1 GiB offer is a chunk list of about 0.8 MiB (the wire comment says 16 MiB is "the list of an entry of 4 GB", `wire.rs:19`), so it arrives and is refused by the length.

### 4.3 bincode: does `deserialize` need a limit?

- `bincode::deserialize` in 1.3.3 is `DefaultOptions::new().with_fixint_encoding().allow_trailing_bytes().deserialize(bytes)` (`bincode-1.3.3/src/lib.rs:177-184`). The limit of `DefaultOptions` is infinite.
- The reader is a slice reader. A byte buffer or a string of claimed length `n` is refused when `n` is more than the bytes that are left (`de/read.rs:47-50`, used by `get_byte_buffer` at `:126-128` and `read_vec` at `de/mod.rs:93-97`). The `Bytes` and `deserialize_os_string` helpers use `deserialize_byte_buf` (`preprocessor_cache.rs:1395`), so they are covered.
- A sequence or map of claimed length `n` does not allocate `n` elements: serde's `Vec` visitor uses `size_hint::cautious`, which caps the first allocation at 1 MiB (`serde_core-1.0.230/src/private/size_hint.rs:12-23`). Each further element needs its own bytes from the slice. `BTreeMap` does not preallocate.
- So the memory of one decode is a small multiple of the entry length, and the entry is at most 16 MiB (4.2, and `lib.rs:419`).

**Recommendation: do not add `with_limit`.** It adds no bound here, and a wrong option set changes the format: `DefaultOptions::new()` alone uses varint encoding, not the fixint encoding of `bincode::deserialize`. Add a test instead: an entry whose `results` map, whose `includes` vector and whose path bytes each claim `u64::MAX` elements is an error, and the test process stays within a small heap (the test finishes; a large allocation would abort).

### 4.4 NUL bytes and long paths

A path is an `OsString` from bytes (`preprocessor_cache.rs:1361`). `std::fs::symlink_metadata` of a path with an inner NUL returns an `InvalidInput` error, and a path over `PATH_MAX` returns `ENAMETOOLONG` [ASSUMED: Rust std and OS behavior; the plan's test confirms]. `result_matches` turns any error into `false` (`:504-511`). The absent and probe checks only `stat` (`metadata`, `is_dir`, `:768`, `:786`). An absent record says "no file of this name was here". A stat error makes `file_at` return "no file" (`:786`), which agrees with the record, so the result can still match. This is correct for a NUL or long spelling: the compiler cannot open such a name either, so it cannot shadow a header. No code change; add the tests.

### 4.5 Symlink to a FIFO: the gap between `stat` and `open`

`result_matches` checks `is_file` (`:493-501`), then `file_digest` opens the path again (`digest_cache::file_digest`, `:1295`; without the memo `read_regular_file`, `:1188`). If the file becomes a FIFO in between, `File::open` blocks until a writer comes. `read_open_file` checks `is_file` only after the open (`:1194`). Only a local user who can write into the include folder can do this (a peer cannot make files on B), so this is a local denial of service, not a wrong object. The fix is small and Pitfall 7 item 3 asks for it:

```rust
#[cfg(unix)]
fn open_regular(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    // A FIFO opens at once with O_NONBLOCK, and the `is_file` check after the open refuses
    // it. A regular file reads as before: O_NONBLOCK has no effect on it.
    std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path)
}
```

A `#[cfg(not(unix))]` twin is a plain `File::open` (Windows has no FIFO in the file system; the `is_file` check after the open stays). Use it at `:1188` and `:1295`. `libc` is a dependency of the fork (`Cargo.toml:75`), and the fork already uses `custom_flags` (`server.rs:114`). Test: `read_regular_file` of a FIFO with no writer returns an error within 10 s (the same deadline pattern as `an_include_that_is_not_a_file_does_not_match`).

---

## 5. Bounded work per lookup (Pitfall 7 item 3, question 5)

### 5.1 What bounds exist today

- At most 101 results and 200,000 records per entry (`:234-245`). So at most about 200,000 `stat` calls per lookup, plus one per folder and first folder (memoized per lookup, `:735-738`).
- A header is hashed only if its size equals the recorded size (`:488-490`).
- The first changed header ends the check of a result (`:557-559`).
- The digest memo (`FileDigests`, at most `MAX_FILE_DIGESTS` = 100,000 files, `:1088`) keeps the digest of a settled file (older than 2 s, `:1217`). So a header named in many results is read once per lookup, and once per server while it does not change.
- A header is read at most to its length plus one byte (`:1196`).

### 5.2 Why this is not enough

- **Memory.** `read_open_file` reads the whole file into a `Vec` (`:1195-1196`). The entry can name any regular file with its exact size: a 20 GB disk image, a large library. The lookup then needs 20 GB of memory. This is not a miss; it can end the server. A group-key holder with the same toolchain knows such sizes.
- **Time.** An entry can name up to 200,000 existing files with their sizes. With more than 100,000 distinct files the memo clears itself during the lookup (`:1303-1305`), so the same entry costs the full read again at each compile of that source. Files younger than 2 s are never kept, and a file named in 101 results is then read 101 times.

### 5.3 The bound

1. **A size cap per header**, checked in `within_bounds` (so `read` refuses the entry, and the storage writes none): `MAX_INCLUDE_BYTES`. Recommended value: 256 MiB [ASSUMED: no real header is near this; `#embed` is refused by rule already, `direct_rules`]. `add_result_with_probes` records `file_size` (`:362`), so the check is on the stored value.
2. **A read budget per lookup**: `MAX_LOOKUP_READ_BYTES`, the bytes that one `lookup_result_digest` may read from disk (memo hits are free). Recommended value: 1 GiB [ASSUMED]. Over the budget the lookup returns `None` (a miss, `Changed`). Implementation: `file_digest` returns whether it read the file (the memo path at `:1289-1291` did not); `result_matches` takes `&mut u64` left, and subtracts `meta.len()` before a read; `lookup_result_digest` makes the budget (`:439-464`).
3. The stat count stays bounded by the record bound (200,000). No time budget on a clock: the fork has only a wall `FileClock` (`:1073-1085`), and a byte budget is exact and testable with no clock.

Tests: an entry that names a file over `MAX_INCLUDE_BYTES` (a sparse file made with `set_len`, no disk use) is refused at read; an entry whose results name files that add up to more than the budget (sparse files, each with a different digest in the entry, memo off or files younger than 2 s) gives `None` and reads no more than the budget plus one file (check with a counting `FileDigests` clock or a read counter).

The plan must log or count the largest bytes read by one lookup in the D-15 run, so the owner sees the margin (measurement only in day time, section 11).

---

## 6. Trust: a well-formed wrong entry (D-11, question 6)

### 6.1 What such an entry can do, compared with a wrong result entry today

| Writer holds the group key and writes | Can it be found by a check on B? | Effect on B |
|---|---|---|
| A wrong result under a correct key (possible today, since Phase 4) | No: B checks each chunk by hash, but the hash is of the bytes that the writer made | B uses a wrong object for that key |
| A direct entry that names a wrong but existing result (D-11) | No: the include list matches, and the result exists | B uses that result, which is a wrong object for this source |
| A direct entry that names a result that does not exist (D-09) | Yes, after the change: B preprocesses and stores only under the true key | A miss and a preprocess. **Without the D-09 change: B plants `object(S)` under that key for all machines** |
| A direct entry with wrong includes | Yes: each header is checked by size and hash, and the shadow and probe checks run (`:469-563`) | A miss |

So after the D-09 change, a direct entry gives a group-key holder no power that it does not have today. Verify mode checks every direct hit, also a hit of a peer's entry: a found entry always runs the preprocessor and the compile uses the preprocessed key (`c.rs:686-696`, `:1011-1068`).

Two new facts for the docs:
- A direct entry holds the paths, sizes and hashes of the headers that the compile read. A header outside every basedir keeps its absolute path (`relativize_include`, `:1510-1529`), for example a system header or a folder in a home folder. With sharing on, each group-key holder can read them. Today the same holders can already read the result entries.
- A machine that removed a wrong entry in verify mode still offers the old entry to its peers until the tombstone is stored (the offer reads the index, `fetch.rs:534-567`; the `removed` set is only in the sccache storage). If the store does not take the tombstone (`direct removals lost`), this lasts until a new entry of the key is stored or the server restarts. This is accepted for this phase: the precondition is "verify shows zero mismatches", and a mismatch is a bug to report. A small fix for a later phase: the composition root gives the engine's offer a filter of the keys in the `removed` set.

### 6.2 Exact docs text

**`docs/cpp.md`**, a new subsection after `### Verify mode` (line 292-304), before `## Limits`:

> ### Direct entries from other machines
>
> When the store of a machine has no direct entry for a compile, the server asks its peers for one, in the same way as for a result entry: with the same time limits and the same breaker (see [Slow or broken peers](#slow-or-broken-peers)). A machine never sends a direct entry that nobody asked for, and it writes its own direct entries only into its own store. An entry that verify mode removed on this machine is never asked from a peer.
>
> A direct entry from a peer is checked in the same way as a local one (see [What the direct key holds](#what-the-direct-key-holds)). An entry longer than 16 MiB is not copied. When the entry names a result that is not in the cache, the compile runs the preprocessor and stores the object only under the key of the preprocessed text, never under the key that the entry names.
>
> Until signed entries ship (TRUST-01), each holder of the group key can write a direct entry that other machines use. Such an entry can name a wrong result that exists, and no check on the other machine can find this. A holder of the key can already write a wrong result entry, so this gives it no new power. Verify mode checks each direct hit, also a hit of an entry from a peer.
>
> A direct entry holds the paths, sizes and hashes of the headers that the compile read. A header outside the project folder keeps its absolute path, for example a system header or a folder in your home folder. Each machine with the group key can read these entries.

**`docs/cpp.md` line 187** (first bullet of `## Direct mode`) changes to:

> - A direct entry is written only after the result entry that it names is stored. When a direct entry names a result that is not in the cache (it was removed to keep the size limit, or the entry came from a peer), the compile runs the preprocessor, as with no entry. The write does not hold the compile.

**`docs/cpp.md` line 251** (end of `### What the direct key holds`), add after "...and it is not opened.":

> A header larger than 256 MiB, or a lookup that would read more than 1 GiB of headers, is a miss too.

(Only if the plan takes those values; the numbers must match the constants.)

**`docs/setup.md` line 55** (`**Who can read and write.**`), add after "...not that a machine compiled it honestly.":

> This also holds for the direct entries of C and C++ builds: until signed entries ship (TRUST-01), each holder of the group key can write a direct entry that other machines use (see [Direct entries from other machines](cpp.md#direct-entries-from-other-machines)).

**`README.md` line 102** (`**Trust.**`), add after the first sentence:

> This includes the direct entries of C and C++ builds, which a machine gets from its peers.

The stats tables of `docs/cpp.md` (`### When a compile does not use direct mode`, the lines before 240) get the new counters of section 10.

---

## 7. Version safety and the inputs of the direct key (D-12, question 7)

### 7.1 `FORMAT_VERSION`

- Value: `const FORMAT_VERSION: u8 = 8;` (`preprocessor_cache.rs:65`).
- In the key: `m.update(&[FORMAT_VERSION]);` (`:967`).
- In the value: `buf.write_all(&[FORMAT_VERSION])?;` (`:254`), checked at `:216-217`.
- So machines of another format look up other keys (a miss with no entry), and a value of another format under the same key is refused (`UnknownFormat`). No error reaches the build.
- The golden test `a_direct_key_of_fixed_inputs_does_not_change` (`:2833-2861`) pins the key.

### 7.2 What the direct key holds (`:962-1024`)

1. `compiler_digest` (`:963`): the file digest of the compiler plus its detected version (`c.rs:276-295`; the version is `__VERSION__` from the detection run, `compiler.rs:2188`).
2. `plusplus` (`:966`), `FORMAT_VERSION` (`:967`), the language (`:968`), multiarch (`:971-973`).
3. The arguments, with the basedirs cut (`:974`, `hash_arguments`).
4. The extra hash files (`:975-977`), the assembler digest (`:981-983`).
5. The variables of `KEY_ENV_VARS` (13, `:794-812`) and `DIRECT_KEY_ONLY_ENV_VARS` (`DEVELOPER_DIR`, `TOOLCHAINS`, `GCC_EXEC_PREFIX`, `COMPILER_PATH`, `SOURCE_DATE_EPOCH`, `:819-825`), at `:985-991`. `SDKROOT` is in `KEY_ENV_VARS` (`:809`).
6. The working folder relative to the tree root, or absolute with no root (`:995-997`, `:1035-1053`).
7. The dependency flag names (`:999`, `:843-865`).
8. The input path with the basedirs cut (`:1008-1013`) and the source digest (`:1014-1020`).

Checked on the hit, not in the key: each header by path, size and hash (`:476-560`); the earlier folders of the search path, including the built-in folders of the `-E -v` run, as absent records (`:702-721`); the `__has_include` probes (`:567-584`); the tree pin (`ValidFor`, `:176-202`, `:455-458`).

### 7.3 Cross-machine checks

- **`ValidFor::Tree`.** A result with a header or folder under another basedir, or a relative spelling outside every basedir, is pinned to the tree root of the writer (`:348-393`). On B, a result pinned to A's root is skipped unless B's root has the same bytes (`:197`). Safe: a miss.
- **Absolute system headers.** They keep their absolute path. On B the same path must exist with the same size and hash. Safe: a miss if not.
- **Extra roots.** A header under another basedir pins the result (above). Safe.
- **Home folders.** A header under A's home that B does not have is a miss. Safe.
- **The SDK on macOS.** `DEVELOPER_DIR`, `TOOLCHAINS` and `SDKROOT` are in the key. Without them, the `/usr/bin/cc` shim resolves through `/var/db/xcode_select_link` (`linked.rs:64-76`); the SDK headers are checked by path and hash, and the detected version is in the compiler digest. [ASSUMED] that this is safe: a hit does not compare the built-in search list of B with the list that the entry was written under. The absent records cover the earlier folders of the writer's list, but a folder that only B's list has is not checked. Example: two SDKs installed, and the xcode-select link of A and B point at different ones, with the same compiler binary. Then B's preprocessor would search other folders, but a direct hit on B uses A's header paths if they exist on B with the same bytes. The widened option (a) of section 12 closes this too.
- **Gap: compiler configuration that is not in the binary.** A clang default configuration file (for example a `<triple>-clang.cfg` next to the binary or in a system folder) or a GCC specs file can add `-D`, `-I` or `-include` without a change of the compiler binary or of `__VERSION__` [ASSUMED: clang 16+ and GCC behavior, not checked in this session]. An explicit `--config` refuses direct mode (`clang.rs:1508-1509`), but a default file does not. The predefined macros of the `-E -v -dM` run are kept only as names, for the probe rule (`search_list.rs:64-72`). So two machines with the same compiler and different default configuration files get the same direct key, the same header list, and a direct hit on B gives A's result, whose preprocessed text had other macros. On one machine this needs a change of the configuration between builds; with peers it needs two machines that differ. See section 12.

---

## 8. The cost of a peer ask on a direct miss (D-13, question 8)

- The finds of one get run at the same time, each under its find deadline (`fetch.rs:166-173`). The deadline is at most `FIND_WAIT` = 1 s (`fetch.rs:22`) and at least `FIND_FLOOR` = 250 ms, four times the recent average answer time (`health.rs:27-28`, `:40-41`, `:166-172`).
- A skipped peer is not asked (`fetch.rs:161-164`), so it adds nothing.
- A peer that answers "missing" ends its find at once; the get ends when the last find ends (`fetch.rs:183-189`).
- So a direct miss with one slow peer costs at most that peer's find deadline. The direct get then goes to the preprocessor (no parallel preprocess, D-13).

Where the Phase 14 virtual-clock tests are: `crates/slicecache-core/tests/engine.rs`, `ScriptedPeer` with `Act::Delay(d)` and `Act::Freeze` (about line 1420-1500), `frozen_get` (`:1509-1520`), `peer_health_a_frozen_find_costs_its_deadline_only` (`:1524`), `peer_health_three_faults_skip_the_peer` (`:1579`). The core does not know `DIRECT_NAMESPACE`, so the direct case goes into the `daemon.rs` tests, which build the engine from in-memory parts with `VirtualClock` and `MemTransport` (`daemon.rs:447-481`). New tests there (a small delayed `PeerService` on the virtual clock, as `ScriptedPeer` does):
- `a_direct_miss_with_a_peer_that_answers_after_900_ms`: the peer has no entry and answers after 900 ms. `engine.get(direct key)` is `None` and the clock is at 900 ms, not more.
- `a_direct_miss_with_a_fast_peer_that_goes_slow_costs_its_deadline`: after some fast answers the find deadline is 250 ms; an answer after 900 ms ends at 250 ms as a timeout.
- `a_direct_miss_with_a_skipped_peer_costs_nothing`: after 3 faults the peer is skipped; the get ends with the clock unchanged and no find.

---

## 9. Get only, no push; removed keys (D-02, D-04, question 9)

### 9.1 There is no push path

- The wire protocol has four requests: `Hello`, `Bye`, `Find(EntryKey)`, `Fetch(Vec<ChunkId>)` (`wire.rs:33-42`), and the answers `Hello`, `Missing`, `Offer`, `Chunks`, `Failed` (`wire.rs:44-53`). No request stores data on a peer.
- The `Transport` trait has `connected`, `askable`, `find`, `fetch`, `traffic` (`slicecache-api` `lib.rs:421-441`). No put.
- The engine calls the transport only in `copy_from_any` (`fetch.rs:169`, `find`) and `fetch` (`fetch.rs:391`), and reads `traffic` and `connected` for stats (`engine.rs:724`, `:737`). A put (`engine.rs` `store`, `commit.rs`) never reaches the transport.

Test (guard against a future change), in `daemon.rs` tests: `a_direct_put_sends_nothing_to_a_peer`: engine with a connected `MemTransport` peer; `engine.put(direct key, ..)`; then `transport.finds() == 0` and no fetched chunk (`mem.rs:859-877`).

### 9.2 A removed key asks no peer

- In the server, `get_preprocessor_cache_entry` answers `Ok(None)` for a key in the `removed` set before any store call (`lib.rs:650-652`). So there is no engine get and no find.
- A stored tombstone is a local hit in the engine (`engine.rs:666-669`), so `get_from_peers` does not run; the storage then turns `[0]` into `None` (`lib.rs:656`).

Tests: `slicecache-sccache` `a_removed_key_makes_no_cache_get` (the `Fake` counts its gets, `lib.rs:792`); `daemon.rs` `a_stored_tombstone_sends_no_find` (put `[0]` under a direct key, get it, `finds() == 0`).

### 9.3 `LocalDirect` (D-03)

`LocalDirect` (`daemon.rs:202-270`) exists only for D-23 and to own the `Weak<dyn PeerService>` of the node. Recommendation: remove it.
- The peers part becomes `Arc::new(AskAllPeers(transport.clone()))` (`daemon.rs:154`).
- The node gets `Arc::downgrade(&service)` where `service: Arc<dyn PeerService> = engine.clone()` (`daemon.rs:180`). `Node::serve` takes a `Weak` (`crates/slicecache-net-libp2p/src/node.rs:320`: `pub fn serve(&self, service: Weak<dyn PeerService>)`), so there is no cycle through the transport: the Weak ends when the engine drops. The ownership note at `daemon.rs:183-184` ("The engine owns `local` as its peers part, so the Weak lives as long as the engine") then no longer applies.
- The one place that decides stays the composition root: `engine()` in `daemon.rs`, which is used by the daemon and by the sccache server (`sccache_main.rs:504`), and which also injects the copy limit (4.2). D-05 keeps this reversible: a later setting can put a filter back there.
- Tests: `the_direct_namespace_has_no_peer_candidates` and `the_direct_namespace_is_never_offered` (`daemon.rs:419-440`) go with the type. `a_dropped_engine_offers_nothing` (`:483-503`) guards a lifetime rule, not D-23: keep it, changed to the Weak of the engine (after the engine drops, the Weak does not upgrade and the node offers nothing). `a_direct_miss_sends_no_find_to_a_peer` (`:446-481`) turns around: `a_direct_miss_copies_the_entry_of_a_peer` (the peer has a valid entry; the get returns its bytes; `finds() == 1`). `peers.rs` `direct_entries_stay_local` (`:290-312`) turns around: `direct_entries_come_from_the_peer`.

---

## 10. Counters (D-14, question 10)

### 10.1 How the storage knows that a peer copy served the get

`slicecache_api::Hit` has only `len` and `body` (`lib.rs:463-468`). The engine knows the origin: `hit(.., Outcome::Peer, ..)` for a copy (`engine.rs:428`, `:436-455`). Smallest change: add `pub from_peer: bool` to `Hit`, set from `outcome == Outcome::Peer` in `Engine::hit`. Constructors to update: `engine.rs:450`, `slicecache/src/keep_alive.rs:128` (pass it through), the `Fake` in `slicecache-sccache` tests (`lib.rs:802`), `slicecache-crsh/tests/protocol.rs:460`.

`load_at_most` (`lib.rs:410-429`) returns the flag with the bytes. `get_preprocessor_cache_entry` counts `from_peers` when the flag is set and the bytes are not the tombstone.

### 10.2 The counters

| Counter | Source | `slicecache stats` line | `--json` key | `sccache --show-stats` line | In the miss partition? |
|---|---|---|---|---|---|
| direct entries that a peer copy served | storage, 10.1 | `direct entries from peers` | `direct_from_peers` | `Direct entries from peers` | no (a count of copies) |
| entries that `read` refused | fork, new `DirectOutcome::Unreadable` at `c.rs:660` (not `EntryRefused`, which exists for entries that are not written, `storage.rs:38-63`) | `direct misses, refused` | `direct_misses_refused` | part of `Direct cache misses`, plus `Direct entries refused` | yes (replaces `NoEntry` for that case) |
| direct hits whose result was missing (D-09) | fork, new `DirectOutcome::ResultGone` | `direct misses, result gone` | `direct_misses_result_gone` | part of `Direct cache misses` | yes |

The names are Claude's discretion (D-14). `ResultGone` is a third counter beyond the two of D-14; it keeps "direct hits" exact (section 2.3 item 4) and shows the D-09 path in the D-15 run.

Places that change: fork `storage.rs:38-80` (`DirectOutcome`, `DirectStats` with `from_peers` and `refused`, `since`), `server.rs:2094-2110`, `:2180-2191`, `:2385-2410` (fields, `add_direct`, the lines); `slicecache-sccache` `lib.rs:106-250` (`Counts`, `record`, `direct_stats`); `slicecache-api` `Stats` (`lib.rs:473-591`, new fields with `#[serde(default)]`); `slicecache/src/late_cache.rs:114-133`; `slicecache/src/lib.rs:151-197` (`stats_text`); `tests/stats.rs` (the key lists at about lines 57, 125, 169).

---

## 11. The real-build proof (D-15, D-16, question 11)

### 11.1 What runs

1. On the Mac, day time only (start after 06:00; the gate refuses a build that would reach 00:00): `. scripts/measure/lib.sh; measure_gate EXPECT_MIN --no-wait` before each driver call. `cmake-peer.sh` calls no `measure_gate` itself; `cmake-front.sh` calls it inside the machine before each timed build (`gate_now`, `cmake-front.sh:276-291`). The Mac gate also checks the Mac's process list and the Mac's local time.
2. `cmake-peer.sh provision` (a cargo build in machine A at `-j $JOBS` and `nice -n 15` with `RUSTC_WRAPPER=` empty, as its code does). It checks out `$SHA` and runs `git submodule update --init`, so **the fork commits must be pushed to the fork's remote first**. It is a build: gate it too.
3. `PEER_RUNS=1 PEER_LOCAL=0 PEER_NOCACHE=0 PEER_VERIFY_B=1 EXPECT_MIN=<n> cmake-peer.sh peer abseil`:
   - A: `cold` (the fill, direct mode at the binary default, which is on since 16-05), then `serve`.
   - B: `peer` once (empty store, A as the only peer), direct mode at the default.
   - B: `peer` once more with `DIRECT=true VERIFY=true` (new knob `PEER_VERIFY_B=1`, while A still serves). `cmake-front.sh` requires `DIRECT=true` with `VERIFY=true`.
   - A: `unserve`.
   That is three builds: the minimum for "direct on" and "verify on B".

### 11.2 Changes to `cmake-peer.sh`

- `front_env` forwards only the variables in its list (`cmake-peer.sh:64-75`). Add `DIRECT` and `EXPECT_MIN` (both machines). Do not add `VERIFY` there: it is for B only.
- New knob `PEER_VERIFY_B=1`: after B's `peer` runs and before `unserve`, one more `front "$B" ... "DIRECT=true" "VERIFY=true" "PEER_RUNS=1" -- peer`.
- The header comment lists the new knobs.

### 11.3 What to check in the rows

Each slicecache row holds the whole `slicecache stats --json` as `"slicecache"` (`cmake-front.sh` row writer, `r["slicecache"] = s`), and the sccache counts with `direct_hits` (`r["direct_hits"] = cs.get("direct_cache_hit", 0)`). So the new counters of section 10 arrive in the rows with no row change.

- A's cold row: `slicecache.direct_puts` (expected about 437 for abseil: the warm direct hits of 16-07b were 437 of 439).
- The two work folders differ on purpose (`wa` and `wb`, `cmake-peer.sh:154`, "another length"). A result pinned to A's tree (`ValidFor::Tree`: a header under another basedir, or a relative spelling outside every basedir) is a `changed` miss on B. The googletest folder of abseil is `$HOME/cmeas/googletest` on both machines by default (`gta`, and `gtb=${GTEST_DIR_B:-...}` with the same default), outside the basedir, so its headers keep one absolute path and can match. With `PEER_EXTRA_ROOTS=1` it becomes a basedir and its results are pinned: do not set it in this run. So the check is: B `direct_hits` + B `direct misses, changed` is about A's `direct_puts`, and `changed` is the pinned part. [ASSUMED] that the pinned part is small for abseil; the run gives the number.
- B's peer row: `direct_hits` about `direct_puts` of A, less the pinned part; `slicecache.direct_from_peers` about the same; `slicecache.direct_misses_result_gone` 0 or near; `slicecache.direct_misses_refused` 0.
- B's verify row: `slicecache.verify_mismatches` = 0; `slicecache.verify_checks` about A's `direct_puts`.

### 11.4 How to count preprocessor runs on B

- A counting compiler wrapper changes the compiler digest (`Digest::file(executable)`, `c.rs:281`). If only B has it, B shares nothing with A. If both have the same script at the same path, it works, but it changes the toolchain of the harness. Use it only in the hermetic test (research file, test list), where both servers use the same `counting_compiler` script (`tests/common/cpp.rs:766-795`).
- For the real build, use the counters. By code, a direct hit returns before the preprocessor (`c.rs:725-743` against the preprocessor call at `c.rs:759`), and after the D-09 change `Hit` is recorded only when the result is served (section 2.3 item 4). So `direct hits` on B is the number of compiles of B that ran no preprocessor. The `-E -v -dM` probe runs once per flag set and only when an entry is written, so a hit runs none.

### 11.5 If the OrbStack machines are missing

First a gate task checks `orb list` for `slicecache-a` and `slicecache-b` (not run in this research). If they are missing: two sandboxes on the Mac, with `cmake-front.sh` called twice:
- A: `WORK=$HOME/slicecache-measure/p17/a PEER_KEY_FILE=<0600 file> PEER_PORT=<p1> PEER_ADDRS=127.0.0.1:<p2> MACHINE=A PROJECT=abseil cmake-front.sh cold serve`
- B: `WORK=$HOME/slicecache-measure/p17/b PEER_KEY_FILE=<same> PEER_PORT=<p2> PEER_ADDRS=127.0.0.1:<p1> MACHINE=B PROJECT=abseil PEER_RUNS=1 cmake-front.sh peer`, then the same with `DIRECT=true VERIFY=true`.
- A: `cmake-front.sh unserve`.
`cmake-front.sh` gives each sandbox its own store, config, socket and sccache socket (`SCCACHE_SERVER_UDS` in `WORK`), sets `SLICECACHE_MDNS=false`, `RUSTC_WRAPPER=` and `SCCACHE_CONF`, `SCCACHE_DIR` (`cmake-front.sh:199-216`), and never uses port 4226. `SCCACHE_BIN` and `SLICECACHE_BIN` must name the worktree's release binaries, never the installed ones. The two work folders must have different path lengths, as `cmake-peer.sh` does (`wb` "another length"). This fallback has one kernel and no real network, so the report must say so.

### 11.6 The VM clock

`measure_gate` checks the quiet hours with `date +%H:%M` of the machine it runs in (`lib.sh:441`). If the OrbStack machines run in UTC, the gate inside the machine uses another window. The Mac gate (11.1) is the one that holds the 00:00-06:00 rule; a false refusal inside the machine only stops the run. The gate task of the plan compares the two clocks and records the difference.

---

## 12. Decision conflicts

1. **D-12 says every machine-dependent input is in the key or checked on the hit. The code shows two that are not:** a compiler configuration file or specs file that adds `-D`, and a built-in search list that differs between machines with the same compiler binary (section 7.3). Safe options: (a) add a digest of the whole output of the `-E -v -dM` run (the search list from stderr and the macro text from stdout) to the direct key (the run is memoized per compiler, flags, folder and key variables, `search_list.rs:176-186`; it would then run before the first lookup of each flag set, not only at the first entry write), with `FORMAT_VERSION` 9, which makes all direct entries cold one time on each machine; or (b) document that all machines of a group must have the same compiler configuration files, and leave the key. Recommendation: (a), because peer sharing is the case where machines differ. This is an owner question (research file, Open Questions).
2. **D-07 says the storage "waits in the pending map only for the new result key". The code shows that this is not enough:** a merged entry can pass the fork's add bounds and still break the 200,000-record bound of `read`, or grow over 16 MiB. Without a fallback, such an entry is dropped at each put and the key stays "changed" for ever (section 3.5). Safe alternative: the storage keeps only the new result when the merged entry is too large (`keep_only`). This is inside D-07, not against it.
3. **D-06 says merge into the read entry. The code shows the read entry carries an untrusted counter** (`number_of_entries`) that the merge uses in arithmetic (section 3.3). Safe alternative: `read` recomputes it. Also inside D-06.

No decision is unsafe as written if these three additions are made.

---

## 13. Why each rule keeps "no wrong object"

| Rule | Keeps no wrong object because |
|---|---|
| D-02 get only | A machine stores only what it asked for and checked by chunk hash; no peer can write into its store. |
| D-04 removed keys | An entry that verify found wrong on this machine is never read again from a peer. |
| D-06 merge | Each result of a merged entry is checked by its own include list on each lookup; a result of A that does not match B's headers is skipped. |
| D-07 new-key wait | The new result is stored before the entry that names it; older results may be gone, and D-09 makes that a preprocess. |
| D-08 races | The last commit wins; a lost result is a later miss. |
| D-09 fallback | A key from an entry is only read, never written; the compile stores only under the key of its own preprocessed text. |
| D-10 checks | Each crafted structure is refused at read, at the offer, or in the lookup; each refusal is a miss. |
| D-11 trust | A wrong but existing result gives the same power as a wrong result entry today; verify mode checks every hit. |
| D-12 version | Another format has another key and is refused as a value. (Gap in section 7.3 and 12.) |
| D-13 cost | The peer ask is bounded by the find deadline and the breaker; it changes time, not bytes. |
