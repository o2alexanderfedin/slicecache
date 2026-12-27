---
phase: 11-measurement-and-profile
plan: 03
subsystem: measurement
tags: [sccache-fork, log-parser, profile, sample, cpu-split]
status: complete

requires:
  - phase: 11-measurement-and-profile (plan 11-01, same wave)
    provides: "stage record format version 1 (JSONL from SLICECACHE_TIMINGS); only the fixture lines are used here"
provides:
  - "Fork debug lines: Extracted outputs in, dep-info run took, file-names run took, hashing N externs took, hashing N source files took, dep-info reused (microseconds)"
  - "slicecache-measure profile-build: one JSON profile per build (CPU split, stage distributions for hit/miss/all, join counts, record check, optional sample split)"
affects: [11-05 harness, 11-06 report, 11-07 report]

actuals:
  tokens: 17743
  tasks: 3
  commits: 7
plan_head_before: f94e45df28f208ee0abd5b60d0f1ef0b7c50a23f
plan_head_after: 2064bf02fe92be7e9ca206497b12c9d3e6e0f24b

tech-stack:
  added: []
  patterns:
    - "Parser templates are the fork format strings; a test finds each one in the fork source"
    - "Profile output holds only fixed names and numbers; tests check that fixture names, keys and paths are absent"

key-files:
  created:
    - crates/slicecache-measure/src/build_profile.rs
    - crates/slicecache-measure/src/sample.rs
    - crates/slicecache-measure/tests/build_profile_cli.rs
  modified:
    - crates/slicecache-measure/src/lib.rs
    - crates/slicecache-measure/src/main.rs
    - third_party/sccache (pointer 2c5d2d4d -> 8e29192c)
    - third_party/sccache/src/util.rs
    - third_party/sccache/src/compiler/compiler.rs
    - third_party/sccache/src/compiler/rust.rs

key-decisions:
  - "Fork PR base is slicecache-linked (the branch that holds 2c5d2d4d), not slicecache as the plan says"
  - "A compile is the run of lines of one output name; a line from before the lookup opens a new compile when the open one had its lookup (old one closes) or already had that stage or its key line (overlap: both ambiguous)"
  - "A late cache-write or extract line goes to the oldest closed compile of the same name whose outcome fits"
  - "Timings given without stats make the profile not valid (reason 'records: no stats'); with no timings and no stats there is nothing to check"

requirements-completed: [MEAS-01, MEAS-03, MEAS-04]

coverage:
  - id: D1
    description: "Fork logs the extract time of a hit and the four Rust hash-key stages with microseconds"
    requirement: MEAS-04
    verification:
      - kind: unit
        ref: "cargo test --manifest-path third_party/sccache/Cargo.toml --no-default-features --locked --lib compiler::rust"
        status: pass
      - kind: unit
        ref: "crates/slicecache-measure/src/build_profile.rs#build_profile_every_template_is_in_the_fork_source"
        status: pass
  - id: D2
    description: "profile-build: log parser, record join, CPU split, record check, distributions"
    requirement: MEAS-01
    verification:
      - kind: unit
        ref: "cargo test -p slicecache-measure build_profile (20 tests)"
        status: pass
      - kind: integration
        ref: "cargo test -p slicecache-measure --test build_profile_cli (2 tests)"
        status: pass
  - id: D3
    description: "sample call graph split into regions and leaf kinds as sampled shares"
    requirement: MEAS-03
    verification:
      - kind: unit
        ref: "cargo test -p slicecache-measure sample (8 tests)"
        status: pass

duration: 20min
completed: 2026-12-26
---

# Phase 11 Plan 03: Stage log lines and profile-build Summary

**The fork now logs, with microseconds, the extract of a hit and the Rust dep-info run, file-names run, extern hashing and source hashing. The new `slicecache-measure profile-build` command turns the sccache log, the stage records, the time files, the stats and a `sample` file into one JSON profile. The profile has no names, keys or paths.**

## Performance

- Duration: about 20 min (20:13 to 20:33 local)
- Tasks: 3 of 3
- Files: 3 created, 2 changed here; 3 changed in the fork

## Accomplishments

- Fork commit `8e29192c` on `feature/stage-log-lines` adds `fmt_duration_as_micros` and these debug lines:
  - `[<out>]: Extracted outputs in <d>` in compiler.rs, on success and on error.
  - In rust.rs: `[<crate>]: dep-info run took <d>` (the rustc run only), `file-names run took <d>`, `hashing <n> externs took <d>`, `hashing <n> source files took <d>` and `dep-info reused`.
  - The cache key, the order of work and the behaviour do not change. The private `get_compiler_outputs` now takes the crate name, and its two tests were updated.
  - Fork PR: https://github.com/o2alexanderfedin/sccache/pull/8, not merged.
- `profile-build --log [--timings --build-time --server-time --server-own --client-times --stats --sample] --out` writes:
  - `{"v":1, "cpu", "compiles", "stages", "rust", "records", "valid", "invalid_reasons"}`, plus `"sample"` when a sample file is given.
  - The stages are the log stages `key`, `hit`, `miss`, `compile`, `artifact`, `cache_write`, `extract`, `dep_info`, `file_names`, `hash_externs` and `hash_sources`; the record stages `lookup`, `read`, `body`, `peer`, `write`, `sync`, `get_total` and `put_total`; and `other` (the `Cache hit in` time minus the record total of a hit, never below 0).
  - Each stage has the values n, sum_s, mean_ms, p50_ms, p90_ms and max_ms (nearest rank), for the groups `hit`, `miss` and `all`.
- Record check: hit and peer records must equal `stats.hits`, stored records must equal `stats.puts`, miss and error records must be at most `stats.misses`, and there must be no dropped line. Each rule that fails adds one reason.
- Sample split:
  - The tree depth comes from the column of the count.
  - Self samples go to the nearest matching ancestor region: `store_read`, `store_write`, `sync`, `index`, `key`, `extract`, `disk_cache` or `other`.
  - Leaf kinds: `decode`, `check`, `copy`, `io`, `crc`, `alloc` and `other`. `io` matches only the whole names `read` and `pread`, so `pthread` frames do not count as io. `decode` also counts the zstd `HUF_` and `FSE_` leaves. `free` matches only as a word in the name, so `freeze_list` is not `alloc`.
  - Wait leaves are idle samples and are not in the shares. The output has `"kind": "sampled shares"`.

## Task Commits

1. Task 1 (fork lines and submodule pointer): fork `8e29192c`, then here `0524461` (chore)
2. Task 2 (profile-build): `51c4ec8` (test, RED), `a85ec24` (feat, GREEN)
3. Task 3 (sample split): `a726698` (test, RED), `752bbd1` (feat, GREEN), `2064bf0` (fix: zstd `HUF_`/`FSE_` leaves count as decode; `free` matches as a word)
4. Summary: `b8a5121`, updated after the fix

## TDD Gate Compliance

- Task 2: in RED, the 19 unit tests failed on `todo!()` stubs (commit `51c4ec8`). In GREEN, all 19 tests pass, and the 2 CLI tests also pass.
- Task 3: in RED, the 7 tests failed (commit `a726698`). In GREEN, all 7 pass. The fix commit added 1 more test.
- No refactor commit was needed.

## Tests Run

- Fork: `cargo build --manifest-path third_party/sccache/Cargo.toml --no-default-features --locked` passes. The 6 warnings it gives were there before this change.
- Fork: `cargo test ... --lib compiler::rust` gives 67 passed, `test_get_compiler_outputs*` included.
- Fork: `cargo fmt -- --check` is clean.
- `cargo test -p slicecache-measure` passes: 70 lib tests, and all integration tests (with `build_profile_cli`: 2).
- `cargo clippy -p slicecache-measure --all-targets -- -D warnings` is clean.
- I also ran `profile-build --sample` by hand on a real `sample` file of a Python process with threads. The parse is correct: 821 busy and 1642 idle samples. The file is not in the repository.
- All cargo runs used `RUSTC_WRAPPER=`, `CARGO_BUILD_JOBS=4` and `nice -n 15`. There was no timed build.

## Deviations from Plan

1. **Fork PR base branch:** The plan says `--base slicecache`. The PR goes into `slicecache-linked` because the orchestrator asked for it, and `slicecache-linked` is the only remote branch that holds the old submodule commit 2c5d2d4d.
2. **`get_compiler_outputs` signature:** The fork function now takes a `crate_name` parameter, so its log line can have the crate prefix. The function is private, and its two tests were updated. Nothing that `crates/slicecache` uses was changed.
3. **`--sample` added in Task 3, not Task 2:** The CLI flag and the `Inputs.sample` field were added together with the code that uses them. The final CLI is the same as the plan's CLI.
4. **Extra output fields:** These fields help the harness and the reports:
   - `cpu.wall_s` (`real` from the build time file) and `cpu.client_files`
   - `compiles.count`
   - `records.by_outcome` is split into `get` and `put`, because `error` is an outcome of both
   - the sample has top-level `kinds`
5. **More `decode` leaves:** zstd does much of its decode work in its `HUF_` and `FSE_` functions. Without them, `decode` would be too low for MEAS-03, so they count as `decode` (commit `2064bf0`).
6. **Join and compile rules that the plan does not define:**
   - A record joins at most one compile: the first compile with that key that has no record of the same op yet, else the last one.
   - A record that matches only an ambiguous compile counts as `unjoined_records`.
   - `compiles.joined` counts the compiles that have one or more joined records.
   - A late cache-write or extract line goes to the oldest closed compile with that name whose outcome fits. If there is none, the line counts only in `all`.

## Known Limits

- `-p slicecache` was not built with the new fork pointer here (plan 11-01 changes that crate in the same wave). Plan 11-05 builds it.
- If a compile has its key line but no hit or miss line (a process error, `Cache none`, a timeout), the next compile with the same name is marked ambiguous. The log has no way to separate this from a real overlap. This changes only the join, not the stage sums.

## Threat Flags

None. The output has only fixed names and numbers, and tests check this (T-11-07). The fork lines only read the clock and log (T-11-08). The fork commit was pushed before the pointer commit (T-11-09). No dependency was added (T-11-SC).

## Self-Check: PASSED

- The new files exist: build_profile.rs, sample.rs and tests/build_profile_cli.rs.
- Commits 0524461, 51c4ec8, a85ec24, a726698, 752bbd1, b8a5121 and 2064bf0 are on the branch. Fork commit 8e29192c is on `origin/feature/stage-log-lines`, and fork PR #8 is open.
