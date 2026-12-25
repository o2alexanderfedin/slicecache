---
phase: 07
review: 07-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "CCACHE_REMOTE_STORAGE, CCACHE_REMOTE_ONLY and CCACHE_NOCOMPRESS are never reported, whatever their value or source"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "`run_for` can hang setup after the child has exited"
  - id: WR-03
    severity: warning
    disposition: fixed
    title: "A helper that cannot start is reported as \"did not end within 30 s\", and `--ccache` still succeeds"
  - id: WR-04
    severity: warning
    disposition: fixed
    title: "`config_and_store` accepts a missing explicit `--config` file that `resolve` rejects"
  - id: IN-01
    severity: info
    disposition: fixed
    title: "Socket names depend on `DefaultHasher`, whose algorithm is not specified"
  - id: IN-02
    severity: info
    disposition: fixed
    title: "Setup prints an unrelated \"ccache support is not installed\" line, and the version parser is strict"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "A plain `setup` keeps a stale ccache group, and only `--off` removes it"
open: 0
total: 7
recorded: 2026-12-25T00:34:45.408Z
---

# Phase 07: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | fixed | PR #107: setup warns when the three variables differ from the values of the ccache group in `env.sh` |
| WR-02 | warning | fixed | PR #107: `run_for` does not wait for a stdout pipe that ccache keeps open, and `stop_helpers` does not read stdout |
| WR-03 | warning | fixed | PR #107: `warm` returns `Ended`, `TimedOut` or `CannotStart`; `setup --ccache` stops before it writes anything and gives the real reason |
| WR-04 | warning | fixed | PR #107: `config_and_store` refuses a missing explicit `--config` file, the same as `resolve` |
| IN-01 | info | fixed | PR #106: socket names use the first 8 bytes of the BLAKE3 hash of the store path, and `sccache --stop-server` also stops a server on the old name. Canonicalize: won't fix, because a store that does not exist yet under a link (`/var` to `/private/var`) would get a different name after it is made |
| IN-02 | info | fixed | PR #107: the unrelated line is removed, and the version parser takes the leading digits of each part (`4.13-dev`, `4.14.0~rc1`) |
| IN-03 | info | fixed | PR #107, by a message, not a rewrite: a plain `setup` keeps the group (a rewrite would point ccache at another store with no message) and tells the user to refresh it with `setup --ccache` or remove it with the new `setup --ccache --off` |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
