# Phase 15 Discussion Log

**Date:** 2026-12-31. **Mode:** autonomous smart discuss.

All questions were reversible technical choices (measurement design, and code changes only where a measured cause shows). No question was a product preference or hard to reverse, so no question was asked. The decisions are in 15-CONTEXT.md under "Decided autonomously".

Main input: the Phase 11 profile (`docs/measurements/profile.md`): the abseil verdict "one pair cannot tell", the cache-write sync as the wall-time candidate, and MEAS-04 (source hashing 0.7 ms, extern hashing 34 ms, dep-info run 268 ms per warm hit), which shows that input hashing is not a real cost.
