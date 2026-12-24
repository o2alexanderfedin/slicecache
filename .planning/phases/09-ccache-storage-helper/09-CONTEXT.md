# Phase 9: ccache Storage Helper - Context

**Gathered:** 2026-12-21
**Status:** Ready for planning (C9-01, C9-02 and C9-15: owner decision 2026-12-22, as recommended)

<domain>
## Phase Boundary

A user of ccache 4.13 or later points ccache at slicecache with one setup command (`slicecache setup --ccache`). ccache entries go to the same store with ccache compression off, and other folders and peers get them from the cache (CCH-01 to CCH-05). The spike (CCH-01) is done: `09-SPIKE.md` has the runs with real ccache 4.14.3 and the written decision. This phase builds the CRSH codec and server (CCH-02), the helper that reaches the store only through the lease owner (CCH-03), setup and install (CCH-04), and the real ccache test and measurement with the CMEAS script (CCH-05).

Not in this phase: the C/C++ basedir, root detection and `-ffile-prefix-map` (Phase 6), the launcher env file itself (Phase 7), the CMEAS script itself (Phase 8), the full fault matrix on both paths and the user docs (Phase 10), CUDA (deferred by the owner), a `crsh:` URL served by the store owner (deferred, below).

</domain>

<decisions>
## Implementation Decisions

### URL form and who hosts the store (owner decision 2026-12-22)
- **C9-01:** Setup writes the helper form: `slicecache://local helper=<absolute path of ccache-storage-slicecache> @config=<abs config path> @store=<abs store path>`, all paths percent-encoded (a raw space splits the value, spike X11b). Not `crsh:`. Cost: with the helper form a missing or dangling helper is a build error (X1c, X1d); only `crsh:` makes it a miss. Setup makes it rare (C9-14 guard, C9-16), not impossible: shells already open and IDE or CI settings that copied the variables still fail. — Evidence: X1a, X1b, X7, X11, X12. **Reversibility:** costly — the line goes into user env files and CI images, and the release packages must ship the helper. Owner decision 2026-12-22: as written. A missing helper that fails the build is a documented limit of v1.1 (owner decision D-08 of 2026-12-22, which follows from this one).
- **C9-02:** The helper never opens the store. It talks to the process that owns the store lease (the linked sccache server or `slicecache daemon`). When no owner answers, the helper starts the linked `<programs>/sccache --start-server` with a clean environment (`SLICECACHE_CONFIG` and `SLICECACHE_STORE` from the attributes, no other `SLICECACHE_*` or `SCCACHE_*` value from the ccache environment, `SCCACHE_IDLE_TIMEOUT=0`), waits within its `get` deadline, and answers `err` if the owner is still not there. — **Reversibility:** costly — it decides whether ccache-only users get a cache after a reboot or an idle exit, and what a fault looks like. Owner decision 2026-12-22: as written (the alternatives were `crsh:` served by the owner with no auto-start, a helper with no auto-start, and a login service for `slicecache daemon`). **Amended 2026-12-23 (quick task 20261223-audit-fixes, audit gap 3):** the server also gets the sharing settings from the ccache environment (`SLICECACHE_GROUP_KEY`, `SLICECACHE_PEERS`, `SLICECACHE_PEER_PORT`, `SLICECACHE_MDNS`, `SLICECACHE_MAX_STORE_BYTES`; the list is `config::SERVER_SETTINGS`). Without them, a user who shares only through the environment got a server that did not share. `SLICECACHE_SOCKET`, `SLICECACHE_MAX_ENTRY_BYTES`, `SLICECACHE_PROJECT_ROOT` and all `SCCACHE_*` and `CRSH_*` values stay out.
- **C9-03:** The store identity is in the URL (`@config` and `@store`, the values that setup resolved; the store can come from `SLICECACHE_STORE` or the config file), never only in the environment. ccache names the endpoint from the URL and the attributes only, so two stores or two test sandboxes get two helpers; the helper keeps the environment of the first ccache process that spawned it (X7, X10).

### Protocol answers (from the spike)
- **C9-04:** A `get` miss is `noop`; never `ok` with zero bytes (X2 `empty_get` counts as `remote_storage_error`).
- **C9-05:** `put` replaces the stored value and answers `ok`. With `overwrite=0` and the key present, answer `noop`. ccache sends `overwrite=1` on every normal `put`, and rewrites manifests with other bytes (X4a).
- **C9-06:** The greeting lists capabilities `0x00 0x01 0x02`. `0x00` is required (X8). `exists` is used only before a reshare `put` (X4b). `info` is asked only when the ccache log is on; it gives `slicecache <version>` and short diagnostics (owner reached or not, config path).
- **C9-07:** Owner not reachable or a store fault: answer `err` with a short text at once. ccache then marks the backend failed for the rest of that ccache process (one compile), skips the `put` of that compile, and compiles (X2, X6). The next compile tries again.
- **C9-08:** The helper has its own deadlines, below the 10 s ccache `data-timeout` for **both** `get` and `put` (X3: `data-timeout` also limits the answer to a `put`; the 30 s `put` deadline in research B2 does not fit ccache defaults). Constants: about 5 s for `get`, about 8 s for `put`; the planner may tune them with tests.
- **C9-09:** A key longer than 255 bytes, or a value over the size limit, is refused with `err`; the size check runs before the value is read into memory (CCH-02).
- **C9-10:** `stop` answers `ok` and ends the helper at once (spec). The helper never forwards `stop` to the store owner.

- **C9-02b:** Keeping the owner up: only sccache compile requests reset the sccache idle timer, so CRSH traffic does not. A server that the helper starts has `SCCACHE_IDLE_TIMEOUT=0`. A server that a cargo build started with the default 600 s can exit during a ccache-only build; the helper starts it again, and the gap is a few misses, never a failed compile.

### Helper start and life
- **C9-11:** The helper binds `CRSH_IPC_ENDPOINT` first (umask 077; remove a stale socket file first, X5e), before it reads the config or reaches the owner. It never exits because the owner is down. It exits with an error code only if the bind fails (spec). A helper that does not bind costs 10 s per compile (X2 `exit_at_start`).
- **C9-12:** The helper follows `CRSH_IDLE_TIMEOUT` (0 = never). Setup does not write `idle-timeout` (ccache default 10 min). If a later change writes it, it must carry a unit (`0s`): `idle-timeout=0` is a ccache config error and a build error (X5b).
- **C9-13:** ccache spawns one helper per endpoint with a lock (X5c: 12 parallel compiles, 1 helper). The helper must serve many connections at the same time; a slow `put` must not block a `get`.

### Setup and install
- **C9-14:** `slicecache setup --ccache` writes its lines into the Phase 7 env file under their own marker comment, all three inside one guard `if [ -x '<helper>' ]; then ... fi`: `CCACHE_REMOTE_STORAGE='<C9-01 URL>'`, `CCACHE_REMOTE_ONLY=1` (C9-15), `CCACHE_NOCOMPRESS=1`. One guard for all three, because `CCACHE_REMOTE_ONLY=1` with no remote storage caches nothing (X12). X11 shows ccache takes all three from the environment with an empty `ccache.conf`. Setup does not edit `ccache.conf`. These names go on the exclusion list of the Phase 7 `CCACHE_*` conflict check.
- **C9-15:** `remote_only = true` (one copy, in the slicecache store). With `false` a fault still gives local hits (X9), but each entry is stored twice. — **Reversibility:** cheap in code, but it sets what users expect from a fault and changes the CMEAS disk numbers. Owner decision 2026-12-22: `true`.
- **C9-16:** Before it writes, setup checks: `ccache --version` is 4.13 or later (else refuse with a message), the helper file exists and is executable. A missing or dangling helper is a build error for every spelling (X1c, X1d, X1d3), so `setup --off` removes the ccache lines, and the helper stays on disk next to `sccache` (same rule as Phase 7 for `sccache`).
- **C9-17:** `install.sh`, the release packages and `setup` install `ccache-storage-slicecache` next to `sccache` in the programs folder, and after they replace it they run `ccache --stop-storage-helpers` (best effort, short timeout, only when ccache is on `PATH`). Reason: the endpoint does not depend on the helper path, so an old helper process keeps serving after an upgrade until its idle exit (X10).

### Decided autonomously
- [Helper to owner] Q: "Which channel between the helper and the store owner?" → Selected: "CRSH frames on a second socket of the store owner, from the same codec crate; not the HTTP `/entry` route" — owner decision "no HTTP"; both ends ship in the same release, so the channel can change later with no user step.
- [Codec] Q: "Where does the codec live?" → Selected: "A new library crate (`slicecache-crsh`) with the codec and a server over `Arc<dyn Cache>`, with no dependency on SliceFS, libp2p or redb; the helper and the owner both use it" — project rule: reusable parts go into small crates with stable traits.
- [Codec] Q: "Byte order?" → Selected: "Host byte order (`from_ne_bytes`/`to_ne_bytes`), as the spec says" — spec text.
- [Owner] Q: "What does the owner do with `stop` on its CRSH socket?" → Selected: "Answer `ok`, close that connection, keep running; the owner serves many tools and must not exit on a ccache command" — only reachable if a user points `crsh:` at it; the helper never forwards `stop`.
- [Faults] Q: "Remember an owner fault in the helper?" → Selected: "Yes: after an owner timeout, answer `err` at once for a short time (about 2 s) before trying the owner again, with the `Clock` trait so tests use a virtual clock" — each compile is a new ccache process and would pay the full deadline again (X3).
- [Faults] Q: "`err` or `noop` when the owner is down?" → Selected: "`err`" — one fast failure per compile, ccache skips the `put`; `noop` would make ccache send a `put` that also fails. Counted as `remote_storage_error` in `ccache -s`, which is honest.
- [Store key] Q: "How is the ccache key stored?" → Selected: "Namespace `ccache`, key as lowercase hex of the binary key (keys are 20 bytes in 4.14, X1a)" — internal, one function.
- [remove] Q: "What does `remove` do?" → Selected: "Remove the index entry if the store can; else answer `noop`" — spec allows `noop`; ccache only removes in rare paths.
- [Logging] Q: "Where does the helper log?" → Selected: "A log file in the slicecache state folder (ccache gives the helper `/dev/null` for stdio, X5f); one line per fault, not per request" — internal.
- [Version floor] Q: "ccache 4.13 or 4.14?" → Selected: "4.13 floor (helpers exist); `exists` and `info` are extras that 4.13 does not ask. The v4.13 spec has the same greeting frame but defines only `0x00`; that 4.13 accepts a list with `0x01 0x02` is not verified, so the CI job runs one 4.13 test (fallback if 4.13 rejects it: list `0x00` only and lose `exists` and `info`; the helper cannot see the ccache version)" — a later raise of the floor is one constant.
- [Tests] Q: "How do tests stay isolated?" → Selected: "Each test gets its own `@config` path, so its own endpoint and helper (X7); its own `CCACHE_DIR`, `CCACHE_CONFIGPATH`, `CCACHE_LOGFILE`; teardown runs `ccache --stop-storage-helpers` with the test config and stops the sccache server; no test reaches port 4226 or the user's ccache folders" — HARN-01/HARN-02 rules of Phase 6.
- [Tests] Q: "Which spike runs become regression tests with real ccache?" → Selected: "Missing helper path (X1d), helper that exits at start (X2), owner down (`err`, build succeeds fast), owner slow (`get` gives up before 10 s), `put` replace of a manifest (X4a), 12 parallel compiles with one helper (X5c)" — test code only; Phase 10 adds the full matrix.

### Claude's Discretion
- Names of the crate, types and functions; the exact deadline constants within C9-08; the path of the owner's second socket (derived from `config.socket`, inside the 104-byte `sun_path` limit of macOS); the text of `err` messages (at most 255 bytes, no secrets).

</decisions>

<specifics>
## Specific Ideas

- The spike's fake helper (`09-SPIKE.md`, Appendix A) is a reference for the frame layouts and a quick way to check ccache behavior again after a ccache upgrade.
- `ccache -s` shows `remote_storage_error`, `remote_storage_timeout`, `remote_storage_read_hit` and `remote_storage_write`; the CMEAS report for the ccache path reads these.
- Research references: `.planning/research/SUMMARY.md` (Phases B0 to B4, Conflict 1), `STACK.md` section 3, `PITFALLS.md` Pitfall 4 and the E8 to E11 runs, `ARCHITECTURE.md` Path B.

</specifics>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Spike and protocol
- `.planning/phases/09-ccache-storage-helper/09-SPIKE.md` — the runs, raw observations and the written decision (CCH-01)
- ccache `doc/remote_storage_helper_spec.md` at tag `v4.14.3` (GitHub `ccache/ccache`) — the protocol v1 frames, startup variables, capabilities
- ccache `src/ccache/storage/storage.cpp` and `src/ccache/storage/remote/helper.cpp` at `v4.14.3` — spawn, lock, failure marking, overwrite and `exists` use

### Requirements and roadmap
- `.planning/REQUIREMENTS.md` — CCH-01 to CCH-05
- `.planning/ROADMAP.md` — Phase 9 goal, success criteria and notes

### Earlier phases
- `.planning/phases/07-c-c-launcher-setup/07-CONTEXT.md` — env file, marker comments, `--off` rules, the `CCACHE_*` conflict check and its exclusion list
- `.planning/phases/06-c-c-through-the-linked-sccache/06-CONTEXT.md` — test isolation rules (HARN-01, HARN-02)

### Research
- `.planning/research/SUMMARY.md` — Phases B0 to B4, Conflict 1 (who hosts the CRSH server)
- `.planning/research/PITFALLS.md` — Pitfall 4 (helper must exist, start fast, never die at start), E8 to E11

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/slicecache/src/sccache_main.rs`: `server_socket()` (one sccache server per store, socket under `/tmp/slicecache-<uid>`), `open()` (the server takes the store lease and serves `HttpFrontend` on `config.socket`), `SCCACHE_IDLE_TIMEOUT=0` when sharing is on.
- `crates/slicecache/src/late_cache.rs`: the cache that opens late and reports a fault; the model for "a fault is a miss".
- `crates/slicecache/src/client.rs`: the CLI client of the owner's socket; the model for a small client with deadlines.
- `crates/slicecache/src/setup.rs` (+ the Phase 7 launcher module): `install()`, `write()`, the marker model, refusals before the first change.
- `crates/slicecache-api`: the `Frontend` and `Cache` traits; the new CRSH server is one more `Frontend`.

### Established Patterns
- One owner of the store lease; every front end talks to the owner and never opens the store.
- Each part is a trait, injected by one composition root; tests use in-memory parts and a virtual clock.
- Setup refuses before the first change; `--off` keeps the programs and the store.

### Integration Points
- The store owner (sccache server and `slicecache daemon`) binds one more socket for CRSH frames.
- `crates/slicecache/src/bin/` gets `ccache-storage-slicecache` (a short composition root).
- `install.sh`, `release.yml` and `setup::install()` add the helper next to `sccache`.
- The CMEAS script of Phase 8 gets a ccache run (`ccache -s` remote counters).

</code_context>

<deferred>
## Deferred Ideas

- `crsh:<owner socket>` as a second URL form for users who keep `slicecache daemon` running (the owner-side CRSH server already exists after this phase; the open point is what `stop` and a missing listener mean for those users).
- A login service (launchd, systemd user unit) that keeps the store owner up.
- `remote_only = false` as a setup option, if the owner wants local fallback copies.
- Writing the settings into `ccache.conf` for IDE builds that do not read the shell profile (Phase 10 documents the limit).
- A version attribute in the URL (`@v=<version>`) to force a new helper after an upgrade, in place of `--stop-storage-helpers`.

</deferred>

---

*Phase: 09-ccache-storage-helper*
*Context gathered: 2026-12-21*

## Phase 8 result

- C/C++ store, one build: 0.205 to 0.225 of plain entry bytes (abseil, GCC and Apple clang), 0.185 (clang2rust); Rust 0.19 (Phase 5 fill). Most of it is zstd: against per-file zstd-1, baseline/disk is 0.76 (GCC) and 0.84 (Apple clang) for abseil, 1.12 for clang2rust.
- Chunk dedup pays across versions: a header change added about half the bytes of the baseline; after 4 commits baseline/disk is 0.89 (GCC), 0.97 (Apple clang), 1.13 (clang2rust).
- Second folder 439 of 439 (abseil, both platforms); peer: 439 of 439 hits, 0.16 of entry bytes over the network, 0 bad chunks (Rust: 0.17).
- Recommendation: finish Phase 9 as planned, no larger; its value is the second folder and the peer for ccache users, not disk or speed. 09-06 can use abseil only. Owner decides. Report: [docs/measurements/cmake-front.md](../../../docs/measurements/cmake-front.md#phase-9-verdict).
