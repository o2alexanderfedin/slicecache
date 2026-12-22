# Quick task: update SliceFS to v2.8 (several mounts)

Owner request: "update slicefs - it now supports multiple mounts per storage".

## Facts

- slicecache pins `chunk-store`, `storage` and `storage-engine` at tag `v2.7.0`
  (`crates/slicecache-store-slicefs/Cargo.toml`, `crates/slicecache-measure/Cargo.toml`).
- SliceFS milestone v2.8 (PR #742 and #750, "several mounts of one store") is merged on
  `develop`. There is no `v2.8.x` tag yet. `develop` head is
  `002cbd0ed150aea3114f159a6fa73640014b2c06`.
- The PRs say: store format 11 does not change.

## Tasks

1. Read PR #742 and #750 and the diff `v2.7.0..002cbd0` of the crates we use.
2. Pin `rev = "002cbd0ed150aea3114f159a6fa73640014b2c06"` with a comment; move to the
   `v2.8.0` tag when it exists. `cargo update` only the SliceFS crates. Fix compile errors.
   Check `cargo tree -d` (one `zstd-sys`, no second `aws-sdk-s3`).
3. Write in SUMMARY.md what several mounts / several roots mean for the single-owner rule
   of slicecache. Recommend; do not redesign.
4. Gates: build, clippy `-D warnings`, fmt, `cargo test --workspace --locked`,
   `scripts/check-architecture.sh`, and open a store made by a v2.7.0 build with the new code.

## Done when

- All gates pass, SUMMARY.md has the recommendation, a PR into `develop` is open.
