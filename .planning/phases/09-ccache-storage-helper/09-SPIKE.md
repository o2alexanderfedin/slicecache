# Phase 9 Spike (CCH-01): ccache 4.14 and a Storage Helper

**Date:** 2026-12-21
**ccache:** 4.14.3 (`~/.local/bin/ccache`, features: `crsh-storage file-storage http-storage redis+unix-storage redis-storage remote-storage`)
**Compiler:** Apple clang (`/usr/bin/cc`), macOS (Darwin 25.2.0)
**Spec and source:** `doc/remote_storage_helper_spec.md`, `src/ccache/storage/storage.cpp`, `src/ccache/storage/remote/helper.cpp`, `client.cpp`, `remotestorage.hpp`, all from GitHub `ccache/ccache` tag `v4.14.3`
**Status:** research only. No product code was written.

## 1. Decision (short)

| Question | Decision | Evidence |
|----------|----------|----------|
| URL form | **Helper form:** `remote_storage = slicecache://local helper=<absolute path, percent-encoded> @config=<abs config path> @store=<abs store path>`. Not `crsh:` for v1.1 (PENDING OWNER, see 6). Cost: a missing helper stays a build error (next row) | X1a, X1b, X7, X10, X11 |
| Missing helper | A missing or dangling helper is a **build error** (exit 1, no object) for every helper spelling. **The helper form cannot make this a miss; only `crsh:` can.** The recommended setup makes it rare: the env lines are guarded by `[ -x <helper> ]`, so a shell started after the helper is gone gets no ccache remote settings (X12: plain local ccache, rc 0). Still open: shells that are already open, and IDE or CI settings that copied the variables | X1c, X1d, X1d2, X1d3, X12 |
| `err` reply | ccache counts `remote_storage_error`, marks the backend failed **for the rest of that ccache process** (one compile), and compiles. An `err` on `get` also skips the `put` of that compile. The next ccache process tries again | X2, X6 |
| Timeout | Same as `err`, but counted as `remote_storage_timeout`. The wait is `data-timeout` (default 10 s) per request, capped by `request-timeout` (default 1 min). Each compile pays the wait again | X3, X6 |
| Helper that dies or never binds | 10 s per ccache process that needs the remote (spawn wait is `max(10 s, data-timeout)`), then a miss | X2 `exit_at_start`, X9 |
| Miss reply | `noop`. An `ok` with zero bytes counts as `remote_storage_error` (the backend stays usable) | X2 `empty_get` |
| `put` replace | **`put` must replace.** ccache sends `overwrite=1` on every normal `put`; a manifest key is written again with other bytes (143, 219, 143 bytes). `overwrite=0` comes only from `reshare` when the helper does not list `exists` | X4a, X4b |
| Greeting capabilities | `0x00 0x01 0x02`. Without `0x00` ccache marks the backend failed. Unknown bytes are ignored. `info` is asked only when ccache logging is on. `exists` is used only before a `put` with `Overwrite::no` (reshare) | X8, X4b, X1a |
| Lifetime | ccache spawns one helper per endpoint (a spawn lock: 12 parallel compiles gave 1 helper), in a new session with stdio on `/dev/null`. The helper outlives ccache and ends at its idle timeout (`CRSH_IDLE_TIMEOUT`, default 600 s) or on `stop` from `ccache --stop-storage-helpers`. ccache never stops it otherwise | X5a, X5c, X1a |
| Endpoint identity | The endpoint name is a hash of the URL and the custom attributes (source: `generate_endpoint_name(url, attributes)`): tested to be **not** the helper path and **not** the environment. Two sandboxes with the same URL share one helper | X7, X10 |
| Who hosts the store | The process that owns the store lease (the linked sccache server, or `slicecache daemon`). The helper never opens the store. When nobody owns the store, the helper starts the linked `sccache --start-server` with `SCCACHE_IDLE_TIMEOUT=0` and a clean `SLICECACHE_*` environment built from the URL attributes (PENDING OWNER, see 6) | design; X7 |

## 2. Setup of the experiments

Everything ran under `/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/cch01` (called `$T`). Each run had its own `CCACHE_DIR`, `CCACHE_CONFIGPATH` and `CCACHE_LOGFILE`. No `CCACHE_*` variable was set in the shell before the runs. The user's ccache folders were not read or changed. ccache puts helper sockets in `/tmp/ccache-tmp-501/`; after the runs, all `storage-slicecache-*` sockets of the spike were removed and no fake helper process was left.

The machine had a load average of about 28 during the runs (other jobs). The `elapsed=` values in the raw output are wall time of a loaded machine. For timeouts, read the time stamps of `ccache.log`, which are quoted below.

### The run library (`$T/scripts/lib.sh`)

```sh
T=/Users/alexanderfedin/.claude/jobs/107ba55a/tmp/cch01
CC_=/Users/alexanderfedin/.local/bin/ccache
run_init() {   # new isolated run: $1 = run name
  R=$T/runs/$1; rm -rf $R; mkdir -p $R/ccdir $R/store $R/src
  export CCACHE_DIR=$R/ccdir CCACHE_CONFIGPATH=$R/ccache.conf CCACHE_LOGFILE=$R/ccache.log
  : > $CCACHE_CONFIGPATH
  for i in 1 2 3; do printf 'int f%d(void){return %d;}\n' $i $i > $R/src/a$i.c; done
}
cc1() {        # compile $1; print exit code, wall time, and if the object exists
  ( cd $R/src && $CC_ cc -c $1 -o ${1%.c}.o ); ...
}
stats() { $CC_ --print-stats | grep -E 'remote|...' | grep -v ' 0$' ...; }
```

The helper on disk was `$T/bin/ccache-storage-slicecache`:

```sh
#!/bin/sh
exec /usr/bin/python3 -I $T/scripts/fakehelper.py "$@"
```

The fake helper (Appendix A) speaks protocol v1. It keeps values as files (one file per hex key) and logs each request. Its behavior comes from custom attributes (`@mode=`, `@caps=`, `@store=`, `@log=`) or, for `crsh:`, from `FH_*` variables. Modes: `ok`, `err_get`, `err_put`, `err_all`, `empty_get`, `hang_get`, `hang_put`, `slow_get:<s>`, `exit_at_start`, `close_after_greeting`, `silent` (accepts, sends no greeting).

A typical config:

```
compression = false
remote_only = true
remote_storage = slicecache://local helper=$T/bin/ccache-storage-slicecache @mode=err_get @store=$R/store @log=$R/helper.log
```

## 3. Raw observations

### X1: URL forms

| Run | `remote_storage` | Result |
|-----|------------------|--------|
| X1a | `slicecache://local @store=... @log=...`, helper on `PATH` | rc 0. 1st compile: miss, 2 `put`; 2nd: `remote_storage_hit 1`, `read_hit 2` |
| X1b | `slicecache://local helper=<abs path>`, helper not on `PATH` | rc 0, same as X1a |
| X1c | `slicecache://local`, no helper anywhere | **rc 1, no object:** `ccache: error: unknown remote storage scheme: slicecache` |
| X1d | `... helper=/nonexistent/ccache-storage-slicecache` | **rc 1**, same message |
| X1d2 | X1d with `remote_only = false` | **rc 1**, same message |
| X1d3 | `... helper=ccache-storage-slicecache` (bare name, not on `PATH`) | **rc 1**, same message |
| X1f | `crsh:/tmp/cch01-nope.sock`, nothing listens | rc 0, miss, `remote_storage_error 1`; log: `Failed to connect ... No such file or directory (0.09 ms)` then `Marking remote storage backend for crsh as failed` (same microsecond) |
| X1e | `crsh:<socket>` with the fake helper started by hand | rc 0; 2nd compile `remote_storage_hit 1` |
| X1e | `crsh:///abs/path.sock` and `crsh:<path>|data-timeout=2s` | both work (the `|` separator still works) |

Spawn log of X1a (ccache side):

```
Found remote storage helper .../bin/ccache-storage-slicecache
Failed to connect to existing remote storage helper at /tmp/ccache-tmp-501/storage-slicecache-7468ea40...: ... No such file or directory (0.05 ms)
Spawning storage helper .../bin/ccache-storage-slicecache for /tmp/ccache-tmp-501/storage-slicecache-7468ea40...
Spawned helper process with PID 43844
Connected to newly spawned remote storage helper at ... (1153.90 ms)      <- Python start on a loaded machine
Storage helper: fakehelper 0.1 (cch01 spike) (capabilities: get/put/remove info exists)
Storage helper diagnostic: diag: mode=ok
```

Helper side of X1a (keys are 20 bytes; the first `get` is the manifest, the second the result):

```
START ... ppid=43813 pgid=43844 sid=43844 endpoint=/tmp/ccache-tmp-501/storage-slicecache-7468ea40... url=slicecache://local idle=600
client connected, greeting caps=[0, 1, 2]
INFO
GET key=b3ba0d93... len=20 exists=False
GET key=3f18c2e4... len=20 exists=False
PUT key=3f18c2e4... flags=1 overwrite=1 len=675 existed=False
PUT key=b3ba0d93... flags=1 overwrite=1 len=84 existed=False
client closed
client connected, greeting caps=[0, 1, 2]      <- 2nd ccache process, same helper
INFO
GET key=b3ba0d93... len=20 exists=True
GET key=3f18c2e4... len=20 exists=True
```

`ccache --stop-storage-helpers` with the X1a config: the helper logged `client connected`, `STOP received`, and exited. With logging off, ccache sent no `INFO` before `stop`.

**`stop` reaches a `crsh:` endpoint too.** With `remote_storage = crsh:<socket>` and our own listener, `ccache --stop-storage-helpers` connected, sent `INFO` and `STOP`. A store owner that serves `crsh:` would get this `stop`.

### X2: replies that are not a normal answer (helper form, two compiles of different files)

| Mode | Stats after 2 compiles (both rc 0, objects present) | ccache log |
|------|------------------------------------------------------|-----------|
| `err_get` | `remote_storage_error 2`, `remote_storage_write 0` | `Remote storage get failed: fake get error`, `Marking ... as failed`, then 4x `Not putting in slicecache://local since it failed earlier` |
| `err_put` | `remote_storage_error 2`, `read_miss 4`, `write 0` | `Remote storage put failed: fake put error`, `Marking ... as failed`, then `Not putting ... failed earlier` for the 2nd entry |
| `err_all` | same as `err_get` | same |
| `empty_get` (`ok` + length 0) | `remote_storage_error 4`, `remote_storage_write 4` | no `Marking`: the backend stays usable, and the `put` runs |
| `close_after_greeting` | `remote_storage_error 2` | `Failed to get helper info: Connection closed by peer`, `Marking ... as failed` |
| `exit_at_start` | `remote_storage_timeout 2` | `Spawned remote storage helper` at 17:40:21.552, `Failed to connect to spawned remote storage helper` at 17:40:31.553 (**10.0 s**), each ccache process spawned again (2 `START` lines) |

The failed mark lasts for one ccache process. The next compile spawns or connects again and pays again.

### X3: timeouts (helper form)

| Mode and settings | Wait in `ccache.log` | Stats |
|-------------------|----------------------|-------|
| `hang_get`, defaults | 17:40:57.038 to 17:41:07.039: **10.0 s** | `remote_storage_timeout 2` (one per compile) |
| `hang_get`, `data-timeout=1s` | 24.356 to 25.462: **1.1 s** | `remote_storage_timeout 2` |
| `hang_get`, `data-timeout=30s request-timeout=3s` | 35.464 to 38.727: **3.3 s** | `remote_storage_timeout 2` |
| `hang_put`, `data-timeout=2s` | 44.610 to 46.873: **2.3 s** | `read_miss 4`, `remote_storage_timeout 2` |
| `slow_get:3` (3 s per `get`, defaults) | no timeout | `read_miss 4`, `write 4` |

`data-timeout` also limits the answer to a `put`. A helper that waits longer than 10 s for a slow store before it answers a `put` gets a timeout.

### X4: `put` replace and the overwrite flag

X4a: direct mode, `m.c` includes `h.h`. Compile with `H 1`, then `H 2`, then `H 1` again, then `CCACHE_RECACHE=1`:

```
GET 3962086f (manifest) exists=False
GET 6db8b140 (result)   exists=False
PUT 6db8b140 flags=1 len=675 existed=False
PUT 3962086f flags=1 len=143 existed=False
GET 3962086f exists=True
GET cbda05da exists=False
PUT cbda05da flags=1 len=675 existed=False
PUT 3962086f flags=1 len=219 existed=True same_bytes=False    <- manifest replaced, now 2 entries
GET 3962086f exists=True                                      <- H 1 again: hit
GET 6db8b140 exists=True
PUT 6db8b140 flags=1 len=675 existed=True same_bytes=False    <- recache
PUT 3962086f flags=1 len=143 existed=True same_bytes=False    <- manifest replaced again, 1 entry
```

A store that keeps the first value of a key would serve an old manifest. On recache, the same result key came with other bytes of the same length (cause not checked; maybe a time stamp in the entry header). Chunk dedup can still share most of it.

X4b: `remote_only = false`, compile, then `CCACHE_RESHARE=1` with a local hit:

- caps `0,1,2`: ccache sends `EXISTS` for both keys (`-> True`) and no `PUT`; log `Did not have to store ...`
- caps `0`: ccache sends `PUT ... flags=0 overwrite=0`; the fake answered `noop`; log `Did not have to store ...`

### X5: lifetime

- X5a, `idle-timeout=3s`: helper got `CRSH_IDLE_TIMEOUT=3`, exited 3 s after the last request; the next compile spawned a new helper (new PID).
- X5b, `idle-timeout=0`: **rc 1, no object:** `ccache: error: invalid suffix (supported: ms (millisecond), s (second), m (minute), h (hour), d (day)): "0"`. Any bad value in `remote_storage` breaks the build.
- X5b2, `idle-timeout=0s`: works, `CRSH_IDLE_TIMEOUT=0`.
- X5c, 12 parallel ccache processes, no helper running: 12 objects, **1** helper start, 12 connections, 24 `put`.
- X5e, helper killed with `kill -9`, socket file left: the next compile could not connect, spawned a new helper, which removed the stale file and bound. rc 0.
- X5f, environment of the helper (with `@with%20space=a%2Fb`):

```
CRSH_ATTR_KEY_0=store       CRSH_ATTR_VALUE_0=.../runs/x5f/store
CRSH_ATTR_KEY_1=log         CRSH_ATTR_VALUE_1=.../runs/x5f/helper.log
CRSH_ATTR_KEY_2=with%20space  CRSH_ATTR_VALUE_2=a/b     <- value is percent-decoded, key is not
CRSH_IDLE_TIMEOUT=600
CRSH_IPC_ENDPOINT=/tmp/ccache-tmp-501/storage-slicecache-9cb58a4e... (79 characters)
CRSH_NUM_ATTR=3
CRSH_URL=slicecache://local
```

Attribute values are hidden in the ccache log (`@store=********`). The helper is a child of ccache at start (ppid), with its own session (`sid == pid`).

### X6: `crsh:` fault modes (socket under `$T`, 68 characters)

| Case | Result |
|------|--------|
| Stale socket file, listener killed | rc 0, `remote_storage_error 1`, `Failed to connect ...` and `Marking ... failed` in the same 20 microseconds |
| Listener accepts, sends no greeting, defaults | rc 0, `remote_storage_error 1`, `Failed to connect ...: Receive timeout`; log 17:46:51.241 (start) to 17:47:01.261: **10.0 s** |
| Same, `data-timeout=1s` | rc 0, failed after about 1 s |
| `hang_get`, `data-timeout=1s` | rc 0, `remote_storage_timeout 1`, 1.0 s |
| `err_get` | rc 0, `remote_storage_error 1`, `put` skipped |

### X7 and X10: what makes the endpoint

- X7: two runs with different `CCACHE_DIR` and config files, but the same `remote_storage` text: **one** helper start; the second run connected to the first helper and got a hit from it. A third run with `SLICECACHE_STORE=/other` in its environment also used the same helper. The helper keeps the environment of the ccache process that spawned it.
- X10: same URL and attributes, a different `helper=` path (a copy of the program): `Connected to existing remote storage helper`, 1 start. After an upgrade that moves or replaces the helper, the old helper process keeps serving until its idle timeout or a `stop`.

### X8: capabilities

| Greeting | Result |
|----------|--------|
| `1,2` (no `0x00`) | `Storage helper does not support capability 0`, `Marking ... failed`, `remote_storage_error 1`, rc 0 |
| `0,1,2,9` | works; log `capabilities: get/put/remove info exists 9` |
| empty list | same as `1,2`; identity `[unknown]` (no `info`) |

### X9: `remote_only = false` during a fault

| Mode | 1st compile | 2nd compile |
|------|-------------|-------------|
| `err_get` | miss, `remote_storage_error 1` | **local hit** (`local_storage_hit 1`) |
| `exit_at_start` | miss after 10 s, `remote_storage_timeout 1` | **local hit**, 0.13 s, no remote call |

With `remote_only = true` (X2, X3) a fault leaves no copy anywhere: each compile is a miss until the helper works again.

### X11: settings from environment variables only, a path with a space

- Empty `ccache.conf`; `CCACHE_REMOTE_STORAGE="slicecache://local helper=<path with %20> idle-timeout=0s @store=... @log=..."`, `CCACHE_REMOTE_ONLY=1`, `CCACHE_NOCOMPRESS=1`. `ccache -p` shows `(environment) compression = false`, `(environment) remote_only = true`, `(environment) remote_storage = ...`. The helper `.../bin dir/ccache-storage-slicecache` was found (value percent-decoded). 2nd compile: remote hit.
- X12: `CCACHE_REMOTE_ONLY=1 CCACHE_NOCOMPRESS=1` and **no** `remote_storage`: rc 0 for both compiles, 2 misses, no remote counters. `remote_only` with no remote storage caches nothing, but it does not fail. So if a guard skips the remote line, it must skip the `remote_only` line too, or the user loses the local cache for no gain.
- X11b, the same path with a raw space: ccache splits it: `Unknown remote config property: dir/ccache-storage-slicecache`, helper path `.../bin` (a folder), `Failed to spawn helper: Permission denied`, rc 0 (only because the cut path existed; a cut path that does not exist is rc 1 as in X1d). **Setup must percent-encode the path.**

## 4. What the source says (v4.14.3)

- `storage.cpp` `get_remote_storage`: scheme `crsh` connects to `url.path()` and never spawns. Else the helper is `helper=` or `ccache-storage-<scheme>`, looked up in libexec dirs, the folder of the ccache program, then `PATH`; a name with `/` is used as is. If no helper is found and the scheme has no built-in backend, ccache fails with `unknown remote storage scheme`.
- `storage.cpp` `Storage::put`: `put_in_remote_storage(key, value, Overwrite::yes)`. `Storage::get` with `reshare` calls it with `Overwrite::no`.
- `helper.cpp` `HelperBackend::put`: with `Overwrite::no` it asks `exists` first if the helper lists it, else sends `overwrite=0`.
- `helper.cpp` `finalize_connection`: `info` only if `util::logging::enabled()`.
- `helper.cpp` `ensure_connected`: a long-lived lock file next to the endpoint guards the spawn; after the spawn it polls for `max(10 s, data-timeout)`.
- `helper.cpp`: the socket folder is `/tmp/ccache-tmp-<uid>` (mode 0700), not `$TMPDIR`, "to keep socket paths short". The endpoint name hashes the URL and the attributes.
- `remotestorage.hpp`: `k_default_data_timeout = 10 s`, `k_default_request_timeout = 1 min`, `k_default_idle_timeout = 10 min`.
- `parse_storage_config`: an attribute whose key starts with `@` goes to the helper; `data-timeout`, `idle-timeout`, `helper`, `read-only`, `request-timeout`, `shards` are for ccache; other keys are logged as unknown. Values are percent-decoded. Parts are split on space, tab and `|`.

## 5. Written decision

### 5.1 URL form: the helper form, with an absolute helper path

`slicecache setup --ccache` writes (in the env file of Phase 7):

```sh
if [ -x '<abs path of ccache-storage-slicecache>' ]; then
  export CCACHE_REMOTE_STORAGE='slicecache://local helper=<abs helper path, percent-encoded> @config=<abs config path, percent-encoded> @store=<abs store path, percent-encoded>'
  export CCACHE_REMOTE_ONLY=1      # PENDING OWNER, see 6
  export CCACHE_NOCOMPRESS=1
fi
```

The three lines are under one guard. X12 shows that `CCACHE_REMOTE_ONLY=1` with no remote storage caches nothing, so the guard must skip all three together. `@config` and `@store` are the values that setup resolved (the store can come from `SLICECACHE_STORE` or the config file, `config.rs`); the helper builds a clean `SLICECACHE_*` environment from them and never trusts the environment that it got from ccache (X7). The attribute names are for the planner to fix.

Why:

1. Only the helper form lets ccache start something when only ccache runs (X1a, X5a). With `crsh:` nothing starts the store owner, so after a reboot or an idle exit a ccache-only user gets no hits and sees only `remote_storage_error` in `ccache -s`.
2. ccache owns the helper's life (spawn lock, idle exit, `--stop-storage-helpers`), so slicecache needs no service and no login item. This fits "no cache service to run".
3. An absolute `helper=` removes the `PATH` dependency (X1b). IDEs, `sudo` and CI images with another `PATH` still find it.
4. The `@config` attribute puts the store identity into the URL. The endpoint hash covers it (X7), so two stores or two test sandboxes get two helpers, and the helper does not depend on the environment of the first ccache process that spawned it.

What it costs, and how the design handles it:

- A missing or dangling helper is a build error (X1c, X1d, X1d3). **The helper form cannot turn this into a miss; only `crsh:` can.** The design makes it rare, not impossible. The guard above covers new shells. Shells that are already open, and IDE or CI settings that copied the variables, still fail until they are changed. The helper is installed next to `sccache` in the programs folder and stays on disk after `setup --off`, the same rule as for `sccache` in Phase 7. `setup --off` removes the ccache lines. Uninstall text says: run `slicecache setup --off` first. `setup --ccache` checks that the helper file exists and runs before it writes the line.
- A helper that does not bind costs 10 s per compile (X2 `exit_at_start`). The helper binds `CRSH_IPC_ENDPOINT` (umask 077, after it removes a stale file) before it reads the config or reaches the store owner. It never exits because the store owner is down. It exits with an error code only when the bind fails, as the spec says.
- The old helper process survives an upgrade (X10). `install.sh` and `setup` run `ccache --stop-storage-helpers` after they replace the helper, best effort, with a short timeout. This only stops helpers that the user's ccache settings name; ccache starts them again on the next compile.
- The setup text has no unit errors: `idle-timeout` is not written (default 10 min). If it is ever written, it has a unit (`0s`), because `0` is a build error (X5b).

`crsh:` is not used in v1.1. The owner-side codec can serve it later (see Deferred in `09-CONTEXT.md`).

### 5.2 What the helper answers

| Situation | Answer | Why |
|-----------|--------|-----|
| `get`, key not in the store | `noop` | `ok` with 0 bytes is a storage error (X2 `empty_get`) |
| `get`, hit | `ok` + full value; read the whole value before the first byte goes out | a cut answer is a protocol error |
| `put` | replace the value, answer `ok` | X4a: manifests are written again with other bytes |
| `put` with `overwrite=0` and the key exists | `noop` | X4b; spec: the flag is a hint only |
| `exists` | `ok` + bool | used for reshare only (X4b) |
| `remove` | `ok` if removed, `noop` if absent; or `noop` always if the store cannot remove one key | spec |
| `info` | identity `slicecache <version>` + diagnostics (store owner reached or not, config path) | asked only when the user turns on the ccache log |
| `stop` | answer `ok`, exit at once | spec; ccache `--stop-storage-helpers` |
| Store owner not reachable, or a fault in the store | `err` with a short text, at once | one failure per ccache process, then ccache stops calling (X2). `noop` would make ccache try a `put` too, which also fails |
| Store owner slow | `err` at the helper's own deadline, below the 10 s `data-timeout` for `get` **and** `put` | X3: `data-timeout` also covers the answer to `put`, so a 30 s `put` deadline (research B2) does not work with ccache defaults |
| Key longer than 255 bytes, value over the size limit | `err`; for the value, before the helper reads it into memory | spec; CCH-02 |

The greeting lists `0x00 0x01 0x02` (X8).

### 5.3 Who hosts the store

- The helper never opens the store (CCH-03). It talks to the process that owns the store lease: the linked sccache server or `slicecache daemon` (they exclude each other, research SUMMARY).
- When no owner answers, the helper starts the linked `sccache --start-server` with a clean environment: `SLICECACHE_CONFIG` and `SLICECACHE_STORE` from the URL attributes, no other `SLICECACHE_*` or `SCCACHE_*` value from the ccache environment, and `SCCACHE_IDLE_TIMEOUT=0`. It waits within its `get` deadline and answers `err` if the owner is still not there. The first compile after a cold start can be a miss; the build does not fail (PENDING OWNER, see 6).
- Keeping the owner up: the sccache idle timer is reset only by sccache compile requests (research ARCHITECTURE, `third_party/sccache/src/server.rs`), so CRSH traffic does not keep a server alive. A server that the helper starts has `SCCACHE_IDLE_TIMEOUT=0` and stays. A server that a cargo build started with the default 600 s can still exit during a ccache-only build; the helper then starts it again, and the gap is a few misses, never a failed compile.
- The helper reaches the owner with the same CRSH frames that ccache uses, on a second socket of the owner. It does not use the HTTP route (owner decision: no HTTP). Both ends ship in the same release, so this choice can change later without a user step.

### 5.4 Other settings

- `compression = false` (`CCACHE_NOCOMPRESS=1`), as the roadmap requires.
- `remote_only = true` is the recommendation (store once). With `false`, a fault still gives local hits (X9), but each entry is kept twice. Owner decision 2026-12-22: `true`.
- ccache 4.13 is the floor (helpers); 4.14 adds `exists`, `info` and the named capability list. The spec at tag `v4.13` has the same greeting frame (`<protocol_ver> <cap_len> <cap>*`) but defines only `0x00`. No run with ccache 4.13 was made, so "4.13 accepts a greeting that also lists `0x01 0x02`" is **not verified**; the frame allows it, and a test on 4.13 belongs to the CI job of this phase. Setup reads `ccache --version` and refuses below 4.13.
- Verified with ccache 4.13 on 2026-12-22: the official `ccache-4.13-darwin.tar.gz` (SHA-256 checked) ran `a_second_compile_gets_a_remote_hit_through_the_helper` (`crates/slicecache/tests/ccache.rs`) with the greeting `0x00 0x01 0x02`, and the test passed (a remote hit through the helper). So ccache 4.13 accepts the longer capability list, and the floor stays 4.13 with no fallback.
- The settings go in environment variables in the Phase 7 env file, not in `ccache.conf` (X11 shows that this works with an empty `ccache.conf`). Setup does not edit a file that the user owns. The `CCACHE_*` names that setup writes go on the exclusion list of the Phase 7 conflict check.

## 6. Questions for the owner (hard to reverse)

**Answered by the owner on 2026-12-22:** both as recommended (C9-01 and C9-02: the helper form, and the helper starts the owner; C9-15: `remote_only = true`). The PENDING OWNER marks above are the state of the spike before that answer.

1. **Who starts the store owner when only ccache runs** (and so: helper form or `crsh:`). Recommended: the helper form, and the helper starts the linked `sccache --start-server` when no owner answers. The trade: with the helper form, a missing or dangling helper is a build error (X1c, X1d), and setup can only make it rare (guarded env lines, `--off`, the helper stays on disk); only `crsh:` turns it into a miss, but `crsh:` starts nothing. Alternatives: (a) `crsh:<owner socket>` served by the store owner, with no auto-start: zero helper process, a fault is always a 0 ms miss, but a ccache-only user gets no cache until something else starts the owner; (b) the helper form with no auto-start: same gap, plus a helper process; (c) a login service (launchd or systemd) that keeps `slicecache daemon` up. This is hard to reverse because setup writes the URL into user env files and CI images, the release packages ship (or not) the helper, and the fault behavior that users see differs between the forms.
2. **`remote_only`.** Recommended: `true` (one copy, in the slicecache store, which is the core value). Alternative: `false` (ccache keeps its own copy too, so a slicecache fault still gives local hits, X9, but each entry is stored twice and the local copy is compressed only if `compression` is on). It is easy to change in code, but it sets what users expect from a fault, and it changes the disk numbers of the CMEAS report.

## Appendix A: the fake helper (`$T/scripts/fakehelper.py`, as run)

```python
"""Fake ccache storage helper for the CCH-01 spike (protocol v1).

Behavior is chosen by custom attributes (@key=value in remote_storage) or,
for the crsh: case, by environment variables with the same names (FH_*):
  mode     : ok (default) | err_get | err_put | err_all | hang_get | hang_put
             | slow_get:<sec> | empty_get | exit_at_start | close_after_greeting
  caps     : comma list of capability bytes, default "0,1,2"
  store    : directory where values are kept (one file per hex key)
  log      : log file
"""
import os, socket, struct, sys, threading, time

def attrs():
    a = {}
    n = int(os.environ.get("CRSH_NUM_ATTR", "0"))
    for i in range(n):
        a[os.environ["CRSH_ATTR_KEY_%d" % i]] = os.environ["CRSH_ATTR_VALUE_%d" % i]
    for k in ("mode", "caps", "store", "log"):
        v = os.environ.get("FH_" + k.upper())
        if v is not None and k not in a:
            a[k] = v
    return a

A = attrs()
LOG = A.get("log", "/dev/null")
MODE = A.get("mode", "ok")
CAPS = [int(x) for x in A.get("caps", "0,1,2").split(",") if x != ""]
STORE = A.get("store", "/tmp/fakehelper-store")
EP = os.environ.get("CRSH_IPC_ENDPOINT")
IDLE = int(os.environ.get("CRSH_IDLE_TIMEOUT", "0"))
last_activity = time.time()
lock = threading.Lock()

def log(msg):
    with open(LOG, "a") as f:
        f.write("%.3f pid=%d %s\n" % (time.time(), os.getpid(), msg))

def recv_exact(c, n):
    buf = b""
    while len(buf) < n:
        d = c.recv(n - len(buf))
        if not d:
            raise EOFError
        buf += d
    return buf

def read_key(c):
    (n,) = struct.unpack("=B", recv_exact(c, 1))
    return recv_exact(c, n)

def err(c, msg):
    m = msg.encode()[:255]
    c.sendall(b"\x02" + struct.pack("=B", len(m)) + m)

def path_of(key):
    return os.path.join(STORE, key.hex())

def serve(c):
    global last_activity
    if MODE == "silent":
        log("accepted, sending nothing"); time.sleep(3600)
    if MODE == "close_after_greeting":
        c.sendall(b"\x01" + struct.pack("=B", len(CAPS)) + bytes(CAPS))
        log("greeting sent, closing")
        c.close()
        return
    c.sendall(b"\x01" + struct.pack("=B", len(CAPS)) + bytes(CAPS))
    log("client connected, greeting caps=%s" % CAPS)
    try:
        while True:
            op = recv_exact(c, 1)[0]
            last_activity = time.time()
            if op == 0x00:  # get
                key = read_key(c)
                exists = os.path.exists(path_of(key))
                log("GET key=%s len=%d exists=%s" % (key.hex(), len(key), exists))
                if MODE in ("err_get", "err_all"):
                    err(c, "fake get error"); continue
                if MODE == "hang_get":
                    log("hanging on get"); time.sleep(3600)
                if MODE.startswith("slow_get:"):
                    time.sleep(float(MODE.split(":")[1]))
                if MODE == "empty_get":
                    c.sendall(b"\x00" + struct.pack("=Q", 0)); continue
                if exists:
                    data = open(path_of(key), "rb").read()
                    c.sendall(b"\x00" + struct.pack("=Q", len(data)) + data)
                else:
                    c.sendall(b"\x01")
            elif op == 0x01:  # put
                key = read_key(c)
                flags = recv_exact(c, 1)[0]
                (n,) = struct.unpack("=Q", recv_exact(c, 8))
                data = recv_exact(c, n)
                existed = os.path.exists(path_of(key))
                same = existed and open(path_of(key), "rb").read() == data
                log("PUT key=%s flags=%d overwrite=%d len=%d existed=%s same_bytes=%s"
                    % (key.hex(), flags, flags & 1, n, existed, same))
                if MODE in ("err_put", "err_all"):
                    err(c, "fake put error"); continue
                if MODE == "hang_put":
                    log("hanging on put"); time.sleep(3600)
                if existed and not (flags & 1):
                    c.sendall(b"\x01"); continue
                with open(path_of(key), "wb") as f:
                    f.write(data)
                c.sendall(b"\x00")
            elif op == 0x02:  # remove
                key = read_key(c)
                log("REMOVE key=%s" % key.hex())
                if os.path.exists(path_of(key)):
                    os.remove(path_of(key)); c.sendall(b"\x00")
                else:
                    c.sendall(b"\x01")
            elif op == 0x03:  # stop
                log("STOP received")
                try:
                    c.sendall(b"\x00")
                finally:
                    os._exit(0)
            elif op == 0x04:  # info
                log("INFO")
                ident = b"fakehelper 0.1 (cch01 spike)"
                d = b"diag: mode=%s" % MODE.encode()
                c.sendall(struct.pack("=B", len(ident)) + ident + b"\x01"
                          + struct.pack("=B", len(d)) + d)
            elif op == 0x05:  # exists
                key = read_key(c)
                e = os.path.exists(path_of(key))
                log("EXISTS key=%s -> %s" % (key.hex(), e))
                if MODE == "err_all":
                    err(c, "fake exists error"); continue
                c.sendall(b"\x00" + (b"\x01" if e else b"\x00"))
            else:
                log("unknown op %d" % op); err(c, "unknown op"); return
    except EOFError:
        log("client closed")
    finally:
        c.close()

def idle_watch():
    while True:
        time.sleep(0.5)
        if IDLE > 0 and time.time() - last_activity > IDLE:
            log("idle timeout %ds reached, exiting" % IDLE)
            try:
                os.unlink(EP)
            except OSError:
                pass
            os._exit(0)

def main():
    os.makedirs(STORE, exist_ok=True)
    log("START argv=%s ppid=%d pgid=%d sid=%d endpoint=%s url=%s idle=%s attrs=%s stdin_tty=%s"
        % (sys.argv, os.getppid(), os.getpgid(0), os.getsid(0), EP,
           os.environ.get("CRSH_URL"), IDLE, A, os.isatty(0)))
    if MODE == "exit_at_start":
        log("exiting at start"); sys.exit(3)
    old = os.umask(0o077)
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        if os.path.exists(EP):
            os.unlink(EP)
        s.bind(EP)
    except OSError as e:
        log("bind failed: %s" % e); sys.exit(1)
    os.umask(old)
    s.listen(64)
    log("listening")
    threading.Thread(target=idle_watch, daemon=True).start()
    while True:
        c, _ = s.accept()
        threading.Thread(target=serve, args=(c,), daemon=True).start()

main()
```

## Appendix B: commands of the main runs (shape)

```sh
source $T/scripts/lib.sh
H=$T/bin/ccache-storage-slicecache
# X2 (same shape for X3 with "hang_get|data-timeout=1s" and the others)
for mode in err_get err_put err_all empty_get close_after_greeting exit_at_start; do
  run_init x2-$mode
  printf "compression = false\nremote_only = true\nremote_storage = slicecache://local helper=$H @mode=$mode @store=$R/store @log=$R/helper.log\n" > $CCACHE_CONFIGPATH
  cc1 a1.c; cc1 a2.c; stats
  $CC_ --stop-storage-helpers
done
# X4a: manifest rewrite
printf '#include "h.h"\nint g(void){return H;}\n' > $R/src/m.c; echo '#define H 1' > $R/src/h.h
cc1 m.c; echo '#define H 2' > $R/src/h.h; cc1 m.c; echo '#define H 1' > $R/src/h.h; cc1 m.c
CCACHE_RECACHE=1 cc1 m.c
# X4b: reshare
cc1 a1.c; CCACHE_RESHARE=1 cc1 a1.c          # with remote_only unset (false)
# X5c: parallel spawn
(cd $R/src; for i in $(seq 4 15); do $CC_ cc -c p$i.c -o p$i.o & done; wait)
# X6: crsh with our own listener
CRSH_IPC_ENDPOINT=$S CRSH_IDLE_TIMEOUT=0 FH_MODE=$mode FH_STORE=$R/store FH_LOG=$R/helper.log \
  nohup /usr/bin/python3 -I $T/scripts/fakehelper.py >/dev/null 2>&1 &
printf "remote_only = true\nremote_storage = crsh:$S $extra\n" > $CCACHE_CONFIGPATH
# cleanup after the runs
pkill -f cch01/scripts/fakehelper.py; rm -f /tmp/ccache-tmp-501/storage-slicecache-*
```
