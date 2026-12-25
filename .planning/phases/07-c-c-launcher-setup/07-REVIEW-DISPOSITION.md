---
phase: 07
review: 07-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: open
    title: "CCACHE_REMOTE_STORAGE, CCACHE_REMOTE_ONLY and CCACHE_NOCOMPRESS are never reported, whatever their value or source"
  - id: WR-02
    severity: warning
    disposition: open
    title: "`run_for` can hang setup after the child has exited"
  - id: WR-03
    severity: warning
    disposition: open
    title: "A helper that cannot start is reported as \"did not end within 30 s\", and `--ccache` still succeeds"
  - id: WR-04
    severity: warning
    disposition: open
    title: "`config_and_store` accepts a missing explicit `--config` file that `resolve` rejects"
  - id: IN-01
    severity: info
    disposition: open
    title: "Socket names depend on `DefaultHasher`, whose algorithm is not specified"
  - id: IN-02
    severity: info
    disposition: open
    title: "Setup prints an unrelated \"ccache support is not installed\" line, and the version parser is strict"
  - id: IN-03
    severity: info
    disposition: open
    title: "A plain `setup` keeps a stale ccache group, and only `--off` removes it"
open: 7
total: 7
recorded: 2026-12-25T00:34:45.408Z
---

# Phase 07: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | open | - |
| WR-02 | warning | open | - |
| WR-03 | warning | open | - |
| WR-04 | warning | open | - |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
