---
phase: 08-real-cmake-project-measurement
reviewed: 2026-12-24T00:00:00Z
depth: standard
files_reviewed: 2
files_reviewed_list:
  - scripts/measure/cmake-front.sh
  - scripts/measure/cmake-peer.sh
findings:
  critical: 0
  warning: 2
  info: 6
  total: 8
status: issues_found
---

# Phase 8: Code Review Report (re-review after 3581c90)

**Reviewed:** 2026-12-24
**Depth:** standard
**Files Reviewed:** 2 (plus a read of `sqlite-smoke.sql`, `lib.sh` for context)
**Status:** issues_found

## Summary

Scope: `git diff 3581c90 HEAD -- scripts/measure/`. The two scripts grew by a SQLite
profile (`BUILD_SYS=make`), a stock-sccache arm, an "out of the box" switch, new row fields
(`cache_du_bytes`, `folder_objects`, `own_path_objects`, `ident_nocache`), a stricter
`server_start`, and a `rust-peer` command. No code was executed (read-only review, per the
hard rules). Necessity review was not assessed in this re-review.

The CMake path that phase 8 verified (tiny, abseil, clang2rust: `count`, `cold`, `warm`,
`folder`, `series`, `nocache`, `serve`, `peer`, `local`) is functionally unchanged. The
`configure`, `build`, and `clean_build` cmake branches are the old commands. The shared
changes are the `server_start` wait, the `not_cached` fold-in, and the added row fields. None of
them breaks the store-once or peer measurement. The goal "store-once gain and peer gain from a
real CMake project" is still measured the same way.

The new `make` profile has two real defects: one step crashes, and one validity hole can let a
row that measured nothing pass as valid. No quoting or cleanup bugs that break the CMake runs
were found.

## Warnings

### WR-01: `count` step crashes for PROJECT=sqlite

**File:** `scripts/measure/cmake-front.sh:453-457, 814-826`
**Issue:** For `BUILD_SYS=make`, `count_n` does `cat "$1/.compiles"`. That file is written
only by `build()` (line 476). `step_count` configures into `$WORK/count-build` and calls
`count_n` without ever building, so `.compiles` does not exist. `cat` fails, `n=$(count_n "$b")`
fails, and `set -e` ends the script. The header (line 8) and the usage line list `count` as a
valid step for every PROJECT, and the SQLite note (lines 4-6) does not say that `count` is
unsupported.
**Fix:** Either refuse the step for make, or count the compiles without a build, for example
with `make -n`:
```bash
step_count() {
  [ "$BUILD_SYS" != make ] || die "count is not available for PROJECT=$PROJECT (N comes from the build log)"
  ...
}
```

### WR-02: A make build that never reaches the launcher yields a valid row with n=0, hits=0, misses=0

**File:** `scripts/measure/cmake-front.sh:471-476, 699-700, 730-733`
**Issue:** For make, N is the number of log lines that start with `"<launcher> <CC> "`. Nothing
asserts `N > 0` or that N matches the expected compile count (the header says 102 for
`--disable-amalgamation`). If the Makefile prints compile lines in another shape, or ignores the
`CC=` override, N is 0. The slicecache and sccache then see 0 calls, so
`hits + misses == N - not_cached` holds as `0 == 0`, `full_hits` is true, and `valid` is
true. The smoke test also passes (the build with no cache works). The row then reports a "valid"
build that never used the cache, and a warm "full hit" with no work. With CMake, N comes from
`compile_commands.json`, independent of the launcher, so the same hole does not exist there.
**Fix:** Reject an empty or implausible N in the make branch of `build()`:
```bash
awk -v p="$cc " 'index($0, p) == 1 { n++ } END { print n + 0 }' "$log" >"$1/.compiles"
[ "$(cat "$1/.compiles")" -gt 0 ] || die "build $2: no compiler call through the launcher in $log"
```
Better: also record N from the first (cold or no-cache) build and require later builds of the
same folder to report the same N.

## Info

### IN-01: `requests_not_compile` is folded into `not_cached` for every project, not only make

**File:** `scripts/measure/cmake-front.sh:676-677, 719-720`
**Issue:** The comment says this is for the SQLite link. The code runs for all projects. For
CMake, N counts only compile entries, so `cacheable = N - not_cached` now subtracts a
non-compile call that was never in N. If `requests_not_compile` is ever above 0 in a CMake
build, the row becomes invalid ("hits + misses != N - not_cached"). That is stricter than
before and probably harmless (the value is normally 0), but the behavior of the verified CMake
rows changed for a SQLite need.
**Fix:** Apply it only when `BUILD_SYS=make`: pass `build_sys=$BUILD_SYS` in the row arguments and
test it in Python, or leave CMake rows as they were.

### IN-02: `cmake-peer.sh` does not forward the variables of the new arms into the machines

**File:** `scripts/measure/cmake-peer.sh:56-62`
**Issue:** `front_env` passes only `MIN_FREE_GIB`, `ABSEIL_COMMIT`, and
`SLICECACHE_MAX_STORE_BYTES`. `SCCACHE_REF_BIN`, `REF_DEFAULT`, `SQLITE_TAG`, `WARM_RUNS`,
`C2R_TESTS`, and `CCACHE_BIN` stay on the Mac. `single sqlite sccache-ref` in a machine
therefore dies with "sccache-ref needs SCCACHE_REF_BIN", and `REF_DEFAULT=1` cannot reach the
machines. This is only a gap if those arms are meant to run in the VMs.
**Fix:** Add `${REF_DEFAULT:+REF_DEFAULT=$REF_DEFAULT}`, `${SQLITE_TAG:+SQLITE_TAG=$SQLITE_TAG}`,
`${WARM_RUNS:+WARM_RUNS=$WARM_RUNS}` to `front_env`, and put `SCCACHE_REF_BIN` in the `vars`
of `single`, or say in the header that these arms run on the Mac only.

### IN-03: The shellcheck directive in `row` is on the wrong line

**File:** `scripts/measure/cmake-front.sh:556-558`
**Issue:** `# shellcheck disable=SC2086` is above `local du_kib=""`, so it does not cover the
`du -sk $du_dirs` on the next line. It also assumes WORK holds no spaces, but `WORK` comes from
the caller and is not checked. A WORK with a space gives a wrong `cache_du_bytes`, which `du`
reports without an error because of `2>/dev/null`.
**Fix:** Move the directive to the line before the `du` command, and either reject spaces in
WORK at the guards (line 81) or use an array for `du_dirs`.

### IN-04: `ident.json` is attached to every later row of the WORK folder

**File:** `scripts/measure/cmake-front.sh:561, 1068`
**Issue:** `step_ident` writes `$WORK/ident.json` once, and `row` adds it as `ident_nocache`
to every row after that, for any arm and any commit, with no check that it still matches the
source and toolchain of the row. A later source or toolchain change leaves a stale
determinism claim in the rows.
**Fix:** Delete `ident.json` in `src_prepare` when the source is recloned, or store the commit
and the compiler id inside it and let `row` attach it only when both match.

### IN-05: `rust_peer` and the existing peer functions leave the group key on the machines when a run fails

**File:** `scripts/measure/cmake-peer.sh:150, 213, 250`
**Issue:** When the peer run fails, the code runs `unserve` and calls `die`. The key file
`~/cmeas/peer.key` (mode 0600) and the `config.toml` with `group_key` stay on both machines, and
the final `rm -f` and the "key is not in the rows" check are skipped. The header says the key
file "is deleted at the end of the run". `cleanup` removes it later, but only if it is run.
`rust_peer` is a copy of `peer()` and also does not warn when the toolchains of the two
machines differ (the other two functions do, line 142).
**Fix:** Put the key cleanup in a function and call it from the failure branch, or add a
`trap` in the functions. In `rust_peer`, add the same toolchain comparison as in `peer()`.

### IN-06 (low confidence): `until ... | grep -q` under `pipefail` can reject a good answer

**File:** `scripts/measure/cmake-front.sh:214`
**Issue:** `grep -q` leaves at its first match. If the writer is still writing, it gets SIGPIPE,
and with `pipefail` the pipeline is then false even though the answer was good. The commit
44cf63b hit the same class of fault for `make --version | head`. For this stats JSON (a few KB,
one write to a pipe with a 64 KiB buffer) it is unlikely, and the loop would only wait another
half second, so the effect is at most a delay.
**Fix:** Capture the output first: `out=$("$SCCACHE" --show-stats --stats-format=json 2>/dev/null || true)`
then `grep -qE ... <<<"$out"`.

---

_Reviewed: 2026-12-24_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
