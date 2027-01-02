# C and C++ builds

slicecache caches C and C++ compiles in two ways. CMake uses the linked `sccache` of slicecache as the compiler launcher. ccache 4.13 or later can use slicecache as its remote storage ([ccache](#ccache)). Worktrees, clones and machines share the compiles. In a CMake project, a build with a full cache used about 5 to 6 times less CPU than a build with no cache ([measurement](measurements/cmake-front.md)).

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
- `CCACHE_*` variables are set. They matter only if ccache also wraps your compiler. `CCACHE_BASEDIR` is not in this warning, because the ccache path needs it (see [ccache](#ccache)). `CCACHE_NOHASHDIR` gets its own warning when the ccache path is on. The three variables of the ccache group (see [ccache](#ccache)) are in this warning only when `env.sh` has no ccache group or sets other values, for example in a shell that kept them after `--off`, or with another remote storage.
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

## ccache

slicecache can also keep the entries of ccache. ccache 4.13 or later starts the helper program `ccache-storage-slicecache`. The helper sends each request of ccache to the slicecache server of the store.

To switch it on, run `slicecache setup --ccache`, or add `-s -- --ccache` to the install command. Setup refuses, and changes nothing, when ccache is not on `PATH` or is older than 4.13, or when the config file of `--config` is not there. It also stops when the helper program cannot start.

Setup adds a group of lines to `env.sh`. The group starts with `if [ -x '<helper>' ]`, so it sets the variables only when the helper program is there:

| Variable | Value | Why |
|---|---|---|
| `CCACHE_REMOTE_STORAGE` | `slicecache://local helper=<helper> @config=<config file> @store=<store folder>` | ccache starts the helper from this URL. The paths in it are percent-encoded, so a space is `%20` |
| `CCACHE_REMOTE_ONLY` | `1` | ccache keeps one copy only, in the slicecache store (`remote_only`). It keeps no copy in its own folder |
| `CCACHE_NOCOMPRESS` | `1` | ccache does not compress its entries (compression off), so the same parts of two entries are kept one time |

Shells that are open do not get the variables: run the `C/C++:` line of setup in them. A later `slicecache setup` keeps the group as it is, also when `--store` or `--config` changed. To use the new settings, run `slicecache setup --ccache` again.

ccache is only used where a build calls it, for example `CC = ccache cc` in a Makefile. Setup does not put ccache in front of a compiler.

When no slicecache server runs, the helper starts the `sccache` that is next to it. This server does not stop after 10 minutes with no build. Stop it with `~/.local/share/slicecache/bin/sccache --stop-server`.

The server that the helper starts gets these settings from the environment of ccache: `SLICECACHE_GROUP_KEY`, `SLICECACHE_PEERS`, `SLICECACHE_PEER_PORT`, `SLICECACHE_MDNS`, `SLICECACHE_MAX_STORE_BYTES`, `SLICECACHE_TIMINGS`, `SLICECACHE_DURABILITY`, `SLICECACHE_SYNC_INTERVAL_MS` and `SLICECACHE_SYNC_MAX_PENDING`. Thus a machine that shares through these variables also shares the entries of ccache, a measurement gets the stage times of the ccache requests too, and the server syncs as these variables say. The server does not get the other `SLICECACHE_*` variables:

- `SLICECACHE_STORE` and `SLICECACHE_CONFIG` come from the URL that setup wrote.
- `SLICECACHE_SOCKET`: one server serves all projects, and the helper finds it by the store.
- `SLICECACHE_MAX_ENTRY_BYTES`: the helper reads its limit from the config file only, and the limit of the server must be the same.
- `SLICECACHE_PROJECT_ROOT` and `SLICECACHE_EXTRA_ROOTS` are for one compile of the launcher.

The server also does not get `SCCACHE_*` variables. ccache keeps a helper running, and the helper keeps the environment of the ccache process that started it. So the first ccache process after a start decides if the server shares. To be sure, put the group key in the config file (`slicecache setup --share` or `--join`).

To get hits from another folder, a ccache build needs two settings. Setup does not write them, because they are for each project:

- `base_dir` (`CCACHE_BASEDIR`) set to the project folder. ccache then keys the paths in the folder as relative paths.
- `-ffile-prefix-map=<project folder>=.` in the compile flags, for example in `CMAKE_C_FLAGS`. The object then holds relative paths only. The ccache path does not add this flag: ccache runs the compiler, and slicecache only keeps the entries.

Do not set `hash_dir = false` (`CCACHE_NOHASHDIR`). With the prefix map, ccache gets hits from another folder without it. Without the prefix map, it gives the second folder the object of the first folder, with the paths of the first folder in its debug info. Setup warns when the ccache path is on and `CCACHE_NOHASHDIR` is set, or the config file of ccache has `hash_dir = false` (and `CCACHE_HASHDIR` is not set). Setup looks for this file as ccache does: `CCACHE_CONFIGPATH`, `$CCACHE_DIR/ccache.conf`, `~/.ccache/ccache.conf`, `$XDG_CONFIG_HOME/ccache/ccache.conf`, then `~/Library/Preferences/ccache/ccache.conf` (macOS) or `~/.config/ccache/ccache.conf`. It does not read the system-wide config file of ccache.

**One copy.** With `remote_only`, ccache has no local copy of an entry. When slicecache has a fault, each compile is a miss, also for a file that you compiled a short time before.

**Switch it off.** `slicecache setup --ccache --off` removes only the ccache lines from `env.sh`. The launcher for CMake and the cargo switch stay on. `slicecache setup --off` switches off all: it removes `env.sh` with the ccache lines. For shells that are open, setup prints the command:

```sh
unset CCACHE_REMOTE_STORAGE CCACHE_REMOTE_ONLY CCACHE_NOCOMPRESS
```

The helper program stays on disk.

**After an update.** ccache keeps a helper running between compiles. When ccache is on `PATH`, each run of setup, and thus each run of the install command, stops the helpers of the URL with `ccache --stop-storage-helpers`. The next compile then starts the new helper.

**Not two caches in one build.** Do not use the CMake launcher and ccache in one build. Each compile then goes through two caches. Two caches make each compile slower, and keep each entry two times. Setup warns when `CC`, `CXX`, `PATH` or a launcher variable puts ccache in front of the compiler (see [Switch it on](#switch-it-on)), also with `--ccache`. Setup cannot see a CMake project that puts ccache in front of the compiler itself, for example with `RULE_LAUNCH_COMPILE`. For a CMake project, use the launcher only. Use ccache for builds that already call it.

The rules for the toolchain, IDEs and systems apply to ccache too: see [Share with other machines](#share-with-other-machines) and [Limits](#limits).

## Paths in objects and debug info

slicecache adds `-ffile-prefix-map=<root>=.` to each compile of a compiler that is new enough for it (GCC 8, Clang 10 or Apple clang 13 or later, see [Limits](#limits)), one time for each spelling of the project root: as written, and with no symbolic link. Thus objects, `__FILE__` and the debug info hold paths relative to the project root, for example `./src/main.c`. A clone in another folder then gets the same object, and can use the entry of the first clone.

slicecache finds the project root of a compile in this order:

1. `SLICECACHE_PROJECT_ROOT`, an absolute folder, when the source is in it. When the variable is not set, the key `project_root` of the config file. The key applies to every project of the user: see [Settings](setup.md#settings).
2. The nearest folder above the source with a `.git` folder or file. Thus worktrees work, and a submodule is its own root.
3. The folder of the compile, when the source is in it.

With no root, the compile stays in its own folder, and other folders do not share it. A build folder outside the root gets a map to `.` too.

### A dependency outside the project

A header or source outside the project root (for example googletest in its own folder, given with `GTEST_DIR` or `-I`) is part of the key with its full path. When it is at another path on another machine or in another clone, those compiles miss. Set `SLICECACHE_EXTRA_ROOTS` to such folders, with `:` between them, or put them in the key `extra_roots` of the config file. Each one then gets the same treatment as the project root: a map to `.` for both spellings, and a basedir.

```sh
export SLICECACHE_EXTRA_ROOTS="$HOME/src/googletest"
cmake -S . -B build -DGTEST_DIR="$HOME/src/googletest"
cmake --build build
```

The same in the config file, for all builds of the user:

```toml
extra_roots = ["~/src/googletest"]
```

- The variable wins over the key, also when its value is empty. Set the variable before the build, in the shell (or CI job) that runs the build. `sccache` reads the variable and the key at each compile, so a change applies at the next compile.
- Paths in the objects are relative to the folder: a header `<folder>/include/x.h` is written as `include/x.h`, as a file of the project root is.
- The maps are part of the key: all machines and clones that share must set the same number of extra folders, and these folders must exist on each machine (a folder that does not exist is skipped, and then the number differs). The key in the config file makes this easy to deploy: give each machine the same file, with a `~/` path when the folder is at the same place in each home folder.
- A source in such a folder with no `.git` above it (googletest's own sources) has that folder as its root, unless the working folder of the compile holds the source: then the working folder is the root.
- A folder in the project root adds nothing. An entry that is `/`, does not exist, or holds `:` or `=` is skipped. An entry of the variable that is not absolute is skipped too. An entry of the key that is not absolute (or does not start with `~/`) is an error of the config file, as for each path in the file: then each build runs without the cache, and `sccache --show-stats` names the error.
- This is for the launcher (the sccache path). The ccache path does not use it, because ccache has only one `base_dir`. With ccache, put the dependency at the same path on all machines.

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

### Slow or broken peers

A peer can be slow, stop to answer, or fail. Each ask of a peer has a time limit. A peer that does not answer in that time is a timeout. A wrong answer, a closed connection or an error of the peer is another fault. A peer that failed again and again is not asked for some time (the breaker skips it). When a copy from a peer stops, the copy goes on with another peer that has the entry. When no peer can give the entry, the compile gets a miss and runs. A peer fault never gives a wrong object.

`slicecache stats` and `sccache --show-stats` show the same peer counts, because the sccache server reads them from the counters that `slicecache stats` reads:

| What happened | `slicecache stats` | `sccache --show-stats` |
|---|---|---|
| A peer did not answer an ask in time | `peer timeouts` | `Peer timeouts` |
| A peer gave a wrong answer or an error, or its connection closed | `other peer faults` | `Other peer faults` |
| A peer was not asked, because the breaker skips it | `peers skipped by breaker` | `Peers skipped by breaker` |
| A copy went on with another peer after a peer failed | `switched to another peer` | `Switched to another peer` |

"switched to another peer" counts each copy that goes on at once with another peer that has the entry, after the peer of the copy failed. The chunks that the copy has already stay, so the switch costs only the time limit of the peer that failed.

`sccache --zero-stats` sets these lines of `sccache --show-stats` to zero; `slicecache stats` keeps counting from the start of the server. A cache that is not slicecache shows no peer lines.

## Direct mode

In direct mode, a C/C++ hit skips the preprocessor, as in stock sccache and ccache. The cache keeps a second entry for each compile: the direct entry. Its key comes from the source file, the flags and the compiler. It names the headers that the compile read, with their hashes, and the result entry. When the source and these headers did not change, the compile gets the result entry with no preprocessor run.

Direct mode is on by default. To switch it off, set `direct_mode = false` in the config file, or `SLICECACHE_DIRECT_MODE=false` in the environment of the sccache server (see [Settings](setup.md#settings)). A running server keeps its settings: stop it with `~/.local/share/slicecache/bin/sccache --stop-server`, and the next build starts it with the new value.

- A direct entry is written only after the result entry that it names is stored. Thus a direct hit never names a result that is not in the cache. The write does not hold the compile.
- A fault of a direct entry is a miss: the compile runs the preprocessor, as with direct mode off. It never fails the build.
- With direct mode on, the preprocessed text keeps its line markers and the include directives (`-dI`), so the keys of the results are not the keys of direct mode off. Thus a change of the setting, on or off, makes the C/C++ entries cold one time.
- For the same reason, all machines of a group must use the same value. Machines with direct mode on and machines with it off share no C/C++ results through their peers. Change the setting on all machines of a group at the same time.
- A source with no `#include` gets no direct entry.
- It works with the server-side storage only, not with the client-side mode of sccache.

### Upgrade from a release with direct mode off by default

In release 0.7.0, direct mode is off by default, and older releases do not have it. When you upgrade from 0.7.0 or older:

- **The C/C++ cache starts empty one time.** With direct mode on, the result keys change (see above). This is also true when direct mode was on already: this release changes the format of the direct entry (format 7) and how the include directives go into the result key, so each direct entry and each C/C++ result of the old release is a miss one time.
- **Upgrade all machines of a group at the same time.** Machines with direct mode on and machines with it off share no C/C++ results through their peers. To upgrade the machines at different times, first set `direct_mode = false` on all of them (release 0.7.0 reads this setting too). Do not put it into the config file of a release older than 0.7.0: that release does not know the setting and refuses the file. Such a release shares no C/C++ results with 0.7.0 or later in any case. Later, remove the setting on all machines at the same time.
- **Restart the running sccache servers**, so that they read the new default: run `~/.local/share/slicecache/bin/sccache --stop-server`, or run `slicecache setup`, which stops the old server. The next build starts the server again.

### When a compile does not use direct mode

One check decides for each compile if it can use direct mode. When the check says no, the compile does not read or write a direct entry. It runs the preprocessor, as with direct mode off, and it gets a normal hit or a miss. It never gets a wrong object. The check says no in these cases:

- **A flag that is not on the allow list** (rule `flag`). The list has the flags of a typical build: `-c`, `-o`, `-I`, `-iquote`, `-isystem`, `-idirafter`, `-D`, `-U`, `-include`, `-imacros`, `-std=`, `-O…`, `-g…`, `-W…`, `-w`, `-pedantic…`, `-m…`, `-arch`, `-target`, `-isysroot`, `--sysroot`, `-stdlib=`, `-pthread`, `-pipe`, `-dynamic` (only this exact flag, not `-dynamiclib`), the dependency flags `-MD`, `-MMD`, `-MF`, `-MT`, `-MQ` and `-MP`, `-x` with `c`, `c++`, `objective-c`, `objective-c++` or `assembler-with-cpp`, and the `-f…` flags. Each other flag keeps the compile from direct mode, for example `-ansi`, or `-Xarch_<arch>` (for example `-Xarch_x86_64`), because direct mode cannot tell for which arch its value is. These flags are never on the list:
  - Precompiled headers and modules: `-include-pch`, `-emit-pch`, `-fpch-…`, `-fmodules…`, `-fmodule-…`, `-fcxx-modules`, `-fimplicit-modules`, `-fprebuilt-…`, `-fbuiltin-module-map`, and `-x` with a header language such as `c-header` or `c++-header`. A header or a module build does not use direct mode either. sccache does not cache a compile with `-fmodules` at all.
  - Any `-Xclang` flag. CMake writes `-Xclang -include-pch` for `target_precompile_headers`, so such a target does not use direct mode.
  - `-Xpreprocessor`, `-Wp,…`, `-MG`, `-H`, `-save-temps`, `-ivfsoverlay`, `--embed-dir`, `-iprefix`, `-iwithprefix…`, `-iwithsysroot`, `-gcc-toolchain`, framework folders (`-F`, `-iframework`), a header map (a `.hmap` file given to `-I`, `-iquote`, `-isystem` or `-idirafter`) and an argument file (`@file`).
- **A precompiled header next to an `-include` file** (rule `pch`). For `-include cfg.h`, GCC and Clang can read `cfg.h.pch` or `cfg.h.gch` instead of `cfg.h`, and the preprocessed text does not name that file.
- **A time macro in an argument** (rule `time_macro`), for example `-DSTAMP=__TIME__`. `__TIME__`, `__DATE__` and `__TIMESTAMP__` change with the clock, so a stored result cannot be right.
- **`__has_include` or `__has_embed` in an argument**, for example `-DHAS_A=__has_include(<a.h>)` (rule `probe`, or `embed` for `__has_embed`). The scan of the source sees only the name of such a macro.
- **`DEPENDENCIES_OUTPUT` or `SUNPRO_DEPENDENCIES` in the environment** (rule `dependency_env`). With them GCC and Clang write a dependency file while they preprocess, and a direct hit skips the preprocessor. Use `-MD` or `-MMD`: a direct hit writes their `.d` file.
- **Other compilers.** Direct mode is for GCC and Clang only.

The text of the source and of each header (system headers too) is scanned for what the preprocessed text does not show. Each of these keeps the compile from direct mode:

- **A time macro** (rule `time_macro`): `__TIME__`, `__DATE__` or `__TIMESTAMP__` anywhere in the file, also in a comment. There is no setting to allow them.
- **`#embed` or `__has_embed`** on a directive line (rule `embed`). The preprocessed text holds the data as numbers and does not name the data file, so a direct hit would keep the old data after the file changes. Only a directive counts: a comment such as `/// handles #embed directives` keeps direct mode.
- **A `__has_include` or `__has_include_next` whose name a macro makes** (rule `probe`), for example `#define HDR <opt.h>` and then `#if __has_include(HDR)`. A probe leaves no trace in the preprocessed text, so the answer of such a probe cannot be checked on a hit. A probe with a literal name (`__has_include(<a.h>)`) on an `#if` or `#elif` line keeps direct mode (see "Header probes"). `#define __has_include(x) 0`, `#ifdef __has_include` and `defined(__has_include)` are not probes.
- **A probe in a macro that cannot be checked, or a probe name that a macro can make** (rule `probe`): in the body of a `#define`, a quoted name (`#define HAS_A __has_include("a.h")`, which the compiler looks for beside the file that uses the macro), `__has_include_next`, an angle name in which a macro can be (see "Header probes"), and a probe name with no `(` after it, other than an alias (below); the name with no `(` after it on an `#if` line (an argument of a macro); and parts of a probe name that token pasting (`##`) can join, for example `#define P(a, b) a##b` and then `#if P(__has_, include)(<a.h>)`, or `-DPFX=__has_`. For the last rule, the parts are the identifiers on the `#if` and `#elif` lines and in the bodies of `#define` (not the parameters) of the source and of all headers, and those in the values of the arguments, all together. If they can make a probe name, the compile writes no entry. The headers of `<stdint.h>`, `<stdio.h>`, `<vector>` and `<cstdint>` do not have such parts. ccache and stock sccache do not check header probes at all, so a header that a probe looks for and that is new can give them an old object.
- **A use of an alias of a probe name that cannot be checked** (rule `probe`). An alias is an object-like macro whose whole body is `__has_include` or `__has_include_next`, as in the googletest header `gtest/internal/gtest-port.h` (`#define GTEST_INTERNAL_HAS_INCLUDE __has_include`). A call of an alias with a literal name keeps direct mode (see "Header probes"). These uses do not: an alias of an alias (`#define HAS2 HAS`), a name that a macro makes (`#if HAS(HDR)`), the alias with no `(` after it on an `#if` line, the alias in the body of a function-like macro (`#define HAS_H(h) HAS(h)`), a quoted name or `__has_include_next` in a macro body, the name of an alias in an argument (`-DHAS2=HAS`), one name that is an alias of both probe names, and parts of an alias name that token pasting can join (`#if CAT(HAS_, INC)(<a.h>)`, the same rule as for the probe names).

A directive line is a line (lines joined over a backslash at the end) whose first token is `#`, after blanks and comments. The rules for the source refuse before the lookup; the rules for a header refuse the entry after the preprocessor ran.

Some rules can also stop a compile after the preprocessor ran: then the compile writes no direct entry. For example, a source or a header that changed during the compile (rule `too_new`), a path of the project left in the preprocessed text (rule `basedir_in_text`), a `-D` value with a path that goes into the key as written (rule `path_define`), or an assembler directive that reads a file (rule `incbin`): `.incbin` followed by anything but `(` (a blank, a tab or a quote), or `.include` with a file name, in the preprocessed text of an assembler file or in inline `asm`.

A compile checks its inputs again after the compiler ran, as ccache does: the source, the files of flags such as `-fprofile-use=`, and each header. If one of them changed during the compile (its time is the start of the compile or later, or the source text is not the text that the direct key read), the compile stores neither its result nor its direct entry, and counts the rule `too_new`. Thus a source that is saved during a build, and later goes back to its old text, cannot give the object of the other text. The build gets the object that the compiler made, and the next build compiles again.

To see why compiles do not use direct mode, run `slicecache stats`. Each compile with direct mode on counts one time in `direct hits` or in one of the `direct misses` lines: no entry, changed (a header changed), not allowed (a rule said no before the lookup), or fault. With [verify mode](#verify-mode) on, a compile that finds its entry counts in `direct verify checks` instead of `direct hits`. The lines `direct not allowed: <rule>` count each refusal by its rule. `slicecache stats --json` has the same numbers, with the rule counts in `direct_not_allowed`.

`sccache --show-stats` shows the same counts, because the sccache server reads them from the counters that `slicecache stats` reads. Each compile counts once, when direct mode decides it, and not by how the compile ends (a hit, a compile, or a failed compile):

| What direct mode did for the compile | `slicecache stats` | `sccache --show-stats` |
|---|---|---|
| The entry gave the result, and the preprocessor did not run (also when the result is gone and the compile runs) | `direct hits` | `Direct cache hits` |
| No entry, a changed header, a rule said no before the lookup, or a fault | `direct misses, no entry`, `changed`, `not allowed`, `fault` | `Direct cache misses` (the sum of the four) |
| Verify mode found the entry and checked it | `direct verify checks` | `Direct verify checks` |
| The check found another result key | `direct verify mismatches` (also a check) | `Direct verify mismatches` |
| The check gave no answer | `direct verify failed` (also a check) | `Direct verify failed` |

`sccache` shows these counts under the language `C/C++`. `sccache --zero-stats` sets the counts of `sccache --show-stats` to zero; `slicecache stats` keeps counting from the start of the server.

### What the direct key holds

A direct hit skips the preprocessor, so its key must hold each input that can change the object for the same source text and flags. Besides the compiler, the language, the flags, the source path and the source text, the key holds:

- **Variables.** The variables of the normal key: `SCCACHE_C_CUSTOM_CACHE_BUSTER`, `CPATH`, `C_INCLUDE_PATH`, `CPLUS_INCLUDE_PATH`, `OBJC_INCLUDE_PATH`, `OBJCPLUS_INCLUDE_PATH`, `MACOSX_DEPLOYMENT_TARGET`, `IPHONEOS_DEPLOYMENT_TARGET`, `TVOS_DEPLOYMENT_TARGET`, `WATCHOS_DEPLOYMENT_TARGET`, `SDKROOT`, `CCC_OVERRIDE_OPTIONS` and `SCCACHE_DTLTO_INPUTS_DIGEST`. It also holds `DEVELOPER_DIR` and `TOOLCHAINS` (the toolchain of the `xcrun` shims on macOS), `GCC_EXEC_PREFIX` and `COMPILER_PATH` (the `cc1` of GCC and its own include folders) and `SOURCE_DATE_EPOCH`, which change only the preprocessed text. The run that reads the built-in folders keeps its answer per value of these variables too. The two keys read one list. For example, a changed deployment target gives another object from the same preprocessed text, so it is a direct miss.
- **The working folder**, as the path from the project root to it (for example `src`, or `../build` for a build folder next to the project). A relative `-I.` finds other headers in another folder, so two folders of one tree get two keys, also two build folders next to the project. The same folder in another clone of the project gets the same key.
- **The dependency flags.** These are the names `-MD`, `-MMD`, `-MP`, `-MG`, and whether `-MF`, `-MT` and `-MQ` are on the command line that the compiler gets. Their values are not in the key: a direct hit writes the `.d` with the target of this compile (see below). sccache adds `-MT <object>` and `-MF <object>.d` to a compile with `-MD` or `-MMD` that has none. Thus `-MD` alone and `-MD -MT x.o` give the same key, and so do `-MD -MF a.d` and `-MD -MF b.d`.

A direct entry holds no timestamps of the headers, only their paths, sizes and hashes. Two entries of the same files have the same bytes, made on any machine and at any time. A stored entry is untrusted: an entry of another format, one that names a result key that is not 64 lowercase hex digits, or one with more than 101 results or 200,000 records (headers, places with no header and probes) is a miss. A header that the entry names must be a regular file (also through a symbolic link): a FIFO or a device is a miss, and it is not opened.

### A new header that shadows an old one

The compiler finds a header in the first folder of its search path that has a file of that name. A new file of the same name in an earlier folder therefore changes what the preprocessor reads, also when no header of the entry changed (sccache issue #3110). Direct mode checks for this:

- When it writes a direct entry, it takes the search path of the compile: the folder of the file that has the `#include` (for a forced `-include` or `-imacros` file, the working folder), the `-iquote`, `-I`, `-isystem` and `-idirafter` folders, the folders of `CPATH` and the other `*_INCLUDE_PATH` variables, and the built-in folders of the compiler (for example `/usr/local/include` and the SDK folders). For each header, it records each earlier folder that has no file of its name. It does this for each `#include` with a literal name in the source and in each header too, because an include that `#pragma once` or an include guard skips leaves no trace in the preprocessed text.
- On a hit, it looks in each of these folders again. A new file of that name in one of them makes the compile a miss (`direct misses, changed`), so the compile runs the preprocessor and gets the right object. This also holds for a user header that has the name of a system header, such as `inc/stdio.h`, and for another folder of the project that has an extra header.
- The built-in folders come from one `<compiler> -x <language> -E -v -dM /dev/null` run per compiler, flag set, working folder and key variables (the same run gives the macros that the compiler defines, for the header probes). The server keeps the answer in memory. A folder that does not exist yet is checked too, because the compiler leaves it out of the `-E -v` list: a folder in the flags, and a built-in folder that the `-E -v` run names as `ignoring nonexistent directory` (on Debian and Ubuntu, `/usr/local/include/x86_64-linux-gnu` comes before `/usr/include`). Its place in the list is not known, so it is checked as if it came first. A hit checks such a folder one time; only when the folder exists does it check each header name in it. The same holds for the first folder of a header name of more than one part (with no `..` part, which Windows resolves with no folder): for the names `__algorithm/*.h` of libc++, a hit checks one time whether each earlier folder has a folder `__algorithm`, and checks the names only in a folder that has it. This is only for the time of one lookup, so a folder made later counts.
- A header found through a framework folder of the compiler (`X.framework/Headers/Y.h`) is checked as `X/Y.h`. Frameworks given with `-F` or `-iframework` do not use direct mode (rule `flag`).
- When the check cannot model a compile, the compile writes no direct entry (rule `include_not_modelled`): a header that no folder of the search path holds, a framework path of another form, a failed `-E -v` run, or preprocessed text that ends inside a header. A file of the name that is newer than the start of the compile writes no entry either (rule `too_new`).
- An include whose name a macro makes (`#include MACRO`, as in Boost.Preprocessor) has no name in the text. So the preprocessor of a compile that writes a direct entry also runs with `-dI`: it writes each include directive that runs, with its name after macro expansion, also one that a guard skips. Direct mode reads these lines (and takes them out of the text before the key is made) and checks such an include like one with a literal name. If an entered header has no such line before it, the text does not show every include, and the compile writes no entry (rule `include_not_modelled`).
- A header outside the project and every extra root that a relative `-I` (for example `-I../inc`) finds keeps the direct entry in its own clone: another clone with the same flags has its own copy of that folder.

### Header probes

`__has_include("x.h")` and `__has_include(<x.h>)` ask whether a header exists, and `__has_include_next` asks the same for the folders after the folder of the current header. A probe leaves no trace in the preprocessed text, and a probe that finds nothing is not even in the `.d` file. So direct mode records each probe with a literal name, and a hit checks it again:

- When it writes a direct entry, it takes each literal probe on an `#if` or `#elif` line of the source and of each header, system headers too (there is no exemption). It looks for the name in the search path of the probe: for `"x.h"`, the folder of the file with the probe, then the search path; for `<x.h>`, the search path; for `__has_include_next`, the folders after the first folder where the compile found the file with the probe (all folders for the source). It records each folder that it looked in up to the first one that has a file of the name, and whether that folder had it. For `__has_include_next` it records every folder from its start.
- On a hit, each recorded folder must still have the file, or still have none. A new header where a probe found none, or a header that a probe found and that went, makes the compile a miss (`direct misses, changed`). The folders are recorded as the shadow check records them, so an entry made in one folder is a hit in a copy of the tree and is checked against the headers of that copy.
- An alias of a probe name (an object-like `#define` whose whole body is `__has_include` or `__has_include_next`, such as `#define GTEST_INTERNAL_HAS_INCLUDE __has_include` of googletest) is read like the probe name. The alias counts wherever the source or a header defines it so, whatever else defines or undefines the name, and it can be used in another file than the one that defines it: when a compile has an alias, the entry write reads each file again and takes each call of an alias with a literal name on an `#if` or `#elif` line (`#if GTEST_INTERNAL_HAS_INCLUDE(<version>)`) as a probe of that file, and each angle call in a `#define` body as a probe of a macro body (see below). The compiler does not expand the macros in the name of a call on an `#if` line, as for `__has_include(<x.h>)`, except in the arguments of a macro call (next item). Each other use of an alias does not use direct mode (rule `probe`, see above). So the googletest test sources of abseil use direct mode, and a header that an aliased probe looks for and that is new makes a miss, not an old object.
- A probe in the arguments of a macro call on an `#if` or `#elif` line, such as `#if ID(__has_include(<version>))`: there the compiler expands the macros in the angle name first (with `#define version nosuch.h` it asks for `nosuch.h`, Apple clang 21). So such a probe is read like an angle probe in a `#define` body (next item), also through an alias (`#if ID(GTEST_INTERNAL_HAS_INCLUDE(<version>))`). A quoted name or `__has_include_next` there does not use direct mode (rule `probe`). A macro can also open the call (`#define OPEN ID(`, then `#if OPEN __has_include(<version>))`): a line with a `)` that closes no `(` of the line shows it, and a probe on such a line does not use direct mode (rule `probe`). A probe in parentheses with no name before them (`#if (__has_include(<a.h>))`) is read as before. The entry format is 8 since this rule: an entry of 7 can hold a probe of the unexpanded name, and is a miss.
- An angle probe in the body of a `#define`, such as `#define _GLIBCXX_USE_TBB_PAR_BACKEND __has_include(<tbb/tbb.h>)` in libstdc++, is recorded as a probe of the file that defines it, also when no file uses the macro. Where the macro is used, the compiler expands the macros in the name (with `#define FOO bar`, `<FOO/y.h>` asks for `bar/y.h`), so the probe is recorded only when no word of its name (`tbb`, `h`) can be a macro: not a parameter of the `#define`, not a name that a `#define` of the source or of a header defines, not a `-D` or `-U` name, and not a macro that the compiler defines (for example `linux` and `unix` in the GNU modes of GCC and Clang). Else, and with `-imacros`, the compile does not use direct mode (rule `probe`).
- A probe in a part of the file that the preprocessor skips (`#if 0`) is checked too. This can give a miss that is not needed, never a wrong hit.
- A file of the name that is newer than the start of the compile writes no entry (rule `too_new`).
- A probe whose name a macro makes, a probe in a macro body that cannot be checked, a use of an alias that cannot be checked, and a probe name or alias name that token pasting can make do not use direct mode (rule `probe`, see above): such a compile uses the normal path.

### The .d file after a direct hit

A compile with `-MD` or `-MMD` writes a `.d` file, which make and ninja read to know which headers an object needs. A direct hit writes this file from the cache, before the object:

- It names the headers of the folder of this compile, also when the direct entry was made in another folder. The cache keeps the `.d` without the project root and puts the root of this compile back.
- Its target is the target of this compile: the `-MT` value, the `-MQ` value quoted for make, or else the `-o` path. Thus `make -q` and `ninja -n` find no work after a hit, and make rebuilds after an edit of a header.
- `-MD` or `-MMD` with no `-MF` also writes the `.d` (next to the object, with the extension `.d`), as the compiler does.
- A hit that cannot write the `.d` or the object is a miss: the compile runs. For example, a result stored by a compile with no `-MD` has no `.d`. It never fails the build.
- A project root whose path has a space, a tab, `#` or `$` shares no `.d` with other folders. The compiler writes such a path escaped for make, so the cache keeps the `.d` with its root: a direct hit in the same folder writes it, and in another folder the compile is a miss.

Direct entries are shared across folders on one machine in the same way as normal hits (see [Paths in objects and debug info](#paths-in-objects-and-debug-info)). A header under an extra root, or a generated header in a build folder outside the project, keeps the direct entry per folder: in the other folder the compile runs the preprocessor (a normal hit or a miss). It never gets a wrong object.

This release changes the format of the stored C/C++ entries, so these entries are cold one time after the update.

### Verify mode

Verify mode checks each direct hit. It is for test builds that show if a direct entry can give a wrong result in your builds.

To switch it on, set `verify_direct = true` in the config file, or `SLICECACHE_VERIFY_DIRECT=true` in the environment of the sccache server (see [Settings](setup.md#settings)). It needs direct mode, which is on by default. Without direct mode it does nothing. As for direct mode, stop the running server so that the next build starts it with the new value.

- Each compile that finds a direct entry runs the preprocessor, so verify mode gives no speed gain while it is on.
- The compile always uses the result of the preprocessed text, never the result that the direct entry names. Thus the build is right also when the entry is wrong.
- When the two results differ (a mismatch), the direct entry is removed, and the compile writes a new one. A removal goes into the same queue as the new entries, in order, and is never dropped. Until the store took it, the server finds no entry for the key. If the store does not take it, `slicecache stats` counts it in `direct removals lost` (`direct_remove_failed` in `--json`), and the server finds no entry for the key until a new entry of the key is stored. After a restart of the server, such an entry can be found again: verify mode then checks it again. The sccache server logs a warning with the source file, the two keys and the likely reason (to keep it, set `SCCACHE_LOG=warn` and `SCCACHE_ERROR_LOG=<file>` in the environment of the server): a header that is new, not read or changed, a new file that shadows a header, or a header probe with another answer. "No input difference found" means an input that the direct entry does not model. 
- A check that gives no answer is a failed check, not a mismatch: the preprocessor fails for a found entry, or an input changed during the compile (see the check after the compile above). The server logs a warning for it too. A preprocessor that exits with an error code removes the entry, because the entry would give an object for a compile that fails (an input that the entry does not model). A preprocessor that a signal stops (a killed compiler, an out-of-memory kill, Ctrl-C) or that does not start, and an input that changed, say nothing about the entry: it stays.
- `slicecache stats` counts each check in `direct verify checks`, each mismatch in `direct verify mismatches` and each failed check in `direct verify failed` (`verify_checks`, `verify_mismatches` and `verify_failed` in `--json`). A mismatch and a failed check are checks too. A check is not a direct hit. `sccache --show-stats` shows them as `Direct verify checks`, `Direct verify mismatches` and `Direct verify failed`.

A mismatch count above zero means that direct mode can give a wrong object for some compile of your build: please report it, with the warning from the log. A failed check is no such sign, but read its warnings in the log: a preprocessor that fails for a found entry, again and again, can show an input that direct mode does not model.

## Limits

- **Compiler.** The map needs GCC 8, Clang 10 or Apple clang 13 or later. slicecache asks each compiler for its version one time (`--version`, and `-dumpversion` for GCC) and keeps the answer in `$XDG_STATE_HOME/slicecache/compilers`, or in `~/.local/state/slicecache/compilers` when `XDG_STATE_HOME` is not set. An older compiler, or one whose version is not known, gets no map: its compile works, but its key is per folder, as for other compilers.
- **CMake.** CMake 3.17 or later reads the launcher variables from the environment.
- **An IDE.** An IDE that you start from the Dock, a start menu or a desktop file does not read your shell profile, so it gets no launcher. Start it from a shell, or put the two flags `-DCMAKE_C_COMPILER_LAUNCHER=<sccache>` and `-DCMAKE_CXX_COMPILER_LAUNCHER=<sccache>` into its CMake settings, with the full path of the installed `sccache`.
- **Build folders.** A build folder keeps the launcher of its first configure, also after `slicecache setup --off`.
- **A copied CMake cache.** A `CMakeCache.txt` that you copy to another machine keeps the full path of `sccache` on the first machine.
- **The environment of setup.** Setup sees only the environment of the shell where it runs. It does not see the variables of another shell or of an IDE.
- **The preprocessor.** A compile that does not use direct mode (see [When a compile does not use direct mode](#when-a-compile-does-not-use-direct-mode)) runs the preprocessor also on a hit, so such a hit is not free. With direct mode off, every hit runs it.
- **Systems.** No MSVC, no Windows and no CUDA.
- **A hung server.** A server that hangs (it does not end, and does not answer) holds its compiles. Stock sccache is the same: the client has no time limit for the answer of its server, because a long compile also takes a long time. To continue, stop the server process.
- **The socket folder.** The socket of the sccache server is in `/tmp/slicecache-<uid>`. This must be a real folder (not a symbolic link) that you own, with no access for group and other users (mode 700). Else another user could listen on the socket and send back wrong objects. So when the folder is not like this, each compile runs without the cache, and stderr names the folder and the fix: `chmod 700 <folder>`, or, when another user owns the folder, that user or root must remove it. The ccache helper does the same check on this folder, where the socket of the store owner is: it does not use a socket in a bad folder, and ccache compiles without the remote cache.
- **ccache: a missing helper.** When `CCACHE_REMOTE_STORAGE` names a helper program that is not there, ccache fails each compile. A new shell is safe, because `env.sh` sets the variables only when the helper is there. So run `slicecache setup --off` before you delete the programs. Shells that are open, and IDE and CI settings that copied the ccache variables, still fail after that: unset the variables there.
- **ccache: a helper that does not start.** When the helper does not start, ccache waits 10 seconds for it, then compiles without the cache and counts `remote_storage_timeout`.

## When slicecache fails

A fault of slicecache does not stop a build. The compile is a miss, and the object is the same as the object of a compile with no fault. The one exception is a missing ccache helper (see [Limits](#limits)). Tests check this on C builds:

- `crates/slicecache/tests/cpp_faults.rs`, with the launcher: a stopped server, a store that cannot be used, a busy store, a paused peer and a full store. Each object is compared with a plain compile that has the two path flags of slicecache. Two more tests there give the launcher a socket folder that other users can open: the compile runs without the cache, and stderr says why (see [Limits](#limits)).
- `crates/slicecache/tests/ccache_faults.rs`, with ccache: a server or a helper that stops in the middle of a build, a store that cannot be used, a paused server and a full store. Each object is compared with a compile through ccache with no remote storage, because ccache adds flags of its own to the compile.

With the launcher:

- **Stopped.** With no server, or when the server stops in the middle of a build, the compile runs locally. sccache then prints a warning with the words `compiling locally`. The next compile starts a new server.
- **No store.** A store that another process has, or that cannot open, gives no cache. While the server runs, the line `Cache location` of `sccache --show-stats` says why (`slicecache: none, because ...`). The server tries again every 10 seconds, and every 0.25 seconds while another process has the store, so it takes the store as soon as it is free.
- **Slow.** Until the server has opened the store (on a busy disk this can take many seconds), the gets of the compiles wait for the open, but all of them together for at most 3 seconds after each server start. So a short open still gives hits, and a long one costs at most 3 seconds. After that, each compile is a miss until the open ends. A put never waits, so its entry is not stored: `lost puts` counts these entries, and sccache counts them as cache write errors. A peer that does not answer costs at most 1 second when slicecache asks for an entry, and at most 10 seconds for each batch of chunks during a copy (less for a peer that answered fast before). After 3 faults in a row that peer is skipped for 30 seconds. Each fault after a skip doubles that time, up to 10 minutes. No request waits more than 30 seconds for peers in total. See [Slow or broken peers](#slow-or-broken-peers). sccache waits at most 60 seconds for a cache read (`SCCACHE_CACHE_READ_TIMEOUT_SECS`).
- **Full.** When the store has no space for an entry, the entry is not stored. `slicecache stats` counts it as "not stored (full)".

With ccache, when the server stops, is slow or cannot use the store, the helper answers ccache before the 10 seconds that ccache waits (its `data-timeout`). So such a fault makes a compile wait less than 10 seconds. The error answer makes the compile a miss. ccache then counts `remote_storage_error` in `ccache --print-stats`, and does not use slicecache for the rest of that compile. The tests check that `remote_storage_timeout` stays 0 in these cases. For a helper that does not start, see [Limits](#limits).

- **Stopped.** When the server stops, the helper starts it again for the next request. When the helper stops, ccache starts a new one.
- **No store.** A server that cannot use the store gives no answer to the helper. The helper then answers with an error in at most 5 seconds. When that server ran already before the request, the helper then answers each request with an error at once for the next 30 seconds.
- **Slow.** The helper waits at most 5 seconds for an answer to a get, and 8 seconds for a put, also while the server still opens the store. Then it answers with an error. For the next 2 seconds, it answers each request with an error at once.
- **Full.** An entry that does not fit is not stored, and ccache counts no error. `slicecache stats` counts it as "not stored (full)". The next compile of the same file is a miss.
