---
phase: 07-c-c-launcher-setup
reviewed: 2026-12-24T00:00:00Z
depth: standard
files_reviewed: 7
files_reviewed_list:
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/setup.rs
  - crates/slicecache/src/setup/conflicts.rs
  - crates/slicecache/src/setup/launcher.rs
  - crates/slicecache/tests/setup.rs
  - install.sh
findings:
  critical: 0
  warning: 4
  info: 3
  total: 7
status: issues_found
---

# Phase 7: Code Review Report (re-review after 4150787)

**Reviewed:** 2026-12-24
**Depth:** standard
**Files Reviewed:** 7 (plus `setup/ccache.rs`, `ccache_helper.rs`, `ccache_helper/start.rs`, `sccache_main.rs` read for context)

## Summary

Since the verifier ran, the phase 7 files gained `setup --ccache` (a ccache storage-helper group in `env.sh`), a warm-up run of the new helper, `stop_helpers` on setup and `--off`, socket and helper-settings functions in `config.rs`, and an auto size limit. The launcher on/off path (`env_text`, `with_group`, profile lines, `--off`) is intact: `with_group` keeps other groups and is idempotent, and `--off` still removes everything setup wrote.

The main concern is the goal "setup tells the user about conflicts before a build uses the wrong tool". The new conflict filter hides ccache variables for every value and every source, so a stale or foreign `CCACHE_REMOTE_STORAGE` gets no warning. The other findings are robustness defects in the new process-running helpers in `setup.rs`.

## Warnings

### WR-01: CCACHE_REMOTE_STORAGE, CCACHE_REMOTE_ONLY and CCACHE_NOCOMPRESS are never reported, whatever their value or source

**File:** `crates/slicecache/src/setup/conflicts.rs:185-191`
**Issue:** The `Ccache` conflict now skips `ccache::VARIABLES` by name only. Two real cases lose their warning:
1. A user whose own shell or profile sets `CCACHE_REMOTE_STORAGE` to another remote (Redis, HTTP, a different helper) and runs a plain `slicecache setup` gets no warning. Their ccache then talks to a different cache than the launcher and the cargo switch.
2. After `slicecache setup --off`, open shells still export the three variables (setup prints a hint to `unset` them). If the user runs `slicecache setup` again in that same shell, no group is written (no `--ccache`), but the variables are still in `vars`, ccache still points at the helper, and the filter stays silent. The build then uses ccache with `remote_only` and the old URL while setup said nothing. `--off` also leaves the helper file, so the `-x` guard does not help in that shell.
The test `the_variables_that_setup_writes_are_no_conflict` locks in the name-only behavior.
**Fix:** Skip a variable only when it has the exact value that the env file's group sets. Pass the group URL in, for example `conflicts(&vars, &path_programs, wrapper, ccache::url_in(&new_env).as_deref())`, and in the filter:
```rust
let ours = |name: &str| match (name, group_url) {
    ("CCACHE_REMOTE_STORAGE", Some(url)) => vars.get(name).map(String::as_str) == Some(url),
    ("CCACHE_REMOTE_ONLY" | "CCACHE_NOCOMPRESS", Some(_)) => vars.get(name).map(String::as_str) == Some("1"),
    _ => false,
};
```
Add tests for a foreign URL and for the "variables kept after `--off`, no group" case.

### WR-02: `run_for` can hang setup after the child has exited

**File:** `crates/slicecache/src/setup.rs:409-445` (`stop_helpers` calls `run_for`)
**Issue:** `run_for` pipes stdout, polls `try_wait` with a 5 s limit, and only after the child has exited calls `read_to_end` on the pipe. The 5 s limit does not cover that read. If `ccache --stop-storage-helpers` (or a ccache wrapper script) leaves any descendant that inherited the stdout pipe (for example a helper that ccache started in order to stop it), `read_to_end` blocks until that descendant exits. A helper has no idle end by default (`CRSH_IDLE_TIMEOUT` unset), so `setup` and `setup --off` would hang. `stop_helpers` does not even use the output.
**Fix:** Give `run_for` a flag, or split it: `stop_helpers` should use `Stdio::null()` for stdout and call `status()`-style waiting with the timeout. For the `--version` call keep the pipe, but read it from a thread or cap the read with the same deadline.

### WR-03: A helper that cannot start is reported as "did not end within 30 s", and `--ccache` still succeeds

**File:** `crates/slicecache/src/setup.rs:321-328`, `338-367`
**Issue:** `warm` returns `false` both for a spawn error (wrong architecture, lost execute bit, `ENOEXEC`) and for a timeout. The caller prints only "a first run ... did not end within 30 s; the first ccache compile can miss the cache", a neutral text that is wrong for a helper that never started. With `--ccache`, setup then writes the group and prints "ccache ... uses this cache through <helper>", and the first ccache build fails because the helper is missing or broken (the `-x` guard passes: the file exists and is executable). The exit status of the helper is also ignored (the helper exits 2 when `CRSH_IPC_ENDPOINT` is missing; any other code, such as a dynamic-link failure, looks the same).
**Fix:** Return an enum (`Ended(ExitStatus)`, `TimedOut`, `CannotStart(io::Error)`). Warn with the real reason for `CannotStart` and for an unexpected exit code, and make `--ccache` fail (before it prints the success text) when the helper cannot start.

### WR-04: `config_and_store` accepts a missing explicit `--config` file that `resolve` rejects

**File:** `crates/slicecache/src/config.rs:202-214` (used by `setup.rs:398`)
**Issue:** `resolve` fails with "the config file ... does not exist" for an explicit `--config` that is absent. `config_and_store` instead calls `read_file(&config)?.unwrap_or_default()`, so `slicecache setup --ccache --config /typo/config.toml` succeeds. The URL in `env.sh` then carries the absent path as `@config=`; `start_env` (`ccache_helper/start.rs`) drops `SLICECACHE_CONFIG` for an absent file, so the server silently reads the default file. The settings of ccache and of the launcher then differ (store, group key, limits) with no message.
**Fix:** In `config_and_store`, when `args.config` is `Some` and the file is absent, return the same error as `resolve`. Keep the tolerance only for the default path.

## Info

### IN-01: Socket names depend on `DefaultHasher`, whose algorithm is not specified

**File:** `crates/slicecache/src/config.rs:193-197`
**Issue:** `store_hash` names the sockets of the helper, the owner and the sccache server. The separate binaries (`slicecache`, `sccache`, `ccache-storage-slicecache`) must compute the same name. `DefaultHasher` is documented as not stable across Rust releases; today it works because all binaries come from one build. A release built with another toolchain next to a still-running old server would not find it. `std::path::absolute` also does not resolve links, so one store folder under two names gets two owners.
**Fix:** Hash `store.as_os_str().as_bytes()` with `blake3` (already a dependency) and take the first 8 bytes; consider canonicalizing an existing store folder.

### IN-02: Setup prints an unrelated "ccache support is not installed" line, and the version parser is strict

**File:** `crates/slicecache/src/setup.rs:307-313`, `crates/slicecache/src/setup/ccache.rs:27-36`
**Issue:** A plain `setup` prints "ccache support is not installed: ... is missing" for users who never asked for ccache whenever the helper is not next to the program (for example a build without it). Also `version` returns `None` for strings such as `4.13-dev` or `4.14.0~rc1`, so `--ccache` refuses with "cannot read the version" for a new enough ccache.
**Fix:** Print the line only with `--ccache` (where it cannot happen, since `ccache_group` already refused) or drop it. Parse the leading digits of each part.

### IN-03: A plain `setup` keeps a stale ccache group, and only `--off` removes it

**File:** `crates/slicecache/src/setup.rs:158-162`, `crates/slicecache/src/setup/launcher.rs:50-77`
**Issue:** The group written by `--ccache` bakes the helper path, config path and store. A later plain `setup` keeps the old group unchanged (the test `a_plain_setup_keeps_the_ccache_group` requires it), even when `--store` or `--config` now differ, and the help text for `--ccache` does not say how to remove only the ccache part. The user must run `--off` and `setup` again.
**Fix:** Say this in the `--ccache` help and in the setup output, or refresh the group when a group already exists.

---

_Reviewed: 2026-12-24_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
