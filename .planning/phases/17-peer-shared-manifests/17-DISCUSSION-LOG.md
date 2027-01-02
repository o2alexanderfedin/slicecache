# Phase 17: Peer-Shared Manifests - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2027-01-01
**Phase:** 17-peer-shared-manifests
**Mode:** `--auto` (the orchestrator said: do not ask the user; take the recommended option for each gray area)
**Areas discussed:** When to ask peers, Merge, Trust and crafted entries, Missing result after a direct hit, Cost of a peer ask, Settings, Stats, Proof on real builds

---

## When to ask peers

| Option | Description | Selected |
|--------|-------------|----------|
| Local miss only | Engine get path: local miss, then the Phase 14 peer find and copy | ✓ |
| Local miss and "changed" | Also ask peers when the local entry does not match; needs a peer-only get and a merge of the copy | |
| Push on put | Send new entries to peers | |

**Choice:** local miss only. `[auto] When to ask — Q: "On which direct gets are peers asked?" → Selected: "local miss only" (recommended default)`
**Notes:** Push is forbidden by the roadmap (criterion 2). "Changed" is deferred: it needs new engine API and the value is not measured yet.

## Merge

| Option | Description | Selected |
|--------|-------------|----------|
| Merge in the fork into the read entry | As stock sccache and ccache: add the new result to the entry that the lookup read; bounds of the fork ("start over") | ✓ |
| Merge in the storage writer | Read the stored entry, union, write; needs a local-only get that the `Cache` trait does not have | |
| Blind overwrite | Last writer wins (research: overwrite first) | |

**Choice:** merge in the fork. `[auto] Merge — Q: "Where do received and local results merge?" → Selected: "in the fork, into the read entry" (recommended default)`
**Notes:** Needs the storage to accept more than one result (review 13 IN-04 changes), which is safe only with the missing-result rule below.

## Trust and crafted entries

| Option | Description | Selected |
|--------|-------------|----------|
| Structural checks + group-key trust for meaning, documented | Each crafted case is a miss or a verified preprocess; a well-formed wrong entry has the same power as a wrong result entry today; docs say so until TRUST-01 | ✓ |
| Verify every peer entry on first use | Needs the origin of an entry; costs the preprocess that criterion 1 wants to skip | |
| No sharing until TRUST-01 | Against PEER-04 | |

**Choice:** structural checks + documented group-key trust. `[auto] Trust — Q: "How far is a peer entry trusted?" → Selected: "structural checks, trust by group key, docs note" (recommended default)`

## Missing result after a direct hit

| Option | Description | Selected |
|--------|-------------|----------|
| Preprocess, store under the preprocessed key | For all direct entries | ✓ |
| Compile and store under the entry's result key (today) | Safe only when the key is trusted; a crafted key poisons another compile's result | |
| Preprocess only for entries from peers | The store does not keep the origin of an entry | |

**Choice:** preprocess for all. `[auto] Missing result — Q: "What does a direct hit do when its result is gone?" → Selected: "preprocess, store under the preprocessed key" (recommended default)`

## Cost of a peer ask

| Option | Description | Selected |
|--------|-------------|----------|
| Serial, bounded by Phase 14 deadlines and breaker | Virtual-clock test with a 900 ms peer | ✓ |
| Preprocess in parallel with the ask | Pitfall 15 item 1; more fork code | |

**Choice:** serial. `[auto] Cost — Q: "Does the preprocess wait for the peer ask?" → Selected: "serial, bounded" (recommended default)`

## Settings

| Option | Description | Selected |
|--------|-------------|----------|
| No new setting | `direct_mode = false` is the off switch (Phase 14 rule) | ✓ |
| A `peer_direct` setting | Public contract; can be added later | |

**Choice:** no new setting. `[auto] Settings — Q: "Is sharing of direct entries a setting?" → Selected: "no new setting" (recommended default)`

## Stats

**Choice:** two new counters, "direct entries from peers" and "direct entries refused", in both stats outputs. `[auto] Stats → Selected: "two counters, Phase 13 pattern" (recommended default)`

## Proof on real builds

| Option | Description | Selected |
|--------|-------------|----------|
| Counts on a two-machine abseil build (OrbStack), then verify on B | No timing needed for the criteria | ✓ |
| Timed A/B pair of B's cold build | Costs build time; not needed by a criterion | |

**Choice:** counts, with verify on B. `[auto] Proof → Selected: "counts on cmake-peer.sh peer, verify on B" (recommended default)`

## Claude's Discretion

- Counter and log line names, plan order, test layout, where the offer-length limit lives, whether D-09 reuses the verify path of the fork.

## Deferred Ideas

- Peer ask on "changed"; parallel preprocess and negative memo; verify by sample of peer entries; signed entries (TRUST-01).
