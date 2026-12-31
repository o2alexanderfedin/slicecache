# Phase 14: Peer Fetch Path - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-29
**Phase:** 14-peer-fetch-path
**Areas discussed:** Peer hit before the sync, Deadline settings, Circuit breaker, Stats

---

## Peer hit before the sync (immediate mode)

| Option | Description | Selected |
|--------|-------------|----------|
| Lazy mode only | Immediate mode stays "durable before use" for copies too; less code; ~100 ms wait stays | |
| Both modes | Immediate mode gives the copy at once and commits it in the background; a crash loses only the copy | ✓ |
| You decide | Claude picks | |

**User's choice:** Both modes

---

## Deadline settings

| Option | Description | Selected |
|--------|-------------|----------|
| Fixed values (Recommended) | No new settings; adaptive per peer with floor and ceiling | ✓ |
| Config keys | Floor, ceiling, fault count and skip time as settings with docs | |

**User's choice:** Fixed values

---

## Circuit breaker

| Option | Description | Selected |
|--------|-------------|----------|
| After 3 faults in a row | A hiccup keeps the peer; a frozen peer costs its short deadline up to 3 times; growing skip time | ✓ |
| After 1 fault, as today | A frozen peer costs its deadline one time; a hiccup loses hits for the skip time; growing skip time | |
| You decide | Claude picks | |

**User's choice:** After 3 faults in a row

---

## Stats

| Option | Description | Selected |
|--------|-------------|----------|
| Log only | Stats stay short; faults only in the log | |
| Add stats lines | New counter lines, as phase 13 did for direct mode | ✓ |
| You decide | Claude picks | |

**User's choice:** Add stats lines

## Decided autonomously

[auto] [Chunks already here] — Q: "How does a copy use a chunk that is in the store already, without a second write?" → Selected: "SliceFS v2.9.2 API: presence check and link by id when no collection runs; today's read and put while one runs; epoch check refuses a copy that a new collection overlaps" (reversible technical — decided autonomously: local to the adapter and fetch.rs)
[auto] [Hash once] — Q: "How is a fetched chunk checked by its hash one time only?" → Selected: "one hash on our side before the chunk is part of the blob; no second read after the copy; a remaining hash inside SliceFS put becomes a SliceFS follow-up issue" (reversible technical — decided autonomously: one function)
[auto] [Copy deadline] — Q: "How long may one peer take to send its chunks?" → Selected: "a deadline per fetch call, adapted per peer, with floor and ceiling; COPY_WAIT stays the cap of the get" (reversible technical — decided autonomously: constants in fetch.rs)
[auto] [Next peer] — Q: "What happens when a copy from one peer breaks off?" → Selected: "go on with the next peer that offered the entry, keep the chunks already in the writer" (reversible technical — decided autonomously: loop change)
[auto] [Bound] — Q: "What exact bound does the verifier test?" → Selected: "find deadline per frozen peer (parallel finds), fetch deadline per frozen copy, COPY_WAIT in total, nothing after a breaker trip" (reversible technical — decided autonomously: test statement)
[auto] [Peer health part] — Q: "Where does the per-peer state live?" → Selected: "PeerHealth in slicecache-core on the injected Clock, replacing Resting" (reversible technical — decided autonomously: internal type)
[auto] [Tests] — Q: "How are the criteria shown?" → Selected: "virtual-clock tests in tests/engine.rs, incl. a copy with a collection that runs and an immediate-mode copy before its sync" (reversible technical — decided autonomously: test layout)
[auto] [Direct namespace] — Q: "Does a miss in the sccache-direct namespace ask peers?" → Selected: "No; regression test only (LocalDirect already keeps it local)" (reversible technical — decided autonomously: test only)

## Claude's Discretion

- Floor, ceiling and multiplier of the adaptive deadlines; growth and cap of the skip time; wording of the new stats lines.

## Deferred Ideas

- `wire.rs` first chunk batch with the find answer (protocol change, needs two-machine measurement).
- SliceFS "keep by id" call (issue at o2alexanderfedin/slicefs if needed).
