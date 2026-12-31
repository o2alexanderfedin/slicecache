# Durability: when a stored entry is safe on the disk

This page tells when an entry that the cache acknowledged is on the disk, what a crash can lose, and how the cache counts the losses.

The short rule: a crash can lose an acknowledged entry only as a whole. The entry is then a miss, and the build makes it again. The cache never gives wrong bytes or a part of an entry.

## What a put promises

The cache has two sync modes:

- `immediate`: the cache answers a put after the data is synced to the disk and the index entry is written. An acknowledged put is durable.
- `lazy`: the cache answers a put when its last byte is in the store, before the sync. A get finds the entry at once. The entry is durable after the sync of its batch, or after a graceful stop. The sccache server gives this last sync at most 2 seconds (see the table below).

A sync of the disk is slow, and in immediate mode each put waits for one. In lazy mode a build does not wait for it. Many puts share one sync, which the cache does later in a batch. The order in a batch is always: data, sync, index entry. So an index entry never points to data that is not on the disk.

A lazy batch starts at the first of these events:

- The interval since the first put of the batch ends (`sync_interval_ms`).
- The number of puts that wait for their sync reaches the limit (`sync_max_pending`).
- The daemon stops.

When the number of waiting puts reaches 4 times the limit, a put waits for the sync, as in immediate mode. So a disk that stalls cannot make the waiting puts grow without end. When the batch of such a put fails (the sync or the index write), the put gets the error at once, as in immediate mode. Its data stays in the waiting list, and a later batch can still write its index entry.

| Setting | Flag | Variable | Key in the file | Default |
|---|---|---|---|---|
| Sync mode: `immediate` or `lazy` | `--durability MODE` | `SLICECACHE_DURABILITY` | `durability` | `lazy` |
| Lazy mode: the longest time in milliseconds from the first put of a batch to its sync | `--sync-interval-ms MS` | `SLICECACHE_SYNC_INTERVAL_MS` | `sync_interval_ms` | 1000 |
| Lazy mode: a batch syncs at once when this many puts wait for it | `--sync-max-pending N` | `SLICECACHE_SYNC_MAX_PENDING` | `sync_max_pending` | 256 |

The mode is a setting of the process that serves the store, not of one put. All front ends of that process use the same mode. The slicecache daemon serves `slicecache put` and `get` and the ccache helper. The sccache server is a process of its own: it reads the same settings when it starts, and its mode applies to its compiles and to `slicecache put` while it runs.

## The default

The default is `lazy` on all systems. A sync can be slow on some disks, and lazy mode then saves much time. A cache does not need a strong promise: a put that a crash loses is only a miss, and the build makes the entry again.

The measured time of one group sync (one pack write and one index commit):

| System | Median of one group sync | Disk |
|---|---|---|
| macOS | 82.47 ms | internal APFS disk, `F_FULLFSYNC` |
| Linux | 11.55 ms | OrbStack VM on a Mac, btrfs, `fsync` |

The Linux number is from a virtual disk, not from a bare-metal disk. Other Linux disks can give very different numbers. The method and all numbers are in [measurements/durability.md](measurements/durability.md).

A lazy put that a crash loses is only a miss. The build makes the entry again, and `lost_puts` counts the loss. No crash makes the cache give wrong bytes.

To keep the old behavior (each put waits for its sync), set `durability = "immediate"` in the config file, or `SLICECACHE_DURABILITY=immediate`, or `--durability immediate`.

## What happens at each event

This table is for lazy mode. In immediate mode, each acknowledged put is synced before its answer, so a crash or a power loss does not lose it.

| Event | What happens to acknowledged lazy puts | Counted in |
|---|---|---|
| Graceful stop of the slicecache daemon (SIGTERM or SIGINT) | The daemon syncs all of them and writes their index entries before it ends. If this last sync fails, they are lost. | Nothing to count. After a failed last sync: `lost_puts`, and the warning "acknowledged puts are lost, because the last sync failed". |
| `sccache --stop-server`, and the end of the sccache server after its idle time | The server syncs them, but 2 seconds after the end of the server its process ends all the same, as a SIGKILL would end it. On a busy disk a sync can take minutes. The puts that are not synced then can be lost: each lost one is a miss, and the store stays correct (see [No wrong or partial bytes](#no-wrong-or-partial-bytes)). A put whose batch is in a sync of the kernel at that time can still become durable. The server keeps `store/daemon.lock` until its process has ended, and a thread that waits in a sync ends only when the sync returns. `--stop-server` waits for the end until 4.5 seconds after its own start, so the whole stop takes at most 5 seconds; after 1 second it writes "waiting for the old cache server to end", and `slicecache setup` shows this line too. When the old process still has the store after 4.5 seconds, `--stop-server` says so and returns. On a Linux machine with a very busy disk (two `dd conv=fsync` writers), the stops that reached this limit took 4.52 to 4.61 seconds, and the lock was free 3.7 to 10.4 seconds after the stop began. A server that the next build starts before the old one has ended compiles without the cache, with no error, and takes the store as soon as it is free: it tries again every 0.25 seconds. | The warning "N pending puts were not synced 2s after the end of the server; the process ends now, so they can be lost", and `lost_puts` at the next start (the lost ones only) |
| SIGTERM to the sccache server | This is not a graceful stop. The sccache server has no signal handler, so it ends at once. The puts that were not synced are lost, as after SIGKILL. | `lost_puts` at the next start |
| SIGKILL (of the daemon or of the sccache server), a crash, or a power loss | The puts of the batch that was not synced are lost as a whole: the data and the index entry. Each one is a miss. | `lost_puts` at the next start (a lower bound after a power loss, see below) |
| Removal of old entries (collection) | The cache syncs the waiting puts first. A put that is still in progress when the collection starts is refused, and its client gets an error, as in immediate mode. A put that is acknowledged in the short time between this sync and the start of the collection is lost. | `lost_puts` |
| The store opens again after a fault: a lost lease, a failed write or sync, or a damaged read | The store opens again by itself, and the old store handle goes. The puts of the old handle that were not synced go with it. The cache has no step before such a reopen, so it cannot sync them first. | `lost_puts`, and the warning "acknowledged puts are lost, because the store was opened again" |
| A failed write of the index after a good sync | The puts stay in the waiting list, and a get still finds them. The next batch writes their index entries again. (A failed sync makes the store open again: see the row above.) | Nothing to count while the puts wait. The daemon logs the warning "a batch of puts was not committed; the next batch tries again". |

Notes:

- A loss is always a miss. A miss costs one build step, and the build stores the entry again.
- A put whose sync ended, but whose index entry was not written, leaves data with no entry. It is a miss. The next put of the same bytes finds the chunks on the disk.
- In immediate mode a crash between the data write and the answer also loses the put. The client gets no answer, so that put was not acknowledged.

## No wrong or partial bytes

Three rules make sure that a loss is always a miss:

1. SliceFS, the chunk store, checks the BLAKE3 hash of each chunk at each read. A chunk with other bytes is not given out.
2. The cache reads the whole entry before it sends the first byte. A fault in any chunk makes the whole entry a miss.
3. SliceFS writes a pack file whole. It writes the pack to a temporary file, syncs it, and only then gives it its name. A pack that is cut short, or that has a changed byte in its table, gives no hits.

The end of the sccache server after its time limit is the same as a SIGKILL for the store: the threads that sync or write the index stop where they are. An index entry is written only after the sync of its data, so this end cannot leave an entry that points to data that is not on the disk.

Before its sync, a lazy put lives only in the open pack of the store, in memory. So after a SIGKILL or a power loss its data is not on the disk, and the store does not find it. (A large put can fill a pack, and SliceFS then writes that pack at once. The entry still gets its index entry only in its batch, so it is a miss too.) The store tests show this behavior:

- A blob reads with the exact bytes before its sync, through the same store.
- A blob that was never synced is `Missing` after the store opens again.
- A pack that is cut short by 100 bytes, or that has a changed byte in its table, gives a miss for its blobs (`Missing` after the store opens again; a store that is still open can give `Damaged`).

A real SIGKILL of a lazy daemon during puts gives the same result: each acknowledged key gives its exact bytes or is a miss.

## A key that has an older acknowledged entry

A key can have an older acknowledged entry, and a newer lazy put of the same key. If the newer put is lost, a get of the key gives the older acknowledged entry. The SIGKILL test of this case gets the older entry.

This is a valid hit, not wrong bytes. The key is the hash of the inputs of the build step, so both entries are correct outputs for that key. Immediate mode has the same case: a crash before the answer to the newer put leaves the older entry.

So the promise is: a get of a key gives the bytes of an acknowledged put of that key, or a miss.

`lost_puts` counts the lost newer put. The index has the root of the older entry, and the pending log has the root of the newer one. The roots are not the same, so the cache counts a loss.

## How to read the counters

`slicecache stats` shows these two numbers. `slicecache stats --json` has them as `lost_puts` and `pending_puts`.

- `lost_puts` ("lost puts"): the keys whose newest acknowledged lazy put was lost since the daemon started. It adds three counts: the keys that the daemon found in the pending log at its start (lost when the last process ended without a graceful stop, or when the sccache server ended at the end of its time limit before their sync), the keys lost while the daemon runs (a reopen of the store, or a failed last sync), and the puts that the sccache server got before its store was open. A put through sccache never waits for the open of the store (only gets wait, at most 3 seconds in total after each server start), so such a put is not stored; sccache counts it as a cache write error too. It counts keys, not puts: when a newer lazy put of a key replaces an older one before its sync, and both are lost, the loss counts one time. A key that is put and lost again later counts again.
- `pending_puts` ("pending puts"): the number of puts that wait for their sync now.

The pending log is the file `<store>/pending.log`. The cache writes one line for each lazy put before its answer, and writes the file again after each batch with only the puts that still wait. At its start, the daemon reads the file, counts each put whose key has no index entry with the same root, and then clears the file. The daemon logs the warning "acknowledged puts were lost when the daemon ended without a stop" with the number.

`lost_puts` is a lower bound in these cases:

- After a power loss. The pending log is not synced, so a power loss can lose its last lines.
- After a failed write of a line of the pending log. `errors` counts the failed write. The log has a limit of 16 MiB: when the rewrites of the log fail again and again, a line that would pass the limit is not written, and this is a failed write too. At the start the daemon reads at most 16 MiB of the log, and logs a warning when the file is larger.
- After an index error during the check at the start.

In rare cases `lost_puts` can be too high, for example: a put that was in the log but whose answer never came, a put that was refused at a stop, a put that waited at the limit and got the error of a failed batch, a crash during the check at the start, or a put that was synced but whose entry was removed (collection) before the log was written again. No acknowledged put is lost without a count, except in the lower-bound cases above.

You can delete `pending.log` when no daemon and no sccache server uses the store. You then lose only the count of the lost puts.

## Other machines

Other machines see a new entry at once, also a lazy put that waits for its sync: the peers get the index entry of the key, or its lazy put. (A copy from a peer that this machine still commits in the background, in immediate mode, is read by local gets only.) A sync can take many seconds on a busy disk, and the other machines must not miss the entries of a build for that time. When the put is lost later (a crash, or a reopen of the store before the sync), a peer that copied it keeps a correct copy: it checked each chunk by its hash. After such a reopen, the peers get the older entry of the key again, or a miss.

A copy from a peer is served to the client before its sync, in both modes. Each chunk of the copy was checked by its hash when it came in, so the get reads only the first window of the copy before it sends the first byte. In immediate mode the copy is committed in the background. Until that commit ends, a get of the key on this machine reads the copy here, when the index has no entry of the key, and asks no peer: so the copy is not sent two times, and a peer that has gone away does not make it a miss. A crash right after the get can lose that copy: the next get of the key is then a miss here and copies the entry again (the peer still has it). A failed background commit writes a warning and adds 1 to `errors`.

A client put does not change: in immediate mode it is acknowledged after its sync.

## Sync times

The measured sync times of macOS and Linux, and the result of lazy mode on a build, are in [measurements/durability.md](measurements/durability.md).
