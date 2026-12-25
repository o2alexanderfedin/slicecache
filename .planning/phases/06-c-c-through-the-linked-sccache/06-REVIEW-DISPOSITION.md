---
phase: 06
review: 06-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: open
    title: "Rule K is skipped on a preprocessor-cache (direct mode) hit, so an `AsWritten` key can be shared across folders"
  - id: IN-01
    severity: info
    disposition: open
    title: "A `-D` after `-Xclang` is invisible to rule K, so `-Xclang -DX=<root>/a` with a debug-macro flag still shares the key"
  - id: IN-02
    severity: info
    disposition: open
    title: "`-fembed-bitcode` is not in the flag list"
  - id: IN-03
    severity: info
    disposition: open
    title: "`EarlyMisses` has a contract that nothing enforces"
  - id: IN-04
    severity: info
    disposition: open
    title: "Test and CI hygiene"
open: 5
total: 5
recorded: 2026-12-25T00:36:30.174Z
---

# Phase 06: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | open | - |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |
| IN-04 | info | open | - |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
