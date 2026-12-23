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
