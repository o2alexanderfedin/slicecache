# slicecache

A build cache that keeps each piece of data one time and shares it peer to peer.

**Status: design.** There is no code yet. The design is in [issue #1](https://github.com/o2alexanderfedin/slicecache/issues/1).

The reasons for the main design choices are in [Why slicecache](docs/why.md).

## What it is for

slicecache is for groups of any size that want to share build results without running a cache service:

- one developer with several machines (a laptop, a desktop, a build box);
- a team, a startup or a large organisation;
- an open-source project whose contributors and CI runners help each other.

Each machine keeps a local cache. Machines that run slicecache find each other and send each other the data that they do not have. An object store (S3 or a compatible store) is optional. You can add one as an always-on copy.

## How it works

- **Chunks.** slicecache cuts each cache entry into chunks of 4 to 32 KiB, which the content of the entry decides (FastCDC). It keeps each chunk one time, compressed with zstd. The ID of a chunk is its BLAKE3 hash. Thus the same bytes in two builds, two versions or two machines are kept and sent one time.
- **The store.** The chunks are kept in the chunk store of [SliceFS](https://github.com/o2alexanderfedin/slicefs). slicecache uses it as a library, not through a file system mount.
- **Peers first.** To get a chunk, a machine asks its peers first, then the optional object store. A machine with no peer and no object store is a local cache that keeps each piece of data one time.
- **Integrity.** The ID of a chunk is the hash of its bytes. So a chunk from any peer is checked, and a peer cannot send wrong bytes.
- **Trust.** An entry that maps the inputs of a build step to its result is signed. Each machine has a list of the signers that it trusts, for example the CI of the team or the other machines of the same developer.

## Tools

slicecache does not replace your build tools. It gives them a cache in the forms that they already use:

- [sccache](https://github.com/mozilla/sccache), as a storage backend;
- the cache of the [Remote Execution API](https://github.com/bazelbuild/remote-apis), for Bazel, Buck2 and other clients;
- other tools later (for example Gradle or ccache), if there is a need.

## Design rules

- Each part is a trait with implementations that one composition root injects: the chunk store, the chunker, the transport, the peer discovery, the lookup of entries among peers, the object store, the action cache, the trust policy, the eviction policy, the front end of each tool, and the clock. There are no globals.
- Tests use in-memory parts and a virtual clock.
- The parts that other projects can use (the exchange of chunks by content ID, signed cache entries, the eviction policy) go into small crates with stable traits.
- slicecache uses the SliceFS crates as dependencies, not as copies. It uses existing protocols and libraries where they fit.

## Measured facts

These numbers are from one macOS machine and the SliceFS workspace. See [SliceFS issue #705](https://github.com/o2alexanderfedin/slicefs/issues/705) and [SliceFS PR #707](https://github.com/o2alexanderfedin/slicefs/pull/707).

| Measurement | Result |
|---|---|
| Compile with an empty cache | 125 s wall time, 794 s CPU |
| Compile with a full cache | 38 s wall time, 153 s CPU |
| Old local sccache folder: plain, then in a SliceFS store | 8.4 GiB, then 3.2 GiB |
| One `target/debug` folder: plain, then in a SliceFS store | 11.6 GiB, then 3.7 GiB |
| One new cache of one build: plain, then in a SliceFS store | 239 MiB, then 238 MiB |
| sccache cache folder on a SliceFS FUSE mount, against direct disk | about 11% slower |

The gain comes from many builds, versions and machines, not from one build. The cost of a FUSE mount is the reason that slicecache uses the chunk store as a library.
