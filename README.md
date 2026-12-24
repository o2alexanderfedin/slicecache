# <img src="docs/assets/slicecache-logo.svg" alt="SliceCache" width="480">

A build cache that keeps each piece of data one time and shares it peer to peer.

**Status: early.** slicecache works as the cache of cargo builds through sccache, and of C and C++ builds through the CMake compiler launcher and through ccache ([C and C++ builds](docs/cpp.md)). Machines with the same group key share their caches. The design is in [issue #1](https://github.com/o2alexanderfedin/slicecache/issues/1).

The reasons for the main design choices are in [Why slicecache](docs/why.md).

## Results at a glance

Each number in these three tables comes from one build, on 2026-12-24. All builds ran back to back on one Mac (Intel Xeon W-3245, 32 threads, macOS 26.2), each with 4 jobs at nice 15. The Rust run and the C/C++ run were at the same time, and other work ran too, so the load average was 17 to 67. The out-of-the-box rows ran later that day, with a load average of 30 to 50. The peer builds ran on two Linux VMs (OrbStack, Ubuntu 24.04) on that Mac: machine A builds cold and fills its cache, and machine B, with an empty cache, builds at another path. **slicecache** is the `sccache` of this repository (for Rust in `RUSTC_WRAPPER`, for C/C++ as the compiler launcher) with its own store. **ccache + slicecache** is ccache with the lines of `slicecache setup --ccache` (the slicecache store keeps the entries). Stock sccache 0.21.0 and stock ccache 4.14 put absolute paths into their keys and outputs, so each is shown two times. **Out of the box** is the tool with no setup: an empty config, the default cache size and modes. **Tuned** is the tool with its documented setup for a second folder, set by hand: `SCCACHE_BASEDIRS` for sccache, `base_dir` for ccache, and `-ffile-prefix-map` in the C/C++ flags. slicecache needs none of this: it sets the base folder and the path map itself. All C/C++ setups except the out-of-the-box ones have the same `-ffile-prefix-map`. Details, tests and raw rows: [Rust report](docs/measurements/matrix/rust.md), [C and C++ report](docs/measurements/matrix/c-cpp.md).

Each cell: hits · wall time / CPU time in seconds. CPU is the build command plus the cache server. "Other folder" is a git worktree of the same commit at another path. "Disk" is the cache folder or store after the cold build. Bold: the lowest CPU time or disk of a column. Compare the times in one table only, and the out-of-the-box times only roughly. "-" in Warm: not measured.

**Rust: SliceFS v2.8.2, `cargo build --workspace --all-targets`**

| Setup | Cold | Warm | Other folder | Peer (machine B, Linux) | Disk |
|---|---|---|---|---|---|
| no cache | 482 / 1,599 | - | - | 345 / 1,244 | - |
| slicecache | 0 of 565 · 689 / 1,726 | 565 of 565 · 116 / **233** | 530 of 565 · 74 / **334** | 318 of 318 · 169 / **926**; 227 MB received for 1,474 MB of entries | 1,028 MiB |
| plain sccache, out of the box | 0 of 320 · 278 / **1,716** | - | 290 of 320 · 200 / 1,387 | needs a cache server | **264 MiB** |
| plain sccache, tuned | 0 of 320 · 278 / 1,773 | 320 of 320 · 182 / 1,214 | 309 of 320 · 243 / 1,433 | needs a cache server | **264 MiB** |

On macOS, slicecache also caches the 245 linked programs (tests and binaries), so it has 565 entries and plain sccache has 320. On Linux, it does not cache links (318 entries). The tuned plain sccache had no `--remap-path-prefix`, and `SCCACHE_BASEDIRS` changes only the cache key. So in the other folder, its hits are outputs of the first folder, and they keep paths of the first folder (at most 19 rlibs; the hits among them were not recorded).

**C: SQLite 3.51.1, 102 compiles and 1 link**

| Setup | Cold | Warm | Other folder | Peer (machine B, Linux) | Disk |
|---|---|---|---|---|---|
| no cache | 27.7 / 54.5 | - | - | 27.8 / 55.6 | - |
| slicecache | 0 of 102 · 31.8 / 59.2 | 102 of 102 · 14.6 / 23.1 | 102 of 102 · 19.2 / 27.7 | 102 of 102 · 13.8 / 16.1; 3.4 MiB received for 8.9 MiB | **3.2 MiB** |
| plain sccache, out of the box | 0 of 102 · 33.8 / 65.4 | - | 2 of 102 · 28.4 / 58.7 | needs a cache server | 5.7 MiB |
| plain sccache, tuned | 0 of 102 · 27.1 / **55.1** | 102 of 102 · 11.3 / 12.8 | 102 of 102 · 16.6 / 18.6 | needs a cache server | 5.7 MiB |
| plain ccache, out of the box | 0 of 102 · 29.3 / 63.6 | - | 0 of 102 · 31.0 / 65.0 | needs a cache server | 11.2 MiB \* |
| plain ccache, tuned | 0 of 102 · 29.6 / 65.0 | 102 of 102 · 11.5 / **11.8** | 102 of 102 · 16.1 / **16.4** | needs a cache server | 11.2 MiB \* |
| ccache + slicecache | 0 of 102 · 59.1 / 56.7 | 102 of 102 · 13.3 / 14.9 | 102 of 102 · 19.9 / 16.0 | 102 of 102 · 15.3 / **16.0**; 3.7 MiB received for 9.6 MiB | 10.7 MiB \* |

\* About 6.7 MiB of this is fixed files of ccache (stats and an inode cache), not entries.

**C++: abseil-cpp 0421b82 with its tests, 439 compiles**

| Setup | Cold | Warm | Other folder | Peer (machine B, Linux) | Disk |
|---|---|---|---|---|---|
| no cache | 418.8 / 1,584.3 | - | - | 348.5 / 1,381.6 | - |
| slicecache | 2 of 439 · 563.0 / 1,790.5 | 439 of 439 · 56.9 / 273.3 | 439 of 439 · 72.8 / 321.4 | 439 of 439 · 45.3 / 158.7; 162.8 MiB received for 1,006.8 MiB | 162.9 MiB |
| plain sccache, out of the box | 2 of 439 · 405.3 / 1,637.5 | - | 6 of 439 · 409.4 / 1,637.0 | needs a cache server | 208.0 MiB |
| plain sccache, tuned | 2 of 439 · 369.6 / 1,492.3 | 439 of 439 · 21.2 / 134.5 | 439 of 439 · 19.1 / **128.8** | needs a cache server | 206.8 MiB |
| plain ccache, out of the box | 2 of 439 · 447.3 / 1,543.2 | - | 2 of 439 · 434.3 / 1,719.2 | needs a cache server | 162.7 MiB |
| plain ccache, tuned | 2 of 439 · 373.8 / **1,418.9** | 439 of 439 · 22.3 / **133.1** | 439 of 439 · 26.1 / 150.3 | needs a cache server | **162.6 MiB** |
| ccache + slicecache | 2 of 439 · 449.8 / 1,608.1 | 439 of 439 · 29.9 / 159.4 | 439 of 439 · 21.4 / 135.1 | 439 of 439 · 40.8 / **104.3**; 169.3 MiB received for 1,022.6 MiB | 186.0 MiB |

What the tables show:

- slicecache and the tuned tools got all hits in the same folder and in the other folder for C and C++. For Rust, slicecache got 530 of 565 in the other folder, and tuned plain sccache 309 of 320.
- Out of the box, the plain tools share little or nothing between folders. In the other folder, plain ccache got 0 of 102 hits (SQLite) and 2 of 439 (abseil), and plain sccache 2 of 102 and 6 of 439. So that build used about the CPU time of a cold build (abseil: 1,719.2 s and 1,637.0 s, against 150.3 s and 128.8 s when tuned). For Rust, plain sccache got 290 of 320: all 12 path crates (the code of the project itself) compiled again (and 18 crates from crates.io). The other crates from crates.io hit only because `~/.cargo/registry` has the same path for both folders. Also, some out-of-the-box sccache hits keep paths of the first folder: 1 object in SQLite and 4 in abseil.
- Only the slicecache setups share a cache between machines with no cache server. Machine B got all entries from machine A and received 15 to 17% of the entry bytes (Rust and abseil), because equal chunks are sent one time and are compressed.
- On a C/C++ hit, tuned plain sccache and plain ccache use about half the CPU of slicecache (abseil warm: 134.5 s and 133.1 s against 273.3 s). slicecache has no direct mode on this path, so it runs the preprocessor for each hit. ccache + slicecache (159.4 s) is near plain ccache. The cold abseil build also used less CPU with the tuned plain tools (1,492.3 s and 1,418.9 s against 1,790.5 s).
- For Rust on macOS, slicecache used 233 s of CPU on a warm build against 1,214 s for tuned plain sccache, mostly because it also caches the linked programs. Its store is about 4 times larger for the same reason, so the two disk figures do not hold the same content.
- On disk, the slicecache store is smaller than the plain sccache folder for SQLite and abseil, and about equal to plain ccache for abseil. The store gains more across versions and machines than within one build (see [Measured facts](#measured-facts)).

## Install

On macOS or Linux, run one command on each machine:

```sh
curl -fsSL https://github.com/o2alexanderfedin/slicecache/releases/latest/download/install.sh | sh
```

That is all. All cargo projects of your user now share one cache, also in an IDE, and no project needs a change. CMake projects use the cache too, in new build folders ([C and C++ builds](docs/cpp.md)).

| To do this | Run |
|---|---|
| Use it for C and C++ | read [C and C++ builds](docs/cpp.md) |
| Use it as the remote storage of ccache (4.13 or later) | the same command, with `-s -- --ccache` at its end ([ccache](docs/cpp.md#ccache)) |
| Share the cache with your other machines | the same command, with `-s -- --share` at its end. It shows a group key |
| Add a machine to the group | the same command on that machine, with `-s -- --join` at its end. It asks for the key |
| Update | the same command again |
| See the numbers | `~/.local/share/slicecache/bin/slicecache stats` |
| Switch it off | `~/.local/share/slicecache/bin/slicecache setup --off` |
| Remove it | switch it off, then delete `~/.local/share/slicecache` and the [store folder](#settings) |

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
- On macOS, test programs and other programs are cached too. A program comes from the cache only if each file that the linker read is still the same. Your tests still run each time. `SCCACHE_CACHE_LINKED=0` turns this off. On other systems, sccache does not cache programs.
- Worktrees and clones of a project share entries, as machines do: slicecache sets `SCCACHE_BASEDIRS` to the folder of each compile. Code that reads its folder (`env!("CARGO_MANIFEST_DIR")`, `CARGO_BIN_EXE_<name>`) compiles again. Code that keeps `env!("OUT_DIR")` as data, for example to read a file at run time, compiles again too, also between machines; code that only `include!`s from `OUT_DIR` is shared. A second clone of SliceFS got 529 of 564 compiles from the cache, 290 without it ([measurement](docs/measurements/share-across-folders.md)). Set `SCCACHE_BASEDIRS` yourself to change it.
- C/C++: two folders give identical objects only through identical relative paths. slicecache does this for the file paths by itself: it maps the project root to `.` in `__FILE__` and the debug info, and removes it from the key. A `-D` value with an absolute path of the project (`-DDATA_DIR="${CMAKE_SOURCE_DIR}/data"`) is different: slicecache cannot change it. When the code uses the macro, or with `-g3`, a recorded command line, a precompiled header or a module flag, the compile stays per folder. An unused one does not. In a second worktree of a large CMake project, this shared 71 of 724 test compiles, against 0 before ([measurement](docs/measurements/path-defines.md)). To share the others, the project must give the path to the program at run time: [what to change in a C/C++ project, and why](docs/cpp-relocatable-paths.md). In a measurement of the owner with that change, 762 of 763 test compiles in a second worktree were identical.
- If slicecache cannot start, the build goes on without a cache, and the server tries again every 10 seconds. While the server runs, `sccache --show-stats` says why, in the line `Cache location`.
- Do not run `slicecache daemon` on the same store. Only one process can have the store, so the other one has no cache.
- You can keep your normal sccache. This program has its own server and ignores `SCCACHE_SERVER_PORT` and `SCCACHE_SERVER_UDS`.
- Paths in `SLICECACHE_*` variables must be absolute.
- C/C++: the limits (compiler versions, IDEs, build folders) and what a fault of slicecache does to a C/C++ build are in [C and C++ builds](docs/cpp.md).

## What it is for

slicecache is for groups of any size that want to share build results without running a cache service:

- one developer with several machines (a laptop, a desktop, a build box);
- a team, a startup or a large organisation;
- an open-source project whose contributors and CI runners help each other.

Each machine keeps a local cache. Machines that run slicecache find each other and send each other the data that they do not have. Today this works when the machines can connect to each other directly, for example in one local network. Planned: machines in different networks, and an optional object store (S3 or a compatible store) as an always-on copy.

## Build the programs

You need a C compiler and `rustup`, which reads the Rust version from `rust-toolchain.toml`:

```sh
git submodule update --init      # our fork of sccache, in third_party/sccache
cargo build --release -p slicecache    # makes the programs slicecache and sccache
```

Then `target/release/slicecache setup` installs them and switches the cache on. `slicecache --help` shows all commands and settings.

## Share the cache between machines

Machines share their caches when they have the same group key. Without a key, nothing listens on the network.

1. On the first machine, run `slicecache setup --share`. It makes a key and shows it.
2. On each other machine, run `slicecache setup --join` and give it the key.

Both write the key into `~/.config/slicecache/config.toml`, which only your user can read:

```toml
group_key = "the 64 characters"
```

`slicecache stats` shows the number of connected peers. To add a machine, give it the key.

Machines in the same local network find each other with multicast DNS. If they do not, for example because the network blocks multicast, give the machines a fixed port and a list. The own machine can be in the list, so all machines can have the same file:

```toml
peer_port = 4655
peers = ["desk.local:4655", "192.168.1.20:4655"]
```

- **Firewall.** Allow UDP and TCP on `peer_port`. slicecache uses QUIC, and TCP where QUIC does not work. It uses IPv4 only.
- **Who can read and write.** Each machine with the key can read all entries of the others, and can give them entries. slicecache checks that the data arrives unchanged, but not that a machine compiled it honestly. So give the key only to machines that you trust. To remove a machine, change the key on all others and restart their servers.
- **What others can see.** Anyone who can connect to a machine can see that it runs slicecache, its permanent peer ID and its addresses. Data goes encrypted, and only to machines that prove the key.
- **What is shared.** sccache finds an entry on another machine only if the compiler and the paths in the build are the same. So use the same home folder for cargo on all machines. The project folder can differ, because slicecache sets `SCCACHE_BASEDIRS`.
- **A slow or dead peer** holds up one request for at most 1 second when slicecache asks for an entry, or 30 seconds during a copy. Then it is not asked for 30 seconds.

## Try the local daemon

You can also store and get files by hand.

[Build the programs](#build-the-programs), then start the daemon. It prints `ready` and the path of its socket, and it runs until you press Ctrl-C:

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
  evicted entries         0
  not stored (full)       0
  served from local store 6522
  served from peers       0
  received from peers     0
  sent to peers           0
  wrong chunks of peers   0
Peers
  connected               0
Store
  entries                 1
  entry bytes             6522
  bytes on disk           81920
```

The first group starts at zero each time the daemon starts. The others describe the present. "Received from peers" is what came over the network, so it does not count the chunks that were here already. `slicecache stats --json` gives the same numbers as one JSON object.

### Settings

A flag wins over a variable, a variable wins over the config file, and the config file wins over the default.

| Setting | Flag | Variable | Key in the file | Default |
|---|---|---|---|---|
| Config file | `--config FILE` | `SLICECACHE_CONFIG` | - | `$XDG_CONFIG_HOME/slicecache/config.toml`, or `~/.config/slicecache/config.toml` |
| Store folder | `--store DIR` | `SLICECACHE_STORE` | `store` | macOS: `~/Library/Caches/slicecache`. Other systems: `$XDG_CACHE_HOME/slicecache`, or `~/.cache/slicecache` |
| Socket | `--socket PATH` | `SLICECACHE_SOCKET` | `socket` | `daemon.sock` in the store folder |
| Largest entry in bytes | `--max-entry-bytes N` | `SLICECACHE_MAX_ENTRY_BYTES` | `max_entry_bytes` | 1073741824 (1 GiB) |
| Disk space of the cache in bytes; 0 is no limit (but the cache always keeps some disk space free, see below) | `--max-store-bytes N` | `SLICECACHE_MAX_STORE_BYTES` | `max_store_bytes` | auto: 25% of the space that the cache can have (what it uses and what is free on its disk), at least 10 GiB and at most 200 GiB |
| Group key | none, because other users can see flags | `SLICECACHE_GROUP_KEY` | `group_key` | none: share nothing |
| List of machines | `--peers HOST:PORT,...` | `SLICECACHE_PEERS` | `peers` | empty |
| Port for other machines (UDP and TCP) | `--peer-port PORT` | `SLICECACHE_PEER_PORT` | `peer_port` | any free port |
| Find machines in the local network | `--mdns BOOL` | `SLICECACHE_MDNS` | `mdns` | `true` |

The config file is TOML. Paths in it must be absolute, and `~` does not work there:

```toml
store = "/Users/me/slicecache-store"
max_entry_bytes = 500000000
```

`put`, `get` and `stats` need the same store or socket setting as the daemon, or they do not find it.

### What to know

- Only your user can open the socket and the store.
- When you set no limit, the cache calculates it again at each check (about each minute), so it follows the free space of the disk. A value that you set is fixed. The rule below for free disk space applies to both.
- At 90% of the limit, the cache starts to remove the entries that were not used for the longest time, down to about 80%, and then frees the chunks that no entry needs. Builds go on meanwhile.
- Each new entry takes its space before it is written. When there is none, the entry is not stored, and the build goes on as without a cache. `slicecache stats` counts these entries as "not stored (full)".
- Entries that were stored or used in the last hour stay. So if the limit is smaller than one build, the cache keeps the first entries of the build, and the next build finds them.
- If the cache is already over the limit, for example after you set a lower one, it stays over it until the removal ends.
- The cache also keeps disk space free for other programs: 10 GiB, or 10% of the disk if that is less. When less is free, the cache removes entries as it does over the limit, but a cache below 1 GiB stays as it is. This is always on, also with no limit.
- Builds go on during a removal. An entry that a build stores at the moment when it begins can be lost, and is a miss the next time.
- You can delete the store folder when the daemon does not run. You lose only the cache.
- Do not copy the store folder to another machine. It has the key that identifies this machine (`peer.key`), and two machines with the same one do not connect.
- Use a new folder for the store; the daemon makes it. It refuses a folder that other users can open, and a folder that has other files and is not a slicecache store.
- If a byte of the stored data changes on disk, each entry that uses it is a miss, also after you store the entry again. This lasts until you delete the store folder. You never get wrong bytes.

## Share disk space between worktrees

Each git worktree of a Rust project has its own `target/` folder, and most modules in them are the same. This command makes equal disk blocks use the disk one time. It needs no daemon:

```sh
slicecache share-target                          # the target/ of each worktree of this repository
slicecache share-target one/target two/target    # or the folders that you name
```

- The files stay separate. Contents, dates, permissions and hard links do not change, so cargo compiles nothing again, and a build in one worktree never changes another one.
- It refuses to run while cargo compiles in one of the folders. A build that starts during the run waits. Cargo has no lock while tests or programs run, so do not run the command while they write files into `target/debug` or `target/release`.
- New builds make new files, so run it again from time to time. It skips the files that it has shared before, so name all folders in the first run.
- If you stop the command in the middle, all files stay complete and correct. Some hard links can become separate files, and cargo can compile a few crates again.
- It leaves a file alone when the file has another group or its own extended attributes. On macOS it does not see an access control list (ACL) on a file, and the file loses it.
- It needs a file system that can share blocks, with all folders on one volume: APFS on macOS, or Btrfs or XFS on Linux. On another one it says so and changes nothing.

## How it works

- **Chunks.** slicecache cuts each cache entry into chunks of 4 to 32 KiB, which the content of the entry decides (FastCDC). It keeps each chunk one time, compressed with zstd. The ID of a chunk is its BLAKE3 hash. Thus the same bytes in two builds, two versions or two machines are kept and sent one time.
- **The store.** The chunks are kept in the chunk store of [SliceFS](https://github.com/o2alexanderfedin/slicefs). slicecache uses it as a library, not through a file system mount.
- **Peers first.** To get an entry, a machine asks its peers for the list of its chunks, and then only for the chunks that it does not have. Later, it can ask an optional object store after them. A machine with no peer and no object store is a local cache that keeps each piece of data one time.
- **Integrity.** The ID of a chunk is the hash of its bytes. So a chunk from any peer is checked, and a peer cannot send wrong bytes.
- **Trust.** Today, all machines with the group key trust each other. Later, an entry that maps the inputs of a build step to its result is signed, and each machine has a list of the signers that it trusts, for example the CI of the team.

## Tools

slicecache does not replace your build tools. It gives them a cache in the forms that they already use:

- [sccache](https://github.com/mozilla/sccache), as its storage layer, in one process;
- the cache of the [Remote Execution API](https://github.com/bazelbuild/remote-apis), for Bazel, Buck2 and other clients;
- [ccache](https://ccache.dev) 4.13 or later, as its remote storage, through the helper program `ccache-storage-slicecache` ([C and C++ builds](docs/cpp.md#ccache));
- other tools later (for example Gradle), if there is a need.

## Design rules

- Each part is a trait with implementations that one composition root injects: the chunk store, the chunker, the transport, the peer discovery, the lookup of entries among peers, the object store, the action cache, the trust policy, the eviction policy, the front end of each tool, and the clock. There are no globals.
- Tests use in-memory parts and a virtual clock.
- The parts that other projects can use (the exchange of chunks by content ID, signed cache entries, the eviction policy) go into small crates with stable traits.
- slicecache uses the SliceFS crates as dependencies, not as copies. It uses existing protocols and libraries where they fit.

## Measured facts

All numbers are from real builds on macOS (Intel Xeon W-3245, 32 threads) unless the row says Linux. Other programs used the machine at the same time, so small differences in time mean little. "CPU" is the CPU time of the compilers and the cache server together.

### Rust: the SliceFS workspace

`cargo build --workspace --all-targets`, with test programs in the cache. Details: [sccache-front.md](docs/measurements/sccache-front.md), [share-across-folders.md](docs/measurements/share-across-folders.md).

| Build | Hits | Time | CPU |
|---|---|---|---|
| No cache | none | 71, 64, 68 s | about 950 s |
| Full cache, same folder | 552 of 552 lookups | 32, 31, 36 s | about 56 s for cargo and rustc |
| Second clone in another folder (a worktree is the same case) | 529 of 564 | 53 s (first clone: 165 s) | |

Without `SCCACHE_BASEDIRS`, the second clone got 290 of 564 from the cache (342 for plain sccache with `SCCACHE_BASEDIRS`). slicecache sets it for each compile itself.

### Rust: two machines

Machine B builds slicecache with an empty cache and gets the results from peer A. Two Linux machines (OrbStack) on one Mac; `tc netem` limits the network. Details: the Phase 5 summary in `.planning/milestones/v1.0-phases/05-two-machine-lan-spike/`.

| Build on B (`cargo build`, debug, median of 3) | Time | Against no cache |
|---|---|---|
| No cache | 47.5 s | 100% |
| Empty cache, peer A, full speed | 23.6 s | 50% |
| Empty cache, peer A, 1 Gbit/s | 26.8 s | 56% |
| Empty cache, peer A, 100 Mbit/s | 36.9 s | 78% |
| Full local cache | 11.8 s | 25% |

B got 804 of 809 requests from the cache, with 0 wrong chunks. It used 1,417 MB of entries and received 243 MB (17%), because equal chunks are sent one time and chunks are compressed.

### C/C++: abseil-cpp

Debug build with tests, 439 compiles, Apple clang 21, through the CMake launcher that `slicecache setup` sets. Details: [cmake-front.md](docs/measurements/cmake-front.md).

| Build | Hits | Time | CPU |
|---|---|---|---|
| No cache | none | 90 s | 1567 s |
| Empty cache | 1 | 134 s | 1726 s |
| Full cache, 3 builds | 439 of 439 | 27, 17, 18 s | 335, 356, 352 s |
| Second folder (git worktree) | 439 of 439 | 16 s | 365 s |
| Next commits c2, c3, c4 | 438, 377, 439 | 17, 51, 16 s | 350, 804, 361 s |

A build with a full cache uses about 4.5 times less CPU than a build with no cache. No object of the second folder holds a path of the first folder, and the abseil tests pass (359 of 359) on the cached builds.

### C++: a private project

A private project of the owner: 377 compiles with LLVM 22 clang and libc++, slicecache against plain ccache (default zstd compression). Details: [cmake-front.md](docs/measurements/cmake-front.md#clang2rust-on-macos).

| Build | slicecache | plain ccache |
|---|---|---|
| Cold, CPU | 9,419 s | 8,983 s |
| Full cache, 2 builds | 377 of 377, 714 and 742 s of CPU | 377 of 377, 668 and 847 s of CPU |
| Second folder (git worktree) | 375 of 377 | 375 of 377 |
| Disk, one build (9,301 MiB of plain entries) | 1,719 MiB | 1,929 MiB |

A build with a full cache uses about 13 times less CPU than a cold build, with both tools. The 2 misses in the second folder come from code that uses a path of its build folder (a `-D` value). No cache can share these; [cpp-relocatable-paths.md](docs/cpp-relocatable-paths.md) shows the project change that makes them shareable. Computed for one sccache entry per distinct object file (zstd level 1), the same build is 1,927 MiB.

### Disk space

| Measurement | Result |
|---|---|
| Old local sccache folder (Rust): plain, then in a SliceFS store | 8.4 GiB, then 3.2 GiB |
| One `target/debug` folder: plain, then in a SliceFS store | 11.6 GiB, then 3.7 GiB |
| abseil-cpp, 4 commits: plain entries, then in the store | the store holds them in 22.5% of their size |
| abseil-cpp, one build: in the store, against one zstd file for each object (computed) | 162 MiB, against 136 MiB |
| abseil-cpp, one changed commit (c3): added to the store, against one zstd file for each object | 21.6 MiB, against 42.7 MiB |
| One new cache of one build: plain, then in a SliceFS store | 239 MiB, then 238 MiB |
| sccache cache folder on a SliceFS FUSE mount, against direct disk | about 11% slower |

The gain in disk space comes from many builds, versions and machines, not from one build. The cost of a FUSE mount is the reason that slicecache uses the chunk store as a library. Earlier numbers: [SliceFS issue #705](https://github.com/o2alexanderfedin/slicefs/issues/705) and [SliceFS PR #707](https://github.com/o2alexanderfedin/slicefs/pull/707).

## License

slicecache has the [MIT license](LICENSE). Our fork of sccache in `third_party/sccache` keeps its own license, Apache 2.0.
