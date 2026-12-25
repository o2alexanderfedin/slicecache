# Phase 8: Real CMake Project Measurement - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-21
**Phase:** 08-real-cmake-project-measurement
**Areas discussed:** Projects and platforms, Script shape, Isolation, Counting rules, Steps, Peer run, Owner questions
**Mode:** smart discuss, autonomous (no owner in the loop). Hard-to-reverse questions are returned to the owner with a recommendation (PENDING OWNER).

---

## Projects and platforms

| Option | Description | Selected |
|--------|-------------|----------|
| abseil for Apple clang and GCC; clang2rust on macOS with LLVM 22 | clang2rust refuses AppleClang and needs libc++, so it cannot be the CMEAS-03 point | ✓ |
| clang2rust as the only project | Fails CMEAS-03 (no Apple clang, no GCC) | |
| abseil only | Misses the owner's priority | |

clang2rust on Linux:

| Option | Description | Selected |
|--------|-------------|----------|
| Time-boxed probe (90 min) with apt.llvm.org clang-22 + libc++ + nightly rust, src only; fallback abseil only | Never built on Linux; needs third-party packages in the owner's VMs | ✓ (PENDING OWNER) |
| Full clang2rust matrix on Linux | 3 h+ per cold build on 8 cores, tests too | |
| No clang2rust on Linux | Loses the peer number for the owner's project | |

**User's choice:** first table decided autonomously; Linux clang2rust PENDING OWNER.

---

## Script shape

| Option | Description | Selected |
|--------|-------------|----------|
| One bash `cmake-front.sh` with profiles + `cmake-peer.sh` driver + `cmake-report.py` | v1.0 pattern; one code path for macOS and Linux | ✓ |
| A Rust measurement binary | New code to review; no gain for a measurement | |
| One script per project | Duplicated logic | |

Self-test: a generated `tiny` CMake project, so `<verify>` runs in about a minute. ✓

---

## Isolation

| Option | Description | Selected |
|--------|-------------|----------|
| Own `SLICECACHE_*`/`SCCACHE_*` variables, real HOME, explicit launcher per arm, `RUSTC_WRAPPER=` | Keeps rustup/nightly working for Corrosion | ✓ |
| Sandbox HOME (Phase 6/7 test harness) | Breaks rustup and the nightly toolchain lookup | |
| Empty launcher for the no-cache arm | clang2rust falls back to the owner's ccache | |

Store limit: set high and mark rows with `evicted`/`refused` > 0 invalid (default 10 GiB < one clang2rust build). ✓

---

## Counting rules

| Question | Selected | Alternative |
|----------|----------|-------------|
| N | C/C++ entries in compile_commands.json | sccache "compile requests" (counts configure compiles and links) |
| Configure compiles | Excluded (`--zero-stats` after configure) | Included |
| Plain entries | `entry_bytes` (plain) against `disk_bytes`, plus a per-file zstd baseline with whole-file dedup (`slicecache-measure baseline`) to show chunk dedup alone | Stock sccache disk cache size (extra arm; deferred); compare with v1.0 0.30 (different denominator: not comparable) |
| Timing | Only after the hit-count gate; wall + CPU + load; warm 3x abseil, 2x clang2rust | 5 runs with median (too long for clang2rust) |

---

## Steps

| Question | Selected | Alternative |
|----------|----------|-------------|
| Warm | `--target clean`, same folder | Delete folder and reconfigure |
| Second folder | `git worktree add` from the measurement clone | A second clone (no `.git` file case) |
| Series | 4 first-parent commits that change C/C++ sources | LTS tags (months apart); newest commits (docs only, 100% hits) |
| Build type | Debug | RelWithDebInfo |
| abseil tests | ctest on cache builds, googletest pinned locally | Library only (no correctness gate) |
| clang2rust gate | `cpp2rust --help` exit 0 | Full ctest (too long) |
| clang2rust reference | Stock ccache, sandboxed, owner's settings | None; stock sccache |

---

## Peer run

| Option | Description | Selected |
|--------|-------------|----------|
| A fills; B empty store, other folder length, 3 runs; B no cache 1x; B local 1x | Phase 5 pattern plus the root rule across machines | ✓ |
| Same paths on both machines | Hides the root rule | |
| Add network shaping | Already measured in Phase 5 | deferred |

Gate before Linux runs: `cargo test -p slicecache --test cpp` on slicecache-a (GCC never executed in Phase 6). ✓

---

## Owner questions

- **clang2rust data in the public repo** — PENDING OWNER. Recommendation: aggregates only; names, paths, SHAs and logs stay in `$WORK`.
- **clang2rust on Linux** — PENDING OWNER. Recommendation: 90-minute probe after abseil, src only; fallback abseil only.
- **Mac time (4 to 5 h of builds)** — PENDING OWNER. Recommendation: run in the background now; CPU time is the main figure.

## Claude's Discretion

- Function and JSON field names, table layout, how second-folder misses are split by folder, the pinned abseil commit.

## Deferred Ideas

- Fault run (Phase 10), ccache helper arm (Phase 9), stock sccache reference, dedup/zstd split of peer bytes, "put, never hit" count, network shaping, llama.cpp, a change of the default store limit.
