---
phase: 09
review: 09-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: open
    title: "The new wait for a \"late\" owner has no memory and can stall every compile when the server never binds the owner socket"
  - id: WR-02
    severity: warning
    disposition: open
    title: "A start is spawned for every new request while a late server binds"
  - id: WR-03
    severity: warning
    disposition: open
    title: "`setup` prints a wrong warning when the new helper cannot start"
  - id: IN-01
    severity: info
    disposition: open
    title: "`OwnerBackend` keeps the server socket and the owner socket as separate inputs"
  - id: IN-02
    severity: info
    disposition: open
    title: "Only the helper is warmed; the `sccache` that the helper starts is a new file too"
  - id: IN-03
    severity: info
    disposition: open
    title: "A test assertion cannot fail for the reason it names"
  - id: IN-04
    severity: info
    disposition: open
    title: "`cmake-front.sh` starts the timed server with a `grep -q` pipe under `pipefail`"
open: 7
total: 7
recorded: 2026-12-25T00:34:49.290Z
---

# Phase 09: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | open | - |
| WR-02 | warning | open | - |
| WR-03 | warning | open | - |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |
| IN-04 | info | open | - |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
