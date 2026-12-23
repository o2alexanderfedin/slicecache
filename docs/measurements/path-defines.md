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
- Before the compile, slicecache reads the preprocessed text. Each use of the path must be a
  whole string that the code cannot read byte by byte while it compiles (see "Guard on the
  text" below). Else the compile stays as with rule K.
- On a miss, three more compiles (the checks) run beside the compile, each with another
  spelling of the same length. One is a link in `/tmp/slicecache-<uid>/swap` to the same folder;
  it differs from the first spelling at each byte after the first `/`. The two others put a `/`
  and a `.` at each byte. slicecache shares the object only when all objects are equal after
  each spelling becomes the placeholder, all hold the spelling the same number of times, and
  the object holds no LTO bitcode, no UTF-16 or UTF-32 form of the path, and no other path of
  the clone. Else the entry stays with its folder, and other folders compile their own.
- On a hit, slicecache puts the padded root of this clone into the object, stdout and stderr,
  and checks the count first. When the count is not the same, the hit is a miss.
- No swap with an optimization level other than `-O0`, `-flto`, bitcode flags, `-g3` and the
  other macro debug info flags, compressed or split debug info, `-save-temps`, `-Xclang`, a path
  that is not at the start of the value or is there two times, or a root longer than about 170
  bytes. These compiles stay as with rule K. With optimization, the compiler can fold bytes of
  the path through inlined code, and no check finds all such folds.
- The checks cost three more compiles for each miss of such a file. They run at the same time
  as the compile. Hits cost nothing more.

### Guard on the text

A compile can read single bytes of a string literal while it compiles, for example in
`if (DATA_DIR[3] == 'w')`, a `constexpr` function, a template argument, a `switch` or the size
of an array. Then the object can depend on the bytes, and when two spellings give the same
result, the check does not find it. So slicecache accepts only these uses of the path in the
preprocessed text:

- an argument of a function that the text declares and that is not `constexpr` (for example
  `fopen` or `printf`); the string functions that a compiler can fold (`strlen`, `strcmp`,
  `memcmp`, `strchr` and others) are refused;
- the value of a variable that can change, of a pointer type or of a class with a constructor
  that the text declares;
- a value written with `<<`, a `return` value, and `sizeof` of the literal (the padded length is
  the same in each folder).

It refuses each other use, also when it is not sure: a subscript, pointer arithmetic, a
condition, a `constexpr`, `consteval` or `constinit` context, `static_assert`, a template
argument, `case`, a lambda, a builtin, a `const` array or pointer, a class with no constructor of
its own (its default member values can read the bytes), an inherited constructor, a braced list
given to a call, and the path in a `#` line.

### Test of the guards

An adversarial test (`the_adversarial_suite_has_no_false_safe_hit` in `crates/slicecache/tests/cpp.rs`)
compiles 29 programs that read a byte of the path, plus one control that uses the path as a
whole string. Clone one has a root that ends in `f`, clone two a root that ends in `w`. The
programs print `7` when the last byte is `w`, else `3`. A false-safe run is a hit in clone two
whose output is not the output of a build without the cache.

| Compiler | False-safe before (plan 02) | False-safe after (plan 03) | Control |
|---|---|---|---|
| macOS 26.2, Apple clang | 21 of 27 | 0 of 30 | hit |
| Linux (Ubuntu 24.04), gcc 13.3 | 12 of 27 | 0 of 30 | hit |

The before runs had the first 26 programs. The last three (an inline helper with a `const`
parameter, and two implicit conversions to a class with a `constexpr` constructor) were added
later; with the guards, they hit and give the right result, because no compiler folds them at
`-O0`. On Linux, `c++` and `g++` are the same gcc, so each case ran two times with the same
result; the table counts each case one time. No clang ran on Linux, and no gcc on macOS.

Without the setting, nothing changes: the keys are the same as without option P (a test pins
them).

### Measurement of option P

The same tmp clone, commit and method as above (each run with its own empty store):

| Build of the test objects in worktree 2 | Hits | Misses |
|---|---|---|
| Rule K (no option) | 71 | 653 |
| Rule K and option P, `all` (plan 02) | 724 | 0 |
| Rule K and option P, only the macro of the scratch folders (plan 02) | 226 | 498 |
| Rule K and option P, `all`, with the guards of plan 03 | 418 | 306 |

The rule K row is the run above (same commit). With `all` and the plan 02 binaries, each of the
724 test compiles of the second worktree came from the cache. No object of the second worktree holds a path of the first
worktree or the placeholder. The check compiles ran in the first worktree, one for each miss.
With only the macro of the scratch folders listed, the compiles that also use another path
macro stay per folder.

With the guards of plan 03 (run on 2026-12-22, same clone and commit; the plan 02 binaries gave
724 and 0 again in the same session), 418 of the 724 compiles came from the cache. The guard
refused the swap for 303 compiles, so they stayed per folder as with rule K. By the first reason
in each compile:

| Reason of the guard | Compiles |
|---|---|
| The literal is an operand of `+` or of another operator that is not a whole-string use | 110 |
| A `constexpr` function or class takes the literal (for example `std::string{...}`: the string class of libc++ is `constexpr` in C++20 and later) | 96 |
| A `const` variable takes the literal | 54 |
| A `<<` after an `=` (for example a test failure message) | 37 |
| Other (braced lists, constant contexts, a variable of a `constexpr` class) | 6 |

These refusals are on the safe side: by names alone, the guard cannot prove that the compiler
does not fold them. The price of the guards in this project is 306 of 724 compiles that compile
again in the second worktree, against a wrong object in 21 of 27 (clang) and 12 of 27 (gcc)
adversarial cases before.

Run time check (plan 02): in the second worktree, I linked 15 test programs whose code uses a path macro at
run time (files in the scratch folder, data files), moved the build folder of the first worktree
away, and ran them from `/`. All 15 programs passed, 176 test cases.

### Known risks of option P

- The guard on the text reads tokens, not the full C++ language, and it knows functions and
  classes only by name (with no overload resolution). For example, a class passes the
  "constructor that the text declares" test when any function in the text has the same name.
  A use that the guard takes for a whole-string use but that the compiler folds is then found
  only by the checks, and only when one of the four spellings gives another result. No such
  case is known: each case of the adversarial test misses or gives the right result. Before
  plan 03, a test showed a wrong object for `DATA_DIR[sizeof(DATA_DIR) - 2] == 'w'`; now this
  compile misses in clone two. List only macros that the code uses as a path.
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
