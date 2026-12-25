---
phase: 06-c-c-through-the-linked-sccache
reviewed: 2026-12-25T02:00:00Z
depth: standard
files_reviewed: 3
files_reviewed_list:
  - crates/slicecache/tests/cpp.rs
  - third_party/sccache/src/compiler/c.rs
  - third_party/sccache/src/compiler/path_defines.rs
findings:
  critical: 0
  warning: 2
  info: 4
  total: 6
  necessity: 1
status: issues_found
---

# Phase 6: Code Review Report (incremental re-review after PR #103)

**Reviewed:** 2026-12-25
**Depth:** standard
**Files Reviewed:** 3
**Status:** issues_found

## Summary

Scope: the changes of PR #103 (WR-01 of the earlier cycle, "Rule K sees path defines given through `-Xclang`
or as `--define-macro`"): parent repo `fcc76ab..HEAD` (`crates/slicecache/tests/cpp.rs`) and submodule
`8ee63b76..8331af9d` (`compiler/c.rs`, `compiler/path_defines.rs`). I read the whole of `path_defines.rs`, the
`generate_hash_key` flow in `c.rs` (lookup, `decide`, `key_args`, hash), `hash_key_arguments`,
`util::strip_basedirs_from_arg`, and how `gcc.rs` parses `-D`, `-Xclang`, `-Wp` and unknown long flags. I did not
run cargo or any test (shared-machine rule). I only grepped the files of the other findings to see whether they
still stand.

The fix is correct. Traced results:

- `define_body` is the one place that says what a define is. `path_defines` (decision), `key_args` (the
  `WithoutBasedirs` key) and `hash_key_arguments` (the `AsWritten` key) all use it, so the three agree on
  `-D`, `-U`, `--define-macro=` and `--undefine-macro=`.
- A `-Xclang -D...` form reaches `common_args` as `-Xclang`, `-DNAME=VALUE` (`gcc.rs` re-parses each
  `-Xclang` value and joins a two-character flag, so `-Xclang -D -Xclang X=v` becomes `-Xclang -DX=v`).
  `path_defines` no longer skips it. Because `-Xclang` is itself in `flag_reason`, any compile with a path
  define after `-Xclang` is `AsWritten` and keeps the per-folder key. This is the safe side.
- `--define-macro=X=v` is an unknown flag, so `gcc.rs` puts it in `common_args` as written. `--define-macro X=v`
  (value in the next argument) makes the value a second input (`multiple_input`), in either order, so the
  compile is not cached at all. The new test pins this.
- `hash_key_arguments` changed from `starts_with("-D")`/`("-U")` to `define_body(..).is_some()`. For `-D`/`-U`
  this is the same predicate as before (including after `-Xclang`, which was already as-written in the hash), so
  existing keys with `defines_as_written` do not move. The long spellings are new, and only change keys that
  are `AsWritten`. Keys with `AsBefore` (`hash_arguments`) do not change.
- The new integration case (`long_g3.c`, `--define-macro=ROOT=<root>/a -g3`) misses in the second clone. Before
  #103 it was `AsBefore` with the value stripped, so it would have hit with the first clone's path in the
  macro debug info. The expected count `REACHES_THE_OBJECT.len() + 4` matches the four extra compiles
  (control, wp, bare_g3, long_g3), and `2n - 1` puts with `hits == 1` still means "only the control hits".
- The unit tests (`assert_seen`, the long and separated cases, `key_args_remove_the_basedir_from_long_define_values`,
  the per-spelling hash test) are consistent with the code. `strip_basedirs_from_arg` strips both halves after
  each `=`, so `--undefine-macro=/one` (bare root) strips in the "as before" half of the hash test.

I found no new bug in the changed lines. WR-01 of the earlier cycle is now closed in the sense named by that
cycle's IN-01 (see Resolved). One older finding (the direct-mode hole) is still open and the change does not
touch it. One new warning is dead logic that the change left behind. Necessity reference read; one finding
(WR-02).

## Resolved since the earlier review

- **IN-01 (earlier): `-D` after `-Xclang` invisible to rule K.** Fixed by #103. `path_defines`
  (`path_defines.rs:131-149`) no longer tracks `after_xclang`, so `-Xclang -DX=<root>/a` counts as a path define;
  `a_path_define_through_xclang_is_seen` covers the glued form, the `-Xclang -D -Xclang X=..` form and
  `-Xclang -U<root>`, with and without `-g3`/`-frecord-command-line`. Note the cost: every compile with
  `-Xclang` and a path define now has a per-folder key (no sharing across folders). That is the intended
  conservative result.

## Warnings

### WR-01: Rule K is skipped on a preprocessor-cache (direct mode) hit, so an `AsWritten` key can be shared across folders

(Carried forward from the earlier review. Still valid. PR #103 does not change it, and it widens the set of
spellings affected: `--define-macro=X=<root>/a -g3` is now `AsWritten` on the normal path, but not on a
direct-mode hit.)

**File:** `third_party/sccache/src/compiler/c.rs:494-570` (preprocessor key and lookup, hit returns at ~537-562),
`:666-674` (decision), `:684` (the only place the preprocessor key is cleared)
**Issue:** `generate_hash_key` returns early on a preprocessor-cache hit, before `path_defines::decide` runs.
The preprocessor key is built with `hash_arguments(.., &basedirs)`, which strips basedirs from the define
values. So with `SCCACHE_DIRECT=true`, folder one compiles `-DROOT="/one/a" -g3 x.c`. Rule K decides
`AsWritten` ("macro debug info records each define"), the entry stores the object key that holds `/one/a`.
Folder two has the same preprocessor key (the value is stripped), so it gets folder one's object key and
folder one's object, with `/one/a` in its macro debug info. The same happens for `-grecord-gcc-switches`,
`-include-pch`, `-Wp,-D..`, `-Xclang -D..` and the long spellings: the preprocessor key is cleared only when
`holds_basedir` is true (line ~684), not for `AsWritten`. It is latent: slicecache keeps direct mode off
(`SccacheStorage` takes the empty `PreprocessorCacheStorage` default; test `direct_mode_stays_off`), so only a
user who changes the store type or the fork default reaches it.
**Fix:** Do not let an `AsWritten` decision write a preprocessor entry, and do not let the lookup share
path defines across folders:
```rust
// next to the holds_basedir block
if matches!(defines, DefinesInKey::AsWritten(_)) {
    preprocessor_key = None;
}
```
and build the preprocessor key before the lookup with `hash_key_arguments(.., defines_as_written = true)`
when `path_defines::path_defines(..)` is not empty (the lookup then differs per folder, the safe side). Add a
direct-mode two-folder test with `-g3`.

### WR-02: `key_args` still skips a define after `-Xclang`, which can no longer happen

**Category:** necessity
**File:** `third_party/sccache/src/compiler/path_defines.rs:85-100` (`after_xclang` in `key_args`), doc at
`:85-86`, test `key_args_remove_the_basedir_from_define_values_only` (lines 411-437)
**Issue:** `key_args` runs only for `DefinesInKey::WithoutBasedirs` (`c.rs:696-701`). `decide` reaches that
value only after `flags_keep_defines` found no reason, and `flag_reason` returns a reason for every
`-Xclang` (`path_defines.rs:284-285`). `flags_keep_defines` scans `common_args` and `arch_args`, and `key_args`
gets exactly `common_args + arch_args`. So a `WithoutBasedirs` compile has no `-Xclang` in the arguments
`key_args` sees, and `after_xclang` is never true there. The doc ("a define that follows `-Xclang` does not
change") and the unit test pin a state that the only caller cannot produce. This is not a wrong result today.
The risk is a later edit: if the `-Xclang` reason is removed from `flag_reason`, `path_defines` would count
`-Xclang -DX=<root>` as a path define while `key_args` leaves its value alone, so the key keeps the folder
(a miss, safe) while the log says the basedirs left the values. The two halves now disagree on what a define
is, which is what #103 was meant to remove.
**Fix:** Delete `after_xclang` from `key_args` and drop the `-Xclang` lines from the unit test (or make the
test assert the new, single rule: every `define_body` argument is stripped). Update the doc line to "every
define argument".

## Info

### IN-02: `-fembed-bitcode` is not in the flag list

(Carried forward; unchanged.)

**File:** `third_party/sccache/src/compiler/path_defines.rs:256-262` (`RECORD` in `flag_reason`)
**Issue:** Not verified by a test or a run. As I know clang, `-fembed-bitcode` stores the `-cc1` command line in
the object (`__LLVM,__cmdline`), which would hold every `-D` value, like `-grecord-command-line`. There is no
entry for it. It matters only for Apple targets that still pass the flag. A clang that does this plus a path
define gives a wrong shared hit; the cost of adding the entry is one lost shared key.
**Fix:** Add `b"-fembed-bitcode"` (prefix match, as `MODULES` does) to `RECORD`, and to the flag table of the
flag-reason unit test.

### IN-03: `EarlyMisses` has a contract that nothing enforces

(Carried forward; `crates/slicecache/src/late_cache.rs` is not in this change and I did not re-read it beyond
checking that the `add_to` call sites are as before.)

**File:** `crates/slicecache/src/late_cache.rs:33-39`, `:84-90`
**Issue:** `LateCache::start` passes `&EarlyMisses` to `open`, and the doc says the returned cache and each
other way to its stats must call `add_to`. If an `open` forgets, early misses are lost with no error and no
test fails. `LateCache::stats` would also miss them, since it asks the unwrapped cache. Low harm (a stat
under-count), but the type allows it.
**Fix:** Have `LateCache::start` wrap the cache for its own `stats()` itself, or add one test that a bare `open`
closure loses the count, so the contract is visible.

### IN-04: Test and CI hygiene

(Carried forward; all three parts still present: `rust.yml:47`, `:50`, `:64`; `tests/cpp.rs:603` and
`tests/common/cpp.rs:272`.)

**File:** `crates/slicecache/tests/cpp.rs:603`, `crates/slicecache/tests/common/cpp.rs:272`;
`.github/workflows/rust.yml:47-50`, `:61-64`
**Issue:** (a) `prefix_maps` is written twice with the same behavior. A change in one makes the tests disagree.
(b) The ccache install `curl -fsSLO` has no `--retry`, so a transient GitHub error fails the job. (c)
`./ccache --version | head -1` runs under `bash -eo pipefail`; if `head` closes the pipe early the step can fail
with exit 141. The output is short, so it is rare.
**Fix:** (a) Delete the copy in `cpp.rs` and `use common::cpp::prefix_maps`. (b) `curl --retry 3 -fsSLO`.
(c) `ver="$(./ccache --version)"; printf '%s\n' "${ver%%$'\n'*}"`.

### IN-05: The new integration case does not check the object bytes

**File:** `crates/slicecache/tests/cpp.rs:716-728`
**Issue:** The loop at the end checks `names_none_of(&object, &one)` only for `REACHES_THE_OBJECT`. The three
cases after it (`wp.c`, `bare_g3.c` and the new `long_g3.c`) are checked by the count only (`2n - 1` puts and
`hits == 1`). That does detect a wrong hit (a hit lowers the put count, and `wait_for` then fails), but it
fails as a timeout and does not show that clone two's object is free of clone one's path, which is the
phase goal. Each new spelling adds one more case on this blind side.
**Fix:** Add the three names to the check, for example iterate over
`REACHES_THE_OBJECT` names chained with `["wp.c", "bare_g3.c", "long_g3.c"]` (not `control.c`, which is the
expected hit and may still hold the path in `-g` data only through the define, so check it separately if wanted).

---

_Reviewed: 2026-12-25_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
