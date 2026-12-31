---
phase: 15-rust-and-cold-build
plan: 02
subsystem: measurement
tags: [build, sccache, release, bin.env]
status: complete
requires: []
provides:
  - "$HOME/slicecache-measure/profile-15/target/release/{slicecache,sccache,ccache-storage-slicecache,slicecache-measure} (release, slicecache 0.7.0)"
  - "$HOME/slicecache-measure/profile-15/stock/sccache-0.21.0/target/release/sccache (stock 0.21.0, symbols kept)"
  - "$HOME/slicecache-measure/profile-15/bin.env (SCCACHE_BIN, SLICECACHE_BIN, MEASURE_BIN, BIN_COMMIT, SCCACHE_REF_BIN)"
affects: [15-03, 15-04, 15-05, 15-06]
tech-stack:
  added: []
  patterns: ["fixed program folder outside the repo, named in one env file"]
key-files:
  created:
    - .planning/phases/15-rust-and-cold-build/15-02-SUMMARY.md
  modified: []
decisions:
  - "The stock build used the default toolchain outside the repo (rustc 1.95.0-nightly), as in Phase 11; the release build of slicecache used the repo toolchain (rustc 1.101.0)"
metrics:
  duration: "about 30 minutes (21:02 to 21:32 local)"
  completed: 2026-12-30
actuals:
  tokens: 2000
  tasks: 2
  commits: 0  # no repo file changed by the tasks; only this SUMMARY is committed
plan_head_before: 89b225835b14adfbc77e5765c4414f10955aa276
plan_head_after: 89b225835b14adfbc77e5765c4414f10955aa276
---

# Phase 15 Plan 02: Untimed builds (release slicecache 0.7.0 and stock sccache 0.21.0) Summary

**The release programs of slicecache 0.7.0 (commit 89b2258) and a stock sccache 0.21.0 with 28,303 symbols are in `$HOME/slicecache-measure/profile-15`, outside every checkout, and `bin.env` names all four programs and BIN_COMMIT.**

## Builds (not timed, each one time)

| Build | Start (local) | Time | Command | Result |
|-------|---------------|------|---------|--------|
| Release slicecache 0.7.0 | 21:02:58 | 10 min 57 s (cargo: 10m 56s) | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR="$R/target" nice -n 15 cargo build --release --locked -p slicecache -p slicecache-measure` (rustc 1.101.0, the repo toolchain file) | exit 0 |
| Stock sccache 0.21.0 | 21:14:25 | 15 min 25 s (cargo: 15m 24s) | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR="$R/stock/sccache-0.21.0/target" CARGO_PROFILE_RELEASE_STRIP=false nice -n 15 cargo build --release --locked --offline` (rustc 1.95.0-nightly 9e79395f9, the default toolchain outside the repo) | exit 0, no download |

- `R=$HOME/slicecache-measure/profile-15` (mode 700). `path_within` of lib.sh confirms that R is not in the repo.
- Before each build, `measure_overrun "$(date +%H:%M)" 30` (then 45) returned 0 in bash. No build ran from 00:00 to 06:00. No `gate-refused.txt` was written.
- The load average at the start was about 71 (1 min) and 99 (15 min).
- The stock source: `sccache-0.21.0.crate` (642,734 bytes) from the local cargo cache, unpacked with `tar -xzf` into the new folder `$R/stock`. No file of it was changed. Its own `Cargo.lock` and release profile (`lto = true`, `codegen-units = 1`) were used. Only strip is off.

## Checks

| Check | Result |
|-------|--------|
| `$R/target/release/slicecache --version` | `slicecache 0.7.0` |
| `$R/target/release/sccache --version` | `sccache 0.21.0` (our fork) |
| `$R/target/release/slicecache-measure --version` | `slicecache-measure 0.2.0` |
| `$R/target/release/ccache-storage-slicecache` | runs; with no ccache it prints "ccache starts this program; CRSH_IPC_ENDPOINT is not set" |
| Stock `--version` | exactly `sccache 0.21.0` |
| Stock `nm ... \| grep -c generate_hash_key` | 44 (the same as Phase 11) |
| Stock `nm ... \| wc -l` | 28,303 symbols |
| Stock path | not under `third_party/sccache/target`, `~/.cargo/bin` or `~/.local/share/slicecache` |
| `bin.env` mode | 600 |
| `bin.env` loaded with `set -a; . bin.env; set +a` | all four `*_BIN` names point to programs that run |

## bin.env

```
SCCACHE_BIN=/Users/alexanderfedin/slicecache-measure/profile-15/target/release/sccache
SLICECACHE_BIN=/Users/alexanderfedin/slicecache-measure/profile-15/target/release/slicecache
MEASURE_BIN=/Users/alexanderfedin/slicecache-measure/profile-15/target/release/slicecache-measure
BIN_COMMIT=89b225835b14adfbc77e5765c4414f10955aa276
SCCACHE_REF_BIN=/Users/alexanderfedin/slicecache-measure/profile-15/stock/sccache-0.21.0/target/release/sccache
```

The helper `ccache-storage-slicecache` is in the same folder as `SLICECACHE_BIN`, as `helper_setup` of cmake-front.sh needs.

The later plans rebuild with the same command when `git diff --quiet "$BIN_COMMIT" HEAD -- crates third_party Cargo.toml Cargo.lock` fails.

## Safety

- Each cargo call had `RUSTC_WRAPPER=` (empty), 4 jobs and `nice -n 15`, and an explicit `CARGO_TARGET_DIR` under R.
- Nothing was installed. The owner's install (`~/.local/share/slicecache`, `~/Library/Caches/slicecache`, `~/.config/slicecache`) and port 4226 were not used.
- No crate was downloaded (the offline build resolved all crates from the local cache).
- `measure_gate` was not called, as the plan says (no script builds these programs; plan 15-01 ran at the same time).

## Deviations from Plan

1. **[Rule 3 - Blocking] The quiet-hours check must run in bash.** The first `measure_overrun 21:02 30` returned 1 ("ran into the quiet hours 00-06"), which is wrong for 21:02 plus 30 minutes. Cause: the shell of the tool was zsh, and zsh does not split the unquoted `$qse` into two words, so `_gate_overlaps` got wrong arguments. In bash the same call returns 0. I ran both checks and both builds in `bash -c`. lib.sh is correct for its own callers (the measurement scripts are bash), so I did not change it (plan 15-01 owns lib.sh). The wrong result wrote no `gate-refused.txt`, because I ran it by hand before the build step.
2. **Toolchain of the stock build (note, not a change).** The plan does not name a toolchain. The stock build ran outside the repo, so rustup used its default, rustc 1.95.0-nightly (2026-02-10). The release build of slicecache used the repo toolchain, rustc 1.101.0. Phase 11 also built the stock binary outside the repo and did not record the toolchain. If plans 15-03 to 15-06 compare the server CPU of the two binaries, they must state this difference, or rebuild the stock binary with `RUSTUP_TOOLCHAIN=1.101.0`.
3. **STATE.md, ROADMAP.md and REQUIREMENTS.md are not updated.** Plan 15-01 runs at the same time on the same branch. The requirements COLD-01, COLD-02 and RUST-02 are not complete after this plan, because it only makes the programs for the timed builds. The orchestrator updates the state when the phase is complete.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: `$R/target/release/{slicecache,sccache,ccache-storage-slicecache,slicecache-measure}`
- FOUND: `$R/stock/sccache-0.21.0/target/release/sccache`
- FOUND: `$R/bin.env` (mode 600, 5 lines, BIN_COMMIT has 40 hex digits)
