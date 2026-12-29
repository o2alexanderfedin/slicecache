# Phase 13 deferred items

## From plan 13-04: a relative include path outside every basedir gives a wrong direct hit in another clone

- **Status: fixed in plan 13-08** (fork `a6f8dcea`). An include outside every basedir that a line marker spells relative to the working folder now pins the result to its tree (`ValidFor::Tree`), and `FORMAT_VERSION` is 4. Test: `a_relative_include_outside_the_project_is_not_shared_between_clones` in `crates/slicecache/tests/direct_shadow.rs` (red before the fix: clone two got a direct hit, `left: 2, right: 1`).

- **Found during:** the review of plan 13-04, with a probe test that was not committed.
- **Case:** two clones `c1` and `c2`. Each has `<clone>/proj` (with `.git`), the build folder `<clone>/build` and `<clone>/inc/h.h`, which is outside the project and not an extra root. The two headers differ. Run `cc -I../inc -c <clone>/proj/src/x.c -o x.o` in `<clone>/build`. The compile in `c2` is a direct hit and gets the object of `c1` (probe: `direct hits: 2, objects equal: true`).
- **Why:** both compiles have the same direct key. The arguments are the same text, the source path loses its basedir, and the working folder is `../build` from both roots. The fork records `/…/c1/inc/h.h` with its absolute path, because it is outside every basedir. It does not pin the result to the tree (`ValidFor::AnyTree`), so the compile in `c2` checks the header of `c1`.
- **Not caused by 13-04:** the hit was the same before this plan, because the old key had no working folder.
- **Likely fix:** when an include outside every basedir has a relative spelling in the preprocessor output (the working folder found it), pin the result to its tree, or to its working folder. Absolute spellings (`-I/opt/x/include`, system headers) can stay shared, because their arguments are the same text in every clone. The flag must go from `process_preprocessor_line` to `add_result`, and `FORMAT_VERSION` must be raised.
- **Where:** fork `src/compiler/c.rs` (`process_preprocessor_line`, `remember_include_file`) and `src/compiler/preprocessor_cache.rs` (`add_result`, `relativize_include`). Plan 13-08 changes `ResultEntry` and `FORMAT_VERSION` too, so the fix fits there or in a plan just before it. It needs a test like the probe above.

## From plan 13-07: a probe through a macro alias (for plan 13-09)

- **Case:** `#define HAS __has_include` then `#if HAS(<x.h>)`, or a probe name made by token pasting. No text scan sees the probe, so a new `x.h` on the search path could give a wrong direct hit.
- **Rule for 13-09 (conservative, as D-17):** a `#define` whose body names `__has_include`, `__has_include_next` or `__has_embed`, or a directive line that pastes tokens (`##`) into such a name, refuses direct mode for that compile. System headers are scanned too. Each case gets a test that is red first. If this turns off direct mode for `<stdint.h>`, `<stdio.h>`, `<vector>` or `<cstdint>`, stop and report.

## From plan 13-08: a guarded include whose name a macro makes leaves no trace

- **Fixed part (plan 13-08, fork `281fbdbd`):** a guarded header that another file includes again (for example `src/s.c` includes `a.h` and then `val.h`, and `inc/a.h` read `inc/val.h` first) leaves no line marker. The shadow check now reads the includes with a literal name in the text of the source and of each recorded file. Tests: `a_new_header_beside_a_second_includer_is_a_miss` and `a_shadow_of_a_second_spelling_is_a_miss` in `crates/slicecache/tests/direct_shadow.rs` (both red at fork `a6f8dcea`: `left: 2, right: 1`).
- **Open case:** `#include MACRO` (a computed include) that a guard skips, from a file in another folder than the first includer. Its name is not in the text, so a new header of that name in the folder of the second includer is not checked. Boost.Preprocessor uses computed includes, so refusing them would cost many hits.
- **Likely fix:** record the folders of every file that holds a computed include as earlier folders for each file that the compile entered with that file as a possible includer, or run the preprocessor with `-dI` (it prints each include directive, also a skipped one) and read the spellings from it. Needs a test that is red first.
