# Phase 16: Direct Mode by Default and Speed Matrix - Research

**Researched:** 2026-12-31
**Domain:** C/C++ direct mode (sccache fork), settings, measurement harness (`scripts/measure`)
**Confidence:** HIGH for code facts and harness behavior (read this session); MEDIUM for build minutes (from earlier rows at other loads); LOW for the direct-mode coverage on clang2rust and the DIR-08 margin (not measured yet)

No build ran for this research.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Orchestrator decisions (all reversible technical choices)

- **D1 Verify first.** Run the verify mode of direct mode (DIR-05; Phase 13 docs and code: `crates/slicecache` direct mode, `SLICECACHE_DIRECT_MODE` and `SLICECACHE_VERIFY_DIRECT`, config keys `direct_mode` and `verify_direct`) on full builds of abseil, SQLite and clang2rust. Each mismatch gets a test and a root-cause fix before the default changes. clang2rust: only a clone in a tmp folder (`~/projects/clang2rust` is read-only: no build and no write in it). Public docs hold only totals, ratios, times and the labels c1 to c4: no file names, paths, hashes or logs of the private project.
- **D2 One measurement session.** One session serves the verify runs, DIR-08 and the matrix rows where it can. The measurement budget is minimal. Timed builds run only through `measure_gate`, never from 00:00 to 06:00, at `-j 4` and nice 15, A/B in turn with the load recorded. Never use the user's installed slicecache, store, config or port 4226. Each arm has its own sandbox. No arm uses a ccache sloppiness option or another setting that is not the default.
- **D3 DIR-08.** abseil with a full cache (warm): slicecache CPU is at most stock sccache CPU plus 10%. Use the Phase 15 pair driver and its stop-rule style (up to 3 pairs, orders ab and ba).
- **D4 Default switch.** Direct mode goes on by default only after zero mismatches. The switch still turns it off. With direct mode on, the result keys differ (review 13 IN-01), so the release notes must say that every machine of a group changes at the same time.
- **D5 Matrix rows.** abseil, SQLite, clang2rust and SliceFS: direct mode and lazy puts at default settings, against stock ccache 4.14.3 and stock sccache 0.21.0 (the binary in `$HOME/slicecache-measure/profile-15/stock`, built with rustc 1.101.0). The rows pass the Phase 11 row rules. The README performance part stays minimal (few small tables, default settings).
- **D6 Reuse the Phase 15 harness** (`scripts/measure`: `profile.sh`, `lib.sh` `pair_verdict`, `cmake-front.sh`, `rust-matrix.sh`, the matrix steps). No new tools.

#### Decided autonomously (each follows from D1 to D6)

- **D7 Stock arms out of the box.** Every stock ccache and stock sccache arm of this phase, including the DIR-08 pairs, runs with `REF_DEFAULT=1`. Reason: without it, `cmake-front.sh` copies the owner's ccache `sloppiness` into the reference config and sets `base_dir`, `max_size`, `SCCACHE_BASEDIRS`, a cache size and the map flag. That breaks D2 and D5. The SliceFS stock arm uses the `sccache-default` arm of `rust-matrix.sh`.
- **D8 Harness knobs for direct and verify.** The scripts remove every `SLICECACHE_*` variable and start from an empty `config.toml`, so a run cannot set direct or verify mode today. Add one variable for each, read before the scrub (as `EXTRA_ROOTS` is), that writes `direct_mode` and `verify_direct` into the sandbox `config.toml`. Each row records both values. A row made with verify on is never a matrix row or a DIR-08 row.
- **D9 What "zero mismatches" means.** For each project, a fill (cold, direct mode on) and then one warm build with verify on. Verify passes when `verify_mismatches` is 0, `verify_checks` is about the number of direct entries of the fill (a verify run that checks nothing proves nothing), and each `verify_failed` and `direct_remove_failed` above 0 is read and explained. The warning lines need `SCCACHE_LOG` with `warn`, so verify runs use profile mode (`PROFILE=1`). For clang2rust the log stays in the private folder; a fix gets a synthetic test with no private text.
- **D10 DIR-08 rule.** A new pair mode for warm abseil in `lib.sh` (`pair_verdict`) and `profile.sh`, with cases in `test-lib.sh`. Its rule goes into `docs/measurements/profile.md` before the first timed build. The rule is one-sided, and a stop rule in the Phase 15 style decides when to stop (at most 3 pairs). The limit is +10.0%: after the last pair, DIR-08 is met when the combined G for CPU is at most +10.0%. Wall time is reported, not rated.
- **D11 Release notes.** The text uses the "Before you upgrade" form of v0.7.0: the C/C++ cache starts empty one time; switch all machines of a group at the same time (or set `direct_mode = false` on all of them); restart running sccache servers so that they read the new default.

### Claude's Discretion

- The order of the default switch and the measurements (switch commit first and one binary for all runs, or verify on today's binary with the setting by hand, then a new binary for the rows). The research recommends one binary built from the switch commit; see 16-RESEARCH.md.
- The clang2rust build variant (`C2R_TESTS=OFF`, 377 compiles, or `ON`, 1,141 compiles) and its expected minutes. The research recommends `OFF` because of the build budget and the quiet hours.
- Whether a `folder` step with verify on is added (it checks direct entries against a second tree, where a mismatch is more likely than in an unchanged rebuild).
- The stop bands of the DIR-08 rule before the last pair. The research proposes: stop with "met" at a combined G for CPU of at most +5.0%, stop with "not met" at +15.0% or more, else the next pair.
- `WARM_RUNS=1` for every warm, verify-warm and stock-warm call (the script defaults are 3 for abseil and 2 for clang2rust).
- Names of the new knobs, row fields and pair mode; the test layout. Follow the patterns of Phases 11, 12 and 15.

### Deferred Ideas (OUT OF SCOPE)

- Manifests shared with peers: Phase 17 (PEER-04).
- Two folders that keep overwriting each other's direct entry (`extra_roots`, generated headers in a build folder outside the project). 13-CONTEXT deferred it to Phase 16. It costs hits and never gives a wrong object, so it does not block the default switch, and D1 to D6 do not ask for it. It gets a GitHub issue; a later phase fixes it if the matrix or the owner's builds show the cost.
- Issue #155 (`.incbin` in normal mode gives a stale object): a separate bug with its own issue; direct mode already refuses `.incbin`.
- Rust direct mode and RUST-03.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| DIR-02 | Direct mode is behind a switch and off by default until DIR-05 shows zero mismatches on the owner's builds (abseil, SQLite, clang2rust); then it is on by default | "Verify runs" (how to run, where results show, what counts as proof); "The default switch" (code, tests, docs, release notes) |
| DIR-08 | On abseil with a full cache, slicecache CPU is at most stock sccache's CPU plus 10% | "DIR-08 pairs" (new pair mode, rule, fills, expected margin) |
| MEAS-05 | The speed matrix gets direct-mode and lazy-put rows for abseil, SQLite, clang2rust and SliceFS against stock ccache and sccache at default settings, with CPU and wall time | "Matrix rows" (steps per project, `REF_DEFAULT=1`, `default-warm`, row rules, privacy, README) |
</phase_requirements>

## Project Constraints (from CLAUDE.md)

- Rust; each part is a trait injected at one composition root; no globals and no static state. The default switch must stay a value read in `config.rs` and passed through `sccache_main.rs`.
- Tests use in-memory parts and a virtual clock where they can; tests wait on state, never on time (Phase 13 pattern).
- git-flow: feature branch into `develop` by PR. The branch is `feature/phase-16-direct-default-matrix`.
- GSD workflow: edits through GSD commands.
- From the owner's memory notes: dogfood early; cap build parallelism (`-j 4`, at most `-j 8` under nice 15); run only the builds a plan needs (no extra repeat passes); timed builds start at any load, fairness comes from A/B order and the recorded load; every failing test gets a root-cause fix (no "flake"); added test load at most 32 `yes` processes; README perf stays minimal; never wait with a loop that matches itself (`pgrep -f`); ccache: AI must not submit PRs or issues to ccache.

## Summary

Phase 13 left verify mode complete: with `direct_mode` and `verify_direct` on, every found direct entry is checked against the preprocessor, a wrong entry is removed and counted, and the server logs a warning with the source, both keys and a likely reason. The counts are already in every slicecache row of `cmake-front.sh`, because the row stores the whole `slicecache stats --json` object. What is missing is a way to turn the two settings on in a measurement run: `cmake-front.sh` and `rust-matrix.sh` remove every `SLICECACHE_*` variable and write an empty `config.toml`. So the first harness change is two knobs that write `direct_mode` and `verify_direct` into the sandbox config. All rows measured until now (matrix of 2026-12-24, Phases 11 and 15) ran with direct mode off.

The matrix rows must be at default settings. The "best setup" of the 2026-12-24 matrix does not qualify: the stock ccache arm copied the owner's `sloppiness`, and both stock arms had `base_dir`/`SCCACHE_BASEDIRS`, a cache size and the map flag. `REF_DEFAULT=1` already gives both stock arms out of the box, and its warm steps work (only their setup branches look at it). `rust-matrix.sh` has `default-cold` and `default-folder` but no `default-warm`; the fix is one word in the step `case`. DIR-08 needs a new pair mode: `pair_verdict` accepts only the four cold modes and its bands are two-sided; a warm pair also needs both caches filled first.

The default switch itself is small: `switch()` in `config.rs` hard-codes `unwrap_or(false)` and is shared by `verify_direct`, so it needs a default argument. Three config unit tests, the `SETTINGS` text, `docs/setup.md`, `docs/cpp.md`, the README and three integration tests assume "off". Direct gets and puts go through the same engine as result entries, so engine `hits`, `misses` and `puts` change in every C/C++ test sandbox when the default changes. Follow the Phase 12 pattern: pin `SLICECACHE_DIRECT_MODE=false` in `CppSandbox::command`, and add one test of the real default.

**Primary recommendation:** Build one release binary from the default-switch commit, run per project (SQLite, abseil, SliceFS, clang2rust last) slicecache cold (matrix row and fill) then warm with verify (proof, not a row) then the stock arms (`REF_DEFAULT=1`) and the warm rows; on abseil the warm rows are pair 1 of the new DIR-08 mode. A mismatch stops the session; it gets a red-first test and a fix, and only the slicecache rows run again with the new binary.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Default value of `direct_mode` | Settings (`crates/slicecache/src/config.rs`) | Composition root (`sccache_main.rs`) | One place reads flags, env and file; the root passes `DirectMode { on, verify }` to the fork |
| Verify check and mismatch log | sccache fork (`third_party/sccache/src/compiler/c.rs`) | Storage adapter (`slicecache-sccache`) | The fork owns the compile path; the adapter removes the entry and counts |
| Verify counts | Daemon stats (`slicecache stats --json`) | `cmake-front.sh` rows | Already in each row (`r["slicecache"]`) |
| Direct and verify knobs of a run | Harness (`cmake-front.sh`, `rust-matrix.sh`) | Sandbox `config.toml` | The scripts scrub the environment, so the config file carries the setting |
| Pair order, gate, stop rule | `profile.sh` + `lib.sh` | `test-lib.sh` | Phase 15 driver; one new mode |
| Public rows and tables | `docs/measurements/matrix/*`, `README.md` | `lib.sh` `privacy_scan` | clang2rust rows pass the privacy scan before they go public |

## Standard Stack

No new library and no new tool. Everything is in the repo or on the Mac.

| Component | Version | Purpose | Evidence |
|-----------|---------|---------|----------|
| slicecache (fork sccache, slicecache, slicecache-measure) | 0.7.0 + Phase 16 commits; new release build | The slicecache arm | Phase 15 used `89b2258` [VERIFIED: `$HOME/slicecache-measure/profile-15/bin.env`: `BIN_COMMIT=89b225835b14adfbc77e5765c4414f10955aa276`] |
| Stock sccache | 0.21.0, rustc 1.101.0 | Reference arm | `SCCACHE_REF_BIN=/Users/alexanderfedin/slicecache-measure/profile-15/stock/sccache-0.21.0/target/release/sccache`; `--version` prints `sccache 0.21.0` (probed). Use this file, not `stock/sccache-0.21.0-rustc-1.95.0-nightly` beside it [VERIFIED: bin.env and 15-03-SUMMARY "Stock sccache rebuild"] |
| Stock ccache | 4.14.3 | Reference arm | `~/.local/bin/ccache`, `ccache version 4.14.3` (probed) |
| rustc | 1.101.0 | Build of slicecache and of SliceFS rows | `rust-toolchain.toml` `channel = "1.101.0"`; `~/.cargo/bin/rustc --version` = `rustc 1.101.0 (4fe83d837 2026-12-22)` (probed; `rustc` is not on the PATH of a plain shell, use `~/.cargo/bin`) |
| Apple clang | 21.0.0 | abseil, SQLite | probed |
| LLVM clang | 22.1.4 at `~/.local/opt/llvm-22.1.4` | clang2rust | `cmake-front.sh` `LLVM=${LLVM:-$HOME/.local/opt/llvm-22.1.4}` (grep) and `clang++ --version` (probed) |
| CMake / Ninja / make | 4.4.4 / 1.13.2 / GNU Make 3.81 | Builds | probed |

## Package Legitimacy Audit

Not applicable: this phase installs no external package. Stock sccache 0.21.0 is the existing offline build of the crates.io package from Phase 15; ccache 4.14.3 is already installed.

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Architecture Patterns

### Session flow

```
 code commits (untimed)                     one release build (untimed, gated by measure_overrun)
 ─ default switch + tests                   ─ $HOME/slicecache-measure/profile-16/target, bin.env
 ─ harness knobs, default-warm, pair mode             │
 ─ profile.md rules (before any timed build)          ▼
                                     tiny smoke of the new knobs and mode (counts in budget)
                                                       │
            ┌──────────────── per project: SQLite → abseil → SliceFS → clang2rust ────────────────┐
            │  slicecache cold (default settings)  ── matrix cold row + direct-entry fill          │
            │        │  (C/C++ only)                                                              │
            │        ▼                                                                            │
            │  slicecache warm, VERIFY on, PROFILE=1 ── verify proof (not a row)                  │
            │        │                                                                            │
            │   mismatch? ──yes──► STOP: private log → synthetic red test → fix → new binary ─┐   │
            │        │ no                              (rerun only slicecache rows)           │   │
            │        ▼                                                                       ◄┘   │
            │  stock sccache cold, stock ccache cold (REF_DEFAULT=1) ── matrix cold rows          │
            │        ▼                                                                            │
            │  warm rows: slicecache, stock sccache, stock ccache                                 │
            │   abseil: slicecache + stock sccache warm = DIR-08 pair 1 (pair mode, ab);          │
            │           pairs 2 and 3 only if the rule names them                                 │
            └────────────────────────────────────────────────────────────────────────────────────┘
                                                       │
                                     zero mismatches on all three C/C++ projects
                                                       ▼
                  merge the switch (PR into develop), matrix docs, README table, release-note text
```

### Pattern 1: Verify runs (DIR-02 proof)

**What:** A fill with direct mode on, then one warm rebuild with verify on.
**How today's code reports a mismatch:**
- Counts, per server since its start, in `slicecache stats --json`: `verify_checks`, `verify_mismatches`, `verify_failed`, `direct_remove_failed`, `direct_puts`, `direct_dropped`, `direct_hits`, `direct_misses_*` and the map `direct_not_allowed` [VERIFIED: `crates/slicecache-api/src/lib.rs:519-566`: `pub direct_puts: u64`, `pub direct_dropped: u64`, `pub direct_remove_failed: u64`, `pub direct_hits: u64`, `pub direct_misses_no_entry`, `pub direct_misses_changed`, `pub direct_misses_not_allowed`, `pub direct_misses_fault`, `pub direct_not_allowed: BTreeMap<String, u64>`, `pub verify_checks: u64`, `pub verify_mismatches: u64`, `pub verify_failed: u64`]. `cmake-front.sh` copies the whole object into each slicecache row as `slicecache` (`s = load("slicecache.json")`, `r["slicecache"] = s`, read this session with `sed`; tag [ASSUMED] for the exact line).
- The warning line, at `warn` level [VERIFIED: `third_party/sccache/src/compiler/c.rs:1049-1056`: `"Direct mode verify: {}: the entry gives the result {}, the preprocessor gives {}; the entry is removed. Likely reason: {reason}"`, then `storage.remove_preprocessor_cache_entry(&verify.direct_key);` and `DirectOutcome::VerifyMismatch`]. A failed check logs `"Direct mode verify: {}: {} changed during the compile, so the check failed; the entry stays"` (c.rs:1029-1033, read with `sed`).
- The fork logs nothing when `SCCACHE_LOG` is not set (`if env::var(LOGGING_ENV).is_ok()` in `third_party/sccache/src/lib.rs:153`, read with `sed`). `cmake-front.sh` sets `SCCACHE_LOG=$PROFILE_LOG` (default `warn,sccache::compiler=debug,sccache::server=debug`) only when `PROFILE=1`, and the server log goes to `RAW/server.log` (`WORK/private/raw/...` for clang2rust, `PUBLIC=0`). So **run verify with `PROFILE=1`**; `SAMPLE_SECS=0` is enough.
- `grep -c 'Direct mode verify:' RAW/server.log` and the counts must agree: mismatch lines = `verify_mismatches`, "changed during the compile" lines = `verify_failed` minus failed preprocessor runs.

**Acceptance per project (D9):**
- `verify_mismatches == 0`.
- `verify_checks` is close to `direct_puts` of the fill (each fill compile that wrote an entry is found and checked once). A large gap means the verify run proves little: read `direct_misses_changed`, `direct_misses_no_entry` and `direct_dropped`.
- `verify_failed` and `direct_remove_failed`: each one above 0 is read in the log and explained.
- Report `direct_not_allowed` per rule (public for abseil and SQLite; for clang2rust only rule names and counts are public, which are not private text).

**What a verify run cannot show:** an unchanged rebuild in the same tree rarely has a mismatch, because every input is the same. The cases where the entry model can be wrong (a new header that shadows, a probe answer that changes, another tree) need a change between fill and check. The cheapest extra check is the existing `folder` step (a git worktree of the same commit) with verify on: abseil about 1 to 2 min, SQLite under 1 min, clang2rust about 3 to 5 min (estimates from the 2026-12-24 folder rows and 2026-12-25 clang2rust rows). The `series` step (later commits) checks changed headers but costs more (it compiles the changed files). Recommendation: add `folder` with verify on for all three projects; skip `series`.

### Pattern 2: The default switch (DIR-02)

**Code today** [VERIFIED: `crates/slicecache/src/config.rs:660-679`]:
```rust
        direct_mode: switch(DIRECT_MODE, std::env::var_os(DIRECT_MODE), file.direct_mode)?,
        verify_direct: switch(
            VERIFY_DIRECT,
            std::env::var_os(VERIFY_DIRECT),
            file.verify_direct,
        )?,
...
fn switch(name: &str, variable: Option<OsString>, file: Option<bool>) -> Result<bool> {
    match variable.as_ref().and_then(|value| value.to_str()) {
        _ if variable.as_ref().is_none_or(|value| value.is_empty()) => Ok(file.unwrap_or(false)),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => bail!("the variable {name} must be true or false, not {variable:?}"),
    }
}
```
The composition root [VERIFIED: `crates/slicecache/src/sccache_main.rs:405-411`]:
```rust
    // Off when the settings cannot be read: then the cache does not open either.
    let on = config.as_ref().is_some_and(|config| config.direct_mode);
    // Verify mode checks direct hits, so it does nothing without direct mode.
    let direct = DirectMode {
        on,
        verify: on && config.as_ref().is_some_and(|config| config.verify_direct),
    };
```
`sccache_main.rs` needs no change: "off when the settings cannot be read" stays right (no cache then).

**Change:**
1. `switch()` gets a `default: bool` argument; `direct_mode` passes `true`, `verify_direct` passes `false` (or a named `const DEFAULT_DIRECT_MODE: bool = true;`). The doc comment of `switch()` says "the default is off" and must change.
2. The `SETTINGS` entry of `DIRECT_MODE` [VERIFIED: `config.rs:263-271`: `about: "C/C++: a hit skips the preprocessor (direct mode); off by default. The value is true or false."`, `default: "false"`] becomes "on by default" and `default: "true"`. The `pub direct_mode: bool` doc (`config.rs:68-70`) can stay.
3. `docs/setup.md:108` default column `false` → `true` (the help and config-key tests compare `SETTINGS` with this table, so they catch a mismatch).
4. `docs/cpp.md`: line 184 ("It is off by default. To switch it on…") → on by default, how to turn it off (`direct_mode = false` / `SLICECACHE_DIRECT_MODE=false`); line 188 (cold one time; mixed groups share no C/C++ results) stays and moves up; line 282 ("a later release turns direct mode on by default") → past tense; line 302 ("With direct mode off (the default), each hit still runs the preprocessor") → rewrite. Read with `grep -n`; tag the line numbers [ASSUMED] until opened with `Read`.
5. `README.md` Performance: the sentence "slicecache does not yet ([#92](…))" and the "CPU time of a build with a full cache" table are replaced by the Phase 16 rows (default settings; the table header must stop saying "with the settings for a second folder").

**Tests that assume "off" (all need a change):**
- Unit tests in `config.rs`: `config_direct_mode_is_off_with_no_setting_and_the_file_can_switch_it_on` (asserts `!direct("")`), `config_the_direct_mode_variable_wins_over_the_file` (asserts `!switch(DIRECT_MODE, None, None)`), `config_verify_direct_is_off_with_no_setting_and_does_not_switch_on_direct_mode` (asserts `read("") == (false, false)` and `read("verify_direct = true\n") == (false, true)`) [read with `sed`, config.rs:877-909].
- `tests/direct.rs::without_the_switch_no_direct_entry_is_written` (plain `CppSandbox::new()`, asserts `direct_puts == 0` and 2 preprocessor runs).
- `tests/direct_verify.rs::verify_without_direct_mode_does_nothing` (plain sandbox plus `SLICECACHE_VERIFY_DIRECT=true`).
- `tests/cpp.rs::direct_mode_stays_off` (sets only the stock variable `SCCACHE_DIRECT=true`, asserts `direct_cache_hits == 0`): it must set `SLICECACHE_DIRECT_MODE=false` too, else slicecache's own default gives direct hits.
- Every suite that uses plain `CppSandbox::new()`: `cpp.rs`, `cpp_faults.rs`, `ccache.rs`, `ccache_helper.rs`, `ccache_faults.rs`, and the direct suites through `direct_sandbox()`. Direct gets count as engine gets: `direct_verify.rs:152-153` [VERIFIED: `// The new direct entry and the result of its key are found.` `assert_eq!(stats["hits"], hits + 3, "{stats}");`], and direct puts go through the same `put` (`write_direct_entries` calls `put(w.cache.as_ref(), DIRECT_NAMESPACE, &key, bytes)`, `crates/slicecache-sccache/src/lib.rs:514`, grep). So exact engine `hits`/`misses`/`puts` asserts move (`cpp_faults.rs` has 4 exact asserts on `stats["hits"|"misses"|"puts"]`, grep count).

**Recommended test approach (Phase 12 pattern):** `CppSandbox::command` already pins `SLICECACHE_DURABILITY=immediate` with the comment "a test that wants lazy puts sets lazy itself with `env`, which comes later and wins" (`tests/common/cpp.rs`, read with `sed`). Add `.env("SLICECACHE_DIRECT_MODE", "false")` beside it; `direct_sandbox()` sets `true` later and wins. Add one test of the real default: a sandbox that sets `SLICECACHE_DIRECT_MODE` to the empty string (`switch()` treats an empty variable as not set) and checks a direct hit with one preprocessor run for two compiles. Then, one time and not committed, run `cpp`, `cpp_faults` and the ccache suites with the pin removed: a changed count from direct gets is expected; any other failure is a bug and gets a root-cause fix (owner rule).

**Release-note text (D11), for the PR body and the next release:**
- "**Direct mode is on by default for C/C++.** A C/C++ hit no longer runs the preprocessor. The C/C++ cache starts empty one time. Machines with direct mode on and off share no C/C++ results, so update all machines of a group at the same time, or set `direct_mode = false` on all of them. A running sccache server keeps its old setting: run `slicecache setup` or `sccache --stop-server` after the upgrade."

### Pattern 3: Harness knobs (D8)

**Why:** `cmake-front.sh` reads a few values first and then removes every `SCCACHE_*`, `CCACHE_*` and `SLICECACHE_*` variable [VERIFIED: `scripts/measure/cmake-front.sh:173-188`: `max_store=${SLICECACHE_MAX_STORE_BYTES:-214748364800} # 200 GiB; the default 10 GiB evicts`, `EXTRA_ROOTS=${EXTRA_ROOTS:-} # given here, not as SLICECACHE_EXTRA_ROOTS of the owner`, the loop `for v in $(env | sed -n 's/^\(SCCACHE_[A-Za-z0-9_]*\)=.*/\1/p; …; s/^\(SLICECACHE_[A-Za-z0-9_]*\)=.*/\1/p'); do` with `unset "$v"`, `: >"$WORK/config.toml" # no group key: nothing listens on the network`, and `export SLICECACHE_MAX_STORE_BYTES=$max_store`]. `rust-matrix.sh:98` does the same scrub (grep, [ASSUMED] line).

**Change:** two variables read before the scrub, for example `DIRECT=` (empty: write nothing, the binary default; `true`/`false`: write `direct_mode = <v>`) and `VERIFY=` (empty or `true`: write `verify_direct = true`). Append the lines to `$WORK/config.toml` after it is truncated and after the peer block (which rewrites it). Check the values (only empty, `true`, `false`) before any build, as `profile.sh` checks `COLD_RUST_STOP`. Each row gets two fields, for example `direct_setting` (`"default"`, `"true"`, `"false"`) and `verify_direct` (bool). A row with `verify_direct: true` is never copied to a matrix file or used by `pair_verdict`.

**`profile.sh`:** pass the two variables through (it already exports `PROFILE=1 JOBS=4 NICE=15`). New modes per need, for example a verify mode (slicecache warm with `VERIFY=true`, rows to a verify rows file, not to the matrix) and the DIR-08 pair mode.

### Pattern 4: DIR-08 pairs (D3, D10)

**Today:** `pair_verdict` refuses other modes [VERIFIED: `scripts/measure/lib.sh:568-572`: `cold-ccache | cold-abseil | cold-rust | cold-rust-rest) ;;` and `*) echo "usage: pair_verdict ROWS cold-ccache|cold-abseil|cold-rust|cold-rust-rest" >&2; return 2 ;;`]. `pair_run` runs exactly one step per arm, and the warm steps refuse without their fill: `step_warm` dies with "warm needs the build folder of cold" and "warm runs at c1, after cold" [VERIFIED: `cmake-front.sh:1160-1162`]; `sref_warm` dies with "sccache-ref-warm needs the build of sccache-ref-cold" [VERIFIED: `cmake-front.sh:1943-1944`].

**Change:**
- New mode, for example `warm-abseil`, in `pair_verdict` and `profile.sh`, using `pair_run` with steps `warm` (slicecache) and `sccache-ref-warm` (stock, with `REF_DEFAULT=1` and `WARM_RUNS=1`). Add the name to the mode list and to the `PROFILE_DRY_RUN` case of `profile.sh` (`1:cold-ccache | 1:cold-abseil | 1:cold-rust | 1:edit-rust | 0:*) ;;`, profile.sh:127-129).
- Work folder: `profile.sh` uses `W=$ROOT/$MODE`, so a new mode does not see the fills of another mode. Either the fills run in the same mode folder (a fill step inside the mode), or the mode reaches into the folder of the fill mode, as `mode_edit_rust` does with `cw=$(phys_any "$ROOT/cold-rust")` (read with `sed`).
- Precondition check in the mode: the fills exist (`$WORK/sccache-ref-cold.done`, the slicecache build folder and store), else refuse with a clear message. The fills are the matrix cold rows; run them in the same work folder.
- The sccache-ref steps must be the only steps of one `cmake-front.sh` call [VERIFIED: `cmake-front.sh:1986-1992`: "the sccache-ref steps must be the only steps of a run"]. `pair_run` already calls the script once per arm, so this holds.
- Proposed rule for `profile.md` (written before the first timed build; D10 fixes the +10.0% limit after the last pair, and the +5.0% and +15.0% stop bands are Claude's discretion): per pair G cpu = (slicecache CPU − stock sccache CPU) / stock sccache CPU. A pair is usable when both rows are valid and both have `full_hits` true. Combined G is the one value, the mean of two, or the median of three (as Phase 15). After each pair: combined G cpu ≤ +5.0% → "met", stop; combined G cpu ≥ +15.0% → "not met", stop; else the next pair (pair 1 ab, pair 2 ba, pair 3 ab). After pair 3: median ≤ +10.0% → "met", else "not met". The load flag (mean loads differ by more than 8) is shown, as in Phase 15. Wall G is printed, not rated.
- `test-lib.sh` cases, as the Phase 15 cases at line 247 onward (`check "pair_verdict no rows file: pair 1 ab" 0 "next: pair 1 ORDER=ab" pair_verdict "$V/none.jsonl" cold-ccache`, grep): no rows → pair 1 ab; +4.9% → met; +15.0% → not met; +10.0% after three pairs → met; +10.01% after three → not met; a pair with `full_hits` false → not usable; rows of another `pair_mode` skipped.

**Expected margin (estimate, LOW):** in the 2026-12-24 matrix, abseil warm CPU was 273.3 s for slicecache with 144.0 s in its server, and 134.5 s for stock sccache with 8.0 s in its server (c-cpp.md table, read). Outside the server: 129.3 s against 126.5 s. If direct mode brings the slicecache server close to stock's 8 s, the total is about 140 s, G about +4%; with 20 s in the server, about +11%. So the result is close to the limit: the direct hit path (shadow `stat`s per header and search folder, probe re-checks, `FileDigests` memo) decides it. If pair 1 says "not met", the stage records and a `sample` of the slicecache server (profile mode gives both) name the cost.

### Pattern 5: Matrix rows (MEAS-05, D5, D7)

**Steps per project (one work folder per project; each arm has its own cache folder and socket in it, as in Phase 15):**

| Project | slicecache | Stock sccache (`REF_DEFAULT=1`) | Stock ccache (`REF_DEFAULT=1`) |
|---------|------------|------------------------|-----------------------|
| SQLite (`PROJECT=sqlite`) | `cold`, `warm` | `sccache-ref-cold`, `sccache-ref-warm` | `ccache-ref-cold`, `ccache-ref-warm` |
| abseil (`PROJECT=abseil`, `ABSEIL_COMMIT=c74b5eef58a62c50fff819c69773e93ef9afd356`) | `cold`, `warm` (= DIR-08 pair 1) | `sccache-ref-cold`, `sccache-ref-warm` (= pair 1) | `ccache-ref-cold`, `ccache-ref-warm` |
| clang2rust (`PROJECT=clang2rust`) | `cold`, `warm` | `sccache-ref-cold`, `sccache-ref-warm` | `ccache-ref-cold`, `ccache-ref-warm` |
| SliceFS (`rust-matrix.sh`, `SLICEFS_TAG=v2.8.2`) | `cold`, `warm` | `default-cold`, `default-warm` (new) | none (ccache does not cache Rust) |

[VERIFIED: step names from `cmake-front.sh:1998-2023` (`cold) step_cold ;;`, `warm) step_warm ;;`, `ccache-ref-cold) ccache_cold ;;`, `ccache-ref-warm) ccache_warm ;;`, `sccache-ref-cold) sref_cold ;;`, `sccache-ref-warm) sref_warm ;;`) and `rust-matrix.sh:715-717` (`cold | warm | folder) "step_$s" slicecache ;;`, `plain-cold | plain-warm | plain-folder) "step_${s#plain-}" sccache ;;`, `default-cold | default-folder) "step_${s#default-}" sccache-default ;;`). abseil pin from c-cpp.md "To run again". `SLICEFS_TAG` default `v2.8.2` from `rust-matrix.sh:93` (grep).]

**`default-warm`:** add it to the `case` of `rust-matrix.sh:717` (`default-cold | default-warm | default-folder)`). `step_warm` only checks that `cache_dir` exists and `arm_env sccache-default` sets `ARM=sccache` and its own `SCCACHE_DIR` (`sccache-default-dir`), so no other change is needed (read with `sed`, lines 146-180 and 559-571).

**What `REF_DEFAULT=1` does:** stock ccache gets an empty config and the script refuses any setting that is not `(default)` except `cache_dir` (`ccache_setup`, read with `sed`, `cmake-front.sh:1607-1645`); no map flag (`ccache_flags` returns nothing). Stock sccache gets no cache size and no `SCCACHE_BASEDIRS` [VERIFIED: `cmake-front.sh:1903-1916`: `[ "$REF_DEFAULT" = 1 ] || export SCCACHE_BASEDIRS=$1` and `SREF_ARM="plain sccache (default)" # out of the box: no cache size, no SCCACHE_BASEDIRS`]. Warm steps use the same setup functions, so they work with `REF_DEFAULT=1`; only cold and folder ran with it so far (2026-12-24), so the smoke must include a warm step.

**Settings that the harness still sets (sandbox only, state them in the matrix doc):**
- slicecache arm: `SLICECACHE_STORE`, `SLICECACHE_SOCKET`, `SLICECACHE_CONFIG` (the sandbox), `SLICECACHE_MDNS=false` (no network), `SLICECACHE_MAX_STORE_BYTES=214748364800` (200 GiB). The store limit is a real setting: the default is "25% of the space that the store can have, at least 10 GiB and at most 200 GiB" (cmake-front.md "The store limit"). Every project here fits 10 GiB (clang2rust with tests: 3,256 MiB on disk), so the limit has no effect when the row shows `evicted` 0 and `refused` 0, which is already a validity reason ("evicted or refused above 0"). Recommendation: let the matrix runs leave it at the default (a knob that skips the export), so that the claim "default settings" is literal; else state it.
- stock sccache: `SCCACHE_DIR`, `SCCACHE_CONF` (empty file), `SCCACHE_SERVER_UDS`, `SCCACHE_IDLE_TIMEOUT=0` (the server runs in the foreground of `/usr/bin/time`; harness only). Default cache size 10 GiB; stock sccache needs 0.2 GiB for abseil and about 2 to 4 GiB for clang2rust ([ASSUMED] from ccache's 1.9 GiB and 3.7 GiB with compression).
- stock ccache: `CCACHE_DIR`, `CCACHE_CONFIGPATH`. Default `max_size` 5 GiB [ASSUMED: ccache default]; clang2rust needs 1.9 GiB (src part) or 3.7 GiB (with tests) (cmake-front.md). The `ccache_stats` in the row show any cleanup.
- profile mode (if used for the rows): the `client-time.sh` launcher, the log filter and the stage records. Both arms pay the wrapper and the log filter; only slicecache writes stage records.

**Row rules (Phase 11, `profile.md` "When a row is valid"):** at most 4 jobs (or 8 at nice 15); load before, after and mean recorded; pairs with mean loads more than 8 apart are kept and flagged; record check of `profile-build` passes; no cache errors; plus the script's own reasons (`hits + misses != N - not_cached`, `evicted or refused above 0`, `server does not use the WORK store`, `no CPU time of the server`; read with `sed`, `cmake-front.sh:930-990`). Add for this phase: `direct_setting` is `default` and `verify_direct` is false in every matrix row; `arm` is `plain sccache (default)` or `plain ccache (default)` for stock rows.

**`WARM_RUNS`:** `step_warm`, `sref_warm` and `ccache_warm` each loop `WARM_RUNS` times, and the project defaults are abseil 3, SQLite 1 and clang2rust 2 (`cmake-front.sh` lines 460, 504, 533, grep). Set `WARM_RUNS=1` for every warm, verify-warm and stock-warm call of this phase, or each warm build runs two or three times.

**Unproven step:** `sccache-ref-*` never ran on clang2rust (no such row exists), and the tiny smoke does not cover clang2rust. Its first run is a cold build of up to 3 hours, so read its row at once (hits, `location_ok`, valid) before the warm steps.

**Where rows go:** new JSONL files beside the old ones (for example `docs/measurements/matrix/c-sqlite-16.jsonl`, `cpp-abseil-16.jsonl`, `cpp-clang2rust-16.jsonl`, `rust-slicefs-16.jsonl`) and a new section in `matrix/c-cpp.md` and `matrix/rust.md`. The old 2026-12-24 rows stay as history. The README keeps its three small tables; only the "full cache" CPU table changes, with the new rows at default settings.

**clang2rust privacy:** rows are made with `PUBLIC=0` (no commit SHA; logs in `WORK/private`). Before a copy to `docs/`, run `privacy_scan ROWS SHAS HITS` [VERIFIED: `lib.sh:524-551`: it refuses "a home path", "a commit SHA" of SHAS, or "a sampled output name" of HITS, and refuses when SHAS or HITS is missing]. For full builds there is no hits list: pass an empty file. The verify warning lines (source path and keys) never leave `WORK/private`.

### Recommended order of work

1. Code (untimed, TDD): default switch with tests; harness knobs; `default-warm`; the DIR-08 pair mode with `test-lib.sh` cases; the DIR-08 rule and the Phase 16 row rules in `profile.md`.
2. One release build from that commit (11 min in Phase 15) into a new root, for example `$HOME/slicecache-measure/profile-16` with its own `bin.env` (`SCCACHE_REF_BIN` stays the profile-15 stock binary). Check the quiet hours first with `measure_overrun`, as in 15-02.
3. A tiny smoke (`PROJECT=tiny`): cold, warm with verify, warm, the stock warm steps with `REF_DEFAULT=1`, one DIR-08-mode pair, `rust-matrix.sh default-warm` on the two-crate workspace.
4. SQLite, abseil, SliceFS, clang2rust, each as in the session flow. A mismatch stops the session.
5. Merge the switch only after zero mismatches on SQLite, abseil and clang2rust.

**Why one binary from the switch commit (Claude's discretion):** the cold and warm slicecache rows are then at default settings and can be matrix rows, and the verify run only adds `verify_direct = true`. The other order (verify with today's 0.7.0 binary and `direct_mode = true`, then a new binary for the rows) repeats every slicecache cold build, which for clang2rust is 1 to 3 hours. The switch is not "on by default" for users until the PR merges, so D4 holds. If a mismatch shows, only the slicecache rows run again; the stock rows do not depend on the slicecache binary.

### Anti-Patterns to Avoid

- **Using the 2026-12-24 "best setup" arms for the new rows:** the ccache arm has the owner's `sloppiness`. Always `REF_DEFAULT=1`.
- **Taking a verify row as a speed row:** verify runs the preprocessor for each found entry, so it has no direct-mode gain.
- **Calling a verify run with `verify_checks` near 0 a pass:** it checked nothing.
- **Verify without `PROFILE=1`:** the counts show a mismatch, but no line says which file.
- **Copying the clang2rust verify log or its source path into a test or a doc:** a fix gets a synthetic test.
- **`WARM_RUNS` left at the project default in a pair arm:** abseil builds three times per arm.
- **Starting a clang2rust cold build after 21:00 with `EXPECT_C2R_COLD=180`:** the gate refuses (overlap with 00:00); with a too-small EXPECT, `measure_overrun` stops the session after the build.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Pair order, gate, placeholder rows, verdict | A new driver script | `profile.sh` `pair_run` + `lib.sh` `pair_verdict` (new mode) | Phase 15 tested it (pair-smoke, test-lib.sh) |
| Stock tools at defaults | Own config writers | `REF_DEFAULT=1` and `rust-matrix.sh` `sccache-default` | They already check that no setting differs from the default (ccache) |
| Verify counting and the mismatch rule | Log parsing as the main signal | `slicecache stats --json` fields in the row | Exact counts; the log only names the file |
| clang2rust privacy check | Manual review | `privacy_scan` | Refuses home paths and SHAs automatically |
| A second config path for the default | An env default in the sccache server | `config.rs` `switch()` default | One settings rule; `--help` and docs tests guard it |

**Key insight:** every piece exists; the work is three small harness changes, one pair mode, and one default value with its tests and docs.

## Runtime State Inventory

The default switch changes behavior on machines that already have a store and a running server.

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | Users' stores hold C/C++ results made with direct mode off. With direct mode on, the result keys differ (IN-01), so these entries are not found again; they age out by LRU | None (cold one time); release-note text (D11) |
| Live service config | None. slicecache has no service; peers read nothing from a central place. A group of peers with mixed settings shares no C/C++ results | Release-note text: change all machines at the same time |
| OS-registered state | A running sccache server keeps the settings it read at its start (docs/cpp.md: "A running server keeps its settings") | Release note: `slicecache setup` or `sccache --stop-server` after the upgrade |
| Secrets/env vars | `SLICECACHE_DIRECT_MODE` keeps its name and values; a user who set `false` keeps direct mode off. No secret involved | None |
| Build artifacts | The measurement binaries of profile-15 are 0.7.0 at `89b2258` (direct off by default) | New release build for Phase 16 rows; new `bin.env` |

## Common Pitfalls

### Pitfall 1: The direct knob does not reach the server
**What goes wrong:** a run sets `SLICECACHE_DIRECT_MODE=true` in the caller's shell, the script removes it, and the run measures direct mode off.
**Why it happens:** the scrub of `SLICECACHE_*` in both scripts.
**How to avoid:** the knob writes `config.toml` (D8); the row records the setting; the smoke checks `direct_puts > 0` in the cold row.
**Warning signs:** `slicecache.direct_puts` is 0 and `direct_misses_*` are all 0 in a C/C++ row.

### Pitfall 2: Verify proves nothing
**What goes wrong:** zero mismatches, but also few checks.
**Why it happens:** most compiles are refused (`direct_not_allowed`) or wrote no entry (`include_not_modelled`, `path_define`, `too_new`), or the entries were dropped (`direct_dropped`).
**How to avoid:** D9 acceptance compares `verify_checks` with `direct_puts` of the fill and reports the rule counts. For clang2rust with tests, 767 of 1,141 compiles have a `-D` value with a build-tree path (cmake-front.md); rule `path_define` can keep those from writing an entry. The src part (tests off) has only 6 such compiles.
**Warning signs:** `verify_checks` much lower than the compile count.

### Pitfall 3: Direct mode is mostly off on clang2rust
**What goes wrong:** the clang2rust row shows little gain and verify checks few compiles.
**Why it happens:** stock ccache turns its direct mode off for most clang2rust compiles because it finds `#embed` text in LLVM 22 clang headers (32 of 377 direct hits; cmake-front.md). slicecache's rule counts only a directive line ("Only a directive counts: a comment such as `/// handles #embed directives` keeps direct mode", docs/cpp.md). A grep of `~/.local/opt/llvm-22.1.4/include/clang/Basic/TokenKinds.def` this session found `embed` only in comments and in `PPKEYWORD(embed)` / `ANNOTATION(embed)` macro calls, and no `#embed` directive in `include/clang` or `include/llvm`. That is absence evidence from one grep, so whether direct mode works on clang2rust is [ASSUMED] until the fill row shows `direct_puts`.
**How to avoid:** read `direct_not_allowed` of the clang2rust fill before the verify run; if one rule refuses most compiles, report it (it is a hit cost, not a correctness case).

### Pitfall 4: Direct mode raises cold-build CPU
**What goes wrong:** with direct mode on, a cold compile preprocesses with line markers and `-dI`, scans the text of the source and of each header for the rules, runs one `-E -v -dM` probe per compiler and flag set, and records the shadow folders for each header before it writes the entry. COLD-01 (Phase 15) was met with direct mode off.
**Why it happens:** the work of the entry write is on the miss path. Its cost was never measured on a real project.
**How to avoid:** the matrix cold rows show it; compare the slicecache cold CPU with stock sccache cold (which also writes direct entries by default). If the gap is large, the stage records and the `sample` of a profile-mode row name the stage. [ASSUMED: size of this cost]
**Warning signs:** slicecache cold CPU clearly above the Phase 15 value (1,592 s for abseil at load about 50).

### Pitfall 5: Engine counts change in tests
**What goes wrong:** many C/C++ tests fail after the default changes.
**Why it happens:** direct gets and puts count in the engine `hits`, `misses` and `puts`.
**How to avoid:** pin the setting in `CppSandbox::command` (Pattern 2) and test the default in one place.

### Pitfall 6: The clang2rust budget and the quiet hours
**What goes wrong:** three clang2rust cold builds do not fit one day, or a build overruns into 00:00.
**Why it happens:** at load 150 to 260 the Phase 11 fill compiled 411 clang2rust files in about 120 minutes; with tests on, a full build is 1,141 compiles.
**How to avoid:** `C2R_TESTS=OFF` (377 compiles), `EXPECT_C2R_COLD=180`, latest start 21:00 local; clang2rust last, so that the cheap projects are done first.

## Code Examples

### `switch()` with a default (sketch)
```rust
// Source: crates/slicecache/src/config.rs:660-679 (current code quoted above); change sketch
        direct_mode: switch(DIRECT_MODE, std::env::var_os(DIRECT_MODE), file.direct_mode, true)?,
        verify_direct: switch(
            VERIFY_DIRECT,
            std::env::var_os(VERIFY_DIRECT),
            file.verify_direct,
            false,
        )?,
...
/// A setting that is on or off, with no flag: the variable `name` (its value `variable`) wins
/// over the value of the file, and else `default` holds. ...
fn switch(name: &str, variable: Option<OsString>, file: Option<bool>, default: bool) -> Result<bool> {
    match variable.as_ref().and_then(|value| value.to_str()) {
        _ if variable.as_ref().is_none_or(|value| value.is_empty()) => Ok(file.unwrap_or(default)),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => bail!("the variable {name} must be true or false, not {variable:?}"),
    }
}
```

### The knob in `cmake-front.sh` (sketch; names are free)
```bash
# Read before the scrub of SLICECACHE_* (as EXTRA_ROOTS is).
DIRECT=${DIRECT:-}   # "" = the default of the binary; true or false = written into config.toml
VERIFY=${VERIFY:-}   # "" or true
case "$DIRECT" in "" | true | false) ;; *) die "DIRECT must be empty, true or false" ;; esac
case "$VERIFY" in "" | true) ;; *) die "VERIFY must be empty or true" ;; esac
# ... after ': >"$WORK/config.toml"' and after the peer block:
[ -z "$DIRECT" ] || printf 'direct_mode = %s\n' "$DIRECT" >>"$WORK/config.toml"
[ -z "$VERIFY" ] || printf 'verify_direct = true\n' >>"$WORK/config.toml"
```
The row gets the two values through the `row` key/value list, as `arm=` and `rep=` are passed today.

### `default-warm` in `rust-matrix.sh`
```bash
# Source: scripts/measure/rust-matrix.sh:717 (current: default-cold | default-folder) ...)
    default-cold | default-warm | default-folder) "step_${s#default-}" sccache-default ;;
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| Matrix stock arms with the "second folder" setup and the owner's ccache sloppiness | Stock arms out of the box (`REF_DEFAULT=1`) | This phase | README CPU table compares default settings |
| slicecache C/C++ hit runs the preprocessor (README #92 note) | Direct mode on by default | This phase (after verify) | Warm C/C++ CPU expected near stock sccache |
| Immediate puts | Lazy puts by default | Phase 12 | Already in all Phase 15 rows (median put sync about 0.2 ms) |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | Direct mode is allowed for most clang2rust compiles (no `#embed` directive in LLVM headers) | Pitfall 3 | clang2rust verify checks few compiles; the clang2rust row shows little gain |
| A2 | With direct mode, abseil warm CPU lands near +4% to +11% over stock sccache | Pattern 4 | DIR-08 "not met"; a gap-closure plan on the direct hit path |
| A3 | Direct mode adds little cold-build CPU | Pitfall 4 | A new cold gap against stock sccache; COLD-01 style work |
| A4 | Stock sccache and ccache default cache sizes (10 GiB, 5 GiB) hold one clang2rust build without cleanup | Pattern 5 | Warm misses in a stock row; the row is not valid at default settings |
| A5 | Build minutes in the table below (scaled from rows at other loads) | Environment / budget | Gate refusals or a session over two days |
| A6 | Line numbers read with `sed`/`grep` (not `Read`): `cmake-front.sh:173-188`, `930-990`, `1607-1645`; `rust-matrix.sh:93`, `98`, `146-180`, `559-571`; `docs/cpp.md:184/188/282/302`; `config.rs:877-909`; `tests/common/cpp.rs` pin | Several | A plan cites a wrong line; content is right |

## Open Questions

1. **clang2rust variant.**
   - What we know: tests OFF is 377 compiles (cold 2,844 s wall at load about 18, `-j 4`); tests ON is 1,141 compiles, measured only at `-j 8` (cold 3,814 s).
   - What's unclear: whether "full build" in D1 means the src part or the build with tests.
   - Recommendation: `C2R_TESTS=OFF` for verify and rows; state it in the docs. Tests ON would need about 5 h or more per cold build at the usual load, three times.
2. **Profile mode for the matrix rows.**
   - What we know: the Phase 15 driver sets `PROFILE=1`; verify needs it; it adds the same wrapper and log filter to both arms.
   - What's unclear: whether the owner wants matrix rows without instrumentation.
   - Recommendation: one session in profile mode with `SAMPLE_SECS=0` (D2); state the instrumentation in the matrix doc. A `sample` only if DIR-08 is "not met".
3. **No-cache column of the README table.**
   - What we know: MEAS-05 does not ask for no-cache rows; the README table has a "No cache" column (2026-12-24 values); Phase 15 has a SliceFS v2.8.2 no-cache row of 2026-12-31.
   - Recommendation: keep the old no-cache values with their date, or drop the column; no new no-cache builds.
4. **A `folder` step with verify on.** Recommended (Pattern 1), a few minutes per project. Planner decides.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Stock sccache 0.21.0 (rustc 1.101.0) | Stock arms, DIR-08 | ✓ | 0.21.0 | — |
| ccache | Stock ccache arm | ✓ | 4.14.3 | — |
| rustc / cargo | Release build, SliceFS rows | ✓ (`~/.cargo/bin`, not on the plain PATH) | 1.101.0 | — |
| Apple clang, CMake, Ninja, make | abseil, SQLite | ✓ | 21.0.0, 4.4.4, 1.13.2, 3.81 | — |
| LLVM 22.1.4 | clang2rust | ✓ | 22.1.4 | — |
| `~/projects/clang2rust` (read only, cloned by the script) | clang2rust | ✓ (not checked this session beyond the script guard) | — | — |
| Free disk | All | ✓ | 405 GiB free | — (clang2rust guard 80 GiB) |

**Expected minutes per build for `measure_gate`** (EXPECT values; real time at the usual load of 40 to 300 is usually lower):

| Project | Build | Earlier evidence | EXPECT (min) |
|---------|-------|------------------|--------------|
| SQLite | each cold (3 arms) | 31 s at load about 45 (Phase 15) | 5 (`EXPECT_SQLITE`) |
| SQLite | warm, verify warm, folder | 11 to 20 s (2026-12-24) | 5 |
| abseil | each cold (3 arms) | 407 to 424 s at load about 50 (Phase 15); 765 s at load 161 (Phase 11) | 25 (`EXPECT_ABSEIL_COLD`, `EXPECT_ABSEIL_REF`) |
| abseil | verify warm | about the old slicecache warm: 57 s at load 30 to 38 | 10 |
| abseil | warm (each arm, each DIR-08 pair arm) | 21 to 57 s at load 25 to 38 | 10 |
| SliceFS | slicecache cold | 558 to 566 s at load 74 to 93 (Phase 15) | 30 (`EXPECT_SLICEFS_COLD`) |
| SliceFS | `default-cold` | plain sccache cold 278 s (2026-12-24) | 30 |
| SliceFS | warm / `default-warm` | 116 to 182 s (2026-12-24), 123 s at load 235 | 10 to 15 (`EXPECT_SLICEFS_WARM`; tests add time unless `NO_TESTS=1`) |
| clang2rust (tests OFF) | each cold (3 arms) | 2,844 s slicecache, 3,519 s ccache at load about 18; 411 compiles in 120 min at load 150 to 260 | 180 (`EXPECT_C2R_COLD`); latest start 21:00 |
| clang2rust (tests OFF) | warm, verify warm | 147 to 194 s warm at load about 19 | 40 (`EXPECT_HITS_WARM_ALL`) |

Sum of EXPECT values (the gate time, an upper bound): SQLite about 35 min (7 builds); abseil about 2.4 h (3 cold at 25 min, verify, 3 warm and up to 4 more DIR-08 warm arms at 10 min); SliceFS about 1.4 h (2 cold at 30 min, 2 warm at 10 to 15 min); clang2rust (tests OFF) about 9 h of cold builds and 2.7 h of warm builds (verify plus 3 warm at 40 min). Estimated real time at the usual load, from the earlier rows: SQLite 5 to 10 min, abseil 45 to 60 min, SliceFS 25 to 35 min, clang2rust 3.5 to 6.5 h. The clang2rust cold builds must each start from 06:00 to 21:00, so plan the session over two days if needed (the binary stays the same).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | cargo test (Rust 1.101.0); `scripts/measure/test-lib.sh` (bash fixture tests, "ok N - name" lines) |
| Config file | none beyond `Cargo.toml` |
| Quick run command | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo test -p slicecache --lib config -- --test-threads=4` |
| Full suite command | `RUSTC_WRAPPER= CARGO_BUILD_JOBS=4 nice -n 15 cargo test --workspace --no-fail-fast -- --test-threads=4` and `bash scripts/measure/test-lib.sh` |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| DIR-02 | No setting gives direct mode on; `false` in file or env turns it off; verify stays off by default | unit | `cargo test -p slicecache --lib config_direct_mode` | ✅ (tests change) |
| DIR-02 | `--help` and `docs/setup.md` show default `true` | integration | `cargo test -p slicecache --test help --test config` | ✅ |
| DIR-02 | A plain sandbox with no setting gets a direct hit (one preprocessor run for two compiles) | integration | `cargo test -p slicecache --test direct` | ❌ new test |
| DIR-02 | With `SLICECACHE_DIRECT_MODE=false`, no direct entry; `SCCACHE_DIRECT=true` alone does not turn the fork's mode back on | integration | `cargo test -p slicecache --test direct --test cpp --test direct_verify` | ✅ (3 tests change) |
| DIR-02 | Verify runs: zero mismatches on SQLite, abseil, clang2rust | measurement | `profile.sh` verify mode (new) | ❌ Wave 0 harness |
| DIR-08 | Pair rule (met / not met / next pair) | fixture | `bash scripts/measure/test-lib.sh` | ❌ new cases |
| DIR-08 | abseil warm pairs | measurement | `profile.sh warm-abseil` (new) | ❌ |
| MEAS-05 | Knobs validated; rows record `direct_setting`, `verify_direct`; `default-warm` step | smoke | tiny smoke via `profile.sh` | ❌ |
| MEAS-05 | Rows valid, default settings, privacy scan for clang2rust | measurement + script | `privacy_scan` | ✅ |

### Sampling Rate
- **Per task commit:** the quick command plus the suite of the touched test file.
- **Per wave merge:** full suite and `test-lib.sh`.
- **Phase gate:** full suite green (macOS; Linux container run as in Phase 13 if the switch touches GCC-only paths) before `/gsd-verify-work`.

### Wave 0 Gaps
- [ ] Harness knobs and row fields in `cmake-front.sh` and `rust-matrix.sh`
- [ ] `default-warm` in `rust-matrix.sh`
- [ ] DIR-08 mode in `lib.sh`/`profile.sh` with `test-lib.sh` cases
- [ ] Rules in `docs/measurements/profile.md` (DIR-08 rule, verify acceptance, Phase 16 row rules) before the first timed build
- [ ] The new default test in `tests/direct.rs`; the pin in `tests/common/cpp.rs`

## Security Domain

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | — |
| V3 Session Management | no | — |
| V4 Access Control | no | sandbox folders mode 700 (existing) |
| V5 Input Validation | yes | `switch()` refuses values other than `true`/`false`; the new harness knobs refuse other values; a stored direct entry is untrusted (existing bounds: format, 64-hex result key, at most 101 results and 200,000 records) |
| V6 Cryptography | no | — (BLAKE3 checks of store reads are unchanged) |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| A wrong direct hit gives a wrong object | Tampering (integrity) | Verify runs before the default (D1); Phase 13 rules; the switch stays |
| Private clang2rust data reaches public docs | Information disclosure | `PUBLIC=0`, `privacy_scan`, synthetic tests for fixes |
| A measurement touches the owner's store or port 4226 | Tampering | The script guards (WORK outside owner folders, scrub, own sockets) |

## Sources

### Primary (HIGH confidence, read this session)
- `crates/slicecache/src/config.rs` (lines 60-74, 240-289, 656-679; tests 877-935 with `sed`)
- `crates/slicecache/src/sccache_main.rs:404-411`
- `crates/slicecache-api/src/lib.rs:500-574`
- `third_party/sccache/src/compiler/c.rs:1020-1060`; `third_party/sccache/src/lib.rs:152-177`
- `crates/slicecache/tests/direct_verify.rs:140-175`, `direct.rs:63-74`, `cpp.rs:694-704`, `common/cpp.rs:30-110, 750-815`
- `scripts/measure/profile.sh` (whole), `lib.sh:363-460, 520-760`, `cmake-front.sh:1-230, 300-400, 930-1000, 1140-1175, 1590-1800, 1885-2024`, `rust-matrix.sh:1-80, 140-180, 551-600, 700-726`, `test-lib.sh:1-25, 247-260`
- `.planning/phases/13-local-direct-mode/13-CONTEXT.md`, `13-VERIFICATION.md`, `13-REVIEW.md` (IN-01 to IN-03), `deferred-items.md`
- `.planning/phases/15-rust-and-cold-build/15-CONTEXT.md`, `15-02-SUMMARY.md`, `15-03-SUMMARY.md`; `$HOME/slicecache-measure/profile-15/bin.env`
- `docs/measurements/profile.md`, `matrix/c-cpp.md`, `matrix/rust.md`, `cmake-front.md`; `docs/cpp.md` and `docs/setup.md` (grep); `README.md:58-95`
- GitHub release v0.7.0 notes (`gh release view`)

### Secondary (MEDIUM)
- Build minutes scaled from rows at other loads and job counts.

### Tertiary (LOW)
- DIR-08 margin estimate; clang2rust direct-mode coverage; cold-build cost of direct mode.

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH — all tools probed on the Mac.
- Architecture (harness changes, switch): HIGH — code read; changes are small and local.
- Pitfalls: MEDIUM — coverage and cost on clang2rust and the DIR-08 margin are not measured.
- Minutes: MEDIUM — from rows at other loads.

**Research date:** 2026-12-31
**Valid until:** 2027-01-30 (in-repo facts; recheck if the fork or the harness changes)
