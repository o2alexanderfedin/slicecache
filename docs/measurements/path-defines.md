# C/C++ path defines across folders

Many CMake projects give a test or a program an absolute path of the project through a `-D`
value, for example `-DSCRATCH_DIR="${CMAKE_BINARY_DIR}/scratch"`. The value is different in each
clone, worktree and machine. Before Phase 8.1, the linked `sccache` kept such a value in the key
of the compile, also when the code does not use the macro. So each folder compiled these files
again.

Now (rule K, Phase 8.1): when the preprocessed text holds no path of the project, slicecache
removes the project folder from the `-D` and `-U` values in the key. The compiler puts each value
that the code uses into the preprocessed text, and the text is in the key. So a value that is not
in the text cannot change the object, except through the flags below.

hits: 71 of 724 test compiles in the second worktree (before: 0)

## Measurement

clang2rust, a large CMake project of LLVM 22 clang and libc++, in a tmp clone. The second folder
is a git worktree inside the clone, as the owner uses them. Both folders were configured with the
CMake launcher of a slicecache built from the branch, each run with its own empty store.

- Build the test objects of worktree 1 (with all that they need), then zero the stats.
- Build the test objects of worktree 2. The table counts only these compiles.

| Build of the test objects in worktree 2 | Hits | Misses |
|---|---|---|
| Before (develop) | 0 | 724 |
| Rule K | 71 | 653 |

Measured on 2026-12-22 on macOS 26.2 (Intel Xeon W-3245, other programs used most cores) with
`ninja -k 0` on the 725 test object files of each worktree, not the full build. One test file does
not compile at the measured commit, in both runs, so 724 compiles count. Almost all test compiles
of this project get a path of the project through a `-D` value. In 71 of them, no path reaches the
preprocessed text, and these are now shared. In the other 653, the code uses a path macro, so they
stay per folder (see the next sections). No object of the second worktree holds a path of the
first worktree.

A scan of the preprocessed text before the change found 72 such compiles; the build found 71.

## When the value stays in the key

The value goes into the key as it is written (a per-folder key, so a miss) when any of these is
true:

- The preprocessed text holds a path of the project anywhere outside a line marker. A `#pragma`
  line counts. So a macro that the code uses, as a string, in `sizeof`, as a wide string or in
  `#pragma message`, keeps its folder.
- A `#pragma` line names the macro (clang keeps some pragma arguments unexpanded), or a message
  of the preprocessor shows the value.
- Macro debug info: `-g3`, `-ggdb3`, `-gstabs3`, `-gstabs+3`, `-gxcoff3`, `-gxcoff+3`, `-gvms3`,
  `-fdebug-macro`. It records each define, also an unused one.
- A recorded command line: `-grecord-command-line`, `-frecord-command-line`,
  `-grecord-gcc-switches`, `-frecord-gcc-switches`, `-gcodeview-command-line`, and each flag that
  starts with `-fembed-bitcode` (clang keeps the command line in the embedded bitcode). (gcc 13
  without these flags does not record `-D` values: checked on Linux.)
- A precompiled header: `-include-pch`, `-emit-pch`, `-fpch-*`, a header compile, or an `-include`
  file with a `.gch` or `.pch` beside it.
- `-Wp,...`, `-Xpreprocessor` or `-Xclang` on the line. The `-Wp` and `-Xpreprocessor` arguments
  then also go into the key.
- The text keeps macro names: the `rewrite_includes_only` mode of distributed compiles,
  `-frewrite-includes`, `-fdirectives-only`.
- A C++ module compile, or a module flag (each flag that starts with `-fmodule`, and
  `-fprebuilt-module-path`, `-fbuiltin-module-map`, `-fimplicit-module-maps`, `-fcxx-modules`).
- A compiler other than gcc and clang, or a Windows host. These compiles keep the key rule from
  before this change, and slicecache gives them no basedir, so they are not shared across folders.

Before Phase 8.1, an unquoted `-DX=<root>/a` (and a `-Wp,-DX=...`) was already out of the key, also
with `-g3`. The object of the second folder then held the path of the first folder in its macro
debug info. Now such a compile misses.

## A binary rewrite was tried and removed

An opt-in option (Phase 8.1, plans 02 and 03) gave each compile a padded spelling of the root
and rewrote the objects of a hit to the root of the other folder. In the second worktree it gave
724 of 724 hits, but some programs that read a byte of the path got a wrong object. With guards
against that, it gave 418 of 724. The owner removed it on 2026-12-23: two folders must give
identical binaries through identical relative paths, not through objects that are changed after
the compile. Keys without the option did not change.

## What the owner of a project can do

Identical objects come only from identical relative paths. slicecache does this for the file
paths by itself (the prefix maps and the basedirs). It cannot do it for a `-D` value with an
absolute path that the code uses: rule K shares only the compiles that do not use the path, and a
compile that uses the path stays per folder. To share it too, the project must give the path to
the program at run time, not in a `-D` value. In a measurement of the owner with that change, 762
of 763 test compiles in a second worktree were identical. The steps, with CMake and C++ code, are in
[cpp-relocatable-paths.md](../cpp-relocatable-paths.md). In short:

- A scratch folder: keep a `-D` with only the leaf, and get the base from an environment variable
  that the test runner sets. With CTest:
  `gtest_discover_tests(my_test PROPERTIES ENVIRONMENT MY_SCRATCH_BASE=${CMAKE_BINARY_DIR})`.
  Let the test stop with an error when the variable is not set.
- Fixtures and data files: one environment variable or one generated file for the source root,
  read at run time.
- Programs that a test runs: a path relative to the test program.
- The smallest change: put the function that uses the define into one `.cpp` file of each target,
  and set the define only on that file. Then only that file compiles again in a new folder.

The paths of tools outside the project (a compiler or an SDK in another folder) stay in the key.
They are the same in each worktree on one machine, but a machine with the tool in another folder
misses.
