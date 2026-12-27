# <img src="docs/assets/slicecache-logo.svg" alt="SliceCache" width="480">

A build cache that keeps each piece of data one time and shares it peer to peer.

**Status: early.** slicecache works as the cache of cargo builds through sccache, and of C and C++ builds through the CMake compiler launcher and through ccache ([C and C++ builds](docs/cpp.md)). Machines with the same group key share their caches. The design is in [issue #1](https://github.com/o2alexanderfedin/slicecache/issues/1).

The reasons for the main design choices are in [Why slicecache](docs/why.md).

## Performance

Same commit, same Mac, 4 jobs per build, the same conditions for each tool. sccache 0.21 and ccache 4.14 use their default settings.

**Hits when the code is built in a second folder** (a git worktree):

| Project | slicecache | sccache | ccache |
|---|---|---|---|
| Rust: SliceFS | 530 of 565 | 290 of 320 | - |
| C: SQLite | 102 of 102 | 2 of 102 | 0 of 102 |
| C++: abseil | 439 of 439 | 6 of 439 | 2 of 439 |

sccache and ccache use absolute paths. To share between folders, they need settings by hand (`SCCACHE_BASEDIRS`, `base_dir`, `-ffile-prefix-map`). slicecache needs no settings.

**An empty machine gets the cache from a peer** (two Linux VMs):

| Project | Build with no cache | Build from the peer | Data received |
|---|---|---|---|
| Rust: SliceFS | 345 s | 169 s | 15% of the cache entries |
| C: SQLite | 28 s | 14 s | 38% |
| C++: abseil | 349 s | 45 s | 16% |

sccache and ccache cannot do this without a cache server.

**CPU time of a build with a full cache** (sccache and ccache with the settings for a second folder):

| Project | No cache | slicecache | sccache | ccache |
|---|---|---|---|---|
| Rust: SliceFS | 1,599 s | 233 s | 1,214 s | - |
| C: SQLite | 55 s | 23 s | 13 s | 12 s |
| C++: abseil | 1,584 s | 273 s | 135 s | 133 s |

For Rust, slicecache also caches the linked test programs. For C and C++, sccache and ccache skip the preprocessor on a hit, and slicecache does not yet ([#92](https://github.com/o2alexanderfedin/slicecache/issues/92)).

All rows, disk use and setups: [Rust](docs/measurements/matrix/rust.md), [C and C++](docs/measurements/matrix/c-cpp.md).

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
| Remove it | switch it off, then delete `~/.local/share/slicecache` and the [store folder](docs/setup.md#settings) |

What setup changes, how to keep one project out, and what to know: [Setup and settings](docs/setup.md).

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

Without the config file, without multicast, the firewall and who can read what: [Setup and settings](docs/setup.md#share-the-cache-between-machines).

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

## More measurements

- [Rust and C/C++ across cache setups](docs/measurements/matrix/)
- [C/C++ through CMake: abseil, a private C++ project, Linux, two machines](docs/measurements/cmake-front.md)
- [Rust through sccache](docs/measurements/sccache-front.md) and [across folders](docs/measurements/share-across-folders.md)

## License

slicecache has the [MIT license](LICENSE). Our fork of sccache in `third_party/sccache` keeps its own license, Apache 2.0.
