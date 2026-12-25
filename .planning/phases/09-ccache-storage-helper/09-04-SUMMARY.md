---
phase: 09-ccache-storage-helper
plan: 04
subsystem: setup
tags: [ccache, setup, install, env-file]
status: complete
requires: [09-01]
provides:
  - slicecache setup --ccache (guarded ccache group in the env file)
  - config::config_and_store
  - the helper in the programs folder and in the release package
affects: [09-03, 09-05, 09-06]
tech-stack:
  added: []
  patterns: [one guard for the three ccache lines; refusals before the first change]
key-files:
  created:
    - crates/slicecache/src/setup/ccache.rs
  modified:
    - crates/slicecache/src/setup.rs
    - crates/slicecache/src/setup/launcher.rs
    - crates/slicecache/src/setup/conflicts.rs
    - crates/slicecache/src/config.rs
    - crates/slicecache/tests/setup.rs
    - crates/slicecache/tests/common/cpp.rs
    - crates/slicecache/tests/ccache.rs
    - .github/workflows/release.yml
    - install.sh
decisions:
  - "setup stops the helpers of the old and the new URL (when they differ) after a change, not only the new one"
  - "a plain setup installs the helper when it is next to the program, and prints one line when it is not"
metrics:
  duration: 45min
  completed: 2026-12-22
actuals:
  tokens: 24000
  tasks: 3
  commits: 5
plan_head_before: 5766536e6f1151fde21bdb6b98213dc83a371659
plan_head_after: 27201831b1a3213310f5bf9a386bce96521c6bcc
requirements-completed: [CCH-04]
---

# Phase 9 Plan 04: slicecache setup --ccache Summary

`slicecache setup --ccache` writes one guarded group into the Phase 7 env file: when the installed helper is executable, it exports `CCACHE_REMOTE_STORAGE='slicecache://local helper=<abs> @config=<abs> @store=<abs>'` (percent-encoded), `CCACHE_REMOTE_ONLY=1` and `CCACHE_NOCOMPRESS=1`. A home folder with a space in its name gives a remote hit with real ccache 4.14.3 through the installed helper.

## What was built

- **`setup/ccache.rs`** (pure): `VARIABLES`, `HELPER`, `MIN_VERSION` (4.13), `version`, `new_enough`, `percent_encode` (letters, digits, `-._~/` stay), `remote_storage` (no `idle-timeout`), `group` (one `if [ -x '<helper>' ]` guard for all three lines; values quoted with `launcher::quote`; a line break is refused), `url_in`.
- **`launcher.rs`**: `with_group(old, header, group)` puts or replaces one group and keeps the others; `env_text` uses it.
- **`conflicts.rs`**: the `CCACHE_*` warning skips the three names of `VARIABLES`.
- **`config::config_and_store`**: the config file (may be absent) and the store, as the daemon finds them.
- **`setup.rs`**: `--ccache` (conflicts with `--off`); refusals before the first change (ccache not on PATH; `ccache --version` older than 4.13 or not readable, with stdin null and a 5 s limit; the helper not next to the running program; a bad config file). `install()` copies `sccache`, `slicecache` and `ccache-storage-slicecache`. After a change, and in `--off`, `ccache --stop-storage-helpers` runs for the old and new URL (5 s limit, best effort). `--off` prints `unset CCACHE_REMOTE_STORAGE CCACHE_REMOTE_ONLY CCACHE_NOCOMPRESS` when there was a group; the helper stays on disk. Two output lines with `--ccache`, including the hint about ccache's `base_dir` and `hash_dir` (setup does not write them).
- **Release**: the Pack step copies the helper; the try step checks that it is an executable file. `install.sh` names `--ccache` as an example option.

## Verification

- `cargo test -p slicecache --lib`: 79 passed (incl. the `sh` round trips with and without the helper file).
- `SLICECACHE_TEST_REQUIRE_TOOLS=ccache cargo test -p slicecache --test setup --locked`: 15 passed (4 new). `ccache -p` in the sourced shell shows `(environment) compression = false` and `(environment) remote_only = true`.
- `grep -c VARIABLES crates/slicecache/src/setup/conflicts.rs` = 1; `ccache-storage-slicecache` in release.yml = 2; release.yml parses; `sh -n install.sh` passes; clippy and fmt clean.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A new copy of a program can take 20 s to start on macOS**
- **Found during:** Task 2
- **Issue:** the e2e test got `remote_storage_timeout 1` on the first compile. A fresh copy of the helper took 22 s at its first start on this machine (load average about 100 to 180 from other jobs; macOS checks a new program file at its first start); ccache waits only 10 s for a helper.
- **Fix:** tests call `common::cpp::warm_up(program)` (one start with no variables) before a time-sensitive step. The product is not changed: in the field, the cost is one miss with a timeout counter after an install, never a failed build. Recorded in deferred-items.md.
- **Commit:** 660491c

**2. [Rule 1 - Bug] `Machine::store()` assumed the home folder name `home`**
- **Fix:** it uses `self.home()`, so the test with a space in the home name waits for the right socket.
- **Commit:** 660491c

**3. No `has_group` function**
- The plan names "a function that tells whether a text has a group"; setup does not need it (`url_in` does that job), so it would be dead code. Not added.

**4. Old and new URL**
- Setup also stops the helper of the old URL when the store or config changed, so that no old helper serves on.

## Known Stubs

None.

## Self-Check: PASSED

- Files exist: crates/slicecache/src/setup/ccache.rs, crates/slicecache/tests/setup.rs.
- Commits exist: ef48a5a, 49345c3, 0e6afe3, 660491c, 2720183.
