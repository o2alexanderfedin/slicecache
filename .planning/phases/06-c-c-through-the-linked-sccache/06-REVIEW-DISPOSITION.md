---
phase: 06
review: 06-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "Rule K is skipped on a preprocessor-cache (direct mode) hit, so an `AsWritten` key can be shared across folders"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "`key_args` still skips a define after `-Xclang`, which can no longer happen"
  - id: IN-02
    severity: info
    disposition: fixed
    title: "`-fembed-bitcode` is not in the flag list"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "`EarlyMisses` has a contract that nothing enforces"
  - id: IN-04
    severity: info
    disposition: fixed
    title: "Test and CI hygiene"
  - id: IN-05
    severity: info
    disposition: fixed
    title: "The new integration case does not check the object bytes"
  - id: IN-01
    severity: info
    disposition: fixed
    title: "A `-D` after `-Xclang` is invisible to rule K, so `-Xclang -DX=<root>/a` with a debug-macro flag still shares the key"
open: 0
total: 7
recorded: 2026-12-25T02:02:32.161Z
---

# Phase 06: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | fixed | PR #108 (fork PRs o2alexanderfedin/sccache#6 and #7): a compile whose defines go into the key as written does not use direct mode, and no direct-mode entry is written when only the preprocessed text gives AsWritten |
| WR-02 | warning | fixed | PR #108 (fork PR #6): `key_args` no longer skips a define after `-Xclang`; one rule applies to all defines |
| IN-02 | info | fixed | PR #108 (fork PR #6): `-fembed-bitcode` (also `=all` and `-marker`) keeps the defines as written in the key |
| IN-03 | info | fixed | PR #106: `LateCache::start` needs a `Counted` cache that only `EarlyMisses::add_to` makes, so the type enforces the contract |
| IN-04 | info | fixed | PR #109: `tests/cpp.rs` uses `common::cpp::prefix_maps`, the ccache downloads use `curl --retry 3`, and no pipe follows `ccache --version` under pipefail |
| IN-05 | info | fixed | PR #108: the e2e test reads the objects of `wp.c`, `bare_g3.c` and `long_g3.c` |
| IN-01 | info | fixed | PR #103 (listed as resolved in 06-REVIEW.md) |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
