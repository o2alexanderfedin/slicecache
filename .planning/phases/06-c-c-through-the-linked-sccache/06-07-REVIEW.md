---
phase: 06-c-c-through-the-linked-sccache
reviewed: 2026-12-22T03:46:32Z
depth: standard
files_reviewed: 18
files_reviewed_list:
  - .github/workflows/rust.yml
  - install.sh
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/cpp_paths.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/sccache_main.rs
  - crates/slicecache/src/setup.rs
  - crates/slicecache/src/setup/conflicts.rs
  - crates/slicecache/src/setup/launcher.rs
  - crates/slicecache/tests/common/cpp.rs
  - crates/slicecache/tests/common/mod.rs
  - crates/slicecache/tests/cpp.rs
  - crates/slicecache/tests/setup.rs
  - third_party/sccache/src/commands.rs
  - third_party/sccache/src/compiler/c.rs
  - third_party/sccache/src/compiler/compile_hook.rs
  - third_party/sccache/src/compiler/mod.rs
  - third_party/sccache/src/lib.rs
findings:
  critical: 1
  warning: 10
  info: 7
  total: 18
  necessity: 1
status: issues_found
---

# Phase 6 + 7: Code Review Report

**Reviewed:** 2026-12-22T03:46:32Z
**Depth:** standard
**Files Reviewed:** 18
**Status:** issues_found

## Summary

Scope: `git diff 58ffb45..HEAD` in the main repo (Rust under `crates/`, `install.sh`,
`.github/workflows/rust.yml`) and `git -C third_party/sccache diff 7360c1d3..HEAD`. Planning
files were excluded.

The parts that check the setup environment (`conflicts.rs`) and the shell quoting (`launcher::quote`) are good.
The C/C++ path rule (`cpp_paths.rs`) has one wrong-hit path and several ways in which the
injected `-ffile-prefix-map` flags break a build or produce wrong path text. The Clang behaviour in
CR-01, WR-02, WR-03, WR-04 and WR-05 was reproduced with Apple clang 21 in a scratch folder. The CR-01 wrong hit
itself was not run end to end through sccache: it follows from the object bytes plus the key code
(`c.rs:1745-1783`). Claims about GCC (last map wins,
plain string-prefix compare, GCC 8 / Clang 10 floor) come from upstream docs/source and memory,
not from a run here: no GCC was available. The test files (`tests/cpp.rs`, `tests/setup.rs`) were
only partly read, for reliability problems.

The CI workflow passes the CI/CD checks (`cicd-review-patterns.md` was read): it has job timeouts, a pinned action
and no deploy step.

## Critical Issues

### CR-01: A build folder that is a symlink out of the root gives another clone an object with this clone's build path (wrong hit)

**File:** `crates/slicecache/src/cpp_paths.rs:303-311` (with `:228-233`, `:236-242`)
**Issue:** `decide` uses the *logical* cwd (from `PWD`) and skips the cwd maps/basedirs when
`holds(&root, &cwd)` passes lexically. When `<root>/build` is a symlink to a folder outside the
root (a scratch disk, `out -> /scratch/...`) and the user runs `make`/`ninja` from a shell in
that folder, `PWD=<root>/build` and the hook decides "cwd is inside the root". But sccache removes
`PWD` from the compile's environment, so the compiler records the *physical* cwd as
`DW_AT_comp_dir`. That folder is neither mapped nor a basedir.
Reproduced: `p/.git`, `p/build -> ../scratch`, `cd p/build && env -u PWD clang -g -c <abs>/p/src/a.c -ffile-prefix-map=<abs>/p=. -ffile-prefix-map=<abs>/p=.`
gives an object that contains `<abs>/scratch` twice. `clang -E -g` of the same line contains no
`scratch`. The C key (`HashKeyParams::compute`, `c.rs:1745-1783`) hashes the compiler, the stripped
arguments, the hashes of extra files, the cached env vars and the stripped preprocessed text. It does not hash the cwd.
`06-03-SUMMARY.md:101` confirms that the same line and text in two folders give a hit unless the
buster differs. So a second clone with the same layout gets the same key and receives clone one's build path. This is the exact failure that the module doc
(lines 6-8) says must never happen. With GCC the `-E` cwd linemarker probably keeps the keys apart. Clang (the macOS
default) does not. No test covers this layout. `a_root_with_two_spellings_is_shared` symlinks
the whole clone, not the build folder.
**Fix:** decide on the physical cwd, which is what the compiler sees:
```rust
let physical = cwd;                       // the `cwd` argument, from getcwd
let cwd = self.logical_cwd(physical);
...
let real_root = self.probe.canonicalize(&root);
let real_cwd = self.probe.canonicalize(physical);
let cwd_inside = matches!((&real_root, &real_cwd), (Some(r), Some(c)) if c.starts_with(r));
if !cwd_inside {
    // spellings(&cwd) gives the logical spelling and the physical one, so both are mapped
    folders.insert(at, cwd.clone());
}
```
Add an integration test that uses a symlinked `build` folder and sets `PWD` to the link spelling.

## Warnings

### WR-01: `-ffile-prefix-map` is added whatever the compiler is, so a compiler without the option fails the build

**File:** `crates/slicecache/src/cpp_paths.rs:358-366` (`_exe` unused); `third_party/sccache/src/commands.rs:1046-1048`, `:639-648`, `:1074-1086`
**Issue:** The hook adds `-ffile-prefix-map=...` to every `-c` line with a C-family input and never
looks at `exe`. The changed `cmdline` is also what sccache runs locally when the server answers
`UnhandledCompile` (`commands.rs:639`) and when no server can start (`:1074`). So the flag also
reaches compilers that sccache does not cache. `06-CONTEXT.md:45`/`:147` accept the floor of GCC 8 and
Clang 10 as a known limit and defer a version check. That decision names only old GCC and Clang.
Other compilers that are called with a `.c`/`.cpp` input under the same launcher (for example `nvcc`,
NVHPC `nvc`/`nvc++`, `tcc`) are not covered. Whether each of them rejects the option was **not tested here**.
This also goes against the trait contract in `compile_hook.rs:8-9` ("no fault of the hook may stop a
build").
**Fix:** Return `Change::no_basedir()` unless the file name of `exe` (with any `-NN` version suffix
removed) is one of `cc|c++|gcc|g++|clang|clang++`. When the deferred version check is added, probe
once per compiler (path+mtime) with `-ffile-prefix-map=/a=b -x c -fsyntax-only /dev/null` and fall
back to `no_basedir()` when the probe fails.

### WR-02: Prefix maps match by string, not by path component, so siblings and the GCC map order produce garbled paths

**File:** `crates/slicecache/src/cpp_paths.rs:305-324`
**Issue:** Both compilers compare the old prefix as a plain string. Verified with clang:
`-ffile-prefix-map=<d>/proj=.` turns `<d>/proj-src/a.c` into `".-src/a.c"`. So any folder whose name extends a
mapped folder's name (`proj-deps`, `proj-third-party`, `build-tools`) gets a garbled `__FILE__` and
debug path. Its path is not a basedir (`strip_basedirs` is component-aware), so the key is not wrong, but the
text in the object is. Also, GCC tries the last-given map first and stops at the first match. The ordering at `:308-311`
handles only component nesting (`Path::starts_with`). With cwd `/w/proj` and root `/w/proj-src` the
order is `[/w/proj-src, …, /w/proj, …]`, and GCC maps `/w/proj-src/a.c` to `.-src/a.c`. The same happens
for a logical spelling that is a string prefix of the real one (`/w/p.link -> /w/p`). Clang 21
picks the most specific map whatever the order, so this part affects GCC only (from GCC source/docs, not run).
**Fix:** Sort the deduplicated spellings by byte length, shortest first, before the flags are built. Then
a longer, more specific prefix always comes later, and GCC (last wins) and Clang (longest wins) both
pick it. Document the sibling limit, or add an identity map (`-ffile-prefix-map=<sibling>=<sibling>`)
for the folders of `-I`/`-isystem` values that share a string prefix with a mapped folder.

### WR-03: A root or cwd path that contains `=` produces a wrong map

**File:** `crates/slicecache/src/cpp_paths.rs:279-286`
**Issue:** `spellings` refuses `:` (the basedir separator) but not `=`. GCC and Clang split the
value of `-ffile-prefix-map` at the first `=`. Verified: a root `<d>/a=b` gives
`-ffile-prefix-map=<d>/a=b=.`, and `__FILE__` becomes `"b=.=b/src/x.c"`.
**Fix:** `path.to_str().filter(|t| !t.contains([':', '=']))`. Such a folder then falls through to
`per_folder`, which is correct.

### WR-04: A `--` on the compile line turns the appended flags into input file names (build error)

**File:** `crates/slicecache/src/cpp_paths.rs:130-155`, `:366`
**Issue:** `c_family_input` skips `--` as an option and still accepts the line. The hook then
appends the maps after it. Verified with clang:
`clang -c -o x.o -- src/b.c -ffile-prefix-map=<d>/p=.` → `error: no such file or directory: '-ffile-prefix-map=…'`.
This is rare on Unix, but some generators and wrappers do emit it, and the result is a hard failure.
**Fix:** In `c_family_input`, return `None` on `arg == "--"` (the safe choice), or insert the flags before
the first `--` and not at the end.

### WR-05: A cwd of `/` (or a far ancestor) is mapped and made a basedir

**File:** `crates/slicecache/src/cpp_paths.rs:307-311`
**Issue:** `root()` refuses `/` as a root (rule 4), but `decide` adds the cwd without the same
check. In `cd / && cc -c home/u/proj/src/a.c` the folders become `["/", root]`. That gives
`-ffile-prefix-map=/=.`, which rewrites every absolute path in the object (verified with clang: `__FILE__` of `/U/.../root.c`
becomes `".U/.../root.c"`), and the basedir `/` (normalised to `//` in `config.rs:1376-1380`).
**Fix:** When `is_slash(&cwd)` (or `spellings(&cwd)` yields `/`), do not add the cwd. Use
`per_folder` for the compile.

### WR-06: Common options that take a value are missing, so the value counts as a second input and the compile silently loses sharing

**File:** `crates/slicecache/src/cpp_paths.rs:65-87`
**Issue:** `TAKES_VALUE` does not have `-iframework` (CMake emits it for SYSTEM frameworks on macOS),
`-include-pch`, `--param`, `-iprefix`, `-iwithprefix`, `-iwithprefixbefore`, `-iwithsysroot`,
`-ivfsoverlay`, `-isystem-after`, `-cxx-isystem`, `-MJ`, `--sysroot` (separate form),
`-index-store-path`, `--serialize-diagnostics`. Each of these makes `inputs.len() == 2` →
`no_basedir()`, so the compile gets a key per folder with no message. This is not a wrong hit, but it
defeats the phase goal for those projects.
**Fix:** Add these options to `TAKES_VALUE`, and log (debug) when a `-c` line with a C-family-looking input
is refused because it seems to have two inputs.

### WR-07: rustc called with an `@argfile` gets its basedirs cleared, which breaks rule 2

**File:** `crates/slicecache/src/cpp_paths.rs:112-116`, `:138-139`, `:297-299`
**Issue:** `is_rustc` looks only at the top-level arguments. When cargo uses its argfile
fallback (`rustc @/tmp/...`, after `E2BIG`), `--crate-name` is inside the file. `is_rustc` is
false, `c_family_input` returns `None` because of the `@`, and `decide` returns `no_basedir()`. This
replaces the `SCCACHE_BASEDIRS=<cwd>` that `share_between_folders` set, so that rustc compile loses
cross-folder sharing. The module doc (rule 2) says rustc lines are not changed.
**Fix:** Before any other check, return `Change::default()` when the file name of `exe` starts with `rustc`, or
when any `@file` argument's contents have `--crate-name` (sccache already parses these:
`rust.rs:1516-1565`).

### WR-08: A shell profile that is not UTF-8 stops setup and also stops `setup --off` for cargo

**File:** `crates/slicecache/src/setup.rs:52-57`, `:113-119`, `:337-342`
**Issue:** `read()` uses `read_to_string`. A `.bashrc`/`.profile` with Latin-1 bytes (old comments,
raw escape strings) returns `InvalidData`, and `?` aborts. On `--off` this happens for *all four*
files in `all_profile_files` before anything is removed, so one non-UTF-8 `.profile` makes it
impossible to switch the cache off, also for cargo, which has nothing to do with the profile.
**Fix:** Read profiles as bytes (`std::fs::read`), and run the marked-line filter on byte lines.
Or catch a read/decode error per profile, warn ("cannot edit X; remove the line ending in
`# slicecache setup` by hand"), and continue.

### WR-09: A profile that cannot be written fails setup after cargo and `env.sh` are already changed

**File:** `crates/slicecache/src/setup.rs:131-139` (on), `:61-72` (off); `write()` at `:345-369`
**Issue:** The code says "All that can be refused comes before the first change" (`:104`), but profile writes are
done after the cargo config and `env.sh` are written. A profile that is a read-only file, or a
symlink into a read-only store (home-manager links `~/.zshrc` into `/nix/store`, and `write`
canonicalizes to that target), fails with `?`. Setup then exits with an error, `stop_server` is not
called, no summary is printed, and the cache is half on. On `--off`, `env.sh` is removed first. A
failed profile write then returns before the cargo lines are removed, and the cargo cache stays on.
**Fix:** Check that each profile target can be written before the first change (open its parent for a
temp file, or test `metadata().permissions().readonly()` and the filesystem). Or make profile
edits best-effort: warn and print the line to add by hand, and do not fail. On `--off`, remove the cargo
lines before the C/C++ part, or collect the errors and continue.

### WR-10: Profile, `env.sh` and cargo text are read before the interactive `--join` prompt and written after it

**File:** `crates/slicecache/src/setup.rs:44-47`, `:112-121`, `:239-247`
**Issue:** With `--join`, `new_group_key` blocks on stdin for the key. The new profile text was
computed before the prompt, so if the user edits `.zshrc` (or another installer adds to it) while
setup waits, `write()` replaces the file with the old text plus our line, and the edit is lost.
**Fix:** Ask for the group key before any file is read, or read the file again and compare just
before each `write` (refuse when the file changed).

## Info

### IN-01: `write()` replaces a dotfile by rename, so hard links, ACLs/xattrs and ownership are lost

**File:** `crates/slicecache/src/setup.rs:345-369`
**Issue:** Symlinks are kept (canonicalize), but a hard-linked dotfile (some dotfile managers) is
split from its repository copy, and extended attributes/ACLs and a different owner are dropped.
**Fix:** For profiles, if `nlink > 1`, write in place (`OpenOptions::write().truncate()`) after a
backup copy, or refuse with a message.

### IN-02: The guarded source line returns status 1 when `env.sh` is missing

**File:** `crates/slicecache/src/setup/launcher.rs:73-77`
**Issue:** `[ -f F ] && . F` as the last line of a profile gives the file a status of 1 when `F` is gone
(for example a `ZDOTDIR` profile that `--off` did not see, or a manual delete). A script that runs
`. ~/.profile` under `set -e` then exits.
**Fix:** `if [ -f F ]; then . F; fi`.

### IN-03: bash login file choice ignores `~/.bash_login`

**File:** `crates/slicecache/src/setup/launcher.rs:92-99`
**Issue:** bash reads the first of `.bash_profile`, `.bash_login`, `.profile`. With only
`.bash_login` present, setup writes `.profile`, which login bash never reads.
**Fix:** Check `.bash_login` between the other two. Include it in `all_profile_files`.

### IN-04: `holds_basedir` skips all `#` lines, also `#ident`, which goes into the object

**File:** `third_party/sccache/src/compiler/c.rs:1609-1624`
**Issue:** GCC and Clang keep `#ident "<string>"` in the preprocessed text and put the string in
`.comment`. A path to a basedir there is stripped from the key but is not counted, so another clone gets it.
This case is rare.
**Fix:** Skip only line markers (`# <digit>` / `#line`) and `#pragma`, not every line that starts with `#`.

### IN-05: Uppercase C++ extensions are not recognised

**File:** `crates/slicecache/src/cpp_paths.rs:90-92`
**Issue:** GCC treats `.CPP` (and `.CXX`/`.CC` on some toolchains) as C++. Such sources get
`no_basedir()` and lose sharing with no message.
**Fix:** Add `"CPP"` (and decide on `"CXX"`, `"CC"`, `"M"`).

### IN-06: The ccache sandbox test is silently skipped in CI

**File:** `crates/slicecache/tests/cpp.rs:118-123`; `.github/workflows/rust.yml:37-44`, `:67-72`
**Issue:** `ccache` is not in `SLICECACHE_TEST_REQUIRE_TOOLS` and no step installs it, so
`ccache_stays_in_the_sandbox` can skip on a runner without ccache and CI still passes.
**Fix:** Install ccache in both jobs and set `SLICECACHE_TEST_REQUIRE_TOOLS: ninja,ccache`, or
drop the test.

### IN-07: Generality without instantiation — `CCACHE_OURS` is an empty list

**File:** `crates/slicecache/src/setup/conflicts.rs:58`, `:174`
**Category:** necessity
**Issue:** `CCACHE_OURS: [&str; 0] = []`, so `!CCACHE_OURS.contains(..)` is always true and the
filter excludes nothing. Nothing in this diff writes a `CCACHE_` variable. It is probably a
placeholder for the planned ccache helper, so the lapse is judgment, not proven.
**Fix:** Remove the constant and the filter until slicecache writes a `CCACHE_` variable.

---

_Reviewed: 2026-12-22T03:46:32Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
