---
status: in-progress
---

# Quick task 20261223: two findings of the v1.1 milestone audit

Source: `.planning/v1.1-MILESTONE-AUDIT.md` (PR #74), gaps 1, 2 and 3.

## 1. ccache settings for hits from another folder

Problem: setup warns about `CCACHE_BASEDIR` and `CCACHE_NOHASHDIR`, but `docs/cpp.md` and the
setup text tell ccache users to set `base_dir` and `hash_dir = false`.

Measured on 2026-12-23 (ccache 4.14.3, Apple clang, `-g`, two trees `a` and `b` with the same
source, absolute source and `-I` paths as CMake writes them; "cold" is a compile with an empty
cache):

| Settings | Hit in b | Object of b from the cache = cold object of b | Path of a in the object of b |
|---|---|---|---|
| none | no | - | no |
| `CCACHE_BASEDIR` only | no | - | no |
| `CCACHE_BASEDIR` + `CCACHE_NOHASHDIR` | yes | **no** | **yes** |
| `-ffile-prefix-map=<root>=.` only | no | - | no |
| `CCACHE_BASEDIR` + `-ffile-prefix-map=<root>=.` | yes | yes | no |
| `CCACHE_BASEDIR` + `CCACHE_NOHASHDIR` + `-ffile-prefix-map=<root>=.` | yes | yes | no |

Decision: `base_dir` (the project folder) plus `-ffile-prefix-map=<project folder>=.` in the
compile flags. `hash_dir = false` is not needed: ccache applies the prefix map to the folder
that it hashes. Without the map, `hash_dir = false` gives tree b an object with the folder of
tree a in its debug info. So the docs tell users not to set it.

- `conflicts.rs`: `CCACHE_BASEDIR` is no conflict (the docs ask for it). `CCACHE_NOHASHDIR` is
  not in the "two caches" warning; it gets its own warning when the ccache group is on.
- `setup.rs`: the ccache text names `base_dir` and `-ffile-prefix-map`, and says to keep
  `hash_dir`. It also says: for a CMake project, use the launcher only. This is a note, not a
  warning, because setup itself writes both groups. The warnings that see ccache in front of
  the compiler (`CC`, `CXX`, `PATH`) stay, and a test shows that they also fire with `--ccache`.
- `docs/cpp.md`: the same rule, with the reason.
- Tests first: unit tests in `conflicts.rs`; a setup test for the texts; a ccache test with two
  folders through the helper (a hit in the second folder, the object equals a cold compile, no
  path of the first folder).

## 2. The server that the helper starts drops all SLICECACHE_* settings

Problem: a user who shares only through `SLICECACHE_GROUP_KEY` or `SLICECACHE_PEERS` in the
environment gets a server that does not share.

Decision: an allow-list in `config.rs`, next to `ConfigArgs`:

- passed: `SLICECACHE_GROUP_KEY`, `SLICECACHE_PEERS`, `SLICECACHE_PEER_PORT`, `SLICECACHE_MDNS`,
  `SLICECACHE_MAX_STORE_BYTES`;
- not passed: `SLICECACHE_STORE` and `SLICECACHE_CONFIG` (they come from the URL, C9-03),
  `SLICECACHE_SOCKET` (one server serves all projects; it is found by the store),
  `SLICECACHE_MAX_ENTRY_BYTES` (the helper reads its limit from the config file only, and the
  two limits must agree), `SLICECACHE_PROJECT_ROOT` (a value of one compile).
- `SCCACHE_*` and `CRSH_*` stay dropped (C9-02).
- Tests first: the unit test of `start_env`; a test that each `SLICECACHE_*` name of the config
  layer is in one of the two lists; a ccache test where the helper starts the server with
  `SLICECACHE_GROUP_KEY` in the ccache environment and the server makes its peer key.
- Docs: `docs/cpp.md` and the C9-02 note in `09-CONTEXT.md`.

## Gates

`RUSTC_WRAPPER= cargo build`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`,
`SLICECACHE_TEST_REQUIRE_TOOLS=ninja,ccache cargo test --workspace --locked`,
`scripts/check-architecture.sh`. All with `-j 4` under `nice -n 15`.
