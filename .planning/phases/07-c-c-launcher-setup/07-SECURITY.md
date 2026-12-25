---
phase: "07"
slug: "c-c-launcher-setup"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-24"
---

# Phase 07 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail. Retroactive audit (state B) of the threat models in 07-01 and 07-02 PLAN.md, on develop 9088a6b. The SUMMARY files have no `## Threat Flags` section.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| HOME path → env.sh and printed line | The path of the home folder becomes shell code that each new shell runs | paths become shell code (integrity) |
| existing env.sh → setup | A file at the env path may belong to the user or to another tool | user file (integrity) |
| setup → user files | Setup replaces and deletes files in the home folder | env.sh, cargo config, shell profiles (integrity) |
| environment of setup → stderr | Values of CC, CXX, launcher variables, PATH and CCACHE_* go to the terminal | user environment (low sensitivity) |
| PATH → program lookup | The folders of PATH decide which files setup inspects | file metadata |
| setup → shell profile files | Setup changes a file that each new shell runs | shell code (integrity) |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-07-01 | Tampering / Elevation | `launcher::quote`, `env_text`, `source_line` | high | mitigate | `quote()` (`crates/slicecache/src/setup/launcher.rs:32`) single-quotes and writes `'` as `'\''`; a line break is refused; tests `a_quoted_path_comes_back_from_sh_byte_for_byte`, `a_path_with_a_line_break_is_refused` | closed |
| T-07-02 | Tampering | `--off` delete and overwrite of env.sh | medium | mitigate | `check_ours` needs line 1 to be the marker, before `install()` and any write; `a_file_of_another_program_is_refused`, `a_refusal_changes_nothing` (both paths, byte for byte) | closed |
| T-07-03 | Tampering | `write()` of env.sh | low | mitigate | `write()` (`crates/slicecache/src/setup.rs`) writes a temp file with mode 0o600, limits the mode to `old & mode`, syncs, and renames. Residual: a file with more than one hard link is written in place (so all names keep it); a crash there can leave a part of the text. env.sh is ours and normally has one link. Mode limit tested by `a_file_with_a_hard_link_keeps_it` and `a_profile_that_is_a_link_stays_a_link` | closed |
| T-07-04 | Denial of service | Build after `--off` | low | accept | See AR-07-01 | closed |
| T-07-05 | Tampering | `with_profile_line` / `--off` profile edit | high | mitigate | One line ending in `# slicecache setup`, removed only by that mark; the line is the output of `source_line` (T-07-01); `a_profile_gets_one_marked_line`, `setup_adds_one_line_to_the_shell_profile_and_off_removes_it`, `zsh_loses_the_line_of_an_older_setup_in_zshrc` | closed |
| T-07-06 | Tampering | Profile that is a dotfiles symlink | medium | mitigate | `write()` canonicalizes the path, so the link stays and its target gets the text. Test `a_profile_that_is_a_link_stays_a_link` added by this audit (it passed: no bug). A read-only link target is reported and skipped (`a_profile_that_cannot_be_written_does_not_stop_setup_or_off`). Residual as in T-07-03 for a profile with hard links | closed |
| T-07-07 | Tampering | Refusal ordering | medium | mitigate | All checks run before `install()` and any write; `a_refusal_changes_nothing` checks that a refused zsh setup leaves `.zshenv` uncreated (the plan named `.zshrc`; the 2026-12-22 amendment moved the line to `.zshenv`) | closed |
| T-07-08 | Spoofing / Tampering | Display of environment values | low | mitigate | Values and paths shown with `escape_debug()` (`conflicts.rs` lines ~85, ~169); `a_control_character_is_shown_escaped` | closed |
| T-07-09 | Elevation | `PathPrograms` lookup | low | mitigate | `PathPrograms::new` keeps only absolute folders; files are only inspected (metadata, canonicalize), never run; `the_path_walk_skips_relative_folders_and_finds_programs` | closed |
| T-07-10 | Information disclosure | Warning lines | low | accept | See AR-07-02 | closed |
| T-07-SC | Tampering | Package installs | high | mitigate | `git log -E --grep='\(07-0' -- Cargo.toml Cargo.lock 'crates/*/Cargo.toml'` is empty: no phase 7 commit changes a manifest or the lock file | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-07-01 | T-07-04 | An old build tree still calls `bin/sccache` after `--off`. The program is kept on purpose (CSET-02), and `SCCACHE_IGNORE_SERVER_IO_ERROR` (`sccache_main.rs:26`) lets it compile with no server. A true pass-through is deferred in 07-CONTEXT.md | plan 07-01 | 2026-12-24 |
| AR-07-02 | T-07-10 | Warnings echo values of the user's own environment to the user's own terminal; nothing goes over the network | plan 07-02 | 2026-12-24 |

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-24 | 11 | 11 | 0 | Claude (gsd-secure-phase, retroactive, ASVS L1) |

Note: the review finding WR-01 of 07-REVIEW.md (ccache variables hidden by name) is fixed in code: `conflicts()` now skips a ccache variable only when its value is the one the env file's group sets. `07-REVIEW-DISPOSITION.md` still shows it as open and is stale.

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-24
