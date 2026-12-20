---
phase: 05-two-machine-lan-spike
verified: 2026-12-19
status: passed
score: 4/4 criteria met
---
# Phase 05: Verification

Checked by the session that built the phase, not by an independent verifier.

| # | Success criterion | Status | Evidence |
|---|---|---|---|
| 1 | A builds a commit, then B builds the same one | Met | `runs.jsonl`: `a-fill`, then 9 peer builds on B, all with exit code 0 |
| 2 | Bytes moved against the raw size of the entries | Met | 243 MB against 1,417 MB, in `05-01-SUMMARY.md` |
| 3 | Time of B against a cold and a local warm build, with hits | Met | The table in `05-01-SUMMARY.md` |
| 4 | The report says how the runs were controlled | Met | The section "How the runs were controlled" |

**Limits:** virtual machines and a virtual network, by the owner's choice. No cold page cache.
