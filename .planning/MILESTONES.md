# Milestones

## v1.1 C/C++ Support (Shipped: 2026-12-25)

**Phases completed:** 6 phases (6, 7, 8, 8.1 inserted, 9, 10), 20 plans. Released as slicecache 0.5.0.

**Key accomplishments:**
- C and C++ compiles go through the linked sccache fork: paths relative to the project root (`-ffile-prefix-map`, basedirs), correct dependency files, and hits from a second folder with no settings. abseil in a second worktree: 439 of 439 hits (stock sccache 6, stock ccache 2); SQLite 102 of 102.
- `slicecache setup` sets the CMake compiler launcher, `--off` removes it, and setup warns about `CC`, `CXX`, `CCACHE_*` and other launchers.
- Rule K (phase 8.1): a `-D` path value that the compiler output does not use no longer splits the key per folder; `SLICECACHE_EXTRA_ROOTS` gives other folders the same treatment. The opt-in path swap (P) was built and then removed by owner decision.
- ccache storage helper `ccache-storage-slicecache` (ccache 4.13+ helper protocol), reached through the process that owns the store; `slicecache setup --ccache` and `install.sh --ccache` configure it.
- Measured on real CMake projects (abseil on macOS and Linux, a private C++ project, two machines): an empty machine built abseil in 45 s from a peer against 349 s with no cache, with 16% of the entries received. A stopped, slow or full slicecache is a miss, never a build error, on both paths.

**Closeout:** verified_closeout — all 6 phases verified; audit status passed (24 of 24 counted requirements; CPATH-03 dropped by owner decision, CPATH-06 moved to v1.2 as #67). See `milestones/v1.1-MILESTONE-AUDIT.md`.

**Kept on purpose (reasons in the audit):** the `/tmp` socket (103-byte path limit), the macOS first start, no clang2rust row on Linux, ccache#1896 (fix submitted upstream as ccache#1897), the launcher-plus-ccache note, and the raw clang2rust tests-on rows (valid rows from a new run follow).

---

## v1.0 Measurement Spike (Shipped: 2026-12-21)

**Phases completed:** 11 phases, 17 plans, 13 tasks

**Key accomplishments:**
- Measurement: on an aged sccache cache (7,413 files, 8,604.8 MiB) the SliceFS store needs 0.377 of the size as sccache wrote it and 0.305 with the zstd members decoded (19.1% smaller). Whole-entry duplicates are only 3.3 MiB, so chunk dedup gives the gain. Two builds of one commit differ only in zip member order (138 of 387 entries).
- `slicecache daemon` stores entries on SliceFS v2.7.0 with a redb index, behind traits with in-memory parts and a virtual clock. A put that returned success survives SIGKILL and a restart; a fault is a miss. `slicecache share-target` gives back 10.0 of 14.7 GiB of two `target/` copies, with all 87,179 files equal.
- sccache stores its entries through slicecache in one process (fork of sccache 0.21.0, own `Storage` trait, plain entries). 1,246 MB of entries use 321 MB of disk. A clean SliceFS build with a full cache: 334 of 334 hits, 103 s to 20 to 34 s. Linked programs and test programs come from the cache on macOS: a full-cache SliceFS build takes 31 to 36 s with them cached, against 64 to 71 s without.
- Size limit (default 10 GiB) with least-recently-used order and collection of chunks that no live entry needs. With a limit of 300 MB the peak was 293 MB, and the second build got 403 of 555 hits. On a 4 GB disk image, 33 MB free became 812 MB in one minute, with no setting.
- Share across folders (D-09, D-10): slicecache sets `SCCACHE_BASEDIRS`, and proc macros get `--remap-path-prefix`. A second SliceFS clone got 529 of 564 compiles from the cache (290 before). A crate that keeps its `OUT_DIR` as data gets a key per checkout; for `-C linker-plugin-lto` the bitcode is scanned too.
- Peer exchange on rust-libp2p 0.57 (QUIC, TCP fallback, mDNS, fixed list), off until a group key is set. On a local miss a machine asks each peer with a deadline of 1 s, gets only the chunks that it lacks in windows of 256, and checks each one by its BLAKE3 ID. All 262 workspace tests passed at the end of the phase.
- Simple setup: `install.sh` and `slicecache setup` switch slicecache on for all cargo projects of a user; `--share` and `--join` connect machines, and `slicecache setup --off` switches it off. A second `cargo check` gets its results from the cache too (2 of 2 in a small project). The release workflow runs the install on all four systems.
- Two-machine spike (two OrbStack Linux machines on one Mac, virtual network): machine B built slicecache in 23.6 s with peer A against 47.5 s with no cache, and in 36.9 s at 100 Mbit/s. B used entries of 1,417 MB and received 243 MB (17%); 804 of 809 hits, 0 wrong chunks.

**Closeout:** verified_closeout — all 11 phases verified; audit status tech_debt (32 of 38 requirements met, 6 partial, no blocker; see `milestones/v1.0-MILESTONE-AUDIT.md`).

### Known Gaps

- **SCC-06:** linked programs are cached on macOS only (the tests are `cfg`-gated).
- **OPS-05:** the install URL (`releases/latest`) works only from release 0.2.0; `install.sh` was tested on local files only.
- **NET-02:** mDNS worked on the two machines of phase 5, but `mdns_finds_the_peer` is `#[ignore]` (needs multicast), so CI does not run it.
- **NET-06:** `FIND_WAIT` is 1 s per peer, but `COPY_WAIT` (30 s) is one deadline for the whole get, not one per peer.
- **SPIKE-01:** two virtual machines on a virtual network, not two machines on one LAN (owner's choice).
- **SPIKE-04:** no cold page cache and no wired LAN against Wi-Fi run (virtual network, owner's choice).
- **SHARE-04** is not counted: decision D-09 dropped it. Outputs keep the absolute paths of the folder that built them, as between machines.

---
