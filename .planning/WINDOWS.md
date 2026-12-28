---
schema_version: 1
open_count: 1
waived_count: 0
fixed_count: 0
total_count: 1
last_updated: 2026-12-28T06:49:41.240Z
---

# Broken Windows Ledger

> Cross-phase defect register. With `workflow.windows_enforce` enabled, `/gsd-ship` blocks while `open_count > 0`.
> Waive with `gsd-tools windows waive <id> "<reason>"` (reason required).
> Mark fixed with `gsd-tools windows fixed <id>`.

| id | phase | kind | file | line | description | status | reason | recorded_at | resolved_at |
|----|-------|------|------|------|-------------|--------|--------|-------------|-------------|
| 1 | 12 | unrun-verify | scripts/measure/lazy-miss.py |  | 12-07 Task 2: the gated miss check (roadmap criterion 2) was not run; no timed builds allowed | open |  | 2026-12-28T06:49:41.240Z |  |

````json
[
  {
    "id": 1,
    "kind": "unrun-verify",
    "phase": "12",
    "file": "scripts/measure/lazy-miss.py",
    "line": null,
    "description": "12-07 Task 2: the gated miss check (roadmap criterion 2) was not run; no timed builds allowed",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-12-28T06:49:41.240Z",
    "resolved_at": null,
    "milestone": "v1.2"
  }
]
````
