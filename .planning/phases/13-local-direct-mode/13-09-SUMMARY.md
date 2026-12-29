---
phase: 13-local-direct-mode
plan: 09
subsystem: cpp-direct-mode
status: complete
tags: [sccache, direct-mode, has-include, probes, token-pasting, computed-include, dI, dM, dD, pch]

requires:
  - phase: 13-local-direct-mode
    plan: 08
    provides: "SearchList, Markers, Directives, shadows() with Walk::record_earlier, ResultEntry.folders, StoredFolder, nothing_shadows; FORMAT_VERSION 4; the fork at 281fbdbd"
  - phase: 13-local-direct-mode
    plan: 07
    provides: "direct_rules::scan_text with TextScan.probes (Probe, ProbeKind, ProbeForm)"
  - phase: 13-local-direct-mode
    plan: 11
    provides: "SearchListMemo (owned, bounded memo of the -E -v run that the composition root makes)"
provides:
  - "Fork search_list.rs: Shadows.probes, Walk::record_probe, Walk::found_at (the start of __has_include_next), Directives.{probes,name_parts,macro_probes,defined}, Markers::echo, Markers.unechoed, Markers.taken, BuiltinFolders.predefined, predefined_macros; the probe run is -E -v -dM"
  - "Fork direct_rules.rs: probe rules by directive kind, MacroProbe and macro_probe (angle probes of #define bodies), TextScan.{name_parts,macro_probes,defined}, name_parts_of_arguments, name_parts_make_a_probe, define_names, include_echo"
  - "Fork preprocessor_cache.rs: ResultEntry.probes (ProbedFile), add_result_with_probes, probes_unchanged on a hit; FORMAT_VERSION 5"
  - "Fork c.rs: -dI lines taken from the text with their digest in the result key (take_include_echoes); shadows_of with the paste check, the -dI check and record_macro_probes"
  - "Fork gcc.rs, clang.rs: -dI in the preprocessor run of direct mode; -dD for a header build (PCH)"
  - "crates/slicecache/tests/direct_probe.rs (15 tests); computed-include and raw-string tests in direct_shadow.rs; is_clang, embed_std and the shadow helpers in tests/common/cpp.rs"
affects: [13-10, 16, 17]

actuals:
  tokens: 22790
  tasks: 2
  commits: 5
plan_head_before: df7a2b5233c8dcbf975bc92172cd6445c393aab2
plan_head_after: 106c5854999a016fc81472d4f8a788fc38a99a6a

tech-stack:
  added: []
  patterns:
    - "A probe records each folder that it looked in, up to the first one with a file of the name, and whether it had one; __has_include_next records every folder from its earliest start"
    - "A paste can make a name only from tokens of the text, of the arguments or of predefined macros, so a word break of each probe name over the name parts of the compile decides the rule"
    - "-dI gives the name of every include that ran after macro expansion, also one that a guard skips; the lines are blanked in the text, and their digest goes into the result key"
    - "An angle probe of a #define body is recorded only when no identifier of its name can be a macro (parameters, #define names, -D/-U names, -dM predefined macros); one -E -v -dM run gives both the search list and the predefined macros, in one memo"

key-files:
  created:
    - crates/slicecache/tests/direct_probe.rs
  modified:
    - "third_party/sccache (fork 281fbdbd..3b198261; src/compiler/{search_list,direct_rules,preprocessor_cache,c,gcc,clang,compiler}.rs)"
    - crates/slicecache/tests/direct_shadow.rs
    - crates/slicecache/tests/direct_rules.rs
    - crates/slicecache/tests/direct_text.rs
    - crates/slicecache/tests/common/cpp.rs
    - docs/cpp.md
    - .planning/phases/13-local-direct-mode/deferred-items.md

key-decisions:
  - "A probe records the folders up to the first one with a file of the name (the plan's model); __has_include_next records every folder from the earliest start, because its true start may be later than the earliest split"
  - "A probe in a #define body: a quoted name, __has_include_next and an alias are rule probe (Clang answers a quoted probe of a macro beside the file that uses it). An angle name is recorded as a probe of the defining file only when no identifier of it can be a macro (owner's choice after the two-folder check: the folder of the use does not count, but macros in the name expand at the use)"
  - "Token pasting: the parts of probe names on #if, #elif and #define lines, of the argument values and _ (__USER_LABEL_PREFIX__) must not join to a probe name, else rule probe"
  - "Deferred item of 13-08: -dI, not the holder-folder fix. A header entered from a real file with no -dI line before it writes no entry (include_not_modelled)"
  - "The -dI lines are blanked in the text, so their digest with their places goes into the result key: a raw-string line that looks like one must change the key"
  - "A header build preprocesses with -dD (not with -fdirectives-only or -frewrite-includes, which keep the directives): the -E text has no #define lines, and the cache gave an old GCC PCH after an edit of a macro"
  - "FORMAT_VERSION 5; the golden direct key is fa5a6d68...3601fb"

requirements-completed: [DIR-04]

duration: about 6 h
completed: 2026-12-29
---

# Phase 13 Plan 09: Header probes in direct mode Summary

**A direct entry records each literal `__has_include` and `__has_include_next` probe (source and every header, system headers too) with the folders it looked in and their answers, and every hit checks them again. An angle probe in a `#define` body (libstdc++ `__has_include(<tbb/tbb.h>)`) is recorded the same way when no word of its name can be a macro. Aliases, quoted probes in macros, pasted probe names and macro-made names refuse direct mode. The preprocessor runs with `-dI`, so an `#include MACRO` that a guard skips is checked by its real name. The `<stdint.h>`, `<stdio.h>`, `<vector>` and `<cstdint>` controls are direct hits on macOS (Clang) and Linux (GCC 13.3).**

## Accomplishments

- **Probes (plan task 2, D-17).** `Walk::record_probe` records, for each literal probe, the folders up to the first one with the name (quoted: the folder of the file first), or every folder after the start for `__has_include_next`. `ResultEntry.probes` keeps them with the stored folders of plan 13-08, so an entry made in one folder is checked against the headers of another clone. A probed file newer than the compile start writes no entry (`too_new`). FORMAT_VERSION 5.
- **Probe aliases and pasting (from plan 13-07).** A `#define` body with `__has_include` as an alias, a quoted name or `__has_include_next`, a probe name with no `(` on an `#if` line, and probe-name parts that `##` can join (text, `-D` values, `_`) are rule `probe`.
- **Angle probes of macro bodies (owner's narrower option 1).** Recorded as probes of the defining file, checked whether or not the macro is used, when no identifier of the name is a parameter, a `#define` name of any file of the compile, a `-D`/`-U` name or a predefined macro. The predefined macros come from `-dM` added to the `-E -v` run (same `SearchListMemo`); an empty list, `-imacros` or a name with `#`, a blank, a quote or a backslash refuses.
- **Computed includes that a guard skips (from plan 13-08).** The preprocessor of direct mode runs with `-dI`. Its lines (after macro expansion, also for skipped includes) are read as directives of the current file and checked like literal includes; they are blanked in the text and their digest goes into the result key. An entered header with no `-dI` line before it writes no entry.
- **A wrong GCC PCH in normal mode (found on Linux).** A header build is keyed on its `-E` text, which has no `#define` lines, so after an edit of a macro only, the cache gave the old `.gch` (CMake `target_precompile_headers` with GCC printed `3` after `CFG` became `4`). A header build now preprocesses with `-dD`. **The released slicecache 0.6.0 has this bug too** (normal mode, GCC PCH): the released slicecache launcher in the `alexs-ci/rust` image gives the same wrong value; a plain build gives the right one.
- **Direct tests with GCC.** `typical_build_flags_stay_direct`, `pch_and_module_flags_are_never_direct`, `embed_is_never_a_direct_hit` and `a_cmake_pch_build_gets_no_direct_hit` used Clang-only flags or counts; they now use the form of each compiler (`is_clang`, `embed_std`). A compiler with no `#embed` (GCC 13) skips the embed test.

## Red results

| Test | Red at | Assertion |
|------|--------|-----------|
| `a_probed_header_that_appears_is_a_miss`, `a_probed_header_that_goes_is_a_miss`, `a_probe_in_a_system_header_is_rechecked`, `has_include_next_is_rechecked` | fork `281fbdbd` | "a shadowed header must not give a direct hit, left: 2, right: 1" |
| `a_probe_entry_is_shared_and_rechecked_in_another_folder` | fork `281fbdbd` | left: 3, right: 2 (folder three) |
| `a_probe_through_a_macro_alias_is_never_direct`, `a_probe_name_made_by_pasting_is_never_direct`, `a_quoted_probe_in_a_macro_body_is_never_direct` (then the angle form), `a_probe_name_part_in_an_argument_is_never_direct` | fork `281fbdbd` | "must never be a direct hit, left: 2, right: 1" |
| `a_new_header_beside_a_second_includer_of_a_computed_include_is_a_miss` | fork `281fbdbd`, and again with the `-dI` lines dropped | left: 2, right: 1 |
| `a_raw_string_line_like_an_include_stays_in_the_key` | fork `15261165` | "the object of the old raw string came back" |
| `a_macro_in_the_name_...`, `a_define_argument_in_the_name_...`, `a_predefined_macro_in_the_name_of_a_probe_in_a_macro_body_is_never_direct` | `3b198261` with the macro check off | "must never be a direct hit, left: 2, right: 1" |
| `a_tbb_like_probe_in_a_macro_body_is_direct_and_rechecked` | fork `e5d91b51` (every macro-body probe refused) | "direct_puts is not 1 or more" |
| `a_cmake_pch_build_gets_no_direct_hit` (Linux, GCC) | fork `e24fba83` | "the edit of the PCH header, left: \"3\\n\", right: \"4\\n\"" |
| fork `a_header_build_keeps_its_macros_in_the_text` | fork `e24fba83` | `assertion failed: run(header(), CCompilerKind::Gcc, false)` |

## Positive controls

- `system_headers_still_hit_with_the_probe_check` (`<stdint.h>`, `<stdio.h>` with `cc`; `<vector>`, `<cstdint>` with `c++`; `direct_misses_not_allowed` 0) and `an_abseil_like_probe_stays_a_hit`: pass on macOS (Apple clang) and Linux (GCC 13.3, `alexs-ci/rust:latest` container).
- Before the narrower rule, Linux failed this control: libstdc++ `c++config.h:870` has `#define _GLIBCXX_USE_TBB_PAR_BACKEND __has_include(<tbb/tbb.h>)`, and every macro-body probe was refused. The plan stopped and reported, and the owner chose the narrower rule.
- Two-folder check (Apple clang 21, GCC 13.3, Clang on Linux): an angle probe of a macro is not answered beside the file that uses it or the file that defines it; a quoted one is. But `<FOO/y.h>` gives 0 before `#define FOO bar` and 1 after: macros in the name expand at the use.

## Test results

- Fork `cargo test --no-default-features --lib`: 800 passed. `cargo check --no-default-features --benches`: ok. Fork `cargo fmt --check`: ok.
- macOS direct suites: direct_probe 15, direct_shadow 17, direct_text 6, direct_rules 7, direct 2, direct_key 5, direct_depfile 8, cpp 28, stats 4: all pass.
- Linux (GCC 13.3) direct suites: the same, all pass (direct_key 4 with one Clang-only skip; the embed test skips: no `#embed`).
- Workspace `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -D warnings`: ok.
- Full workspace: Linux 60 binaries, 743 passed, 0 failed, 1 ignored. macOS 60 binaries, 757 passed, 0 failed, 1 ignored.

## Fork commits (o2alexanderfedin/sccache `slicecache-linked`, fast-forward 281fbdbd..3b198261)

- `15261165` Direct mode: record __has_include probes, refuse probe aliases, read -dI lines
- `e24fba83` Direct mode: keep the lines that -dI wrote in the result key
- `e5d91b51` Keep the macros of a header build in the preprocessed text
- `3b198261` Direct mode: record an angle probe of a macro body when no macro is in its name

## Task Commits

- `a121623` test(13-09): probes, probe aliases and a skipped computed include must not give a direct hit (red)
- `e6c09f8` test(13-09): a probe in a macro body and a raw-string include line must not give a wrong hit (red)
- `783444d` fix(13-09): the direct tests use the flags of GCC with GCC
- `ffae233` chore(13-09): move the sccache fork to 3b198261
- `106c585` docs(13-09): header probes and computed includes in direct mode

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The `-dI` lines left the result key**
- **Found during:** review of the `-dI` fix
- **Issue:** blanking the lines removed them from the text that the result key hashes; a raw-string line `#include "aa.h"` changed to `"bb.h"` gave the old object.
- **Fix:** their digest with their places goes into the extra hashes of the key (fork `e24fba83`).
- **Commit:** `e6c09f8` (test), `ffae233` (pointer)

**2. [Rule 1 - Bug] A GCC PCH build gave the old PCH after a macro edit (normal mode, also in 0.6.0)**
- **Found during:** fixing the Linux tests (coordinator: every failing test gets a root-cause fix)
- **Fix:** `-dD` for header builds unless the text keeps directives (fork `e5d91b51`)

**3. [Rule 1 - Bug] Four direct tests failed with GCC**
- **Fix:** the flags and counts of each compiler (`783444d`)

### Plan changes
- A probe in a `#define` body is not recorded as the plan assumed; only the angle form with no possible macro in its name (owner's decision after two stops).
- `__has_include_next` records every folder from its earliest start, not only up to the first found file.
- The shadow helpers of `direct_shadow.rs` moved to `tests/common/cpp.rs` to be shared with `direct_probe.rs`; files outside `files_modified`: `search_list.rs` of the fork carries most of the work, plus `gcc.rs`, `clang.rs`, `direct_rules.rs`, `compiler.rs` (a mock test).
- `__has_embed` in a `#define` body stays rule `embed` (as on every directive line).

## Known Stubs

None.

## Threat Flags

None: no new network, auth or file surface. The new compiler runs are `-dI`/`-dD` flags of the existing preprocessor run and `-dM` in the existing `-E -v` run.

## Self-Check: PASSED

Files and commits above exist; the fork commits are on origin/slicecache-linked.
