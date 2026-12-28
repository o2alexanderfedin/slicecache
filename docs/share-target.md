# Share disk space between worktrees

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

The measurement behind it: [target sharing](measurements/target-sharing.md).
