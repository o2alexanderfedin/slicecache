# Setup and settings

The [README](../README.md) has the short way to install slicecache and to share the cache. This page has the details: what setup changes, the settings, sharing without the config file, and the local daemon.

## What setup changes

The script checks the download, and puts the programs into `~/.local/share/slicecache/bin`. Then `slicecache setup` writes two lines into the config file of cargo, `~/.cargo/config.toml`:

```toml
[build]
rustc-wrapper = "/home/me/.local/share/slicecache/bin/sccache"
incremental = false
```

If that file has another `rustc-wrapper`, setup changes nothing and says so. To keep one project out, put this into the `.cargo/config.toml` of the project:

```toml
[build]
rustc-wrapper = ""
incremental = true
```

What to know:

- slicecache is the storage layer inside [sccache](https://github.com/mozilla/sccache). One program `sccache` has both.
- Switch it off before you delete the programs. Else cargo does not find its wrapper, and no build works.
- The variables `RUSTC_WRAPPER` and `CARGO_INCREMENTAL` win over the file. Setup warns when they are set.
- If macOS blocks a copy that your browser downloaded, run `xattr -d com.apple.quarantine sccache slicecache` in its folder. The programs have no Apple signature.
- The first build starts a server in the background. `slicecache stats` shows its numbers. sccache ends the server after 10 minutes with no build; the store stays. With a group key the server does not end, because other machines use it.
- `incremental = false` is necessary for the crates of your own workspace, because sccache does not cache incremental builds. Small changes to one crate can then compile more slowly.
- A Rust compile that the sccache server runs uses the jobserver of cargo: the sccache client sends it to the server with the compile. So the compile uses the free jobs of the build as it does with no cache, and the `-j` of cargo holds, also when several builds use one server. When the client cannot send it (Windows, a server on a TCP port, or a build tool that gives no jobserver), the compile gets one job of the build, so a build can take more time than with no cache. Compiles that sccache does not cache, for example proc macros, and the client-side mode are not changed. The server of a release before this one listens on another socket, and a build does not use it: after an update, the first new server stops it, so that the new server gets the store. `slicecache setup` (or `sccache --stop-server`) stops it too.
- On macOS, test programs and other programs are cached too. A program comes from the cache only if each file that the linker read is still the same. Your tests still run each time. `SCCACHE_CACHE_LINKED=0` turns this off. On other systems, sccache does not cache programs.
- Worktrees and clones of a project share entries, as machines do: slicecache sets `SCCACHE_BASEDIRS` to the folder of each compile. Code that reads its folder (`env!("CARGO_MANIFEST_DIR")`, `CARGO_BIN_EXE_<name>`) compiles again. Code that keeps `env!("OUT_DIR")` as data, for example to read a file at run time, compiles again too, also between machines; code that only `include!`s from `OUT_DIR` is shared. A second clone of SliceFS got 530 of 565 entries from the cache, as in the table of the [README](../README.md#performance) ([measurement](measurements/matrix/rust.md)). Set `SCCACHE_BASEDIRS` yourself to change it.
- C/C++: two folders give identical objects only through identical relative paths. slicecache does this for the file paths by itself: it maps the project root to `.` in `__FILE__` and the debug info, and removes it from the key. A `-D` value with an absolute path of the project (`-DDATA_DIR="${CMAKE_SOURCE_DIR}/data"`) is different: slicecache cannot change it. When the code uses the macro, or with `-g3`, a recorded command line, a precompiled header or a module flag, the compile stays per folder. An unused one does not. In a second worktree of a large CMake project, this shared 71 of 724 test compiles, against 0 before ([measurement](measurements/path-defines.md)). To share the others, the project must give the path to the program at run time: [what to change in a C/C++ project, and why](cpp-relocatable-paths.md). In a measurement of the owner with that change, 762 of 763 test compiles in a second worktree were identical.
- A compile through sccache (cargo, or the CMake launcher) waits for the store to open, but all compiles together for at most 3 seconds after each server start. On a busy disk the open can take many seconds. After those 3 seconds and until the open ends, each such compile is a miss, and its entry is not stored: `lost puts` counts these entries. Through ccache, the storage helper waits for the server at most 5 seconds for a get and 8 seconds for a put; see [C and C++](cpp.md#when-slicecache-fails).
- If slicecache cannot start, the build goes on without a cache, and the server tries again every 10 seconds. When the store is only busy (another process has it, for example an old server that still ends), the server tries again every 0.25 seconds and takes the store as soon as it is free. While the server runs, `sccache --show-stats` says why, in the line `Cache location`.
- `sccache --stop-server` stops the server and the servers of older releases, and waits for the end of all of them until 4.5 seconds after its own start, so the whole stop takes at most 5 seconds. `slicecache setup`, which stops the old server, does the same. When the wait takes more than 1 second, both write "slicecache: waiting for the old cache server to end". At its end the server syncs the entries that wait for the disk, for at most 2 seconds; an entry that it cannot sync in this time can be lost, and is then only a miss. On a very busy disk the old server can keep the store a little longer, because a sync that has started must end; the next server then takes the store as soon as it is free. See [Durability](durability.md#what-happens-at-each-event).
- Do not run `slicecache daemon` on the same store. Only one process can have the store, so the other one has no cache.
- You can keep your normal sccache. This program has its own server and ignores `SCCACHE_SERVER_PORT` and `SCCACHE_SERVER_UDS`.
- Paths in `SLICECACHE_*` variables must be absolute.
- C/C++: the limits (compiler versions, IDEs, build folders) and what a fault of slicecache does to a C/C++ build are in [C and C++ builds](cpp.md).

## Share the cache between machines

The short way is in the [README](../README.md#share-the-cache-between-machines): `slicecache setup --share` on the first machine and `slicecache setup --join` on the others.

Machines in the same local network find each other with multicast DNS. If they do not, for example because the network blocks multicast, give the machines a fixed port and a list. The own machine can be in the list, so all machines can have the same file:

```toml
peer_port = 4655
peers = ["desk.local:4655", "192.168.1.20:4655"]
```

- **Firewall.** Allow UDP and TCP on `peer_port`. slicecache uses QUIC, and TCP where QUIC does not work. It uses IPv4 only.
- **Who can read and write.** Each machine with the key can read all entries of the others, and can give them entries. slicecache checks that the data arrives unchanged, but not that a machine compiled it honestly. So give the key only to machines that you trust. To remove a machine, change the key on all others and restart their servers.
- **What others can see.** Anyone who can connect to a machine can see that it runs slicecache, its permanent peer ID and its addresses. Data goes encrypted, and only to machines that prove the key.
- **What is shared.** sccache finds an entry on another machine only if the compiler and the paths in the build are the same. So use the same home folder for cargo on all machines. The project folder can differ, because slicecache sets `SCCACHE_BASEDIRS`.
- **A slow or dead peer** holds up a request for a short time only. When slicecache asks a peer for an entry, it waits at most 1 second. During a copy, it waits at most 10 seconds for each batch of chunks. For a peer that answered fast before, each limit is shorter: 4 times its recent answer time, but at least 0.25 seconds for an ask and 1 second for a batch. A slow answer that comes in time is no fault. After 3 faults in a row the peer is skipped for 30 seconds. Then one request tests it. If that test fails too, the peer is skipped again for twice as long, up to 10 minutes. A peer that has just removed an entry is not at fault. When a peer stops or fails during a copy, the copy goes on at once with another peer that has the entry, and keeps the chunks that it has already. A request waits at most 30 seconds for peers in total. `slicecache stats` counts these events: see [Slow or broken peers](cpp.md#slow-or-broken-peers).
- **Connections to peers** stay open while they are used. One connection serves the requests in both directions. A connection that is not used for 15 minutes closes, on either side, and the next ask opens it again. A ping every 15 seconds finds a dead connection and closes it.

### Without a config file

The variables do the same as the file. Make a key once, and give it to each machine:

```sh
openssl rand -hex 32
```

On each machine, with the same key:

```sh
export SLICECACHE_GROUP_KEY=<the 64 characters>
RUSTC_WRAPPER=~/.local/share/slicecache/bin/sccache CARGO_INCREMENTAL=0 cargo build
```

If the machines do not find each other, add a fixed port and the list:

```sh
export SLICECACHE_PEER_PORT=4655
export SLICECACHE_PEERS=desk.local:4655,192.168.1.20:4655
```

- A server that started without the key keeps running without it. Stop it once with `~/.local/share/slicecache/bin/sccache --stop-server`; the next build starts a server with the key.
- `~/.local/share/slicecache/bin/slicecache stats` shows under `connected` the group members that have an open connection to this machine. A member whose connection closed is not in this count, but it stays a member: the next ask dials it again.
- For C and C++, set `CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER` to the same `sccache` path.

## Settings

A flag wins over a variable, a variable wins over the config file, and the config file wins over the default.

| Setting | Flag | Variable | Key in the file | Default |
|---|---|---|---|---|
| Config file | `--config FILE` | `SLICECACHE_CONFIG` | none, because it names the file | `$XDG_CONFIG_HOME/slicecache/config.toml`, or `~/.config/slicecache/config.toml` |
| Store folder | `--store DIR` | `SLICECACHE_STORE` | `store` | macOS: `~/Library/Caches/slicecache`. Other systems: `$XDG_CACHE_HOME/slicecache`, or `~/.cache/slicecache` |
| Socket | `--socket PATH` | `SLICECACHE_SOCKET` | `socket` | `daemon.sock` in the store folder |
| Largest entry in bytes | `--max-entry-bytes N` | `SLICECACHE_MAX_ENTRY_BYTES` | `max_entry_bytes` | 1073741824 (1 GiB) |
| Disk space of the cache in bytes; 0 is no limit (but the cache always keeps some disk space free, see below) | `--max-store-bytes N` | `SLICECACHE_MAX_STORE_BYTES` | `max_store_bytes` | auto: 25% of the space that the cache can have (what it uses and what is free on its disk), at least 10 GiB and at most 200 GiB |
| Group key: 64 hex characters, from `openssl rand -hex 32` | none, because other users can see the flags of a process | `SLICECACHE_GROUP_KEY` | `group_key` | none: share nothing |
| List of machines | `--peers HOST:PORT,...` | `SLICECACHE_PEERS` | `peers` | none |
| Port for other machines (UDP and TCP) | `--peer-port PORT` | `SLICECACHE_PEER_PORT` | `peer_port` | any free port |
| Find machines in the local network | `--mdns BOOL` | `SLICECACHE_MDNS` | `mdns` | `true` |
| Stage times, one JSON line per get and put (for measurement) | `--timings FILE` | `SLICECACHE_TIMINGS` | `timings` | none: off |
| Sync mode: `lazy` answers a put before its disk sync, `immediate` after it ([durability](durability.md)) | `--durability MODE` | `SLICECACHE_DURABILITY` | `durability` | `lazy` |
| Lazy mode: the longest time in milliseconds from the first put of a batch to its sync | `--sync-interval-ms MS` | `SLICECACHE_SYNC_INTERVAL_MS` | `sync_interval_ms` | 1000 |
| Lazy mode: a batch syncs at once when this many puts wait for it | `--sync-max-pending N` | `SLICECACHE_SYNC_MAX_PENDING` | `sync_max_pending` | 256 |
| C/C++: the project root of a compile, when it holds the source (for a tree with no `.git`, see [C and C++ builds](cpp.md#paths-in-objects-and-debug-info)). The key in the file applies to every project of the user | none, because sccache reads it at each compile, from the environment of the build or the config file | `SLICECACHE_PROJECT_ROOT` | `project_root` | the nearest folder with `.git` above the source, else the folder of the compile |
| C/C++: more folders that each compile treats as the project root ([a dependency outside the project](cpp.md#a-dependency-outside-the-project)). The variable has `:` between them; the key in the file is a list | none, because sccache reads it at each compile, from the environment of the build or the config file | `SLICECACHE_EXTRA_ROOTS` | `extra_roots` | none |
| C/C++: a hit skips the preprocessor ([direct mode](cpp.md#direct-mode)) | none, because the sccache server reads it when it starts, from its environment or the config file | `SLICECACHE_DIRECT_MODE` | `direct_mode` | `false` |
| C/C++: with direct mode, check each direct hit against the preprocessor and count each wrong entry ([verify mode](cpp.md#verify-mode)); it does nothing without direct mode | none, because the sccache server reads it when it starts, from its environment or the config file | `SLICECACHE_VERIFY_DIRECT` | `verify_direct` | `false` |

`slicecache --help` and the help of each subcommand show the same settings. The `slicecache` program and the `sccache` server read the same config file. The settings of the sccache server come from its environment and the config file when it starts; to use new values, stop it with `~/.local/share/slicecache/bin/sccache --stop-server`, and the next build starts it again. The two C/C++ roots are different: `sccache` reads them at each compile, so a new value applies at the next compile.

A variable for a C/C++ root wins also when its value is empty. Thus `SLICECACHE_EXTRA_ROOTS=` switches off the `extra_roots` of the file for one build.

The `sccache` of slicecache sets some settings of sccache. A value that you set wins:

| Variable of sccache | Value that slicecache sets |
|---|---|
| `SCCACHE_BASEDIRS` | the folder of each compile, so that other folders share entries |
| `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS` | all variables except `OUT_DIR`: their values stay in the key |
| `SCCACHE_C_CUSTOM_CACHE_BUSTER` | C/C++ with no project root: your value, then the folders of the compile, so that other folders do not share the entry |
| `SCCACHE_CACHE_LINKED` | `1`: cache test programs and other programs (sccache does this only on macOS) |
| `SCCACHE_IGNORE_SERVER_IO_ERROR` | `1`: compile without the cache when there is no server |
| `SCCACHE_IDLE_TIMEOUT` | `0` with a group key, and for a server that the ccache helper starts: the server does not end |

It ignores `SCCACHE_SERVER_UDS` and `SCCACHE_SERVER_PORT`, because it has its own server.

The timings file gets one line per request: the stage times in microseconds, the entry length and the hex key. It holds no file contents, and it grows with each request, so set it only for a measurement. See [the profile method](measurements/profile.md) for the fields.

The config file is TOML. A path in it must be absolute, or start with `~/` for the home folder of the user. So one file can serve all users:

```toml
store = "~/slicecache-store"
max_entry_bytes = 500000000
extra_roots = ["~/src/googletest"]
```

A `project_root` in the file applies to every project of the user: each compile with its source in that folder gets it as the root, also when a `.git` is below it. Thus a `project_root` of `~/work` makes two clones in `~/work` different projects, and they do not share. Set it only for a folder that holds one project with no `.git`.

`put`, `get` and `stats` need the same store or socket setting as the daemon, or they do not find it.

## The store

- Only your user can open the socket and the store.
- When you set no limit, the cache calculates it again at each check (about each minute), so it follows the free space of the disk. A value that you set is fixed. The rule below for free disk space applies to both.
- At 90% of the limit, the cache starts to remove the entries that were not used for the longest time, down to about 80%, and then frees the chunks that no entry needs. Builds go on meanwhile.
- Each new entry takes its space before it is written. When there is none, the entry is not stored, and the build goes on as without a cache. `slicecache stats` counts these entries as "not stored (full)".
- Entries that were stored or used in the last hour stay. So if the limit is smaller than one build, the cache keeps the first entries of the build, and the next build finds them.
- If the cache is over the limit, for example after you set a lower one, it stays over it until the removal ends, and new entries are not stored until then. On a large store this can take a long time. When the cache is more than 5% over the limit, it removes entries at the first put or within about one minute after the start. If a removal did not end before the last stop, it first frees the chunks of the entries that it removed. The removal can use free disk space for its copies, so it ends sooner, but the store can grow for a short time. The rule below for free disk space still applies.
- The cache also keeps disk space free for other programs: 10 GiB, or 10% of the disk if that is less. When less is free, the cache removes entries as it does over the limit, but a cache below 1 GiB stays as it is. This is always on, also with no limit.
- Builds go on during a removal. An entry that a build stores at the moment when it begins can be lost, and is a miss the next time.
- The sync mode is lazy by default on each system (`--durability immediate` keeps each put waiting for its sync). In lazy mode a get finds a new entry at once, and the entry is on the disk after the sync of its batch or after a graceful stop. A SIGKILL, a crash or a power loss can lose the last batch: those entries are misses, never wrong bytes. See [Durability](durability.md).
- You can delete the store folder when the daemon does not run. You lose only the cache.
- Do not copy the store folder to another machine. It has the key that identifies this machine (`peer.key`), and two machines with the same one do not connect.
- Use a new folder for the store; the daemon makes it. It refuses a folder that other users can open, and a folder that has other files and is not a slicecache store.
- If a byte of the stored data changes on disk, each entry that uses it is a miss, also after you store the entry again. This lasts until you delete the store folder. You never get wrong bytes.

## Try the local daemon

You can also store and get files by hand.

[Build the programs](development.md#build-the-programs), then start the daemon. It prints `ready` and the path of its socket, and it runs until you press Ctrl-C:

```sh
target/release/slicecache daemon
```

In a second terminal, store a file under a key, get it back, and look at the numbers:

```sh
target/release/slicecache put my-key README.md
target/release/slicecache get my-key --output /tmp/copy.md
target/release/slicecache stats
```

A `get` of a key that the cache does not have prints `miss` and has exit code 1. `slicecache stats` prints, for example:

```text
Since the daemon started (0 s)
  hits                    1
  misses                  0
  puts                    1
  errors                  0
  lost puts               0
  direct puts             0
  direct entries dropped  0
  direct removals lost    0
  direct hits             0
  direct misses, no entry 0
  direct misses, changed  0
  direct misses, not allowed 0
  direct misses, fault    0
  direct verify checks    0
  direct verify mismatches 0
  direct verify failed    0
  evicted entries         0
  not stored (full)       0
  served from local store 6522
  served from peers       0
  received from peers     0
  sent to peers           0
  wrong chunks of peers   0
  peer timeouts           0
  other peer faults       0
  peers skipped by breaker 0
  switched to another peer 0
Peers
  connected               0
Store
  entries                 1
  entry bytes             6522
  bytes on disk           81920
  pending puts            0
```

The first group starts at zero each time the daemon starts. The others describe the present. "Received from peers" is what came over the network, so it does not count the chunks that were here already. `slicecache stats --json` gives the same numbers as one JSON object.

- `lost puts` and `pending puts`: lazy puts that were lost and puts that wait for their sync. See [Durability](durability.md).
- The `direct` lines: what direct mode did for C and C++ compiles of the sccache server. See [Direct mode](cpp.md#direct-mode).
- `peer timeouts`, `other peer faults`, `peers skipped by breaker` and `switched to another peer`: peers that were slow or failed. See [Slow or broken peers](cpp.md#slow-or-broken-peers).
- `connected`: the group members that have an open connection to this machine. A member whose connection closed leaves the count, but it stays a member: the next ask dials it again, and then it is in the count again. A member that cannot be dialed again stops being a member.
