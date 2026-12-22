# Phase 6: C/C++ Through the Linked sccache - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-21
**Phase:** 06-c-c-through-the-linked-sccache
**Areas discussed:** Where the logic lives, Project root rule, Flag injection, User-visible names, Test harness, Regression gates
**Mode:** smart discuss, autonomous (no owner in the loop). Hard-to-reverse questions are returned to the owner with a recommendation (PENDING OWNER).

---

## Where the logic lives

| Option | Description | Selected |
|--------|-------------|----------|
| Generic hook in the fork, policy in slicecache | One trait and one entry point in a new fork file; root rule and flags as pure functions in the slicecache crate | ✓ |
| C/C++ rule inside the fork | Like `proc_macro_remap.rs`; policy in the fork | |
| Merge upstream v0.22.0 and use `SCCACHE_BASEDIRS_GIT_ROOT` | Root found on the server from the source path; map must then also be added on the server in `c.rs`; merge conflicts in `compiler.rs` and `rust.rs` | |
| Set only variables from `sccache_main` | Not possible: `try_parse` reads `env::args_os()`, so a flag cannot be added from outside | |

**User's choice:** decided autonomously (reversible).
**Notes:** Any route needs a fork change. The hook keeps the fork diff small and away from the two conflict files.

---

## Project root rule

| Option | Description | Selected |
|--------|-------------|----------|
| Override, then `.git` above the source, then the cwd if it holds the source | `.git` may be a file; submodule is its own root | ✓ |
| `.git` above the cwd only | Fails for build folders beside the clone | |
| Also `CMakeLists.txt` or `compile_commands.json` markers | A nested CMakeLists.txt gives the wrong root | |

No-root case:

| Option | Description | Selected |
|--------|-------------|----------|
| No basedir, no map, folders in `SCCACHE_C_CUSTOM_CACHE_BUSTER` | Per-folder key: a miss in another folder, never an object with its paths | ✓ |
| cwd basedir as today | Wrong hit for in-tree `__FILE__` (PITFALLS E3) | |
| No basedir and nothing else | Sources without paths in their text still share, and `-g` objects carry paths of the first clone | |

**User's choice:** decided autonomously (reversible: only keys change).

---

## Flag injection

| Option | Description | Selected |
|--------|-------------|----------|
| Always two flags per root folder, logical then real | Same flag count, so same key, under `/tmp` and under `$HOME` | ✓ |
| De-duplicate the spellings | One flag in `$HOME`, two in `/tmp`: keys differ between the clones | |

| Option | Description | Selected |
|--------|-------------|----------|
| Only `-c` lines with one C-family input, no `--crate-name` | Other non-rustc lines get no basedir | ✓ |
| All non-rustc lines | Would add flags to link and `-E` lines | |

| Option | Description | Selected |
|--------|-------------|----------|
| Floor GCC 8 / Clang 10, documented, off switch | Simple | ✓ |
| Version check before the flag | Needs the compiler identity in the client | |

| Option | Description | Selected |
|--------|-------------|----------|
| Keep the key per folder when a basedir is still in the preprocessed text after the map | Covers `-D` paths and generated headers; check in `c.rs`; same idea as Rust quick task 261221-fcy | ✓ |
| Accept the shared key | Clone 2 gets an object with a path of clone 1 | |

| Option | Description | Selected |
|--------|-------------|----------|
| "No basedir" = `SCCACHE_BASEDIRS` set to empty in the compile env | An absent variable falls back to the server's configured basedirs | ✓ |
| Remove the variable | Server fallback could apply a cwd basedir | |

| Option | Description | Selected |
|--------|-------------|----------|
| Logical spelling from the source path as written and from `PWD` when it names the cwd | Covers shells under `/tmp` | ✓ |
| `current_dir()` only | Real path only; the logical spelling is lost | |

**User's choice:** decided autonomously (reversible).
**Notes:** The owner decision of 2026-12-21 (inject the map, root as basedir) replaces the research advice "do not inject by default". The compiler floor makes slicecache the cause of a build error on GCC older than 8 or Clang older than 10; accepted as a documented limit.

---

## User-visible names

| Option | Description | Selected |
|--------|-------------|----------|
| `SLICECACHE_PROJECT_ROOT`; user-set `SCCACHE_BASEDIRS` (also empty) turns the rule off | One new name, the off switch uses an existing sccache name | ✓ (recommended, PENDING OWNER) |
| `SLICECACHE_PROJECT_ROOT` | Longer, clearer | |
| Also a separate `SLICECACHE_PREFIX_MAP=off` | Explicit off switch, one more name | |

**User's choice:** PENDING OWNER; planning proceeds with the recommendation.

---

## Test harness

| Option | Description | Selected |
|--------|-------------|----------|
| Hand-written `build.ninja` and `Makefile` | Cover both layouts and criterion 5 without CMake | ✓ |
| Real CMake configure in Phase 6 | Comes with setup in Phase 7 | |

| Option | Description | Selected |
|--------|-------------|----------|
| Skip with a printed line locally, fail in CI by a variable | Developer machines without ninja still run the suite | ✓ |
| Always fail when a tool is missing | | |
| Always skip | CI could pass with no test run | |

| Option | Description | Selected |
|--------|-------------|----------|
| `env_clear` plus a test that sets port 4226 and checks the stats name the sandbox store | Proves the linked program replaces the address | ✓ |
| Probe port 4226 before and after | Fails when the user's own sccache runs legitimately | |

**User's choice:** decided autonomously (test code only).

---

## Regression gates

| Option | Description | Selected |
|--------|-------------|----------|
| `tests/sccache.rs` unchanged and a direct-mode-off test | Rust D-09 and D-10 stay as they are | ✓ |

**User's choice:** decided autonomously.

---

## Decided autonomously

[auto] [Where the logic lives] — Q: "Root detection in the slicecache client, or merge upstream v0.22.0?" → Selected: "Client-side policy through a generic fork hook; no merge in Phase 6" (reversible technical — decided autonomously: the hook has one consumer, and a later merge can replace the root finder)
[auto] [Where the logic lives] — Q: "C/C++ rule in the fork or behind a hook?" → Selected: "Generic hook trait in a new fork file, policy in slicecache" (reversible technical — decided autonomously: internal API with one user)
[auto] [Project root rule] — Q: "Which markers find the root?" → Selected: "Override, nearest `.git` (folder or file) above the source, then the cwd if it holds the source" (reversible technical — decided autonomously: only keys change)
[auto] [Project root rule] — Q: "No root found?" → Selected: "No basedir, no map, per-folder key via SCCACHE_C_CUSTOM_CACHE_BUSTER" (reversible technical — decided autonomously: only keys change)
[auto] [Project root rule] — Q: "Build folder outside the clone?" → Selected: "cwd also a basedir with a map to `.`" (reversible technical — decided autonomously: only keys and new objects change)
[auto] [Flag injection] — Q: "One or two flags when spellings are equal?" → Selected: "Always two, logical first" (reversible technical — decided autonomously: only keys change)
[auto] [Flag injection] — Q: "Which lines get the rule?" → Selected: "Only `-c` lines with one C-family input and no `--crate-name`" (reversible technical — decided autonomously: one pure function)
[auto] [Flag injection] — Q: "Old compilers?" → Selected: "Floor GCC 8 / Clang 10, documented, off switch" (reversible technical — decided autonomously: a version check can be added in the hook)
[auto] [Flag injection] — Q: "A basedir still in the preprocessed text after the map?" → Selected: "Key per folder for that compile, check in c.rs" (reversible technical — decided autonomously: only keys change)
[auto] [Flag injection] — Q: "Where does the logical spelling come from?" → Selected: "Source path as written, and PWD when it names the cwd" (reversible technical — decided autonomously: one pure function)
[auto] [Test harness] — Q: "How to test two spellings on Linux CI?" → Selected: "A symlink inside the sandbox, and one test that sets PWD" (reversible technical — decided autonomously: test code only)
[auto] [Test harness] — Q: "CMake in Phase 6 tests?" → Selected: "No, hand-written build files" (reversible technical — decided autonomously: test code only)
[auto] [Test harness] — Q: "Missing ninja or ccache?" → Selected: "Skip locally, fail in CI" (reversible technical — decided autonomously: test code only)
[auto] [Test harness] — Q: "Proof that no test reaches port 4226?" → Selected: "env_clear plus a port-4226 test that checks the stats name the sandbox store" (reversible technical — decided autonomously: test code only)
[auto] [Regression gates] — Q: "Direct mode?" → Selected: "Stays off, guarded by a SCCACHE_DIRECT=true test" (reversible technical — decided autonomously: test code only)

## Claude's Discretion

- Names of the hook trait, entry point, fork file and slicecache module.
- Exact extension list and the `-x <language>` case.
- Name of the CI require-tools variable.

## Deferred Ideas

- Merge of upstream sccache v0.22.0.
- Compiler-version check before the flag.
- Direct mode on slicecache storage (CPP-06).
- PCH across folders, GCC `.gch`.
- CUDA path rule (CUDA-01).

---

*Phase: 06-c-c-through-the-linked-sccache*
*Discussion log generated: 2026-12-21*
