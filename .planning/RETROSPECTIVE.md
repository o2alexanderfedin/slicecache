# Project Retrospective

*A document that changes after each milestone. Its lessons go into the next plans.*

## Milestone: v1.0 — Measurement Spike

**Shipped:** 2026-12-21
**Phases:** 11 | **Plans:** 17 | **Sessions:** not recorded

Work ran from 2026-12-17 to 2026-12-21, with 208 commits on the branch history.

### What Was Built
- `slicecache-measure`: the aged sccache cache stores at 0.377 of its size as written and at 0.305 with the zstd members decoded. Chunk dedup, not whole-entry duplicates, gives the gain.
- `slicecache daemon` on SliceFS v2.7.0 with a redb index, traits with in-memory parts, and a virtual clock. `slicecache share-target` for the `target/` folders of worktrees.
- The sccache front end: a fork of sccache 0.21.0 stores plain entries through slicecache in one process. Linked programs come from the cache on macOS.
- A size limit with least-recently-used order and collection of chunks.
- Share across folders through `SCCACHE_BASEDIRS` (D-09), with the proc-macro remap (D-10) and a key per checkout for crates that keep their `OUT_DIR`. A second SliceFS clone got 529 of 564 compiles from the cache.
- Peer exchange on rust-libp2p behind a group key, and a one-command setup.
- Two-machine spike: a peer halves the build time of machine B (47.5 s to 23.6 s) and sends 243 MB for 1,417 MB of entries (two virtual machines on one Mac; dedup and zstd together, not separated).

### What Worked
- **Measurement before design.** Phase 1 gave a clear "go on" and two design facts: chunk dedup is necessary, and sccache entries must be plain before chunks are made. SCC-02 came directly from that number.
- **Daily use of our own tool.** Daily builds through slicecache found bugs that the tests did not find. In phase 03.2 the real builds found two more bugs (a refused put left uncounted data, and the size counted a file two times during a rename).
- **Independent reviews.** The phase 3 review found 15 faults, and all were fixed. The phase 03.2 review found six bugs; some lost entries. The phase 4 review found limits for strangers and other faults.
- **Test first.** Most feature commits in phase 03.3 have a RED test commit before the GREEN commit (for example `391874e` before `5077cbd`, `f08e036` before `8bd4bbb`). In phase 03.2 the tests for the kill, the two opens, the rounds and the disk error fail when their fix is taken out; the full disk and the stop were checked by hand.
- **Fail open.** The rule "a fault is a miss, never a build error" kept builds safe through killed servers, damaged indexes and wrong settings.
- **Reuse of an upstream mechanism.** D-09 replaced our own folder remap and store guard with `SCCACHE_BASEDIRS`. `SCCACHE_BASEDIRS` alone gave 432 of 564; with the proc-macro remap (D-10) and the `OUT_DIR` work it gave 529, more than the own design (522 of 564). The `OUT_DIR` scan also went upstream as sccache PR #3208.
- **Two methods must agree.** In phase 1 a shell `cmp` and the Rust `compare` had to give the same counts before a result was published.

### What Was Inefficient
- **Phase 03.3 was built two times.** Plans 01 and 02 built a folder remap, an `-oso_prefix` debug map and a store guard. After verification, D-09 replaced all of it (kept only under the tag `attempt/remap-folders`). The new design then needed six fix rounds and 11 verification passes.
- **The first measurement of plan 03.3-02 missed its gate.** The second clone got 422 of 564 against a target of 520. Two causes (no remap for proc macros, and the store guard refused `blake3`, `ring` and `zstd_sys`) needed owner decisions.
- **Gaps in the records.** Phases 01.1 and 3 ran with no plan files. Most summaries after phase 02.1 have no `requirements-completed` frontmatter, so the audit had to map 18 requirement IDs to criteria and tests by hand.
- **Verification by the session that built the phase.** Phases 3, 03.1, 03.2, 4, 04.1 and 5 were checked by their own session, not by an independent verifier.
- **Nyquist coverage.** Only phase 4 has a compliant VALIDATION.md. Phases 1 and 2 have drafts, and eight phases have none.
- **Late closure of SCC-05.** The SliceFS part of daily use was closed only on 2026-12-21, in its own PR after the phase.
- **The release workflow.** Its first run of the install check failed because of a wrong order of lines in the check, not in `install.sh`.

### Patterns Established
- Numbers live in JSON or JSONL files; prose quotes them, and tables are generated, not typed.
- Each fault of slicecache is a cache miss for the build tool (fail open).
- A RED test commit comes before the GREEN commit; a fix has a test that fails without it.
- Decisions get a number (D-01 to D-10) in the phase CONTEXT.md, and a superseded design is kept under a git tag.
- Quick tasks (for example 261221-fcy, 261221-lto) carry focused fixes after a phase, each with a plan and a summary.
- A change of the sccache fork that upstream can use also goes to upstream as a PR.
- Each measurement report has a section "How the runs were controlled" and a "Limits" list.

### Key Lessons
1. Look for an upstream mechanism before a design of your own. D-09 (`SCCACHE_BASEDIRS`) made a two-plan design unnecessary. Alone it gave 432 of 564; with D-10 and the `OUT_DIR` work it gave 529, a better result than the own design.
2. Measure on real builds early. Real builds found bugs in the size limit and the `OUT_DIR` cases that the unit tests did not find.
3. Write `requirements-completed` in each summary, also for phases with no plan files. Otherwise the audit must rebuild the trace by hand.
4. Use an independent verifier for each phase, not the session that built it.
5. Virtual machines answer "is a peer faster than the compiler?", but not LAN behavior. mDNS on a real LAN, Wi-Fi and a cold page cache still need a run.
6. A test that needs multicast and runs only by hand (`#[ignore]`) leaves a requirement partial. Find a CI runner that allows it, or a test that does not need it.

### Cost Observations
- Model mix: not recorded
- Sessions: not recorded
- Notable: plan summaries of phase 03.3 record token estimates against actuals (120,000 estimated against 9,400 actual for plan 01; 170,000 against 14,805 for plan 02). Other phases did not record cost.

---

## Milestone: v1.1 — C/C++ Support

**Shipped:** 2026-12-25 (release 0.5.0)
**Phases:** 6 (one inserted: 8.1) | **Plans:** 20 | **Sessions:** not recorded

Work ran from 2026-12-21 to 2026-12-25.

### What Was Built
- C and C++ through the linked sccache fork as the CMake compiler launcher, with paths relative to the project root. abseil in a second worktree: 439 of 439 hits with no settings (stock sccache 6, stock ccache 2).
- `slicecache setup` for C/C++ (launcher, `--off`, conflict warnings) and `--ccache`.
- Rule K for `-D` path values and `SLICECACHE_EXTRA_ROOTS` (phase 8.1).
- `ccache-storage-slicecache`, the ccache 4.13+ storage helper, in the new crate `slicecache-crsh`.
- Measurement on abseil (macOS, Linux), SQLite, the owner's C++ project and two machines; fault matrices for both paths.

### What Worked
- **Comparison with the stock tools at default settings.** It showed the main result in one table (439 against 6 and 2) and kept the README short.
- **Dogfood on a real C++ project.** clang2rust found cases that abseil did not: path defines (rule K), `EXCLUDE_FROM_ALL` targets in `compile_commands.json`, and a ccache bug (ccache#1896, fix submitted as ccache#1897).
- **Closing audit and re-verification of all phases before the close.** Each tech-debt item was fixed or kept with a reason.

### What Was Inefficient
- **The opt-in path swap (P) was built in two plans and then removed** by owner decision: identical builds must come from relative paths, not from patched output. The decision came after the work.
- **Long measurement runs on a shared Mac.** Some runs took 3 to 5 hours, and a few rows were not valid (N one too high) and had to be measured again.
- **An inference was written as a fact.** A report said one entry was "not compiled through the launcher"; the real cause (an `EXCLUDE_FROM_ALL` target) was found later with a configure-only check.
- **An upstream rule was read too late.** ccache forbids issues, PRs and comments from AI agents; one issue and one comment were posted before the rule was read.

### Patterns Established
- Count only what the default build compiles (`ninja -t commands`), not every `compile_commands.json` entry.
- Raw measurement rows are never edited; a wrong row is marked and measured again.
- Read an upstream project's CONTRIBUTING.md before posting anything there.

### Key Lessons
1. Ask the owner about a design direction (such as output patching) before two plans are built on it.
2. Write what was measured, not what it probably means; find the cause with a cheap check before the text says it.
3. A cache that is correct can still be slower: slicecache runs the preprocessor on each hit, ccache does not (#92).

## Cross-Milestone Trends

### Process Evolution

| Milestone | Sessions | Phases | Key Change |
|-----------|----------|--------|------------|
| v1.0 | not recorded | 11 (6 of them inserted: 01.1, 02.1, 03.1, 03.2, 03.3, 04.1) | First milestone. Measurement first, then daily use from phase 3; decided phases inserted as the numbers came in |
| v1.1 | not recorded | 6 (1 inserted: 8.1) | Independent verifier for every phase, closing audit with all tech debt fixed or kept with a reason, dogfood on an outside C++ project |

### Cumulative Quality

| Milestone | Tests | Coverage | Zero-Dep Additions |
|-----------|-------|----------|-------------------|
| v1.0 | 262 workspace tests at phase 4; sccache fork 749 to 756 library tests | not recorded | not recorded |
| v1.1 | CI: 512 (Linux) and 513 (macOS) tests, sccache fork 789 | not recorded | `slicecache-crsh` |

### Top Lessons (Verified Across Milestones)

1. Measure on real builds of real projects early: in v1.0 (size limit, `OUT_DIR`) and in v1.1 (path defines, `EXCLUDE_FROM_ALL`, ccache#1896) they found what the tests did not.
2. Look for an upstream mechanism or rule first: `SCCACHE_BASEDIRS` in v1.0; the ccache helper protocol and ccache's contribution rules in v1.1.
