# Phase 6: C/C++ Through the Linked sccache - Context

**Gathered:** 2026-12-21 (smart discuss, autonomous: no owner in the loop)
**Status:** Ready for planning (owner decisions recorded)

<domain>
## Phase Boundary

A C or C++ compile through the linked sccache (`sccache cc ...`, clang or gcc) is stored in slicecache, and a second compile of the same input is a hit. A second clone in another folder gets its compiles from the cache, with an in-tree build folder and with an out-of-tree build folder. Objects, `__FILE__` text and debug info hold paths relative to the project root and no path of the first clone, also when the root has two spellings (`/tmp` and `/private/tmp`). After a hit from another folder, `ninja -n` and `make -q` report no work. Each test uses its own store, `SLICECACHE_CONFIG`, socket and `SCCACHE_DIR`, and teardown stops what the test started (HARN-01, HARN-02, CPP-01 to CPP-05).

Not in this phase: setup of the CMake launcher (Phase 7), measurement on abseil-cpp (Phase 8), the ccache helper protocol (Phase 9; only its test isolation and teardown helpers are built here), fault matrix and docs (Phase 10), CUDA (deferred), direct mode (CPP-06), MSVC and Windows (CPP-07).

</domain>

<decisions>
## Implementation Decisions

### Owner decisions that bind this phase (made 2026-12-21, not re-asked)
- Debug paths are relative and shared: for each C/C++ compile, slicecache adds `-ffile-prefix-map=<root>=.` for both spellings of the root and uses the same root as the basedir (same rule as D-10). This replaces the research advice "do not inject by default" in `.planning/research/SUMMARY.md` (line 32 "Not used", Conflicts 5 and 6, FEATURES option (b)). Read those parts of the research as superseded.
- A worktree or another folder counts as another machine (D-09). The Rust behavior of D-09 and D-10 does not change.
- No HTTP and no change to sccache compression. DI through traits, no globals.
- CUDA is deferred (CUDA-01): `.cu` compiles get no new rule in this phase.

### Where the logic lives (root detection and flag injection)
- The fork needs one small change whichever route is used: `cmdline::try_parse` reads `env::args_os()` itself, so the slicecache crate can set variables before `sccache::main_with_storage` but cannot add a compiler flag. The D-10 call in `third_party/sccache/src/commands.rs` (`Command::Compile`, `proc_macro_remap::arguments`) is the one place where the client changes `cmdline` and sees `env_vars` and `cwd`.
- The fork gets a generic hook, not C/C++ policy: a trait (working name `CompileHook`, in a new file beside `proc_macro_remap.rs`) with one method that receives `exe`, `&mut cmdline`, `&mut env_vars` and `cwd`, and a new entry point (working name `main_with_hooks(storage, hook)`; `main_with_storage` stays and passes a hook that does nothing). It is called in `Command::Compile` next to the D-10 call. The policy (root detection, basedirs, prefix maps) lives in the slicecache crate as pure functions with an injected file-system probe trait (`exists`, `canonicalize`), unit-tested without a compiler.
- One more small fork change in `c.rs` is needed for path text that the map does not cover (see Flag injection).
- No merge of upstream sccache v0.22.0 in Phase 6. `SCCACHE_BASEDIRS_GIT_ROOT` finds the root on the server after argument parsing, and the prefix map must name exactly the basedir folder (FEATURES case 2: a parent folder as basedir gave 2 misses), so the map would also have to be added on the server in `c.rs`. The client hook is smaller and keeps the fork diff out of `compiler.rs` and `rust.rs`. The merge stays possible later (see Deferred).

### Project root rule (CPP-02)
- The root is found from the path of the source file of the compile, not only from the cwd. The source path is joined to the cwd as written (logical spelling), not resolved first.
- Order: (1) the override variable (`SLICECACHE_PROJECT_ROOT`, an absolute folder; owner decision 2026-12-21) when the source file is inside it; (2) else the nearest ancestor of the source file that has a `.git` entry; `.git` may be a folder or a file (worktree, submodule), so the test is "exists"; a submodule is its own root; (3) else the cwd, when the source file is inside the cwd (an in-tree build of a tree with no `.git`); (4) else no root.
- When the cwd is not inside the root (a build folder beside the clone), the cwd is also a basedir and also gets a map to `.`, so `DW_AT_comp_dir` holds no path of the first clone.
- The logical spelling comes from the source path as written on the compile line (joined to the logical cwd when relative), and the logical cwd is `PWD` when `PWD` names the same folder as `current_dir()` (same device and inode); else it is `current_dir()`. The real spelling is `canonicalize()`. Research step: check whether clang and gcc take `DW_AT_comp_dir` from `PWD` (MEM says gcc does); the maps cover both spellings either way.
- "No basedir" always means `SCCACHE_BASEDIRS` set to the empty value in the compile's `env_vars`, never removed: when the variable is absent, `compile_basedirs` falls back to the server's own configured basedirs (`settings.basedirs`, from the environment that started the server). An empty value gives an empty list (fork test `config.rs` line 2278).
- With no root (case 4), the compile is kept per folder: slicecache sets an empty basedir and adds no map, and puts the real cwd and the real folder of the source into `SCCACHE_C_CUSTOM_CACHE_BUSTER` (it is in the fork's `CACHED_ENV_VARS`), so another folder misses instead of getting an object with paths of the first clone. A value that the user set for that variable stays in front.

### Flag injection (CPP-03)
- Basedir and map always go together, or neither is set. A root basedir without a map, and the cwd basedir of today for a C/C++ compile, are the wrong-hit state (PITFALLS E3) and must not ship.
- For each root folder (and the cwd when it is outside the root), slicecache adds exactly two flags, logical spelling first, then the real path: `-ffile-prefix-map=<logical>=.` and `-ffile-prefix-map=<real>=.`. It adds both also when the two spellings are the same, so the flag count, and so the key, is the same for a clone under `/tmp` and a clone under `$HOME`. Both spellings also go into `SCCACHE_BASEDIRS` for that compile (the fork's `strip_basedirs_from_arg` then makes each flag the same bytes in each clone, and matches at the `=`).
- The rule applies only to a line that is a C-family compile: `-c` is present, there is one input with a C-family extension (`.c .cc .cp .cpp .cxx .c++ .C .m .mm .S .sx`), and no `--crate-name` (rustc). A line that is not such a compile (link, `-E`, response file `@...`, several inputs, `.cu`, unknown) gets no basedir (empty value) and no map: the cwd basedir that `share_between_folders()` sets today is replaced by the empty value for it.
- C compiles from Cargo build scripts (`cc-rs` under `RUSTC_WRAPPER`) also go through the hook, so they get this rule too; the root is then the nearest `.git` above the C source (for a crate in `~/.cargo/registry`, no `.git`, so case 3 or 4).
- Path text that the map does not cover: a path in a string literal from `-DDATA_DIR="<root>/data"`, or from a generated header such as `config.h`, stays absolute after the map. The basedir strips it from the key, so clone 2 would get an object with the path of clone 1. Rule (same idea as quick task 261221-fcy for Rust OUT_DIR): when the preprocessed text, after the compiler applied the map, still holds a basedir, the key is kept per folder (the basedirs are not stripped for that compile). This check runs on the server in `third_party/sccache/src/compiler/c.rs` beside `strip_basedirs` (not a merge-conflict file), so the fork change is the hook plus this one small check. Red test first: `-DDATA_DIR="<root>/data"` and a configured header with the root path, in two clones.
- The rule does nothing when the user set `SCCACHE_BASEDIRS` (also to an empty value), or when the line already has `-ffile-prefix-map`, `-fdebug-prefix-map`, `-fmacro-prefix-map` or `-fprofile-prefix-map` (same idea as D-10: a remap of the user stays as it is).
- Compiler floor: GCC 8 and Clang 10 (MEM; Apple clang of current Xcode has it). An older compiler fails on the unknown flag, and then slicecache is the cause of a build error, against the rule "no fault may stop a build". This is accepted for v1.1 as a known limit for the docs of Phase 10; the off switch below is the way out, and a version check is deferred.
- Dependency files are not changed by the map in a way that matters, because direct mode stays off and the `.d` file comes from the local preprocessor run (STACK E5, PITFALLS E1). CPP-05 tests this; if a compiler writes mapped paths into the `.d`, that test is the red signal.

### User-visible names (owner decision 2026-12-21)
- Owner decision 2026-12-21: the override variable is `SLICECACHE_PROJECT_ROOT=<absolute folder>`. The off switch for the C/C++ rule is "the user sets `SCCACHE_BASEDIRS`" (an empty value means no basedir and no map), with no new variable. — **Reversibility:** costly — once Phase 7 setup text and Phase 10 docs name the variable, a rename touches docs, setup output and user shells. Planning proceeds with this recommendation.

### Test harness (HARN-01, HARN-02)
- Reuse `tests/common/mod.rs` (`Sandbox`) and the `Project` pattern of `tests/sccache.rs` (Drop runs `sccache --stop-server`, then waits for `store/daemon.lock`). New test file `crates/slicecache/tests/cpp.rs`; shared C/C++ and ccache helpers go into `tests/common`.
- Each child process starts from `env_clear()` and gets only: `PATH`, `HOME` and `XDG_*` in the sandbox, `SLICECACHE_STORE` and `SLICECACHE_CONFIG` (an own file in the sandbox), `SCCACHE_DIR` and `SCCACHE_CONF` (sandbox paths), `TMPDIR` in the sandbox, and for ccache `CCACHE_DIR` and `CCACHE_CONFIGPATH` (sandbox paths). The binary is `env!("CARGO_BIN_EXE_sccache")`. The server socket comes from the store path (`/tmp/slicecache-<uid>/<hash>.sock`), so each test store has its own server.
- Proof of isolation: one test sets `SCCACHE_SERVER_PORT=4226` and `SCCACHE_SERVER_UDS` to another path in the child, and checks that `sccache --show-stats` still names the sandbox store (the linked program always replaces the address). Each C/C++ test checks that the stats name `slicecache: <sandbox store>`.
- Teardown (HARN-02): the Drop guard runs `sccache --stop-server` with the same environment, and `ccache --stop-storage-helpers` when the test used ccache (first used in Phase 9). A test checks that after the guard is dropped nobody listens on the socket.
- No CMake in Phase 6: hand-written `build.ninja` and `Makefile` (with `-MD -MF`) cover the in-tree and out-of-tree layouts and success criterion 5. A real CMake configure comes with setup in Phase 7.
- Tools: `cc` and `make` are required. When `ninja` (or later `ccache`) is not on `PATH`, the test prints a skip line and passes, unless the CI job sets a "require tools" variable, then it fails. CI installs ninja.
- Path checks use an in-test byte search (like `holds()` in `tests/sccache.rs`) for both spellings of the first clone's root, not the `strings` program.
- Two spellings: the test makes a symlink to a sandbox folder inside the sandbox and builds clone 1 through the link path, so Linux CI also covers the case and nothing is written outside the sandbox. A second clone uses a plain path (one spelling), which checks that the flag count gives the same key.
- `PWD`: because of `env_clear()`, one test sets `PWD` to the link spelling of the cwd, as a shell does, and checks that the objects hold neither spelling of clone 1.

### Regression gates
- `tests/sccache.rs` (Rust, D-09 and D-10) passes unchanged.
- Direct mode stays off with the slicecache storage: a test sets `SCCACHE_DIRECT=true` and checks that a hit still runs the preprocessor (no direct hits in the stats) and that `ninja -n` is clean.

### Decided autonomously
- [Where the logic lives] Q: "Root detection in the slicecache client, or merge upstream v0.22.0 for SCCACHE_BASEDIRS_GIT_ROOT?" → Selected: "Client-side policy in the slicecache crate, reached through a generic hook in the fork; no v0.22.0 merge in Phase 6" — the hook is internal to the fork and its one user; a later merge can replace the root finder without a change to keys of other tools.
- [Where the logic lives] Q: "Put the C/C++ rule in the fork (like proc_macro_remap) or behind a hook?" → Selected: "A generic hook trait in a new fork file, policy in slicecache" — the fork API has one consumer, so moving code either way is local.
- [Root rule] Q: "Which markers find the root?" → Selected: "Override, then nearest `.git` (folder or file) above the source, then the cwd if it holds the source; no CMakeLists.txt or compile_commands.json markers" — a marker change only changes keys, which costs misses, not wrong objects.
- [Root rule] Q: "What when no root is found?" → Selected: "No basedir, no map, and the folders go into SCCACHE_C_CUSTOM_CACHE_BUSTER so the key is per folder" — only changes keys.
- [Root rule] Q: "Build folder outside the clone?" → Selected: "The cwd is also a basedir with its own map to `.`" — only changes keys and debug text of new objects.
- [Injection] Q: "One flag when both spellings are equal, or always two?" → Selected: "Always two, logical first" — only changes keys.
- [Injection] Q: "Which lines get the rule?" → Selected: "Only `-c` lines with one C-family input and no `--crate-name`; other non-rustc lines get no basedir" — a heuristic in one pure function, changed in one place.
- [Injection] Q: "Old compilers without -ffile-prefix-map?" → Selected: "Floor GCC 8 and Clang 10, documented; the off switch is the way out" — a version check can be added later in the hook.
- [Injection] Q: "A basedir still in the preprocessed text after the map (-D path, config.h)?" → Selected: "Keep the key per folder for that compile (check in c.rs)" — only changes keys, like the Rust OUT_DIR rule of 261221-fcy.
- [Injection] Q: "Where does the logical spelling come from?" → Selected: "The source path as written, and PWD when it names the same folder as the cwd" — one pure function.
- [Test harness] Q: "CMake in the Phase 6 tests?" → Selected: "No; hand-written build.ninja and Makefile" — tests only, no product effect.
- [Test harness] Q: "Missing ninja or ccache: skip or fail?" → Selected: "Skip locally with a printed line, fail in CI by a require-tools variable" — test code only.
- [Test harness] Q: "How to prove no test reaches port 4226?" → Selected: "env_clear plus a test that sets SCCACHE_SERVER_PORT=4226 and checks the stats name the sandbox store" — test code only.
- [Regression] Q: "Direct mode?" → Selected: "Stays off; a test with SCCACHE_DIRECT=true guards it" — test code only.

### Claude's Discretion
- Names of the hook trait, the entry point, the new fork file and the slicecache module (working names above).
- The exact extension list and the `-x <language>` case, as long as a unit test covers each accepted form.
- The name of the CI "require tools" variable.

</decisions>

<canonical_refs>
## Canonical References

### Requirements and decisions
- `.planning/ROADMAP.md` (Phase 6 section) — goal, success criteria 1 to 5, notes
- `.planning/REQUIREMENTS.md` — HARN-01, HARN-02, CPP-01 to CPP-05
- `.planning/STATE.md` — owner decisions of 2026-12-21, D-09, D-10, Phase 6 blocker text
- `.planning/PROJECT.md` — Key Decisions table (D-09, D-10)

### Research (read with the owner decision above; the "do not inject" advice is superseded)
- `.planning/research/SUMMARY.md` — Conflicts 3, 4, 7, 8; Phase A1 and Phase 0 text
- `.planning/research/PITFALLS.md` — E1 to E4 (layouts, `__FILE__`, both spellings), Pitfall 2 (depfiles and direct mode), Pitfall 3 (symlinked roots), Pitfall 5 (test isolation)
- `.planning/research/FEATURES.md` — cases 1 and 2 (map must name the exact basedir folder), table at line 17
- `.planning/research/STACK.md` — E5, E6, v0.22.0 notes (`c4d9248c`)

### Code
- `crates/slicecache/src/sccache_main.rs` — `sccache_main`, `share_between_folders` (sets the cwd basedir today)
- `third_party/sccache/src/commands.rs` around line 1040 — `Command::Compile`, D-10 call site
- `third_party/sccache/src/compiler/proc_macro_remap.rs` — model for a client-side argument rule
- `third_party/sccache/src/cmdline.rs` `try_parse` — reads `env::args_os()` itself
- `third_party/sccache/src/config.rs` `compile_basedirs`; `src/util.rs` `strip_basedirs_from_arg`; `src/compiler/c.rs` `hash_arguments`
- `crates/slicecache/tests/common/mod.rs`, `crates/slicecache/tests/sccache.rs` — harness model

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `Sandbox` in `tests/common/mod.rs`: sandbox folder, `HOME` and `XDG_*`, own store and client.
- `Project` in `tests/sccache.rs`: `env_clear` command builder, Drop that stops the server and waits for the store lock, `holds()` byte search, `real()` path helper, stats parsing.
- `proc_macro_remap::arguments`: shape of a pure argument rule with unit tests.
- `compile_basedirs`: the server reads `SCCACHE_BASEDIRS` from each compile's environment, so the client can set it per compile.

### Established Patterns
- The linked `sccache` always sets `SCCACHE_SERVER_UDS` to a socket derived from the store, so it never talks to a stock sccache.
- "Values that the user set win" (D-09): user-set `SCCACHE_BASEDIRS` and `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS` are kept.
- Fork changes are small new files beside the upstream code, called from one place.

### Integration Points
- `sccache_main()` builds the hook (with the knowledge whether the user set `SCCACHE_BASEDIRS`) and passes it to the new fork entry point.
- `Command::Compile` in the fork calls the hook after the D-10 call and before it connects to the server.

</code_context>

<specifics>
## Specific Ideas

- Red test for path text the map does not cover: `-DDATA_DIR="<root>/data"` and a configured header that holds the root; clone 2 must not get an object with the path of clone 1 (a per-folder miss is right).
- First red tests, before the fix: (1) out-of-tree, a source with `__FILE__`, today's cwd basedir gives a miss in clone 2; (2) in-tree, today's cwd basedir gives a hit whose object names clone 1. After the fix both are a hit with `./src/...` and no path of clone 1.
- Check both root spellings of clone 1 in every object of clone 2, and `DW_AT_comp_dir` (byte search for the paths is enough).

</specifics>

<deferred>
## Deferred Ideas

- Merge upstream sccache v0.22.0 (`SCCACHE_BASEDIRS_GIT_ROOT`, `1287db4b` basedirs for depfiles, `-iwithsysroot`): later, as its own fork task; dry merge conflicts in `src/compiler/compiler.rs` and `src/compiler/rust.rs`.
- A compiler-version check before the flag is added (for GCC older than 8 and Clang older than 10).
- Direct mode on slicecache storage (CPP-06), with a `.d` rewrite.
- PCH across folders and GCC `.gch`: untested; Phase 8 may show it.
- CUDA (`.cu`) path rule: with CUDA-01.

</deferred>

---

*Phase: 06-c-c-through-the-linked-sccache*
*Context gathered: 2026-12-21*

## First user: clang2rust (owner priority 2026-12-21)

The owner's clang2rust project (~/projects/clang2rust, read-only for us) needs this sccache C/C++ path as soon as possible; the sccache path has priority over the ccache helper (Phase 9 moves after Phases 8 and 10's sccache part). Facts: `cpp/CMakeLists.txt` lines 13-17 set ccache as the launcher only when `CMAKE_CXX_COMPILER_LAUNCHER` is not set, so an environment launcher from setup wins at the first configure; it builds 358 `.cpp` files against LLVM/Clang headers (~48 min cold); its worktrees share the cache today through ccache `base_dir` = project root, so worktree hits (D-09) are required, not optional. Release 0.4.0 follows directly after Phases 6 and 7 merge.
