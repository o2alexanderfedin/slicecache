---
phase: "09"
slug: "ccache-storage-helper"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-12-24"
---

# Phase 09 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.
> Retroactive audit (State B) at `origin/develop` 9088a6b plus the fixes of this audit. Register
> from the `<threat_model>` blocks of 09-01 to 09-06 (authored at plan time). The SUMMARY files
> have no threat flags.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| ccache process → helper socket | any process of the user that can open `CRSH_IPC_ENDPOINT` can read and write the cache | cache entries |
| helper → owner CRSH socket | frames cross a second local socket into the process that holds the store lease | cache entries |
| socket bytes → codec readers | each byte on a CRSH socket comes from another process | frames, lengths |
| ccache environment → helper → `sccache --start-server` | the helper inherits the environment of the first ccache and starts a program | settings, program path |
| setup → env file → every new shell | setup writes shell code that each new shell runs | shell text |
| GitHub release download → CI runners and machines | third-party ccache binaries run | programs |
| machine A ↔ machine B (measurement) | group key and chunks cross the virtual network | secret key, chunks |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-09-01 | Information disclosure / Spoofing | helper socket, owner CRSH socket | high | mitigate | helper: umask 077, bind, chmod 0600 (`ccache_helper.rs`); owner socket folder `/tmp/slicecache-<uid>` (`config.rs:176-191`); `PrivateSocket::bind` makes it 0700, refuses an open one, takes `.lock`, sets 0600 (`http.rs:55-71,112-150`); mode tests in `tests/daemon.rs`, `tests/ccache_helper.rs`. Added by this audit: the helper also refuses an owner socket whose folder another user owns or can open, checked before and again after the connect (`ccache_helper/owner.rs` `open_folder`, test `an_owner_socket_in_a_folder_that_others_can_open_gets_no_request`) | closed |
| T-09-02 | Denial of service | `Server` put path | high | mitigate | `read_value` compares the length with the limit before it reserves or reads (`codec.rs:329-332`); over the limit: err and close (`server.rs:142,145`); test `protocol.rs:628-641` | closed |
| T-09-03 | Tampering | frame readers | medium | mitigate | cut frame or I/O error closes (`server.rs:140`); unknown op: err and close (`codec.rs:226`); tests `protocol.rs:264-311,766-787` | closed |
| T-09-04 | Tampering | stale socket removal | low | mitigate | `remove_stale` removes only a socket that refuses a connection (`ccache_helper.rs`). The audit found that the bind-error arm then removed the endpoint file anyway (a live helper's socket or a regular file). Fixed in this audit (commit 4733d58): only a socket that this helper made is removed. Tests `a_failed_bind_keeps_a_file_that_is_not_a_socket`, `a_failed_bind_keeps_the_socket_of_a_helper_that_runs` (both failed before the fix) | closed |
| T-09-05 | Elevation of privilege | helper reads its environment | medium | mitigate | store and config only from `CRSH_ATTR_*` (`ccache_helper.rs:69-81,285-295`); `helper_settings` reads only the file (`config.rs:254-261`); other reads: `CRSH_IPC_ENDPOINT`, `CRSH_IDLE_TIMEOUT`, `XDG_STATE_HOME`/`HOME` for the log | closed |
| T-09-SC | Tampering | cargo dependencies | high | mitigate | only new package in `Cargo.lock` over the phase is the workspace crate `slicecache-crsh`; crates.io set unchanged; `--locked` in `rust.yml` and `release.yml` | closed |
| T-09-06 | Denial of service | codec readers, client | high | mitigate | readers take the caller's limit (`codec.rs:202-205,260-264`); client and helper pass theirs (`client.rs:54,136`, `owner.rs`); tests `protocol.rs:241-261,628-641,951-962` | closed |
| T-09-07 | Tampering | codec readers | medium | mitigate | every cut position gives `Truncated` (`protocol.rs:277-311`); no panic path in the readers. The 10 000 "random frames" are valid frames that round-trip, not random bytes; bad input is covered by the unknown op/status and cut-frame tests | closed |
| T-09-08 | Information disclosure | err and info texts | low | mitigate | `put_msg` cuts to 255 bytes at a char boundary (`codec.rs:300-306`); only fixed texts or `Error` text (`server.rs`) | closed |
| T-09-09 | Denial of service | server concurrency | medium | mitigate | one task per connection (`server.rs:108-112`); tests `protocol.rs:789-826` | closed |
| T-09-10 | Elevation of privilege | `SccacheStarter` | high | mitigate | program is `current_exe().canonicalize()` folder + `sccache`, no PATH lookup (`start.rs:53-57`); `env_clear()` + `start_env`, null stdio (`start.rs:61-68`) | closed |
| T-09-11 | Tampering | `start_env` | high | mitigate | all `SLICECACHE_*`, `SCCACHE_*`, `CRSH_*` dropped except the five sharing settings of `SERVER_SETTINGS` (`start.rs:15,21-40`, `config.rs:104-110`), the C9-02 amendment of 2026-12-23 (`09-CONTEXT.md:20`). No kept name moves the store, config, socket or sccache address; tests `start.rs:92-137`, `config.rs:586-603`. Residual risk: AR-09-03 | closed |
| T-09-12 | Denial of service | owner link | high | mitigate | get 5 s, put 8 s, fault memory 2 s, `LATE_OWNER_MEMORY` 30 s (`owner.rs:19-28`); one start through a `Shared` future; virtual-clock tests | closed |
| T-09-13 | Denial of service | log file | low | mitigate | one line per new fault (`owner.rs`); rename to `.1` above 1 MiB; a log fault is ignored (`ccache_helper.rs`) | closed |
| T-09-14 | Information disclosure | err and info texts, log | low | mitigate | fixed words and the user's own paths only; a config parse error leaves out the source line (`config.rs:395-401`); 255 bytes on the wire | closed |
| T-09-15 | Spoofing | helper socket | medium | mitigate | umask 077, 0600 and its test (`tests/ccache_helper.rs:140-151`); the "remove only a refusing socket" part is fixed with T-09-04 | closed |
| T-09-16 | Tampering / Elevation of privilege | env file text | high | mitigate | percent-encoded paths (`setup/ccache.rs:48-70`); single quotes with `quote` (`launcher.rs:32-34`); a line break is refused; `sh` round-trip tests with `'`, space, `$(x)`, `%` (`setup/ccache.rs:163-183`, `launcher.rs:299-309`); `|` and `%` in the `percent_encode` unit test | closed |
| T-09-17 | Denial of service | setup calls to ccache | low | mitigate | `run_for`: stdin null, 5 s limit, then kill (`setup.rs`); a failed stop is ignored | closed |
| T-09-18 | Denial of service | builds after the helper is gone | medium | mitigate | one `[ -x helper ]` guard (`setup/ccache.rs:77-84`); `--off` keeps the programs; the `unset` line for open shells is printed | closed |
| T-09-19 | Tampering | release package | medium | accept | AR-09-01 | closed |
| T-09-20 | Tampering | ccache downloads | high | mitigate | SHA-256 checked before `tar`, each in its own folder (`rust.yml:43-72`, `release.yml:64-82`). Notes: the darwin digest was added in 09-05 (recorded deviation); the macOS CI job installs ccache from Homebrew with no pin (`rust.yml:98`, from before this phase) | closed |
| T-09-21 | Information disclosure | release try step | low | accept (planned: mitigate, not met) | uploads are only the tarballs; the key file stays in `$RUNNER_TEMP/home`. `setup --share` prints the one-job key to the job log: AR-09-02 | closed |
| T-09-22 | Denial of service | test teardown | low | mitigate | `CppSandbox` and `Machine` Drop run `--stop-storage-helpers` with the sandbox URL, then `--stop-server` (`tests/common/cpp.rs:190,233-261`, `tests/setup.rs:31-44`) | closed |
| T-09-23 | Tampering | `setup --ccache` in the measurement script | high | mitigate | `env -i` with HOME, CARGO_HOME, TMPDIR in WORK and `SHELL=/bin/sh` (`cmake-front.sh:1329-1335`); WORK guards (`:82-95`, physical paths via `lib.sh:28-58`) | closed |
| T-09-24 | Tampering | ccache download on the machines | high | mitigate | pinned URL and SHA-256, `sha256sum -c` before `tar` (`cmake-peer.sh:194-203`); files in `~/cmeas/ccache` of each VM, not the system | closed |
| T-09-25 | Information disclosure | group key of the peer run | medium | mitigate | key through stdin to a 0600 file, removed by `key_drop` and the EXIT trap (`cmake-peer.sh:88-103`); rows checked for the key (`:241-242`); committed rows have no 64-hex string | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-09-01 | T-09-19 | The helper comes in the same tarball as `slicecache` and `sccache` (`release.yml:45`); the publish step writes `SHA256SUMS` (`release.yml:110`) and `install.sh:31-40` checks it before unpacking. No new trust root | plan 09-04 threat model | 2026-12-24 |
| AR-09-02 | T-09-21 | `setup --share` prints the group key, and the release try step does not hide it, so the key is in the CI job log. The key is made for that one job, guards no data, and ends with the runner | retroactive audit | 2026-12-24 |
| AR-09-03 | T-09-11 | The environment of the first ccache sets the group key, peers, peer port, mDNS and max store bytes of the server that the helper starts, and the key from the environment wins over the config file (`config.rs:349-352`). This follows the C9-02 amendment of 2026-12-23 (`09-CONTEXT.md:20`, quick task 20261223-audit-fixes, audit gap 3): without these values a user who shares only through the environment got a server that did not share. None of them moves the store, config or socket | retroactive audit (follows the C9-02 amendment) | 2026-12-24 |

*Accepted risks do not resurface in future audit runs.*

### Items outside this phase (all closed at develop 90a535b)

- **Fixed by PR #121.** The sccache path of earlier phases has the same pattern as the helper had: `sccache_main.rs:45` ignores the result of `private_dir`, and the clients there do not check that this user owns the socket folder in `/tmp`. Not changed here (Phase 6 scope); the helper check of this audit does not cover it. Now `sccache_main.rs` (`own_private_dir`) checks the folder with `symlink_metadata`: it must be a real folder, owned by this user, with no group or other bits in its mode. On a refusal the socket is `/dev/null/slicecache.sock`, so the compile runs without the cache, and stderr gets one line. Tests in `tests/cpp_faults.rs`: `a_socket_folder_that_others_can_open_is_not_used`, `a_socket_in_a_folder_that_others_can_open_gets_no_connect`.
- **Fixed by PR #118.** The helper removes its socket when the bind fails, and it checks the owner socket folder before and again after the connect (`ccache_helper/owner.rs` `open_folder`).
- **Accepted.** `ccache_helper/owner.rs` `open_folder` follows a symbolic link (`metadata`, not `symlink_metadata`). This is safe: the check reads the owner and mode of the target folder, so a link to a folder of another user is refused, and a link to our own private folder is ours.

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-12-24 | 26 | 22 | 4 (all below high) | gsd-security-auditor (retroactive, ASVS L1) |
| 2026-12-24 | 26 | 26 | 0 | orchestrator: T-09-04 and T-09-15 fixed with tests (4733d58); T-09-19, T-09-21 accepted (AR-09-01, AR-09-02) |
| 2026-12-24 | 26 | 26 | 0 | re-check at develop 90a535b: the sccache socket folder item is fixed (PR #121); helper fixes of PR #118 recorded; symlink in `open_folder` accepted |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-12-24
