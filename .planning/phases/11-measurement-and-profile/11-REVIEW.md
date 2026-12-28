---
phase: 11-measurement-and-profile
reviewed: 2026-12-28T02:14:26Z
depth: standard
files_reviewed: 31
files_reviewed_list:
  - crates/slicecache-api/src/lib.rs
  - crates/slicecache-core/src/engine.rs
  - crates/slicecache-core/src/fetch.rs
  - crates/slicecache-core/src/lib.rs
  - crates/slicecache-core/src/mem.rs
  - crates/slicecache-core/tests/timings.rs
  - crates/slicecache-measure/src/build_profile.rs
  - crates/slicecache-measure/src/lib.rs
  - crates/slicecache-measure/src/main.rs
  - crates/slicecache-measure/src/sample.rs
  - crates/slicecache-measure/tests/build_profile_cli.rs
  - crates/slicecache/src/config.rs
  - crates/slicecache/src/lib.rs
  - crates/slicecache/src/daemon.rs
  - crates/slicecache/src/timings.rs
  - crates/slicecache/tests/timings.rs
  - scripts/measure/client-time.sh
  - scripts/measure/cmake-front.sh
  - scripts/measure/lib.sh
  - scripts/measure/profile.sh
  - scripts/measure/rust-matrix.sh
  - scripts/measure/test-lib.sh
  - third_party/sccache (fork diff 2c5d2d4..8e29192: src/util.rs, src/compiler/compiler.rs, src/compiler/rust.rs)
  - docs/measurements/profile.md
  - docs/measurements/profile/clang2rust.jsonl
  - docs/measurements/profile/abseil.jsonl
  - docs/measurements/profile/slicefs.jsonl
  - docs/measurements/matrix/c-cpp.md
  - docs/measurements/matrix/rust.md
  - docs/cpp.md
  - docs/setup.md
findings:
  critical: 0
  warning: 11
  info: 10
  total: 21
  necessity: 0
status: issues_found
---

# Phase 11: Code Review Report

**Reviewed:** 2026-12-28T02:14:26Z
**Depth:** standard
**Files Reviewed:** 31
**Status:** issues_found

## Summary

Scope: `git diff --name-only origin/develop...HEAD` on `feature/phase-11-measurement`, limited to the crates, `scripts/measure/`, the sccache fork pointer (2c5d2d4 -> 8e29192, one commit, reviewed with `git -C third_party/sccache diff`), and the committed profile docs and rows (read for privacy only). The seven SUMMARY files were read for context. The test files were read only to judge whether they are reliable.

These were checked and are clean:
- **Isolation.** Every server uses a Unix socket in WORK (`SCCACHE_SERVER_UDS` for stock sccache, and `SLICECACHE_SOCKET` that `sccache_main.rs:53` maps to the socket of the fork). Nothing uses port 4226. `SCCACHE_CONF`, `SCCACHE_DIR`, `SLICECACHE_CONFIG` and the store are all in WORK. The scripts remove the owner's `SCCACHE_*`, `CCACHE_*` and `SLICECACHE_*` variables. `SLICECACHE_TIMINGS` is set only on the server command line, not exported to clients.
- **No self-matching waits.** The new code finds pids with `pgrep -P` and `pkill -P` (by parent pid) and waits with `wait "$pid"`. Nothing uses `pgrep -f`.
- **Recursive deletes.** In the harness scripts, the new `rm -rf` paths go through `safe_rm` or `safe_rm_under_root`, and those resolve the path and require a strict descendant of WORK or the data root. The one other new `rm -rf` is the temp-folder trap of `test-lib.sh:11`. That line, and the new `rm -f` lines with a variable, do not use the `${VAR:?}` form (IN-02).
- **Privacy.** I read `clang2rust.jsonl`, `profile.md`, the matrix docs and the diffs of `docs/cpp.md` and `docs/setup.md`. I grepped every PLAN, SUMMARY, CONTEXT and DISCUSSION-LOG file of the phase for hex strings, home paths and source or object file names. None holds a clang2rust path, a source or object file name, or a SHA of the clang2rust clone.
  - I looked up every hex string of 7 or more characters. Each one is a slicecache or fork commit, or a public abseil, SQLite or SliceFS commit, or the sha256 of the crates.io package, or a job folder id.
  - The `raw` values in the rows are relative (`private/raw/<step>-<time>`).
  - The only home paths are in the planning SUMMARY files (IN-06).
- **Fork diff.** It adds log lines only. The `async {}` wrapper around `hash_all_externs` does not change when the work runs, because `hash_all_externs` is already an `async fn`.
- **Fixture tests.** `/bin/bash scripts/measure/test-lib.sh` passes 37 of 37 cases under bash 3.2.

Not run: `shellcheck` (not installed); cargo tests and clippy (the SUMMARY files say they passed). No build ran, per the build-budget rules.

The main problems:
1. The measurement gate fails open in several ways (WR-01 to WR-04).
2. Some CPU and stage numbers in the published profile are artifacts of how they are parsed or rounded (WR-05 to WR-07).
3. The clang2rust privacy scan does not check the short SHAs that the harness writes for it (WR-08).
4. In PROFILE=1 mode, every build that has no sccache server (nocache and the ccache arms) gets "profile: tool failed" (WR-09).

## Fix status (2026-12-27, gsd-code-fixer)

No build and no measurement driver ran for these fixes. "bash -n only" means that no fixture reaches that script path; the change was checked for syntax only.

| Finding | Status | Commit | Check |
|---|---|---|---|
| WR-01 | fixed: the gate uses its test hooks only with `GATE_TEST=1`; the entry scripts clear `GATE_TEST` | 3195a36 | test-lib.sh (2 new cases) |
| WR-02 | fixed: a quiet-hours value needs one dash, hours 0-23, minutes 0-59 and two different times | 8beb4c5 | test-lib.sh (10 new cases) |
| WR-03 | fixed, not run again: hits-fill counts the cache compiles that `ninja -t commands` lists for the K outputs, uses them as n, and scales EXPECT_MIN to them; `measure_overrun` checks the clock after each gated build and stops the driver (`gate-overrun.txt`). profile.md says that the 11-07 fill got 20 minutes and ran 411 compiles in about 120 minutes. The committed fill row is not changed | f145ea0 | test-lib.sh for `measure_overrun` and `scale_minutes`; the count rule gives 411 on the kept 11-07 build folder (`ninja -t commands` reads `build.ninja` and builds nothing); the scaling runs only with PROFILE=1; the profile.sh wiring: bash -n only |
| WR-04 | fixed: `cmake-front.sh` and `rust-matrix.sh` gate every timed build in all modes and arms (EXPECT_MIN default 60); the gate works on Linux (mktemp template, `/proc/loadavg`); profile.md names only the gated builds. A matrix build that starts after 23:00 local time is now refused unless EXPECT_MIN or MEASURE_QUIET_HOURS allows it | 26668e0 | gate run once on the Mac and in an OrbStack Linux machine; the script wiring: bash -n only |
| WR-05 | fixed: a time file sums all its calls; `client_calls` is new (hits-fill: 410 files, 411 calls; the extra call showed 0.00, so `client_s` did not change) | f784de7, 9b6952d | unit tests; profile-build run again on the 6 kept raw folders; the rows equal the output of the final tool |
| WR-06 | fixed in part: the profile gives `client_resolution_s` (0.01), and profile.md says that the client column is below the 10 ms resolution of `/usr/bin/time -p`. Open: a client timer with microseconds | 54b32aa, 9b6952d | unit test |
| WR-07 | fixed in the tool: `other` is left out for a hit time in whole ms and counted in `other_below_resolution`; profile.md shows "not measured" for Unpack in sccache. Open: the fork could print "Cache hit in" in microseconds (the submodule is not changed here) | 352beda, 9b6952d | unit test; run again on the kept raw folders |
| WR-08 | fixed: `privacy_scan` in lib.sh checks every SHA line of 7 or more characters and refuses when shas.txt or hits.txt is missing; the committed clang2rust.jsonl and profile.md pass it | e59d4b1 | test-lib.sh (7 new cases); scan of the committed files |
| WR-09 | fixed: `--log` of profile-build is optional; `profile_run` passes each input only when it is there | 82469db | CLI test; the cmake-front.sh wiring: bash -n only |
| WR-10 | fixed, not run again: `RUSTC_WRAPPER` is `RAW/bin/sccache`, a link to client-time.sh; profile.md keeps the known limit for these numbers and says the harness is fixed | c954296 | test-lib.sh (link case); the rust-matrix.sh wiring: bash -n only |
| WR-11 | fixed: `JsonlTimings` joins its writer on drop; `Records::parse` counts a cut last line as dropped. A probe showed that the drop runs in the daemon and in the sccache server at `--stop-server` | 9213881, 434cbc0 | unit tests; `tests/timings.rs` stops the server, then reads the file once (the sccache test allows fewer lines than lookups, because a get before the store is open has no record) |
| IN-01 | fixed: `hits_check` refuses an absolute entry, `..`, a glob character or a space | cee02e5 | the function alone with fixtures; bash -n |
| IN-02 | fixed: the new `rm` lines use `"${VAR:?}"` | d163ee7 | bash -n, test-lib.sh |
| IN-03 | not fixed: a random arm order changes the method of the pair | - | - |
| IN-04 | not fixed: a tighter matcher needs care and its own tests | - | - |
| IN-05 | fixed: 1, true and yes skip the wait; another value is named | 5c55684 | test-lib.sh (3 new cases) |
| IN-06 | fixed: the SUMMARY files use `~/` | c5547be | grep |
| IN-07 | fixed by WR-11: the integration tests read after the stop, with no poll | 9213881 | `tests/timings.rs` |
| IN-08 | not fixed: a new region rule would change the committed sample splits | - | - |
| IN-09 | fixed: `call()` removes `gate-refused.txt` before a step and copies it only when the step failed | 3f4cbe4 | bash -n only |
| IN-10 | not fixed: it needs a new field in the record format | - | - |

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: Test hooks of the gate are active in production and can turn off every check

**File:** `scripts/measure/lib.sh:312`, `scripts/measure/lib.sh:329`, `scripts/measure/lib.sh:340`, `scripts/measure/lib.sh:415`
**Issue:** `measure_gate` reads `GATE_PS_FILE`, `GATE_SELF_PID`, `GATE_LOAD` and `GATE_NOW_HM` from the environment every time, not only under `test-lib.sh`. `profile.sh`, `cmake-front.sh` and `rust-matrix.sh` remove `SCCACHE_*`, `CCACHE_*` and `SLICECACHE_*`, but none of them removes `GATE_*`. A leftover `GATE_NOW_HM=12:00` (for example, `export` lines copied from `test-lib.sh:46`) turns off the 00:00-06:00 refusal. A `GATE_PS_FILE` that points to a fixture turns off the check for other measurements. Nothing warns that either check is off.
**Fix:** Honor the hooks only when a dedicated test flag is set, and clear them in the entry scripts:
```bash
# lib.sh, at the top of measure_gate
if [ "${GATE_TEST:-0}" != 1 ]; then
  unset GATE_PS_FILE GATE_SELF_PID GATE_LOAD GATE_NOW_HM
fi
```
Then set `GATE_TEST=1` in `test-lib.sh` only.

### WR-02: A quiet-hours value with no dash makes the gate never refuse

**File:** `scripts/measure/lib.sh:411`, `scripts/measure/lib.sh:424`
**Issue:** For `MEASURE_QUIET_HOURS=06`, both `${q%%-*}` and `${q#*-}` give `06`, so `qs == qe`. The awk test `if (s == e) exit 1` then returns "no overlap", and the gate passes at any time of day. I checked this with a fixture: `MEASURE_QUIET_HOURS=06 GATE_NOW_HM=03:00 ... measure_gate 10` returns 0 and prints only `gate: load 1`. The error message says the value must be "HH-HH or HH:MM-HH:MM", but a value with no dash is not refused. Hours above 23 (for example `25-30`) are also accepted.
**Fix:** Require exactly one `-`, hours 0-23 and minutes 0-59. Refuse, not pass, when start equals end and the value is not `none`:
```bash
case "$q" in *-*-* | *[!0-9:-]* | -* | *-) echo "gate refused: MEASURE_QUIET_HOURS='$q' ..."; return 1 ;; *-*) ;; *) echo "gate refused: ..."; return 1 ;; esac
```
Also add a range check (`a[1] <= 23 && a[2] <= 59`) to `_gate_minutes`.

### WR-03: hits-fill builds the dependency closure, not K outputs; its row is invalid by design, and the gate allowed far too few minutes

**File:** `scripts/measure/cmake-front.sh:1156-1176` (`ROW_N=$k` at 1175), `scripts/measure/profile.sh:50`, `scripts/measure/profile.sh:235`
**Issue:**
- The header of `step_hits_fill` says that only the K sampled outputs are built and that the row has n = K. With Ninja, an object target waits for the order-only dependencies of its target, so building 64 objects of clang2rust compiled 411 files.
- `ROW_N=$k` then makes the row check `hits + misses == N - not_cached` fail every time. The committed `clang2rust.jsonl` hits-fill row has `n: 64`, 411 misses and `invalid_reasons: ["hits + misses != N - not_cached"]`.
- The same mistake makes `EXPECT_HITS_FILL=20` wrong by about 6 times: the build ran 7,179 s. `measure_gate` checks only the interval from the start to the start plus EXPECT_MIN, and nothing stops or warns when a build runs past it. A sampled fill started at 22:30 local time would pass the gate and run until about 00:30, inside the quiet hours.
**Fix:**
- Set `ROW_N` from the compiles that the build really ran, or count the outputs from `ninja -t commands <targets>`, so the row tells the truth.
- Compute EXPECT_MIN for the fill from that real compile count.
- Check the clock again when the build ends: when the build ran past its quiet-hours limit, write a `gate-overrun.txt` file and stop the driver. That turns "expected minutes" into a bound that the code enforces.

### WR-04: The gate runs only in PROFILE=1 mode, but profile.md says every timed build calls it

**File:** `scripts/measure/cmake-front.sh:628` (`build`, gate only under `PROFILE=1`), `scripts/measure/rust-matrix.sh:258`, `scripts/measure/rust-matrix.sh:269`; `docs/measurements/profile.md:48`
**Issue:**
- `profile.md` says: "runs before each timed or heavy build ... The timed builds, the fill builds, the release builds and the build of stock sccache all call it." In the code, `gate_now` runs only when `PROFILE=1`.
- In `rust-matrix.sh`, the gate also runs only when `$PROG` is set, so a `nocache` build is never gated.
- No script builds the release binaries or stock sccache, so nothing makes those builds call the gate.
- So a normal matrix run of `cmake-front.sh` or `rust-matrix.sh` (no `PROFILE=1`) can start at 03:00 next to the clang2rust night run.
**Fix:** Call `measure_gate "${EXPECT_MIN:-60}" --no-wait` before every timed build, in all modes. Alternatively, change `profile.md` so that it names only the builds that are really gated.

### WR-05: Client CPU counts only the last call of each `c.<pid>` file

**File:** `scripts/measure/client-time.sh:16`, `scripts/measure/client-time.sh:22`; `crates/slicecache-measure/src/build_profile.rs:369-378`
**Issue:** `client-time.sh` appends (`-a`) to `c.$$` because pids can be reused. `TimeFile::parse` puts each `real`, `user` and `sys` line into a `HashMap`, so a file with two calls keeps only the last call. The committed clang2rust hits-fill row is consistent with this: it has 411 compiles (each one is a client call) but `client_files: 410`, which a reused pid explains. The code alone proves the bug. `client_files` is also documented as the number of calls, but it counts files.
**Fix:** In `TimeFile`, sum over all `real`/`user`/`sys` triples in a file and return the number of triples. Report `client_calls` (the sum of triples) as well as `client_files`.

### WR-06: Client CPU has a resolution of 10 ms per call, so the client column of the pair is noise

**File:** `scripts/measure/client-time.sh:16`, `scripts/measure/client-time.sh:22`; `docs/measurements/profile.md:99-100`
**Issue:** `/usr/bin/time -p` prints user and sys with 2 decimals. A cache client call uses a few milliseconds, so most calls show `0.00`. In the abseil pair, stock sccache shows `client_s` 0.00 for 439 calls and slicecache shows 0.18. The MEAS-02 cause analysis lists "client +0.18 s" as part of the CPU difference, but that number is mostly rounding. The CPU that the rounding loses goes into "build other", because `build_other = build - client`.
**Fix:** Measure each client call with microsecond resolution. For example, a small wrapper can run the program and read `getrusage(RUSAGE_CHILDREN)` (`ru_utime` and `ru_stime` with microseconds), for example `perl -MBSD::Resource` or a tiny Rust helper. Until then, mark the client column as "below the resolution" in the report.

### WR-07: The "Unpack in sccache" (`other`) stage is an artifact of mixed resolutions

**File:** `crates/slicecache-measure/src/build_profile.rs:224-231`; `third_party/sccache/src/compiler/compiler.rs:698-702`; `docs/measurements/profile.md:126`
**Issue:**
- `other = hit_us.saturating_sub(get_total)`. Here `hit_us` comes from "Cache hit in", which the fork still prints with `fmt_duration_as_secs`, so it is in whole milliseconds and rounded down. `get_total` is in microseconds.
- For most hits the truncated hit time is smaller than the get time, so the result is clamped to 0. In the committed clang2rust hits-warm profile, `hit.other` has p50 = 0.0, p90 = 0.0, mean = 0.00875 ms and max = 0.51 ms.
- `profile.md` Table 1 publishes it as "Unpack in sccache: 0.01 ms mean, 0.0 ms p90". The mean is larger than the p90, which shows that the value is not real.
**Fix:** In the fork, also print "Cache hit in" with `fmt_duration_as_micros`, as was done for the extract line, and add the template to `TEMPLATES`. Until then, leave out `other` (or mark it as below the resolution) when `hit_us` has millisecond resolution.

### WR-08: The privacy scan ignores the 7-digit SHA prefixes that cmake-front writes for it

**File:** `scripts/measure/profile.sh:253-257`; `scripts/measure/cmake-front.sh:535`
**Issue:** `cmake-front.sh` writes each clang2rust SHA to `private/shas.txt` two times on purpose, in full and as a 7-character prefix (`print; print substr($0, 1, 7)`). The scan in `profile.sh` checks only `len(s) == 40`, so a short SHA in a row (for example from a `git describe` or a log excerpt) passes the scan and is appended to `docs/measurements/profile/clang2rust.jsonl`. When `shas.txt` or `hits.txt` is missing, the scan also skips that check without a word.
**Fix:**
```python
if not os.path.exists(sys.argv[2]) or not os.path.exists(sys.argv[3]):
    sys.exit("refusing the copy: shas.txt or hits.txt is missing")
for s in open(sys.argv[2]).read().split():
    if len(s) >= 7 and s in text:
        bad.append("a commit SHA"); break
```

### WR-09: In PROFILE=1 mode, every build with no sccache server gets "profile: tool failed"

**File:** `scripts/measure/cmake-front.sh:632`, `scripts/measure/cmake-front.sh:265`, `scripts/measure/cmake-front.sh:774`
**Issue:**
- Only `server_start` sets `RAW_LOG`. `build()` makes a RAW folder with `raw_new` when none exists (line 632) but leaves `RAW_LOG` empty.
- `row()` then calls `profile_run`, which runs `profile-build --log ""` (line 265). That fails with "read ", so the row gets `profile: tool failed` and is not valid.
- This happens to every build that has no sccache server of its own: `step_nocache`, and the ccache arms (`ccache_cold`, `ccache_warm` and `ccache_folder`).
- The header says that PROFILE=1 applies to each build. So `PROFILE=1 cmake-front.sh nocache` or `ccache-ref` always writes rows that are not valid. `profile.sh` does not use these steps today, so no committed row is affected.
**Fix:** In `row()`, skip `profile_run` when `RAW_LOG` is empty and write the CPU split from the time files only. The other choice is to make `profile_run` pass `--log` only when `RAW_LOG` is set, and to make `--log` optional in `ProfileBuild`.

### WR-10: Profile mode turns off sccache for the C compiles of the cc crate

**File:** `scripts/measure/rust-matrix.sh:264`
**Issue:** In profile mode, `RUSTC_WRAPPER` is `client-time.sh`. The `cc` crate sends C compiles through `RUSTC_WRAPPER` only when the file stem of the wrapper is `sccache`. So the profiled SliceFS build is not the same build as the matrix build: 526 calls against 597. `profile.md` notes this as a known limit, but the harness still measures a different workload from the one it compares with.
**Fix:** Give the wrapper the name that `cc` expects. Create a `$RAW/bin/sccache` symlink to `client-time.sh` (`ln -s "$here/client-time.sh" "$RAW/bin/sccache"`), and set `RUSTC_WRAPPER=$RAW/bin/sccache` with `CLIENT_TIME_PROG=$PROG`.

### WR-11: The last stage records can be lost at exit without a dropped line, and one partial line makes the whole profile fail

**File:** `crates/slicecache/src/timings.rs:47-49`, `crates/slicecache/src/timings.rs:73-94`; `crates/slicecache-measure/src/build_profile.rs:803-804`
**Issue:**
- The writer thread is never joined, and `JsonlTimings` has no flush-on-shutdown.
- When the server exits (`--stop-server`), records that are still in the channel or in the `BufWriter` are lost, and no `dropped` line counts them. A late `Tally` drop at the end of a body can be one of them.
- `BufWriter` can also write part of a line when its buffer is full, so a server that is killed can leave a truncated last line.
- `Records::parse` stops at the first line that does not parse, so `profile-build` fails ("profile: tool failed") instead of reporting the records that are good.
**Fix:**
- Keep the `JoinHandle`. Add a `close()` that the daemon calls on shutdown (drop the sender, then join), or flush in a `Drop` for `JsonlTimings`.
- In `Records::parse`, accept a truncated last line (no trailing `\n`): count it as `dropped` and do not fail.

## Info

### IN-01: Entries of the hits list are used in `rm` and as targets without checks

**File:** `scripts/measure/cmake-front.sh:1195`, `scripts/measure/cmake-front.sh:1174`, `scripts/measure/cmake-front.sh:1200`
**Issue:** `rm -f -- "${B1:?}/$o"` stops an empty `B1`, but an entry such as `../x` (which `os.path.relpath` gives for an output outside the build folder, or which an edited `hits.txt` can hold) deletes a file outside `B1`. `$(cat "$list")` is not quoted, so an output name with `*`, `?` or `[` is expanded as a glob.
**Fix:** Refuse entries that start with `/` or contain `..` (`case "$o" in /* | *..*) die ...`). Read the list into an array with `while IFS= read -r` and pass it as `"${targets[@]}"`, with `set -f` around the call.

### IN-02: New `rm` lines with a variable do not use the `${VAR:?}` form

**File:** `scripts/measure/cmake-front.sh:259`, `scripts/measure/cmake-front.sh:772`, `scripts/measure/cmake-front.sh:1046`, `scripts/measure/cmake-front.sh:1150`, `scripts/measure/cmake-front.sh:1166`; `scripts/measure/rust-matrix.sh:252`; `scripts/measure/lib.sh:318`, `scripts/measure/lib.sh:325`, `scripts/measure/lib.sh:330`; `scripts/measure/test-lib.sh:11`
**Issue:**
- The project rule says that `rm` with a variable uses `"${W:?}"`. These new lines do not:
  - `rm -f "$T/profile.json"` and `rm -f "$T"/profile.json "$T"/raw.txt`
  - `rm -f "$all"`
  - `rm -f "$WORK/baseline-cache.json" "$list" ...`
  - `rm -f "$tmp"`
  - the trap `rm -rf "$T"` in `test-lib.sh`
- Each variable is set just before or at the top of its script (`T`, `WORK`), comes from `mktemp` with `|| exit 1` or `|| return 1` (`tmp`, the `T` of `test-lib.sh`), or is checked before the `rm` (`[ -n "$tmp" ]`). So the risk today is low. The rm -rf in the trap has no `:?` guard.
**Fix:** `rm -f "${T:?}/profile.json"`, `rm -f "${all:?}"`, `rm -f "${tmp:?}"`, `trap 'rm -rf "${T:?}"' EXIT`.

### IN-03: The abseil pair always runs slicecache first

**File:** `scripts/measure/profile.sh:180-185`
**Issue:** Arm B (stock sccache) always runs right after arm A. It reads the same abseil tree, so the page cache is already warm for it, and it starts on a machine that is already hot. With one pair, this order bias is mixed into G wall (+6.2%).
**Fix:** Choose the order of the arms at random and record it in the row (`arm_order`), or alternate the order between runs. Name the order in the verdict.

### IN-04: The own-run detection trusts the top-most ancestor that looks like a measurement

**File:** `scripts/measure/lib.sh:289-295`, `scripts/measure/lib.sh:277-280`
**Issue:**
- The own run is the top-most ancestor whose command line holds `scripts/measure/…` and `.sh`. A long-lived wrapper such as `bash -c '... scripts/measure/profile.sh ...'` that starts two runs makes both runs "own", so neither run refuses the other.
- The other way around, an editor or `less scripts/measure/lib.sh` counts as another measurement, and the gate refuses. That fails closed, but it is a false refusal.
**Fix:** Keep the top-most rule. `profile.sh` -> `cmake-front.sh` -> `gate_now` needs it, and the case "own ancestor not counted" tests it. Only make the matcher tighter: match an interpreter followed by a script path (`^(/bin/|/usr/bin/|.*/)?(ba)?sh .*scripts/measure/[^ ]+\.sh` and the same for `python3 ... .py`), so that editors and pagers do not match. Also refuse to start when the own root is not a measurement script (for example, an agent wrapper).

### IN-05: `MEASURE_NO_LOAD_WAIT` accepts only the exact string `1`

**File:** `scripts/measure/lib.sh:381`
**Issue:** `MEASURE_NO_LOAD_WAIT=true` or `yes` is ignored without a warning, and the gate then waits for up to 30 minutes.
**Fix:** Accept `1|true|yes`, or print a line when the value is set but not recognized.

### IN-06: A home path in a committed planning file

**File:** `.planning/phases/11-measurement-and-profile/11-05-SUMMARY.md:179`, `.planning/phases/11-measurement-and-profile/11-06-SUMMARY.md:102-103`
**Issue:** These lines hold the absolute path `/Users/<owner>/.claude/jobs/.../runs.jsonl`. This is not clang2rust data, but `lib.sh` (`scrub_home`) states the rule that published files must not hold home paths.
**Fix:** Replace the path with `~/.claude/jobs/...`, or with `$WORK/...`.

### IN-07: The integration test of the timings writer polls with a fixed time limit

**File:** `crates/slicecache/tests/timings.rs:42-50`
**Issue:** `wait_for` gives up after 5 s (100 × 50 ms). The phase records that the Mac usually runs at a load of 150 to 300, and at that load the writer thread and the daemon can take longer, so the test can fail for no real reason.
**Fix:** Raise the limit (for example 30 s), or terminate the daemon and then read the file. That needs the writer to flush at shutdown (WR-11).

### IN-08: The `sync` region rule matches any frame that contains "sync"

**File:** `crates/slicecache-measure/src/sample.rs:62`
**Issue:** `has("ChunkStore") && has("sync")` also matches `async`, `alloc::sync::Arc`, `Sync` bounds in generic frames and `fsync`. A frame such as `<alloc::sync::Arc<T> as ...ChunkStore>::open` would go to `sync`, not `store_read`. There is no such impl today, so this rests on judgment.
**Fix:** Match the method name itself: `::sync::` or `ChunkStore$GT$::sync`, and the v0 form `10ChunkStore4sync`.

### IN-09: A stale `gate-refused.txt` from an earlier run is copied after a step that succeeded

**File:** `scripts/measure/profile.sh:103-105`
**Issue:** When `wd != W` (tiny-smoke), `call` copies `$wd/gate-refused.txt` to `$W/gate-refused.txt` whenever the file exists, also when this step passed. The file can be left from an earlier run. It then reports a refusal that did not happen in this run.
**Fix:** Remove `$wd/gate-refused.txt` before the call, and copy it only when `rc != 0`.

### IN-10: A read fault in the body of a hit is not marked in the stage record

**File:** `crates/slicecache-core/src/engine.rs:557-560`
**Issue:** When a window read fails after the first window, `map_err(...)?` returns and the tally is dropped. The record keeps `outcome: hit` and the full `bytes`, and `fault` is not set. So no field of the record shows a body that broke off.
- A body that the client drops early is meant to send a `hit` (the `Tally` doc at lines 414-416, the 11-02 decision and the test `timings_a_body_that_is_dropped_early_gives_one_record`). This finding is not about that case.
- The outcome must stay `hit`, because `counters.hits` is counted when `get` returns and the record check (`build_profile.rs:279`) compares the two numbers.
- No profile so far had such a fault, so this rests on judgment.
**Fix:** Keep the outcome. Add a `fault` field (or `served_bytes`) to the line format and set it in the `map_err` branch, so the profile can count bodies that broke off.

---

_Reviewed: 2026-12-28T02:14:26Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
