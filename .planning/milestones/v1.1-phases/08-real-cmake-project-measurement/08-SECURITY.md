---
phase: "08"
slug: "real-cmake-project-measurement"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-24"
---

# Phase 08 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.
> Retroactive audit (State B). The register comes from the `<threat_model>` blocks of
> 08-01, 08-02 and 08-03-PLAN.md (register authored at plan time). ASVS level 1, block on high:
> each mitigation was checked by reading the script source; the guards of T-08-01, T-08-04 and
> T-08-07 are now also checked by tests.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| script → owner's caches and repos | The Mac holds the owner's live slicecache store, ccache, sccache aged cache and the private clang2rust repo | file deletes and writes; private source |
| network → WORK | abseil and googletest are cloned from GitHub; their CMake code runs | third-party code (pinned commits) |
| WORK → public repo | rows and the report go into the public slicecache repo | measurement numbers; must not hold private paths, file names or SHAs |
| Mac → OrbStack machines | the driver runs commands, also with sudo, inside the machines | commands, programs |
| group key → files | the key lets any holder join the cache group | secret (64 hex) |
| apt.llvm.org → machines | third-party package source (only under D-28) | packages |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-08-01 | Tampering | cmake-front.sh `rm -rf` and builds | high | mitigate | `cmake-front.sh:77-96` refuses WORK = `/`, = HOME, in the repo or its main checkout, and in or around `~/projects/clang2rust`, `~/Library/Caches`, `~/.local/share/slicecache`, `~/.cache`, `~/.ccache`, `~/.cargo`; `safe_rm` (`:100-110`) deletes only strict descendants of WORK. Test: `cmake_front_refuses_a_work_folder_of_the_owner` (baseline_cli.rs) | closed |
| T-08-02 | Tampering / Info disclosure | owner's caches | high | mitigate | `cmake-front.sh:141-154` unsets every inherited `SCCACHE_*`, `CCACHE_*`, `SLICECACHE_*`, launcher and `CARGO_TARGET_DIR` variable, sets `RUSTC_WRAPPER=` and own store, socket, config and `SCCACHE_DIR` in WORK; each configure names its launcher (`:454`). The script never starts, checks or stops port 4226 (header `:46`). The plan's "nothing listens on 4226" check was a manual verify step, not a script check | closed |
| T-08-03 | Tampering | third-party CMake code | low | accept | see Accepted Risks AR-08-01 | closed |
| T-08-04 | Tampering | clang2rust configure | high | mitigate | `git clone -q --no-hardlinks` into WORK (`cmake-front.sh:401`); WORK inside the owner tree refused (`:90-95`, tested). The `git status --porcelain` before/after compare was a manual verify step of 08-02 | closed |
| T-08-05 | Information disclosure | committed rows and report | high | mitigate | `PUBLIC=0` for the private project: rows hold no SHA, logs in `WORK/private` (`:256`, `:407-412`, `:432`); the row writer replaces WORK and HOME and refuses a row with `/Users/` or `/home/` (`:812-816`). Committed records checked by gsd-verifier (no `/Users/` path, `commit` null) | closed |
| T-08-06 | Tampering | owner's ccache and live store | high | mitigate | sandboxed `CCACHE_DIR` and `CCACHE_CONFIGPATH` in WORK (`:1194`, `:1341`); `RUSTC_WRAPPER=` (`:154`); explicit launchers (`:454`) | closed |
| T-08-07 | Tampering | cmake-peer.sh machine selection | high | mitigate | `cmake-peer.sh:36-45`: only `slicecache-a` and `slicecache-b`, two different names, else `die` before any `orb` call. Test: `cmake_peer_refuses_a_machine_that_is_not_allowed` | closed |
| T-08-08 | Information disclosure | group key | medium | mitigate | key made per run with `openssl rand -hex 32`, sent through stdin into `~/cmeas/peer.key` with `umask 077` and mode 0600 (`cmake-peer.sh:88-95`); removed by `key_drop`, which `trap key_drop EXIT` also runs when a run fails (`:91`, `:96-100`); the rows are grepped for the key (`:188`, `:242`); `cmake-front.sh:155-171` accepts only a key file of mode 0600/0400 and writes the config with mode 0600. Review finding IN-05 (key left after a failed run) was fixed in commit 9aba078 (PR #105) | closed |
| T-08-09 | Tampering | apt.llvm.org packages | medium | accept | see AR-08-02 | closed |
| T-08-10 | Information disclosure | clang2rust on Linux | high | mitigate | not exercised: the D-28 probe was not started (owner override 2 in 08-VERIFICATION.md). The machines got no clang2rust clone; `clang2rust-linux.txt` holds only the reason | closed |
| T-08-SC | Tampering | package and crate installs | medium | mitigate | no crate or Cargo change in phase 8 (08-01-SUMMARY: `git diff --name-only` over `*Cargo.toml`, `Cargo.lock` empty); apt packages only inside the two measurement machines. `peer-ccache` (a later phase) checks the downloaded ccache by SHA-256 | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-08-01 | T-08-03 | abseil and googletest are pinned to recorded commits and their CMake code runs as the user, as in any build of them. Only in WORK | `accept` disposition in the 08-01 plan threat model; recorded by this audit | 2026-12-24 |
| AR-08-02 | T-08-09 | apt.llvm.org is the official LLVM source with its signing key, used only in the two measurement machines and only under D-28. D-28 was not run, so nothing was installed from it | `accept` disposition in the 08-03 plan threat model; recorded by this audit | 2026-12-24 |

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-24 | 11 | 11 | 0 | gsd-secure-phase (retroactive, L1 source read + 2 guard tests) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-24
