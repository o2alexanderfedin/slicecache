---
phase: 10
review: 10-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "`warm_up` documents a guarantee that it does not give"
  - id: IN-01
    severity: info
    disposition: fixed
    title: "The late owner thread is never joined, and its end is only a weak check"
  - id: IN-02
    severity: info
    disposition: fixed
    title: "README gives two different numbers for the same measurement"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "docs/cpp.md overstates when setup stops old helpers, and shows the URL unencoded"
open: 0
total: 4
recorded: 2026-12-25T00:34:51.200Z
---

# Phase 10: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | fixed | PR #109: `warm_up` panics for each start error other than "Text file busy", as its doc says (test `the_warm_up_of_a_missing_program_fails`) |
| IN-01 | info | fixed | PR #106: the test joins the late owner thread (so a panic shows), stops it with a `oneshot` and checks that the helper started no `sccache` |
| IN-02 | info | fixed | PR #109: the README bullet gives the same run as the table (530 of 565, `matrix/rust.md`) |
| IN-03 | info | fixed | PR #107 and PR #109: `docs/cpp.md` says that setup stops old helpers only when ccache is on PATH, and that the URL paths are percent-encoded |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
