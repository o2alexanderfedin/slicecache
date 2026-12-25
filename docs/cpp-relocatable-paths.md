# Make a C/C++ project share its cache across folders and machines

This page is for the owner of a C or C++ project. It tells you what to change in the project so
that slicecache can share the project's compiles between worktrees, clones and machines.

## Why it is needed

**Without this change, each new worktree, clone, CI runner and machine compiles these files again,
also when no source changed.** The cache cannot help them, and the change is the only safe way to
make it help.

What it costs, measured on a large CMake project (LLVM and clang, about 1,100 compiles):

| Second worktree of the project | Test compiles from the cache |
|---|---|
| No change in the project | 0 of 724 (slicecache before rule K) |
| No change in the project, with rule K | 71 of 724 |
| With the change on this page | the target is all of them |

In that project one `-D` line in the tests' CMake file put an absolute path on 724 of 725 test
compiles. So each new worktree compiled all 724 again.

In a measurement of the owner with the change on this page, 762 of 763 test compiles in a second
worktree were identical.

Who pays for it:

- **Each new worktree or clone.** Agents and developers who work in several worktrees at the same
  time pay the full compile time for each one.
- **Each machine and CI runner** with the project in another folder (another user name, another
  workspace path). The peer-to-peer sharing of slicecache gives them nothing for these compiles.
- **The cache itself.** Each folder stores its own copy of the same objects, so the disk fills
  faster and other entries are removed sooner.

Two folders give identical objects only through identical relative paths. slicecache does this
for the file paths by itself (see the next section). It does not rewrite a path in a compiled
object after the compile.

Why slicecache does not fix it alone: the path is real data for the program, not only a name. A
test reads fixtures from it, writes scratch files into it, or runs a program from it. If the cache
gave worktree B the object of worktree A, B's tests would read A's files and run A's programs,
and could pass or fail for the wrong reason with no error. So slicecache must keep such a compile
per folder. Only the project can make the path independent of the folder.

## How the cache key sees a path

A build cache uses the compile command line as part of the key. A compile hits only when another
folder had the same key.

slicecache removes the project folder from most of the command line by itself, with no change in
the project:

- `-I`, `-isystem`, the source file and the output file: the folder is not in the key.
- `__FILE__`, `assert` messages and debug info: slicecache adds `-ffile-prefix-map=<root>=.`, so
  the objects hold relative paths.
- A `-D` value with a path of the project that the code does **not** use: the path is not in the
  key (rule K, see [path-defines.md](measurements/path-defines.md)).

One case stays: **a `-D` value with an absolute path of the project, used by the code.** A typical
example:

```cmake
target_compile_definitions(my_test PRIVATE
    FIXTURE_DIR="${CMAKE_SOURCE_DIR}/tests/fixtures"
    SCRATCH_DIR="${CMAKE_BINARY_DIR}/scratch")
```

The path is in the compiled code, and it is different in each folder. If a cache gave worktree B
the object of worktree A, B's test would read A's fixtures, write into A's build tree, or run A's
programs. That is a wrong result with no error. So slicecache keeps such a compile per folder: it
compiles again in each new worktree, and on each machine that has the project in another folder.

The fix is in the project: the compile command line must not hold an absolute path of the
checkout. The program must find the path when it runs. This is the one supported way to share
such a compile.

## Step 1: count the compiles that have the problem

Configure with `-DCMAKE_EXPORT_COMPILE_COMMANDS=ON`, then count the compiles whose `-D` values
hold the source or build folder:

```sh
python3 - build/compile_commands.json "$PWD" "$PWD/build" <<'EOF'
import json, os, shlex, sys
db, *roots = sys.argv[1:]
roots = {s.rstrip('/') for r in roots for s in (r, os.path.realpath(r))}
hits = 0
for e in json.load(open(db)):
    args = e.get('arguments') or shlex.split(e['command'])
    bad = [a for a in args if a.startswith('-D') and any(r in a for r in roots)]
    if bad:
        hits += 1
        print(e['file'], *bad)
print('TOTAL', hits)
EOF
```

`TOTAL 0` means that no compile has the problem. Run the count again after each step below. You
can also make it a test in the project (a "gate"): it fails when `TOTAL` is not 0, so the problem
does not come back.

## Step 2: give the paths to the program at run time

Keep the name of each path macro, but make its value **relative**, and let the program add the
root when it runs. This needs three parts: a file that names the roots, a small function that
finds it, and a CMake rewrite of the definitions.

### 2a. A roots file in the build tree

CMake writes the roots into the top of the build tree. The file is read at run time, so it does
not go into the compiled code:

```cmake
file(CONFIGURE OUTPUT "${CMAKE_BINARY_DIR}/myproj_roots.txt"
    CONTENT "build=${CMAKE_BINARY_DIR}\nsource=${CMAKE_SOURCE_DIR}\n")
```

Do not use `configure_file` to write a header with the absolute path. An `#include`d path is in
the preprocessed text, so the compile stays per folder.

### 2b. A function that finds the roots

The program goes up from the folder of its own executable until it finds `myproj_roots.txt`. This
works under CTest, under gtest discovery and by hand, with no environment variable:

```cpp
// myproj_paths.h
#pragma once
namespace myproj {
const char* build_path(const char* relative);   // relative to CMAKE_BINARY_DIR
const char* source_path(const char* relative);  // relative to CMAKE_SOURCE_DIR
}
```

```cpp
// myproj_paths.cpp (outline)
// 1. Get the path of the running executable:
//      macOS:   _NSGetExecutablePath (<mach-o/dyld.h>)
//      Linux:   std::filesystem::read_symlink("/proc/self/exe")
//      Windows: GetModuleFileNameW
// 2. From its folder, go up until a folder holds myproj_roots.txt.
// 3. Read the build= and source= lines. Check that build= names the folder
//    where the file is (a copied build tree would point at the old tree).
// 4. Return root / relative, normalized. Keep the strings alive for the
//    whole program (for example in a static std::set<std::string>).
// If the file is not found, print why and stop the program. Do not fall back
// to a default path: a silent fallback is how a test starts to read the files
// of another worktree.
```

Build it as one small library, and link it into each target that uses the macros.

### 2c. Rewrite the definitions in one place

The targets can keep their definitions as they are. A function at the end of the CMake file goes
through the targets and rewrites each absolute value:

| Written by the target | Becomes |
|---|---|
| `NAME="${CMAKE_BINARY_DIR}/x"` | `NAME=myproj::build_path("x")` |
| `NAME="${CMAKE_SOURCE_DIR}/x"` | `NAME=myproj::source_path("x")` |
| `NAME="$<TARGET_FILE:tool>"` | `NAME=myproj::build_path("<path of tool relative to the build tree>")` |
| A path outside the project, or a word | no change |

```cmake
# Is <value> inside <root>? Sets <out> to the rest of the path, or NOTFOUND.
function(_myproj_path_under value root out)
    string(FIND "${value}" "${root}" at)
    if(NOT at EQUAL 0)
        set(${out} NOTFOUND PARENT_SCOPE)
        return()
    endif()
    string(LENGTH "${root}" n)
    string(SUBSTRING "${value}" ${n} -1 rest)
    if(rest STREQUAL "")
        set(${out} "" PARENT_SCOPE)
    elseif(rest MATCHES "^/(.*)$")
        set(${out} "${CMAKE_MATCH_1}" PARENT_SCOPE)
    else()
        set(${out} NOTFOUND PARENT_SCOPE)  # a sibling folder such as <root>2/
    endif()
endfunction()

function(_myproj_relocate_definitions dir)
    get_property(targets DIRECTORY "${dir}" PROPERTY BUILDSYSTEM_TARGETS)
    foreach(t IN LISTS targets)
        get_target_property(defs ${t} COMPILE_DEFINITIONS)
        if(NOT defs)
            continue()
        endif()
        set(new "")
        foreach(d IN LISTS defs)
            if(d MATCHES "^([A-Za-z_][A-Za-z0-9_]*)=\"(.*)\"$")
                set(name "${CMAKE_MATCH_1}")
                set(value "${CMAKE_MATCH_2}")
                # The build tree first: it can be inside the source tree.
                _myproj_path_under("${value}" "${CMAKE_BINARY_DIR}" rel)
                if(value MATCHES "^\\$<TARGET_FILE(_DIR)?:[^>]+>(/.*)?$")
                    # Needs CMake 3.24 or later for $<PATH:...>.
                    set(d "${name}=myproj::build_path(\"$<PATH:RELATIVE_PATH,${value},${CMAKE_BINARY_DIR}>\")")
                elseif(NOT rel STREQUAL "NOTFOUND")
                    set(d "${name}=myproj::build_path(\"${rel}\")")
                else()
                    _myproj_path_under("${value}" "${CMAKE_SOURCE_DIR}" rel)
                    if(NOT rel STREQUAL "NOTFOUND")
                        set(d "${name}=myproj::source_path(\"${rel}\")")
                    endif()
                endif()
            endif()
            list(APPEND new "${d}")
        endforeach()
        set_property(TARGET ${t} PROPERTY COMPILE_DEFINITIONS "${new}")
    endforeach()
    get_property(subdirs DIRECTORY "${dir}" PROPERTY SUBDIRECTORIES)
    foreach(s IN LISTS subdirs)
        _myproj_relocate_definitions("${s}")
    endforeach()
endfunction()

# At the END of the top CMake file of the tests (or of the project), after all
# targets exist:
_myproj_relocate_definitions("${CMAKE_CURRENT_SOURCE_DIR}")
```

Notes:

- Call the function after all targets are defined, so it sees all of them.
- It reads only the `COMPILE_DEFINITIONS` property of each target. Definitions from
  `add_compile_definitions` are on the directory: rewrite those where you write them, as in step
  3, or read the directory property `COMPILE_DEFINITIONS` too.
- Skip folders that are not yours (for example a fetched googletest) when you go into
  subdirectories.
- So that each file can use the macros with no `#include`, you can add the header to every
  compile of the targets: `add_compile_options(-include myproj_paths.h)` (gcc and clang). The
  header has no `#include` of its own, so this costs almost nothing.

### 2d. Change the code that used the macro as a string literal

The macro is now an expression (`const char*`), not a string literal. Most uses do not change:

```cpp
std::filesystem::path p{FIXTURE_DIR};      // works as before
std::ifstream in{std::string{FIXTURE_DIR} + "/a.txt"};
```

These uses do not compile any more and need a small change:

| Before | After |
|---|---|
| `FIXTURE_DIR "/a.txt"` (literal concatenation) | `std::string{FIXTURE_DIR} + "/a.txt"` |
| `"-I" FIXTURE_DIR` | `std::string{"-I"} + FIXTURE_DIR` |
| `sizeof(FIXTURE_DIR)` | `std::strlen(FIXTURE_DIR) + 1` |
| `constexpr` / `static_assert` on the path | a run-time check |
| `#include FIXTURE_DIR "/x.h"` | add the folder with `-I` and `#include "x.h"` |

## Step 3: scratch and temporary folders

A test that writes files often gets its scratch folder through a `-D`. Give it a path relative to
the build tree:

```cmake
add_compile_definitions(
    "SCRATCH_DIR=myproj::build_path(\"test-scratch/$<TARGET_PROPERTY:NAME>\")")
```

The scratch folder stays inside the build tree of the worktree that runs the test. Two worktrees
that run tests at the same time do not share a scratch folder.

## Other things that keep a compile per folder

- **A generated header or source with an absolute path.** Read the path at run time (step 2), or
  write the generated file with relative paths.
- **Paths of tools outside the project**, for example `-DHOST_CXX="${CMAKE_CXX_COMPILER}"`.
  These are the same in each worktree on one machine, so worktrees share. A machine with the tool
  in another folder misses. Install tools at the same path on each machine, or read the path at
  run time.
- **Flags that record all definitions**: `-g3`, `-ggdb3`, `-fdebug-macro`,
  `-grecord-command-line`, `-frecord-gcc-switches`. Each `-D` value then goes into the object, so
  the compile stays per folder. Use `-g` (not `-g3`) when you want to share.
- **Precompiled headers and C++ modules**: a `-D` path stays in the key.
- **Main (non-test) code with a path**, for example a program that reads a data file from the
  source tree. The same pattern works. If the program is installed, it usually needs a path
  relative to its executable or an install prefix anyway.

## How to check the result

1. The count of step 1 prints `TOTAL 0`.
2. Make a second worktree (`git worktree add ../wt2`), configure it with the same options, and
   build it. `sccache --show-stats` shows hits for the compiles that were per folder before.
3. Run the tests in the second worktree. They must pass, and must not read or write files of the
   first worktree. To prove it, rename the first worktree's folder while the tests of the second
   one run.

## Without a change in the project

If you cannot change the project, slicecache still shares each compile that does not use a path
of the project (rule K). See [path-defines.md](measurements/path-defines.md) for what is shared,
what is not, and why.
