---
status: resolved
trigger: "Phase 16 gap 2: every SQLite compile (Apple clang, macOS) passes `-dynamic`, which is not on the direct-mode allow list, so direct mode is refused for all 102 compiles (verify: no fill). Also abseil: 262 of 439 compiles refused by a `__has_include` probe; measure the reach and fix only if ccache/sccache do it safely."
created: 2027-01-01T17:00:00Z
updated: 2027-01-01T22:20:00Z
---

## Current Focus

reasoning_checkpoint:
  hypothesis: "Direct mode refuses every SQLite compile only because `-dynamic` is not on the allow list (fork direct_rules.rs ARGUMENTS, 034c51d4); the flag does not change what the preprocessor reads or writes, and it is in the direct key"
  confirming_evidence:
    - "server log: `Cannot use preprocessor cache because of \"-dynamic\"`; 102 of 102 refusals are `flag`"
    - "Apple clang 21: same -dM macros, same -E bytes, same cc1 arguments (-### of -c and of -E -dI), same object, with and without -dynamic"
    - "-dynamic is an UnknownFlag in common_args, and common_args go into the direct key (c.rs 450-453)"
    - "upstream sccache (refuses only -Xpreprocessor and -Wp) and ccache 4.14 (not in compopt, a hashed common argument) both keep direct mode with -dynamic"
  falsification_test: "the red test with -dynamic still has refusal `flag` after the allow-list line, or it gets a direct hit for the same line without -dynamic, or verify reports a mismatch"
  fix_rationale: "adding (\"-dynamic\", Allow) removes the only refusal; it cannot give a wrong object because the flag is in the key and has no effect on preprocessing"
  blind_spots: "GCC not run here (none installed). On non-Darwin GCC, -dynamic is read as -d with the letters ynamic: the preprocessor acts only on the letters D I M N U, so no preprocessing change, but cc1 may write RTL dump files (letter a) that any cache hit skips; that is the same for the preprocessor-mode hits that exist today. Whether SQLite fills with no other refusal is not shown by the 16b rows (they keep only the first refusal)"
  candidate_causes:
    - "config (code): the allow list lacks -dynamic (confirmed)"
    - "data: a text rule (time macro, probe, embed) in the SQLite sources hidden behind the flag refusal (checked by grep: none in src, ext and the build folder; a replay through the fixed binary is the stronger test)"
    - "environment: the Apple SDK headers refuse (include_not_modelled, as the one framework header in abseil)"
  and_gate: "yes, possible: the flag refusal can hide a second refusal of the same compiles (only the first rule counts). The fix removes the first; a replay of the SQLite lines shows whether a second one exists"

hypothesis: "confirmed and fixed for A (see reasoning_checkpoint and Resolution); B: the probe refusal stays"
test: "done: the two new tests red then green, the SQLite replay (94 entries, 94 hits, 0 refusals; verify mode: 94 + 94 checks in two folders, 0 mismatches), fork lib tests, the 12 C/C++ test files, clippy and fmt"
expecting: "c-verify of SQLite with a new release binary (profile-16c): up to 94 direct entries (too_new can take some in a cold build) and verify: pass"
next_action: none: resolved. SQLite fills 94 direct entries and says verify: pass in profile-16c; abseil and clang2rust pass too (16-04-SUMMARY.md, 16-04c)
bug_class: Bohrbug (deterministic: the flag text alone decides)

## Symptoms

expected: "SQLite compiles in direct mode write direct entries; the verify builds check them (verify: pass)"
actual: "fill: direct_puts 0, direct_not_allowed {\"flag\": 102}; verify: no fill. abseil: direct_not_allowed {\"flag\": 1, \"include_not_modelled\": 1, \"probe\": 262}"
errors: "server log: `generate_hash_key: Cannot use preprocessor cache because of \"-dynamic\"` (SQLite); `Header file .../googletest/include/gtest/internal/gtest-port.h refuses direct mode: probe` 262 times (abseil); `Cannot use preprocessor cache because of \"-Xarch_x86_64\"` 1 time (abseil)"
reproduction: "PROJECT=sqlite scripts/measure/profile.sh c-verify with BIN 8c477ac (profile-16b)"
started: "first direct-mode build of SQLite (16-04b); the allow list (fork 034c51d4) was made from a compile_commands.json of another SQLite build that had no -dynamic"

## Eliminated

## Evidence

- timestamp: 2027-01-01T16:58:00Z
  checked: "the SQLite compile lines of profile-16b/c-sqlite/logs/cold.log"
  found: "flags over 103 compiles: -dynamic 103, -O2 103, -g 103, -c 102, -D 637, -I 626, -o 1. Only -dynamic is not on the allow list"
  implication: "allowing -dynamic is enough for SQLite"

- timestamp: 2027-01-01T16:58:30Z
  checked: "Apple clang 21.0.0: -dM -E (C and C++), -E output, -### of -c and of -E -dI, and the object of -c -O2, each with and without -dynamic"
  found: "same macros (the default already defines __DYNAMIC__; only -static changes them), same -E bytes, same cc1 arguments (the driver passes no form of -dynamic to cc1), same object bytes; no unused-argument warning"
  implication: "-dynamic does not change which files the preprocessor reads or what it writes"

- timestamp: 2027-01-01T16:59:00Z
  checked: "fork gcc.rs parse_arguments and c.rs generate_hash_key"
  found: "-dynamic is an UnknownFlag; it goes to common_args, and common_args are in preprocessor_and_arch_args, which the direct key hashes (c.rs 450-453, 583)"
  implication: "a compile with -dynamic and one without have different direct keys: no cross-hit even if the flag mattered"

- timestamp: 2027-01-01T16:59:10Z
  checked: "upstream sccache (mozilla/sccache HEAD 3733a9a, 2027-01-01) and the fork before the allow list (034c51d4^)"
  found: "direct mode is refused only for -Xpreprocessor and -Wp (gcc.rs PreprocessorArgument); every other flag, -dynamic too, keeps it"
  implication: "sccache allows -dynamic"

- timestamp: 2027-01-01T16:59:20Z
  checked: "ccache HEAD f6947b0 (2026-12-25): compopt.cpp, argprocessing.cpp, manual 'The direct mode'"
  found: "-dynamic is not in the option table, so it is a common (hashed) argument; direct mode is off only for -Wp,... (most), -Xpreprocessor (most), too new include, __TIME__. -Xarch_<arch> takes the next argument and keeps direct mode"
  implication: "ccache allows -dynamic (and -Xarch_) in direct mode"

- timestamp: 2027-01-01T16:59:30Z
  checked: "abseil folder-server.log of profile-16b"
  found: "262 lines `Header file .../googletest/include/gtest/internal/gtest-port.h refuses direct mode: probe`; no other probe reason. gtest-port.h line 265: `#define GTEST_INTERNAL_HAS_INCLUDE __has_include` (an alias), used as GTEST_INTERNAL_HAS_INCLUDE(<version>) (line 277) and GTEST_INTERNAL_HAS_INCLUDE(<span>) (line 2388) on #if lines"
  implication: "all 262 abseil probe refusals are the googletest alias; the probes themselves are literal angle names"

- timestamp: 2027-01-01T16:59:40Z
  checked: "ccache src/ and doc/ and upstream sccache src/ for has_include"
  found: "no match outside third-party code in either tool. ccache's manual names the gap: 'header files that were not used, but would have been used if they existed, are not [recorded]'"
  implication: "neither tool refuses nor records a probe: both give a stale direct hit when a probed header appears. There is no field-tested safe rule to copy for the alias"

- timestamp: 2027-01-01T17:06:30Z
  checked: "ccache 4.14.3 with a private CCACHE_DIR and an empty config: src/f.c has `#if __has_include(<opt.h>)` / `#include <opt.h>` / `#else #define OPT 1`, and includes inc/base.h; compile twice with -Iinc, then write inc/opt.h (`#define OPT 7`, mtime a day back, so not too new) and compile again"
  found: "direct_cache_hit 2, cache_miss 1: the third compile is a direct hit. Its object returns 0xb (OPT 1, the old answer of the probe); a plain compile returns 0x11 (OPT 7)"
  implication: "ccache allows the probe and does not record it: a stale object when the probed header appears. This is not a safe rule to copy; the fork's refusal of the alias stays"

- timestamp: 2027-01-01T17:13:00Z
  checked: "new tests the_dynamic_flag_of_sqlite_stays_direct and a_dynamic_compile_passes_verify (crates/slicecache/tests/direct_rules.rs), fork 1ebc07e7, before any fix"
  found: "both red at the same assertion: direct_not_allowed {\"flag\": 1}, direct_puts 0, direct_misses_not_allowed 1 (the SQLite-shaped line: -dynamic -O2 -g -DNDEBUG -I. -I<abs inc> -c src/d.c, no -o)"
  implication: "the tests reproduce the SQLite refusal"

- timestamp: 2027-01-01T17:15:00Z
  checked: "the fork with (\"-dynamic\", Allow) in ARGUMENTS: the two new tests"
  found: "both green: a direct entry, a direct hit on the second compile, the object of a plain compile, no direct hit for the same line without -dynamic (a new no-entry miss), direct_misses_not_allowed 0; verify: 2 checks, 0 mismatches, 0 failed"
  implication: "the allow-list line is the whole fix for the SQLite flag shape"

- timestamp: 2027-01-01T17:23:00Z
  checked: "a throwaway replay (not committed) of the 102 SQLite compile lines of profile-16b/c-sqlite/logs/cold.log, paths moved to a private copy of the tree (/tmp/gap2-sqlite, .git left out, an empty .git made), through the test-built binary with direct mode on; then the same 102 lines again"
  found: "fill: direct_not_allowed {} (no refusal of any rule), direct_puts 94, direct_misses_no_entry 102. Warm: 94 direct hits, 0 changed misses; 8 no-entry misses: opcodes.c, carray.c, fts3_unicode2.c, fts5.c, icu.c, rtree.c, sqlite3session.c, stmt.c. With their real flags (for example -DSQLITE_CORE without SQLITE_ENABLE_RTREE), the preprocessed text of each of the 8 has line markers of its own file only: no include"
  implication: "no second rule hides behind the flag refusal. The 8 have no entry by design (no include to record; upstream sccache also writes no entry when include_files is empty, c.rs 726). The c-verify of SQLite can expect up to 94 direct entries to check: the replay used old mtimes, and in a real cold build the generated headers (sqlite3.h, parse.h, opcodes.h) are seconds old, so `too_new` can refuse some entries of the fill"

- timestamp: 2027-01-01T17:38:00Z
  checked: "the gates on fork 4a62b365 (the allow-list line) and the two new tests"
  found: "fork lib tests: 833 of 833 pass with --no-default-features and 909 of 909 with the default features; fork clippy --all-targets -D warnings (default features): clean (with --no-default-features it fails on 8 old lints in cache.rs, storage.rs, rust.rs, compiler.rs, server.rs, none in direct_rules.rs: not from this change); slicecache clippy --workspace --all-targets --locked -D warnings: clean; the 12 C/C++ test files (cpp, cpp_faults, direct, direct_change, direct_depfile, direct_folder, direct_key, direct_probe, direct_rules, direct_shadow, direct_text, direct_verify), --test-threads=4 at load 250 to 330: 120 of 120 pass; cargo fmt --check of both: clean"
  implication: "no regression in the direct-mode tests"

- timestamp: 2027-01-01T17:50:00Z
  checked: "the replay in verify mode (throwaway, not committed), in two folders: fill and warm in folder one, then the same lines in a second copy of the tree at a path of another length; first with paths spelled /tmp/..., then with the real paths /private/tmp/..."
  found: "/private/tmp paths: fill 94 entries; warm folder one 94 checks, 0 mismatches, 0 failed; folder two 94 more checks (188), 0 mismatches, 0 failed, no new entry. /tmp paths (a symlink to /private/tmp on macOS): 0 mismatches too, but in folder two only 12 entries matched and 82 were found and missed (the lookup fails without a log line: an include size, an include digest or the shadow check), and new entries were written; one file (alter.c) showed the same with /tmp and a check with /private/tmp"
  implication: "verify-warm and verify-folder of SQLite can pass with this fix. Side finding, not of this gap: a project reached through a symlinked path (cwd resolved, arguments through the link) keeps right results but loses the direct entries of another folder; the measure harness uses $HOME paths with no link, so it does not show there"

- timestamp: 2027-01-01T22:10:00Z
  checked: "plan 16-04 gap steps (c) and (d), round 3 (16-04c): release build of fc89176 (fork 4a62b365) in profile-16c, smoke-16, c-verify of SQLite, abseil and clang2rust (C2R_TESTS=OFF), rows -16c"
  found: "smoke-16 exit 0, tiny verify: pass. SQLite: fill 94 direct entries, direct_not_allowed {}; verify warm 94 checks, verify folder 94 checks, 0 mismatches, 0 failed; folder 102 of 102 hits, 0 objects differ; verify: pass. abseil: 175 entries, 175 + 175 checks, 0 mismatches; folder 439 of 439 hits; verify: pass. clang2rust: 111 entries (243 time_macro refusals, 23 entries over the 16 MiB limit not written), 111 + 107 checks, 0 mismatches, 0 failed; folder 375 of 377 hits (the 2 misses keep the folder by design: a basedir stays in the preprocessed text); verify: pass. The warning lines agree with the rows (0 removed, 0 failed). basedir_in_text is 0 on every row, but only the first refusal of a compile counts, so the 0 holds only for the compiles that reached the entry step (SQLite 94, abseil 175, clang2rust 134: 111 written and 23 too large); on clang2rust, time_macro refuses 243 compiles first, and the folder log shows compiles with a basedir left in the text among them"
  implication: "both fixes hold on all three real projects in the same folder and in a second folder; the default switch (plan 16-05) can start"

## Resolution

root_cause: "A: the direct-mode allow list of the fork (direct_rules.rs ARGUMENTS, 034c51d4) did not have `-dynamic`, a link flag of the Darwin driver that the SQLite makefile on macOS puts in each compile. Clang passes no form of it to cc1, so it changes neither the files that the preprocessor reads nor its text, and it is in the direct key (common_args). The Phase 13 research took the SQLite flags from another build (compile_commands.json without -dynamic). B: not a fault: the 262 abseil refusals are the googletest alias `#define GTEST_INTERNAL_HAS_INCLUDE __has_include` (gtest-port.h:265), which the scan cannot follow; ccache and upstream sccache do not refuse it, but they do not record the probe either (stale object when a probed header appears), so there is no safe field-tested rule to copy"
fix: "Fork: (\"-dynamic\", Allow) in ARGUMENTS (exact match, so -dM, -dI and -dynamiclib stay refused), with unit-test lines. slicecache: two tests in crates/slicecache/tests/direct_rules.rs. FORMAT_VERSION unchanged (entry content is the same). B: no change; the probe refusal stays"
verification: "TDD: the_dynamic_flag_of_sqlite_stays_direct and a_dynamic_compile_passes_verify red before the fix (direct_not_allowed {flag: 1}), green after (entry, hit, plain object, no hit without -dynamic; verify 2 checks, 0 mismatches). Replay of the 102 SQLite lines: 0 refusals, 94 direct entries, 94 direct hits (the 8 others have no include after preprocessing); in verify mode 94 checks in folder one and 94 in a second folder, 0 mismatches. Gates (fork 4a62b365): fork lib tests 909 of 909 (default features) and 833 of 833 (--no-default-features), fork clippy --all-targets -D warnings clean (default features), slicecache clippy clean, 12 C/C++ test files 120 of 120, fmt clean Release binary (16-04c, profile-16c, BIN fc89176): SQLite fill 94 direct entries and no refusal; verify warm 94 checks and verify folder 94 checks, 0 mismatches; verify: pass. abseil and clang2rust pass too."
oracle_type: specified (direct hit count, refusal count, verify mismatch count, object equal to a plain compile)
files_changed: [third_party/sccache/src/compiler/direct_rules.rs, crates/slicecache/tests/direct_rules.rs]
not_changed: "-Xarch_x86_64 (1 of 439 abseil compiles, randen_hwaes.cc, with -Xarch_arm64 -march=armv8-a+crypto after it): ccache and upstream sccache both keep direct mode with it (ccache: an arch-aware rule, the value is opaque and hashed; sccache: an unknown flag, hashed), and the fork still refuses it. That is a deviation from the field-tested rule, left for the owner to decide: the fork parses the value as a separate, unconditional flag (an -I there would enter the search list model although the compiler uses it only for that arch), so a plain allow is not ccache's rule; a rule that allows only an -m... or -D value would be. The 1 include_not_modelled (a macOS SDK framework header) stays too"
probe_reach: "abseil (profile-16b): 262 of 439 compiles refused by `probe`, all from gtest-port.h (the googletest tests); 175 of 439 (40%) can have a direct hit. Following the alias (record GTEST_INTERNAL_HAS_INCLUDE(<version>) and (<span>) as literal probes) would be a new rule of the fork, not a field-tested one: a decision for the owner"
owner_decisions: "2027-01-01, orchestrator: keep the `-Xarch_x86_64` refusal (1 of 439 abseil compiles; the fork reads the value as a flag for all archs, so a plain allow is unsafe) and keep the `__has_include` refusal (ccache 4.14.3 gave a stale object in that case; to follow the googletest alias is a new rule with no field test)"
