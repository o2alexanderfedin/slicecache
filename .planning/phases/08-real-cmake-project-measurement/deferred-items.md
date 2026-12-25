# Phase 8: deferred items (out of scope for the measurement plans)

## From 08-01

- **Flaky product test under load:** `crates/slicecache/tests/setup.rs` `cmake_uses_the_launcher_and_a_rebuild_gets_hits` failed once in `cargo test --workspace` on 2026-12-22 (load average about 50, the test ran over 60 s) with `not all misses put: ... "misses":3, ..., "puts":4`. It waits for `puts == misses`; here slicecache counted one put more than misses. A likely cause: a get that reaches the server while the store is still opening (the store opens lazily) is answered as a miss by sccache but not counted by slicecache. It passed 3 of 3 times alone right after, and in the earlier full run. No code of `crates/slicecache` changed in 08-01. Fix later: count a get during the store opening as a miss, or let the test accept `puts >= misses`.
  Resolved: (PR #97: a get answered as a miss while the store opens is now counted; unit test `a_get_before_a_slow_open_ends_is_counted_as_a_miss`)
- **Socket folder must be private:** with `SLICECACHE_SOCKET` in a 0755 folder, `HttpFrontend::bind` fails and `slicecache stats` does not work with the linked sccache server; the only sign is a warn line in the server log. A clear message on `slicecache stats` (or `chmod` of a folder that slicecache creates) would help users and scripts.
  Resolved: (PR #98: `slicecache stats`, `get` and `put` name the folder and say `chmod 700`; slicecache already creates its own folders with mode 0700)
- **Status:** resolved
