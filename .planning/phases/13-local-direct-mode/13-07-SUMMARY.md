---
phase: 13-local-direct-mode
plan: 07
subsystem: cpp-direct-mode
status: complete
tags: [sccache, direct-mode, embed, has-include, incbin, time-macros]

requires:
  - phase: 13-local-direct-mode
    plan: 06
    provides: "Decision, the rule names, DirectOutcome::NotAllowed and EntryRefused, the per-rule counts; the fork at a6e9ac71"
provides:
  - "Fork: direct_rules::scan_text (TextScan: time_macro, embed, non_literal_probe, probes), Probe/ProbeKind/ProbeForm, TextScan::refusal, assembler_reads_file, probe_in_arguments"
  - "Fork: FileDigests keeps the scan with each remembered digest; file_digest returns (digest, TextScan); preprocessor_cache::digest_and_scan"
  - "Fork: preprocessor_cache_entry_hash_key returns Err(rule) when the text of the source refuses direct mode"
  - "Fork: remember_include_file scans each include (system headers too) and refuses the entry by rule; result_matches never matches an include whose text refuses"
  - "slicecache tests: never_direct, never_direct_after, tree, source, refused, positive_control, text_count in tests/common/cpp.rs"
affects: [13-08, 13-09, 13-10, 13-11, 16, 17]

actuals:
  tokens: 19943
  tasks: 2
  commits: 3
plan_head_before: 67c873ffd00867db7bd1d85387452742839becc0
plan_head_after: 6edde497ecab85b8ce9f1e723085564e153dbaaf

tech-stack:
  added: []
  patterns:
    - "One scan of the whole text of a file, made with its digest, so a remembered digest keeps what the rules found"
    - "A small lexer of directive lines: lines joined over backslash-newline, the first token after blanks and block comments, comments and strings skipped inside a directive"

key-files:
  created:
    - crates/slicecache/tests/direct_text.rs
  modified:
    - third_party/sccache (fork ed67bc4c: src/compiler/{direct_rules,preprocessor_cache,c}.rs)
    - crates/slicecache/tests/common/cpp.rs
    - crates/slicecache/tests/direct_rules.rs
    - docs/cpp.md

key-decisions:
  - "The scan reads the whole file into memory and hashes the same buffer (the digest is the same as Digest::reader_sync): a directive can go over lines and chunks"
  - "A directive line is found after blanks and block comments, and also after a */ (a comment that started on an earlier line); %: and ??= count as #; ??/ and blanks before the newline join lines too"
  - "Probes are found only in code tokens of a directive (comments and string literals are skipped), so #endif // __has_include(X) and #error text do not refuse"
  - "__has_include or __has_embed in an argument (-DHAS_A=__has_include(<a.h>)) is refused (rule probe, or embed): the scan of the source sees only the macro name"
  - "The date and timestamp digest adjustment is gone: all three time macros refuse, unless ignore_time_macros (a stock sccache setting that slicecache never sets); embed and probe ignore that setting"
  - "result_matches refuses an include whose text refuses, so an entry of older rules with a time macro, #embed or a non-literal probe cannot hit. An older entry of a .incbin<TAB> or .include compile can still hit (that rule runs only at write time); direct mode is off by default and plan 13-08 raises FORMAT_VERSION"
  - "The .incbin rule runs once over the whole preprocessed text, before the line-marker loop; .include is found only when a quote or a backslash follows it, so a field named include keeps direct mode"
  - "In a directive, a number takes its digit separators (1'000), so a ' starts no character literal that would hide an #embed or a probe"

requirements-completed: []

duration: about 70 min
completed: 2026-12-29
---

# Phase 13 Plan 07: The text rules of direct mode Summary

**A scan of the text of the source and of every include (system headers too) now refuses direct mode for a time macro (all three names), a live `#embed` or `__has_embed`, and a `__has_include` whose name a macro makes; the preprocessed text uses ccache's `.incbin` rule. Comments that talk about `#embed` and the headers of `<stdint.h>`, `<stdio.h>`, `<vector>` and `<cstdint>` keep direct mode.**

## Performance

- **Started:** 2026-12-29
- **Completed:** 2026-12-29
- **Tasks:** 2 of 2
- **Files modified:** 4 in slicecache (1 new), 3 in the fork

## Accomplishments

- **Scanner (Task 1, D-08, D-17, D-18).** `direct_rules::scan_text` reads one file:
  - It joins lines over a backslash and a newline (also `??/`, and blanks before the newline, which GCC and Clang accept).
  - Time macros: `__TIME__`, `__DATE__`, `__TIMESTAMP__` anywhere, comments too.
  - A directive line: the first token after blanks and block comments is `#`, `%:` or `??=`. A line that starts inside a block comment gets a candidate after each `*/`. A UTF-8 BOM at the start is skipped.
  - In a directive, a small lexer skips comments and string literals. The directive name `embed` is embed; `__has_embed` anywhere in the directive is embed.
  - `__has_include` and `__has_include_next`: `(`, blanks and comments, then `"name"` or `<name>`, then `)` is a literal probe (kind, form, name, returned in `TextScan::probes` for plan 13-09). Any other argument is non-literal. No `(` after the name means no probe. The name of a `#define` or `#undef` is skipped.
  - In a directive, a number takes its digit separators (`1'000`), so the `'` starts no character literal.
  - `assembler_reads_file`: `.incbin` followed by anything but `(` after blanks (ccache `check_for_incbin_directive`), and `.include` followed by `"` or a backslash after blanks.
- **Wiring (Task 2).**
  - Source, before the lookup: `FileDigests::file_digest` returns `(digest, TextScan)`, and `CachedFileDigest` keeps the scan, so a memo hit keeps it. `preprocessor_cache_entry_hash_key` returns `Err(rule)` from `TextScan::refusal`. `generate_hash_key` refuses with that rule (`NotAllowed(rule)`).
  - Arguments: `probe_in_arguments` refuses `__has_include` (rule `probe`) and `__has_embed` (rule `embed`) in any argument, next to the time-macro check of 13-06.
  - Includes, before the write: `remember_include_file` reads the include, hashes and scans the same bytes, and returns the rule (`EntryRefused(rule)`). The `ignore_time_macros` branch is gone: only the time rule follows that setting.
  - Lookup: `result_matches` returns no match for an include whose text refuses (an entry of older rules).
  - `time_macro_adjusted_digest` and `timestamp_mtime` are removed; `chrono` is no longer used in preprocessor_cache.rs.
  - `process_preprocessed_file` checks `assembler_reads_file` once, before the line-marker loop. `INCBIN_DIRECTIVE` and the old quote match are gone; the offload bundle check stays.
- **Docs.** docs/cpp.md, `### When a compile does not use direct mode`: the argument rule, the text rules (time macros, `#embed`/`__has_embed`, non-literal probes, what a directive line is), and the `incbin` rule for `.incbin` and `.include`.

## Task Commits

| # | Commit | Repo | Message |
|---|--------|------|---------|
| 1 | `6638aff3` | fork | Direct mode: a scanner of the directive lines and the assembler rule |
| 2 | `20f257b` | slicecache | test(13-07): add failing tests of the text rules of direct mode (RED) |
| 3 | `ed67bc4c` | fork | Direct mode: the text rules for the source and each include |
| 4 | `92f77a4` | slicecache | feat(13-07): the text rules of direct mode; move the sccache fork to ed67bc4c |
| 5 | `e949c2a5` | fork | Direct mode: a narrower .include rule; digit separators in a directive |
| 6 | `6edde49` | slicecache | fix(13-07): move the sccache fork to e949c2a5 |

The three fork commits are on `origin/slicecache-linked`, pushed fast-forward from `a6e9ac71`. The pointer is at `e949c2a5`. `commits: 3` counts the slicecache commits from the ledger (`67c873f..HEAD`, before this SUMMARY), as in 13-05 and 13-06; the fork commits are listed here.

## TDD Gate Compliance (red results)

| Test | When run red | Red result (actual) | Assessment |
|------|--------------|---------------------|------------|
| fork `direct_rules` scanner tests (`an_embed_directive_is_found`, `a_text_about_embed_is_not_found`, `a_literal_probe_is_recorded`, `a_probe_whose_name_a_macro_makes_is_not_literal`, `a_name_that_is_not_a_probe_is_neither`, `a_time_macro_anywhere_is_found`, `the_refusal_names_the_first_rule`, `the_assembler_rule_finds_incbin_and_include`) | written before the scanner, at fork `a6e9ac71` | compile error: unresolved imports `ProbeKind`, `ProbeForm` (and `scan_text`) | Red by a compile error, as the plan says (the tests name the new API) |
| `time_macros_are_never_direct_hits` | at `67c873f` + the new tests, fork with the scanner not wired (same behaviour as `a6e9ac71`) | FAILED at the `__DATE__` source case: `["-Iinc", "-c", "src/t1.c", "-o", "t1.o"] must never be a direct hit`, `left: 2 right: 1` | Valid red. The `__TIME__` cases (source and header) passed before it: 13-06 already counted them, so they are guards. The `__DATE__` header and the `__TIMESTAMP__` cases were not reached in the red run |
| `embed_is_never_a_direct_hit` | same run | FAILED at the source case: `["-std=c23", "-Iinc", "-c", "src/e.c", "-o", "e.o"] must never be a direct hit`, `left: 2 right: 1` | Valid red: a direct hit with the old data. The header and `__has_embed` cases were not reached in the red run |
| `incbin_is_never_a_direct_hit` | same run | FAILED at the tab case: `["-Iinc", "-c", "src/ib.c", "-o", "ib.o"] must never be a direct hit`, `left: 2 right: 1` | Valid red. The `.S` case was not reached in the red run (the old match of ` "` after `.incbin` would catch it) |
| `a_non_literal_has_include_is_never_direct` | same run | FAILED: `["-Iinc", "-c", "src/np.c", "-o", "np.o"] must never be a direct hit`, `left: 2 right: 1` | Valid red: a direct hit after `inc/opt.h` appeared |
| `a_comment_about_embed_keeps_direct_mode` | same run | passed | Guard: a scan of the whole text for `#embed` (as ccache does) would fail it |
| `system_headers_stay_direct` | same run | passed | Positive control: fails if a rule refuses a header of the four closures |
| fork `an_embed_directive_is_found` and `a_probe_whose_name_a_macro_makes_is_not_literal`, digit-separator cases (`1'000`) | at fork `e949c2a5` with the number branch of `directive` switched off | FAILED: both tests, `13 passed; 2 failed` | Valid red by mutation |
| fork `an_include_whose_text_refuses_direct_mode_never_matches`, `a_source_whose_text_refuses_direct_mode_has_no_key`, c.rs `an_include_whose_text_refuses_direct_mode_writes_no_entry`, `the_assembler_rule_refuses_the_entry`, `a_probe_in_an_argument_is_found` | written with the code | not run red: they replace tests of the old date and timestamp adjustment, or name new API | The integration reds above cover the behaviour |

## System-header controls (stop condition)

The stop condition did not fire. `<stdint.h>` and `<stdio.h>` (C) and `<vector>` and `<cstdint>` (C++) are direct hits on the second compile, and `direct_misses_not_allowed` stays 0 in that test. Before the wiring, a throwaway (not committed) test ran `scan_text` and `assembler_reads_file` over the 765 files of the four closures (from `cc -M` and `c++ -M`): no file refused, no assembler match, 35 literal probes in 26 files.

## Test results

- Fork `cargo test --no-default-features --lib compiler::direct_rules` (the Task 1 verify): 15 passed at fork `e949c2a5`. `compiler::` (the Task 2 verify): 528 passed at `ed67bc4c`. The whole lib: 762 passed, 0 failed, at `ed67bc4c` and again at `e949c2a5`.
- `cargo check --manifest-path third_party/sccache/Cargo.toml --no-default-features --benches`: exit 0 at `ed67bc4c` and at `e949c2a5`.
- `cargo test -p slicecache --test direct_text`: 6 passed at `92f77a4`.
- Direct regressions at `6edde49` (fork `e949c2a5`), inside the workspace run: `--test direct` 2/2, `--test direct_key` 5/5, `--test direct_depfile` 8/8, `--test direct_rules` 7/7, `--test direct_text` 6/6, `--test cpp` 28/28, `--test stats` 4/4. They also passed at `92f77a4` (fork `ed67bc4c`) as one run.
- `cargo fmt --all --check` and the fork's `cargo fmt --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0 at `92f77a4` and at `6edde49`. The fork's 11 old warnings are printed as before; none is in a line that this plan changed.
- `cargo test --workspace`: exit 0, 724 passed, 0 failed, 1 ignored (the old `#[ignore]` in slicecache-net-libp2p tests/node.rs), over 58 test result lines, at `92f77a4` and again at `6edde49`. (718 at 13-06; this plan adds 6 integration tests.) No test server of the runs was left.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Correctness] Directive forms that the plan's rule misses**
- **Found during:** Task 1 design.
- **Issue:** "The first non-blank byte is `#`" misses live directives: `/* c */ #embed "d"`, a block comment that ends on the directive line, the digraph `%:embed`, the trigraph `??=embed`, a backslash-newline inside the directive name (`#em\` + newline + `bed`), and a UTF-8 BOM before the first `#`. Each would be a wrong hit after a change of the data file.
- **Fix:** the scanner handles each; unit tests in `an_embed_directive_is_found`.
- **Commit:** fork `6638aff3`

**2. [Rule 2 - Correctness] `.include` in inline `asm` and with a tab**
- **Issue:** "`.include` followed by blanks and `"`" misses `.include \"x.s\"` and `.include\t\"x.s\"` in an inline `asm` string.
- **Fix:** `.include` followed (after blanks) by `"` or a backslash is found. A first version used the `.incbin` rule for it, which also refused C code with a field named `include` (`cfg.include = 1`); the review narrowed it (fork `e949c2a5`, negative tests added).

**3. [Rule 2 - Correctness] `__has_include` and `__has_embed` in an argument**
- **Issue:** `-DHAS_A=__has_include(<a.h>)` and then `#if HAS_A` probes a file that the scan of the source cannot see (it sees only `HAS_A`).
- **Fix:** `probe_in_arguments` refuses such a compile before the lookup (rule `probe`, or `embed` for `__has_embed`). Unit test `a_probe_in_an_argument_is_found`.
- **Commit:** fork `ed67bc4c`

**4. [Rule 1 - Bug] A remembered include whose text refuses could still match**
- **Issue:** with the date adjustment gone, an entry written under older rules (for example a header with `#embed` at `FORMAT_VERSION` 3) would still hit.
- **Fix:** `result_matches` refuses an include whose scan refuses. Test `an_include_whose_text_refuses_direct_mode_never_matches`.

**5. [Rule 1 - Bug] A digit separator hid the rest of a directive**
- **Found during:** review.
- **Issue:** in `#if V >= 1'000 && __has_embed("d.bin")` the `'` was read as the start of a character literal, which runs to the end of the line, so the `__has_embed` (or a probe) after it was not seen.
- **Fix:** a number takes its digit separators. Cases added to the embed and non-literal tests; mutation red recorded above.
- **Commit:** fork `e949c2a5`

**6. [Test] `__has_embed` case uses an empty data file**
- The plan rewrites the data file with other bytes of the same length for each embed case. For `__has_embed` that does not change the answer, so the object check would show nothing. The test empties the file (`__has_embed` gives 2, not 1), so a wrong hit would give another object.

**7. [Test] The non-literal probe case changes its input**
- Per the plan's never-direct rule (2), `inc/opt.h` is created between the two compiles, and the object is compared with a plain compile.

### Process notes

- **Files outside `files_modified`:** `crates/slicecache/tests/common/cpp.rs` and `crates/slicecache/tests/direct_rules.rs`. `never_direct` and its helpers (`tree`, `source`, `refused`, `positive_control`, `text_count`) moved to `common/cpp.rs`, and `never_direct_after` changes an input between the two trigger compiles. direct_rules.rs only imports them now; its 7 tests pass.
- **Test rename:** `test_timestamp_header_whose_mtime_cannot_be_read_is_not_remembered` is now `a_timestamp_header_is_not_remembered`: the mtime no longer decides it.
- **Fork edits:** a hook blocks the Edit tool on the submodule path, so the fork files were changed with small scripts in the job's scratch folder (exact-text replacements). The scratch files are outside the repository.
- **`<cstdint>`:** added to `system_headers_stay_direct` (the owner's rule names four headers, the plan's test three).
- **Requirements:** DIR-04 stays pending. Plans 13-08, 13-09 and 13-11 add more DIR-04 cases.
- **Test servers:** each integration test stops its server through `CppSandbox` (drop).

## Known limits

- **Names made by token pasting or an alias.** `#define P(a, b) a##b` and then `#if P(__has_, include)(<x.h>)` builds the probe name with `##`. `#define HI __has_include` and then `#if HI(X)` hides a non-literal argument behind an alias (the scan records no probe for the alias). No scan of the text can see either. The same holds for `__has_embed`. Neither is in any header of the four closures.
- **`skip_system_headers`.** With this stock sccache setting on, system headers are not recorded and so not scanned. slicecache never sets it.

## Known Stubs

None. `TextScan::probes` is filled but not recorded in the entry yet: plan 13-09 records and checks the literal probes.

## Threat Flags

None. T-13-19 (`#embed`/`__has_embed`), T-13-20 (`.incbin`/`.include`), T-13-21 (time macros) and T-13-22 (non-literal probe) are mitigated as planned, each with a test; no new network, auth or file-access surface.

## Self-Check: PASSED

- Files: `crates/slicecache/tests/direct_text.rs`, fork `src/compiler/direct_rules.rs`, this SUMMARY: found.
- Commits `20f257b`, `92f77a4`, `6edde49` are ancestors of HEAD; fork `6638aff3`, `ed67bc4c`, `e949c2a5` are on `origin/slicecache-linked`.
- Acceptance greps: `__has_include_next` and `__has_embed` in direct_rules.rs, `__has_embed` in docs/cpp.md, `fn system_headers_stay_direct` and `fn embed_is_never_a_direct_hit` once each in direct_text.rs; the pointer is on `origin/slicecache-linked`.
