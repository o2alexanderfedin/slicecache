---
phase: "06"
slug: "c-c-through-the-linked-sccache"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-24"
---

# Phase 06 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail. Retroactive audit (state B) of the threat models in 06-01, 06-02 and 06-03 PLAN.md, on develop 9088a6b (the branch is rebased on eda5d67, which changed only `.planning` files). The SUMMARY files have no `## Threat Flags` section.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| build tool → sccache client | The compile line, the cwd and the environment come from the build; the hook reads paths from them | paths, flags (not secret) |
| client → shared cache key | What the hook adds (`-ffile-prefix-map`, `SCCACHE_BASEDIRS`) decides which folders share one object | cache key (integrity) |
| environment → hook | `PWD`, `SLICECACHE_PROJECT_ROOT`, `SCCACHE_BASEDIRS` come from the user's shell or the build tool | paths (not secret) |
| preprocessed text → shared key | Text that holds a folder path decides whether two folders may share an object | source text (integrity) |
| cached entry → build tool | After a hit, ninja and make trust the `.d` files and the object times | build outputs (integrity) |
| test process → user machine | Tests start servers and compilers; they must not reach the user's sccache, config or caches | user files (isolation) |
| parent repo → fork remote | CI checks out the fork commit that the gitlink names | source code (integrity) |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-06-01 | Tampering | `CppPaths` basedir and map (cache key) | high | mitigate | `crates/slicecache/src/cpp_paths.rs` sets the maps and the basedirs together for the root; `a_second_clone_gets_a_c_file_that_names_its_path` and `names_none_of` in `tests/cpp.rs` check that clone two's object holds no spelling of clone one | closed |
| T-06-02 | Denial of service | `CompileHook::before_compile` in the client | high | mitigate | `before_compile` returns no `Result`; `FsProbe::canonicalize` gives `Option`, and every `None` gives "no root" or the logical spelling (`cpp_paths.rs` lines ~301-354); no `unwrap` on paths outside tests; unit tests `a_root_that_cannot_be_a_basedir_is_no_root` (no real path) and `the_buster_of_the_user_stays_first` (folders that cannot be resolved) | closed |
| T-06-03 | Information disclosure | Test harness | medium | mitigate | `CppSandbox` (`tests/common/cpp.rs:77`) uses `env_clear()` with sandbox paths and its own `SLICECACHE_CONFIG`; `teardown_leaves_nothing_listening`, `ccache_stays_in_the_sandbox`; `a_compile_never_reaches_another_sccache` runs in CI (port 4226 is reserved on the owner's machine) | closed |
| T-06-04 | Tampering | `SLICECACHE_PROJECT_ROOT` handling | medium | mitigate | A relative value, `/`, or a root that does not hold the source is ignored: `an_override_that_is_relative_slash_or_elsewhere_is_ignored`, `the_override_is_the_root_when_it_holds_the_source`, `a_root_of_slash_is_no_root` | closed |
| T-06-05 | Tampering | No-root case | high | mitigate | Empty basedir, no map, real cwd and source folder in `SCCACHE_C_CUSTOM_CACHE_BUSTER`: unit `no_root_keeps_the_key_per_folder`, integration `a_tree_without_git_or_override_is_kept_per_folder` | closed |
| T-06-06 | Denial of service | `-ffile-prefix-map` on GCC < 8 or Clang < 10 | low | mitigate | Was accepted as AR-06-01. Mitigated by PR #120: `crates/slicecache/src/compiler_version.rs` asks the compiler for its kind and version, and only GCC 8, Clang 10 or Apple clang 13 and newer get the map. The answer is kept on disk per compiler (path, real path, size, time of change). A probe that fails, takes too long or gives an unknown text gives no map and a key per folder, so an old compiler never sees the flag | closed |
| T-06-07 | Tampering | `generate_hash_key` in fork `c.rs` | high | mitigate | `holds_basedir` (`third_party/sccache/src/compiler/c.rs:1663`) and rule K (`compiler/path_defines.rs`) keep the folders in the key when a root path stays in the text; fork unit tests `holds_basedir_*` and `path_defines` tests; integration `a_path_in_a_define_or_header_keeps_the_key_per_folder`, `a_path_define_that_reaches_the_object_stays_per_folder`. Direct mode (review WR-01, fixed in PR #108 through fork PRs #6 and #7): a compile whose defines go into the key as written does not use direct mode, and no direct-mode entry is written when only the preprocessed text gives AsWritten. Code: `c.rs:497` calls `path_defines::as_written_before_text` and skips the direct-mode lookup and write; fork test `direct_mode_does_not_share_a_path_define_that_reaches_the_object` (4 cases, green in this audit). Also, direct mode is off with the slicecache storage (`direct_mode_stays_off`) | closed |
| T-06-08 | Tampering | Dependency files after a cross-folder hit | medium | mitigate | Direct mode stays off (`direct_mode_stays_off` with `SCCACHE_DIRECT=true`, `direct_cache_hits == 0`); `ninja_finds_no_work_after_a_hit_from_another_clone`, `make_finds_no_work_after_a_hit_from_another_clone` check no work and no path of clone one in the `.d` files | closed |
| T-06-09 | Denial of service | `holds_basedir` on a large preprocessed file | low | mitigate | One `memchr::memmem::find_iter` pass per basedir (`c.rs:1665`); only the line around a match is read | closed |
| T-06-SC | Tampering | Package installs | low | mitigate | `git log -E --grep='\(06-0' -- Cargo.toml Cargo.lock 'crates/*/Cargo.toml'` is empty: no phase 6 commit changes a manifest or the lock file; CI installs only `ninja-build` (Ubuntu) and `ninja` (Homebrew core) | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-06-01 | T-06-06 | An old compiler that does not know `-ffile-prefix-map` fails the compile. The compiler floor is an owner decision in 06-CONTEXT.md ("Flag injection"); the user switches the rule off with `SCCACHE_BASEDIRS`; docs name the floor. A version check is deferred. **Superseded 2026-12-24:** PR #120 adds the version check, so T-06-06 is now mitigated, not accepted | owner (06-CONTEXT.md) | 2026-12-24 |

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-24 | 10 | 10 | 0 | Claude (gsd-secure-phase, retroactive, ASVS L1) |
| 2026-12-24 | 10 | 10 | 0 | re-check at develop 90a535b: T-06-06 moved from accept (AR-06-01) to mitigate by PR #120 (compiler version check) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-24
