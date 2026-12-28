# Pitfalls Research: v1.2 Speed

**Domain:** speed work in a cross-folder, peer-shared build cache (C/C++ direct mode, stat-keyed hash caches, output clone, store write path, peer fetch, speed measurement)
**Researched:** 2026-12-25
**Overall confidence:** MEDIUM-HIGH. The issue reports and the local source were read directly. Items marked REASON have no issue behind them.

## How to read this file

Evidence tags:

| Tag | Meaning | Confidence |
|-----|---------|-----------|
| GH | Issue text read with `gh issue view` (ccache or sccache tracker) | HIGH that the report exists and what it says. MEDIUM for root cause |
| GH-title | Only the title was read. Not used as proof | LOW |
| SRC | Source read in this repo, `third_party/sccache`, or redb 5.0.1 | HIGH for what the code does today |
| EXP | Run on this Mac (APFS, Darwin 25.2) in this research | HIGH for this OS. Re-check on Linux |
| DOC | Manual or changelog page fetched | MEDIUM |
| REASON | No issue found. Reasoning only | LOW |

Note: the `classify-confidence` seam rates `webfetch` and `websearch` as LOW, also with `--verified`. So no DOC claim here is above MEDIUM, and nothing rests on a web search alone.

Order of harm: a wrong object first, then a lost hit, then a slower build. A speedup that gives a wrong object is worse than no speedup.

No v1.2 phases exist yet. "Phase" below means a theme. The themes are:

- **T1 Profile and baseline** (measure first)
- **T2 Direct mode core** (key, manifest format, include list, deny list)
- **T3 Direct mode sharing** (manifest in the store, peers)
- **T4 File-hash cache**
- **T5 Output write path** (clone)
- **T6 Store write path** (durability, round trips)
- **T7 Peer fetch**
- **T8 Speed matrix**
- **T9 Rust speed**

## Where we stand (facts that shape every pitfall)

- **Direct mode is off by construction, not missing.** The fork (sccache 0.21.0 base) has the full preprocessor cache (`src/compiler/preprocessor_cache.rs`). The trait `PreprocessorCacheStorage` returns "mode off", `None` for a get, and a no-op for a put. `crates/slicecache-sccache` does not override them. The test `direct_mode_stays_off` asserts 0 direct hits. [SRC]
- So T2/T3 means: implement `get/put_preprocessor_cache_entry` on the slicecache store. The manifest then becomes a mutable key-to-list record inside a store of immutable checked chunks, and it goes to peers. Upstream sccache never had to solve this, because it keeps these entries on the local disk only (sccache #3193 says so [GH]).
- **The BLAKE3 check proves bytes. It does not prove that a peer's include list is true.** Every chunk is still verified. A manifest that is wrong but well-formed passes every check.
- **The fork already has some fixes.** Re-rooting of includes at the compiled tree (upstream PR #2868, commits `0462617a`, `4a138d78`) [SRC]. Rule K guard (`fcdfbf70`). A stat-keyed digest cache with a 2 s age rule. The fork also has known upstream bugs that are still open. Section "Fork status" below lists them.
- **Put path today:** puts that arrive together share one sync (about 100 ms) and one index commit. Order is data, sync, index entry, success (`crates/slicecache-core/src/commit.rs`). [SRC]
- **Get path from a peer today:** the whole entry is copied into the store, chunk by chunk with a check, before the hit is returned. `FIND_WAIT` is 1 s per peer. `COPY_WAIT` is 30 s for the whole get. [SRC `fetch.rs`]

### Fork status of the upstream issues cited here

| Upstream issue | Status in our fork | How checked |
|---|---|---|
| sccache #3110 new header in an earlier `-I` dir | Present. Our fork's `docs/Local.md` lists it as a known stale case | SRC |
| sccache #2863 / PR #2868 basedirs and preprocessor cache | Fixed in fork (`0462617a`). One basedir for each translation unit only | SRC |
| sccache #3185 `#pragma once` skips a symlinked header | Present. The include list comes from line markers only | SRC |
| sccache #3161 `.incbin` / `.include` not in key | Partly. `.incbin` is scanned in the raw source (`c.rs:827`) and only turns direct mode off. `.include` is not handled | SRC |
| sccache #3169, #3248, #2194 `.d` file on a direct hit | Present. An implicit `-MF` is added but `d` is registered as an output only when the user gave `-MF` (`gcc.rs` near line 747) | SRC |
| sccache #3165 `-emit-pch`, #3162 `.gch` not in key | Present. `-emit-pch` is a `PassThroughFlag` (`clang.rs:224`). No `.gch` handling | SRC |
| sccache #3252 direct key ignores input path as written and cwd | Present in effect. `preprocessor_cache_entry_hash_key` takes the absolute input path and no cwd | SRC |
| sccache #3193, #3194 entry key unvalidated, no read limit | Present. `lookup_result_digest` returns the stored string. `read_to_end` has no cap (`c.rs:838`) | SRC |
| `#embed`, `__has_include`, `.include` | Not handled. A grep of `c.rs`, `preprocessor_cache.rs` and `util.rs` finds nothing | SRC |

---

## Critical Pitfalls (wrong object)

### Pitfall 1: A new header that shadows an old one, made worse by sharing

**What goes wrong:**
A manifest lists only the files that the preprocessor opened. It does not list the places where it looked and found nothing. If a header appears later in an earlier search directory, the manifest still matches and the old object is returned. With folders and peers the case is common, not rare: folder B has `inc1/val.h` and folder A does not. Both get the same manifest key. B gets A's object.

**Evidence:**
- ccache #504 and #1443: known limit, closed as "documented caveat" [GH]
- sccache #3110: created `inc1/val.h` after a hit, got the stale object. Open. Reproduced on 0.21.0 [GH]
- sccache #2863: two basedirs, same source, different header. Tree b got tree a's object. Fixed upstream in PR #2868 [GH]
- ccache `b672f7eba` (4.10): records whether include directories exist, "not 100% waterproof, since it only detects newly appearing directories and not newly appearing header files" [GH commit text]
- Fork `docs/Local.md` states the same limit [SRC]

**Why it happens:**
The include list is built from line markers. Line markers name only files that were opened. Search order is not part of the data.

**How to avoid:**
1. In the manifest, store for each include its spelling (as written in `#include`), the directory index where it was found, and the search list (`-I`, `-iquote`, `-isystem`, `-idirafter`, the including file's directory). The list of built-in system directories comes from one `-v` run per compiler, cached by compiler digest.
2. On a hit, `stat` the candidate path in each earlier directory (a few `stat` calls per include, still far cheaper than a preprocess). Any file there is a miss. Do this in the local tree, so it works for any folder and for a manifest from a peer.
3. Also store whether each `-I` directory exists (the ccache 4.10 idea). It is cheap, but it does not replace step 2.
4. Treat `__has_include` and `__has_include_next` as the same class (ccache #811 [GH], open since 2020). libstdc++ and libc++ use them, so do not turn direct mode off for them. Negative lookups of step 2 do not cover them, because the preprocessor does not report them. Accept this small hole only for system directories, and put the system include directories and SDK version in the manifest key (REASON).
5. `#include_next`: no issue found (REASON, LOW). It needs the index of the current file's directory in the search list, which step 1 stores.

**Warning signs:**
Verify mode (Pitfall 2) reports a mismatch where the manifest result key differs from the real preprocessed key and a header was added in the same week. A dependency update that adds a header with a common name (`config.h`, `version.h`, `export.h`).

**Test:**
- Four cases: new header in an earlier `-I`; new header next to the source for a quoted include; folder B has an extra header that folder A does not (the #2863 reproduction); the shadow is created on machine B after a manifest came from machine A.
- Each must be a miss, and the object must equal a plain compile. Run them with `sleep 1.2` between steps as in #3110 (timestamps are coarse).

**Phase:** T2 (include list and search list in the manifest). T3 repeats the cross-folder case with a peer.

---

### Pitfall 2: No way to see a wrong hit, and a direct mode that switches off half way

**What goes wrong:**
A wrong direct hit is silent. The build works, the binary is wrong. ccache has no verify mode (issue #950 is open, the maintainer calls it "a good idea") [GH]. ccache 4.4 and 4.4.1 gave false direct hits when direct mode was disabled "temporarily" after the lookup, for example by a "too new header". Fixed in 4.4.2 [DOC `news.adoc`; GH #935, #950]. Several users hit it before anyone could reproduce it [GH #935].

**Why it happens:**
Direct mode is a state machine (lookup, then maybe disabled, then preprocess, then maybe write an entry). Code that writes the entry after a mid-way disable uses state from the wrong branch.

**How to avoid:**
1. One function decides "direct allowed, with reason" and its result is final for the compile. After a "no", no code may write or read a manifest for this compile.
2. Build a **verify mode** first, before any speed work: `SLICECACHE_VERIFY_DIRECT=1`. On a direct hit it also preprocesses and compares the real result key with the manifest result key. On a mismatch it counts, logs the include that differs, and deletes the manifest. Run it in CI and on the owner's own builds (clang2rust, abseil, slicecache itself) before the default is changed. This finds the unknown cases. It is not a speed feature, so it must never run in a measured row.
3. A shipped counter `direct_verify_mismatch`. The speed matrix must show 0.

**Warning signs:**
A binary that differs between a cached and an uncached build. A bug report that goes away with `SCCACHE_DIRECT=false`.

**Test:**
A table-driven test over every branch of the decision (too new, too hard flag, rule K, time macro, `.incbin`, disk full). For each branch assert: no manifest is read, none is written. A differential test that compares direct and non-direct result keys on a corpus of real projects.

**Phase:** T2 (decision function and verify mode). It blocks T3.

---

### Pitfall 3: The include list is incomplete, wrong or poisoned by a bad preprocess

**What goes wrong:**
Four kinds of failure:

- **Files read but not listed.** `.incbin` and `.include` in assembly (ccache #1120 regression of #983, #1843 regression in 4.14: `.incbin` with a macro operand gave stale objects, and it broke a FreeBSD kernel vDSO [GH]; sccache #3161 [GH]). `#embed` in C23 (ccache #1540 [GH], fixed 2026-07). Files that the compiler skips and prints no marker for: `#pragma once` on a symlink or hard link (sccache #3185 [GH]).
- **Files listed but not real.** `#line "file.rl"` is read as an include. The manifest then lists a file that is not in the tree, so a second machine always misses (ccache #1784, Qt harfbuzz [GH]).
- **Parse bugs in line markers.** sccache #3187 (escapes) and #3184 (read past the end of a line) [GH-title]. Paths with spaces, backslashes, quotes or bytes that are not UTF-8.
- **A bad preprocess.** ccache #1115: the compiler wrote `-E` output to a file on a full disk, exited 0 with a partial file, and the manifest got an empty include list. Every later compile hit. [GH] This is our "full store is a miss" rule for a different disk.

**Why it happens:**
The include list is a side effect of the `-E` text, not a report from the compiler.

**How to avoid:**
1. Scan the **preprocessed text** and the raw source for `.incbin`, `.include`, `#embed`, `__has_embed`. The #1843 bug is that a scan of the raw source cannot see a macro operand. If a hit relies on a stored decision, the decision must come from the expanded text. Without an experiment we do not know if `clang -E` keeps `#embed` (sccache #3179 says `-frewrite-includes` does [GH]). Run it on clang 19+ and gcc 15 first (REASON, LOW).
2. Get the include list from the compiler's own report (`-MD`/`-H` style) on the miss path, and use line markers only to cross-check. List only files that exist and were opened. Do not list a name that only appears in a `#line`.
3. Write the `-E` output to a pipe or to a file with a check of exit code and of the last bytes. Never write a manifest from a preprocess that did not end cleanly. A manifest with fewer includes than line-marker file names is refused.
4. Fuzz the line-marker parser with odd paths.
5. clang2rust note: our docs say ccache turned direct mode off for 9 of 10 sampled compiles because it found `#embed` in LLVM headers (probably in text that is not code) [SRC `docs/measurements/cmake-front.md`]. If our scan is exact (only live `#embed` in the preprocessed text), we may get direct hits where ccache does not. That is a gain, but only if Pitfall 2 shows 0 mismatches there. If the scan is not exact, clang2rust gets no gain. Decide on data, not on hope.

**Warning signs:**
A direct-hit rate on clang2rust much higher than ccache with no verify run. Manifests with 0 includes in the store.

**Test:**
Assembler with `.incbin BLOB` and `-DBLOB='"x"'`, then change the file by the same size. A C23 `#embed` file. A header symlinked twice with `#pragma once`, then the link becomes a file. A `#line` to a missing file. A compiler wrapper that writes half of the `-E` output and exits 0.

**Phase:** T2.

---

### Pitfall 4: The key ignores the input as written and the working directory

**What goes wrong:**
The direct key uses only the absolute input path. `cc -c /p/where.c` and `cd /p && cc -c where.c` share an entry, but `__FILE__`, debug info and replayed warnings differ. With a relative `-I`, the same command from two directories can get an object that was built against the header of the other directory. The bug dates from sccache 0.7.0 and is open (#3252) [GH]. Our fork has it [SRC].

**Why it happens:**
The key was designed around absolute paths. CMake gives absolute paths, so most users never see it. Recursive Make and autotools use `-I.` and `-I..` from each subdirectory.

**How to avoid:**
Hash the input as written and the working directory when any path argument is relative, both with the basedirs stripped (relative to the project root, as our rules say). When we add `-ffile-prefix-map`, `__FILE__` is relative and the first problem goes away. A compiler too old for the map (docs: GCC before 8, Clang before 10) gets no map, so keep the as-written path in its key. Any change here changes the key, so bump `FORMAT_VERSION` (see Pitfall 9).

**Warning signs:**
Hits between an autotools tree and a CMake tree of the same source. `__FILE__` in an object that shows another folder.

**Test:**
Same absolute input, `-I.` run from two cwd values with different `inc.h`: must miss. Absolute against relative spelling with `__FILE__` in the source and an old compiler (no map): must miss.

**Phase:** T2.

---

### Pitfall 5: The `.d` file after a direct hit (CPP-05 and ninja)

**What goes wrong:**
On a direct hit no compiler runs, so no `.d` is written. The restored `.d` may name another folder, miss a header, or not exist:
- sccache #3248: `-MD`/`-MMD` without `-MF` gives no `.d` on a direct hit. A Makefile loses its header dependencies after `make clean`. Present in our fork [GH, SRC].
- sccache #2194: with `-MF foo.pp` there is no output on a second run [GH].
- sccache #3169: the `.d` is stored in the object entry, not bound to the key, so it can be wrong after a changed `-MT` or across basedirs [GH-title plus body read].
- sccache #360: rewriting a `.d` changed its mtime, and ninja rebuilt because the `.d` was newer than the target [GH].

**Why it happens:**
A manifest holds the include list, but the compiler's exact `.d` text depends on `-MT`, `-MQ`, `-MP`, `-MG`, `-MMD` (no system headers), quoting and order.

**How to avoid:**
1. Create the `.d` from the manifest include list at hit time, in the paths of the folder that is built, with the rules for every `-M*` flag the compiler got. Where a flag combination is not modelled, no direct mode for that compile.
2. Write the `.d` first and the object second, so the object is never older than the `.d` (sccache #360).
3. System headers: `-MD` lists them, `-MMD` does not. The include list needs a flag for each entry (system or not).

**Warning signs:**
`ninja -d explain` says "restat of output older than most recent input X.d". `make` does not rebuild after a header edit following a cache hit.

**Test:**
On a corpus of real compiles, compare the generated `.d` byte for byte with the compiler's own `-MD` output, in the second folder too. Then `ninja -n` must say "no work to do" (the existing CPP-05 check), and an edit of a listed header must make ninja and make rebuild. Cover `deps = gcc` and `-MMD -MP` with `include $(OBJS:.o=.d)`.

**Phase:** T2 (flags that are modelled) and T5 (write order).

---

### Pitfall 6: Precompiled headers and modules in a deny list

**What goes wrong:**
Upstream turns direct mode off for only a few flags (`-MP`, `-Xpreprocessor`, `-Wp,`). Every other flag that changes what the compiler reads becomes a bug report. Examples:
- ccache #1686: meson and gcc PCH, "not safely usable"; macro changes are not seen when the PCH is built. Open [GH].
- ccache #1862: a MSVC `/Yc` compile hit after only a `#define` changed; stale PCH. Fixed in 4.14.4 [GH, DOC].
- ccache #1196 and #1563: a PCH that is rebuilt gives no hits; PCH plus different directories [GH, partial read].
- sccache #3162 (`.gch` not in key; a macro-only edit leaves a stale `.gch`), #3165 (`-emit-pch` prints binary into the `-E` text, so the include list is wrong), #3178 (header units in `.pcm`) [GH]. #3162 and #3165 are present in our fork [SRC].
- ccache #1703 and #1252: C++20 modules unsupported; "doing nothing" is not safe [GH].

**Why it happens:**
CMake `target_precompile_headers` is common (3.16+). It passes `-Xclang -emit-pch`, `-Xclang -include-pch`, `-fpch-preprocess`. A deny list always lags behind new flags.

**How to avoid:**
Use an **allow list**. Direct mode only if every argument is a known flag whose effect on the text is modelled. Anything else, including any `-include-pch`, `-emit-pch`, `-fpch-*`, `-fmodules*`, `-fmodule-*`, `-fprebuilt-module-path`, `-ivfsoverlay`, `@*.modmap`, `-x c++-header`, and any `.gch` or `.pch` that sits next to an included header, goes the normal preprocess path. A skipped direct mode costs speed only. In v1.2 PCH gets no direct mode. Revisit later, with a design for it.

**Warning signs:**
A project that uses `target_precompile_headers` and a stat line "direct hits" above 0 for the PCH compile.

**Test:**
A CMake project with `target_precompile_headers` for gcc and clang. Edit only a `#define` in the PCH header. The next build must give the changed value. Direct hits for the PCH compile and for its users must be 0.

**Phase:** T2.

---

### Pitfall 7: A manifest from a peer is untrusted input

**What goes wrong:**
A peer's manifest names paths that this machine opens and hashes, and a result key that this machine loads. A bad or buggy peer (or a store restored from an archive) can:
- name `/dev/zero` or a FIFO, so the hash never ends and the compile hangs;
- name a very large file, or list 10^6 includes;
- give a result key with `..` or an odd length (sccache #3193 [GH]);
- be a very large entry (sccache #3194 [GH]).

BLAKE3 on the chunks does not help: the bytes are exactly what the peer made.

Slicecache already trusts every machine that has the group key (PROJECT.md "Revisit with signed entries"). The new part is that a manifest is also **accidentally** wrong when two machines differ in ways that the include list cannot see (Pitfall 1). So treat it as untrusted for parsing and as unverified for meaning.

**How to avoid:**
1. Check `hit.len` against a cap before the load. Cap the number of entries (the fork has 100 results and 10,000 file infos) and the path length. Reject NUL.
2. The result key must be a hex digest of the exact length.
3. Open each listed path with `O_NONBLOCK`, then `fstat`: regular files only, a size cap, a time budget for the whole check. Any failure is a miss, as our rule says.
4. A `FORMAT_VERSION` and a tool version in the key. An unknown version is a miss.
5. Verify mode (Pitfall 2) samples hits that came from a peer manifest, at a higher rate than local ones.

**Warning signs:**
A compile that stays at 100% CPU in the server. A `direct_verify_mismatch` that only occurs for peer manifests.

**Test:**
Crafted manifests: `/dev/zero`, a FIFO, `../../etc/passwd`, a 1 GiB sparse entry, 10^6 includes, a result key `../x`, a wrong version. Each must give a miss in a bounded time and never fail the build. Use the virtual `Clock` for the time budget.

**Phase:** T3.

---

### Pitfall 8: A header changes while the compile reads it (generated headers, parallel builds)

**What goes wrong:**
The manifest stores the hash of each header. If a generated header is rewritten between the preprocess and the hash, the manifest has the hash of the new file and the result of the old text. A later compile with the new header hits the old object. ccache stores no result when an include is "too new" (the `include_file_mtime` and `include_file_ctime` checks), and 4.4 had the bug above (#935) [DOC, GH]. ccache #1369: a PCH created in the same second as the compile start was mistaken, and the fix needed nanosecond ctime [GH].

**Why it happens:**
File timestamps are coarse. The compare "file time is older than compile start" uses two clocks: the local clock and the file system clock. They differ on NFS, on virtual machines with shared folders, and after a clock step.

**How to avoid:**
1. Record the compile start. After the compile, require that the mtime and ctime of every include is earlier than the start minus the clock grain. If not, write no manifest entry. The object is still stored by the normal key.
2. Take the "now" of the file system, not of the process: create a probe file in the output directory at the start and use its mtime. The `Clock` trait lets a test inject skew.
3. Never offer sloppiness switches that turn this off (the owner's rule). sccache has `use_ctime_for_stat=false` for backdated trees. That switch reopens the hole, so do not expose it.

**Warning signs:**
A flaky test that only fails on a loaded machine. Wrong objects after `git checkout` of a generated header on a fast machine.

**Test:**
A wrapper compiler that sleeps, while a second process rewrites a header with the same size. No manifest entry may match the new header. A property test with a fake file-system clock that jumps back and forward.

**Phase:** T2 (rule) and T4 (the same clock for the hash cache).

---

### Pitfall 9: A change of key rules without a format bump, over peers of mixed versions

**What goes wrong:**
Machine A runs an older slicecache. It writes manifests with the old key rules (before the Pitfall 4 fix, before a Rule K change). Machine B (new) reads them and hits. The result is stale or wrong. Rule K is the example: its guard exists only in our fork (`fcdfbf70`), so any change to it changes which compiles may share.

**How to avoid:**
Put a format version in every manifest key (not only in the value), and bump it with every change of key rules. The existing test `keys_of_fixed_inputs_do_not_change` is the guard for object keys. Add the same for manifest keys and a rule that a PR that changes either test also bumps the version. Peers with a different version never see each other's manifests (they miss, no error).

**Warning signs:**
A mismatch count in verify mode that rises after a release.

**Test:**
A golden-key test for the manifest key. A two-version peer test: new reads old manifest, must miss.

**Phase:** T2 (key) and T3 (peers).

---

### Pitfall 10: Rule K and manifests that are tied to one folder

**What goes wrong:**
Rule K says a `-D` path value stays in the key per folder only when the output uses it. The decision depends on the preprocessed text. A direct hit has no text. The fork handles this with two guards: no direct mode when the flags put the values in the key as written, and no entry when the text gives "as written" [SRC `fcdfbf70`]. Also, an entry that keeps a basedir in the text is pinned to its tree (`ValidFor::Tree`) [SRC]. Remaining risks:
- A folder-bound entry and a shared entry have the same manifest key. Two machines with different folders overwrite each other (ping-pong), so the hit rate falls for those compiles.
- The decision was made with the include set of the write. If a header later begins to use the path define, the header hash changes, the manifest no longer matches, and the new decision is made. This is safe, but only if the `-D` value (with the basedir stripped) is part of the manifest key.
- `SLICECACHE_EXTRA_ROOTS`: the fork re-roots only one basedir for each translation unit [SRC `Local.md`]. A header in an extra root is stored with its absolute path. On another machine that path does not exist: a direct miss and then the normal preprocess hit. This is safe but it is a lost hit, and the first guess "direct mode shares like the normal path" is wrong for extra roots.

**How to avoid:**
Put the folder pin in the manifest **key** (hash of the pinned root) for folder-bound entries, so they do not overwrite shared ones. Extend re-rooting to all roots and both spellings of each root (as written and with symlinks resolved), or accept the lost hit and measure it.

**Warning signs:**
Direct hit rate in the second folder much lower than in the first. The same manifest key written by two folders in a short time.

**Test:**
Rule K matrix on abseil-like and path-define projects (the existing `path-defines` measurement): compile in folder 1, then folder 2, with a define that is unused, and a define that is used. Unused: hit in folder 2. Used: miss, and folder 1 still hits. Repeat with an extra root, and with the checkout opened through a symlink.

**Phase:** T2 and T3.

---

## Critical Pitfalls (store, output files, durability)

### Pitfall 11: A clone or hard link of an output keeps the store's old mtime

**What goes wrong:**
EXP on this Mac: `clonefile` gives a file with the mtime of the **source** file, not the time of the clone. A ninja build with an output that has a log entry was clean. After the output was replaced by a clone of a file older than the source, `ninja -n` said `[1/1] cp in.c out.o` (dirty). When the source was touched later than the store file, the same happened. So after a hit that was cached before the last edit of the source, ninja rebuilds, the cache hits again, and the build never settles. A hard link is worse: it shares the inode, so setting the mtime changes it for the store file and for every other build tree (ccache manual; ccache #1175: Visual Studio rebuilt every time) [EXP, DOC, GH].

The existing `share_target.rs` does the opposite on purpose: it copies the old times to the new file (`set_times(meta.modified())`) [SRC]. Do not copy that pattern.

**How to avoid:**
1. After a clone, set the mtime with `futimens(NULL)` or `UTIME_NOW`, so the **file system** picks the time (right on NFS too). Never use a time from the process clock.
2. Write the output to a temporary name in the same directory and `rename` it over the target. This gives an atomic result for a reader (a linker) and works when the target exists. macOS `clonefile` fails with `EEXIST` when the target exists, and make and ninja do not remove outputs first (ccache #1889, open [GH]).
3. The hit must be complete (files in place, final mtime) before the client process exits. ninja stats the output right after. Never answer a hit and write the files later.
4. Write the `.d` before the object (Pitfall 5).

**Warning signs:**
`ninja -n` is not clean after a build with hits. `ninja -d explain` shows "output older than input".

**Test:**
The existing `ninja -n` and `make` "no work" tests, run with clone on, for a hit from a store file that is older than the source and for a hit onto an existing output. Add a loop: build, `ninja -n`, touch one header, build, `ninja -n`.

**Phase:** T5.

---

### Pitfall 12: Hard links, in-place tools, and a store that has no plain files

**What goes wrong:**
Three problems:

1. **Tools that write in place.** A hard link shares the data with the store. On macOS `codesign` and `install_name_tool` change a file in place; some `ar`, `ranlib`, `strip` and `objcopy` versions do too (REASON, LOW: not tested here). ccache's manual says a changed file also changes the cache entry, and that it only guards with read-only mode and a size check [DOC]. cargo also hard-links outputs (`deps/x` to `x`) [REASON].
2. **The store holds chunks, not whole files.** A clone or hard link needs a whole plain file on the same file system. So we would keep a second plain copy, outside the dedup, and it must count in the size limit and in eviction. That works against the core value (store each byte one time). [SRC for the chunk layout; REASON for the cost]
3. **The tiny outputs.** A `.o` of abseil is small. A clone costs a metadata operation, which may not be faster than a 10 KB copy. Only large outputs (clang2rust: about 25 MiB of plain entry for each compile [SRC docs]) can gain. A copy of a new file also has the page cache on its side.

**How to avoid:**
1. Never hard link an output. Reflink (clone) or copy only. A reflink is safe for in-place writes: EXP showed a write to the clone left the source unchanged on APFS.
2. Before any materialization store, measure the output write cost on abseil and on clang2rust in the profile phase (T1). Do T5 only if the output write is a real part of the CPU time.
3. If a plain-file cache is needed, give it its own budget (a small fraction of the size limit), count it in the limit, and make it a pure cache that eviction may drop at any time. A reflink from the previous output of the same build folder (same root `ObjectId` known from the index) is an alternative that needs no second copy, but the file must be verified (hash) before it is used as a clone source.
4. Fallbacks: `EXDEV` (other volume), ext4 (no reflink), overlayfs in Docker, NFS: detect support once for each file system device and go to copy without a failing syscall for every file. Make the clone switchable. OpenZFS 2.2.0 had a data corruption bug during the time block cloning was on; the root cause is disputed [GH-style web report, LOW].
5. Permissions: a store file may be read-only or have extended attributes. The output must have the mode of a normal compile output (umask), and no quarantine or ACL from the store file. `CLONE_NOOWNERCOPY` on macOS.

**Warning signs:**
The store plus the plain-file cache is larger than the sccache folder it replaced. `codesign` errors. A store chunk that fails its hash after a build.

**Test:**
After a clone, run `codesign -f`, `strip`, `ar r`, `ranlib` and `install_name_tool` on the output, then compare the store content by hash: unchanged. Same for a copy fallback. A test matrix of file systems: APFS, tmpfs, ext4, XFS with reflink, btrfs, overlayfs. A test that the disk use with the plain-file cache is counted in `slicecache stats`.

**Phase:** T1 (is it worth it) then T5.

---

### Pitfall 13: Dropping fsync or batching puts breaks the put promise

**What goes wrong:**
Three different promises are mixed:

| Promise | What is needed | Cost |
|---|---|---|
| A put that returned survives `SIGKILL` of the daemon (CORE-05 as tested) | Data and index entry written with `write()` into the kernel before the ack. No fsync needed | low |
| It survives a power loss | fsync of data, then of the index, in this order | about 100 ms for each group today [SRC `commit.rs`] |
| A put is visible at once to a get | In-memory view plus a commit | memory only |

Facts: redb 5.0.1 `Durability::None` says in its own source "a non-durable commit exists only in this process's memory" [SRC `transactions.rs`]. So a faster index commit with `Durability::None` loses acked puts on `SIGKILL`. It breaks CORE-05 although no fsync is involved. A put that is acked from an in-memory queue also breaks it. SliceFS stops all writes after a failed fsync, and data of an earlier epoch that was not synced is lost [SRC `slicecache-store-slicefs/src/lib.rs`]. On macOS, `fsync` does not flush the disk cache (`F_FULLFSYNC` does) [REASON, LOW].

**Why it happens:**
"Faster puts" is easy to get by acking early. The order "data, sync, index entry" in `commit.rs` is the invariant that "an index entry never points to data that is not durable". A batch that reorders them gives an entry for a chunk that a power loss removed.

**How to avoid:**
1. First check that the put is on the critical path of a compile. Docs say a put can hold a build up to `PUT_LIMIT` (60 s), so it may be. Measure it in T1 (the sync is shared by a group, so with `-j 4` the extra wait per compile is at most about 100 ms).
2. Keep CORE-05. If puts must be faster, ack after `write()` of the data and of an append-only intent record (plain file, `write()` without fsync), fsync later, and replay the record at start. Do not use `Durability::None` for acked puts.
3. Make "survives power loss" a setting with the current behaviour as default. If it is off, a torn entry after a power loss must be a miss (hash check, the "remove bad entry" path exists), the store must still open, and no wrong bytes may be served.
4. Order puts in a manifest design: result first, manifest second (Pitfall 15).

**Warning signs:**
A put test that passes on a quiet machine and fails under `-j 8` with a kill at a random point.

**Test:**
Extend the CORE-05 test: many parallel puts, `kill -9` at random points, restart, and every acked key must be readable (repeat in a loop). A power-loss test with a store that drops all writes after the last sync (the `MemStore` epoch model is the base): the store opens, each entry is a hit with correct bytes or a miss, never a wrong object.

**Phase:** T6, after T1 says it matters. A SliceFS question remains: what SliceFS guarantees after a power loss without fsync. Needs a phase-level check (research flag).

---

### Pitfall 14: Fewer round trips that turn many hits into one failure

**What goes wrong:**
Batching gets or puts, or moving work to the client, makes a fault hit a group of compiles at once. A batch with one deadline lets one slow item delay all. The sccache client waits up to 60 s for a read (`SCCACHE_CACHE_READ_TIMEOUT_SECS`), and a hung server holds its compiles (docs/cpp.md) [SRC docs].

**How to avoid:**
Per-item results and per-item deadlines inside a batch. A batch error is a miss for each item, never a build error. Keep the rule "a fault, timeout or full store is a miss". Do not cache negative answers longer than a few seconds, because a get that follows a put of the same key (in the same build) would miss.

**Warning signs:**
`cpp_faults` tests that pass for one compile and fail with `-j 16`.

**Test:**
Extend the fault matrix in `cpp_faults.rs` and `ccache_faults.rs` (stopped server, busy store, paused peer, full store) to batched requests with 16 parallel compiles, and check that each object equals a plain compile.

**Phase:** T6.

---

## Moderate Pitfalls (lost hits and slower builds)

### Pitfall 15: Manifests are mutable records, two lookups, and cold builds that get slower

**What goes wrong:**
- A direct hit needs two lookups (manifest, then result). The docs show ccache does this too: 878 remote read hits for 439 compiles [SRC docs]. On a miss, a peer is asked for the manifest (up to `FIND_WAIT` = 1 s for each slow peer), then the preprocess runs, then a second lookup for the result key may ask peers again. So **a cold build can become slower than today**, and "less cost on a cold build" is a stated goal.
- Two machines write different lists for the same manifest key. A plain overwrite loses entries (last writer wins). The list can also grow without a limit when a generated header changes at each commit (the fork caps it at 100 results).
- Eviction can remove the result and keep the manifest: a manifest hit then needs a result that is gone (an extra round trip every time, and it must not count as a fault).
- Crash order: a manifest that is durable before its result is a hit that fails.

**How to avoid:**
1. Ask the local store first. Start the preprocess at the same time as a peer manifest lookup and take the first good answer. On a miss, the preprocess is already done.
2. Write the result first, then the manifest (see Pitfall 13). When the result is missing, delete the manifest entry.
3. Merge on put: read the local list, add the new result, keep the newest N, store. For peers, do not push manifests. A peer gets one only on a get, and the receiver merges it with its own list.
4. Put the manifest in its own namespace with its own eviction budget and a limit for its total size.
5. Do not ask a peer for a manifest when the last N asks for this source all missed (a short negative cache, shorter than a build).

**Warning signs:**
Cold-build wall time with a peer that is slow or absent is longer than with direct mode off. Manifest count grows faster than result count.

**Test:**
A virtual-clock test with a peer that answers after 900 ms: the cold compile must add at most a small bounded time. A test with a result evicted and the manifest kept. A concurrent-put test from two stores for one key: both results remain findable after a merge.

**Phase:** T3.

---

### Pitfall 16: Header paths outside the root, system headers and the many spellings of one path

**What goes wrong:**
Lost hits, and in a few cases a wrong one:
- Headers outside the root and outside the extra roots (`$HOME/.cargo`, `/opt/homebrew/include` against `/usr/local/include`): the absolute path differs between machines. Safe, but a lost hit.
- Two spellings of the root: as written, and with symlinks resolved (macOS `/var` and `/private/var`, `/tmp`). The docs already say both are mapped. The manifest re-rooting must handle both [SRC docs].
- Case-insensitive APFS: a project opened as `/Users/Alex/p` and `/users/alex/p` has two spellings that are not byte equal. A byte prefix strip fails, so the path stays absolute (a lost hit). No issue found (REASON, LOW).
- Relative `-I../x` that resolves outside the root: resolve against the cwd, not against the root.
- System headers that differ between machines (SDK, glibc): the hash of each file differs, so it is a miss, which is safe. A new system header that shadows another (Pitfall 1) is the only risk.
- The same file seen as two names (hard link, symlink): Pitfall 3.

**How to avoid:**
Canonicalize each include path once, record both spellings relative to each root, and compare after canonicalization. Report "direct miss, then preprocess hit" as a separate counter, so a lost hit is visible and not counted as a failure.

**Test:**
Second-folder tests with: a checkout opened through a symlink; different case on APFS; `-I../x`; an absolute `-I` that exists on both; extra roots. Compare the counters "direct hit", "direct miss then preprocess hit" and "miss".

**Phase:** T2/T3.

---

### Pitfall 17: A stat-keyed hash cache that returns a stale digest

**What goes wrong:**
A cache of "path + (size, mtime, ctime, dev, ino) gives digest" misses a change when the file is rewritten with the same size inside one timestamp tick. Git calls this "racily clean" and fixes it by comparing with the index file time and by re-checking content [DOC git `racy-git`].

Known real cases:
- ccache #1827: the inode cache returned a false hit on Windows ReFS because `ino_t` was 16 bit and two files had the same size, ctime and mtime (as after a git clone) [GH].
- ccache #1045: the inode cache test failed under heavy parallel load. Never reproduced. [GH]
- ccache #1236: `SIGBUS` in a shared memory inode cache when the disk was full [GH].
- ccache #1369: a ctime tick problem with nanoseconds [GH].
- sccache #758: the idea of a cache by `(dev, ino, mtime, size)`; a maintainer says "it can't be entirely correct, since there are ways to modify files without updating mtime" [GH].
- sccache #2169: stale results after a rebase. Closed with no cause found [GH]. Not proof of a bug.

Our fork has this cache [SRC `preprocessor_cache.rs`]. What it does well: fstat on the open file, stat again after the read, a 2 s age rule, ctime in the key. Problems for slicecache:
1. It is a `static FILE_DIGESTS`. Our rules say no globals and no static state. It is also not testable with a fake clock.
2. `now` is the local clock. On NFS or a shared folder the file time is from another clock.
3. It clears everything at 100,000 entries (a cliff, not a limit).
4. Where ctime is not real (some Docker bind mounts on macOS, SMB, some NFS caches) the key is weaker. REASON, LOW.
5. If the cache is saved to disk, `dev` numbers can repeat after a reboot or mount. So keep it in memory only.
6. `touch -r`, `tar -p`, `rsync -t` and `git checkout` restore or set mtimes. ctime cannot be set, so ctime protects. That is the reason never to give a switch that ignores ctime.

**How to avoid:**
Move the cache into a type owned by the composition root, with a `Clock` and an LRU bound. Use the file-system time (probe file) for the age rule. Use full 64-bit `ino` and `dev`. Hash from an open file and compare `fstat` before and after the read. Do not persist it.

**Warning signs:**
A stale `include_str!` or header only after a very quick edit loop. A memory graph of the server that is flat at 100,000 and then drops.

**Test:**
A property test with a fake file-system: random same-size rewrites within one tick, `touch -r` back to the old mtime with new content, rename over the file, delete and re-create (inode reuse), a file that changes during the read. The cache must never return a digest of old content. A test on a bind-mounted folder in a container.

**Phase:** T4. It comes before T2, because direct mode uses it for every header.

---

### Pitfall 18: Faster peer fetch that weakens the integrity check

**What goes wrong:**
Ideas that give speed and remove a check:
1. Skip re-reading local chunks (`local_chunks` reads each local chunk and `push_chunk` puts it again). The code says this is on purpose: "only then a collection that runs keeps it" [SRC `fetch.rs`]. A `contains` check without a lease can lose a chunk to a collection that runs at the same time. Then the entry has a hole and a later get fails or returns a damaged entry.
2. Stream chunks to the output file before the whole entry is verified. A build tool may read bytes that are not yet checked (Pitfall 1 of the core value: "every chunk is checked by its hash").
3. Skip BLAKE3 because QUIC is encrypted. QUIC protects the wire. It does not protect against a peer with a bad disk or a bug. Keep the check. (BLAKE3 is fast. Do not replace it by a non-crypto hash for manifests, as ccache #1657 asks for XXH3. The maintainer measured only 2 to 3 times gain over BLAKE3 [GH], and peers may be strangers.)
4. A larger batch or more parallel peers raises memory: today a copy holds at most 256 chunks (about 8 MiB). Two peers that send the same chunk waste the wire; two entries that are fetched in parallel multiply the memory.
5. One deadline for all peers (`COPY_WAIT` is for the whole get, a known gap NET-06). A parallel fetch must have a deadline for each peer, or one slow peer holds the build.
6. A prefetch of the next entries after a manifest hit may exceed `max_entry_bytes` or the size limit ("full is a miss").

**How to avoid:**
Keep three rules: check each chunk before it is stored; commit an entry only when length and root match; write build outputs only from a committed entry. Use a pipeline (fetch batch N+1 while writing batch N), a lease or "touch" call for chunks that are already here, and per-peer deadlines (RES-02 is the open requirement for a circuit breaker).

**Warning signs:**
`bad_chunks` stays 0 in a run that had fault injection (the injection did not reach the new path). A hit that fails with "Damaged" after a collection.

**Test:**
Inject a bad chunk at every stage of the pipelined path (first batch, last batch, a chunk that is also local). Run a collection at the same time as a copy and assert that each entry is complete. A memory bound test with two peers. A virtual-clock test for a slow peer.

**Phase:** T7.

---

### Pitfall 19: Measurements that give the wrong answer

**What goes wrong:**
Evidence from our own docs [SRC `docs/measurements`]:
- The matrix ran while "another agent ran on the Mac at the same time; the load average was 30 to 50".
- The ccache arm used the owner's sloppiness (`include_file_ctime, include_file_mtime, time_macros`), which is not the default. A second set of four arms used defaults.
- The two-machine spike used a debug build of slicecache.
- The speed baseline: 144 s of 273 s CPU is the preprocessor. The rest (client starts, links, hashing, compression, output write) has no profile yet.

Other traps:
1. A warm OS page cache hides the read cost of the store and of headers. A cold cache is not easy to get on macOS without `purge` (needs root). Use a Linux VM for a cold run, and say which one a row is.
2. CPU time of the build command alone misses the server. Count the whole process tree and the daemon (ccache has no daemon, sccache and slicecache do).
3. A speedup that is a bug: a hit that is faster because it skipped a check, or an output with a bad mtime that makes the next ninja step rebuild (so the cost moves to the next run).
4. Hit counts that mix direct and preprocess hits. Compare direct hits with direct hits.
5. Measure the cold-build overhead (Pitfall 15) as its own number, not only hits.
6. Do not tune hashing and compression first. Profile a hit on abseil and on clang2rust and rank the costs.

**How to avoid:**
- T1 first: a profile of a hit and of a miss (flame graph of the server, count of client starts, bytes written, syscalls).
- Keep the rule of one pass and 4 jobs. Use CPU time and counters, not repeat runs. A row is valid only if: load average under a stated limit at start and end; slicecache is a release build; no remote errors or timeouts; stock tools at defaults (an extra "tuned" arm must be labelled); verify mismatches 0; and a `ninja -n` after the build says "no work to do".
- Compare the outputs byte for byte with a no-cache build, or with the object of a plain compile with the same path flags (as `cpp_faults` does).

**Warning signs:**
A gain that appears only when the machine is quiet. A gain on abseil that is not on clang2rust (there ccache's direct mode is mostly off, Pitfall 3).

**Test:**
A script check that refuses a row when the load average, build type, counters or `ninja -n` fail the rules above.

**Phase:** T1 (profile) and T8 (matrix).

---

### Pitfall 20: Turning knobs that trade correctness for speed

**What goes wrong:**
ccache's sloppiness values each trade a check for speed: `include_file_mtime`, `include_file_ctime`, `time_macros`, `system_headers`, `pch_defines`, `modules`, `locale`, `random_seed` [DOC]. The sccache equivalents are `ignore_time_macros`, `skip_system_headers`, `file_stat_matches`, `use_ctime_for_stat` [SRC `Local.md`]. A benchmark against a tuned ccache is not fair. A default of ours that copies them is a wrong-object risk (the owner's rule: no sloppiness by default).

**How to avoid:**
Do not add these knobs in v1.2. If a user asks for one, document it as unsafe, and keep it off in every shipped test and in the matrix. Time macros: a token-aware scan avoids needless "direct off" (ccache #27 and #347 were needless disables, not false hits [GH]), but only after Pitfall 2 is in place.

**Phase:** T2/T4.

---

### Pitfall 21: Rust speedups that skip the only record of what rustc read

**What goes wrong:**
The Rust path runs `rustc --emit dep-info` for each compile and hashes the files that it lists (the Rust "preprocessor"). A shortcut that skips it (a "direct mode for Rust") would miss `include_str!`, `include_bytes!`, `env!`, `option_env!` and build script output that are only known after expansion (REASON, LOW). A file that a proc macro reads without telling cargo is invisible today already (documented debt: PROJECT.md). A stat-keyed hash cache for the rlibs and `--extern` files (sccache #758) is safe under Pitfall 17. cargo itself decides rebuilds by mtime, so the output rules of Pitfall 11 apply to Rust outputs too.

**How to avoid:**
In v1.2 do only: the stat-keyed file-hash cache for Rust inputs, and cheaper hashing. No dep-info skip. If a Rust "direct mode" is wanted, it needs a manifest of dep-info files and env values, and its own research phase.

**Test:**
`include_str!` file edited with the same size within a second: the next compile must see the change. A build script that writes a file at the same time as the compile.

**Phase:** T9 (research flag for anything beyond the hash cache).

---

## Minor Pitfalls

### Pitfall 22: Upstream bugs in the output copy path that we copy
**What goes wrong:** sccache #3232: two compiles with the same `-o` path can cache each other's object, because the entry is built by reopening the output file after the compiler exited, and the open follows symlinks [GH, open]. Parallel builds with a shared output path are rare but real.
**Prevention:** read outputs from a private directory and move them into place, and do not follow symlinks at the open. This also fits the temporary-name-then-rename write of Pitfall 11. Test: two parallel compiles to one `-o`.

### Pitfall 23: NFS and network folders
**What goes wrong:** ccache #194 (many misses with a shared cache on NFS) and #671 (two hosts wrote one `.d` file, binary garbage) [GH]. Attribute caching makes `stat` stale. Clocks differ.
**Prevention:** use the file-system time probe (Pitfall 8). Never write a `.d` or object in place: temp name and rename. Say in the docs that a build folder on NFS has no direct mode (detect with `statfs` and turn it off, a REASON-level design).

### Pitfall 24: ccache path and slicecache path use two manifests
**What goes wrong:** the ccache helper path already gives ccache's own direct mode. A user with both wrappers in one build gets two caches (docs warn). Direct mode in the sccache path must not change the ccache helper keys.
**Prevention:** keep manifests in a separate namespace and add them to the same `slicecache stats` view.

### Pitfall 25: `__DATE__`, `__TIME__`, `__TIMESTAMP__`
**What goes wrong:** the fork turns direct mode off for them, even in headers (it finds them while hashing), and a stat-keyed digest stores the finder result [SRC]. A cached digest that forgets the finder flags would hide it.
**Prevention:** keep the flags in the cached value (the fork does). Test: a header that uses `__TIME__` found through the hash cache on the second compile.

---

## Technical Debt Patterns

| Shortcut | Immediate Benefit | Long-term Cost | When Acceptable |
|----------|-------------------|----------------|-----------------|
| Keep `static FILE_DIGESTS` from the fork | No work | Breaks the "no globals" rule. No fake clock. Test runs share state | Never. Move it into a type that the composition root owns |
| Deny list of flags for direct mode | Fast to add | Every new flag is a bug report (see #3160, #3165, #3162, #3178) | Never. Use an allow list |
| No format version in the manifest key | Less code | Old peers give stale hits | Never |
| Ack a put before data is in the kernel | Faster puts | Breaks CORE-05 | Never |
| Plain-file copies of all entries for clone | Easy clone | Second copy of the data; defeats dedup | Only with a small, counted, evictable budget, after T1 shows a gain |
| Direct mode on for all users from the first release | Big gain on hits | Wrong hits go unseen | Only after verify mode shows 0 mismatches on the dogfood corpus. Start behind a switch |
| Hard link outputs | Fastest write | In-place tools change the store | Never |

## Integration Gotchas

| Integration | Common Mistake | Correct Approach |
|-------------|----------------|------------------|
| sccache `Storage` trait | Return `Some` from `get_preprocessor_cache_entry` but keep the default config (`mode` stays off), or the reverse | Override both the config and the two methods; test `direct_mode_stays_off` becomes "direct mode on" with a counter |
| sccache preprocessor entry | Trust that the key inside the entry is a digest (#3193) | Validate hex and length before use |
| ninja `deps = gcc` | Restore a `.d` that is newer than the object | Write `.d` first, object second |
| make `-MMD -MP` | No `.d` after a hit (#3248) | Generate the `.d` from the manifest |
| macOS `clonefile` | Clone onto an existing file (`EEXIST`, ccache #1889) | Temp name in the same directory, then `rename` |
| ccache helper | Assume direct mode of the sccache path also covers ccache | The ccache path has its own direct mode and manifests (docs: two remote entries for each compile) |
| CMake PCH | `-Xclang -emit-pch` with direct mode | Allow list: no direct mode |
| libp2p peers | A manifest is just another entry | It is a mutable list that names local files: validate and cap |

## Performance Traps

| Trap | Symptoms | Prevention | When It Breaks |
|------|----------|------------|----------------|
| Two sequential peer lookups on a miss | Cold build slower than before | Race the preprocess with the manifest lookup | A slow or absent peer; `FIND_WAIT` is 1 s |
| One `stat` for each candidate path of each include (Pitfall 1) | Hit cost grows | Cache the directory listing for the hit only; do not persist | Projects with 1,000+ includes and 20+ `-I` dirs. Measure first |
| Digest cache cleared at 100,000 entries | A cliff in the hit time | LRU bound | Large monorepo with several checkouts |
| Client process start for each compile | 439 client calls in a warm abseil build are part of the 273 s | Profile it. A smaller client binary or no dynamic work at start | Any build with thousands of tiny compiles |
| Output clone for tiny files | No gain, more syscalls | Use a size threshold from T1 data | Files under about the page size (REASON) |
| Unbounded manifest list | Large entries; slow parse | Cap 100 results and merge on put | A generated header that changes each commit |

## Security Mistakes

| Mistake | Risk | Prevention |
|---------|------|------------|
| Open and hash any path from a peer manifest | Hang on `/dev/zero` or a FIFO; slow disk read | `O_NONBLOCK`, `fstat`, regular files only, size and time cap |
| Result key from a peer used without check | Odd keys; `..` in a name (sccache #3193) | Hex digest of fixed length |
| Entry read without a cap (sccache #3194) | Memory use from a padded entry | Cap by `hit.len` before the read |
| Peer is trusted because it has the group key | A buggy or hostile machine poisons many builds (PROJECT.md: revisit with TRUST-01) | Verify mode samples; sign manifests when TRUST ships. Until then say so in docs |
| Non-crypto hash for include digests (XXH3) | Crafted collision by a stranger peer | Keep BLAKE3 |

## UX Pitfalls

| Pitfall | User Impact | Better Approach |
|---------|-------------|-----------------|
| A silent wrong object | Hours lost; trust gone | Verify mode; `slicecache stats` shows direct hits, verify mismatches, and "direct miss then preprocess hit" |
| Direct mode off with no reason | User sees no speedup and does not know why | Counter by reason (PCH, `#embed`, time macro, rule K, NFS) in `stats` and a debug line |
| `ninja` rebuilds after every cache hit | Build never settles | Test `ninja -n` in every speed test (Pitfall 11) |
| Docs promise "same speed as ccache" | Claims fail on projects where ccache direct mode is off | State measured numbers with the setup and the load |

## "Looks Done But Isn't" Checklist

- [ ] **Direct mode hit:** often missing the `.d` file in the right folder and order. Verify with the byte compare against `-MD` and `ninja -n`.
- [ ] **Direct mode hit in folder 2:** often tested only with CMake absolute paths. Verify with a relative `-I` (autotools) layout.
- [ ] **Manifest from a peer:** often missing size, count, type and time caps. Verify with the crafted-manifest test.
- [ ] **Shadow header:** often "documented as a known limit". Verify that the four shadow cases miss.
- [ ] **PCH and modules:** often "works in the simple test". Verify with CMake `target_precompile_headers` and a macro-only edit.
- [ ] **Clone:** often tested on a fresh output. Verify onto an existing output, with an old store file, and with `ninja -n`.
- [ ] **Durability:** often tested without `kill -9` under `-j 8`. Verify with the loop test.
- [ ] **Hash cache:** often tested with sleeps. Verify with the fake-clock property test.
- [ ] **Speed row:** often a quiet-machine number. Verify load, build type, counters, verify mismatches 0, `ninja -n` clean.
- [ ] **Fault matrix:** often not repeated for the new paths. Verify stopped, busy, paused and full cases for manifests and for batches.

## Recovery Strategies

| Pitfall | Recovery Cost | Recovery Steps |
|---------|---------------|----------------|
| Wrong direct hits found in the field | MEDIUM | A kill switch `SCCACHE_DIRECT=false` (exists). Bump the manifest format version so all old manifests are ignored. Fix, then verify mode on |
| Bad manifest from a peer | LOW | Delete the manifest namespace on that machine. Peers rebuild it. Objects stay valid |
| Output with a bad mtime | LOW | `touch` outputs; turn off clone; release a fix. Objects in the store are unchanged |
| Store changed through a hard link | HIGH | Not possible if hard links are never used. If it happens, re-hash chunks (the check finds them) and drop the entries |
| Acked puts lost after `SIGKILL` | MEDIUM | Entries are a cache: lost entries are misses. Fix the order and add the loop test |
| A bad stat-cache digest | LOW | Restart the server (memory only). That is a reason not to persist it |

## Pitfall-to-Phase Mapping

| Pitfall | Prevention Phase | Verification |
|---------|------------------|--------------|
| 1 Shadow header | T2, T3 | Four shadow cases miss; verify mode 0 |
| 2 No view of wrong hits; mid-way disable | T2 (before T3) | Branch table test; `direct_verify_mismatch` 0 on corpus |
| 3 Incomplete or poisoned include list | T2 | `.incbin`, `#embed`, symlink, `#line`, partial `-E` tests |
| 4 Key without input as written and cwd | T2 | Autotools-style two-cwd test |
| 5 `.d` after a hit | T2, T5 | Byte compare with `-MD`; `ninja -n`; header edit rebuilds |
| 6 PCH and modules | T2 | CMake PCH project, macro-only edit |
| 7 Manifest from a peer is untrusted | T3 | Crafted-manifest test with the virtual clock |
| 8 Header changes during the compile | T2, T4 | Sleeping wrapper compiler with a rewrite |
| 9 Format version | T2, T3 | Golden manifest key; old-peer test |
| 10 Rule K and folder-bound entries | T2, T3 | Rule K matrix across two folders and an extra root |
| 11 Clone mtime | T5 | `ninja -n` and make "no work" with clone on |
| 12 Hard link, in-place tools, second copy | T1, T5 | Tool-after-clone store hash test; size accounting |
| 13 Durability | T6 | `kill -9` loop under `-j 8`; power-loss store test |
| 14 Batched requests | T6 | Fault matrix with 16 parallel compiles |
| 15 Mutable manifests, two lookups, cold build | T3 | Virtual-clock cold-build test; merge test |
| 16 Path spellings and outside headers | T2, T3 | Symlink, case, `-I../x` second-folder tests |
| 17 Stat hash cache | T4 (before T2) | Fake-clock property test |
| 18 Peer fetch integrity | T7 | Bad chunk at every stage; collection during copy |
| 19 Measurement | T1, T8 | Row-validity script |
| 20 Sloppiness knobs | T2, T4 | No knob in config; docs |
| 21 Rust shortcut | T9 | `include_str!` same-size edit test |
| 22 Shared `-o` path | T5 | Two parallel compiles to one output |
| 23 NFS | T2, T4 | `statfs` check; docs |

Suggested order, from the dependencies: T1, then T4, then T2 (local only, behind a switch, with verify mode), then T3 (peers), then T5, T6, T7, and T8 last. T9 can run next to T4. The reason: T3 shares a wrong manifest with every machine, so it must wait until the local verify run shows 0 mismatches. T5 and T6 must wait for the T1 profile, because they may not be worth their risk.

## Research flags for the roadmap

- **T2 (high):** how `clang -E` and `gcc -E` treat `#embed` and `#pragma once` duplicates, and whether `-MD`/`-H` lists them. Run the experiment before the design.
- **T2 (high):** which environment variables and which `-v` output must go into the manifest key (`CPATH`, `CPLUS_INCLUDE_PATH`, `SDKROOT`, `DEVELOPER_DIR`, sysroot). The key function takes `env_vars`, but the full list was not checked.
- **T3 (medium):** merge rules for a mutable list across peers.
- **T5 (high):** plain-file budget against the core value. Do not plan T5 before the T1 profile.
- **T6 (high):** what SliceFS guarantees after a power loss if fsync is removed or delayed. Needs a read of the SliceFS crates and a crash test.
- **T9 (medium):** any Rust "direct mode".
- Standard patterns, little research: T4 (racy-git is well known), T7 (pipelining), T8 (the matrix exists).

## Sources

GitHub issues and commits read with `gh` (tracker text; the status was true on 2026-12-25):
- ccache: #27, #150, #194, #213, #347, #504, #549, #671, #811, #935, #950, #1045, #1115, #1120, #1175, #1196, #1236, #1305, #1320, #1369, #1443, #1540, #1563, #1607, #1657, #1686, #1703, #1784, #1790, #1812, #1827, #1843, #1862, #1889; commit `b672f7eba` (reduce the risk of false positive direct mode hits); `doc/news.adoc` (4.4.2, 4.10, 4.14 entries).
- sccache: #360, #758, #1053, #2169, #2194, #2766 (RFC), #2863 (and PR #2868), #3110, #3121, #3160, #3161, #3162, #3165, #3169, #3178, #3179, #3185, #3193, #3194, #3232, #3248, #3252. Title only: #3184, #3187, #3155, #3239, #2073, #2399, #3191.
- ccache manual (`ccache.dev/manual/latest.html`): direct mode, caveats, `inode_cache`, `hard_link`, `file_clone`, sloppiness. [DOC, MEDIUM]
- Git `racy-git` document. [DOC, MEDIUM]
- Local source: `third_party/sccache/src/compiler/{c,gcc,clang,preprocessor_cache}.rs`, `src/cache/storage.rs`, `docs/Local.md`; `crates/slicecache-core/src/{commit,fetch}.rs`; `crates/slicecache-sccache/src/lib.rs`; `crates/slicecache/src/share_target.rs`; redb 5.0.1 `src/transactions.rs`; `docs/cpp.md`, `docs/measurements/`. [SRC, HIGH]
- Experiments run here (APFS, Darwin 25.2): `clonefile` keeps the source mtime; a clone is independent after a write; `EEXIST` when the target exists; a hard link shares data and mtime; ninja marks a cloned old file dirty. [EXP, HIGH on this OS; repeat on Linux with `FICLONE`]
- OpenZFS block cloning bug: web search only, root cause disputed. [LOW]

---
*Pitfalls research for: v1.2 Speed (direct mode, hash caches, output clone, store write path, peer fetch, measurement)*
*Researched: 2026-12-25*
