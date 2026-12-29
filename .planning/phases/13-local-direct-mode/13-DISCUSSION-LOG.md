# Phase 13: Local Direct Mode - Discussion Log

> Audit trail only. Decisions are in 13-CONTEXT.md.

**Date:** 2026-12-28
**Areas discussed:** verify mode on a mismatch, verify sample size

## Verify mode on a mismatch

| Option | Description | Selected |
|---|---|---|
| Correct + report | Use the preprocessed result, remove the entry, count and log | |
| Report only | Count and log, still serve the direct hit | |
| Correct + turn direct off | As the first, and switch direct mode off after the first mismatch | |

**User's choice:** "check what sccache/ccache do in that case. They were field-tested."
**Notes:** ccache logs, removes the manifest and continues with the preprocessed key (correct result); stock sccache has no check. Recorded as D-03 (same as the first option, plus a counter).

## Verify sample size

| Option | Description | Selected |
|---|---|---|
| All hits | Verify every direct hit | ✓ |
| 1 in 10 | Sample 0.1 | |
| 1 in 100 | Sample 0.01 | |

**User's choice:** All hits.

## Claude's Discretion
- Setting names (`direct_mode`, `verify_direct`), counter names, pending-entry map shape, test layout.

## Deferred Ideas
- A sample fraction for verify mode in daily use.
