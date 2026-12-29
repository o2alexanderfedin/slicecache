//! Where the settings of the real binary come from.

mod common;

use common::{Client, GROUP_KEY, Sandbox, xorshift};
use std::path::{Path, PathBuf};

/// Write a config file, with its folder.
fn write_config(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn without_xdg(client: Client) -> Client {
    client
        .without_env("XDG_CACHE_HOME")
        .without_env("XDG_CONFIG_HOME")
}

#[test]
fn flag_wins_over_environment_over_file_over_default() {
    let sandbox = Sandbox::new();
    let socket = |name: &str| sandbox.path("run").join(name);
    let config = sandbox.path("config.toml");
    write_config(&config, &format!("socket = {:?}", socket("file")));

    let default = sandbox.store("store");
    let file = default.clone().flag("--config", &config);
    let env = file.clone().env("SLICECACHE_SOCKET", socket("env"));
    let flag = env.clone().socket(&socket("flag"));
    assert_eq!(flag.start().socket, socket("flag"));
    assert_eq!(env.start().socket, socket("env"));
    assert_eq!(file.start().socket, socket("file"));
    let in_store = sandbox.path("store/daemon.sock");
    assert_eq!(default.start().socket, in_store);
}

#[test]
fn the_default_store_is_in_the_cache_folder_of_the_user() {
    let sandbox = Sandbox::new();
    let daemon = without_xdg(sandbox.client()).start();
    let store = sandbox.path(if cfg!(target_os = "macos") {
        "home/Library/Caches/slicecache"
    } else {
        "home/.cache/slicecache"
    });
    assert_eq!(daemon.socket, store.join("daemon.sock"));
    assert!(store.join("store.json").exists());
    daemon.put("key", b"bytes");
    assert_eq!(daemon.get("key").unwrap(), b"bytes");
    let stats = daemon.client.command(&["stats"]).output().unwrap();
    assert!(stats.status.success(), "{stats:?}");
}

#[test]
fn the_default_config_file_is_read_when_it_exists_and_may_be_absent() {
    let sandbox = Sandbox::new();
    let store = |name: &str| format!("store = {:?}", sandbox.path(name));
    let socket = |name: &str| sandbox.path(name).join("daemon.sock");
    let client = sandbox.client();
    let in_default_store = client.start().socket.clone();
    assert!(in_default_store.starts_with(sandbox.path("home")));

    let xdg = sandbox.path("home/config/slicecache/config.toml");
    write_config(&xdg, &store("one"));
    assert_eq!(client.start().socket, socket("one"));

    let in_home = sandbox.path("home/.config/slicecache/config.toml");
    write_config(&in_home, &store("two"));
    let no_xdg = without_xdg(client.clone());
    assert_eq!(no_xdg.start().socket, socket("two"));
    let relative_xdg = client.env("XDG_CONFIG_HOME", "config");
    assert_eq!(relative_xdg.start().socket, socket("two"));
}

#[test]
fn an_explicit_config_file_that_is_absent_is_an_error() {
    let sandbox = Sandbox::new();
    let absent = sandbox.path("absent.toml");
    let store = sandbox.store("store");
    for client in [
        store.clone().flag("--config", &absent),
        store.env("SLICECACHE_CONFIG", &absent),
    ] {
        let text = client.refusal();
        assert!(text.contains(absent.to_str().unwrap()), "{text}");
    }
    assert!(!sandbox.path("store").exists());
}

/// Start a daemon with this config file. It must refuse and make no store folder. Returns
/// the path of the file and what the daemon says.
fn refused_file(text: &str) -> (PathBuf, String) {
    let sandbox = Sandbox::new();
    let config = sandbox.path("config.toml");
    write_config(&config, text);
    let client = sandbox.store("store").flag("--config", &config);
    let said = client.refusal();
    assert!(!sandbox.path("store").exists());
    (config, said)
}

#[test]
fn an_unknown_key_in_the_file_is_an_error() {
    let (config, text) = refused_file("stor = \"/tmp/x\"");
    assert!(text.contains(config.to_str().unwrap()), "{text}");
    assert!(text.contains("`stor`"), "{text}");
}

#[test]
fn a_relative_path_in_the_file_is_an_error() {
    for (key, path) in [
        ("store", "cache"),
        ("store", "~other/cache"),
        ("socket", "run/d.sock"),
    ] {
        let (config, text) = refused_file(&format!("{key} = {path:?}"));
        for part in [config.to_str().unwrap(), key, path, "must be absolute"] {
            assert!(text.contains(part), "{text}");
        }
    }
}

#[test]
fn a_path_in_the_file_can_start_at_the_home_folder() {
    let sandbox = Sandbox::new();
    let config = sandbox.path("config.toml");
    write_config(
        &config,
        "store = \"~/stores/one\"\nsocket = \"~/run/d.sock\"",
    );
    let daemon = sandbox.client().flag("--config", &config).start();
    assert_eq!(daemon.socket, sandbox.path("home/run/d.sock"));
    assert!(sandbox.path("home/stores/one/store.json").exists());
    assert!(!sandbox.path("~").exists());
}

#[test]
fn max_entry_bytes_from_the_file_is_used() {
    let sandbox = Sandbox::new();
    let config = sandbox.path("config.toml");
    write_config(&config, "max_entry_bytes = 1000");
    let daemon = sandbox.store("store").flag("--config", &config).start();
    let refused = daemon.client.try_put("large", &xorshift(1, 1001));
    let out = refused.expect_err("the put must be refused");
    let text = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{text}");
    assert!(text.contains("too large"), "{text}");
    daemon.put("fits", &xorshift(1, 1000));
}

/// The number of lines in the timings file `path`; 0 when there is no file.
fn timing_lines(path: &Path) -> usize {
    std::fs::read_to_string(path).map_or(0, |text| text.lines().count())
}

#[test]
fn timings_from_the_file_is_used_and_the_variable_and_the_flag_win() {
    let sandbox = Sandbox::new();
    let config = sandbox.path("config.toml");
    // `~/` is the home folder of the user, as for the other paths of the file.
    write_config(&config, "timings = \"~/file.jsonl\"");
    std::fs::create_dir_all(sandbox.path("home")).unwrap();
    let (file, env, flag) = (
        sandbox.path("home/file.jsonl"),
        sandbox.path("env.jsonl"),
        sandbox.path("flag.jsonl"),
    );
    let client = sandbox.store("store").flag("--config", &config);
    // One put per daemon: the daemon writes each line before it ends.
    let put_once = |client: Client| {
        let daemon = client.start();
        daemon.put("key", b"bytes");
        assert!(daemon.terminate().success());
    };
    put_once(client.clone());
    assert_eq!(timing_lines(&file), 1);
    let client = client.env("SLICECACHE_TIMINGS", &env);
    put_once(client.clone());
    assert_eq!((timing_lines(&file), timing_lines(&env)), (1, 1));
    put_once(client.flag("--timings", &flag));
    let counts = (timing_lines(&file), timing_lines(&env), timing_lines(&flag));
    assert_eq!(counts, (1, 1, 1));
}

#[test]
fn a_relative_timings_file_in_the_file_is_an_error() {
    let (config, text) = refused_file("timings = \"t.jsonl\"");
    for part in [config.to_str().unwrap(), "timings", "must be absolute"] {
        assert!(text.contains(part), "{text}");
    }
}

#[test]
fn no_home_and_no_store_is_an_error() {
    let sandbox = Sandbox::new();
    let no_home = |client: Client| without_xdg(client).without_env("HOME");
    let text = no_home(sandbox.client()).refusal();
    assert!(text.contains("--store"), "{text}");
    no_home(sandbox.store("store")).start();
}

#[test]
fn wrong_network_settings_are_errors_that_do_not_show_the_key() {
    let (_, text) = refused_file("group_key = \"our secret\"");
    assert!(text.contains("openssl rand -hex 32"), "{text}");
    assert!(!text.contains("our secret"), "{text}");
    for line in [
        GROUP_KEY.to_string(),
        format!("group_key = {GROUP_KEY}"),
        format!("group_key = \"{GROUP_KEY}"),
        format!("groupkey = {GROUP_KEY:?}"),
        format!("group_key = [{GROUP_KEY:?}]"),
    ] {
        let (_, text) = refused_file(&format!("mdns = true\n{line}"));
        assert!(text.contains("line 2"), "{text}");
        assert!(!text.contains(&GROUP_KEY[..8]), "{text}");
    }
    let (_, text) = refused_file("peers = [\"host:1\"]");
    assert!(text.contains("no group key"), "{text}");
    for peer in ["host", "host:", "host:0", "host:99999"] {
        let (_, text) = refused_file(&format!("group_key = {GROUP_KEY:?}\npeers = [{peer:?}]"));
        assert!(text.contains("is not host:port"), "{text}");
        assert!(!text.contains(GROUP_KEY), "{text}");
    }
}

#[test]
fn the_help_says_what_the_program_is_and_how_to_share() {
    let out = Sandbox::new().client().command(&["--help"]).output();
    let text = String::from_utf8(out.unwrap().stdout).unwrap();
    assert!(text.starts_with("A build cache"), "{text}");
    assert!(text.contains("SLICECACHE_GROUP_KEY"), "{text}");
}
