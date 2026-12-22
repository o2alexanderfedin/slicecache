---
status: in-progress
---

# Quick task 20261222: the default size limit follows the free disk space

Reason: one clang2rust Debug build makes about 19 GB of objects. The fixed default of 10 GiB
evicts during one build.

## Rule

- No size limit set (flag, variable, TOML): limit = clamp(25% of (used + free), 10 GiB, 200 GiB),
  computed at each check, so it follows the disk.
- `max_store_bytes = N` (N > 0): a fixed limit of N, as today. `0`: no limit, as today.
- The keep-free rule (10 GiB or 10% of the disk free, floor 1 GiB) still applies on top.

## Tasks

1. Tests first (`slicecache-core/src/evict.rs`): auto limit on a small, mid and large disk; it
   follows the disk; a fixed limit ignores the disk; keep-free still applies on top.
   Config tests: unset is auto, a value is fixed, 0 is no limit.
2. `slicecache-core`: `SizeLimit { Fixed(u64), FreeShare { percent, min, max } }` as the size field
   of `LruLimit`. New trait method `EvictionPolicy::size_limit` (the limit without keep-free).
   Blind mode (macOS snapshots) used a fake disk with `u64::MAX` free; that gives the auto
   limit its maximum. Blind mode now uses `size_limit` with the real disk.
3. `slicecache` config: `max_store_bytes` becomes a `StoreLimit { Auto, Fixed(u64), None }`;
   the daemon maps it to `SizeLimit` with the constants 25, 10 GiB, 200 GiB.
4. Help text and README: name the new default.
5. Stats: nothing prints the limit today (`Stats` has no limit field, sccache `max_size` is
   `None`), so no output changes.

## Gates

`RUSTC_WRAPPER= cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo fmt --check`, `SLICECACHE_TEST_REQUIRE_TOOLS=ninja cargo test --workspace --locked`.
