---
phase: 09-ccache-storage-helper
plan: 05
subsystem: ccache-tests-ci
tags: [ccache, regression, ci, release, version-floor]
status: complete
requires: [09-03, 09-04]
provides:
  - the 4.13 floor, verified with the official ccache 4.13 binary
  - eight real-ccache regression tests
  - ccache 4.14.4 and a 4.13 floor step in Linux CI
  - scripts/try-installation.sh (install.sh --share --ccache in the release workflow)
affects: [09-06]
tech-stack:
  added: []
  patterns: [downloaded tools pinned by SHA-256 and checked before unpacking]
key-files:
  created:
    - scripts/try-installation.sh
  modified:
    - crates/slicecache/tests/ccache.rs
    - .github/workflows/rust.yml
    - .github/workflows/release.yml
    - .planning/phases/09-ccache-storage-helper/09-SPIKE.md
decisions:
  - "ccache 4.13 accepts the greeting 0x00 0x01 0x02: no fallback to 0x00 only"
  - "the release try step is a script, so CI and a local check run the same commands"
metrics:
  duration: 40min
  completed: 2026-12-22
actuals:
  tokens: 16000
  tasks: 3
  commits: 3
plan_head_before: 5c139f764e73dcff2ea546d0355d7be73f2d029f
plan_head_after: 70d779f837a106799e7a5243d939da58ae8a888d
requirements-completed: [CCH-02, CCH-03, CCH-04]
---

# Phase 9 Plan 05: Real ccache, the 4.13 floor, CI and install Summary

The official ccache 4.13 (darwin, SHA-256 checked) gets a remote hit through the helper with the greeting `0x00 0x01 0x02`, so the 4.13 floor holds with no fallback. Eight new regression tests run real ccache against the helper, and they all pass with ccache 4.14.3 on macOS. Linux CI now installs the official ccache 4.14.4 (pinned SHA-256), requires it in the tests, and runs the tracer test with ccache 4.13. The release workflow installs each package with `install.sh --share --ccache` and gets a remote ccache hit with no server started by hand.

## What was built

- **Task 1 (floor)**: I downloaded `ccache-4.13-darwin.tar.gz` into a new folder, checked its SHA-256 before I unpacked it, and confirmed `ccache version 4.13`. `a_second_compile_gets_a_remote_hit_through_the_helper` passed with it first on PATH. The result is in 09-SPIKE.md section 5.4, in the line that starts with "Verified with ccache 4.13". The same section now records `remote_only = true` as the owner decision of 2026-12-22.
- **Task 2 (`tests/ccache.rs`)**: `a_missing_helper_path_is_a_build_error`, `a_helper_that_exits_at_start_costs_one_wait`, `an_owner_that_cannot_start_is_a_fast_error`, `a_slow_owner_gives_up_before_ccache` (a fake `slicecache_crsh::Server` on the sandbox CRSH socket that never answers a get: `remote_storage_error`, not `remote_storage_timeout`), `a_manifest_put_replaces_the_old_one`, `twelve_parallel_compiles_share_one_helper` (one start line in the helper log), `the_first_compile_after_a_cold_start_starts_the_owner` and `stop_storage_helpers_ends_our_helper`. Each test has its own sandbox and `@config` path, and its own CCACHE_DIR, CCACHE_CONFIGPATH and CCACHE_LOGFILE.
- **Task 3 (CI)**:
  - `rust.yml`: the Linux job gets ccache 4.14.4 (x86_64 musl-static, `sha256sum -c` before `tar`), the Test step uses `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`, and a new step "ccache 4.13 floor" runs the tracer test with ccache 4.13 (pinned).
  - `release.yml`: a new "Install ccache" step installs the official ccache 4.14.4, pinned by SHA-256: the universal darwin build on macOS, and the static build on Linux x86_64 and aarch64. "Try the installation" runs `scripts/try-installation.sh --share --ccache`, and the PR trigger paths include the script.

## Verification

- With ccache 4.14.3, `SLICECACHE_TEST_REQUIRE_TOOLS=ccache cargo test -p slicecache --test ccache` passes all 9 tests (8 new and the tracer).
- With ccache 4.13 (official darwin build), the tracer test passes.
- `ruby -ryaml` parses both workflows. The 4.14.4 x86_64 checksum appears 1 time in rust.yml, and `--ccache` appears 2 times in release.yml. `sh -n scripts/try-installation.sh` passes.
- **Local run of the try logic.** I built a debug package (`slicecache`, `sccache`, `ccache-storage-slicecache`) into `tmp/09-05/pkg` with `install.sh`. Then I ran `scripts/try-installation.sh --share --ccache` with `env -i`, `HOME` set to the script's `TRY_TMP/home`, and `SHELL=/bin/sh`. The script printed "the installation works":
  - ccache got a remote hit with no server started by hand.
  - cargo got hits from the same server.
  - After `setup --off`, `env.sh` was gone and the helper was still there.
  - The script stopped the helper and the server. No process of the run was left.
- The Linux runners were not run locally. The PR CI runs them, including the four release runners, because release.yml changed.

## Deviations from Plan

**1. The try step is a script.** `scripts/try-installation.sh` is a new file. The plan names only release.yml. With the script, the local check runs the same commands as CI. It also unsets `ZDOTDIR` and `XDG_*`, so no real shell profile or cargo config can be touched. The ccache part runs before the cargo part, because the cargo build would start the server and the ccache part would then not test the auto-start.

**2. No Homebrew in the release workflow.** The plan says `brew install ccache` on macOS. In the first CI run of PR #69, that install on the Intel runner (`macos-15-intel`) did not end before the 30-minute job limit, so the job was cancelled. The step now uses the official `ccache-4.14.4-darwin.tar.gz`, which is one program for both processors. Its SHA-256 (`de1429cb...`) is the digest that GitHub lists for the asset, and I checked it on a local download. The `macos` job of `rust.yml` keeps Homebrew, because its install worked on the arm64 runner.

**3. A wider time limit in `an_owner_that_cannot_start_is_a_fast_error`.** The plan gives 5 s, and the test uses 8 s. A hang costs the 10 s of ccache, so 8 s still tells the two apart. The machine of this run had a load average of 100 to 200 from other jobs.

**4. `a_manifest_put_replaces_the_old_one` checks one more thing.** A third compile with `H 1` hits whether or not the manifest put replaced the old manifest, because the first manifest has that entry. So the test also compiles with `H 2` again and checks that `direct_cache_hit` goes up. That hit needs the manifest that the second compile wrote.

**5. No red step in Task 2.** These are regression tests of behavior that plans 01 to 04 built, so they passed on the first run.

## Known Stubs

None.

## Self-Check: PASSED

- The files exist: `scripts/try-installation.sh` and `crates/slicecache/tests/ccache.rs`.
- The commits exist: a051a33, b20dbb6 and 70d779f.
