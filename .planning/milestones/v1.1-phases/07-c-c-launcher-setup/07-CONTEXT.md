# Phase 7: C/C++ Launcher Setup - Context

**Gathered:** 2026-12-21
**Status:** Ready for planning (owner decisions recorded; output wording at Claude discretion)

<domain>
## Phase Boundary

`slicecache setup` also switches on the C/C++ launcher: it writes an environment file that sets `CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER` to the installed, linked `sccache`, and prints the one line that sources it (CSET-01). `slicecache setup --off` removes what setup wrote for C/C++ and keeps the `sccache` binary on disk (CSET-02). Setup warns when `CC`, `CXX`, a `CCACHE_*` variable or another launcher conflicts, and says that an existing build tree needs a new configure (CSET-03).

Not in this phase: the basedir, the root detection and `-ffile-prefix-map` (Phase 6), the measurement (Phase 8), `setup --ccache` and the ccache helper (Phase 9), the fault matrix and the user docs (Phase 10), CUDA (deferred by the owner).

</domain>

<decisions>
## Implementation Decisions

### Env file location and delivery (owner decisions 2026-12-21)
- The env file is `~/.local/share/slicecache/env.sh`: the parent folder of `config::programs_folder()` (`~/.local/share/slicecache/bin`), from the same `HOME` rule, so the sandboxed-home tests of `tests/setup.rs` keep working. It is a POSIX `sh` file and works for sh, bash and zsh. — **Reversibility:** costly — users paste the path into their shell profiles; a later move breaks each profile line without a message (the guard below makes it silent). Accepted: setup now owns the profile line (below), so a later move is done by setup, not by the user.
- Owner decision 2026-12-21: setup EDITS the shell profile by default (as rustup does). It appends one marked, guarded line (`[ -f F ] && . F` with a marker comment) to the profile of the user shell (~/.zshrc for zsh, ~/.bashrc and ~/.bash_profile or ~/.profile for bash, ~/.profile for sh), only if the marked line is not there yet (idempotent). `--off` removes exactly the marked line(s) and nothing else. Setup also prints the source line for the shell that is open now. Tests use a sandbox HOME, so no real profile is touched.
- The printed line is guarded and names the installed path, not the temp folder of `install.sh`: `[ -f '<home>/.local/share/slicecache/env.sh' ] && . '<home>/.local/share/slicecache/env.sh'`. After `--off` deletes the file, a profile that keeps this line still starts with no error.
- Amended 2026-12-22 (review fixes, see `06-07-REVIEW.md`):
  - For zsh the line always goes into `~/.zshenv`, and also into `$ZDOTDIR/.zshenv` when `ZDOTDIR` is absolute and is not `HOME` (fix 39c7f63: with `ZDOTDIR` exported from `~/.zshenv`, a new zsh never reads `$ZDOTDIR/.zshenv`), not `.zshrc`. zsh reads `.zshrc` only in interactive shells, so a configure from a script, an IDE or an agent shell got no launcher and used ccache again with no message. Setup removes the line of an older setup from `.zshrc`. `--off` removes the line from `.zshenv` and `.zshrc`, in the home folder and in `ZDOTDIR`.
  - The line is now `if [ -f F ]; then . F; fi` (IN-02): as the last line of a profile it exits 0 when F is missing, so a `set -e` script that sources the profile does not stop. Setup replaces an old marked line.
  - Login bash reads the first of `.bash_profile`, `.bash_login` and `.profile`; setup now picks `.bash_login` before `.profile`, and `--off` also looks at it (IN-03).
  - A profile that is not UTF-8 is edited as bytes (WR-08). A profile that cannot be read or written no longer stops setup or `--off`: setup warns and says what to add or remove by hand (WR-09).

### What --off removes
- `--off` deletes `env.sh` (only when its first line is the slicecache marker), stops the server as today, and keeps `bin/sccache` and `bin/slicecache` and the store. A build tree that cached the launcher path still builds, and still uses the cache, because the linked `sccache` starts its server again on the next compile.
- `--off` turns off cargo and C/C++ together (one switch, as the requirement text "setup --off" implies). There is no per-language off flag.
- The C/C++ part of `--off` runs before the existing cargo `bail!` ("still names slicecache in lines that setup did not write"), so a foreign cargo line does not leave `env.sh` in place.

### Output text (PENDING OWNER: wording)
- The texts keep the existing voice of `setup.rs`: results on stdout, `warning: ...` lines on stderr. Exact texts (the planner may only fix grammar):
- On, stdout, after the present `switch:` line: `  C/C++:    [ -f '<env>' ] && . '<env>'` then `            Run this line now, and add it to your shell profile. CMake then uses slicecache in new build folders.` then `            A build folder that exists keeps its old launcher: delete its CMakeCache.txt, or configure it with -DCMAKE_C_COMPILER_LAUNCHER=<sccache> -DCMAKE_CXX_COMPILER_LAUNCHER=<sccache>`. This reconfigure note is always printed, not only with a conflict.
- Off, stdout: `slicecache is off for cargo (<cargo file>) and for C/C++ (<env> is removed).` then `Shells that are open keep the launcher variables. In them, run: unset CMAKE_C_COMPILER_LAUNCHER CMAKE_CXX_COMPILER_LAUNCHER` then `A build folder that was configured with the launcher keeps it, and still uses the cache, until you configure it again.` then the present `The programs are still in <folder>.` line.
- Conflict warnings, stderr, one line each (the predicate is below): `warning: the variable {NAME} is {value}, and not the sccache of slicecache; the value that is set last wins` / `warning: the variable {NAME} names {tool}, a compiler cache too; with the launcher, each compile goes through two caches; set {NAME} to the compiler only` / `warning: {cc} in PATH is {tool} ({path}); with the launcher, each compile goes through two caches; remove {folder} from PATH` / `warning: the variables {NAMES} of ccache are set; if ccache also wraps your compiler, each compile goes through two caches`. When there is one or more conflict warnings, one last line follows: `warning: a build folder that exists keeps the launcher of its first configure; configure it again after you fix this`.
  - **Amended 2026-12-23 (quick task 20261223-audit-fixes, audit gaps 1 and 2):** `CCACHE_BASEDIR` and `CCACHE_NOHASHDIR` are not in the ccache-variables warning (docs/cpp.md asks for `base_dir`). When the env file has the ccache group and `CCACHE_NOHASHDIR` is set, one more warning (before the conflicts, with no reconfigure line): `warning: the variable CCACHE_NOHASHDIR is set; a ccache hit from another folder can then hold the paths of that folder; unset it, and add -ffile-prefix-map=<project folder>=. to the compile flags`.

### Decided autonomously
- [Env file] Q: "Whole file or marked lines?" → Selected: "Setup owns the whole file; line 1 is the marker `# Written by slicecache setup. slicecache setup --off removes this file.`; a plain setup rewrites the launcher lines and keeps other lines that setup wrote (Phase 9 adds its ccache lines to the same file, each group under its own marker comment); setup refuses, before any change, to overwrite or delete an `env.sh` whose first line is not the marker" — internal file format, changed in one module with its tests.
- [Env file] Q: "Which variables?" → Selected: "Only `CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER`; CUDA, OBJC and OBJCXX are deferred" — adding a variable later is one more line in the file.
- [Env file] Q: "Absolute path or program name in the file?" → Selected: "The absolute path of the installed `sccache`, single-quoted with `'` escaped, as research Conflict 13 says; copying a CMake cache to another machine is a documented limit (Phase 10)" — one function makes the text.
- [Env file] Q: "Shells?" → Selected: "POSIX sh only (sh, bash, zsh); fish and csh are deferred" — an `env.fish` can be added next to it later.
- [Env file] Q: "Write the file with which helper?" → Selected: "The existing `write()` of `setup.rs` (one-step rename, mode 0o644), after all refusal checks, like the cargo file" — reuse of present code.
- [Setup flow] Q: "Is C/C++ on with plain `setup`, or behind a flag?" → Selected: "Plain `setup` writes `env.sh` (CSET-01 text); `--share` and `--join` also write it" — a file that nobody sources changes nothing.
- [Setup flow] Q: "Check the CMake version?" → Selected: "No check in setup; the docs (Phase 10) give CMake 3.17 as the minimum" — a check can be added later; CMake 3.17 is from 2020.
- [Setup flow] Q: "Stale help texts?" → Selected: "Update the `--off` help (`Switch the cache off for cargo`), the module doc comment of `setup.rs`, the `after_help` of `lib.rs` if needed, and the header comment of `install.sh` to name C/C++ too" — text only.
- [Conflicts] Q: "Launcher variables?" → Selected: "Warn when `CMAKE_C_COMPILER_LAUNCHER` or `CMAKE_CXX_COMPILER_LAUNCHER` is set and is not equal to the path of our `sccache`; equal is no conflict, so a second setup run in a shell that sourced `env.sh` stays quiet" — warnings only, no state.
- [Conflicts] Q: "CC and CXX?" → Selected: "A plain compiler (`CC=clang`, `CC=/usr/bin/gcc-14`) is no conflict. Warn when the first word of `CC` or `CXX`, or the file it links to, has the file name `ccache`, `sccache`, `distcc`, `icecc` or `buildcache` (our own `sccache` included, because the launcher then runs twice)" — warnings only.
- [Conflicts] Q: "ccache masquerade folder on PATH?" → Selected: "Yes: when `cc`, `c++`, `gcc`, `g++`, `clang` or `clang++` found first on `PATH` resolves (after links) to one of the tool names above, warn and name the folder (for example `/usr/lib/ccache`)" — warnings only.
- [Conflicts] Q: "Which CCACHE_ variables?" → Selected: "Every set variable whose name starts with `CCACHE_`, minus a list of the names that slicecache itself writes (empty in Phase 7; Phase 9 fills it), in one warning line" — the exclusion list is one constant.
- [Conflicts] Q: "Other SCCACHE_ variables?" → Selected: "Not in Phase 7. `sccache_main` already forces `SCCACHE_SERVER_UDS`, and user values of other `SCCACHE_*` names win on purpose" — a later warning is additive.
- [Conflicts] Q: "What does setup see?" → Selected: "Only the environment of the shell that runs setup (and of `install.sh`); a variable set in another shell profile or an IDE is not seen; the docs say this (Phase 10)" — documented limit, no code.
- [Code] Q: "Where does the code live?" → Selected: "A new module `crates/slicecache/src/setup/launcher.rs` (or `setup_launcher.rs`) with pure functions: `env_text(sccache_path, old_text) -> Result<String>`, `conflicts(vars, which, ours) -> Vec<Conflict>`, where `vars` is a snapshot of the environment and `which` resolves a program on PATH, both injected (no `std::env` read inside); `run()` in `setup.rs` calls them" — DI rule of the project, unit-testable, and local.
- [Tests] Q: "How is CSET-01 criterion 1 checked?" → Selected: "An integration test in `crates/slicecache/tests/setup.rs` with the sandboxed home and the HARN-01/HARN-02 isolation of Phase 6 (own store, `SLICECACHE_CONFIG`, socket, `SCCACHE_DIR`, the linked `sccache`, no port 4226, teardown stops the server): run setup, source the printed line with `sh -c`, then CMake configure with the Unix Makefiles generator (present on the macOS and Ubuntu runners; Ninja is optional), build, wipe the build folder, configure and build again from a state with no server running, and `sccache --show-stats` shows hits. Then `setup --off`: `env.sh` is gone, `bin/sccache` stays, and the old build tree still builds" — test code only.
- [Tests] Q: "No cmake on the machine?" → Selected: "The CMake test skips with a printed note when `cmake` is absent and the `CI` variable is not set; with `CI` set it fails" — test policy, local.
- [Tests] Q: "Unit tests?" → Selected: "Pure tests for `env_text` (new, idempotent, keeps other setup lines, refuses a foreign file, quotes a path with a space and a `'`) and for `conflicts` (each rule, equal launcher is quiet, plain `CC` is quiet, masquerade link)" — test code only.

### Claude's Discretion
- Names of the module, functions and the `Conflict` type; the order of warning lines; how `which` is implemented (a small PATH walk, no new dependency).

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `crates/slicecache/src/setup.rs`: `run()` (refusals before the first change, then `install()`, then writes, then `stop_server()`), `write()` (one-step rename, keeps a link, mode cap), `read()` (absent file is empty), `MARK` and `with_our_lines`/`without_our_lines` (the marked-line model and its pure tests).
- `crates/slicecache/src/config.rs`: `programs_folder()` (`$HOME/.local/share/slicecache/bin`), `cargo_overrides()` (the model for conflict warnings on stderr).
- `crates/slicecache/src/sccache_main.rs`: forces `SCCACHE_SERVER_UDS`, switches on `SCCACHE_IGNORE_SERVER_IO_ERROR` (compile with no server), so a cached launcher path after `--off` still builds.
- `crates/slicecache/tests/setup.rs`: a sandboxed `HOME` harness and three tests (on and off, share and join, a refusal changes nothing).

### Established Patterns
- Setup checks all that can be refused before the first change; a refusal changes nothing (test `a_refusal_changes_nothing`).
- Settings of the user are never overwritten; setup refuses and says what to remove.
- `--off` keeps the programs and the cache; it stops the server.
- Output: short result lines on stdout; `warning: ...` lines on stderr; ASD-STE100 style.

### Integration Points
- `setup::run()`: the on path and the `--off` path; `SetupArgs` help text.
- `install.sh` runs `slicecache setup "$@"` from a temp folder, so the printed path must be the installed one.
- Phase 9 adds `setup --ccache` and its variables to the same env file and the exclusion list of the `CCACHE_*` check.

</code_context>

<specifics>
## Specific Ideas

- The guarded source line, so a profile line stays harmless after `--off`.
- The reconfigure note in every on output, with the two `-D` flags that also serve IDE users.
- Research references: `.planning/research/SUMMARY.md` (Phase A2), `STACK.md` section 2, `ARCHITECTURE.md` (Anti-Pattern 5, Path A switch table), `PITFALLS.md` (CMake section, Pitfall 14).

</specifics>

<deferred>
## Deferred Ideas

- `setup --profile`: append one marked source line to the shell profile, removed by `--off` (pending the owner answer above).
- `env.fish` and other shells.
- `CMAKE_CUDA_COMPILER_LAUNCHER` (CUDA-01), `CMAKE_OBJC_COMPILER_LAUNCHER`, `CMAKE_OBJCXX_COMPILER_LAUNCHER`.
- `SCCACHE_CACHE_MULTIARCH` on macOS for universal builds (needs a correctness check).
- A masquerade folder (`cc`, `c++` links to `sccache`) and `CC="sccache cc"` for plain Make and Autotools.
- A CMake version check in setup.
- `launchctl setenv` or CMake presets for GUI IDEs on macOS (Phase 10 documents the limit).
- A true pass-through mode of `sccache` after `--off` (today an old build tree keeps using the cache).
- Warnings for other `SCCACHE_*` variables of the user.

</deferred>

## First user: clang2rust (owner priority 2026-12-21)

The owner's clang2rust project (~/projects/clang2rust, read-only for us) needs this sccache C/C++ path as soon as possible; the sccache path has priority over the ccache helper (Phase 9 moves after Phases 8 and 10's sccache part). Facts: `cpp/CMakeLists.txt` lines 13-17 set ccache as the launcher only when `CMAKE_CXX_COMPILER_LAUNCHER` is not set, so an environment launcher from setup wins at the first configure; it builds 358 `.cpp` files against LLVM/Clang headers (~48 min cold); its worktrees share the cache today through ccache `base_dir` = project root, so worktree hits (D-09) are required, not optional. Release 0.4.0 follows directly after Phases 6 and 7 merge.
