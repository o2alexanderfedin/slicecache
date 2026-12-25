---
phase: 10-faults-and-documentation
reviewed: 2026-12-24T00:00:00Z
depth: standard
files_reviewed: 4
files_reviewed_list:
  - README.md
  - crates/slicecache/tests/ccache_helper.rs
  - crates/slicecache/tests/common/cpp.rs
  - docs/cpp.md
findings:
  critical: 0
  warning: 1
  info: 3
  total: 4
  necessity: 0
status: issues_found
---

# Phase 10: Code Review Report (re-review after bc19c33)

**Reviewed:** 2026-12-24
**Depth:** standard
**Files Reviewed:** 4
**Status:** issues_found

## Summary

Scope: `git diff bc19c33 HEAD` of the four files, with the docs checked against `crates/slicecache/src`.

The docs match the code. These claims were checked and hold:

- `SERVER_SETTINGS` (5 names) and the dropped names (`SLICECACHE_STORE`, `SLICECACHE_CONFIG`, `SLICECACHE_SOCKET`, `SLICECACHE_MAX_ENTRY_BYTES`, `SLICECACHE_PROJECT_ROOT`) match `config.rs:100-123` and `ccache_helper/start.rs`.
- `SCCACHE_*` is dropped and `SCCACHE_IDLE_TIMEOUT=0` is set (`start.rs`).
- `CCACHE_BASEDIR` and `CCACHE_NOHASHDIR` are excluded from the two-caches warning, and the separate `HASH_DIR_OFF` warning is gated on the ccache group (`setup/conflicts.rs:59-70, 185-193`, `setup.rs:274`).
- The two-caches warning also runs with `--ccache` (`setup.rs:277`).
- `ccache --stop-storage-helpers` (`setup.rs:411`).
- The env group starts with `if [ -x '<helper>' ]` (`setup/ccache.rs:72-81`).
- The 10 s retry (`late_cache.rs:16`).
- `slicecache: none, because ...` (`sccache_main.rs:116`).
- The README performance tables agree with `docs/measurements/matrix/{rust,c-cpp}.md` (530/565, 290/320, 1,599/233/1,214, 2 of 102, 6 and 2 of 439, 38%/15%/16%).
- The logo file and all linked docs exist.

The new test `a_failed_start_waits_for_a_server_that_binds_late` is sound. `Ok(None)` can only come from `EmptyOwner`, because every fault path in `OwnerBackend` returns `Err`. The paths agree with `config::crsh_socket` and `server_socket`. The 0700 folder is created before the bind. Its remaining weaknesses are low severity.

No Critical findings.

## Warnings

### WR-01: `warm_up` documents a guarantee that it does not give

**File:** `crates/slicecache/tests/common/cpp.rs:456-471`
**Issue:** The doc comment says "After a return, the program starts." The loop retries only on `ExecutableFileBusy`. Any other `Err` (NotFound, PermissionDenied, ENOEXEC) takes the `_ => return` arm and is dropped silently, so the later start can fail with an unrelated error far from the cause. This matters for the scripts that the new test writes (`sccache` as `#!/bin/sh`): if `set_permissions` fails or the file is not there, the test fails later with a confusing error. Also, `.output()` has no time limit, so a program that does not exit with `env_clear()` hangs the whole test binary. The 10 s limit covers only the busy case.
**Fix:** Say in the doc that only "Text file busy" is retried. Optionally panic on `NotFound`/`PermissionDenied`, for example:
```rust
match Command::new(program).env_clear().output() {
    Err(e) if e.kind() == ErrorKind::ExecutableFileBusy => { /* retry as now */ }
    Err(e) if e.kind() == ErrorKind::NotFound => panic!("{}: {e}", program.display()),
    _ => return,
}
```

## Info

### IN-01: The late owner thread is never joined, and its end is only a weak check

**File:** `crates/slicecache/tests/ccache_helper.rs:331-355`
**Issue:**
- The `late` thread owns a Tokio runtime and serves with `pending()` forever. It is never stopped or joined, so it lives until the test process ends. It also holds a listener on a socket path that the test has unlinked.
- If `wait_for_file(&ran, 30 s)` fails inside that thread, it panics where nobody sees it. The test then fails only at `assert!(!late.is_finished(), "the owner serves")`, with a misleading message.
- That last assert adds nothing in the success case, because `Ok(None)` already proves that the owner answered.
**Fix:** Use a shutdown future (a `oneshot` receiver) instead of `pending()`. Send it at the end and `join()` the thread, so a panic in the thread shows up with its own message.

### IN-02: README gives two different numbers for the same measurement

**File:** `README.md:19` against `README.md:~110` (the "Worktrees and clones" bullet)
**Issue:** The new Performance table says SliceFS in a second folder gets "530 of 565" (slicecache) and "290 of 320" (sccache). The older bullet says "529 of 564 compiles ... 290 without it". They come from two different runs (`matrix/rust.md` against `share-across-folders.md`), but the README does not say so. A reader sees a mismatch.
**Fix:** Say in the bullet that the matrix report (565 entries, which count the links) is the newer measurement, or use one set of numbers.

### IN-03: docs/cpp.md overstates when setup stops old helpers, and shows the URL unencoded

**File:** `docs/cpp.md:104` (and the table at ~line 67)
**Issue:**
- "Each run of setup ... stops the helpers of the URL" is true only when `ccache` is on `PATH` for the shell that runs setup. `setup.rs:93` and `setup.rs:212` guard on `ccache_program`. The install command can run from an environment without ccache, for example an IDE terminal. The old helper then stays until its idle end, and `--stop-storage-helpers` never runs.
- The table shows `helper=<helper> @config=<config file> @store=<store folder>`. The real URL is percent-encoded (`percent_encode`, `setup/ccache.rs:50-72`). The two forms differ for a home folder with a space. Someone who compares by hand would be confused.
**Fix:** Add "when ccache is on PATH" to the sentence. Add "paths are percent-encoded" to the table row.

---

_Reviewed: 2026-12-24_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
