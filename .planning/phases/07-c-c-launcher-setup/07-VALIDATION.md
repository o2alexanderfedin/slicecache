---
phase: "07"
slug: "c-c-launcher-setup"
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-24"
---

# Phase 07 — Validation Strategy

> Retroactive validation (state B: no VALIDATION.md, rebuilt from PLAN, SUMMARY and VERIFICATION). Audited 2026-12-24 on develop 9088a6b.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` (libtest); unit tests in `src/setup.rs`, `src/setup/launcher.rs`, `src/setup/conflicts.rs`; end-to-end tests in `crates/slicecache/tests/setup.rs` with a sandbox HOME (`Machine`) |
| **Config file** | none (workspace `Cargo.toml`) |
| **Quick run command** | `cargo test -p slicecache --locked --lib setup` |
| **Full suite command** | `cargo test -p slicecache --locked --lib && cargo test -p slicecache --locked --test setup` |
| **Estimated runtime** | ~60 s (`tests/setup.rs` runs a real CMake build and real shells) |

---

## Sampling Rate

- **After every task commit:** quick run command
- **After every plan wave:** full suite command
- **Before `/gsd-verify-work`:** full suite must be green
- **Max feedback latency:** ~60 s

---

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 07-01-01 | 01 | 1 | CSET-01, CSET-02 | T-07-01, T-07-02, T-07-03 | Paths are quoted and come back from `sh` byte for byte; a path with a line break is refused; a foreign env.sh is refused before any change | unit + e2e | `cargo test -p slicecache --lib launcher` (`a_quoted_path_comes_back_from_sh_byte_for_byte`, `a_path_with_a_line_break_is_refused`, `a_file_of_another_program_is_refused`) and `cargo test -p slicecache --test setup c_and_cxx_get_the_launcher_and_off_removes_it a_refusal_changes_nothing` | ✅ | ✅ green |
| 07-01-02 | 01 | 1 | CSET-01, CSET-02 | T-07-04 | CMake uses the launcher, a rebuild after a wipe gets hits, an old tree builds after `--off` | e2e | `cargo test -p slicecache --test setup cmake_uses_the_launcher_and_a_rebuild_gets_hits` | ✅ | ✅ green |
| 07-02-01 | 02 | 2 | CSET-01, CSET-02 | T-07-05, T-07-06, T-07-07 | One marked line in each profile, removed by `--off`, user text kept; a linked profile stays a link; refusal leaves `.zshenv` uncreated | unit + e2e | `cargo test -p slicecache --lib setup::` (`a_profile_that_is_a_link_stays_a_link` added by this audit, `a_file_with_a_hard_link_keeps_it`) and `cargo test -p slicecache --test setup setup_adds_one_line_to_the_shell_profile_and_off_removes_it zsh_with_zdotdir_set_in_zshenv_gets_the_launcher_in_each_shell a_profile_that_cannot_be_written_does_not_stop_setup_or_off a_refusal_changes_nothing` | ✅ | ✅ green |
| 07-02-02 | 02 | 2 | CSET-03 | T-07-08, T-07-09, T-07-10 | Each conflict rule; control characters shown escaped; relative PATH entries skipped | unit | `cargo test -p slicecache --lib conflicts` (`a_control_character_is_shown_escaped`, `the_path_walk_skips_relative_folders_and_finds_programs`, `another_remote_storage_is_a_conflict`, `the_variables_of_a_group_that_is_gone_are_a_conflict`) | ✅ | ✅ green |
| 07-02-03 | 02 | 2 | CSET-03 | — | Warnings name the conflict and ask for a new configure | e2e | `cargo test -p slicecache --test setup conflicts_are_warnings_that_ask_for_a_new_configure another_remote_storage_of_ccache_is_a_warning` | ✅ | ✅ green |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

Existing infrastructure covers all phase requirements.

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| A project with `if(CCACHE_PROGRAM AND NOT CMAKE_CXX_COMPILER_LAUNCHER)` (like clang2rust) takes the env launcher, and a second worktree gets hits with no path of the first | CSET-01 | Needs a real project build; the CMake fixture of `cmake_uses_the_launcher_and_a_rebuild_gets_hits` has no such guard. Phase 8 measures the real project | In a sandbox HOME: `slicecache setup`, source the printed line, configure and build the project in two worktrees, check `sccache --show-stats` for hits and `strings` of an object for the first worktree path |

---

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references (none missing)
- [x] No watch-mode flags
- [x] Feedback latency < 120 s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** approved 2026-12-24

## Validation Audit 2026-12-24

| Metric | Count |
|--------|-------|
| Gaps found | 1 |
| Resolved | 1 |
| Escalated | 0 |

The gap: no test showed that `write()` keeps a profile that is a symlink (the mitigation of T-07-06). Added `a_profile_that_is_a_link_stays_a_link` in `crates/slicecache/src/setup.rs`, next to `a_file_with_a_hard_link_keeps_it`. It passed on the first run (no product bug).

Green run on this audit (`-j 2`, nice 15, 4 test threads): `cargo test -p slicecache --lib` 102 passed (includes the new test); `--test setup` 22 passed; clippy `-D warnings` clean on `slicecache`.

Note: `07-REVIEW-DISPOSITION.md` still lists WR-01 as open, but the code now filters the ccache variables by value (`conflicts()` in `crates/slicecache/src/setup/conflicts.rs`, tests `another_remote_storage_is_a_conflict` and `the_variables_of_a_group_that_is_gone_are_a_conflict`).
