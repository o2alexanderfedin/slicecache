<!-- The release step copies this text by hand into the GitHub release (release.yml keeps a text that somebody wrote). It adds the version number and the "What's Changed" list. -->

## Highlights

- **Direct mode is on by default for C/C++:** a hit skips the preprocessor, as in stock sccache and ccache. Verify mode found no wrong direct entry in full builds of SQLite, abseil and a private C++ project: 756 checks, 0 mismatches, in the same folder and in a second folder.

## Fixes

- With direct mode on, a copy of a project at a path of another length got other result keys, so it did not share C/C++ results with the first copy.
- The flag `-dynamic` (the SQLite makefile on macOS puts it in each compile) no longer keeps a compile from direct mode.

## Before you upgrade

- **The C/C++ cache starts empty one time.** Direct mode changes the result keys. This is also true when direct mode was on already, because the format of the direct entry changed (format 7).
- **Upgrade all machines of a group at the same time.** Machines with direct mode on and machines with it off share no C/C++ results through their peers. To upgrade the machines at different times, first set `direct_mode = false` on all of them (0.7.0 reads this setting too), and remove it later on all of them at the same time.
- **Restart the running sccache servers** (`sccache --stop-server`, or run `slicecache setup`), so that they read the new default.

See [Upgrade from a release with direct mode off by default](https://github.com/o2alexanderfedin/slicecache/blob/main/docs/cpp.md#upgrade-from-a-release-with-direct-mode-off-by-default).

## Known issues

- #157: GCC PCH build: a macro-only edit of the header gives the old `.gch`.
- #164: a SIGTERM to the sccache server is not a clean stop, so the peers get no bye.
- #165: with more than 256 requests in flight on one connection, some wait about 5 s.
- #170: two build folders that use the same extra root, or generated headers in a build folder outside the project, keep overwriting each other's direct entry. This costs hits, never a wrong object.
- A compile with `-Xarch_<arch>`, and a source that includes googletest (its `__has_include` alias), do not use direct mode: they run the preprocessor, and their results stay correct.
