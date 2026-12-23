---
status: complete
---

# Quick task 20261223: two findings of the v1.1 milestone audit

Source: `.planning/v1.1-MILESTONE-AUDIT.md` (PR #74), gaps 1, 2 and 3.

## 1. ccache settings for hits from another folder

Decision: for hits from another folder, a ccache build needs `base_dir` (`CCACHE_BASEDIR`) set
to the project folder, and `-ffile-prefix-map=<project folder>=.` in the compile flags. Do not
set `hash_dir = false` (`CCACHE_NOHASHDIR`). The old text (`base_dir` and `hash_dir = false`)
was wrong.

Measured with ccache 4.14.3 and Apple clang, `-g`, two trees with the same source and the
absolute paths that CMake writes (table in PLAN.md):

- `base_dir` + `hash_dir = false`, with no prefix map: tree b gets a hit, but the object holds
  the folder of tree a, and it is not the object of a compile of b with no cache.
- `base_dir` + the prefix map: a hit, the object equals a cold compile of b, and it holds no
  path of a. `hash_dir = false` changes nothing here: ccache applies the prefix map to the folder
  that it hashes.

Changes:

- `setup/conflicts.rs`: `CCACHE_BASEDIR` and `CCACHE_NOHASHDIR` are not in the "two caches"
  warning. New `hash_dir_off` (true when `CCACHE_NOHASHDIR` is set: checked with `ccache -p`, each
  value gives `hash_dir = false`, and 0, false, disable and no are an error of ccache) and the
  warning text `HASH_DIR_OFF`.
- `setup.rs`: the ccache text names `base_dir`, the prefix map and "do not set hash_dir =
  false". A new note: for a CMake project, use the launcher only. It is a note, not a warning,
  because setup itself writes the launcher and the ccache group. The `HASH_DIR_OFF` warning
  fires when `CCACHE_NOHASHDIR` is set and the env file has the ccache group (also a kept one).
- Launcher and ccache in one build: the warnings for ccache in `CC`, `CXX` or on `PATH` already
  existed. The new setup test shows that they also fire with `--ccache`. A CMake project that
  adds ccache itself (for example `RULE_LAUNCH_COMPILE`) is not visible to setup; `docs/cpp.md`
  now says so.
- `docs/cpp.md`: the rule and its reason, the `CCACHE_*` bullet, and the "not two caches" part.

## 2. The server that the helper starts got no SLICECACHE_* settings

- `config.rs`: `SERVER_SETTINGS` (passed: `SLICECACHE_GROUP_KEY`, `_PEERS`, `_PEER_PORT`,
  `_MDNS`, `_MAX_STORE_BYTES`) and, for the test, `NOT_FOR_THE_SERVER` (`_STORE`, `_CONFIG`,
  `_SOCKET`, `_MAX_ENTRY_BYTES`, `_PROJECT_ROOT`), each with the reason.
  `SLICECACHE_MAX_ENTRY_BYTES` stays out because the helper reads its own limit from the config
  file only (C9-03), and the two limits must agree.
- `ccache_helper/start.rs`: `start_env` keeps the names of `SERVER_SETTINGS`. All other
  `SLICECACHE_*`, and all `SCCACHE_*` and `CRSH_*` values, stay out (C9-02).
- `docs/cpp.md` and the C9-02 note in `09-CONTEXT.md`: which settings the server gets and why.
  The helper keeps the environment of the ccache process that started it, so that process
  decides if the server shares. The config file is the safe place for the group key.

## Tests (written first, RED in f0752a1)

- `config::tests::each_setting_is_passed_to_the_server_of_the_helper_or_not_on_purpose`: each
  clap env name, `SLICECACHE_GROUP_KEY`, and each `"SLICECACHE_*"` string in `src/` is in
  exactly one of the two lists.
- `start::tests::the_start_env_keeps_the_shared_settings_and_sets_the_store_and_config`.
- `conflicts::tests::base_dir_is_no_conflict_and_hash_dir_has_its_own_warning`.
- `tests/setup.rs` `setup_ccache_asks_for_base_dir_and_the_prefix_map_and_not_hash_dir` (a fake
  ccache 4.14, so it runs on each machine).
- `tests/ccache.rs` `base_dir_and_the_prefix_map_share_across_folders_with_the_right_object`
  (real ccache through the helper: a remote hit in folder b; the object equals a compile of b
  with no remote cache; no path of folder a in it).
- `tests/ccache.rs` `the_server_that_the_helper_starts_gets_the_sharing_settings` (the group
  key in the ccache environment only; the started server makes its peer key; mDNS off).

## Deviations

- [Rule 1 - Bug] The new setup test failed one time in the full run under load: setup waits
  5 s for `ccache --version`, and the first start of a new script on macOS can take longer.
  The test now runs the fake ccache until it starts, before setup (f4828b4).
- [Rule 1 - Bug] `hash_dir_off` first read 0, false, disable and no as "not set". `ccache -p`
  shows that ccache 4.14 refuses these values with an error, and that each other value (also the
  empty one) gives `hash_dir = false`. Now it is true for each value.
- `07-CONTEXT.md` (the list of the warning texts) has an amendment for the new warning and the
  two names that are no conflict.

## Not done, and things to know

- Setup cannot see `hash_dir = false` in a ccache config file, only the variable. The docs say
  not to set it. The owner's own `ccache.conf` has `hash_dir = false` (08-CONTEXT D-22), so this
  rule is for the clang2rust build too: add `-ffile-prefix-map=<root>=.` and remove
  `hash_dir = false`.
- The rule was measured with Apple clang only. The two-folder test runs on each CI system that
  has ccache 4.13 or later.
- For launcher plus ccache, setup prints a note, not a warning, because setup itself turns both
  on. Each case that setup can see (ccache in `CC`, `CXX`, on `PATH` or in a launcher variable)
  already had a warning.
