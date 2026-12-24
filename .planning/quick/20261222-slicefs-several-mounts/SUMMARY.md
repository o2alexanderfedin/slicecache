---
status: complete
---

# Summary: update SliceFS to v2.8 (several mounts)

## What changed

- `chunk-store`, `storage` and `storage-engine` (and through them `object-core` and `pools`)
  now come from SliceFS `rev = "002cbd0ed150aea3114f159a6fa73640014b2c06"`, the head of
  SliceFS `develop` with milestone v2.8 (PR #742 and #750). There is no `v2.8.x` tag yet.
  A comment in both `Cargo.toml` files says: move to the `v2.8.0` tag when it exists.
- `cargo update -p chunk-store -p storage -p storage-engine` changed only the five SliceFS
  packages in `Cargo.lock`. The crate versions still say `2.7.0`.
- No source change was necessary. The breaking API changes of PR #750 (`signals::install`,
  `config::HostConfig::run_dir`, `gc::run_gc` needs `Sync`) are all in the `slicefs` crate,
  which slicecache does not use. In the crates that we use, the changes only add items
  (`Siblings`, `store_index`, `BadCopies`, `IndexBuild`, `Space::Index`, `Space::BadCopy`,
  `ChunkStore::collector_seq`, new `Tuning` fields with defaults).
- One change of behavior in `storage-engine`: `Tuning::background_uploads` is on by
  default. A put of an object of 1 MiB or more returns when its pack is sealed in RAM, and
  a thread uploads it; `flush` (and thus each commit) still waits until it is durable. Our
  chunks are at most 32 KiB, so this does not change slicecache.

## Checks

- `RUSTC_WRAPPER= cargo build --workspace`: ok.
- `cargo clippy --workspace --all-targets -- -D warnings`: ok.
- `cargo fmt --check`: ok.
- `SLICECACHE_TEST_REQUIRE_TOOLS=ninja cargo test --workspace --locked`: 359 passed, 0 failed, 1 ignored.
- `scripts/check-architecture.sh`: "architecture rules hold".
- `cargo tree -d`: one `zstd-sys` (2.2.0); no `aws-sdk-s3` in the tree.
- Old store: a daemon built at v2.7.0 made a store and put one entry (6 MB). The new daemon
  opened that store, read the entry byte for byte, and put a second entry. Then the v2.7.0
  daemon opened the store again and read both entries. Thus store format 11 is the same in
  both directions for our use.

## What several mounts means for slicecache

### What SliceFS v2.8 added

- PR #742 and #750 are about `slicefs mount`. The first mount of a store becomes the
  **store process**. A later mount of the same store on the same machine does not open the
  store: it joins the store process through the control channel (`Op::Mount`). Thus SliceFS
  itself keeps **one process for each store on a machine**, and the other mounts go through
  it. This is the same rule that slicecache has.
- In `storage-engine`, the new parts are for several writers **in one process**:
  `Siblings` lets a put find an object in the packs of another writer of the same process
  (dedup across roots); one collector thread serves all writable roots of the process; the
  store index makes GC rounds cheaper; replay after a crash is per root.
- Several processes that write to one store folder were already safe in v2.7.0 at the
  engine level ("Many writers in one store", `docs/design/storage-many-writers.md`: pack
  names of each writer, a file lock for each value swap, `lock-pack`, leases). v2.8 does
  not add a new guarantee for several processes.

### Why slicecache still needs one owner

The single-owner rule of slicecache does not come from the engine. It comes from our own
layers. Each of these breaks when two processes use one store folder:

1. **Start-up clean-up removes all leases.** `clean_up_after_a_kill` in
   `crates/slicecache-store-slicefs/src/collect.rs` removes each lease in the store before
   the store opens. That is correct only while `daemon.lock` keeps all other processes out.
   With a second live process, it would remove the lease of that process, and the collector
   could then delete the data of its open puts.
2. **The collector keeps only what our index names.** Our store has no SliceFS names. Each
   collection publishes one tag that leads to all live roots of **our** `index.redb`. A
   second process with its own index would have its entries deleted at the next round,
   when its lease no longer protects them.
3. **`index.redb` has one writer.** redb locks the file for one process.
4. **`daemon.lock`** (in `folder.rs`) is the only thing that keeps a second daemon out,
   because SliceFS lets two processes open one store.

The lost puts of the competing sccache servers came from these points, not from SliceFS.
v2.8 does not change any of them.

### Recommendation

- **Keep the single-owner rule.** One process (the daemon, or the linked sccache server)
  owns the store folder, `index.redb` and the leases. The fix "bind the socket before the
  store opens" stays. A future ccache helper (and the Go helper) must talk to the owner over
  the local socket, as planned. This is the same model as SliceFS v2.8: one store process,
  and the others join it.
- **What we can use later, with no redesign:** inside the owner, several writers of one
  store can now share dedup (the `Store::siblings` field) and one collector. That can help if the
  owner one day opens one writer for each front end or each namespace, instead of one
  writer for all. It is an optimization, not a reason to allow more processes.
- **If several processes must share one store one day** (for example two users on one
  machine), these are the changes that it needs: the start-up clean-up must remove only
  leases of dead processes (the engine has a proof of a dead writer on the same kernel for
  branches, see "The mount and the lease"); the index must be shared or each process must
  publish its own tag of live roots; and `daemon.lock` must become a lock for each process
  role. That is a design task of its own, not part of this update.
- When SliceFS tags `v2.8.0`, change `rev` to `tag = "v2.8.0"` in both `Cargo.toml` files.

## Follow-up

The dependencies now use the SliceFS tag `v2.8.0` (done later on develop).
