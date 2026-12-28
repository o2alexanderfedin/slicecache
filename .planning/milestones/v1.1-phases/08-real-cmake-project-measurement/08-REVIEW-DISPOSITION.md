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
  - id: IN-06
    severity: info
    disposition: fixed
    title: "`until ... | grep -q` under `pipefail` can reject a good answer (low confidence)"
open: 0
total: 8
unparsed: 1
recorded: 2026-12-25T00:34:47.263Z
---

# Phase 08: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | fixed | PR #105: `count` stops with a clear message for `PROJECT=sqlite` |
| WR-02 | warning | fixed | PR #105: a make build with no compiler call through the launcher stops the run |
| IN-01 | info | fixed | PR #105: `requests_not_compile` goes into `not_cached` only for make builds |
| IN-02 | info | fixed | PR #105: `front_env` sends `REF_DEFAULT`, `SQLITE_TAG`, `WARM_RUNS`, `C2R_TESTS` and `SCCACHE_REF_BIN` into the machines when they are set |
| IN-03 | info | fixed | PR #105: the wrong shellcheck directive is removed and the `du` folder is quoted |
| IN-04 | info | fixed | PR #105: a row gets `ident_nocache` only when `WORK/ident.key` (first commit and compiler id) matches |
| IN-05 | info | fixed | PR #105: `key_put` and `key_drop` with an EXIT trap remove the group key and the `config.toml` files on both machines, also when a run fails |
| IN-06 | info | fixed | PR #105: `server_start` reads the stats answer into a variable first, then greps it (row added by hand: the gate did not parse the "(low confidence)" header) |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
