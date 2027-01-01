---
phase: 16-direct-mode-default-and-speed-matrix
plan: 06
subsystem: docs
tags: [direct-mode, docs, release-notes, upgrade]
status: complete
requires: [16-04]
provides:
  - "docs/cpp.md: direct mode on by default, the off switch, the upgrade part"
  - "16-RELEASE-NOTES.md: the release text with Before you upgrade (D11) and #170"
affects: [16-09, release]
tech-stack:
  added: []
  patterns: []
key-files:
  created:
    - .planning/phases/16-direct-mode-default-and-speed-matrix/16-RELEASE-NOTES.md
  modified:
    - docs/cpp.md
decisions:
  - "The upgrade text says the C/C++ cache starts empty one time also for users who had direct mode on in 0.7.0: the gap round raised the direct entry format to 7 and changed the -dI digest in the result key (line numbers, not byte offsets)"
  - "The docs name the refusals that stay: -Xarch_<arch> (rule flag) and the googletest __has_include alias (rule probe); literal probes keep direct mode"
  - "The release notes keep the open known issues of v0.7.0 (#157, #164, #165) beside #170"
metrics:
  duration: "about 25 min"
  completed: 2027-01-01
actuals:
  tokens: 4000
  tasks: 2
  commits: 2
plan_head_before: 80ef3caaa3a33574f5a953195ab675ec44d7b1de
plan_head_after: 8474ad27dabbe2f8e8f85d1013f2031b9339fc3e
---

# Phase 16 Plan 06: direct mode docs and release notes Summary

docs/cpp.md now says direct mode is on by default (off with `direct_mode = false` or `SLICECACHE_DIRECT_MODE=false`). It has an upgrade part: the cache starts empty one time, all machines of a group change at the same time, and running servers restart. The release notes text has the three D11 items and #170.

## Precondition

The plan names `profile-16`. The verify verdicts that pass are in `profile-16c` (16-04-SUMMARY, 16-04c). `tail -n 1 $HOME/slicecache-measure/profile-16c/c-{sqlite,abseil,clang2rust}/verify-verdict.txt` printed `verify: pass` three times.

## Tasks

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | docs/cpp.md for the new default | 95b2106 | docs/cpp.md |
| 2 | the release notes text | 8474ad2 | 16-RELEASE-NOTES.md |

Acceptance: "It is off by default" 0, "a later release turns direct mode on by default" 0, "With direct mode off (the default)" 0, `direct_mode = false` 2, the upgrade heading 1, `SLICECACHE_DIRECT_MODE=false` 1, "same time" 2 (docs/cpp.md). Release notes: `## Before you upgrade` 1, "same time" 1, #170 1, `direct_mode = false` 1, `stop-server` 1, no name of the private project. Verify totals in the notes: 94+94 + 175+175 + 111+107 = 756 checks, 0 mismatches.

## Deviations from Plan

1. **[Rule 1 - Bug] No exemption for users who had direct mode on.** The plan said the cache starts empty "not when direct mode was on already". Fix commit ae5f331 raised the direct entry format from 6 to 7. It also changed the `-dI` line digest in the result key from byte offsets to line numbers. So a 0.7.0 user with direct mode on also has a cold cache one time. The upgrade part and the release notes say this. (Task 1, 2)
2. **[Orchestrator] Gap round facts in the docs.** The orchestrator asked for these facts. `-dynamic` is now on the allow list (an exact match, not `-dynamiclib`). `-Xarch_<arch>` is given as a refused flag. The googletest `__has_include` alias is given as an example of the probe rule: such a compile runs the preprocessor and gets a correct result. The release notes also have a `## Fixes` part: the second-folder result key, and `-dynamic`. (Task 1, 2)
3. **[Rule 2] The verify mode setting text.** The old text was "together with direct mode". It now says that verify mode needs direct mode, which is on by default. (Task 1)
4. **[Rule 2] Older releases.** The text "the old release reads this setting too" is true only for 0.7.0. Release 0.6.0 refuses unknown config keys (`deny_unknown_fields`), and it shares no C/C++ keys with 0.7.0 or later in any case. The text now says so. (Task 1)
5. **Known issues.** The open v0.7.0 issues #157, #164 and #165 stay in the notes, beside #170. (Task 2)

Line 278 ("This release changes the format of the stored C/C++ entries ...") stays as it is, as the plan says.

## Requirements

DIR-02 is not marked complete here. It needs the code switch of plan 16-05, and that switch was not on the branch when this plan ended.

## Known Stubs

None. The release notes leave space for one speed line, which plan 16-09 adds (as the plan says).

## Self-Check: PASSED

- FOUND: docs/cpp.md, 16-RELEASE-NOTES.md
- FOUND: 95b2106, 8474ad2 (ancestors of HEAD)
