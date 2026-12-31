---
phase: 15-rust-and-cold-build
reviewed: 2026-12-31T07:11:18Z
depth: standard
files_reviewed: 5
files_reviewed_list:
  - scripts/measure/lib.sh
  - scripts/measure/profile.sh
  - scripts/measure/cmake-front.sh
  - scripts/measure/rust-matrix.sh
  - scripts/measure/test-lib.sh
findings:
  critical: 0
  warning: 6
  info: 6
  total: 12
  necessity: 0
status: issues_found
fix_status: all_fixed
fixed_at: 2026-12-31
---

# Phase 15: Code Review Report

**Reviewed:** 2026-12-31T07:11:18Z
**Depth:** standard
**Files Reviewed:** 5
**Status:** issues_found

## Summary

Scope: `git diff 8f35f11 -- scripts/` on `feature/phase-15-rust-cold-build`. The changes are measurement shell scripts only: `pair_verdict`, `profile_needs_stats`, `helper_facts` and `cputime_s` in lib.sh; the pair modes (`cold-ccache`, `cold-abseil`, `cold-rust`, `pair-smoke`) and `pair_run` in profile.sh; the facts of the ccache helper in cmake-front.sh; the wrapper for the no-cache arm in rust-matrix.sh; and the new tests.

Tests: `bash scripts/measure/test-lib.sh` exits 0, with 148 of 148 cases ok. It also exits 0 under `/bin/bash` 3.2.57.

The stop rule: `pair_verdict` matches docs/measurements/profile.md, "Rules for Phase 15". I checked these cases by hand:
- The bands: −5 to +5 inclusive is noise, +10 or more is "repeats", below −5 is "no gap".
- The rule never goes past 3 pairs.
- Incomplete pairs and pairs with a row that is not valid count toward 3, but not toward the mean or the median.
- Pair 1 is ab, pair 2 is ba, pair 3 is ab.
- COLD-01 needs CPU and wall in the same class. COLD-02 uses the wall alone. RUST-02 has one pair.

The cases that I ran by hand and that have no test:
- 3 pairs where pair 2 is incomplete: mean of 2, then stop.
- cold-abseil with CPU "repeats" and wall "noise": cannot tell, next pair 2.
- cold-ccache with "no gap" and with "repeats": stop.

They all give the result that the rule asks for. I found no Critical issue.

**Fix status (2026-12-31):** all 12 findings are fixed, one commit each (`fix(15): WR-0N ...` and `fix(15): IN-0N ...`). Each finding below has its own "Fix status" line. After the fixes, `bash scripts/measure/test-lib.sh` exits 0 with 240 of 240 cases ok, also under `/bin/bash` 3.2.57. The zsh cases run under `zsh -f`. The verdicts of the three docs rows files (abseil-15, slicefs-15, sqlite-ccache-15) did not change. No build ran. WR-05, IN-04 and IN-06 change code in cmake-front.sh that no test reaches (only `bash -n`), so they need a human check.

The problems are in the paths around the rule:
- An overrun or a failed first arm leaves a pair that the rule does not count.
- A gate refusal of the second arm uses up one of the 3 pairs.
- `rm` is used without `${VAR:?}`.
- The unquoted `$qse` and `$files` split only in bash. In zsh they give wrong results and no error.
- The helper CPU is the CPU of the last helper only.

Safety: no line of the diff names `~/.local/share/slicecache`, `~/Library/Caches/slicecache`, `~/.config/slicecache` or port 4226. `slicecache setup --ccache` runs under `env -i HOME=$WORK/ccache-home`. The rust no-cache wrapper runs rustc or cc directly, not a real sccache, so no default server can start. The dry runs and the tests use only mktemp and PROFILE_ROOT folders.

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: An overrun or a failed first arm leaves a pair that the stop rule does not count, and the overrun message is wrong

**File:** `scripts/measure/profile.sh:335-347` (with `call`, `profile.sh:140-160`)
**Issue:** `call` exits through `stop` when the arm script fails, and also when the arm script succeeds but wrote `gate-overrun.txt` (the build ran into the quiet hours).
- **First arm** (line 338): `stop` exits before line 340. The marker `pairN.started` exists, but no row reaches the docs rows file. An overrun row exists in `WORK/runs.jsonl` but is dropped. `pair_verdict` counts pairs from the rows file only (`counted = len(pairs)`, lib.sh:646), so the pair does not count toward the 3. The next call names the same pair N again. Only the marker stops it, and `FORCE=1` runs pair N again. So with FORCE there can be more than 3 pair attempts. profile.md says: "A pair counts toward the 3 also when it is incomplete".
- **Second arm** (line 342): on an overrun, the subshell exits 1 after the build wrote its row. `rc=1`, so `DONE` does not get the step (line 343). Lines 344-346 then copy a complete pair, which can be valid. Line 347 then says "the second arm (...) did not complete; the first arm copied with 'pair incomplete'". That is false for the row that was just written to docs.

**Fix:**
- Copy what exists before you stop. Run the first arm in a subshell like the second, then always extract and `pair_copy` it.
- If no row exists, append a placeholder row so that the pair counts, for example `{"pair_n": N, "pair_arm": "slicecache", "valid": false, "invalid_reasons": ["arm failed"]}`.
- Pick the final message from the files, not from `rc`:
```bash
(call "$first" "$min1" "$wd" "$script" "$first") || rc1=$?
new_rows "$wd/runs.jsonl" "$n0" | sed -n 1p >"$s/pair$n-$arm1.json"
...
if [ -s "$s/pair$n-$arm2.json" ]; then msg="the second arm wrote its row but stopped (rc $rc)"; else msg="the second arm wrote no row; the first arm copied with 'pair incomplete'"; fi
```

**Fix status:** fixed in 7daa44b. Both arms run in a subshell. After the first arm, pair_run always copies what exists. An arm with no row gets a placeholder row ("arm failed: no row"), so the pair counts. After a failed or overrun first arm, the second arm does not run. The last message comes from the arm files. Also: `new_rows` gives no rows for a missing file (before, `tail` failed and pipefail stopped the script with no message). Stub tests cover each case.

### WR-02: The gate checks each arm on its own, so a refusal of the second arm uses up one of the 3 pairs

**File:** `scripts/measure/profile.sh:338,342`
**Issue:** `call` gates each arm with its own minutes only (`gate "$min"`). A pair that starts at 23:20 with `cold-abseil` (25 + 25 min) passes the gate for arm 1. The gate then refuses arm 2 (quiet hours 00-06, or another measurement). Line 345 records the pair as "pair incomplete", and it counts toward the 3. You can see this in advance and it uses up the stop rule: two such refusals leave one usable pair at most, and the verdict becomes "cannot tell".
**Fix:** before the marker, gate the whole pair once. Then a refusal leaves no marker and uses up no pair:
```bash
gate $((min1 + min2)) "pair $n"   # before: now_iso >"$s/pair$n.started"
```

**Fix status:** fixed in d3c38ac. `pair_run` calls `gate $((min1 + min2))` before the marker. Stub tests: a refusal writes no marker, runs no arm and writes no rows.

### WR-03: `rm -f` with a variable path does not use the `${VAR:?}` form

**File:** `scripts/measure/profile.sh:336`
**Issue:** `rm -f "$s/pair$n-slicecache.json" "$s/pair$n-reference.json"` breaks the rule of the project for `rm` with variables. The other new `rm` lines use the form: cmake-front.sh `rm -f "${T:?}/helper-facts"`, and `call` uses `rm -f "${wd:?}/..."`. Today `s` is never empty (it is `$W` or a run sub folder). But an empty `s` would give `rm -f /pair1-slicecache.json`.
**Fix:**
```bash
rm -f "${s:?}/pair$n-slicecache.json" "${s:?}/pair$n-reference.json"
```

**Fix status:** fixed in 24af3b8. The `rm` in `pair_run` and the older `rm` lines in the other scripts/measure/*.sh use `${VAR:?}`. A test scans scripts/measure/*.sh for an `rm` argument that starts with a bare variable.

### WR-04: The unquoted `$qse` and `$files` split only in bash; in zsh, lib.sh gives wrong results and no error

**File:** `scripts/measure/lib.sh:441,482` (`$qse` in `measure_gate` and `measure_overrun`, older code that plan 15-02 hit), `scripts/measure/lib.sh:694` (`cat $files` in the new `helper_facts`)
**Issue:** lib.sh says "Sourced, never run". Plan 15-02 sourced it from zsh, the shell of the tool. zsh does not split unquoted parameters, so `_gate_overlaps` gets `s="START END"` and an empty `e`. I checked it:
- `MEASURE_QUIET_HOURS=22-06 measure_overrun 01:00 30` returns 1 (overrun) in bash, but returns **0 (no overrun)** in zsh. The window becomes 22:00-24:00 only.
- With the default `00-06`, zsh reports an overrun for every time, as 15-02 saw.

So in zsh the quiet-hours check can miss a real overrun. `helper_facts` has the same fault. In zsh, `cat $files` gets one name made of two paths and prints `starts=0` and an empty pid. In bash, a log path with a space splits in two (I checked a folder named `sp ace`). Both times the result is silently empty: `cpu_s` null and 0 starts.
**Fix:** split in a way that works in both shells, and refuse other shells:
```bash
# top of lib.sh
[ -n "${BASH_VERSION:-}" ] || { echo "lib.sh needs bash" >&2; return 1 2>/dev/null || exit 1; }
# measure_gate / measure_overrun
_gate_overlaps "$now" "$minutes" "${qse% *}" "${qse#* }"
# helper_facts
cat -- "$1.1" "$1" 2>/dev/null | awk ...
```

**Fix status:** fixed in 974bd32. The scripts now work when zsh sources lib.sh; they do not refuse zsh. `measure_gate` and `measure_overrun` split with `"${qse% *}" "${qse#* }"`. `helper_facts` reads LOG.1 and LOG each with a quoted `cat` and a `[ -f ]` check (a missing LOG.1 does not fail under pipefail). `measure_root` finds the repo from `MEASURE_LIB_FILE` (`${BASH_SOURCE[0]:-$0}`, read while lib.sh is sourced), not from the current folder. New tests run under `zsh -f`, with a folder name with a space, and under `set -euo pipefail`.

### WR-05: The helper CPU added to the cold-ccache CPU G is only the CPU of the last helper, and only if it still lives

**File:** `scripts/measure/cmake-front.sh:743-757`, `scripts/measure/lib.sh:609-613`
**Issue:** profile.md says: "Its CPU G adds the CPU of the ccache storage helper to the slicecache arm". `helper_row_facts` reads `ps -o cputime` of the pid of the **last** `start:` line, and only when `kill -0` succeeds. The understated or wrong cases:
- A helper that started earlier in the build and exited (idle exit, or a restart: `starts` > 1).
- A last helper that already logged `exit:` before `row()`.
- A pid that the OS gave to another process after the helper exited. Then `ps` reads the CPU of an unrelated process.

`pair_verdict` then adds nothing for a null `cpu_s`, and the report shows a CPU G that is too small. The verdict uses the wall alone, so the stop decision is not affected. The number in the report is.
**Fix:**
- Read the CPU only when the last start has no later `exit:` line for that pid.
- Record `cpu_s` as null, not as a value, when `starts` > 1. Or log each helper's CPU in its `exit:` line (helper side) and add them.
- When starts > 1, mark the row: `helper.cpu_partial = true`.

**Fix status:** fixed in c75b68e and ade8f96 (requires human verification: the cmake-front.sh part is only checked with `bash -n`). `helper_facts` prints `last_exited`. The new `helper_cpu` (lib.sh) reads the CPU only when exactly one helper started, it logged no exit, it still lives, and the file name of its program (first word of `ps -o args=`) is ccache-storage-slicecache. `ps -o comm=` is not used: Linux cuts it to 15 characters (ade8f96). Else `cpu_s` is null and `helper.cpu_partial` is true. `pair_verdict` adds "the helper CPU is partial (not in G cpu)" to the pair line. Logging the CPU on the helper side is not done (out of scope: only scripts change).

### WR-06: Test gaps for the stop rule and for the pair path

**File:** `scripts/measure/test-lib.sh:247-325`
**Issue:** The tests pass. But some branches that decide whether a pair runs have no test:
- cold-ccache with wall "no gap" (stop) and with wall "repeats" (stop).
- cold-abseil with CPU and wall in different decisive classes (for example +12% and +1%, which must give cannot tell and pair 2).
- 3 pairs where one is incomplete (it counts toward 3, mean of the 2 usable, stop).
- `pair_copy` with the pair fields (`pair_n`, `pair_arm`, "pair incomplete" when only B exists, which is new behavior).
- `helper_facts` with the rotated `LOG.1`.

I ran the first three by hand and they are correct today. Without tests, a change to `band` or to the verdict branch can break the rule and no test fails.
**Fix:** add fixture rows for each case (the `row` helper in test-lib.sh is enough). Add a `pair_copy` test with a temp OUT file that checks the fields with `python3 -c`. Add a `helper_facts` test that writes `one.log.1` with older lines.

**Fix status:** fixed in ede4ab3 (tests only): cold-ccache "no gap" and "repeats", cold-abseil CPU +12% with wall +1%, 3 pairs with pair 2 incomplete, and `pair_copy` with only the reference row. The `pair_copy` fields test is also in the stub tests of WR-01 and WR-02. The `helper_facts` test with LOG.1 came with WR-04.

## Info

### IN-01: The printed G and its band can disagree at the band edges

**File:** `scripts/measure/lib.sh:584-594`
**Issue:** `band` uses the exact G, but `fmt` prints it with one decimal. A wall G of +9.96% prints as `+10.0% (cannot tell)`, and +5.04% prints as `+5.0% (cannot tell)` (I checked with `pair_verdict` on 109.96 against 100). The decision is right ("+10% or more"). But the line seems to contradict itself in a report.
**Fix:** print two decimals (`%+.2f%%`), or add a note that the band uses the value before it is rounded.

**Fix status:** fixed in 43358cb. `fmt` prints one decimal, or more decimals when the rounded number would fall in another band (+9.96% prints as "+9.96% (cannot tell)"). Two decimals only would still fail at +9.996%.

### IN-02: The "N usable" label does not match the values used when more than 3 pairs exist

**File:** `scripts/measure/lib.sh:641-643`
**Issue:** With 4 usable pairs (rows edited by hand, or FORCE), the line says `combined (4 usable, median)`, but `usable[:3]` takes the median of the first 3 only (7.0 instead of 7.5 in my check). `pair_run` never names pair 4, so this happens only with rows edited by hand.
**Fix:** print `min(k, 3)`, or make `pair_verdict` fail on more than 3 pair groups.

**Fix status:** fixed in 62d5a70. The label prints `min(k, 3)`.

### IN-03: `pair_verdict` joins rows by `pair_n` only

**File:** `scripts/measure/lib.sh:566-601`
**Issue:** The rows are not filtered by `pair_mode`. `arm.setdefault` keeps the **first** row of each arm. So two runs of the same `pair_n` in one file mix rows: an old row that is not valid, beside the new row of the other arm, gives "row not valid" for every later run. This can happen today only when a rows file is edited by hand (`pair_run` always names `counted + 1`).
**Fix:** skip rows whose `pair_mode` is not MODE, and fail (exit 1) when an arm occurs twice in one pair.

**Fix status:** fixed in 71deeac. Rows whose `pair_mode` is present and not MODE are skipped (fixture rows with no `pair_mode` stay). A pair with one arm two times makes `pair_verdict` exit 1.

### IN-04: The fault texts of the helper are scrubbed only of WORK and HOME, also in public rows

**File:** `scripts/measure/cmake-front.sh:1048-1053`
**Issue:** Public rows (sqlite, abseil) skip the "/Users/" refusal at line 1108. A helper fault text that holds a path outside WORK and HOME reaches the docs rows file unchanged, for example a TMPDIR socket under `/var/folders/...` or `/private/...`.
**Fix:** also replace `$T` and the physical form of WORK, or keep only the first words of each fault text.

**Fix status:** fixed in 9796821 (requires human verification: the cmake-front.sh part is only checked with `bash -n`). The new `fault_scrub` (lib.sh) changes WORK to `$WORK`, HOME (plain and physical) to `~`, and each other absolute path to `<path>`. `helper_row_facts` runs it.

### IN-05: The version check of stock sccache is written twice

**File:** `scripts/measure/profile.sh:415-417` (copy of `need_stock_abseil`, `profile.sh:227-232`)
**Issue:** `mode_pair_smoke` repeats the `SCCACHE_REF_BIN` check and the `sccache 0.21.0` check of `need_stock_abseil`, without the ABSEIL_COMMIT line. If the version pin changes, both places must change.
**Fix:** split the check into `need_stock_sccache` and call it from `need_stock_abseil` and from `mode_pair_smoke`.

**Fix status:** fixed in 4822a80. The check is `need_stock_sccache`; `need_stock_abseil` and `mode_pair_smoke` call it.

### IN-06: The helper finds no log after a reference step in the same call of cmake-front.sh

**File:** `scripts/measure/cmake-front.sh:745` (with `ccache_setup`, line 1608, and `helper_setup`, line 1727)
**Issue:** `helper_row_facts` looks for the log in `${XDG_STATE_HOME:-$WORK/state}`. The variable can be unset at that point. In one call such as `cmake-front.sh ccache-cold ccache-ref-cold ccache-warm`:
- `ccache_setup` (line 1608) unsets `XDG_STATE_HOME`, `CCACHE_REMOTE_STORAGE`, `CCACHE_REMOTE_ONLY` and `CCACHE_NOCOMPRESS`, and sets `CCACHE_DIR`.
- `helper_setup` then returns at once because `HELPER_READY=1` (line 1727), so it does not export these variables again.

The later helper step then runs without its remote storage, and the helper (if any) logs outside WORK. The row gets `starts=0` and `cpu_s` null. The fallback keeps `set -u` from failing, but it hides the problem. This is older behavior, not in the diff. `pair_run` runs each arm in its own call of cmake-front.sh, so the Phase 15 pairs are not affected.
**Fix:** split `helper_setup` into a part that runs once (`slicecache setup --ccache`) and a part that runs for each helper step (source `env.sh` again and export `CCACHE_DIR`, `CCACHE_CONFIGPATH` and `XDG_STATE_HOME`). Or refuse a call that has both helper steps and reference steps.

**Fix status:** fixed in b48e914 (requires human verification: only checked with `bash -n`, no build ran). `slicecache setup --ccache` and its checks run one time. Each helper step sources env.sh again and sets `CCACHE_BIN`, `CCACHE_DIR`, `CCACHE_CONFIGPATH` and `XDG_STATE_HOME`.

---

_Reviewed: 2026-12-31T07:11:18Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
