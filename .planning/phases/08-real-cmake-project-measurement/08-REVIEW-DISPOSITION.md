---
phase: 08
review: 08-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "`count` step crashes for PROJECT=sqlite"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "A make build that never reaches the launcher yields a valid row with n=0, hits=0, misses=0"
  - id: IN-01
    severity: info
    disposition: fixed
    title: "`requests_not_compile` is folded into `not_cached` for every project, not only make"
  - id: IN-02
    severity: info
    disposition: fixed
    title: "`cmake-peer.sh` does not forward the variables of the new arms into the machines"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "The shellcheck directive in `row` is on the wrong line"
  - id: IN-04
    severity: info
    disposition: fixed
    title: "`ident.json` is attached to every later row of the WORK folder"
  - id: IN-05
    severity: info
    disposition: fixed
    title: "`rust_peer` and the existing peer functions leave the group key on the machines when a run fails"
open: 0
total: 7
unparsed: 1
recorded: 2026-12-25T00:34:47.263Z
---

# Phase 08: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | fixed | commit 9aba078 |
| WR-02 | warning | fixed | commit 9aba078 |
| IN-01 | info | fixed | commit 9aba078 |
| IN-02 | info | fixed | commit 9aba078 |
| IN-03 | info | fixed | commit 9aba078 |
| IN-04 | info | fixed | commit 9aba078 |
| IN-05 | info | fixed | commit 9aba078 |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
