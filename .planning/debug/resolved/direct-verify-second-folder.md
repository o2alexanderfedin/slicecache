---
status: resolved
trigger: "smoke-16 tiny: verify build in a second folder gives 2 checks, 2 mismatches (file.c, main.cpp), reason 'no input difference found'; objects identical; only the preprocessor-based result key differs"
created: 2027-01-01T14:30:00Z
updated: 2027-01-01T22:20:00Z
---

## Current Focus

reasoning_checkpoint:
  hypothesis: "The result key of a direct-mode compile with an include holds the folder because `take_include_echoes` digests each `-dI` line with its byte offset in the raw text (the line markers before it hold the absolute source path), and with its raw text; the blanked line also keeps the length of that text in the hashed text"
  confirming_evidence:
    - "clang -E -dI of one file in two folders: the first -dI line at byte 284 vs 322"
    - "direct_folder.rs red before the fix: same-length control folder 0 mismatches / hit, longer folder 1 mismatch / miss; unity source with absolute includes misses even in the same-length folder"
    - "smoke log: direct key equal (entry found), only the result key differs; a.c (no -dI line, no digest) hits"
  falsification_test: "After the fix the longer folder still mismatches or misses: then another input holds the folder"
  fix_rationale: "The digest takes line numbers (folder-free). The text of a line goes in with the basedirs of the key stripped only when the include entered its file (the next line that is neither blank nor a flagless marker is the flag-1 marker of the same spelled name); a not-entered line with a basedir counts as a basedir in the text (key keeps the folders, no entry), because a raw string line can look the same and the object holds it. The taken lines leave the text (only the newline stays), so the hashed text does not hold their length. This removes the folder from the only key input that was not basedir-normalized, where the folder is only a label"
  blind_spots: "GCC -dI output form not run here (macOS clang only); Windows paths in -dI lines rely on strip_basedirs as the text does"
  candidate_causes:
    - "code: the -dI digest in the fork (confirmed)"
    - "config/environment: a per-folder path map flag or env var in the key (eliminated: same-length control folder has the same key; args are basedir-stripped)"
    - "data: a header that differs per folder (eliminated: copies, objects identical)"
  and_gate: "no: one input (the -dI digest) suffices; the line text part needs an in-tree absolute include, a separate trigger of the same fault"

hypothesis: confirmed and fixed (see reasoning_checkpoint and Resolution)
test: done: fork unit tests, 12 C/C++ test files, clippy and fmt of the fork and of slicecache
expecting: smoke-16 with a new release binary prints `verify: pass`
next_action: none: resolved. smoke-16, SQLite, abseil and clang2rust say verify: pass in profile-16c (16-04-SUMMARY.md, 16-04c)
bug_class: Bohrbug (deterministic: depends only on the path of the folder)

## Symptoms

expected: the verify build in a second folder (a copy, path map per folder) gives 0 mismatches, as in the same folder
actual: 2 checks, 2 mismatches on file.c and main.cpp; a.c (no include, same flags incl. -g) hits in the second folder
errors: "Direct mode verify: .../m2/file.c: the entry gives the result 2ddff8..., the preprocessor gives 9aa957...; the entry is removed. Likely reason: no input difference found (an input that the entry does not model)"
reproduction: smoke-16 on the tiny project (run-270101-140127), BIN_COMMIT 56cc49a, direct_mode and verify_direct on; folder 1 = c/src, folder 2 = c/src/.claude/worktrees/m2
started: first smoke with verify in a second folder (Phase 16, plan 16-04)

## Eliminated

## Evidence

- timestamp: 2027-01-01T14:32:00Z
  checked: folder-server.log of run-270101-140127
  found: file.c and main.cpp: "Preprocessor cache hit to verify" (the direct key is the same in both folders), then the mismatch; a.c: hash key 5e6a74... is a cache hit; scratch.cpp keeps folders (path define), as designed
  implication: the direct key is folder-free; the result key of the compiles with an include is not

- timestamp: 2027-01-01T14:35:00Z
  checked: fork src/compiler/c.rs take_include_echoes (added in e24fba83)
  found: the digest of each `-dI` line is `format!("{start}:{}:", end - start)` + the line, where `start` is the byte offset in the raw preprocessor output; the digest goes to `markers.taken` and then to `extra_hashes` of the result key (line 904)
  implication: any byte before a `-dI` line that depends on the folder moves the offset

- timestamp: 2027-01-01T14:37:00Z
  checked: `clang -x c -E -fminimize-whitespace -dI` of the same file.c (absolute path) in two temp folders of different path length
  found: first `#include <string.h> /* clang -E -dI */` at byte 284 in one folder and 322 in the other (the line markers `# 1 "/abs/.../file.c"` come first)
  implication: the offset, so the digest and the key, depend on the length of the folder path; basedir stripping of the text does not reach the digest

- timestamp: 2027-01-01T14:38:00Z
  checked: existing cross-folder direct tests (direct_shadow, direct_probe, direct_depfile, direct_key)
  found: all use folders of the same path length (share/one vs share/two, make/one vs make/two) or relative paths
  implication: why no test caught it

- timestamp: 2027-01-01T14:55:00Z
  checked: new crates/slicecache/tests/direct_folder.rs, before any fix (fork 0be62467)
  found: all 3 red. (1) verify sandbox, absolute paths, source with <string.h>: control folder f/two (same path length) 0 mismatches and a hit; folder f/second-copy 1 mismatch (as the smoke). (2) verify off, header mtime in the future (too_new, no direct entry): control folder a hit, second folder a miss (cache_hits 1, wanted 2). (3) unity source with absolute in-tree includes: even the same-length control folder misses (the -dI line text holds the folder)
  implication: hypothesis confirmed in the product; the fault costs real hits whenever the direct lookup gives no result (entry refused after the preprocessor, dropped, evicted, not yet written; verify mode always); the line text and its blanked length are the same class of fault

- timestamp: 2027-01-01T15:40:00Z
  checked: first fix (line numbers, basedirs stripped from every taken line, lines leave the text): fork unit tests and all 12 C/C++ test files
  found: all green, direct_folder 3 of 3
  implication: the offset and the line text were the only folder inputs in these cases

- timestamp: 2027-01-01T15:55:00Z
  checked: new test a_raw_string_line_like_an_include_line_keeps_the_folders (a raw string line `#include "<own folder>/inc/v.h" /* clang -E -dI */`, per folder) against the first fix
  found: red: folder two got the object of folder one (the string with the path of folder one); the taken line left the text, so holds_basedir did not see it, and the stripped digest was the same in both folders
  implication: stripping basedirs from every taken line opens a wrong-object path; only a line whose include entered its file may lose its basedir

- timestamp: 2027-01-01T16:05:00Z
  checked: `clang -E -dI` of a unity source with absolute includes
  found: after `#include "/abs/src/a.c" /* clang -E -dI */` Clang writes a marker that only sets the line of the includer (`# 1 "/abs/build/unity.c"`, no flags), then `# 1 "/abs/src/a.c" 1`
  implication: the entered check skips blank lines and flagless markers, then needs the entry marker (flag 1) of the same spelled name

- timestamp: 2027-01-01T16:10:00Z
  checked: final fix (TakenLine.entered; a not-entered taken line with a basedir is a basedir in the text) : fork unit tests (117 pass), direct_folder 4 of 4
  found: raw-string test green (own object, no hit), unity test green, the smoke case and the too_new case green
  implication: the key is folder-free where the folder is only a label, and keeps the folders where a raw string puts it into the object

- timestamp: 2027-01-01T16:40:00Z
  checked: `clang -E -dI -include /abs/inc/v.h`, and new test a_forced_include_by_absolute_path_is_a_hit_in_a_folder_with_a_longer_path
  found: after the forced include line Clang writes `# 1 "<built-in>"` (flagless) and then the flag-1 marker of /abs/inc/v.h: entered. Test green (0 mismatches, a hit in each folder, no basedir_in_text refusal). The raw-string test now also asserts basedir_in_text = 2
  implication: the forced include (CMake PCH prefix header) shape shares across folders

- timestamp: 2027-01-01T16:50:00Z
  checked: plan 16-04 gap steps (c) and (d) with the release binary of 8c477ac (profile-16b)
  found: smoke-16 exit 0, tiny verify: pass (folder build 0 of 2 mismatches, 3 hits and 1 path-define miss, before 1 hit); abseil verify: pass (175 checks in the warm build and 175 in the folder build, 0 mismatches, folder 439 of 439 hits, 0 objects differ); SQLite verify: no fill (flag 102 of 102: `-dynamic` is not on the allow list; a separate gap). basedir_in_text is 0 on every slicecache row of the profile-16 and profile-16b smoke and on the three abseil rows (SQLite 0 says nothing: the flag rule refuses first)
  implication: the fix holds on a real project in a second folder and no real include shape fell to basedir_in_text on abseil; the record stays open until clang2rust and SQLite pass too (16-04-SUMMARY.md, 16-04b)

- timestamp: 2027-01-01T22:10:00Z
  checked: "plan 16-04 gap steps (c) and (d), round 3 (16-04c): release build of fc89176 (fork 4a62b365) in profile-16c, smoke-16, c-verify of SQLite, abseil and clang2rust (C2R_TESTS=OFF), rows -16c"
  found: "smoke-16 exit 0, tiny verify: pass. SQLite: fill 94 direct entries, direct_not_allowed {}; verify warm 94 checks, verify folder 94 checks, 0 mismatches, 0 failed; folder 102 of 102 hits, 0 objects differ; verify: pass. abseil: 175 entries, 175 + 175 checks, 0 mismatches; folder 439 of 439 hits; verify: pass. clang2rust: 111 entries (243 time_macro refusals, 23 entries over the 16 MiB limit not written), 111 + 107 checks, 0 mismatches, 0 failed; folder 375 of 377 hits (the 2 misses keep the folder by design: a basedir stays in the preprocessed text); verify: pass. The warning lines agree with the rows (0 removed, 0 failed). basedir_in_text is 0 on every row, but only the first refusal of a compile counts, so the 0 holds only for the compiles that reached the entry step (SQLite 94, abseil 175, clang2rust 134: 111 written and 23 too large); on clang2rust, time_macro refuses 243 compiles first, and the folder log shows compiles with a basedir left in the text among them"
  implication: "both fixes hold on all three real projects in the same folder and in a second folder; the default switch (plan 16-05) can start"

## Resolution

root_cause: "The fork digests the include lines of `-dI` (direct mode only) into the result key with the byte offset of each line in the raw preprocessed text (take_include_echoes, e24fba83). The line markers before a line hold the absolute path of the source, so in a copy of the project at a path of another length the offsets move and the result key differs, while the direct key (basedir-free) is the same. Only compiles with at least one include line are hit (a.c has none). The raw line text (a CMake unity source includes by absolute path) and the blanked length of such a line also held the folder."
fix: "Fork 1ebc07e7: each taken line goes into the digest by its line number; a line whose include entered its file (next non-blank, non-flagless marker is the flag-1 marker of the same spelled name) goes in with the basedirs of the key stripped; a not-entered taken line with a basedir counts as a basedir in the text (key keeps the folders, no entry: it can be a raw-string line the object holds); the lines leave the text (only the newline stays). FORMAT_VERSION 6 -> 7 so old entries do not give verify mismatches. Fork 7168fb68: four pre-existing clippy 1.101 lints."
verification: "TDD: crates/slicecache/tests/direct_folder.rs 3 of 3 red before the fix (smoke case: 1 mismatch in the longer folder, 0 in the same-length control; too_new case: miss; unity: miss); raw-string guard red on the intermediate fix (wrong object). After: 5 of 5 green (with the forced-include test); fork lib tests 909 of 909 pass (new: the_taken_lines_do_not_hold_the_folder, a_taken_line_on_another_line_gives_another_digest, a_taken_line_is_entered_only_when_the_marker_of_its_file_follows, only_an_entered_line_loses_its_basedir_in_the_digest); 12 C/C++ test files green; fork clippy --all-targets -D warnings clean; fmt clean. Real projects (16-04c, profile-16c, BIN fc89176): SQLite 94 + 94, abseil 175 + 175, clang2rust 111 + 107 checks in the same folder and in a second folder, 0 mismatches, 0 failed; basedir_in_text 0 on every row (only for the compiles that reached the entry step: the first refusal counts)."
oracle_type: specified (cache hit count, verify mismatch count, object equal to a plain compile)
files_changed: [third_party/sccache/src/cache/multilevel.rs, third_party/sccache/src/cache/readonly.rs, third_party/sccache/src/util.rs, third_party/sccache/src/compiler/c.rs, third_party/sccache/src/compiler/search_list.rs, third_party/sccache/src/compiler/preprocessor_cache.rs, crates/slicecache/tests/direct_folder.rs]
stays_per_folder: "by design (not widened, a raw string could forge them): the same absolute in-tree include a second time (a guard skips it, -dI still echoes it, no entry marker follows), and an absolute in-tree include from a system header (its line-only marker carries flags 3 4). Both give basedir_in_text: key per folder, no entry. Not run: GCC -dI output shape (macOS Apple clang only)."
hits_lost_across_folders: "yes, real. Entry present and verify off: no loss (folder two takes the result key from the entry). No usable entry (refused after the preprocessor: too_new, probe, include_not_modelled; dropped; evicted; not yet written): the preprocessed key was per folder, so a miss that direct mode off does not have. Verify on: every found entry was a mismatch, removed, and a recompile (smoke: 3 misses instead of 1)."
