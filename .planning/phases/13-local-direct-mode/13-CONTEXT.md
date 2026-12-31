# Phase 13: Local Direct Mode - Context

**Gathered:** 2026-12-28
**Status:** Ready for planning

<domain>
## Phase Boundary

On the same machine, a C/C++ hit skips the preprocessor, as in stock sccache and ccache. The sccache fork already has the direct-mode engine ("preprocessor cache mode"); it is off because `SccacheStorage` (`crates/slicecache-sccache/src/lib.rs`) does not store direct entries. This phase wires direct mode to the slicecache store behind a switch (off by default), adds the correctness rules and their tests, a verify mode, the `.d` fix, sharing across folders on one machine, and moves the fork's file digest memo out of a static.

Requirements: DIR-01, DIR-03, DIR-04, DIR-05, DIR-06, DIR-07. Not in this phase: direct mode on by default and the speed matrix (DIR-02, DIR-08: phase 16), manifests shared with peers (PEER-04: phase 17).

</domain>

<decisions>
## Implementation Decisions

### Switch and settings
- **D-01:** One setting turns direct mode on: config key `direct_mode` (bool), env `SLICECACHE_DIRECT_MODE`, default `false`. It follows the settings rule of phase 12: it is in `--help` of every command and in the settings table of `docs/setup.md` (the `tests/help.rs` and config-key tests must pass); a flag only where a `slicecache` command reads it, else the help says why there is none.
- **D-02:** Verify mode is a second setting: config key `verify_direct` (bool), env `SLICECACHE_VERIFY_DIRECT`, default `false`. When on, it checks **every** direct hit (owner decision 2026-12-28: all hits, no sample fraction). It is a test mode for the owner's builds before direct mode goes on by default in phase 16.

### Verify mode and a mismatch
- **D-03:** On a mismatch, do what ccache does (owner: "check what sccache/ccache do in that case. They were field-tested"). ccache (`src/ccache/ccache.cpp`, after `calculate_result_and_manifest_key`): when the result key from the manifest differs from the key of the preprocessor output, it logs the reason, **removes the manifest entry** as a safety measure, and continues with the preprocessed key, so the compile gets the correct result; the manifest is written again later. Stock sccache has no such check. So in verify mode: the compile uses the result of the preprocessed key (never the direct result), the direct entry is removed, the mismatch is logged (source file, both keys, likely reason) and counted. The build is never wrong because of a mismatch found in verify mode.
- **D-04:** Counters in `slicecache stats` (and sccache `--show-stats` where the fork shows them): direct hits, direct misses by reason (no entry, changed file, not allowed: flag/macro/`#embed`, fault), verify checks, verify mismatches. A mismatch count above zero is the signal for phases 16 and 17.

### Correctness rules (no wrong object; research already decided these, `.planning/research/SUMMARY.md` and `PITFALLS.md`)
- **D-05:** One decision function decides "direct allowed" for a compile, and its answer is final. Anything not proven safe goes to the normal (preprocessor) path.
- **D-06:** Header shadowing: the entry stores the spelling of each include and the search list; on a hit, each earlier directory of the search list is checked (`stat`) for a new file of that name. The ccache "include directory exists" bit alone is not enough.
- **D-07:** PCH and module flags use an allow list. `-emit-pch`, `-include-pch`, `-fpch-*`, `-fmodules*` and any flag not on the list go to the normal path.
- **D-08:** `#embed`, `__has_include` and `.incbin`: a short experiment on `clang -E` output comes first (research flag). If the preprocessor output does not record the embedded or probed file, the direct path must not be used for that file (or the file must be added to the entry); a test covers each case.
- **D-09:** `__TIME__`, `__DATE__` and `__TIMESTAMP__`: no ccache "sloppiness". A file that uses them is not a direct hit (as ccache by default). Test for each.
- **D-10:** Key environment: the variables that change the preprocessor (`CPATH`, `C_INCLUDE_PATH`, `CPLUS_INCLUDE_PATH`, `OBJC_INCLUDE_PATH`, `SDKROOT`, and what the research finds, for example `MACOSX_DEPLOYMENT_TARGET`) are in the direct key. The research step confirms the list.
- **D-11:** A fault in the direct get or put is a miss and never fails the build (DIR-01).

### Store and writes
- **D-12:** Direct entries are in their own namespace (`sccache-direct`). The direct entry is written only after its result is stored (a pending-entry map, so a direct hit never points to a result that is not there), detached, with the lazy durability of phase 12 (no sync wait on a miss).
- **D-13:** Entries hold no include timestamps (so entries are byte-equal across machines for phase 17), and the fork's `FORMAT_VERSION` is raised, with a golden key test.
- **D-14:** The fork's `FILE_DIGESTS` static (`third_party/sccache/src/compiler/preprocessor_cache.rs:547`) becomes an owned value that the composition root injects, with a size bound and the injected clock; it is not persisted (DIR-07, project rule: no globals).

### `.d` files and other folders
- **D-15:** Cherry-pick upstream `1287db4b` (`.d` stored without the tree root). After a direct hit, the `.d` names the headers of the current folder and the correct target, also with a changed `-MT`; `ninja -n` and `make -q` report no work. Write the `.d` before the object. Test the `.d` target rewrite first; add code only if the test fails.
- **D-16:** A direct entry made in one folder is a direct hit in another folder on the same machine (sharing across folders, as in v1.1: relative paths, `project_root`, `extra_roots`).

### Answers to the research's open questions (2026-12-28; each follows from "no wrong object")
- **D-17 (`__has_include`, refines D-08):** do not turn direct mode off for every `__has_include`. That would turn it off for nearly all C++, because libc++ and abseil use it. Use the "add the file to the entry" branch of D-08: a scan of the directive lines finds each literal probe. The entry records the probe and its answer, and a hit checks the probe again. A probe in a system header is recorded and checked too. There is no exemption. If the check costs too much in phase 16, measure it first, then the owner can decide. A probe whose name is not literal (built by a macro) means no direct mode for that compile. `#embed`, `__has_embed` and `.incbin` (any blank after it, also a tab) mean no direct mode.
- **D-18 (`__TIME__`, `__DATE__`, `__TIMESTAMP__`):** keep the strict text of D-09. All three mean no direct mode. The research found none of them in the system headers of a C++ hello world, so the rule costs nothing there.
- **D-19 (key environment, extends D-10):** the direct key hashes the union of the two env lists of the fork (direct and normal), plus `DEVELOPER_DIR` and `SOURCE_DATE_EPOCH`. Reason: `MACOSX_DEPLOYMENT_TARGET` gave a different object from the same preprocessed text.
- **D-20 (dependency flags, extends D-15):** a direct hit rewrites the target of the `.d` from the current `-o`/`-MT`/`-MQ`, as ccache does. `-MD` without `-MF` writes the `.d` on a hit. A hit whose stored result has no `.d`, for a compile that wants one, is a miss, never a failed build.
- **D-21 (relative `-I` from two working folders):** this is a wrong-result case, so fix it in this phase. The key holds what makes the search path differ.
- **D-22:** built-in include folders come from one `-E -v` run per compiler and flag set, kept in memory (an owned value, as in D-14).
- **D-23:** direct entries stay local in this phase. A direct miss does not ask peers, and peers are not offered the direct namespace. Wrap both at the composition root.

### Claude's Discretion
- Exact names of the counters and log lines; the shape of the pending-entry map; how the allow list is stored; the test layout. Follow the patterns of phases 11 and 12.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Milestone research (decisions and pitfalls for direct mode)
- `.planning/research/SUMMARY.md` — Phase 13 deliverables, pitfalls 1 to 6, measured gap (fork 385 ms vs stock sccache 65 ms vs ccache 58 ms per hit)
- `.planning/research/PITFALLS.md` — header shadowing, wrong hit nobody sees, `.d` after a hit, PCH and module flags, untrusted manifests, static state
- `.planning/research/ARCHITECTURE.md` — direct namespace, write the pointer after its result, patterns
- `.planning/research/FEATURES.md` — HIT-T1 and related features
- `.planning/REQUIREMENTS.md` — DIR-01, DIR-03 to DIR-07

### Field-tested behavior (owner asked to follow it)
- ccache source `src/ccache/ccache.cpp`, the block "Hash from manifest doesn't match preprocessor output" (remove the manifest, continue with the preprocessed key). Local copy: `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/ccache-src`.
- Upstream sccache commit `1287db4b` (`.d` without the tree root).

### Code
- `crates/slicecache-sccache/src/lib.rs` — `SccacheStorage`; add the direct entry methods and the config
- `third_party/sccache/src/cache/storage.rs` — `preprocessor_cache_mode_config`, `get_preprocessor_cache_entry`, `put_preprocessor_cache_entry` (trait defaults)
- `third_party/sccache/src/cache/disk.rs:240-260` — a working implementation to compare
- `third_party/sccache/src/compiler/preprocessor_cache.rs` — the engine, `FILE_DIGESTS`
- `third_party/sccache/src/compiler/c.rs` — the direct path in the C compiler
- `crates/slicecache/src/config.rs`, `docs/setup.md`, `crates/slicecache/tests/help.rs` — the settings rule
- `crates/slicecache-core/src/commit.rs` — lazy durability (phase 12)
- `crates/slicecache/src/cpp_paths.rs` — relative paths, `project_root`, `extra_roots`

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- The fork's direct-mode engine (`preprocessor_cache.rs`, `c.rs`) with its stat-keyed digest memo and racy-timestamp rule.
- `DiskCache` in the fork: a reference implementation of the three storage methods.
- Phase 12 lazy durability: a detached put with no sync wait.
- Phase 11 timings (`SLICECACHE_TIMINGS`) and `slicecache-measure profile-build`: show whether a hit runs the preprocessor.
- `cpp_paths.rs`: path rules for other folders (v1.1).

### Established Patterns
- Each part is a trait injected at the composition root (`sccache_main.rs`); no static state.
- New entry kinds are new namespaces in the store.
- Every setting: flag/env/config key, in `--help` and `docs/setup.md`, with tests.
- Every read checks the BLAKE3 hash.
- Tests wait on state, never on time; no test is a "flake" (owner rule); added CPU load at most 32 `yes` processes.

### Integration Points
- `SccacheStorage` (slicecache-sccache) ↔ the fork's `Storage` trait.
- The composition root (`crates/slicecache/src/sccache_main.rs`) builds the storage and will own the digest memo.
- Stats: the engine counters and `slicecache stats`.

</code_context>

<specifics>
## Specific Ideas

- Verify mode checks every hit (owner, 2026-12-28).
- On a mismatch, follow ccache's field-tested rule (owner, 2026-12-28).

</specifics>

<deferred>
## Deferred Ideas

- Direct mode on by default and the speed matrix: phase 16 (DIR-02, DIR-08).
- Manifests shared with peers: phase 17 (PEER-04).
- A sample fraction for verify mode in daily use: not now; the owner chose all hits.
- Two folders that keep overwriting each other's direct entry (`extra_roots`, generated headers in an out-of-tree build folder): this costs hits, not correctness. Phase 16 (direct mode by default) handles it before the default goes on; the research names phase 15 "hardening", but in the roadmap phase 15 is Rust and Cold Build.
- In normal (non-direct) mode, the fork caches files that use `.incbin`, so a changed binary file gives a stale object. This is a separate bug that exists today. It gets its own issue and fix (owner rule: all bugs are fixed).

</deferred>

---

*Phase: 13-local-direct-mode*
*Context gathered: 2026-12-28*
