# Why slicecache

slicecache is a build cache that keeps each piece of data one time. Machines share it directly with each other, with no cache service to run. It is meant to work for one person with two machines and for an organisation with many thousands. This document gives the reasons for the main design choices.

**Status:** design. Only the measurement tool exists today. Numbers come from [the dedup report](measurements/phase-01-dedup.md) and [the sharing and chunk size tests](measurements/sharing-and-chunk-size.md), unless the text says "estimate" or "not measured".

| Question | Answer |
|---|---|
| Why a new cache? | Builds waste time and disk in equal measure, and a shared cache today means a service that somebody must run and pay for |
| Why chunks? | Build outputs are rarely identical files, but they hold many identical parts |
| Why peer to peer? | The data is already on a teammate's machine |
| Why no always-on copy? | Anything in a cache can be built again |
| How do machines find each other? | mDNS on one network; a DHT when members are on different networks |
| Who may take part? | Only machines with a certificate from an issuer that the group trusts |
| How large can a group be? | No fixed limit. The lookup method must change as the group grows |

## The two problems

**Time.** The same code is compiled again in each worktree, on each machine and in CI. A full cache cuts the CPU time of a SliceFS build by 74% without tests, and by 33% with tests, because sccache does not cache test binaries.

**Disk.** Each worktree, branch and version keeps its own copy of almost the same data. A real sccache folder of 8.4 GiB needs 2.6 GiB in a chunk store.

## Why chunks

Whole-file dedup is simpler, but it finds almost nothing: 3.3 MiB in that 8.4 GiB folder. Chunk dedup finds the parts that did not change inside files that did.

Tools also compress their entries, and compression hides equal parts. So slicecache decodes an entry before it cuts it. On the aged cache this makes the store 19% smaller.

**The gain depends on the data.** Over 20 nearby commits of one project, the store is only 13% smaller than the sccache folder. The large gains come from many worktrees, machines and projects.

## Why a chunk size for each format

Each kind of entry can have its own chunk size. The measurements say how much this is worth:

| Entries | Average chunk | Reason |
|---|---|---|
| Default, C/C++ | 8 KiB | Best or close to best everywhere |
| Go | 4 KiB | Store 6% smaller, and 15% less new data for each change |
| Rust | 8 KiB now, 16 KiB is an option | Same size within 2%, with half as many chunks to look up and send |
| Java | 8 KiB | Too little data to choose another value |

Three rules keep this safe:

1. **The size belongs to the entry format, not to the machine.** All peers must cut the same format in the same way. If not, equal data gets different chunks and nothing is shared.
2. **A change of size is a format change.** Old entries stay readable, but new entries do not share chunks with them.
3. **Fix the format first.** Fixed timestamps made the Java store 10 times smaller. No chunk size came close to that.

The `Chunker` is already an injected part, so each front end can be given its own. SliceFS sets one chunk size for each open store, but it also accepts chunks that the caller cut. Mixed sizes in one store look possible and need a test in Phase 2.

## Why peer to peer, with no always-on copy

A cache can lose data safely. If no peer has an entry, the tool compiles, as it does today. So slicecache needs no server, no S3 bucket and no machine that is always on.

The price is fewer hits. A result that was just built is on one machine only, and it is out of reach while that machine sleeps. This costs time, never correctness. A group that wants more hits can keep one ordinary node running or add S3 later. Both stay optional.

Three rules follow:

- A lookup has a short deadline. A slow or absent peer is a miss.
- An error in slicecache is a miss, never a failed build.
- A machine with no network uses its local store.

## How machines find each other

Discovery answers one question: "which peers exist, and at which address?" It does **not** decide who is trusted, and it does not say who has which chunk. For that, a node looks up the entry, then fetches the chunks that it lacks from a peer that has it. [How large a group can be](#how-large-a-group-can-be) says how the lookup works at each size.

### mDNS: everyone is on the same network

A node announces itself on the local network, and the others hear it. There is nothing to configure and no server.

| Use mDNS for | mDNS does not work for |
|---|---|
| A team in one office | Peers behind a different router or in another subnet |
| One person with a laptop, a desktop and a build box | Guest Wi-Fi that keeps clients apart |
| Several agents or VMs on one host, if they share its network | Most VPNs, cloud networks and default Docker networks |

**This is the default, and it is enough for a group on one network.** If the network blocks mDNS, a fixed list of peer addresses does the same job.

Any device on the network can hear the announcements. So a node announces only its peer ID and addresses, never the name of the team or project.

### DHT: members are on different networks

A distributed hash table (Kademlia) spreads the list of peers over the peers themselves. A node that knows one member can find the others.

| Use a DHT for | A DHT does not solve |
|---|---|
| Remote teams and people at home | The first contact: a node must know at least one reachable member |
| Open-source contributors in many places | Passing through NAT: other parts of libp2p do that, see below |
| Groups whose members and addresses change often | Trust: the DHT says who is there, not who is allowed |

Rules for the DHT:

- **It is private to the group.** It has its own protocol name and does not join the public IPFS network.
- **It never holds chunks.** One SliceFS build has about 67,000 chunks but only 387 entries. The DHT holds peers and, in a large group, which peers have an entry. A peer that has the entry also has its chunks.
- **Only certified nodes enter it.** See the next section.

### NAT: libp2p handles it

Most machines at home or in an office are behind NAT, so others cannot connect to them directly. libp2p has the parts for this, and slicecache uses them instead of its own:

| libp2p part | What it does |
|---|---|
| AutoNAT | Tells a node if others can reach it |
| UPnP | Asks the router to open a port |
| Hole punching (DCUtR) | Two nodes behind NAT make a direct connection, with a short first contact through a relay |
| Circuit Relay v2 | Carries the traffic when no direct connection is possible |

Hole punching needs a first contact, so a group whose members are all behind NAT needs one node that others can reach. Any slicecache node with a reachable address can do this. It is not a cache service: it stores no extra data, and if it stops, connections that are already direct continue.

Hole punching does not work with every router. Then the traffic goes through the relay, which is slower, or the lookup is a miss. Members on one network do not need any of this.

### Which one to use

| Situation | Discovery |
|---|---|
| One network | mDNS |
| One network that blocks mDNS | Fixed peer list |
| Office and remote members | mDNS and DHT together |
| All members remote | DHT, with libp2p NAT traversal and one reachable node |
| One machine, or offline | None |

### Pluggable by design

Each method implements the same `Discovery` trait and only reports peers that it found. The composition root reads the config and injects one method, several or none. The rest of the program does not know which ones run, and tests inject an in-memory one.

```mermaid
flowchart LR
  C[Config] --> R[Composition root]
  R --> M[mDNS]
  R --> S[Fixed list]
  R --> D[DHT]
  M --> P[Found peers]
  S --> P
  D --> P
  P --> T{Valid team certificate?}
  T -- no --> X[Refuse]
  T -- yes --> E[Ask for entries, fetch chunks]
```

## How large a group can be

Most of the design does not depend on the number of nodes. A chunk is checked by its hash, and a certificate is checked offline, in the same way for 2 nodes or 100,000. More nodes also help: popular data has more copies, so there are more places to get it from.

Four things do depend on the number, and each has a known answer. None of this is measured yet.

| What breaks | Why | Answer |
|---|---|---|
| Asking every peer | A SliceFS build makes 320 lookups. With 1,000 peers, that is 320,000 requests for one build | Ask a few near peers first, then look up the entry in the DHT. The steps grow with the logarithm of the group size |
| A connection to every peer | Each node would hold thousands of connections | Each node keeps a limited number of neighbours |
| mDNS alone | It reaches one network segment, and every node hears every announcement | mDNS for near peers, a DHT for the rest |
| One issuer and equal rights | One bad publisher could affect everyone, and one admin cannot approve everyone | An issuer for each team or project. Each node chooses the issuers that it trusts, and `publish` goes to few nodes, such as CI |

| Group | Lookup | Trust |
|---|---|---|
| Up to tens of nodes | Ask all peers | One issuer |
| Hundreds to thousands | Near peers, then the DHT | An issuer for each team |
| Tens of thousands and more | The same, with a separate peer group for each project | The same, and only CI publishes shared entries |

The sizes are estimates. Two facts help large groups: machines only share results for code that they both build, so a group splits by project in a natural way, and each lookup has a deadline, so a slow lookup is a miss.

The first version asks all peers. The lookup is an injected part of its own (`PeerLookup`), like discovery, so a DHT lookup can replace it without a change to the rest.

## How a node proves who it is

A chunk is safe from anyone, because its name is the hash of its bytes. **The risky part is the entry**, which says "for these inputs, this is the result". A false entry puts wrong code into a build that looks fine. So nodes need identity, and entries need signatures.

slicecache follows the same principles as [o2.services](https://github.com/o2alexanderfedin/o2.services), which applies them between libp2p nodes. Only the principles are shared: slicecache has its own implementation and does not depend on o2.services.

### The principles

| Principle | What it means in slicecache |
|---|---|
| Node key (Ed25519) | The identity of a machine, and its libp2p peer ID. The private key never leaves the machine |
| User key (Ed25519) | The identity of a person. One person can own several machines |
| Issuer key | Signs certificates for the team. Each node pins the issuers that it trusts |
| Node certificate | Says "this node key belongs to this user", with a start and an end time |
| Enrolment in two steps | The issuer sends a random number, and the node signs it. An old request cannot be used again |
| Offline check | A node checks a certificate with the pinned issuer key, with no call to a server |
| Expiry as removal | There is no revocation list. A removed machine gets no new certificate |
| Delegation chains | Signed rights that end at a fixed time, for example "may read" |
| Certificate gate on the DHT | A node with no valid certificate is not in the routing table or in replies |

### Where a build cache needs different rules

1. **A certificate means membership.** In o2.services, any node that proves its keys can get a certificate, within a rate limit. A slicecache issuer signs only for user keys that an admin approved, or for a one-time invitation.
2. **No trusted issuer means no peers.** If a node pins no issuer, it refuses every peer, unless the config names an open test mode. A forgotten setting must not open the cache.
3. **Certificates live longer.** o2.services uses 1 hour, so its issuer must nearly always be reachable. That conflicts with "nothing is always on". Proposal: 7 days, renewed from two thirds of the lifetime, and configurable.
4. **There are only two rights:** `read` (get entries and chunks) and `publish` (sign entries that others accept).

The certificate lifetime is a trade:

| Lifetime | A removed machine keeps access for up to | The issuer may be offline for about |
|---|---|---|
| 1 hour | 1 hour | 20 minutes |
| 7 days (proposal) | 7 days | 2 days |
| 30 days | 30 days | 10 days |

For a faster removal, each node can block a key in its own config, or the team can change the issuer key.

### How a machine joins

1. An admin creates the team's issuer key on one machine and approves the user key of the new member.
2. The new machine creates its own node key and pins the issuer's public key, which it gets from the admin and not from the network.
3. The machine asks the issuer for a random number and signs it. It also sends proof from the node key and the user key.
4. The issuer checks the proofs and the membership, then signs a certificate.

The issuer is needed only to join and to renew. If it is off, members with valid certificates continue to share.

### What is checked, and when

| Moment | Check | If it fails |
|---|---|---|
| Two nodes connect | libp2p proves that the peer holds its node key | No connection |
| Before any cache request | The certificate is from a pinned issuer, is in date and names this node key | Peer refused |
| A peer asks for data | It has the `read` right | Request refused |
| An entry arrives | The signature is valid, and the signer had the `publish` right when it signed | Miss |
| A chunk arrives | Its BLAKE3 hash equals its ID | Chunk dropped, miss |

Typical roles:

| Node | `read` | `publish` |
|---|---|---|
| Developer machine | yes | yes |
| CI on a protected branch | yes | yes |
| CI for a pull request from a fork | yes, or no access at all | **no** |

### What this does not protect against

- **A member that publishes a wrong result.** The signature shows who did it, but does not stop it. Give `publish` to few nodes if this matters.
- **A false signing date.** The signer writes the date itself. A removed machine could use an old date, but no node accepts a connection from it, so another member would have to pass the entry on.
- **A stolen machine,** until its certificate ends or its key is blocked.
- **A member that reads.** Anyone with `read` can get the build outputs of the team.

## What slicecache does not do

- **It does not raise the hit rate by itself.** The build tool makes the keys. sccache puts folder paths in its keys, so a teammate with another home folder got 41 of 320 hits. With `SCCACHE_BASEDIRS` set, it was 262. slicecache must set this up for the user.
- **It is not about saving S3 money.** For a project like SliceFS, storage costs a few dollars each month at most (estimate).
- **It does not yet shrink `target/` folders.** This is the largest disk cost: 4.1 GiB for each SliceFS worktree. Two worktrees at the same commit need 0.95 GiB in a chunk store instead of 8.0 GiB. But the build tool must see normal files, and a mounted file system was about 11% slower. [A test](measurements/target-sharing.md) shows a way without a mount: share equal disk blocks after a build. It gave back 3.4 GiB of 4.1 GiB for a second worktree on macOS. Sharing the folder itself is not safe, because cargo can then run the code of the other worktree.

## Open questions

| Question | Where it is answered |
|---|---|
| Is a fetch from a peer faster than a new compile? | Phase 5, two machines on one network |
| At what group size must the DHT lookup replace asking all peers? | Not planned yet. It needs a test with many simulated nodes |
| Do mixed chunk sizes work well in one store? | Phase 2 |
| Does block sharing of `target/` work on Linux, and with incremental builds? | Not planned yet |
| Is 7 days the right certificate lifetime? | Owner decision, before trust is built |
