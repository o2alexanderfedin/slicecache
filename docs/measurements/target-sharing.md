# Can worktrees share `target/`? Measurements of 2026-12-18

## Decision

**Share equal disk blocks between `target/` folders after a build. Do not share or copy the folder itself.**

- Block sharing gave back 3.4 GiB of the 4.1 GiB that a second SliceFS worktree needs. No mount is needed, all file contents stayed the same, and cargo compiled nothing again.
- One shared `target/`, or a `target/` copied from another worktree, can run **the wrong code with no warning**.
- The daemon does not change. Block sharing works on local files, so it can be a separate command.

Block sharing saves disk, not time. Time stays the job of the compile cache.

## Update of 2026-12-19: the command `slicecache share-target`

**In four SliceFS worktrees the command gave back 14,098 of 26,543 MiB.** Each worktree after the first one then needs about 2 GiB and not 6.5 GiB.

The test follows normal work: a developer changes a few modules, and all other modules stay the same. Each worktree is at a real SliceFS commit, with incremental builds on and `--workspace --all-targets`.

Equal blocks, compared with the first worktree, for a `target/` of 6,452 MiB:

| Modules that differ, of 12 | Equal blocks |
|---|---|
| 1 (`slicefs-cli`, 1 file) | 5,704 MiB (88%) |
| 2 (`slicefs`, `slicefs-cli`, 3 files) | 5,505 MiB (85%) |
| 5, with the storage core (30 files) | 3,544 MiB (55%) |
| All 12 (a release changes each version number; 20 commits) | 1,696 MiB (28%) |

After the command:

- All 160,350 files had the same content, date, permissions and number of hard links.
- `cargo build` compiled nothing in all four worktrees, and a test program from each one passed.

The command took 299 s with one thread. It now uses all cores: 66 s for two folders with 14.5 GiB, on a machine with other builds. A run with nothing new to share took 11 s for the four worktrees.

**Old build output is a separate problem.** Cargo does not delete the output of earlier builds. The main SliceFS `target/` had 27 GB, and a clean build has 6.5 GB. `share-target` does not remove old output; `cargo clean` does.

Limits: one project, one machine, one run for each figure, macOS (APFS). Method: `scripts/measure/equal-blocks.py` and the command.

## Why not share the folder

Cargo compares file dates to decide what to compile. Two worktrees of one project look the same to it. In a test with two small worktrees that differ in one line:

| Method | Crates compiled in worktree two | Worktree two runs |
|---|---|---|
| One shared `target/` | 0 | the code of worktree **one** |
| `target/` copied from worktree one | 0 | the code of worktree **one** |

This happens when the files of worktree two are older than the last build of worktree one. Run `scripts/measure/stale-target.sh` to see it.

A copied folder has a second problem. After a clone of a complete SliceFS worktree and a build, 3 test programs still named a program inside the first worktree.

## Disk

A clean SliceFS build, `--workspace --all-targets`, has 4,216 MiB in `target/`. The second worktree is compared with the first.

| Second worktree | Equal blocks | Disk given back | Time to share |
|---|---|---|---|
| Same commit, folder path of the same length | 4,091 MiB (97%) | 3,483 MiB | 23 s |
| Same commit, longer folder path | 3,133 MiB (74%) | 1,891 MiB | 22 s |

Only blocks of 4 KiB at the same position in files with the same name count. A longer path moves the data inside the files, so fewer blocks are equal.

"Disk given back" is the change in free space. Other programs used the disk at the same time, so it is approximate. The reason that it is lower than the equal blocks is not known.

For comparison, a chunk store holds two worktrees at one commit in 972 MiB in total. It is smaller because it compresses and because it finds data that moved. But the build tool cannot read it directly.

The two methods that can run the wrong code used more disk for the second worktree than the chunk store uses for both. A copied `target/` took 2,787 MiB after the build (run `cloned-same` in builds.csv). One shared `target/` took 2,802 MiB at the first build of the second worktree (run `shared-b1`). Both figures are the change in free space, so they are approximate.

## Time

| Build | CPU seconds | Crates compiled |
|---|---|---|
| New worktree, empty `target/` (2 runs) | 1,603 and 1,505 | 261 |
| New worktree, copied `target/` | 995 | 16 |
| Copy of the complete worktree | 320 | 4 |
| Two worktrees that take turns with one `target/` | 321 | 4 |

The last three rows are fast, but they use the unsafe methods above.

## What a tool must do

- Run when no build uses the folder.
- Compare the bytes, not only hashes or names, and replace each file in one step.
- Keep file dates, permissions and hard links. If not, cargo compiles again.
- Repeat after builds, because each new file uses its own space again.

## Limits

- One project, one machine, one run for each method. Only macOS (APFS) was tested. Linux needs a file system that can share blocks, such as Btrfs or XFS. The usual ext4 cannot.
- The figures of 2026-12-18 have incremental compilation off. The update above has it on, and has different commits.
- A chunk store needs 1,636 MiB for two that are about 10 commits apart.

Raw build figures: [builds.csv](target-sharing/builds.csv). `disk_used_mib` is the change in free space. Method: `scripts/measure/share-blocks.py`.
