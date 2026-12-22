# Phase 7: C/C++ Launcher Setup - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-21
**Phase:** 07-c-c-launcher-setup
**Areas discussed:** Env file location and delivery, What --off removes, Output text, Conflicts, Code and tests
**Mode:** autonomous smart discuss (no user prompt was possible). Hard-to-reverse and product questions carry a recommendation marked PENDING OWNER in CONTEXT.md and go to the orchestrator as open questions.

Owner decisions already made and not asked again: debug paths relative and shared (`-ffile-prefix-map=<root>=.` for both root spellings, basedir = project root, as D-10); CUDA deferred; v1.1 covers both paths; a worktree counts as another machine (D-09); no HTTP and no sccache compression changes; DI/IoC traits, no globals.

---

## Env file location and delivery

| Option | Description | Selected |
|--------|-------------|----------|
| `~/.local/share/slicecache/env.sh` | Next to `bin/`, same `HOME` rule as `programs_folder()`; sandboxed tests keep working | ✓ (PENDING OWNER) |
| `$XDG_CONFIG_HOME/slicecache/env.sh` | Next to `config.toml`; follows `XDG_CONFIG_HOME` | |
| `~/.local/share/slicecache/env` | No extension, as rustup `~/.cargo/env` | |

| Option | Description | Selected |
|--------|-------------|----------|
| Print the line only | CSET-01 text; no edit of a user file; one more step for persistence | ✓ (PENDING OWNER) |
| `--profile` opt-in flag | Appends one marked line; `--off` removes it | |
| Edit the profile by default | One command really does all, as rustup; touches a user file each run | |

| Option | Description | Selected |
|--------|-------------|----------|
| Guarded line `[ -f F ] && . F` | Harmless after `--off` deletes the file | ✓ |
| Plain `. F` | Error at each shell start after `--off` | |
| Keep an empty file on `--off` | No error, but "removes what setup wrote" is not literal | |

**Notes:** the path becomes a contract when users paste it into profiles, so it is rated costly.

---

## What --off removes

| Option | Description | Selected |
|--------|-------------|----------|
| Delete `env.sh`, keep programs and store, stop the server | Old build trees still build and still use the cache | ✓ |
| Delete `env.sh` and `bin/sccache` | Old build trees fail (CMake cache holds the path) | |
| Per-language off flags | More flags, no requirement asks for them | |

**Notes:** the C/C++ part runs before the cargo `bail!`. `--off` cannot unset variables in open shells; the off text says so and prints the `unset` line.

---

## Output text

| Option | Description | Selected |
|--------|-------------|----------|
| Reconfigure note in every on output | Meets criterion 3 also with no conflict; gives the `-D` flags | ✓ |
| Reconfigure note only with a conflict | Shorter output; users with old trees miss it | |

**Notes:** exact texts are in CONTEXT.md, marked PENDING OWNER (output text is a product question by the method's rules).

---

## Conflicts

| Option | Description | Selected |
|--------|-------------|----------|
| Launcher variable differs from our path | Equal is quiet | ✓ |
| `CC`/`CXX` first word is a compiler cache | Plain compiler is quiet | ✓ |
| Masquerade folder on PATH | `cc` and friends resolve to ccache and others | ✓ |
| Every `CCACHE_*` set, minus our own names | Requirement text; Phase 9 fills the exclusion list | ✓ |
| Any `CC`/`CXX` set | Too many false warnings | |
| Other `SCCACHE_*` variables | Deferred | |

---

## Claude's Discretion

- Names of the module, functions and the conflict type; the order of warning lines; the PATH walk for `which`.

## Decided autonomously

[auto] [Env file] — Q: "Whole file or marked lines?" → Selected: "Setup owns the whole file, marker on line 1, plain setup rewrites the launcher lines and keeps other setup lines, a foreign file is refused" (reversible technical — decided autonomously: internal format in one module)
[auto] [Env file] — Q: "Which variables?" → Selected: "C and CXX launcher only" (reversible technical — decided autonomously: one more line later)
[auto] [Env file] — Q: "Absolute path or program name?" → Selected: "Absolute installed path, single-quoted" (reversible technical — decided autonomously: one function)
[auto] [Env file] — Q: "Shells?" → Selected: "POSIX sh only; fish deferred" (reversible technical — decided autonomously: a second file can be added)
[auto] [Env file] — Q: "Write helper?" → Selected: "Existing write() after all refusal checks" (reversible technical — decided autonomously: reuse)
[auto] [Setup flow] — Q: "C/C++ with plain setup or a flag?" → Selected: "Plain setup writes env.sh" (reversible technical — decided autonomously: an unsourced file changes nothing)
[auto] [Setup flow] — Q: "Check the CMake version?" → Selected: "No; docs give 3.17" (reversible technical — decided autonomously: additive later)
[auto] [Setup flow] — Q: "Stale help texts?" → Selected: "Update --off help, module doc, after_help, install.sh header" (reversible technical — decided autonomously: text only)
[auto] [Conflicts] — Q: "Launcher variables?" → Selected: "Warn when set and not our path" (reversible technical — decided autonomously: warnings only)
[auto] [Conflicts] — Q: "CC and CXX?" → Selected: "Warn only when the first word is ccache, sccache, distcc, icecc or buildcache" (reversible technical — decided autonomously: warnings only)
[auto] [Conflicts] — Q: "Masquerade folder?" → Selected: "Warn and name the folder" (reversible technical — decided autonomously: warnings only)
[auto] [Conflicts] — Q: "Which CCACHE_ variables?" → Selected: "All set, minus an exclusion constant" (reversible technical — decided autonomously: one constant)
[auto] [Conflicts] — Q: "Other SCCACHE_ variables?" → Selected: "Not in Phase 7" (reversible technical — decided autonomously: additive)
[auto] [Conflicts] — Q: "What does setup see?" → Selected: "Only its own environment; documented" (reversible technical — decided autonomously: docs only)
[auto] [Code] — Q: "Where does the code live?" → Selected: "New setup launcher module with pure, injected functions" (reversible technical — decided autonomously: local)
[auto] [Tests] — Q: "How is criterion 1 checked?" → Selected: "Integration test, sandboxed home, HARN isolation, Unix Makefiles, wipe and rebuild with no server, hits; then --off and the old tree still builds" (reversible technical — decided autonomously: test code)
[auto] [Tests] — Q: "No cmake?" → Selected: "Skip locally, fail when CI is set" (reversible technical — decided autonomously: test policy)
[auto] [Tests] — Q: "Unit tests?" → Selected: "Pure tests for env_text and conflicts" (reversible technical — decided autonomously: test code)

## Deferred Ideas

- `setup --profile`; `env.fish`; CUDA, OBJC, OBJCXX launchers; `SCCACHE_CACHE_MULTIARCH`; masquerade folder and `CC="sccache cc"` for Make and Autotools; CMake version check; GUI IDE helpers; a pass-through `sccache` after `--off`; warnings for other `SCCACHE_*` variables.

---

*Phase: 07-c-c-launcher-setup*
*Discussion log generated: 2026-12-21*
