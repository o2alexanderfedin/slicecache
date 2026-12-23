# C and C++ builds

slicecache caches C and C++ compiles through its linked `sccache`. CMake uses that `sccache` as the compiler launcher. Worktrees, clones and machines share the compiles. In a CMake project, a build with a full cache used about 4.5 times less CPU than a build with no cache ([measurement](measurements/cmake-front.md)).

## Switch it on

Run `slicecache setup`. The install command runs it for you.

Setup writes two things:

- The file `~/.local/share/slicecache/env.sh`. It sets `CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER` to the full path of the installed `sccache`.
- One marked line in the profile of your shell. The line runs `env.sh` when the file is there.

| Shell | The file that gets the line |
|---|---|
| zsh | `~/.zshenv`, and also `$ZDOTDIR/.zshenv` when `ZDOTDIR` is set |
| bash | `~/.bashrc`, and the first of `~/.bash_profile`, `~/.bash_login` and `~/.profile` |
| sh, dash, ksh | `~/.profile` |

Setup prints the line after `C/C++:`. New shells run it. Shells that are open do not, so run the line in each of them. For another shell, setup tells you to add the line to your shell profile by hand.

CMake reads the launcher variables only when it configures a new build folder, and only CMake 3.17 or later does this. Setup prints what to do with a build folder that exists:

```text
A build folder that exists keeps its old launcher: delete its CMakeCache.txt, or configure it with -DCMAKE_C_COMPILER_LAUNCHER=<sccache> -DCMAKE_CXX_COMPILER_LAUNCHER=<sccache>
```

Setup also warns about settings that send each compile through two caches. Two caches make each compile slower. Setup warns when:

- `CC` or `CXX` names a compiler cache (`ccache`, `sccache`, `distcc`, `icecc` or `buildcache`). Set it to the compiler only.
- A compiler on `PATH` (`cc`, `gcc`, `clang` and the others) is a compiler cache, for example a folder of ccache in front of `PATH`. Remove that folder from `PATH`.
- `CCACHE_*` variables are set. They matter only if ccache also wraps your compiler.
- `CMAKE_C_COMPILER_LAUNCHER` or `CMAKE_CXX_COMPILER_LAUNCHER` has another value. The value that is set last wins.

After you fix one of these, configure the build folders again: a build folder keeps the launcher of its first configure.

## Switch it off

Run `slicecache setup --off`. It removes `env.sh` and the line in the shell profile. Shells that are open keep the variables. Setup prints the command for them:

```sh
unset CMAKE_C_COMPILER_LAUNCHER CMAKE_CXX_COMPILER_LAUNCHER
```

The programs stay on disk. A build folder that was configured with the launcher keeps it, and still uses the cache, until you configure it again.

## Make and other build tools

Without CMake, put the full path of the installed `sccache` in front of the compiler. For example, in a Makefile:

```make
CC = /home/me/.local/share/slicecache/bin/sccache cc
CXX = /home/me/.local/share/slicecache/bin/sccache c++
```

slicecache changes the paths only for a compiler with the name of GCC or Clang: `cc`, `c++`, `gcc`, `g++`, `clang` or `clang++`, also with a target in front (`x86_64-linux-gnu-gcc`) or a version after it (`gcc-14`). The compiles of another compiler stay in their own folder, and other folders do not share them.

## Paths in objects and debug info

slicecache adds `-ffile-prefix-map=<root>=.` to each compile, one time for each spelling of the project root: as written, and with no symbolic link. Thus objects, `__FILE__` and the debug info hold paths relative to the project root, for example `./src/main.c`. A clone in another folder then gets the same object, and can use the entry of the first clone.

slicecache finds the project root of a compile in this order:

1. `SLICECACHE_PROJECT_ROOT`, an absolute folder, when the source is in it.
2. The nearest folder above the source with a `.git` folder or file. Thus worktrees work, and a submodule is its own root.
3. The folder of the compile, when the source is in it.

With no root, the compile stays in its own folder, and other folders do not share it. A build folder outside the root gets a map to `.` too.

A debugger finds the source files when it runs in the project root. Else, give it the project root as its source folder.

To switch this rule off, set `SCCACHE_BASEDIRS` yourself. Each value switches it off, also the empty value, which means no basedir and no map. A compile line that already has `-ffile-prefix-map`, `-fdebug-prefix-map`, `-fmacro-prefix-map`, `-fprofile-prefix-map` or `-fcoverage-prefix-map` gets no map and no basedir from slicecache.

Identical objects come only from identical relative paths. slicecache does this for the file paths, but not for a `-D` value that holds an absolute path of the project (a path define): such a value can keep a compile in its own folder, and only a change in the project fixes it. [What to change in a C/C++ project, and why](cpp-relocatable-paths.md) tells how to give such a path to the program at run time. The [path defines measurement](measurements/path-defines.md) gives the rule and the numbers.

## Share with other machines

All machines that share a cache need the same toolchain:

- the same compiler program, with the same version and build;
- the same system headers and SDK;
- the same flags.

When one of these differs, the machines get no hits from each other. They never get a wrong object, because the key holds the compiler and the text after the preprocessor. The project folder can differ between machines.

To share the cache, give the machines the same group key: see [Share the cache between machines](../README.md#share-the-cache-between-machines).

## Limits

- **Compiler.** GCC 8 or later, and Clang 10 or later. An older compiler fails on the `-ffile-prefix-map` flag. To use an older compiler, switch the path rule off with `SCCACHE_BASEDIRS`.
- **CMake.** CMake 3.17 or later reads the launcher variables from the environment.
- **An IDE.** An IDE that you start from the Dock, a start menu or a desktop file does not read your shell profile, so it gets no launcher. Start it from a shell, or put the two flags `-DCMAKE_C_COMPILER_LAUNCHER=<sccache>` and `-DCMAKE_CXX_COMPILER_LAUNCHER=<sccache>` into its CMake settings, with the full path of the installed `sccache`.
- **Build folders.** A build folder keeps the launcher of its first configure, also after `slicecache setup --off`.
- **A copied CMake cache.** A `CMakeCache.txt` that you copy to another machine keeps the full path of `sccache` on the first machine.
- **The environment of setup.** Setup sees only the environment of the shell where it runs. It does not see the variables of another shell or of an IDE.
- **The preprocessor.** Each hit still runs the preprocessor, because slicecache has no direct mode. Thus a hit is not free.
- **Systems.** No MSVC, no Windows and no CUDA.
- **A hung server.** A server that hangs (it does not end, and does not answer) holds its compiles. Stock sccache is the same: the client has no time limit for the answer of its server, because a long compile also takes a long time. To continue, stop the server process.
- **ccache (planned).** slicecache will also work as the remote storage of ccache, through a helper program. In that mode, ccache fails a compile when the helper program is not there. So switch slicecache off with `slicecache setup --off` before you delete its programs. Shells that are open, and IDE and CI settings that copied the ccache variables, still fail after that.

## When slicecache fails

A fault of slicecache does not stop a build. The compile is a miss, and the object is the same as without the cache. Tests in `crates/slicecache/tests/cpp_faults.rs` check this on C builds: a stopped server, a store that cannot be used, a busy store, a paused peer and a full store.

- **Stopped.** With no server, or when the server stops in the middle of a build, the compile runs locally. sccache then prints a warning with the words `compiling locally`. The next compile starts a new server.
- **No store.** A store that another process has, or that cannot open, gives no cache. While the server runs, the line `Cache location` of `sccache --show-stats` says why (`slicecache: none, because ...`). The server tries again every 10 seconds.
- **Slow.** A store that is busy when the server starts holds a compile for at most 5 seconds. A peer that does not answer costs at most 1 second when slicecache asks for an entry, or 30 seconds during a copy. Then that peer is not asked for 30 seconds. sccache waits at most 60 seconds for a cache read (`SCCACHE_CACHE_READ_TIMEOUT_SECS`).
- **Full.** When the store has no space for an entry, the entry is not stored. `slicecache stats` counts it as "not stored (full)".
