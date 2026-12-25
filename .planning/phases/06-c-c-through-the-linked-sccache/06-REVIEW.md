---
phase: 06-c-c-through-the-linked-sccache
reviewed: 2026-12-25T00:40:00Z
depth: standard
files_reviewed: 13
files_reviewed_list:
  - .github/workflows/rust.yml
  - crates/slicecache/src/cpp_paths.rs
  - crates/slicecache/src/late_cache.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/cpp.rs
  - third_party/sccache/src/commands.rs
  - third_party/sccache/src/compiler/c.rs
  - third_party/sccache/src/compiler/compile_hook.rs
  - third_party/sccache/src/compiler/mod.rs
  - third_party/sccache/src/lib.rs
  - third_party/sccache/src/server.rs
findings:
  critical: 0
  warning: 1
  info: 4
  total: 5
  necessity: 0
status: issues_found
---

# Phase 6: Code Review Report (re-review after 4150787)

**Reviewed:** 2026-12-25
**Depth:** standard
**Files Reviewed:** 13

## Summary

Scope: the changes since the verifier ran (parent repo `4150787..HEAD`; submodule `f050927d..8ee63b76`).
`cpp_paths.rs`, `compile_hook.rs`, `commands.rs`, `server.rs` and the submodule `lib.rs` have no change in this range (the
submodule diff is `compiler/c.rs`, `compiler/mod.rs` and the new `compiler/path_defines.rs`; the
`cpp_paths.rs` change is the path-swap removal, `ccc15ab`, which is already in the base). I read them
for context only. I did not run cargo or any test (shared-machine rule).

The new code that matters for the phase goal is "rule K" (`path_defines.rs`, wired into `c.rs`), `EarlyMisses`
in `late_cache.rs`, the CRSH socket start in `sccache_main.rs`, and the CI ccache install. I traced rule K
against the phase goal (second clone gets a hit; no path of the first clone in the object; correct
dependency files). The decision logic is conservative and I found no case where it gives a wrong hit on the
path slicecache uses. One latent hole exists when sccache direct mode is on (WR-01). It is off in slicecache
(`SccacheStorage` takes the empty `PreprocessorCacheStorage` default, and `direct_mode_stays_off` checks this),
so the phase goal holds today.

Checked and found sound: `-D` normalization (`-D X` becomes `-DX` through `NormalizedDisposition::Concatenated`,
so the separated form cannot slip past `is_define`); `holds_basedir` is a subset of `text_names_basedir`, so a
text that keeps the folders always gives `AsWritten`; `remove_spellings` cannot split a UTF-8 sequence; the
`-Xclang` and `-Wp`/`-Xpreprocessor` handling; the as-written hash path leaves the key of every compile with no
path define unchanged (`AsBefore` calls `hash_arguments` as before; the fixed-key unit test guards this).
`EarlyMisses` counts a get exactly once (before open in `LateCache::get`, after open in the engine), and the
`open()` function cannot return `Err` after the wrapper is made, so the retry loop cannot double-wrap.
The submodule commit `8ee63b76` is on `origin/slicecache-linked`, so CI with `submodules: true` can fetch it.
Necessity: no findings (reference read; nothing here defends against an impossible state).

## Warnings

### WR-01: Rule K is skipped on a preprocessor-cache (direct mode) hit, so an `AsWritten` key can be shared across folders

**File:** `third_party/sccache/src/compiler/c.rs:495-548` (lookup), `:666-674` (decision);
`third_party/sccache/src/compiler/preprocessor_cache.rs:441-472` (key)
**Issue:** `generate_hash_key` returns early on a preprocessor-cache hit (line ~548) with the object key stored in
the entry, before `path_defines::decide` runs. The preprocessor key is built with `hash_arguments(..., &basedirs)`,
which strips basedirs from every argument, including `-D`/`-U`. So with `SCCACHE_DIRECT=true`, folder one compiles
`-DROOT="/one/a" -g3 x.c`. Rule K decides `AsWritten` ("macro debug info records each define"). The entry
stores the key that holds `/one/a`. Folder two has the same preprocessor key (the `-D` value is stripped), the
include files match, so it gets folder one's key and folder one's object with `/one/a` in its macro debug info.
The same happens for `-grecord-gcc-switches`, `-include-pch`, `-Wp,-D...` and every other `AsWritten` reason that
does not put a basedir in the text (those are the only ones that keep `preprocessor_key`; `holds_basedir` clears
it). This is the wrong hit that rule K exists to prevent. It is latent: slicecache keeps direct mode off
(`crates/slicecache-sccache/src/lib.rs:138`, test `direct_mode_stays_off`), so only a user who changes the store
type or the fork default can reach it. But `c.rs` documents rule K as holding for the fork, and the guard is one
line away.
**Fix:** Do not let an `AsWritten` decision use or write a preprocessor entry, and keep the direct-mode lookup from
sharing path defines across folders:
```rust
// after the decision, next to the holds_basedir block
if matches!(defines, DefinesInKey::AsWritten(_)) {
    preprocessor_key = None;
}
```
and in the lookup (before line 495) build the preprocessor key so that a `-D`/`-U`/`-Wp` argument that holds a
basedir is hashed as written (reuse `hash_key_arguments(.., defines_as_written = true)` when
`path_defines::path_defines(..)` is not empty). That loses the cross-folder direct-mode hit for such compiles,
which is the safe side. Add a direct-mode two-folder test with `-g3`.

## Info

### IN-01: A `-D` after `-Xclang` is invisible to rule K, so `-Xclang -DX=<root>/a` with a debug-macro flag still shares the key

**File:** `third_party/sccache/src/compiler/path_defines.rs:92-96` (`path_defines`, `after_xclang`), `:268-269`
**Issue:** `path_defines` skips a `-D` that follows `-Xclang`, and `through_preprocessor` only looks at
`-Wp`/`-Xpreprocessor`. For `clang -Xclang -DX=/root/p/a -Xclang -debug-info-macro`, `defines` is empty, so `decide`
returns `AsBefore` before `flags_keep_defines` can see the `-Xclang`. The key is then made "as before" (basedir
stripped), which is the behavior that existed before rule K, so this is no regression. But the module header
promises "any doubt gives the per-folder key", and the unit test list treats `-Xclang -DQ=1` as a reason only when
a plain path define is also present. This form is rare.
**Fix:** In `decide`, count a `-D`/`-U` that holds a basedir after `-Xclang` as a path define for the "is there
anything to decide" test (keep skipping it in `key_args`), so that `flags_keep_defines` sees the `-Xclang`.

### IN-02: `-fembed-bitcode` is not in the flag list

**File:** `third_party/sccache/src/compiler/path_defines.rs:263-307` (`flag_reason`)
**Issue:** Not verified by a test or a run. As I know clang, `-fembed-bitcode` stores the `-cc1` command line in
the object (`__LLVM,__cmdline`), which would hold every `-D` value, like `-grecord-command-line`. The list has
no entry for it. It matters only for Apple targets that still pass the flag. If it is wrong, the cost of adding
it is one lost shared key.
**Fix:** Add `b"-fembed-bitcode"` (prefix match, as `MODULES` does) to `RECORD`, and add it to the flag test
table in `each_flag_that_lets_a_value_reach_the_object_keeps_the_defines_as_written`.

### IN-03: `EarlyMisses` has a contract that nothing enforces

**File:** `crates/slicecache/src/late_cache.rs:84-90` (doc of `LateCache::start`), `:39`
**Issue:** `LateCache::start` passes `&EarlyMisses` to `open`, and the doc says the returned cache and "each other
way to its stats" must call `add_to`. If an `open` forgets, early misses are lost with no error and no test fails
(`sccache_main::open` is the only real caller). `LateCache::stats` would then also miss them, since it asks the
unwrapped cache. A silent under-count of a stat is low harm, but the type allows it.
**Fix:** Either have `LateCache::start` wrap the cache itself for its own `stats()` (`early.add_to(cache)` when it
stores `State::Open`) and let `open` wrap only the clones it gives to the frontends, or keep the current shape and
add one test that a bare `open` closure loses the count, so the contract is visible.

### IN-04: Test and CI hygiene

**File:** `crates/slicecache/tests/cpp.rs:603` and `crates/slicecache/tests/common/cpp.rs:272`;
`.github/workflows/rust.yml:43-50`, `:64`
**Issue:** (a) `prefix_maps` is written twice with the same behavior (`cpp.rs` builds it on a local `spellings`;
`common/cpp.rs` has the `pub` copy that `cpp_faults.rs` imports). A change to the map order in one place makes the
tests disagree with each other. (b) The ccache install `curl -fsSLO` has no `--retry`, so a transient GitHub error
fails the whole job. (c) `./ccache --version | head -1` runs under the default `bash -eo pipefail`; if `head` closes
the pipe before `ccache` finishes writing, the step can fail with exit 141. The output is short, so it is rare.
**Fix:** (a) Delete the copy in `cpp.rs` and `use common::cpp::prefix_maps`. (b) `curl --retry 3 -fsSLO`.
(c) `ver="$(./ccache --version)"; printf '%s\n' "${ver%%$'\n'*}"`.

---

_Reviewed: 2026-12-25_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
