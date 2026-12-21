---
phase: 03-sccache-storage
reviewed: 2026-12-19T13:33:13Z
depth: deep
files_reviewed: 20
files_reviewed_list:
  - .github/workflows/rust.yml
  - .gitmodules
  - Cargo.toml
  - README.md
  - crates/slicecache-sccache/Cargo.toml
  - crates/slicecache-sccache/src/lib.rs
  - crates/slicecache-store-slicefs/src/folder.rs
  - crates/slicecache/Cargo.toml
  - crates/slicecache/src/bin/sccache.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/main.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/tests/common/mod.rs
  - crates/slicecache/tests/damage.rs
  - crates/slicecache/tests/sccache.rs
  - scripts/check-architecture.sh
  - third_party/sccache/src/cache/cache_io.rs
  - third_party/sccache/src/server.rs
findings:
  critical: 6
  warning: 7
  info: 2
  total: 15
  necessity: 0
status: fixed
---

# Phase 03: Code Review Report

**Reviewed:** 2026-12-19T13:33:13Z
**Depth:** deep
**Files Reviewed:** 20 (and their callers in sccache, the engine, the index and the store)
**Status:** issues_found

## Fixes

All findings are fixed, each in the way the report proposes, with these differences:

- CR-01 to CR-03, IN-01: the socket is always in `/tmp/slicecache-<uid>/`, one for each store, and `SCCACHE_SERVER_*` of the user is ignored.
- CR-04, CR-05, WR-01, WR-02: `LateCache` opens the store in the background, catches a panic and tries again.
- CR-06: a failure to make the entry is a failed write. There is no check of the size before the entry is made, so a very large output still uses memory for a short time.
- WR-07: only the README is corrected.

No test covers CR-06, IN-02, WR-04 and the many parallel starts of WR-02.

## Summary

Both hard requirements are broken.

- **Requirement 2 (never use the user's own sccache):** when the slicecache settings or the store folder are not usable, the program silently uses the default port of sccache, 4226. The server of the user's own sccache can be there (CR-01, CR-02).
- **Requirement 1 (each fault is a miss):** `NoCache` covers only faults that come back as `Err` from `start()`. A fault of the socket, a panic, a slow start and a very large output still fail the build (CR-03 to CR-06).

**What "confirmed" means here.** Nothing was compiled or run, as you asked. "Confirmed" means that I followed the whole path in the source, also in sccache, redb, zip and std. "Suspected" means that one step is not shown by the source.

**What I checked and found correct:**

- Plain and zstd entries cannot mix: each form has its own namespace, and `IpcStorage` keeps the default `plain_entries() == false`.
- A hit is read completely, with each chunk hash checked, before sccache writes an output file. A fault in `get` is a miss.
- A failed put counts as a write error and does not change the compile result.
- `basedirs` reaches the server storage.
- For C and C++, the preprocessor mode is off by default for this storage, so those builds use the normal lookup.
- A server that stops cleanly drops its tasks before it exits. A put that is cut off leaves no index entry.

No necessity findings.

## Narrative Findings (AI reviewer)

## Critical Issues

### CR-01: With a bad setting or store folder, the program uses port 4226, where the user's own sccache server listens

**File:** `crates/slicecache/src/sccache_main.rs:36-49`
**Classification:** BLOCKER
**Status:** confirmed
**Issue:** `use_own_socket` sets no address when `config::from_environment()` fails (line 41) or `private_dir` fails (line 44). `get_addr` in sccache then gives `127.0.0.1:4226` (`third_party/sccache/src/commands.rs:58-70`). These cases lead there:

- the store folder exists with mode 0755, for example after a plain `mkdir ~/Library/Caches/slicecache`;
- a typo in `config.toml`, or `SLICECACHE_MAX_ENTRY_BYTES=1G`;
- `HOME` is not set and no store is given;
- the store path is not UTF-8: the variable is set, but `env::var` in `get_addr` cannot read it.

What happens then:

1. If the user's own sccache server runs, each compile goes to it. It reads and writes the user's own cache. `--stop-server` stops that server, and `--zero-stats` clears its numbers.
2. If no server runs, ours starts on 4226 with `NoCache`. The user's own sccache then connects to it and has no cache.

The tests do not see this, because their store folder is always 0700 and their settings are always valid.

**Fix:** Never leave the address unset. When the store cannot have the socket, use a private folder that does not depend on the settings, and let the server start with `NoCache`:

```rust
let socket = config::from_environment()
    .ok()
    .filter(|c| private_dir(&c.store).is_ok())
    .map(|c| StoreFolder::sccache_socket(&c.store))
    .filter(|s| s.to_str().is_some() && HttpFrontend::check_path(s).is_ok())
    .unwrap_or_else(fallback_socket); // a 0700 folder of this user below the temp folder
```

Add a test with a 0755 store folder and one with a bad config file. Both must check that the address is not port 4226.

### CR-02: An address that the user set for their own sccache makes us use that server

**File:** `crates/slicecache/src/sccache_main.rs:25,37-39`
**Classification:** BLOCKER
**Status:** confirmed. The code does this on purpose, so it needs your decision.
**Issue:** A user of sccache can have `SCCACHE_SERVER_PORT` or `SCCACHE_SERVER_UDS` in the shell profile. They then set `RUSTC_WRAPPER` to our program. Our client connects to their running server, and the build uses and fills their own cache. Nothing tells the user, and `slicecache stats` finds no daemon. In the other direction, our server takes the address of their sccache. The README does not name these variables.

**Fix:** Ignore the two sccache variables and always set our own address. For a chosen address, use a new variable, for example `SLICECACHE_SCCACHE_SOCKET`. `scripts/measure/sccache-front.sh` uses `SCCACHE_SERVER_UDS` for our program, so it needs the new variable too.

### CR-03: When the socket `sccache.sock` cannot be made, each build fails

**File:** `crates/slicecache/src/sccache_main.rs:44-47`, `crates/slicecache-store-slicefs/src/folder.rs:90`
**Classification:** BLOCKER
**Status:** confirmed
**Issue:** Nothing checks that the store folder can hold the socket. `NoCache` does not help, because sccache itself needs this socket.

- **Long path.** On macOS a socket path can have at most 103 bytes, so a store path of 91 bytes or more is too long (`/sccache.sock` adds 13). `connect` gives `InvalidInput`. `connect_or_start_server` starts a server only for `ConnectionRefused`, `TimedOut` and `NotFound`, so it returns the error (`commands.rs:351`) and the compile fails before any server starts. The limit on Linux is 107 bytes. CI work folders can be this long. The daemon tells such a user to give a shorter `--socket`, but `SLICECACHE_SOCKET` does not move `sccache.sock`.
- **Read-only store folder** (mode 0500, or a read-only mount). `private_dir` accepts it. The server goes to `NoCache`, and then `bind_unix_listener` cannot open `sccache.sock.lock` (`server.rs:99-112`). It reports `ServerStartup::Err`, and the client fails the build (`commands.rs:343`).
- **A file system without Unix sockets.** The path is the same. Which mounts behave so is suspected, not checked.

**Fix:** Check the path length and use the fallback folder of CR-01. Also set this in the program, unless the user has set it. sccache then compiles locally when it cannot connect to a server or start one (`commands.rs:1050`):

```rust
// SAFETY: the program has only this thread yet.
unsafe { std::env::set_var("SCCACHE_IGNORE_SERVER_IO_ERROR", "1") };
```

This setting also limits the damage of CR-04 and CR-05.

### CR-04: A panic while the store opens fails each build until the user deletes the store

**File:** `crates/slicecache/src/sccache_main.rs:51-61,63-87`
**Classification:** BLOCKER
**Status:** confirmed for the path from a panic to a failed build. Confirmed in the source of redb that a damaged page can panic; not reproduced.
**Issue:** `storage()` handles `Err` only. It runs on the main thread of the server, before the server tells the client that it started. After a panic the process ends without a message. The client waits 10 s and fails with "Timed out waiting for server startup" (`commands.rs:340`). Each later compile does the same.

redb can panic here. After a clean stop, `Database::create` reads the system tree without a check of its checksums, and `get_helper` has `_ => unreachable!()` for a page with a wrong type byte (redb 5.0.1, `tree_store/btree.rs:1132`). So one damaged page in `index.redb` is enough. The test `a_damaged_index_file_stops_the_daemon_and_names_the_file` replaces the whole file, so it sees only the clean error for a bad magic number.

**Fix:**

```rust
let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| start(runtime)))
    .unwrap_or_else(|_| Err(anyhow::anyhow!("a panic while the store opened")));
```

Add a test that damages pages of a valid `index.redb` after its header.

### CR-05: The start of the server can take longer than the client waits, and then the build fails

**File:** `crates/slicecache/src/sccache_main.rs:21-23,91-102`
**Classification:** BLOCKER
**Status:** confirmed for a short `server_startup_timeout_ms`; suspected for the default of 10 s
**Issue:** The comment says that the client waits 10 s. That is only the default. The user's own sccache config file can have `server_startup_timeout_ms`, and our program reads that file. With 3000 there, each start that has to wait for the store lock is too late: `STORE_WAIT` is 5 s. The client gets `TimedOut` and the build fails. This needs no damaged store. It happens when `slicecache daemon` has the store, when an old server is still ending, and when cargo starts several compiles with no server (WR-02).

With the default of 10 s, up to 5 s of waiting plus a slow open has the same result. After a kill or a power loss, redb walks the whole index before it opens. How large a store must be for this is not measured.

**Fix:** Do not let the server start depend on the store. Start at once with a storage that gives misses, open the store in the background, and change over when it is open. This also fixes WR-01 and WR-02. At least, set `SCCACHE_IGNORE_SERVER_IO_ERROR` as in CR-03, and make the wait shorter than the configured timeout.

### CR-06: An output file of 4 GiB or more fails a build whose compile succeeded

**File:** `third_party/sccache/src/cache/cache_io.rs:313-327`
**Classification:** BLOCKER (rare, but it breaks requirement 1)
**Status:** confirmed
**Issue:** The zip options do not set `large_file(true)`. The zip crate then gives the error "Large file option has not been set" when one member reaches `u32::MAX` bytes (zip 9.10.0, `write.rs:351-369`). `from_objects` fails after the compiler has finished (`compiler.rs:838-840`). The server turns this into exit code -2 (`server.rs:1808`), so the build fails.

In sccache without our change, the limit applies to the compressed bytes. Plain entries make it apply to the real file size, so this change makes the fault much easier to reach. slicecache would refuse the entry in any case, because its limit is 1 GiB.

**Fix:** Do not build an entry that cannot be stored: add up the sizes of the output files first, and skip the cache above the limit. Also make a failure of `from_objects` a write error and not a compile error. Setting `.large_file(true)` alone stops the error but still puts more than 4 GiB in memory.

## Warnings

### WR-01: A server that does not get the store in 5 s has no cache for the rest of its life

**File:** `crates/slicecache/src/sccache_main.rs:23,51-61,89-102`
**Classification:** WARNING
**Status:** confirmed
**Issue:** An old server has up to 10 s to end its requests (`server.rs:828`), and it keeps the store lock until its process ends. The new one waits only 5 s. Scenario: `sccache --stop-server` while a crate compiles that needs 8 s more. The next compile starts a new server, which gives up after 5 s and uses `NoCache`. It never tries again. It ends only after 10 minutes with no request, so on a day of steady work nothing is cached. The build shows no sign of it. The same happens when `slicecache daemon` had the store for a short time, and when two shells use different server addresses.

**Fix:** Try to open the store again later, for example at a `get`, at most once in a few seconds. See CR-05.

### WR-02: With no server running, parallel compiles wait 5 s, and the server without a cache can win

**File:** `crates/slicecache/src/sccache_main.rs:63-69,91-102`
**Classification:** WARNING
**Status:** confirmed for the 5 s wait; suspected for the wrong winner
**Issue:** sccache makes the storage before it binds the address (`server.rs:530`, then `server.rs:593`). When cargo starts N compiles and no server runs, each client starts a server process. One gets the store lock. Each other one polls the lock for 5 s, makes `NoCache`, and only then finds the address in use. Its client waits all that time, although a good server is ready. Without our change the losers see `AddrInUse` at once. The usual case is the first build after the idle exit: cargo can take the answer to `rustc -vV` from `target/.rustc_info.json`, so its first calls are parallel compiles.

If the winner of the lock needs more than about 5 s to open the store, a loser binds the address first. The good server then exits with `AddrInUse`, and the one with `NoCache` stays (WR-01).

The tests cannot see this: their crates depend on each other in one chain, so only one compile runs at a time.

**Fix:** Open the store after the bind (CR-05), or stop waiting as soon as a server answers on the address. Add a test with several independent crates and no server.

### WR-03: A put has no time limit, and the build waits for it

**File:** `crates/slicecache-sccache/src/lib.rs:53-57`
**Classification:** WARNING
**Status:** confirmed that the client waits without a limit; suspected that a store call can hang
**Issue:** The server awaits `cache_write` before it returns the result of the compile (`server.rs:1817`). A get has a limit of 60 s (`compiler.rs:651`). A put has none. If a sync hangs, for example on a network or external disk that does not answer, each compile with a miss hangs forever. All puts share one commit task, so one stuck commit stops all of them. Success criterion 4 of the phase says that a timeout must be a miss.

Each miss also waits for the group delay and the sync, about 110 ms by the comments in `daemon.rs`. The comment in `tests/sccache.rs:100` that puts "go on after a build" is wrong for this version of sccache.

**Fix:** Put a limit around the call in `save`, and return an error when it ends. The stored data stays correct, because the index entry is written last:

```rust
tokio::time::timeout(PUT_LIMIT, self.cache.put(&key, body)).await??;
```

### WR-04: Each put holds three to four copies of the uncompressed entry in memory

**File:** `crates/slicecache-sccache/src/lib.rs:53-57`
**Classification:** WARNING
**Status:** confirmed for the copies; suspected that it uses up the memory
**Issue:** `save` gives the whole entry as one piece. At the peak these are in memory together:

1. the zip buffer, whose capacity can be up to twice its length;
2. `held` in the engine, a full copy (`engine.rs:149`);
3. `uncut` in the writer, another full copy (`slicecache-store-slicefs/src/lib.rs:312`).

The engine was made for small pieces (`PIECE` is 256 KiB), and one large piece defeats that. The entries are now not compressed, so each copy is larger than before. Eight parallel debug crates with 300 MB of output each need about 7 to 10 GB. The limit `max_entry_bytes` is checked only after the zip is complete.

**Fix:** Cut the bytes without a copy. This removes the copies 2 and 3:

```rust
let pieces = std::iter::from_fn(move || {
    (!bytes.is_empty()).then(|| Ok(bytes.split_to(bytes.len().min(256 * 1024))))
});
let body = stream::iter(pieces).boxed(); // `bytes` is `mut`
```

### WR-05: The read-only mode of sccache has no effect

**File:** `crates/slicecache-sccache/src/lib.rs:65-109`, `crates/slicecache/src/sccache_main.rs:29-31`
**Classification:** WARNING
**Status:** confirmed
**Issue:** The storage does not implement `check()`, so the default `ReadWrite` applies (`storage.rs:114`). The factory uses only `settings.basedirs`. With `SCCACHE_LOCAL_RW_MODE=READ_ONLY`, for example in CI jobs for pull requests that must not fill a shared store, slicecache still writes. No message says so.

**Fix:** Pass `settings.fallback_cache.rw_mode` to `SccacheStorage` and return it from `check()`. sccache then wraps the storage in `ReadOnlyStorage`. If you do not want to support the mode, say so in the README.

### WR-06: A relative `SLICECACHE_STORE` gives many sockets and servers, and the wrong store

**File:** `crates/slicecache/src/config.rs:54-61,73-76,136`
**Classification:** WARNING
**Status:** confirmed for the code here and in sccache; the working folders of cargo are from my knowledge of cargo
**Issue:** Each client resolves a relative path against its own working folder. The server runs in the folder of the program (`commands.rs:114`), so it resolves the same value to another place. Cargo compiles a registry crate in the source folder of that crate. With `SLICECACHE_STORE=.cache`:

- each registry crate gets a new folder inside `~/.cargo/registry/src/...`, with its own socket and its own server;
- all these servers want one store, next to the program. The first gets it, and each other one waits 5 s and has no cache;
- `slicecache stats` looks in a third place.

A relative `SLICECACHE_CONFIG` is not found from most folders, which leads to CR-01.

**Fix:** In `from_environment`, refuse relative paths, as the config file already does. This needs the fix of CR-01, or the error leads to port 4226.

### WR-07: `sccache --show-stats` does not always say why there is no cache, as the README claims

**File:** `README.md:30,33`
**Classification:** WARNING
**Status:** confirmed
**Issue:** The claim is true only while our server runs. With no server, for example after the idle exit, sccache makes its answer from its own config (`commands.rs:822-826`). It then shows `Local disk: ".../Mozilla.sccache"`, the user's own cache. A reader must conclude that the program uses that cache. I checked that this call changes nothing there: the disk cache opens only at its first use. In the cases of CR-01, the line can come from the user's own server. `slicecache stats` also works only while a server runs, and the README does not say so here.

**Fix:** Use the storage factory in `empty_server_info`, or print that no server runs. Correct the README to "while the server runs".

## Info

### IN-01: A refused folder gets new files, although the message says that it was not changed

**File:** `crates/slicecache-store-slicefs/src/folder.rs:148-155`, `crates/slicecache/src/sccache_main.rs:44-47`
**Classification:** WARNING (low)
**Status:** confirmed
**Issue:** When `SLICECACHE_STORE` names a private folder of the user with other files, `StoreFolder::open` refuses it and says "it was not changed". The sccache server then makes `sccache.sock` and `sccache.sock.lock` in it. The lock file stays.
**Fix:** Use the fallback folder of CR-01 when the folder is not a store.

### IN-02: A compile that reaches a server at the moment it ends can fail (this is in sccache, not in our change)

**File:** `third_party/sccache/src/commands.rs:743`
**Classification:** WARNING (low)
**Status:** confirmed that the error is not handled; suspected that the short time window is hit in practice
**Issue:** If the server closes its listener after the client connected and before it answered, `request_compile` gives an error and the compile fails. `SCCACHE_IGNORE_SERVER_IO_ERROR` does not cover this call. It can happen at the idle exit and at `--stop-server`.
**Fix:** In our fork, compile locally when `request_compile` fails. Offer the change to the sccache project.

---

_Reviewed: 2026-12-19T13:33:13Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: deep_
