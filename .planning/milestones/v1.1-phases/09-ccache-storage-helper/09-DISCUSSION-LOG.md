# Phase 9: ccache Storage Helper - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-21
**Phase:** 09-ccache-storage-helper
**Areas discussed:** URL form, Who hosts the store, Protocol answers, Helper life, Setup and install, Tests
**Mode:** autonomous smart discuss (no user prompt was possible), after the CCH-01 spike with real ccache 4.14.3 (`09-SPIKE.md`). Hard-to-reverse and product questions carry a recommendation marked PENDING OWNER in CONTEXT.md and go to the orchestrator as open questions.

Owner decisions already made and not asked again: debug paths relative and shared (`-ffile-prefix-map=<root>=.` for both root spellings, basedir = project root, as D-10); CUDA deferred; v1.1 covers both paths; a worktree counts as another machine (D-09); no HTTP and no sccache compression changes; DI/IoC traits, no globals.

---

## URL form

| Option | Description | Selected |
|--------|-------------|----------|
| `slicecache://local helper=<abs> @config=<abs>` | ccache spawns and reaps the helper; no `PATH` dependency (X1b); store identity in the endpoint (X7). A missing helper is exit 1 (X1d) | ✓ (owner decision 2026-12-22) |
| `crsh:<owner socket>` | No helper process; a missing listener is a 0 ms miss (X1f, X6). Nothing starts the owner; `--stop-storage-helpers` sends `stop` to the owner (X1e) | |
| `slicecache://local`, helper found on `PATH` | Shortest line; exit 1 when `PATH` differs (X1c) | |
| Both forms in setup (flag) | More text and tests for little gain in v1.1 | |

**Notes:** a raw space in the helper path splits the value (X11b); setup percent-encodes it (X11).

---

## Who hosts the store

| Option | Description | Selected |
|--------|-------------|----------|
| Lease owner; helper starts `sccache --start-server` when nobody answers | Works for ccache-only users after a reboot; uses the existing single owner | ✓ (owner decision 2026-12-22) |
| Lease owner; helper never starts it | No second start path; ccache-only users get no cache until something else starts the owner | |
| Login service keeps `slicecache daemon` up | Always up; a service to install and remove per OS | |
| The helper opens the store itself | Breaks CCH-03 and the one-lease rule | |

| Option | Description | Selected |
|--------|-------------|----------|
| CRSH frames to a second owner socket | No HTTP (owner decision); one codec for both ends | ✓ |
| HTTP `/entry/ccache/<key>` on `config.socket` | No new owner code; HTTP on the path | |

---

## Protocol answers

| Option | Description | Selected |
|--------|-------------|----------|
| Miss = `noop` | ccache counts a read miss and stores after the compile | ✓ |
| Miss = `ok` + 0 bytes | Counted as `remote_storage_error` (X2) | |

| Option | Description | Selected |
|--------|-------------|----------|
| Owner down = `err` at once | One failure per compile; ccache skips the rest (X2) | ✓ |
| Owner down = `noop` | ccache then sends a `put` that also fails | |
| Owner down = wait for ccache's timeout | 10 s per compile (X3) | |

| Option | Description | Selected |
|--------|-------------|----------|
| `put` always replaces (noop only for `overwrite=0` + present) | Manifests are rewritten with other bytes (X4a) | ✓ |
| Keep the first value | Serves old manifests | |

| Option | Description | Selected |
|--------|-------------|----------|
| Capabilities `0,1,2` | `exists` saves the body on reshare (X4b); `info` for logs | ✓ |
| `0` only | Works; reshare sends whole bodies with `overwrite=0` | |

| Option | Description | Selected |
|--------|-------------|----------|
| Helper deadlines below 10 s for `get` and `put` | `data-timeout` also covers the `put` answer (X3) | ✓ |
| `put` deadline 30 s (research B2) | ccache gives up at 10 s first | |

---

## Helper life

| Option | Description | Selected |
|--------|-------------|----------|
| Follow `CRSH_IDLE_TIMEOUT`, setup writes no `idle-timeout` | ccache default 10 min; respawn is cheap when the helper binds first | ✓ |
| `idle-timeout=0s` (never exit) | One process per store forever; must have the unit (X5b) | |

| Option | Description | Selected |
|--------|-------------|----------|
| `--stop-storage-helpers` after install/upgrade | Old helper process ends; ccache starts the new one | ✓ |
| `@v=<version>` in the URL | New endpoint per version; old helper idles out | |

---

## Setup and install

| Option | Description | Selected |
|--------|-------------|----------|
| Env vars in the Phase 7 env file | Same file and marker model; no edit of a user file (X11) | ✓ |
| `ccache.conf` | Also covers IDE builds; edits a file the user owns | |

| Option | Description | Selected |
|--------|-------------|----------|
| `remote_only = true` | Store once; a fault means no cache for that time | ✓ (owner decision 2026-12-22) |
| `remote_only = false` | Local hits during a fault (X9); each entry kept twice | |

---

## Claude's Discretion

Names of the crate, types and functions; exact deadline constants under 10 s; the path of the owner's second socket; `err` texts.

## Deferred Ideas

`crsh:` for daemon users; a login service; `remote_only = false` as an option; settings in `ccache.conf`; a version attribute in the URL.

---

*Phase: 09-ccache-storage-helper*
*Discussion log generated: 2026-12-21*
