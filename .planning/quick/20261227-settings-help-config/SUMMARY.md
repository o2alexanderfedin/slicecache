---
type: quick
date: 2026-12-27
status: complete
base: 15832f5
commits:
  - 089f08e feat(settings): --help and the config file have each setting; lazy on each OS
  - 347e272 docs(quick-20261227): plan and summary of the settings help task
  - 97f1b08 fix(settings): the sccache list of the help is complete
  - 9ff2730 feat(settings): config keys project_root and extra_roots for C/C++
  - 5c59966 docs(quick-20261227): summary of the config keys for the C/C++ roots
  - (this commit) docs(cpp): a relative extra_roots entry is an error of the file
---

# Quick task: each setting in `--help`, the env and the config file

Each command's `--help` (`slicecache --help` and the six subcommands) now shows every user setting with its flag, its variable, its config file key and its default. When a setting has no flag or no key, the help gives the reason. A new config key `timings` was added. The durability default is now `lazy` on every OS.

## Inventory

| Setting | Flag | Variable | Key in the file | Default | Before this task |
|---|---|---|---|---|---|
| Config file | `--config` | `SLICECACHE_CONFIG` | none (it names the file) | `$XDG_CONFIG_HOME` or `~/.config` + `slicecache/config.toml` | help did not give the file key |
| Store | `--store` | `SLICECACHE_STORE` | `store` | cache folder of the user | help did not give the file key |
| Socket | `--socket` | `SLICECACHE_SOCKET` | `socket` | `daemon.sock` in the store | help did not give the file key |
| Largest entry | `--max-entry-bytes` | `SLICECACHE_MAX_ENTRY_BYTES` | `max_entry_bytes` | 1073741824 | help did not give the file key |
| Store size | `--max-store-bytes` | `SLICECACHE_MAX_STORE_BYTES` | `max_store_bytes` | 25%, 10 to 200 GiB | help did not give the file key |
| Group key | none (other users can see flags) | `SLICECACHE_GROUP_KEY` | `group_key` | none | only in the top-level help text, not in the subcommands |
| Peers | `--peers` | `SLICECACHE_PEERS` | `peers` | none | help did not give the file key or a default |
| Peer port | `--peer-port` | `SLICECACHE_PEER_PORT` | `peer_port` | any free port | help did not give the file key |
| mDNS | `--mdns` | `SLICECACHE_MDNS` | `mdns` | true | help did not give the file key |
| Stage times | `--timings` | `SLICECACHE_TIMINGS` | `timings` (new) | off | flag and variable were in the help; **there was no file key** |
| Sync mode | `--durability` | `SLICECACHE_DURABILITY` | `durability` | `lazy` (was immediate on systems other than macOS and Linux) | in the help |
| Sync interval | `--sync-interval-ms` | `SLICECACHE_SYNC_INTERVAL_MS` | `sync_interval_ms` | 1000 | in the help |
| Sync limit | `--sync-max-pending` | `SLICECACHE_SYNC_MAX_PENDING` | `sync_max_pending` | 256 | in the help |
| Project root (C/C++) | none (sccache reads it at each compile) | `SLICECACHE_PROJECT_ROOT` | `project_root` (added in the follow-up below; was none) | nearest `.git`, else the folder of the compile | **not in any help, not in docs/setup.md** |
| Extra roots (C/C++) | none (sccache reads it at each compile) | `SLICECACHE_EXTRA_ROOTS` | `extra_roots` (added in the follow-up below; was none) | none | **not in any help, not in docs/setup.md** |

At 15832f5, `--timings`, `--durability`, `--sync-interval-ms` and `--sync-max-pending` were already in `--help`. The real gaps were the two roots, the group key in the subcommand help, the file key in each help, and the `timings` file key.

`--help` also lists the sccache settings that this sccache sets: `SCCACHE_BASEDIRS`, `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS`, `SCCACHE_C_CUSTOM_CACHE_BUSTER` (your value, then the folders), `SCCACHE_CACHE_LINKED`, `SCCACHE_IGNORE_SERVER_IO_ERROR` and `SCCACHE_IDLE_TIMEOUT`. It also lists the two that it ignores: `SCCACHE_SERVER_UDS` and `SCCACHE_SERVER_PORT`. docs/setup.md has the same list. This list was not in the request (see Deviations).

The two roots have no file key, and this is an owner decision to confirm. A key costs little: each `sccache` run already calls `config::from_environment()` before it builds the hook. docs/cpp.md says that all machines that share must set the same extra folders, and that can be a reason for an `extra_roots` key.

## Internal names (not in help)

| Name | Where | Why |
|---|---|---|
| `SLICECACHE_OLD_SERVER_SOCKET` | `sccache_main.rs` | `sccache --stop-server` gives it to a second run of itself; `INTERNAL` in config.rs |
| `SLICECACHE_TEST_REQUIRE_TOOLS`, `SLICECACHE_TEST_CLONES` | tests | CI variables of the tests |
| `SLICECACHE_MEASURE_ROOT`, `SLICECACHE_BIN` | scripts/measure | measurement scripts only |
| `SLICECACHE_SHA`, `SLICECACHE_VERSION` | scripts/measure | shell variables of the scripts, not read from the environment |
| `SLICECACHE_DOWNLOAD` | install.sh | another download place, for the install tests |
| ccache URL attributes `store`, `config` | ccache helper | `slicecache setup --ccache` writes them |
| `CRSH_*` | ccache helper | the protocol of ccache |

## Checks

- The sccache server reads the same config file as the daemon: `open` calls `config::from_environment`, which calls `resolve`. The fork did not need a change.
- The compile hook (`cpp_paths.rs`) runs in the sccache client (`commands.rs`), on the environment of each compile. For this reason the two roots have no flag and no file key.
- No config template ships. `new_group_key` in setup.rs puts only `group_key = "..."` at the top of the file, and the README example has only `group_key`. So item 5 did not apply.

## Tests

- (a) `tests/help.rs` `each_help_has_each_setting_of_the_docs_with_its_key_in_the_file`: for each row of the settings table in docs/setup.md, `--help` and the help of each of the 6 subcommands must show the flag (or the variable when there is no flag), `[key in the file: k]` (or `none, because`) and a `[default: ...]`. Each `SLICECACHE_*` name in a help must be in the table. Red before the change.
- (b) `config::tests::each_setting_has_a_key_in_the_file_or_a_reason`: the keys come from the serde refusal of an unknown key. Each setting must have a key with its own name, or be in `NO_FILE_KEY` with a reason. The help text must say which. Each file key must be a setting. Also `the_settings_help_has_no_line_that_clap_wraps`.
- (c) `config::tests::config_the_timings_file_of_the_file_is_read_and_the_flag_wins`, and in tests/config.rs `timings_from_the_file_is_used_and_the_variable_and_the_flag_win` (real binary, `~/` path) and `a_relative_timings_file_in_the_file_is_an_error`. Red before the change.
- Durability: `config_with_no_setting_the_mode_is_lazy_on_each_os`. `the_linux_default_follows_the_measurement` now ties `DEFAULT_DURABILITY` to both the `Linux default:` and the `macOS default:` lines. `tests/durability.rs` `with_no_setting_the_mode_is_lazy`.
- `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass. `cargo test --workspace --no-fail-fast`: 51 binaries pass and 2 fail, each on 1 test. Both of these tests pass when they run alone:
  - `setup::the_installed_setup_ccache_stops_when_the_installed_helper_cannot_start` (a known load flake)
  - `ccache_faults::an_owner_killed_during_a_parallel_build_does_not_stop_it` (not on the known list). This change does not alter its path on macOS: lazy was already the default there.

## Deviations

- `docs/cpp.md` listed 6 variables that the helper gives to its server. The code passes 9, so the list now has all 9.
- docs/measurements/durability.md: the note on the default now says that the default became lazy on all systems. The link now points to the renamed `#the-default` section.
- `--namespace` of `put` and `get`, and the file of `put`, got help text.
- The request did not ask for the list of sccache settings that this sccache sets. It is in `--help` and in docs/setup.md, because these values change what a user gets.

## Follow-up (2026-12-27): config keys for the two C/C++ roots

This follow-up replaces the statements above (under "Inventory" and "Checks") that the two roots have no file key.

Owner decision: both roots get a key in the config file. `extra_roots` (a TOML list of paths, as `peers` is a list in the file and a `,` list in the variable) and `project_root` (a path). Precedence: variable > file > default. A variable that is set wins also when it is empty, so `SLICECACHE_EXTRA_ROOTS=` switches the list of the file off for one build.

- The read is in this repo, not in the sccache fork. The compile hook (`cpp_paths.rs`) runs in the sccache client. `sccache_main.rs` now calls `config::from_environment()` one time, before it makes the hook, and gives the two file values to the hook (`CppPaths::with_file_roots`). The hook uses a value of the file only when the variable is not in the environment of the compile. A config file that cannot be read gives no file roots, and the build goes on. The fork and the submodule pointer did not change.
- `config.rs`: `FileConfig` has the two keys. Each path (also each entry of `extra_roots`) expands `~/` and must be absolute, as each path key of the file. A folder that does not exist is kept: the hook skips it at the compile, as it skips such an entry of the variable. `NO_FILE_KEY` now has only `SLICECACHE_CONFIG`. The help of the two settings gives their keys, says that `project_root` applies to every project of the user, and says that all machines must give the same number of extra folders that exist.
- One difference from the variable, for the owner to confirm: an entry of the variable that is not absolute is skipped, but an entry of the key that is not absolute (and does not start with `~/`) is an error of the config file, as for each path key. Then each build runs without the cache, and the stats of sccache name the error. `docs/cpp.md` says this.
- Docs: `docs/setup.md` (table rows, the two roots apply at the next compile with no server stop, the empty variable, an `extra_roots` example, and the risk of a `project_root` such as `~/work`); `docs/cpp.md` (the key in the root order, a TOML example, and machines in a group must set the same extra folders; one deployed file makes this easy).

Tests (red before the change, green after):

- `cpp_paths::tests::extra_roots_of_the_file_are_used_and_the_variable_wins` and `the_project_root_of_the_file_is_used_and_the_variable_wins`: the file values are used, with the same skips; a set variable wins; an empty variable switches the file value off.
- `config::tests::config_the_cpp_roots_of_the_file_are_read`: the keys are read; a relative path is refused.
- `tests/cpp.rs` `the_project_root_of_the_config_file_is_read_and_the_variable_wins` (real `sccache`, `project_root = "~/one/proj"` in the sandbox HOME; the second clone gives the variable and hits) and `the_extra_roots_of_the_config_file_share_a_dependency_at_another_path` (`extra_roots = ["~/<dep>"]`, each clone with its own path; the second clone hits). Before the change both failed: the server refused the unknown key.
- `config::tests::each_setting_has_a_key_in_the_file_or_a_reason` and `tests/help.rs` stay green with the new keys.

Checks of the follow-up:

- `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass.
- `cargo test --workspace --no-fail-fast`: 50 test binaries pass, and 1 fails (`tests/setup.rs`, 5 of 23 tests). These are the five known load flakes; each panic follows the warning "a first run of .../sccache did not end within 30 s" (the warm-up of a new binary). The binary alone failed again on the same five. Run one at a time (`--test-threads=1`), all five pass. The load average of the machine was about 300 (another project was building).
- The fork under `third_party/sccache` did not change; the submodule pointer stays at 8e29192.
