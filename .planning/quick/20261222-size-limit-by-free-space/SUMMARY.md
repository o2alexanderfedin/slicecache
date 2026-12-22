---
status: complete
---

# Quick task 20261222: the default size limit follows the free disk space

## Rule

- No `max_store_bytes` set (flag, `SLICECACHE_MAX_STORE_BYTES`, TOML): the size limit is
  clamp(25% of (used + free), 10 GiB, 200 GiB). The evictor calculates it at each check, so it
  follows the disk.
- A value N > 0 is a fixed limit; 0 is no limit. Both as before.
- The keep-free rule (10 GiB or 10% of the disk free; a cache below 1 GiB stays) still applies:
  limit = min(size limit, max(used + free - keep_free, floor)).

## Changes

- `slicecache-api`: `EvictionPolicy::size_limit`, the limit without the keep-free rule.
- `slicecache-core/src/evict.rs`: `SizeLimit { Fixed(u64), FreeShare { percent, min, max } }`;
  `LruLimit.max_bytes` became `LruLimit.size`. Blind mode (after an eviction that freed no disk
  space, for example macOS snapshots) used a fake disk with `u64::MAX` free; with the auto limit
  that gave 200 GiB. It now uses `size_limit` with the real disk. For a fixed limit nothing
  changes.
- `slicecache/src/config.rs`: `Config.size_limit: SizeLimit` replaces `max_store_bytes`; the
  constant `AUTO_LIMIT` holds 25%, 10 GiB, 200 GiB. Help text names the new default.
- `README.md`: the default in the settings table, and a line in "What to know".
- Stats: nothing prints the limit (`Stats` has no limit field; sccache `max_size` is `None`), so
  no output changed.

## Deviation from the plan

- No `StoreLimit` enum: `Config` holds the `SizeLimit` directly, `AUTO_LIMIT` is in
  `config.rs`, and no limit is `SizeLimit::Fixed(u64::MAX)`.
- No engine test for the blind-mode change: the unit tests cover `size_limit`, and the existing
  blind-mode engine tests use a fixed limit, where old and new code give the same result.

## Tests

- `evict.rs`: mid, small and large disk, follows the disk, fixed ignores the disk, keep-free on
  top of the auto limit, no overflow at `u64::MAX`.
- `config.rs`: no value is auto, a flag or TOML value is fixed (flag wins), 0 is no limit.
- Gates: build, clippy `-D warnings`, fmt, and `cargo test --workspace --locked`: 368 passed,
  0 failed, 1 ignored.
- `cpp.rs::teardown_leaves_nothing_listening` failed in two full runs, and also fails on
  `origin/develop` in a full run of the cpp tests (the store lock is still held just after stop); it passes alone. Not caused by
  this task.
