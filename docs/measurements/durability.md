# Durability: the cost of one group sync per OS

This report gives the time of the syncs in one group commit of slicecache on Linux and on macOS. Phase 12 uses it to set the default durability mode of each OS (requirement DUR-04).

## What is measured

One group commit of slicecache does two synced writes:

- One SliceFS pack write: write the pack file, sync it, rename it, sync the folder, rename it again (the last rename is not synced, as in SliceFS).
- One commit of the redb index. The script writes two pages and does one data sync after each page. This is an estimate of one redb commit (see the caveats).

The script [fsync-bench.py](../../scripts/measure/fsync-bench.py) repeats these steps and uses the sync call of the Rust code on each OS:

- macOS: `fcntl(F_FULLFSYNC)` for every sync. Rust `File::sync_all` and `File::sync_data` use `F_FULLFSYNC` on Apple systems. A plain `fsync` on macOS does not flush the drive cache.
- Linux: `fsync` for files and folders, and `fdatasync` for the redb-like commit (Rust `sync_data`).

"Group" is one pack write of 64 KiB plus one redb-like commit. The rule for the Linux default (12-CONTEXT.md, "Linux default"): lazy when the median group sync is at least 10 ms, else immediate. Below 10 ms, lazy mode saves less than 10 ms per miss, which is very small against one compile.

## How

Each run went through `measure_gate` once, with `MEASURE_NO_LOAD_WAIT=1` (the gate does not wait for a low load; it records the load). Each run was done one time, on 2026-12-27 in the evening (local time PST), 40 counted runs after 3 runs that are not counted.

Linux, on the OrbStack machine `slicecache-a`, in the home folder of the VM user (the disk of the VM, not the shared `/Users` mount):

```
MEASURE_NO_LOAD_WAIT=1 bash -c 'source scripts/measure/lib.sh && measure_gate 2 --no-wait'
orb -m slicecache-a sh -c 'python3 -I "$0" "$HOME/fsync-bench" 40' "$PWD/scripts/measure/fsync-bench.py"
```

macOS, on the Mac, in `$HOME/slicecache-measure/fsync-bench` (the internal APFS disk):

```
MEASURE_NO_LOAD_WAIT=1 bash -c 'source scripts/measure/lib.sh && measure_gate 1 --no-wait'
python3 -I scripts/measure/fsync-bench.py "$HOME/slicecache-measure/fsync-bench" 40
```

| | Linux | macOS |
|---|---|---|
| Start (local) | 2026-12-27 21:55:49 PST | 2026-12-27 21:56:00 PST |
| Kernel | 7.2.12-orbstack-00394-gbecdd6130068 | Darwin 25.2.0 |
| Sync call | `fsync` / `fdatasync` | `F_FULLFSYNC` |
| File system | `/dev/vdb1` btrfs, `rw,noatime,nodatasum,nodatacow,ssd,discard,space_cache=v2` (the root of the VM) | `/dev/disk1s1` APFS, `/System/Volumes/Data` (local, journaled) |

## Load

The script prints the load and the process count at its start. The lines below are from the start of each run. The Linux lines are from inside the VM: the VM has its own load and sees only its own processes. The gate lines are the load of the Mac, which runs the VM.

Linux load avg: 2.80 3.60 2.92
Linux processes: 14
macOS load avg: 81.79 90.86 97.71
macOS processes: 1152

- Gate before the Linux run: `gate: load 82.78 is above LOAD_START 24 (no wait)`.
- Gate before the macOS run: `gate: load 81.79 is above LOAD_START 24 (no wait)`.
- No cargo build of this phase ran during the runs. Just before each run, `pgrep -lx cargo` and `pgrep -lx rustc` printed nothing (no cargo and no rustc process on the Mac).
- The Mac was not quiet (load about 82). Other work on the Mac can make the macOS numbers and the VM numbers larger.

## Results

All values are in ms, 40 runs each.

| Row | Linux median | Linux p95 | Linux min | Linux max | macOS median | macOS p95 | macOS min | macOS max |
|---|---|---|---|---|---|---|---|---|
| pack 64 KiB | 5.94 | 62.57 | 5.00 | 86.23 | 42.16 | 43.05 | 41.05 | 43.10 |
| pack 1 MiB | 7.36 | 77.97 | 5.79 | 80.37 | 43.00 | 45.69 | 26.72 | 47.85 |
| redb-like commit | 5.52 | 73.85 | 4.30 | 113.27 | 40.31 | 42.49 | 39.77 | 42.77 |
| group (pack 64 KiB + redb) | 11.55 | 93.00 | 9.30 | 118.36 | 82.47 | 84.74 | 81.21 | 85.82 |

Linux group median ms: 11.55
macOS group median ms: 82.47
Linux default: lazy
macOS default: lazy

- The Linux group median (11.55 ms) is at least 10 ms, so the rule gives lazy for Linux. The margin is small (1.55 ms), and the p95 is large (93 ms).
- On 2026-12-27 the default became `lazy` on Linux and on macOS, also for a reason other than this rule: a lost put is only a miss. Later on the same day it became `lazy` on all systems. So a new Linux number below 10 ms does not change the default by itself. See [durability.md](../durability.md#the-default).
- The macOS group median (82.47 ms) is much more than the about 21 ms per sync that 12-CONTEXT.md used for its macOS choice. Each `F_FULLFSYNC` here costs about 20 ms, and one group has four of them (file, folder, two data syncs).

## Caveats

- The Linux number is from an OrbStack virtual disk (btrfs, with `nodatacow` and `nodatasum`) in a VM on a Mac. It is not a bare-metal NVMe disk and not a cloud disk. Those disks can give very different numbers. The mode stays configurable (`durability = "immediate" | "lazy"`).
- The redb-like row is an estimate: two data syncs per commit (assumption A4 of the Phase 12 research). The exact number of syncs in one default redb commit was not read. The Linux decision depends on this estimate: with one data sync per commit, the Linux group would be about 8.7 ms (5.94 + 5.52 / 2), which is below 10 ms and gives immediate.
- Each OS has one run of 40 groups at a high load of the Mac. The result is not a spread over many runs.
- The in-daemon reference on macOS is in [profile.md](profile.md): in the abseil pair, 437 puts spent 71.8 s in `sync` (about 164 ms per put, at loads of 157 to 201), and the fill of the clang2rust hit row had a median `sync_us` of 182.8 ms per put. Those puts are larger and sync more than one group of this script.

## Raw output

Linux (`$HOME/slicecache-measure/durability/linux.txt`):

```
start: 2026-12-27 21:55:49 PST
kernel: 7.2.12-orbstack-00394-gbecdd6130068
platform: linux
sync call: fsync/fdatasync
runs: 40 (plus 3 not counted)
folder: /home/alexanderfedin/fsync-bench
file system:
TARGET SOURCE                                                        FSTYPE OPTIONS
/      /dev/vdb1[/scon/containers/01MA8RZWR2DJFDXMKJFW01GM0E/rootfs] btrfs  rw,noatime,nodatasum,nodatacow,ssd,discard,space_cache=v2,subvolid=260,subvol=/scon/containers/01MA8RZWR2DJFDXMKJFW01GM0E
load avg: 2.80 3.60 2.92
processes: 14
pack 64 KiB                  median     5.94  p95    62.57  min     5.00  max    86.23  (ms, n=40)
pack 1 MiB                   median     7.36  p95    77.97  min     5.79  max    80.37  (ms, n=40)
redb-like commit             median     5.52  p95    73.85  min     4.30  max   113.27  (ms, n=40)
group (pack 64 KiB + redb)   median    11.55  p95    93.00  min     9.30  max   118.36  (ms, n=40)
end: 2026-12-27 21:55:51 PST
load avg: 2.74 3.57 2.92
processes: 14
group median ms: 11.55
```

macOS (`$HOME/slicecache-measure/durability/macos.txt`):

```
start: 2026-12-27 21:56:00 PST
kernel: 25.2.0
platform: darwin
sync call: F_FULLFSYNC
runs: 40 (plus 3 not counted)
folder: /Users/alexanderfedin/slicecache-measure/fsync-bench
file system (df -P):
Filesystem   512-blocks       Used Available Capacity  Mounted on
/dev/disk1s1 3907805752 3134691784 723746336    82%    /System/Volumes/Data
mount: /dev/disk1s1 on /System/Volumes/Data (apfs, local, journaled, nobrowse, root data)
load avg: 81.79 90.86 97.71
processes: 1152
pack 64 KiB                  median    42.16  p95    43.05  min    41.05  max    43.10  (ms, n=40)
pack 1 MiB                   median    43.00  p95    45.69  min    26.72  max    47.85  (ms, n=40)
redb-like commit             median    40.31  p95    42.49  min    39.77  max    42.77  (ms, n=40)
group (pack 64 KiB + redb)   median    82.47  p95    84.74  min    81.21  max    85.82  (ms, n=40)
end: 2026-12-27 21:56:05 PST
load avg: 81.00 90.55 97.56
processes: 1155
group median ms: 82.47
```

## Miss without the sync wait

This is the check of roadmap success criterion 2 of Phase 12: a miss does not wait for the disk sync of its put when the mode is lazy. In the sccache fork, `start_compile_task` (third_party/sccache/src/server.rs) awaits the cache write before it sends `CompileFinished` to the client, so the put is on the wall-time path of a miss.

- Command: `MEASURE_NO_LOAD_WAIT=1 bash -c 'source scripts/measure/lib.sh && measure_gate 3 --no-wait'`, then (the gate passed) `python3 -I scripts/measure/lazy-miss.py target/debug/sccache`. The binary is in the target folder of the main checkout of the repo.
- Date: 2026-12-27, start 22:54:52 PST, end 22:55:21 PST. One run, not repeated.
- Binaries: debug build of `-p slicecache --bins` at commit ff6b329. The sync time comes from the disk (`F_FULLFSYNC` on APFS), not from the build profile.
- Files: 40 small C files, each compiled one time with `sccache cc -c` (each compile is a miss and a put), first with `SLICECACHE_DURABILITY=immediate`, then with `lazy`. Each mode has its own store, HOME and server.
- Load: `gate: load 84.92 is above LOAD_START 24 (no wait)`. Load avg at the start 83.72 88.81 108.93, at the end 80.00 87.45 107.74. The Mac was not quiet.
- Raw output: `$HOME/slicecache-measure/lazy-miss/result.json` and `$HOME/slicecache-measure/lazy-miss/<mode>/timings.jsonl`.

The put values are from the stage records of the server (`op` put, `outcome` stored). The wall time is the time of one `sccache cc -c` call.

| Mode | Puts | Put sync median us | Put sync p95 us | Put sync max us | Put total median us | Miss wall median ms | Miss wall p95 ms |
|---|---|---|---|---|---|---|---|
| immediate | 40 | 165872.5 | 191254 | 200888 | 166285.5 | 365.33 | 394.59 |
| lazy | 40 | 183.0 | 259 | 13556 | 598.0 | 192.50 | 215.49 |

Lazy put sync median us: 183.0
Immediate put sync median us: 165872.5
Lazy miss wall median ms: 192.50
Immediate miss wall median ms: 365.33

The rule is: (a) the lazy median put sync is below 1000 us and below the immediate median, and (b) the lazy median miss wall time is lower than the immediate one by at least half of the immediate median put sync; both parts hold (183.0 us < 1000 us and < 165872.5 us; 365.33 - 192.50 = 172.83 ms >= 82.94 ms), so a lazy miss has no sync wait and roadmap success criterion 2 is met on this Mac.

- p95 and the largest values have no rule. The largest lazy put sync (13556 us) is one put; it is less than one tenth of the immediate median.
- The immediate put sync median (165.9 ms) is about two times the macOS group median of the fsync script (82.47 ms) and near the in-daemon value of profile.md (about 164 ms per put). One put of the daemon syncs more than one group of the script.
