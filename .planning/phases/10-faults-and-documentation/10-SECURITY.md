---
phase: "10"
slug: "faults-and-documentation"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-24"
---

# Phase 10 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.
> Retroactive audit (State B) at `origin/develop` 9088a6b. Register from the `<threat_model>`
> blocks of 10-01, 10-02 and 10-03 (authored at plan time). The SUMMARY files have no threat flags.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| test process → other processes | the fault tests send kill -9, kill -STOP and kill -CONT to a server, a store owner or a helper that they find by a socket path | signals |
| test sandbox → user's caches | the linked sccache, slicecache and ccache could reach the user's server, config, ccache folder or store if the environment leaked | cache entries, config |
| ccache → helper → store owner | the helper takes frames from ccache and talks to the owner; a fault must give `err`, never a wrong value | object bytes |
| repo → public readers | `README.md` and `docs/` are public on GitHub; history keeps every commit | text, measurement numbers |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-10-01 | Tampering | `pid_on` and kills in `tests/cpp_faults.rs` | medium | mitigate | `pid_on` asserts a `/tmp` path with `/slc-` (`tests/common/cpp.rs:280-283`) and refuses the test's own PID (`:302`); each kill goes to that PID only; no `pkill`/`pgrep`/`killall`. The check is a path pattern; every caller builds the path from `cache.store()` of its own sandbox | closed |
| T-10-02 | Denial of service | process left paused by `Paused` | medium | mitigate | `Drop for Paused` sends kill -CONT (`cpp.rs:386-391`); declared after the sandboxes, so it drops first, also on a panic (no `panic = "abort"`); sandbox teardown runs `--stop-server` (`cpp.rs:244`, `:257-261`) | closed |
| T-10-03 | Information disclosure | user's sccache (port 4226), config, `~/Library/Caches` | high | mitigate | `CppSandbox::command` clears the environment and sets HOME, XDG folders, `SLICECACHE_STORE`, `SLICECACHE_CONFIG`, `SCCACHE_DIR`, `SCCACHE_CONF`, `TMPDIR` to sandbox paths (`cpp.rs:73-92`); `wait_for`/`wait_at_least` assert `--show-stats` names the sandbox store (`:116-118`, `:132-134`); the linked sccache always sets `SCCACHE_SERVER_UDS`, so never port 4226 (`src/sccache_main.rs:48-51`); `Client::command` also clears the environment (`tests/common/mod.rs:123-138`) | closed |
| T-10-04 | Denial of service | a fault test that hangs CI | low | mitigate | `make` killed after 120 s (`cpp.rs:355-364`); `poll` has a limit (`:329-335`); waits stop after 200 × 50 ms; the put loop stops at 60 s (`ccache_faults.rs:261`); the paused-peer test pauses machine one and compiles through machine two (D-06). Residual: some `.output()` calls and two lock waits have no limit (CI job timeout still applies) | closed |
| T-10-SC (10-01) | Tampering | cargo dependencies | low | accept | AR-10-01 | closed |
| T-10-05 | Information disclosure | `docs/cpp.md`, `README.md` (owner's private project) | high | mitigate | no private project name in either file (grep); numbers trace to published measurement pages; the 10-02 verify line passes again at this head | closed |
| T-10-06 | Repudiation | docs that promise behavior the code lacks | medium | mitigate | each time in the docs matches its constant (`late_cache.rs:14,16`, `slicecache-core/src/fetch.rs:16,20,24`, `ccache_helper/owner.rs:19,21,24`); quoted setup texts are in `setup.rs` and `setup/ccache.rs`. The audit found one omission: the 30 s `LATE_OWNER_MEMORY` (added after the phase) was not on the page. Fixed in this audit: `docs/cpp.md` "No store" now names it, for a server that ran before the request (a server that the request started gets the 2 s `FAULT_MEMORY`) | closed |
| T-10-SC (10-02) | Tampering | package installs | low | accept | AR-10-02 | closed |
| T-10-07 | Tampering | kill of a helper in `tests/ccache_faults.rs` | high | mitigate | endpoint and PID come from the helper's own log line in the sandbox (`ccache_faults.rs:147-149`, `:359-368`); the endpoint is asserted inside the sandbox (`:385`); PID from `pid_on` by socket path, asserted equal to the logged PID and not the owner (`:387-388`); no search by program name | closed |
| T-10-08 | Denial of service | an owner left paused | medium | mitigate | same `Paused` guard, declared after the sandbox (`ccache_faults.rs:208`, `:253`) and dropped explicitly (`:218`, `:281`) | closed |
| T-10-09 | Information disclosure | user's ccache folders and helpers | high | mitigate | `with_ccache()` sets own `CCACHE_DIR` and `CCACHE_CONFIGPATH` (`cpp.rs:48-54`); the URL uses the sandbox config and store (`cpp.rs:188-194`, `:405-411`); teardown runs `ccache --stop-storage-helpers` with the sandbox environment (`cpp.rs:238-243`). `XDG_RUNTIME_DIR` is set in the test's `sandbox()` (`ccache_faults.rs:43-45`), not in `with_ccache()` | closed |
| T-10-10 | Tampering | a cut or wrong answer of the helper during a fault | high | mitigate | all 7 tests compare objects byte for byte (`ccache_faults.rs:107-126`, `:142`, `:274`, `:341`, `:391`, `:479`). The reference is ccache with no remote storage, its own folder and `CCACHE_RECACHE` (`:93-103`), so it never reaches slicecache | closed |
| T-10-11 | Information disclosure | `docs/cpp.md`, `README.md` | high | mitigate | same as T-10-05 | closed |
| T-10-SC (10-03) | Tampering | cargo dependencies | low | accept | AR-10-03 | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-10-01 | T-10-SC (10-01) | No new dependency: no 10-01 commit changes a `Cargo.toml` or `Cargo.lock` (the plan's verify line checks `Cargo.lock`) | plan 10-01 threat model | 2026-12-24 |
| AR-10-02 | T-10-SC (10-02) | Documentation only (`README.md`, `docs/cpp.md`); no dependency change | plan 10-02 threat model | 2026-12-24 |
| AR-10-03 | T-10-SC (10-03) | No new dependency: no 10-03 commit changes a `Cargo.toml` or `Cargo.lock` | plan 10-03 threat model | 2026-12-24 |

*Accepted risks do not resurface in future audit runs.*

### Informational (non-blocking)

- README history: commit f81903f added and ad3cda8 removed a README line with a private project anchor. The same name and numbers are on the published page `docs/measurements/cmake-front.md`, so D-15 holds.

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-24 | 14 | 14 | 0 | gsd-security-auditor (retroactive, ASVS L1) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-24
