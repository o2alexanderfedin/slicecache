# Development

## Build the programs

You need a C compiler and `rustup`, which reads the Rust version from `rust-toolchain.toml`:

```sh
git submodule update --init      # our fork of sccache, in third_party/sccache
cargo build --release -p slicecache    # makes the programs slicecache and sccache
```

Then `target/release/slicecache setup` installs them and switches the cache on. `slicecache --help` shows all commands and settings.

To try the daemon by hand, see [Try the local daemon](setup.md#try-the-local-daemon).

## Design rules

- Each part is a trait with implementations that one composition root injects: the chunk store, the chunker, the transport, the peer discovery, the lookup of entries among peers, the object store, the action cache, the trust policy, the eviction policy, the front end of each tool, and the clock. There are no globals.
- Tests use in-memory parts and a virtual clock.
- The parts that other projects can use (the exchange of chunks by content ID, signed cache entries, the eviction policy) go into small crates with stable traits.
- slicecache uses the SliceFS crates as dependencies, not as copies. It uses existing protocols and libraries where they fit.
