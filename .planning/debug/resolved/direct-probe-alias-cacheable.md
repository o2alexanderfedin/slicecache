---
status: resolved
trigger: "Close the DIR-08 gap of Phase 16: abseil warm, full cache: slicecache 308.78 s CPU vs stock sccache 0.21.0 156.95 s (+96.7%, limit +10%). Build CPU equal (147 s); server CPU 161 s vs 10 s. Stock sccache gets 439 direct hits; slicecache 175: 263 compiles have no entry because the fork refuses the googletest alias `#define GTEST_INTERNAL_HAS_INCLUDE __has_include` (gtest-port.h), 1 refused for -Xarch_x86_64. Step 1: split the server CPU (preprocessor runs, key, store gets, idle). Step 2: make alias probes safe and cacheable (record each probe's search result, redo it on a hit)."
created: 2027-01-02T00:45:00Z
updated: 2027-01-02T15:50:00Z
---

## Current Focus

reasoning_checkpoint:
  hypothesis: "The 262 abseil compiles have no direct entry only because the fork refuses the googletest alias `#define GTEST_INTERNAL_HAS_INCLUDE __has_include` (the alias body has no `(`, so macro_probe sets non_literal_probe and remember_include_file refuses the compile); the probes through the alias are literal angle names (`(<version>)`, `(<span>)`) that the existing D-17 record and recheck can handle once the scan knows the alias"
  confirming_evidence:
    - "fill server log: 262 x `gtest-port.h refuses direct mode: probe`, no other rule for these compiles before it"
    - "the sample: 80% of the server own CPU is the miss path; children 115 s are the preprocessor runs of the 264 compiles with no entry"
    - "cc -E (Apple clang 21): an alias call on a bare #if line is answered like __has_include(<name>) and its name is not macro-expanded; in a #define body it is expanded (the macro-probe rule covers it); CAT(HAS_, INC)(<opt.h>), HAS(OPT_HDR), #define HAS2 HAS, HAS_H(h) HAS(h) and -DHAS3=HAS all answer the probe (so each must refuse)"
    - "red run: the 7 new direct tests fail with no direct entry on the old fork; the 6 never-direct guards pass"
  falsification_test: "after the fix: a probed header that appears or goes still gives a direct hit (stale object); or a never-direct shape gets a direct hit; or verify mode reports a mismatch; or the abseil replay keeps refusing the 262 compiles under another rule"
  fix_rationale: "the alias is read like the probe name compile-wide (pass 2 over every scanned file with the union of the alias names), so every probe evaluation through an alias is recorded with its per-folder answer and rechecked on a hit by stat calls; every other use of an alias keeps the refusal, so nothing that the scan cannot read becomes cacheable"
  blind_spots: "GCC (none here) answers the alias through libcpp the same way by the C rules, not run; skip_system_headers = true leaves system headers unscanned (an alias there is not seen; the same hole exists for plain probes under that sloppiness option); the paste guard for alias names counts identifiers on #if/#define lines of all files, so a large header set could refuse by accident (the replay shows it)"
  candidate_causes:
    - "code: the alias refusal in direct_rules::directive/macro_probe (confirmed)"
    - "config: -Xarch_x86_64 flag refusal (1 compile, kept by owner decision) and the framework header include_not_modelled (1 compile) — not part of the 262"
    - "data: a second rule behind the probe refusal for the 262 (too_new, paste guard, entry size): only the abseil replay with the fixed binary shows it"
  and_gate: "no for the 262 on the code path (one rule per compile), but a second refusal can hide behind the first; the replay counts direct hits, not puts"

hypothesis: "confirmed, with a second cause (the hit path) and a third bug found on the way (a probe in a macro argument, also when a macro opens the call); all fixed (fork 4a0de78b, d16e46e6, 2cada67e, and the follow-up commit for the OPEN shape and `..` spellings)"
test: "the official abseil pair of profile.sh (stock sccache 0.21.0 against slicecache, A/B) with the new pointer"
expecting: "437 direct hits; total CPU about +5 to +6% over stock (limit +10%)"
next_action: "none: DIR-08 met (official pairs, G cpu +7.85%) and the clang2rust verify run with binary 46fd50e says verify: pass (2027-01-02)"
bug_class: Bohrbug (deterministic: the alias text decides the refusal; CPU split is a measurement)

## Symptoms

expected: "abseil warm, full cache: slicecache CPU at most +10% over stock sccache 0.21.0 (DIR-08)"
actual: "slicecache 308.78 s (build 147.41, server 161.37) vs stock 156.95 s (build 146.83, server 10.12); direct hits 175 vs 439"
errors: "fill server log: `Header file .../googletest/include/gtest/internal/gtest-port.h refuses direct mode: probe` 262 times; `Cannot use preprocessor cache because of \"-Xarch_x86_64\"` 1 time; 1 include_not_modelled (framework header)"
reproduction: "scripts/measure/profile.sh warm-abseil, pair 1 (docs/measurements/profile/abseil-warm-16.jsonl)"
started: "Phase 13 direct mode: the probe rule refuses an alias of __has_include"

## Eliminated

## Evidence

- timestamp: 2027-01-02T00:45:00Z
  checked: "knowledge base"
  found: "direct-dynamic-and-probe-reach: B: the 262 abseil refusals are the googletest alias (gtest-port.h:265); ccache 4.14.3 gives a stale object for a probed header that appears later; owner decision then: keep the refusal"
  implication: "the orchestrator now asks for a safe, cacheable alias rule instead of the refusal"

- timestamp: 2027-01-02T00:45:00Z
  checked: "fork src/compiler/direct_rules.rs (scan_text, directive, probe, macro_probe) and c.rs (remember_include_file, shadows_of, record_macro_probes), search_list.rs (record_probe)"
  found: "literal probes on #if/#elif lines are already recorded per folder (D-17, FORMAT_VERSION 5: (folder, spelling, present)) and checked again on a lookup (probes_unchanged). Only the alias form refuses: `#define X __has_include` reaches macro_probe with no `(`, which sets non_literal_probe; remember_include_file then refuses the whole compile (rule probe)"
  implication: "the fix is narrow: know the alias names, and read `X(<name>)` like `__has_include(<name>)`; the search and the recheck exist"

- timestamp: 2027-01-02T01:00:00Z
  checked: "profiled warm build in a private sandbox ($HOME/slicecache-measure/dir08/w, script dir08-scripts/warm.sh): abseil clone at 0421b82, an APFS clone of the profile-16c/c-abseil fill store, googletest of profile-16c read in place (its path is in the keys), binary 1175b8a (profile-16c/target-default), empty config (direct mode default on), 4 jobs, nice 15, no ctest; server own CPU (ps cputime) at start, after the build and after 120 s idle; server total CPU (/usr/bin/time: own + reaped children) at stop; `sample` of the server 30 s from 15 s into the build. Load 130 to 243"
  found: "reproduced: 439 of 439 hits, direct hits 175, no entry 263, not allowed 1 (direct_not_allowed {probe 262, flag 1, include_not_modelled 1}). Wall 96 s; build CPU 147.0 s (user 88.26 + sys 58.72, the same as the pair row). Server total 171.40 s (user 109.54 + sys 61.86); own 0.32 s at start, 56.40 s after the build, 56.51 s after 120 s idle; so children (the 264 preprocessor runs, and the one memoized -E -v search-list run) = 171.40 - 56.51 = 114.89 s (0.435 s per run), own CPU during the build = 56.08 s, idle = 0.11 s per 120 s (about 1 s over a 1,000 s ctest)"
  implication: "H2 (idle during ctest) is eliminated: about 1 s of the 161 s. The gap is in the build: children 115 s plus own 56 s"

- timestamp: 2027-01-02T01:05:00Z
  checked: "the sample (19,252 active samples of the server, wait frames left out), split by the frames on the stack"
  found: "68.2% process_preprocessed_file (remember_include_file: open, read, BLAKE3 digest and scan_text of each include of each missed compile); 12.3% other work of generate_hash_key that runs only after a preprocessor run (holds_basedir over the preprocessed text, the key compute over it, the preprocess call, taken_digest, the drop of the Directives); 14.5% the slicecache store (find and body of the gets); 0.7% direct lookups; 3.9% other"
  implication: "about 80% of the own CPU (about 45 s of 56 s) is the miss path of the 264 compiles with no direct entry, and the rest (store gets about 8 s, other about 3 s) is about the 10.12 s total of stock sccache. So the miss path costs about 115 + 45 = 160 s of the 171 s: H1 confirmed (with the own processing of the preprocessor output, not only the child runs); H3 (key, store, lookups) is small, no second root cause to fix. Expected after a fix that gives the 262 probe compiles a direct entry: 437 direct hits (175 + 262; the flag and the framework header stay), server about 11 to 13 s, total about 159 s against 157 s (about +1.5%)"

- timestamp: 2027-01-02T01:40:00Z
  checked: "alias fix, release build (fork 4a0de78b contents), sandbox w2: pass 1 = fresh clone of the fill store (the 262 have a normal entry, no direct entry), pass 2 and 2b = KEEP_STORE (the measurement)"
  found: "pass 1: hits 614 of 877 store gets, direct_puts 262, direct hits 175, direct_not_allowed {flag 1, include_not_modelled 1}; no probe refusal left. Pass 2: direct hits 437 of 439 (direct misses 2 = the flag and the framework header), 0 puts. Pass 2 server total 35.0 s (user 15.71 + sys 19.30), own 33.26 s after the build; pass 2b (load 138 to 145): server total 34.27 s, own 32.54 s; build CPU 150.0 / 151.6 s"
  implication: "the alias fix gives the expected 437 direct hits. But the server is 34 s, not the 11 to 13 s expected: total about 185 s against 157 s (+18%). The earlier claim 'no second root cause' is wrong: the hit path replaced the miss path as the cost"

- timestamp: 2027-01-02T01:45:00Z
  checked: "sample of the pass-2b server (16,191 active samples)"
  found: "lookup_result_digest 60%: stat 38.8% + lstat 8.7% (the shadow check and the probe recheck stat each absent candidate: for str_cat_test.cc 932 includes, 12 folders, 5,624 absent candidates, 4,442 of them below a first folder such as __algorithm/ that does not exist in the earlier folder; 290 distinct (folder, first part) pairs, 1,200 one-part names); digest memo 7.7% (mutex wait 4.1%: the lock is held while the whole TextScan of each include is cloned, and the clone and its frees); candidate path joins 3.9%. Store gets 19.1% (zstd, pread, BLAKE3); other 14.8% (output writes, opens, renames)"
  implication: "second cause: the hit path stats about 6,600 paths per gtest compile, and copies the scan of each of its 932 includes. A per-lookup memo of the first folder of each spelling cuts about 5,624 stats to about 1,490 (exact: a path below a non-folder is no file); an Arc for the remembered scan removes the copies"

- timestamp: 2027-01-02T01:55:00Z
  checked: "pass 1 server CPU, and a profiled cold pass (fresh store clone, sample 120 s)"
  found: "pass 1 server own CPU 417.5 s (base pass with the old binary: 56.5 s); children 118 s as before. Sample: 84.4% in shadows_of, nearly all in search_list::shadows (record_earlier and Walk::state, normalize_path, Places::folder hashing and canonicalize, candidate_paths joins); read_aliases only about 5% (open, read, rescan)"
  implication: "the cold-path regression is the existing shadow computation, now reached by the 262 gtest compiles: its loop over the include lines of every scanned file redoes the same work for each repeat of a spelling (`<__config>` in each libc++ header), about 28,000 include lines x 12 folders per compile. The work depends only on (spelling, includer folder for a quoted include), so doing each once is exact"

- timestamp: 2027-01-02T02:10:00Z
  checked: "after fork d16e46e6 (first-folder memo per lookup and per write, include-line dedup in shadows, Arc for the remembered scan): cold-direct pass and warm pass in w2"
  found: "writing the 262 entries: server own CPU 154 s (alias-only binary 417 s; old binary that refused them 56.5 s). Warm: 437 direct hits, server total 19.75 s (user 10.44 + sys 9.31), own 18.16 s, build CPU 147.07 s, total 166.8 s = +6.3% over the stock row 156.95 s. Lookup now 39% of the own CPU (lstat of the 932 includes 15.8%, stats of the places 13.1%)"
  implication: "second cause fixed; the lookup cost left is one lstat per include plus about 1,500 stats of places per gtest hit"

- timestamp: 2027-01-02T02:30:00Z
  checked: "the advisor's nested probe: `#define ID(x) x`, `#define version nosuch.h`, `#if ID(__has_include(<version>))` with cc -E (Apple clang 21), plain and through an alias"
  found: "prints `no` in both (the name in a macro argument is expanded to nosuch.h); the same probe on a bare #if line prints `yes`. The scan recorded the probe of `version`. Red: fork unit test a_probe_in_the_arguments_of_a_macro_call_is_a_macro_probe fails; direct_probe a_probe_in_a_macro_argument_with_a_macro_in_its_name_is_never_direct and the alias variant get a wrong direct hit after inc/other.h appears"
  implication: "a third bug (older than the alias work, D-17): a probe in the arguments of a macro call needs the macro-probe rule. FORMAT_VERSION 8, so that entries of 7 with such a probe are misses"

- timestamp: 2027-01-02T02:55:00Z
  checked: "final fork 2cada67e (FORMAT_VERSION 8): fill pass, warm pass, verify in folder 1 and in a second clone (src-second-copy), all in w2"
  found: "fill: direct_puts 436, server own CPU 188.7 s for all 439 entry writes (the version bump makes every direct key new). Warm (load 67 to 85): 437 direct hits, 0 puts, server total 18.67 s (user 9.94 + sys 8.73), own 17.10 s, build CPU 128.05 s (lower load than the other runs: 147 to 151.6 s at load 140 to 500). Verify folder 1: 437 checks, 0 mismatches, 0 failed. Verify folder 2: 433 checks, 0 mismatches, 0 failed, 5 no entry: the 4 extra are gmock-all.cc, gmock_main.cc, gtest-all.cc and gtest_main.cc, whose input is the googletest of profile-16c outside the tree, so their direct key holds the folder (by design, DIR-06 shares compiles inside the tree)"
  implication: "verified in the sandbox: 437 direct hits, 0 mismatches in two folders, server about 19 s against stock's 10 s total"

- timestamp: 2027-01-02T03:10:00Z
  checked: "the advisor's second shape: `#define ID(x) x`, `#define OPEN ID(`, `#define version nosuch.h`, `#if OPEN __has_include(<version>))` with cc -E"
  found: "prints `no`: the macro opens the call, so the name is expanded, and no `(` before the probe shows the call on the line. Red: fork unit test a_probe_on_a_line_that_closes_a_call_of_a_macro_is_not_literal fails; direct_probe a_probe_in_a_call_that_a_macro_opens_is_never_direct gets a wrong direct hit. The 197 probe lines of the SDK, clang, googletest and abseil headers have no `)` that closes no `(` of the line"
  implication: "a probe on an #if line with an unmatched `)` is non-literal (rule probe). Same format 8 (not released). Also: first_part returns None for a spelling with a `..` part (Windows resolves X/../y.h with no folder X), so the first-folder shortcut stays exact there; abseil entries and keys are unchanged by both, so the abseil numbers of 2cada67e stand (not measured again)"

- timestamp: 2027-01-02T07:00:00Z
  checked: "the official runs with binary 46fd50e (fork 9a2f485e) in profile-16d: c-verify of SQLite and abseil, then profile.sh warm-abseil (3 pairs by the rule)"
  found: "SQLite and abseil verify: pass (abseil fill 436 direct puts, refused only flag 1 and include_not_modelled 1; 437 checks warm, 433 in the second folder, 0 mismatches). DIR-08 pairs: G cpu +6.29% (ab), +8.53% (ba), +7.85% (ab); combined +7.85% (median of 3), verdict DIR-08 met; 437 direct hits per slicecache arm; server CPU 18.89 to 19.45 s against 9.26 to 9.98 s for stock"
  implication: "the fix holds in the official A/B pairs. Still open: the clang2rust verify run with this binary (after 06:00 on 2027-01-02); the record stays in debug/ until it passes"

- timestamp: 2027-01-02T15:41:05Z
  checked: "clang2rust c-verify (C2R_TESTS=OFF, label c1) with binary 46fd50e in profile-16d, 06:07 to 07:41 local time"
  found: "verify: pass. Fill: 377 compiles, direct_puts 111, direct_dropped 23, direct_not_allowed {time_macro: 243} (the same counts as with binary fc89176 in 16-04c). Verify warm: 111 checks, verify folder: 107 checks; 0 mismatches, 0 failed checks, 0 failed removes. Server logs: 111 and 107 verify lines, all 'is right'; 0 removed, 0 failed"
  implication: "the alias and macro-call rules do not make a clang2rust compile cacheable that verify finds wrong; the record is resolved"

## Resolution

resolution: "Resolved 2027-01-02: DIR-08 met (G cpu +7.85%, median of 3 pairs), and the verify runs of SQLite, abseil and clang2rust with binary 46fd50e all say verify: pass (0 mismatches, 0 failed checks, 0 failed removes)."
root_cause: "1) The fork refused every compile that reads googletest's gtest-port.h: `#define GTEST_INTERNAL_HAS_INCLUDE __has_include` reached macro_probe with no `(`, which set non_literal_probe (rule probe), so 262 of 439 abseil compiles had no direct entry and ran the preprocessor on every warm build (115 s of child CPU plus 45 s of own processing of the output). 2) With those entries, the hit path was the cost: each gtest hit stat-ed about 6,600 paths (932 includes and 5,624 places with no file, most below a first folder such as __algorithm/ that the earlier folder lacks) and copied the remembered TextScan of each include under the memo lock; the entry write redid the shadow work for each repeat of an include spelling (414 s of own CPU on a fill). 3) Found on the way (older, D-17): a probe in the arguments of a macro call on an #if line has its angle name macro-expanded by the compiler, but the scan recorded the unexpanded name (possible stale object)."
fix: "1) direct_rules records an object-like macro whose whole body is a probe name as an alias; the entry write (c.rs read_aliases) merges the aliases of the compile and rescans each scanned file with them, so a literal alias call on an #if line is a probe and an angle call in a #define body a macro probe; every other use of an alias (alias of an alias, macro argument, function-like body, -D name, pasted name, both kinds) refuses. 2) A per-lookup (and per-write) memo of the first folder X of each spelling X/... in each folder, exact because a path below a non-folder is no file; the remembered scan is an Arc; the include lines of the shadow walk are deduplicated by (spelling, includer folder of a quoted include). 3) An angle probe in the arguments of a macro call (also through an alias) goes through the macro-probe rule; a quoted probe or __has_include_next there refuses; FORMAT_VERSION 7 -> 8."
verification:
  target_test: { result: pass, tests: "direct_probe: 7 alias tests + the_googletest_alias_shape_is_a_direct_hit + an_aliased_probe_passes_verify_in_two_folders; a_probe_in_a_macro_argument_with_a_macro_in_its_name_is_never_direct, the alias variant, a_probe_in_a_call_that_a_macro_opens_is_never_direct; fork unit tests of direct_rules and search_list" }
  mutation_check: { result: skipped, reason_if_skipped: "no Stryker for Rust here; stand-in: each driving test was run red against the code without its fix (7 alias tests with no direct entry on 4a62b365; 2 macro-argument tests and the OPEN test with a wrong direct hit; the unit tests failed on the old scan)" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: "n/a: the fixes add rules and memos; the only removal is the alias refusal, which the RCA names as the cause and which every other alias use keeps" }
  adjacent_tests: { result: pass, suites_run: ["12 C/C++ test files (cpp, cpp_faults, direct, direct_change, direct_depfile, direct_folder, direct_key, direct_probe, direct_rules, direct_shadow, direct_text, direct_verify)", "fork lib 918", "fork clippy --all-targets -D warnings", "slicecache clippy --workspace --all-targets --locked -D warnings", "cargo fmt --check in both"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, evidence: "the red runs are the revert state (the same tests on the fork without the fix); for the hit-path cost, pass 2b (alias fix only) 34.3 s of server CPU against 19.75 s with d16e46e6 and 18.67 s final, in the same sandbox" }
  guardrail_verdict: accepted
  measurement: "Sandbox $HOME/slicecache-measure/dir08/w2 (abseil 0421b82, clone of the profile-16c fill store), final binary: 437 of 439 direct hits (the -Xarch_x86_64 flag and the framework header stay); server total CPU 18.67 s (was 171.40 s in the same sandbox with the old binary); build CPU 128 to 151 s depending on load; at the stock row's build CPU the total is about 165.5 s = +5.4% over 156.95 s (limit +10%). Verify: 437 checks in folder 1 and 433 in a second clone, 0 mismatches, 0 failed. Tests on the final fork 9a2f485e: 12 C/C++ test files all green (direct_probe 31, direct_shadow 20 with 2 new folder guards), fork lib 918 of 918, fork clippy --all-targets -D warnings clean, slicecache clippy --workspace --all-targets --locked -D warnings clean, cargo fmt --check clean in both. The abseil numbers are of 2cada67e; 9a2f485e changes no abseil entry or key. Not yet run: the official profile.sh A/B pair."
next_steps: "1) FORMAT_VERSION 8 makes every direct key new, so the profile-16c slicecache fill has no usable direct entry: run the c-verify steps of abseil again with the new binary (cold fill, verify-warm, verify-folder; verify-folder will show 433 checks, the 4 googletest library sources are outside the tree) before the warm-abseil pairs; the stock fill can stay. With about +5% the pair rule needs up to 3 pairs (met at most +10.00% after 3). 2) The alias and macro-call rules make compiles cacheable that the SQLite and clang2rust verify runs never checked: run a verify pass on both with this binary. 3) Cold cost (see cold_cost)."
files_changed:
  - third_party/sccache/src/compiler/direct_rules.rs
  - third_party/sccache/src/compiler/c.rs
  - third_party/sccache/src/compiler/search_list.rs
  - third_party/sccache/src/compiler/preprocessor_cache.rs
  - crates/slicecache/tests/direct_probe.rs
  - crates/slicecache/tests/direct_shadow.rs
  - docs/cpp.md
format_version: "7 -> 8, for fix 3 only: an entry of 7 can hold the probe of an unexpanded name. Fixes 1 and 2 leave the entry content the same (old binaries refused every alias compile, so no old entry lacks alias probes)"
cold_cost: "writing a direct entry for a gtest compile costs server CPU: 154 s of own CPU to write the 262 entries (old binary: 56.5 s, when it refused them), about 67 s of it in search_list::shadows (path allocation and hashing) and 26 s in read_aliases (the second read and scan of every header). Follow-ups, not done: a memo for the alias rescan keyed by file stat, and less path churn in shadows"
