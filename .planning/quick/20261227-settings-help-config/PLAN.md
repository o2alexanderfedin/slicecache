---
type: quick
date: 2026-12-27
base: 15832f5 (feature/phase-12-lazy-durability)
---

# Quick task: each setting in `--help`, the env and the config file

Owner request (2026-12-27): `--help` shows all CLI options and settings; the same for the config file. Precedence: flag > env > file > default.

## Findings at 15832f5

- `--help` already shows `--timings`, `--durability`, `--sync-interval-ms`, `--sync-max-pending` with their variables.
- Not in any `--help`: `SLICECACHE_PROJECT_ROOT`, `SLICECACHE_EXTRA_ROOTS` (the sccache client reads them for each C/C++ compile, in `commands.rs` through the compile hook).
- `SLICECACHE_GROUP_KEY` is only in the top-level `after_help`; clap does not give that text to subcommands.
- No help text shows the config file key of a setting.
- `timings` has no config file key.
- `docs/setup.md` has no row for the two root variables (only `docs/cpp.md` has them).
- No config template ships (setup writes only `group_key`).

## Tasks

1. Tests first (red):
   - (a) `tests/help.rs`: each row of the settings table of `docs/setup.md` (flag, variable, file key) is in `slicecache --help` and in the `--help` of each subcommand; each `SLICECACHE_*` name in a help is in the table.
   - (b) `config.rs` unit test: each user setting (clap variables, the group key, names in the code, minus the internal list) has a file key, or is in `NO_FILE_KEY` with a reason. Each help of a flag names its file key.
   - (c) `timings` from the file is read; the flag and the variable win over it (unit test and real-binary test).
2. Code: `timings` key; `[key in the file: ...]` in each flag help; one settings text for the env-only settings on every subcommand; reasons as constants with comments; descriptions for `--namespace` and the key.
3. Durability default `lazy` on every OS: one constant, tied to the two default lines of the measurement report.
4. Docs: `docs/setup.md` table (roots rows, timings key, durability default), `docs/durability.md` (plain reason, no quote), `docs/cpp.md` (the list of variables that the helper passes), README line.
5. fmt, clippy, workspace tests; SUMMARY.md.
