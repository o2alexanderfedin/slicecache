---
phase: 09
review: 09-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "The new wait for a \"late\" owner has no memory and can stall every compile when the server never binds the owner socket"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "A start is spawned for every new request while a late server binds"
  - id: WR-03
    severity: warning
    disposition: fixed
    title: "`setup` prints a wrong warning when the new helper cannot start"
  - id: IN-01
    severity: info
    disposition: fixed
    title: "`OwnerBackend` keeps the server socket and the owner socket as separate inputs"
  - id: IN-02
    severity: info
    disposition: fixed
    title: "Only the helper is warmed; the `sccache` that the helper starts is a new file too"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "A test assertion cannot fail for the reason it names"
  - id: IN-04
    severity: info
    disposition: fixed
    title: "`cmake-front.sh` starts the timed server with a `grep -q` pipe under `pipefail`"
open: 0
total: 7
recorded: 2026-12-25T00:34:49.290Z
---

# Phase 09: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | fixed | PR #106: a wait that ends at the request deadline is remembered for 30 s with a message that names a server with no owner socket; the helper checks the server about once a second and starts it again if it stopped |
| WR-02 | warning | fixed | PR #106: when the server socket answers, the helper waits for the owner socket and starts no `sccache --start-server` |
| WR-03 | warning | fixed | PR #107: `warm` returns `CannotStart`, and `setup --ccache` stops before it writes anything and gives the real reason |
| IN-01 | info | fixed | PR #106: `OwnerBackend::new` takes one `Result<Sockets, String>`, and the tests use the crate's socket functions |
| IN-02 | info | fixed | PR #107: the new `sccache` is warmed with `--version` under the same 30 s limit; a fault there is a warning |
| IN-03 | info | fixed | PR #106: the late-owner test binds the owner after a delay, stops it with a `oneshot`, joins the thread and checks that no `sccache` started |
| IN-04 | info | fixed | PR #105: `server_start` reads the stats answer into a variable first, then greps it |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
