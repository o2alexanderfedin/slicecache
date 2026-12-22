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
- Macro debug info: `-g3`, `-ggdb3`, `-fdebug-macro`. It records each define, also an unused one.
- A recorded command line: `-grecord-command-line`, `-frecord-command-line`,
  `-grecord-gcc-switches`, `-frecord-gcc-switches`. (gcc 13 without these flags does not record
  `-D` values: checked on Linux.)
- A precompiled header: `-include-pch`, `-emit-pch`, `-fpch-*`, a header compile, or an `-include`
  file with a `.gch` or `.pch` beside it.
- `-Wp,...`, `-Xpreprocessor` or `-Xclang` on the line. The `-Wp` and `-Xpreprocessor` arguments
  then also go into the key.
- The text keeps macro names: the `rewrite_includes_only` mode of distributed compiles,
  `-frewrite-includes`, `-fdirectives-only`.
- A module flag (`-fmodule-file=`, `-fmodule-map-file=` and the others).
- A compiler other than gcc and clang, or a Windows host.

Before Phase 8.1, an unquoted `-DX=<root>/a` (and a `-Wp,-DX=...`) was already out of the key, also
with `-g3`. The object of the second folder then held the path of the first folder in its macro
debug info. Now such a compile misses.

## Option P: share the compiles that use the path (opt-in)

With `SLICECACHE_CPP_PATH_SWAP` (or `cpp_path_swap` in the config file) set to macro names
(`*` and `?` match any text and one character) or to `all`, slicecache also shares compiles
that use the path of a listed `-D` value:

- The compile gets the root of the clone padded in front to 200 bytes (for example
  `/./././.../home/me/proj/data`). It names the same folder, so the program finds its files.
  The key gets a placeholder of the same length in its place.
- On a miss, a second compile (the check) runs with another spelling of the same length, a link
  in `/tmp/slicecache-<uid>/swap` to the same folder. It differs from the first spelling at each
  byte after the first `/`. slicecache shares the object only when both objects are equal after
  each spelling becomes the placeholder, both hold the spelling the same number of times, and
  the object holds no LTO bitcode, no UTF-16 or UTF-32 form of the path, and no other path of
  the clone. Else the entry stays with its folder, and other folders compile their own.
- On a hit, slicecache puts the padded root of this clone into the object, stdout and stderr,
  and checks the count first. When the count is not the same, the hit is a miss.
- No swap with `-flto`, bitcode flags, `-g3` and the other macro debug info flags, compressed or
  split debug info, `-save-temps`, `-Xclang`, a path that is not at the start of the value or is
  there two times, or a root longer than about 170 bytes. These compiles stay as with rule K.
- The check costs one more compile for each miss of such a file. Hits cost nothing more.

Without the setting, nothing changes: the keys are the same as without option P (a test pins
them).

### Measurement of option P

The same tmp clone, commit and method as above (each run with its own empty store):

| Build of the test objects in worktree 2 | Hits | Misses |
|---|---|---|
| Rule K (no option) | 71 | 653 |
| Rule K and option P, `all` | 724 | 0 |
| Rule K and option P, only the macro of the scratch folders | 226 | 498 |

The rule K row is the run above (same commit). With `all`, each of the 724 test compiles of the
second worktree came from the cache. No object of the second worktree holds a path of the first
worktree or the placeholder. The check compiles ran in the first worktree, one for each miss.
With only the macro of the scratch folders listed, the compiles that also use another path
macro stay per folder.

Run time check: in the second worktree, I linked 15 test programs whose code uses a path macro at
run time (files in the scratch folder, data files), moved the build folder of the first worktree
away, and ran them from `/`. All 15 programs passed, 176 test cases.

### Known risks of option P

- A value that the code folds from the bytes of the path, where both spellings give the same
  result but another clone does not, is not found. For example
  `DATA_DIR[sizeof(DATA_DIR) - 2] == 'w'` is false for both spellings and true in a clone whose
  path ends in `w`. That clone then gets the object of the first clone, and the program gives
  the answer of the first clone. A test shows this. Do not list such macros.
- The program sees the padded path, for example in its messages and logs. Code that compares
  the path with another spelling of the folder, or that counts its length, sees a difference.
- The padded path is 200 bytes long. A path that the program makes from it can be too long for
  a system limit sooner (for example 104 bytes for a Unix socket on macOS).

## What the owner of a project can do

Rule K shares only the compiles that do not use the path. A compile that uses the path stays per
folder. To share it too, give the path to the program at run time, not in a `-D` value. The
steps, with CMake and C++ code, are in [cpp-relocatable-paths.md](../cpp-relocatable-paths.md). In short:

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
