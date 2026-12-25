---
phase: "06"
slug: "c-c-through-the-linked-sccache"
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-24"
---

# Phase 06 — Validation Strategy

> Retroactive validation (state B: no VALIDATION.md, rebuilt from PLAN, SUMMARY and VERIFICATION). Audited 2026-12-24. Tests ran on develop 9088a6b; the branch is rebased on eda5d67, which changed only `.planning` files.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` (libtest), integration tests in `crates/slicecache/tests/` with the `CppSandbox` harness (`tests/common/cpp.rs`) |
| **Config file** | none (workspace `Cargo.toml`; CI in `.github/workflows/rust.yml` with `SLICECACHE_TEST_REQUIRE_TOOLS`) |
| **Quick run command** | `cargo test -p slicecache --locked --lib cpp_paths && cargo test -p slicecache --locked --test cpp -- --skip a_compile_never_reaches_another_sccache` |
| **Full suite command** | `cargo test --workspace --locked` (runs `a_compile_never_reaches_another_sccache` on port 4226: CI only) `&& cargo test --manifest-path third_party/sccache/Cargo.toml --lib compiler::` |
| **Estimated runtime** | ~60 s for `--test cpp` (real C compiles), a few seconds for the unit tests |

`a_compile_never_reaches_another_sccache` uses port 4226. That port is reserved on the owner's machine, so the local quick command skips it. CI runs it on both OSes.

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
| 06-01-01 | 01 | 1 | CPP-04, CPP-03 | T-06-01 | Clone two's object holds `./src/w.c` and no spelling of clone one | integration | `cargo test -p slicecache --test cpp a_second_clone_gets_a_c_file_that_names_its_path` | ✅ | ✅ green |
| 06-01-02 | 01 | 1 | HARN-01, HARN-02, CPP-01 | T-06-03 | Own store, config, socket, `SCCACHE_DIR`; nothing listens after teardown; ccache stays in the sandbox | integration | `cargo test -p slicecache --test cpp -- the_same_input_twice_is_a_hit teardown_leaves_nothing_listening ccache_stays_in_the_sandbox` (+ `a_compile_never_reaches_another_sccache` in CI) | ✅ | ✅ green |
| 06-02-01 | 02 | 2 | CPP-02, CPP-03 | T-06-02, T-06-04, T-06-05 | Probe errors give "no root" and an unchanged line; a bad override is ignored; no root gives a key per folder | unit | `cargo test -p slicecache --lib cpp_paths` (`a_root_that_cannot_be_a_basedir_is_no_root`, `an_override_that_is_relative_slash_or_elsewhere_is_ignored`, `no_root_keeps_the_key_per_folder`, `a_user_basedir_switches_the_rule_off`, `another_compiler_gets_no_map_and_a_key_per_folder`, `rustc_lines_do_not_change`) | ✅ | ✅ green |
| 06-02-02 | 02 | 2 | CPP-02, CPP-03, CPP-04 | T-06-05 | Second clone hits in and out of tree, with two spellings and a linked build folder; a tree with no `.git` and no override misses | integration | `cargo test -p slicecache --test cpp -- an_out_of_tree_build_beside_the_clone_is_shared a_root_with_two_spellings_is_shared a_build_folder_that_links_out_of_the_clone_is_shared_with_no_path_of_it a_tree_without_git_uses_the_override a_tree_without_git_or_override_is_kept_per_folder a_user_basedir_switches_the_rule_off` | ✅ | ✅ green |
| 06-03-01 | 03 | 3 | CPP-03, CPP-04 | T-06-07, T-06-09 | A root path left in the text keeps the key per folder | unit + integration | `cargo test --manifest-path third_party/sccache/Cargo.toml --lib -- compiler::c:: compiler::path_defines` and `cargo test -p slicecache --test cpp -- a_path_in_a_define_or_header_keeps_the_key_per_folder a_path_define_that_reaches_the_object_stays_per_folder an_unused_path_define_is_shared_and_equals_a_build_without_the_cache` | ✅ | ✅ green |
| 06-03-02 | 03 | 3 | CPP-05 | T-06-08 | `ninja -n` and `make -q` find no work after a hit from another clone; direct mode stays off | integration | `cargo test -p slicecache --test cpp -- ninja_finds_no_work_after_a_hit_from_another_clone make_finds_no_work_after_a_hit_from_another_clone direct_mode_stays_off` | ✅ | ✅ green |
| 06-03-03 | 03 | 3 | all | T-06-SC | Phase gate, fork pushed | gate | full suite command; `git -C third_party/sccache merge-base --is-ancestor HEAD origin/slicecache-linked` | ✅ | ✅ green |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

Existing infrastructure covers all phase requirements.

---

## Manual-Only Verifications

All phase behaviors have automated verification.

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
| Gaps found | 0 |
| Resolved | 0 |
| Escalated | 0 |

Green run on this audit (develop 9088a6b, `-j 2`, nice 15, 4 test threads): `cargo test -p slicecache --lib` 102 passed; `--test cpp -- --skip a_compile_never_reaches_another_sccache` 21 passed, 1 filtered; fork `cargo test --manifest-path third_party/sccache/Cargo.toml --lib compiler::` 491 passed, 0 failed.
