# Summary 05-01: is a peer faster than the compiler?

Yes. Machine B built slicecache in half the time when machine A had the results, and still faster at 100 Mbit/s.

| Build on B (`cargo build`, debug, 3 runs each) | Median | Range | Time against no cache |
|---|---|---|---|
| No cache | 47.5 s | 45.4 to 56.2 s | 100% |
| Empty cache, peer A, full speed of the virtual network | 23.6 s | 23.2 to 25.8 s | 50% |
| Empty cache, peer A, 1 Gbit/s | 26.8 s | 26.3 to 27.9 s | 56% |
| Empty cache, peer A, 100 Mbit/s | 36.9 s | 36.8 to 38.2 s | 78% |
| Full local cache | 11.8 s | 10.4 to 12.3 s | 25% |

- **Hits:** 804 of 809 requests in each cached build. Wrong chunks: 0. Errors: 0.
- **Data:** B used entries of 1,417 MB and received 243 MB, which is 17%. This has two causes together: equal chunks are sent one time, and chunks are compressed with zstd. The run does not separate them.
- The first build of A, which filled its cache, took 62.8 s (one run).

## How the runs were controlled
- **Machines:** two OrbStack Linux machines on one Intel Mac. They share its processor and disk, so A and B slow each other more than two real computers do.
- **Network:** virtual. `tc netem` limited what each machine sends and added 1 ms. Wired LAN, Wi-Fi and the Local Network permission of macOS were not tested.
- **Paths:** the same user name and folders on both machines, so sccache base dirs were not necessary.
- **Page cache:** not dropped. Only `sync` ran before each build. So the local numbers are for files that are probably in memory.
- **Load:** other programs ran on the Mac. The load in the machines was 4.0 to 5.9 at the end of the builds.
- **Between runs:** the store of B was deleted before each peer build, and B waited until A was connected. The order of the builds was the same in each round, and the first round of "no cache" was the slowest.
- Linked programs are not cached on Linux, so B linked them itself.
- The 125 s and 38 s in the requirement are for the SliceFS workspace on macOS. This run has its own numbers for the same three cases, so do not compare them with those.

Raw data: `runs.jsonl`. Scripts: `scripts/`, where `/shared` is a folder that both machines see.
