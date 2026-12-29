---
phase: 12-lazy-durability
plan: 02
subsystem: measurement, docs
status: complete
tags: [durability, fsync, F_FULLFSYNC, orbstack, measurement, default-per-os]
requires:
  - phase: 12-lazy-durability
    provides: "12-01 ended, so no cargo build of this phase ran during the runs"
provides:
  - "scripts/measure/fsync-bench.py: sync-time micro-benchmark of one group commit, with the sync call of the Rust code per OS and --self-check"
  - "docs/measurements/durability.md: per-OS group sync times, load lines, caveats, raw output, and the lines 'Linux default: lazy' and 'macOS default: lazy'"
affects: [12-07]
actuals:
  tokens: 3600
  tasks: 2
  commits: 4
plan_head_before: 86c00795db77d0cdba59d569381a8ae7217b39fc
plan_head_after: 227ed0439e05482efe834dd9fed136110581d00e
tech-stack:
  added: []
  patterns:
    - "A measurement script prints a machine-readable last line ('group median ms: X') and a --self-check that does no disk write"
key-files:
  created:
    - scripts/measure/fsync-bench.py
    - docs/measurements/durability.md
  modified: []
decisions:
  - "Linux default is lazy: the measured group median on slicecache-a (OrbStack, btrfs) is 11.55 ms, at least the 10 ms rule"
  - "macOS default stays lazy: the measured group median with F_FULLFSYNC is 82.47 ms"
  - "The shebang is '#!/usr/bin/env python3' (no -I), because Linux env does not split 'python3 -I'; the commands call 'python3 -I' explicitly"
metrics:
  duration: "about 6 min"
  completed: 2026-12-27
---

# Phase 12 Plan 02: Per-OS group sync measurement Summary

One Python script (standard library only) times the syncs of one slicecache group commit with F_FULLFSYNC on macOS and fsync/fdatasync on Linux; one gated run per OS gives a Linux group median of 11.55 ms (so `Linux default: lazy`) and a macOS group median of 82.47 ms.

## Results

| Row (ms, 40 runs) | Linux median | Linux p95 | macOS median | macOS p95 |
|---|---|---|---|---|
| pack 64 KiB | 5.94 | 62.57 | 42.16 | 43.05 |
| pack 1 MiB | 7.36 | 77.97 | 43.00 | 45.69 |
| redb-like commit | 5.52 | 73.85 | 40.31 | 42.49 |
| group | 11.55 | 93.00 | 82.47 | 84.74 |

- Linux: OrbStack machine `slicecache-a`, VM home on `/dev/vdb1` btrfs (`nodatacow,nodatasum`), kernel 7.2.12-orbstack. Run start 21:55:49 PST.
- macOS: APFS `/dev/disk1s1`, Darwin 25.2.0. Run start 21:56:00 PST.
- Gate: both runs passed `measure_gate` with `MEASURE_NO_LOAD_WAIT=1`; Mac load 82.78 and 81.79 (above LOAD_START 24, no wait). VM load 2.80. `pgrep -lx cargo` and `pgrep -lx rustc` were empty before each run.
- Raw outputs: `$HOME/slicecache-measure/durability/linux.txt` and `macos.txt` (plus `*-gate.txt` and `*-pre.txt`).

## Tasks

| Task | Name | Commit | Files |
|---|---|---|---|
| 1 | fsync-bench.py with the sync call of each OS | 3a0597e | scripts/measure/fsync-bench.py |
| 2 | One gated run per OS; durability.md with the Linux default line | d96d4ce, 227ed04 | docs/measurements/durability.md |

## Verification

- `python3 -I -m py_compile scripts/measure/fsync-bench.py`: pass.
- `python3 -I scripts/measure/fsync-bench.py --self-check`: pass on the Mac (`sync call: F_FULLFSYNC`) and on `slicecache-a` (`sync call: fsync/fdatasync`).
- Task 2 Python check: prints `11.55 lazy 82.47`, exit 0. All grep acceptance counts are as expected.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Shebang without -I**
- **Found during:** Task 1
- **Issue:** `#!/usr/bin/env python3 -I` fails on Linux, because `env` takes "python3 -I" as one program name.
- **Fix:** shebang `#!/usr/bin/env python3`; every documented command calls `python3 -I` explicitly.
- **Files modified:** scripts/measure/fsync-bench.py
- **Commit:** 3a0597e

### Owner-rule adjustments

- The gate ran with `MEASURE_NO_LOAD_WAIT=1` (owner rule: no wait for low load), and the doc records the gate load lines.
- Both runs were in the evening (21:55 to 21:56 PST), not in "daytime" as the plan text says; the owner allowed runs until 23:00, and the gate's quiet hours (00-06) did not refuse.
- `py_compile` left `scripts/measure/__pycache__/`, which is not git-ignored; it was removed before the commit.

## Notes for 12-07

- Read `Linux default: lazy` and `macOS default: lazy` from docs/measurements/durability.md. Both OS defaults are lazy.
- The Linux margin is small (11.55 ms against the 10 ms rule) and its p95 is large (93 ms). The number is from an OrbStack btrfs VM with `nodatacow`, not from bare metal. A different Linux disk can move it below 10 ms; the mode stays configurable.
- The Linux decision also depends on assumption A4 (two data syncs per redb commit). With one data sync per commit, the group would be about 8.7 ms and the rule would give immediate. The doc states this in its caveats.
- Harnesses pin `SLICECACHE_DURABILITY=immediate` (12-05). With lazy now the default on both OSes, a test of the per-OS default must remove that pin.
- The macOS number (82.47 ms per group, about 20 ms per F_FULLFSYNC, four syncs per group) is much larger than the "about 21 ms per sync" figure in CONTEXT; the decision is the same.
- Both runs were at a Mac load of about 82, one run each.
- docs/durability.md (12-06) already links to docs/measurements/durability.md; the path matches.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: scripts/measure/fsync-bench.py (executable)
- FOUND: docs/measurements/durability.md
- FOUND: $HOME/slicecache-measure/durability/linux.txt and macos.txt
- FOUND: 3a0597e, d96d4ce in HEAD history
