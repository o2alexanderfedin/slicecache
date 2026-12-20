---
phase: 01-aged-cache-dedup-measurement
reviewed: 2026-12-18T00:00:00Z
depth: standard
files_reviewed: 18
files_reviewed_list:
  - crates/slicecache-measure/src/main.rs
  - crates/slicecache-measure/src/lib.rs
  - crates/slicecache-measure/src/cache.rs
  - crates/slicecache-measure/src/entry.rs
  - crates/slicecache-measure/src/store.rs
  - crates/slicecache-measure/src/packs.rs
  - crates/slicecache-measure/src/account.rs
  - crates/slicecache-measure/src/compare.rs
  - crates/slicecache-measure/tests/ingest_roundtrip.rs
  - crates/slicecache-measure/tests/compare_cli.rs
  - crates/slicecache-measure/Cargo.toml
  - Cargo.toml
  - .github/workflows/rust.yml
  - scripts/measure/lib.sh
  - scripts/measure/fill-sccache.sh
  - scripts/measure/determinism.sh
  - scripts/measure/run-matrix.sh
  - scripts/measure/render-tables.sh
findings:
  critical: 0
  warning: 6
  info: 5
  total: 11
  necessity: 0
status: issues_found
---

# Phase 1: Code Review Report

**Reviewed:** 2026-12-18
**Depth:** standard
**Files Reviewed:** 18
**Status:** issues_found

## Summary

I read all 18 files in full. `cargo clippy --workspace --all-targets --locked -- -D warnings` is clean. shellcheck is not installed, so the shell scripts were reviewed by hand only. I also checked the published `matrix.json` for internal consistency. All 13 runs have `identities_ok` true, one `tool_tree`, `tool_dirty` false and one `input_digest` per cache. I found no home paths in `docs/measurements`.

I found no defect that makes a published number wrong, and no path that modifies the aged cache.

- The Rust accounting chain is internally consistent. Identity failures are fatal, and the JSON is written before the bail.
- `check_store_path` and `resolve` fail closed. A `..` tail, a missing ancestor and symlinks into the cache all end in an error.
- The shell `rm` guards also fail closed. `safe_rm_under_root` resolves the target and requires a strict descendant of the data root. It then refuses anything inside the aged cache, and it never deletes an unresolved symlink target.
- No script ever starts a server on port 4226 or with the aged cache as its directory.

The findings below are guard gaps and robustness problems around that core. None of them is a BLOCKER. Two of them (WR-01 and WR-02) weaken the stated safety properties and should be fixed first.

No necessity findings. The rubric was read at `$HOME/.claude/gsd-core/references/necessity-review.md`.

## Warnings

### WR-01: `--json` output path is not guarded against the read-only cache

**File:** `crates/slicecache-measure/src/main.rs:79` and `:106`
**Issue:** `ingest` guards `--store` with `check_store_path`, but `--json` is written with a plain `std::fs::write`. `compare` has no guard for either `--json` or the two input dirs. A `--json` path inside `--cache`, `--a` or `--b` writes a new file into the read-only aged cache. The project's safety rule is that nothing under the aged cache may change. The scripts pass safe paths, but the tool itself does not enforce the rule. An `--json` path that exists as a directory, or whose parent is missing, fails only after the whole ingest. See IN-03.
**Fix:** Reuse the resolver from `store.rs`. Refuse a json path that equals or lies inside a cache dir, and check the parent directory before the long run.
```rust
// store.rs
pub fn check_output_path(inputs: &[&Path], out: &Path) -> Result<()> {
    let out_real = resolve(out)?;
    for dir in inputs {
        let real = dir.canonicalize().with_context(|| format!("resolve {}", dir.display()))?;
        if out_real.starts_with(&real) {
            bail!("--json {} lies inside the read-only directory {}", out.display(), dir.display());
        }
    }
    Ok(())
}
// main.rs: call it first in both Ingest and Compare arms, before any work.
```

### WR-02: `server_location_ok` accepts a substring match, so the "wrong directory" guard can pass for a prefix path

**File:** `scripts/measure/lib.sh:155-158`
**Issue:** `case "$loc" in *"$dir"*)` is the check that the running sccache server writes to the intended cache (Pitfall 3). It is a substring test against a string such as `Local disk: "/…/sccache-fill-old"`. A server that was started with a directory whose path merely begins with the intended one passes. For example, `.../sccache-fill` matches `.../sccache-fill-old`, and `.../det/cache-a` matches `.../det/cache-a2`. The guard exists to fail closed, but this makes it fail open for prefix-sharing paths. A leftover server on port 4297, 4301 or 4302 from an earlier run with a prefix-sharing `--name` would pass.
**Fix:** Match the dir with its closing quote, or compare the extracted path exactly.
```bash
case "$loc" in
  *"\"$dir\""*) ;;      # sccache prints: Local disk: "<dir>"
  *) return 1 ;;
esac
```

### WR-03: Resume path never checks that the cache still matches the TSV

**File:** `scripts/measure/fill-sccache.sh:128-142`
**Issue:** The cold start refuses a non-empty cache without a TSV (line 144). The resume branch does the reverse check on nothing. If `fill.tsv` has N rows with rc 0 but `$CACHE` was deleted, emptied or replaced, the run continues from step N+1 with a cache that lacks the earlier steps' entries. The result is a "fresh" cache that does not hold a 20-commit fill. `run-matrix.sh` accepts it, because it only checks `steps | length == 20` and `rc == 0` in the summary. That would put a wrong fresh-cache number into the published report.
**Fix:** On resume with `DONE > 0`, require a non-empty cache whose file count is at least the `files_after` of the last kept row.
```bash
if [ "$DONE" -gt 0 ]; then
  want="$(awk -F'\t' -v n="$((DONE + 1))" 'NR == n {print $5}' "$TSV")"
  have="$(jq -r '.files' <<<"$(plain_size "$CACHE")")"
  [ "$have" -ge "$want" ] || die "cache has $have files, but step $DONE ended with $want; refusing to resume"
fi
```

### WR-04: Disk-space guard misses the aged snapshot and counts only in-flight cells it has already launched

**File:** `scripts/measure/run-matrix.sh:105-120` and `:191-192`
**Issue:** `MIN_FREE_KIB` is checked only in the cell loop. `take_snapshot` runs earlier. If `$ROOT` is on a different APFS volume than the aged cache, `cp -c` fails and the code silently falls back to a full `cp -Rp`, with no free-space check. The aged cache is about 9 GB here, but the script header and the `EXPECTED_CACHE_SIZE` guard allow 50 GB. In the loop, the 20 GiB check runs once per launch. With `--jobs 4` the four stores can together exceed the space that was free at each launch. The check also treats the free space as constant between launches.
**Fix:** Check free space against `plain_size` of the source before the copy fallback. In the loop, compute the free space needed for the jobs already running, or at least raise the margin when `JOBS > 1`.
```bash
need_kib=$(( $(jq -r '.allocated_bytes' <<<"$before") / 1024 + MIN_FREE_KIB ))
[ "$(df -k "$ROOT" | awk 'NR==2{print $4}')" -ge "$need_kib" ] || die "not enough space for a full copy of the aged cache"
```

### WR-05: CI workflow has no job timeout, no concurrency control and tag-pinned actions

**File:** `.github/workflows/rust.yml:17-21`
**Issue:** The job has no `timeout-minutes`, so a hung test (the integration tests spawn the binary) runs for the 6-hour default. There is no `concurrency` group with `cancel-in-progress`, so every push to a PR branch queues another full run. `actions/checkout@v4` is a mutable tag, not a commit SHA. The `rust-toolchain.toml` pin of 1.100.1 is respected, so the extra `rustup toolchain install` step only warms the toolchain.
**Fix:**
```yaml
concurrency:
  group: rust-${{ github.ref }}
  cancel-in-progress: true
jobs:
  rust:
    timeout-minutes: 20
    steps:
      - uses: actions/checkout@<full-sha>   # v4
```

### WR-06: Decoder caps do not bound total memory for a damaged or crafted entry

**File:** `crates/slicecache-measure/src/entry.rs:16-32`, `:68-114` and `:154-185`
**Issue:** The module doc says the caps keep a crafted entry "from using all memory", but the caps are per member. The defaults are 1 GiB per member and 4096 members. `read_members` keeps every member's stored bytes in a `Vec` at once. `decode_entry_with` then builds the whole repacked zip in memory while it decodes. The highest memory use for one entry is therefore far above the per-member cap. In decoded mode `account::ingest_file` also holds the original bytes, the repacked body and the `read_members` copy made by `canonical_digest` at the same time. The aged cache is the user's own, so this is a robustness problem and not an exploit. It can still make a run on an odd entry fail with an out-of-memory kill instead of a counted `decode_failed`.
**Fix:** Add a total cap (for example `max_entry_decoded: u64`) to `Limits`. Sum `file.size()` in `read_members` before reading and the decoded lengths in `decode_entry_with`. Fail with the same "limit" error. Record the cap in the JSON through the existing `decode_limits` field.

## Info

### IN-01: Published timing and RSS columns mix different parallelism and are not labelled

**File:** `scripts/measure/run-matrix.sh:176-179` and `scripts/measure/render-tables.sh:108`
**Issue:** The matrix shows `parallel_jobs` 4 for the fresh runs and 2 for the aged runs. `max RSS MiB` and `seconds` are measured while other ingests run on the same machine. `render-tables.sh` prints these two columns in the "sizes" tables without the job count, so the fresh and aged figures look comparable. The size and dedup numbers are not affected.
**Fix:** Add a `jobs` column to the sizes table, or a note under the table that wall time and RSS depend on the number of parallel jobs.

### IN-02: The cache walk silently skips symlinks and trusts the read length over the stat length

**File:** `crates/slicecache-measure/src/cache.rs:67-82` and `crates/slicecache-measure/src/account.rs:403-408`
**Issue:** A symlink in the cache is neither a dir nor a file, so it is skipped without being counted in `skipped`. `orig_bytes` uses `bytes.len()` from the read, while `CacheFile.len` from `stat` is never compared with it. `plain_size` in the shell uses `find -type f`, which also ignores symlinks, so the two sources agree. If a cache ever holds symlinks or a file that changes while it is read, `orig_bytes` can differ from `du` with no signal.
**Fix:** Count symlinks in `skipped` (or fail on them) and add `ensure!(bytes.len() as u64 == file.len)` in `ingest_file`.

### IN-03: `--check-reencode` is silently ignored in raw mode, and the JSON write happens only at the very end

**File:** `crates/slicecache-measure/src/main.rs:36-42` and `crates/slicecache-measure/src/account.rs:318`
**Issue:** `--check-reencode` with `--mode raw` is accepted and produces `reencode: null`. A script that passes the flag by mistake gets no signal. `--zstd-level` is also passed unvalidated to the store. The JSON path is checked only when it is written, after a possibly long ingest. See WR-01 for the safety side of this.
**Fix:** Use `#[arg(long, requires = ...)]` or bail early when `check_reencode && mode == Raw`. Check the `--json` parent directory before the run.

### IN-04: Kept results and the published `runs/` directory are not tied to the current cell set

**File:** `scripts/measure/run-matrix.sh:74-76`, `:187-190` and `:233`
**Issue:** A cell is kept when its result file has `identities_ok == true`, whatever the profile table or tool version was when it ran. The gate catches different `tool_tree`, `input_digest`, file counts and `tool_dirty`. It does not catch a stale run file. `jq -s ... "$PUBLISH"/runs/*.json` merges every file in `runs/`. A run left from an earlier, different cell list would enter `matrix.json`. `render-tables.sh` would reject a mixed input digest, but not an extra cell with the same digest.
**Fix:** Clear `$PUBLISH/runs` of files whose `run_id` is not in `$IDS` before the merge, or merge only `$IDS`.

### IN-05: Scripts have small robustness gaps

**File:** `scripts/measure/run-matrix.sh:210-220`, `:195-200` and `scripts/measure/fill-sccache.sh:76-77`
**Issue:**
- `$FILES`, `$IDS` and `$ROOT` are expanded unquoted. A data root with a space breaks the gate and the merge.
- No trap stops the background `ingest` jobs when the script is interrupted. They keep writing to their stores, and the next run deletes those stores.
- The scripts do not check that `jq`, `perl`, `git` and `stat -f` (BSD) exist. They fail with a bare error.
- `git rev-parse "v2.7.0^{tree}"` fails the whole script without a message when the tag is missing in the source repo.
**Fix:** Build the file list as a bash array. Add `trap 'kill $(jobs -p) 2>/dev/null' INT TERM`. Add a `need jq perl git` check in `lib.sh`. Add `|| die "tag v2.7.0 missing in $SOURCE"` to the tag lookup.

---

_Reviewed: 2026-12-18_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
