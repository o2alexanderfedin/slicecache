//! The settings: flags, then environment, then a TOML file, then defaults.
//!
//! Only this file reads the environment.

use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, Parser, ValueEnum};
use serde::Deserialize;
use slicecache_core::{Durability, SizeLimit};
use slicecache_net_libp2p::GroupKey;
use slicecache_store_slicefs::StoreFolder;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_ENTRY_BYTES: u64 = 1 << 30;

/// A lazy batch starts at the latest this long after its first put. One batch costs about
/// 100 ms on macOS (the sync of the data and the commit of the index), so a batch each second
/// keeps the sync load near a tenth of one disk, and the puts that a SIGKILL can lose are
/// those of about the last second.
const SYNC_INTERVAL_MS: u64 = 1000;

/// A lazy batch starts at once when this many puts wait for it. With 4 times this many, a put
/// waits for its batch, so a disk that stalls cannot make the pending puts grow without end.
const SYNC_MAX_PENDING: usize = 256;

/// The mode when no flag, variable or file sets it, on each OS. A lost lazy put is only a miss,
/// and on some disks a sync is slow (median group sync: 82.47 ms on macOS with `F_FULLFSYNC`,
/// 11.55 ms on a Linux VM with btrfs), so the cache does not wait for it. The `Linux default:`
/// and `macOS default:` lines of docs/measurements/durability.md say the same (a test checks
/// this).
const DEFAULT_DURABILITY: DurabilityMode = DurabilityMode::Lazy;

/// With no size limit set, the cache may use this share of the disk space that it can have
/// (what it uses and what is free), but at least 10 GiB and at most 200 GiB. One large build
/// makes more than 10 GiB.
const AUTO_LIMIT: SizeLimit = SizeLimit::FreeShare {
    percent: 25,
    min: 10 << 30,
    max: 200 << 30,
};

/// The settings of one daemon. Each subcommand uses the same ones, so a client finds the
/// daemon that was started with them.
pub struct Config {
    pub store: PathBuf,
    pub socket: PathBuf,
    /// The daemon refuses a larger entry.
    pub max_entry_bytes: u64,
    /// Over this size, the entries that were not used for the longest time go.
    pub size_limit: SizeLimit,
    /// `None`: this machine is alone, and nothing listens.
    pub network: Option<Network>,
    /// The file for one JSON line of stage times per request. `None`: no times are taken.
    pub timings: Option<PathBuf>,
    /// When a put is acknowledged: after its sync, or before it.
    pub durability: Durability,
    /// C/C++: the project root of the config file. `SLICECACHE_PROJECT_ROOT` in the environment
    /// of a compile wins over it.
    pub project_root: Option<PathBuf>,
    /// C/C++: the extra roots of the config file. `SLICECACHE_EXTRA_ROOTS` in the environment
    /// of a compile wins over them.
    pub extra_roots: Vec<PathBuf>,
    /// C/C++: a hit can skip the preprocessor (direct mode). The sccache server reads it when it
    /// starts.
    pub direct_mode: bool,
    /// C/C++: with direct mode, check each direct hit against the preprocessor (verify mode).
    /// The sccache server reads it when it starts.
    pub verify_direct: bool,
}

/// The value of the setting `durability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DurabilityMode {
    /// A put is acknowledged after its data and its index entry are on the disk.
    Immediate,
    /// A put is acknowledged before its sync. A SIGKILL can lose the last puts; each of them is
    /// then a miss.
    Lazy,
}

/// How to share the cache with other machines.
pub struct Network {
    pub group_key: GroupKey,
    /// Machines to connect to, each as `host:port`.
    pub peers: Vec<String>,
    /// 0 is any free port.
    pub port: u16,
    /// Look for machines in the local network.
    pub mdns: bool,
}

// Flags and environment. clap reads a variable when its flag is absent. This is no doc comment,
// because clap would show it as the description of the program.
#[derive(Args)]
pub struct ConfigArgs {
    /// The config file [key in the file: none, because it names the file] [default:
    /// slicecache/config.toml in $XDG_CONFIG_HOME or ~/.config]
    #[arg(long, global = true, value_name = "FILE", env = "SLICECACHE_CONFIG")]
    config: Option<PathBuf>,
    /// The folder of the cache [key in the file: store] [default: slicecache in the cache folder
    /// of the user]
    #[arg(long, global = true, value_name = "DIR", env = "SLICECACHE_STORE")]
    store: Option<PathBuf>,
    /// The socket of the daemon [key in the file: socket] [default: daemon.sock in the store
    /// folder]
    #[arg(long, global = true, value_name = "PATH", env = "SLICECACHE_SOCKET")]
    socket: Option<PathBuf>,
    /// The size of the largest entry that the daemon takes [key in the file: max_entry_bytes]
    /// [default: 1073741824]
    #[arg(
        long,
        global = true,
        value_name = "N",
        env = "SLICECACHE_MAX_ENTRY_BYTES"
    )]
    max_entry_bytes: Option<u64>,
    /// The disk space of the cache. Over it, old entries are removed. 0 is no limit
    /// [key in the file: max_store_bytes] [default: 25% of the space that the cache can have (what it uses and what is free), at
    /// least 10 GiB and at most 200 GiB]
    #[arg(
        long,
        global = true,
        value_name = "N",
        env = "SLICECACHE_MAX_STORE_BYTES"
    )]
    max_store_bytes: Option<u64>,
    // The group key has no flag, because other users can see the flags of a process.
    /// Machines to share the cache with, as host:port,host:port. It needs a group key
    /// [key in the file: peers] [default: none]
    #[arg(
        long,
        global = true,
        value_name = "LIST",
        env = "SLICECACHE_PEERS",
        value_delimiter = ','
    )]
    peers: Option<Vec<String>>,
    /// The UDP and TCP port for other machines [key in the file: peer_port] [default: any free
    /// port]
    #[arg(long, global = true, value_name = "PORT", env = "SLICECACHE_PEER_PORT")]
    peer_port: Option<u16>,
    /// Find other machines in the local network [key in the file: mdns] [default: true]
    #[arg(long, global = true, value_name = "BOOL", env = "SLICECACHE_MDNS")]
    mdns: Option<bool>,
    /// A file for one JSON line of stage times per request, for measurement [key in the file:
    /// timings] [default: none, off]
    #[arg(long, global = true, value_name = "FILE", env = "SLICECACHE_TIMINGS")]
    timings: Option<PathBuf>,
    /// When a put is acknowledged: after its sync (immediate), or before it (lazy)
    /// [key in the file: durability] [default: lazy]
    #[arg(
        long,
        global = true,
        value_name = "MODE",
        env = "SLICECACHE_DURABILITY"
    )]
    durability: Option<DurabilityMode>,
    /// Lazy mode: the most time from the first put of a batch to its sync
    /// [key in the file: sync_interval_ms] [default: 1000]
    #[arg(
        long,
        global = true,
        value_name = "MS",
        env = "SLICECACHE_SYNC_INTERVAL_MS"
    )]
    sync_interval_ms: Option<u64>,
    /// Lazy mode: a batch syncs at once when this many puts wait for it
    /// [key in the file: sync_max_pending] [default: 256]
    #[arg(
        long,
        global = true,
        value_name = "N",
        env = "SLICECACHE_SYNC_MAX_PENDING"
    )]
    sync_max_pending: Option<usize>,
}

/// The settings of the environment that the ccache helper gives to the server that it starts.
/// They decide how the server shares, so a user who shares only through the environment gets a
/// server that shares. A server that the helper starts also writes the stage times, and syncs
/// as the settings of durability say.
pub const SERVER_SETTINGS: [&str; 11] = [
    "SLICECACHE_GROUP_KEY",
    "SLICECACHE_PEERS",
    "SLICECACHE_PEER_PORT",
    "SLICECACHE_MDNS",
    "SLICECACHE_MAX_STORE_BYTES",
    "SLICECACHE_TIMINGS",
    "SLICECACHE_DURABILITY",
    "SLICECACHE_SYNC_INTERVAL_MS",
    "SLICECACHE_SYNC_MAX_PENDING",
    "SLICECACHE_DIRECT_MODE", // the server that the helper starts serves C/C++ compiles
    "SLICECACHE_VERIFY_DIRECT",
];

/// The settings that the helper does not give to that server: the store and the config come
/// from the URL of the helper; the socket of one project must not move the server of all
/// projects; the helper reads its entry limit from the config file only, and the two limits
/// must agree; the project root and the extra roots are values of one compile; the socket of an old server is for
/// one run of `sccache --stop-server`. A test checks that each name of the
/// code is in one of the two lists.
#[cfg(test)]
const NOT_FOR_THE_SERVER: [&str; 7] = [
    "SLICECACHE_OLD_SERVER_SOCKET",
    "SLICECACHE_STORE",
    "SLICECACHE_CONFIG",
    "SLICECACHE_SOCKET",
    "SLICECACHE_MAX_ENTRY_BYTES",
    "SLICECACHE_PROJECT_ROOT",
    "SLICECACHE_EXTRA_ROOTS",
];

/// A setting that has no flag. `--help` shows it after the flags.
struct NoFlag {
    name: &'static str,
    about: &'static str,
    /// Why it has no flag.
    no_flag: &'static str,
    /// The key in the config file. Each setting with no flag has one.
    key: &'static str,
    default: &'static str,
}

/// sccache reads the two roots in its client at each compile, from the environment of the
/// build or the config file, and a compile has no flags of slicecache.
const READ_AT_EACH_COMPILE: &str = "sccache reads it at each compile, from the environment of \
                                    the build or the config file";

const NO_FLAG: [NoFlag; 5] = [
    NoFlag {
        name: "SLICECACHE_GROUP_KEY",
        about: "The key of the group of machines that share the cache: 64 hex characters, from \
                `openssl rand -hex 32`.",
        no_flag: "other users can see the flags of a process",
        key: "group_key",
        default: "none, share nothing",
    },
    NoFlag {
        name: "SLICECACHE_PROJECT_ROOT",
        about: "The project root of a C/C++ compile, when it holds the source: for a tree with \
                no .git. It wins over a .git below it. The key in the file applies to every \
                project of the user: each compile with its source in that folder gets it as \
                the root.",
        no_flag: READ_AT_EACH_COMPILE,
        key: "project_root",
        default: "the nearest folder with .git above the source, else the folder of the compile",
    },
    NoFlag {
        name: "SLICECACHE_EXTRA_ROOTS",
        about: "More folders, with : between them, that each C/C++ compile treats as the \
                project root: dependencies outside the project. The key in the file is a list. \
                All machines that share must give the same number of folders that exist.",
        no_flag: READ_AT_EACH_COMPILE,
        key: "extra_roots",
        default: "none",
    },
    NoFlag {
        name: DIRECT_MODE,
        about: "C/C++: a hit skips the preprocessor (direct mode); on by default. The value is \
                true or false.",
        no_flag: "the sccache server reads it when it starts, from its environment or the \
                  config file",
        key: "direct_mode",
        default: "true",
    },
    NoFlag {
        name: VERIFY_DIRECT,
        about: "C/C++: with direct mode, check each direct hit: the preprocessor runs, the \
                compile uses its result, and an entry with another result is removed and \
                counted (verify mode, for test builds; no speed gain while on). Without \
                direct mode it does nothing. The value is true or false.",
        no_flag: "the sccache server reads it when it starts, from its environment or the \
                  config file",
        key: "verify_direct",
        default: "false",
    },
];

/// The variable of the setting `direct_mode`.
const DIRECT_MODE: &str = "SLICECACHE_DIRECT_MODE";

/// The variable of the setting `verify_direct`.
const VERIFY_DIRECT: &str = "SLICECACHE_VERIFY_DIRECT";

/// The settings that have no key in the config file, with the reason. Each one has a flag, and
/// the help of that flag gives the reason (a test checks this).
#[cfg(test)]
const NO_FILE_KEY: [(&str, &str); 1] = [("SLICECACHE_CONFIG", "it names the file")];

/// The names that are not settings of the user, so `--help` and the docs do not show them.
/// `sccache --stop-server` gives the socket of an old server to a second run of itself.
#[cfg(test)]
const INTERNAL: [&str; 1] = ["SLICECACHE_OLD_SERVER_SOCKET"];

/// The text of `--help` after the flags: the settings with no flag, and the settings of sccache
/// that this sccache changes.
pub fn settings_help() -> String {
    let mut text = "Settings with no flag (a variable wins over the config file, and the file \
                    over the default):\n"
        .to_owned();
    for setting in &NO_FLAG {
        let about = format!(
            "{} It has no flag, because {} [key in the file: {}] [default: {}]",
            setting.about, setting.no_flag, setting.key, setting.default
        );
        text += &format!("  {}\n{}", setting.name, wrap(&about, 10, 96));
    }
    text + "\nSettings of sccache that this sccache sets (a value that you set wins):
  SCCACHE_BASEDIRS                the folder of each compile, so other folders share entries
  SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS
                                  all variables except OUT_DIR: their values stay in the key
  SCCACHE_C_CUSTOM_CACHE_BUSTER   C/C++ with no project root: your value, then the folders of
                                  the compile, so other folders do not share the entry
  SCCACHE_CACHE_LINKED            1: cache test programs and other programs (only on macOS)
  SCCACHE_IGNORE_SERVER_IO_ERROR  1: compile without the cache when there is no server
  SCCACHE_IDLE_TIMEOUT            0 with a group key, and for a server that the ccache helper
                                  starts: the server does not end
This sccache ignores SCCACHE_SERVER_UDS and SCCACHE_SERVER_PORT, because it has its own server."
}

/// `text` in lines of at most `width` characters, each with `indent` spaces first.
fn wrap(text: &str, indent: usize, width: usize) -> String {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("one line");
        if !line.is_empty() && indent + line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
        .iter()
        .map(|line| format!("{:indent$}{line}\n", ""))
        .collect()
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    store: Option<PathBuf>,
    socket: Option<PathBuf>,
    max_entry_bytes: Option<u64>,
    max_store_bytes: Option<u64>,
    group_key: Option<String>,
    peers: Option<Vec<String>>,
    peer_port: Option<u16>,
    mdns: Option<bool>,
    durability: Option<DurabilityMode>,
    sync_interval_ms: Option<u64>,
    sync_max_pending: Option<usize>,
    timings: Option<PathBuf>,
    project_root: Option<PathBuf>,
    extra_roots: Option<Vec<PathBuf>>,
    direct_mode: Option<bool>,
    verify_direct: Option<bool>,
}

/// The settings of a program that has no flags of slicecache.
pub fn from_environment() -> Result<Config> {
    #[derive(Parser)]
    struct NoFlags {
        #[command(flatten)]
        config: ConfigArgs,
    }
    let args = NoFlags::try_parse_from(["slicecache"])?.config;
    check_absolute(&args)?;
    resolve(args)
}

/// cargo starts a program with no flags in many folders, and the server runs in another one,
/// so each path of the environment must be absolute.
fn check_absolute(args: &ConfigArgs) -> Result<()> {
    let paths = [&args.config, &args.store, &args.socket, &args.timings];
    for path in paths.into_iter().flatten() {
        if !path.is_absolute() {
            bail!("the path {path:?} in the environment must be absolute");
        }
    }
    Ok(())
}

/// The config file, and the group key in it. The file may be absent.
pub fn group_key_in_file(args: &ConfigArgs) -> Result<(PathBuf, Option<String>)> {
    if std::env::var_os("SLICECACHE_GROUP_KEY").is_some() {
        bail!("the variable SLICECACHE_GROUP_KEY is set and wins over the config file; unset it");
    }
    let path = match &args.config {
        Some(path) => absolute(path)?,
        None => default_file().context("HOME is not set")?,
    };
    let key = read_file(&path)?.and_then(|file| file.group_key);
    Ok((path, key.filter(|key| !key.is_empty())))
}

/// The folder of the sockets of the store owners of this user. Not $TMPDIR: it can be long, and
/// can differ between two shells.
pub fn sockets_folder() -> PathBuf {
    PathBuf::from(format!(
        "/tmp/slicecache-{}",
        rustix::process::getuid().as_raw()
    ))
}

/// True when `meta` (from `symlink_metadata`) is a real folder, not a symbolic link, that
/// this user owns. The sccache front and the ccache helper both check a socket folder so.
pub fn own_real_folder(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.is_dir() && meta.uid() == rustix::process::geteuid().as_raw()
}

/// The socket on which the owner of `store` serves the frames of ccache storage helpers. It
/// depends only on the store, because the helper knows only the store and the config file. The
/// path is far below the limit of a socket path.
pub fn crsh_socket(store: &Path) -> PathBuf {
    sockets_folder().join(format!(
        "{}.crsh",
        socket_stem(store.as_os_str().as_bytes())
    ))
}

/// The socket of the sccache server of `store`: each store has its own server.
pub fn sccache_socket(store: &Path) -> PathBuf {
    sockets_folder().join(sccache_socket_name(&socket_stem(
        store.as_os_str().as_bytes(),
    )))
}

/// The generation of the requests between the sccache client and its server. It is in the
/// name of the socket, so a client never sends requests to a server of an older generation:
/// such a server listens on another name. Generation 2: the client sends the jobserver of the
/// build (two descriptors) with the first bytes of a compile request. A server of an older
/// release reads the request with plain reads, and on macOS the kernel then gives it the
/// descriptors, which stay open in that server until it ends.
const SERVER_GENERATION: u32 = 2;

/// The name of the socket of an sccache server whose name comes from `stem`.
pub fn sccache_socket_name(stem: &str) -> String {
    format!("{stem}-{SERVER_GENERATION}.sock")
}

/// The socket of the sccache server of `store` in the releases after 0.4.0 that come before
/// [`SERVER_GENERATION`] 2. Only the stop of old servers uses it (`sccache --stop-server`, and a
/// new server at its start), to stop such a server after an update: else it keeps the lock of
/// the store.
pub fn previous_sccache_socket(store: &Path) -> PathBuf {
    sockets_folder().join(format!(
        "{}.sock",
        socket_stem(store.as_os_str().as_bytes())
    ))
}

/// The name of a socket for `bytes` (a store path): the first 8 bytes of their BLAKE3 hash, in
/// hex. The separate programs (`slicecache`, `sccache`, the ccache helper) must find the same
/// name, also when they come from other builds or toolchains, so the hash is a fixed one.
pub fn socket_stem(bytes: &[u8]) -> String {
    hex::encode(&blake3::hash(bytes).as_bytes()[..8])
}

/// The socket of the sccache server of `store` in releases up to 0.4.0, which named it with
/// `DefaultHasher`. Only the stop of old servers uses it (`sccache --stop-server`, and a new
/// server at its start), to stop such a server after an update: else it keeps the lock of the
/// store. Remove it a few releases later.
pub fn old_sccache_socket(store: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    store.hash(&mut hasher);
    sockets_folder().join(format!("{:016x}.sock", hasher.finish()))
}

/// The config file (it may be absent) and the store folder, as a daemon with these settings
/// finds them: the flag or variable, else the default file; the flag or variable, else the
/// file, else the default store. A config file that cannot be read is an error, and so is an
/// absent file that the flag or variable names, as in [`resolve`].
pub fn config_and_store(args: &ConfigArgs) -> Result<(PathBuf, PathBuf)> {
    let config = match &args.config {
        Some(path) => absolute(path)?,
        None => default_file().context("HOME is not set")?,
    };
    let file = match (read_file(&config)?, &args.config) {
        (Some(file), _) => file,
        (None, None) => FileConfig::default(),
        (None, Some(path)) => {
            bail!("the config file {} does not exist", path.display())
        }
    };
    let store = match &args.store {
        Some(path) => absolute(path)?,
        None => file.store.or_else(default_store).context(
            "there is no folder for the store, because HOME is not set; give one with --store",
        )?,
    };
    Ok((config, store))
}

/// What the ccache helper needs: the owner socket of its store, the socket of the sccache
/// server of its store, and the largest value.
#[derive(Debug)]
pub struct HelperSettings {
    pub owner_socket: PathBuf,
    pub server_socket: PathBuf,
    pub max_entry_bytes: u64,
}

/// The settings of the ccache helper, from the config file and the store of its URL. It reads
/// no variable: the helper gets the environment of the first ccache process, which can be of
/// another project.
pub fn helper_settings(config: &Path, store: &Path) -> Result<HelperSettings> {
    let file = read_file(config)?.unwrap_or_default();
    Ok(HelperSettings {
        owner_socket: crsh_socket(store),
        server_socket: sccache_socket(store),
        max_entry_bytes: file.max_entry_bytes.unwrap_or(MAX_ENTRY_BYTES),
    })
}

/// The folder for the log of the ccache helper: `$XDG_STATE_HOME/slicecache`, else
/// `~/.local/state/slicecache`.
pub fn state_folder() -> Result<PathBuf> {
    let folder = folder("XDG_STATE_HOME").or_else(|| Some(folder("HOME")?.join(".local/state")));
    Ok(folder.context("HOME is not set")?.join("slicecache"))
}

/// The home folder of the user.
pub fn home() -> Result<PathBuf> {
    folder("HOME").context("HOME is not set")
}

/// Where `slicecache setup` puts the programs.
pub fn programs_folder() -> Result<PathBuf> {
    Ok(home()?.join(".local/share/slicecache/bin"))
}

/// The file for `sh` that `slicecache setup` writes for CMake, next to the programs folder.
pub fn env_file() -> Result<PathBuf> {
    Ok(home()?.join(".local/share/slicecache/env.sh"))
}

/// The variables of the environment of this program, minus those that are not UTF-8. Setup
/// sees only these: not the variables of other shells, or of an IDE.
pub fn variables() -> BTreeMap<String, String> {
    let vars = std::env::vars_os();
    vars.filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .collect()
}

/// The folder of the settings of cargo that are for all projects.
pub fn cargo_home() -> Result<PathBuf> {
    match std::env::var_os("CARGO_HOME").filter(|path| !path.is_empty()) {
        Some(path) => absolute(Path::new(&path)),
        None => Ok(folder("HOME").context("HOME is not set")?.join(".cargo")),
    }
}

/// The variables that make cargo ignore the settings of `slicecache setup`.
pub fn cargo_overrides(wrapper: &str) -> Vec<&'static str> {
    let differs = |name: &str, right: &[&str]| {
        std::env::var_os(name).is_some_and(|value| !right.iter().any(|right| value == *right))
    };
    let mut names = Vec::new();
    for name in ["RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER"] {
        if differs(name, &[wrapper]) {
            names.push(name);
        }
    }
    for name in ["CARGO_INCREMENTAL", "CARGO_BUILD_INCREMENTAL"] {
        if differs(name, &["0", "false"]) {
            names.push(name);
        }
    }
    names
}

/// Make the settings complete. This reads the config file and makes nothing.
pub fn resolve(args: ConfigArgs) -> Result<Config> {
    let file = match &args.config {
        Some(path) => read_file(path)?
            .with_context(|| format!("the config file {} does not exist", path.display()))?,
        None => match default_file() {
            Some(path) => read_file(&path)?.unwrap_or_default(),
            None => FileConfig::default(),
        },
    };
    let store = match args.store {
        Some(path) => absolute(&path)?,
        None => file.store.or_else(default_store).context(
            "there is no folder for the store, because HOME is not set; give one with --store",
        )?,
    };
    let socket = match args.socket {
        Some(path) => absolute(&path)?,
        None => file
            .socket
            .unwrap_or_else(|| StoreFolder::default_socket(&store)),
    };
    let max_entry_bytes = args.max_entry_bytes.or(file.max_entry_bytes);
    let max_store_bytes = args.max_store_bytes.or(file.max_store_bytes);
    let size_limit = match max_store_bytes {
        None => AUTO_LIMIT,
        Some(0) => SizeLimit::Fixed(u64::MAX),
        Some(bytes) => SizeLimit::Fixed(bytes),
    };
    let group_key = match std::env::var_os("SLICECACHE_GROUP_KEY") {
        Some(key) => Some(key.to_string_lossy().into_owned()),
        None => file.group_key,
    };
    let mut peers = args.peers.or(file.peers).unwrap_or_default();
    peers.retain(|peer| !peer.is_empty()); // SLICECACHE_PEERS= is an empty list
    let network = match group_key.filter(|key| !key.is_empty()) {
        Some(key) => Some(Network {
            // The text does not have the key, because it goes to logs.
            group_key: GroupKey::parse(&key).context(
                "the group key is not 64 random hex characters; make one with: openssl rand -hex 32",
            )?,
            peers: check_peers(peers)?,
            port: args.peer_port.or(file.peer_port).unwrap_or(0),
            mdns: args.mdns.or(file.mdns).unwrap_or(true),
        }),
        None if peers.is_empty() => None,
        None => bail!("there is a list of peers, but no group key"),
    };
    let timings = args.timings.as_deref().map(absolute).transpose()?;
    let timings = timings.or(file.timings);
    let interval = args.sync_interval_ms.or(file.sync_interval_ms);
    let interval = interval.unwrap_or(SYNC_INTERVAL_MS);
    if interval == 0 {
        bail!("the setting sync_interval_ms must be at least 1");
    }
    let max_pending = args.sync_max_pending.or(file.sync_max_pending);
    let max_pending = max_pending.unwrap_or(SYNC_MAX_PENDING);
    if max_pending == 0 {
        bail!("the setting sync_max_pending must be at least 1");
    }
    let mode = args.durability.or(file.durability);
    let durability = match mode.unwrap_or(DEFAULT_DURABILITY) {
        DurabilityMode::Immediate => Durability::Immediate,
        DurabilityMode::Lazy => Durability::Lazy {
            interval: Duration::from_millis(interval),
            max_pending,
        },
    };
    Ok(Config {
        store,
        socket,
        max_entry_bytes: max_entry_bytes.unwrap_or(MAX_ENTRY_BYTES),
        size_limit,
        network,
        timings,
        durability,
        project_root: file.project_root,
        extra_roots: file.extra_roots.unwrap_or_default(),
        direct_mode: switch(
            DIRECT_MODE,
            std::env::var_os(DIRECT_MODE),
            file.direct_mode,
            true,
        )?,
        verify_direct: switch(
            VERIFY_DIRECT,
            std::env::var_os(VERIFY_DIRECT),
            file.verify_direct,
            false,
        )?,
    })
}

/// A setting that is on or off, with no flag: the variable `name` (its value `variable`) wins
/// over the value of the file, and with neither the value is `default`. The values are those of
/// a flag such as `--mdns`: `true` and `false`, so `false` turns off a setting that is on by
/// default. An empty variable is not set, as for a flag.
fn switch(
    name: &str,
    variable: Option<OsString>,
    file: Option<bool>,
    default: bool,
) -> Result<bool> {
    match variable.as_ref().and_then(|value| value.to_str()) {
        _ if variable.as_ref().is_none_or(|value| value.is_empty()) => Ok(file.unwrap_or(default)),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => bail!("the variable {name} must be true or false, not {variable:?}"),
    }
}

fn check_peers(peers: Vec<String>) -> Result<Vec<String>> {
    for peer in &peers {
        let port = peer.rsplit_once(':').map(|(_, port)| port.parse::<u16>());
        if !matches!(port, Some(Ok(1..))) {
            bail!("the peer {peer:?} is not host:port");
        }
    }
    Ok(peers)
}

/// `None` when there is no such file.
fn read_file(path: &Path) -> Result<Option<FileConfig>> {
    let name = || format!("the config file {}", path.display());
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(name),
    };
    let mut file: FileConfig = toml::from_str(&text).map_err(|e| {
        // Not the whole error: it shows the line, which can have the group key.
        let start = e.span().map_or(0, |span| span.start);
        let before = text.get(..start).unwrap_or_default();
        let line = before.matches('\n').count() + 1;
        anyhow!("{}, line {line}: {}", name(), e.message())
    })?;
    // `~/` is the home folder of the user, so one file can serve all users. Other relative
    // paths are refused: the daemon and a client can run in different folders, so they would
    // get different stores.
    let path_of = |key: &str, path: PathBuf| -> Result<PathBuf> {
        let path = match path.strip_prefix("~") {
            Ok(rest) => home()
                .with_context(|| format!("{}: `{key}` starts with `~`", name()))?
                .join(rest),
            Err(_) => path,
        };
        if !path.is_absolute() {
            bail!(
                "{}: the path {path:?} of `{key}` must be absolute or start with `~/`",
                name()
            );
        }
        Ok(path)
    };
    let paths = [
        ("store", &mut file.store),
        ("socket", &mut file.socket),
        ("timings", &mut file.timings),
        ("project_root", &mut file.project_root),
    ];
    for (key, value) in paths {
        if let Some(path) = value.take() {
            *value = Some(path_of(key, path)?);
        }
    }
    if let Some(list) = file.extra_roots.take() {
        let list = list.into_iter().map(|path| path_of("extra_roots", path));
        file.extra_roots = Some(list.collect::<Result<_>>()?);
    }
    Ok(Some(file))
}

fn default_file() -> Option<PathBuf> {
    let folder = folder("XDG_CONFIG_HOME").or_else(|| Some(folder("HOME")?.join(".config")))?;
    Some(folder.join("slicecache/config.toml"))
}

fn default_store() -> Option<PathBuf> {
    let folder = if cfg!(target_os = "macos") {
        folder("HOME")?.join("Library/Caches")
    } else {
        folder("XDG_CACHE_HOME").or_else(|| Some(folder("HOME")?.join(".cache")))?
    };
    Some(folder.join("slicecache"))
}

/// The folder that a variable names. An empty or relative one is ignored, as the XDG rules
/// say.
fn folder(variable: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os(variable)?);
    path.is_absolute().then_some(path)
}

fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).with_context(|| format!("the path {path:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use slicecache_core::SizeLimit;

    fn args(config: PathBuf, max_store_bytes: Option<u64>) -> ConfigArgs {
        ConfigArgs {
            config: Some(config),
            store: Some(PathBuf::from("/tmp/slicecache-test-store")),
            socket: None,
            max_entry_bytes: None,
            max_store_bytes,
            peers: None,
            peer_port: None,
            mdns: None,
            timings: None,
            durability: None,
            sync_interval_ms: None,
            sync_max_pending: None,
        }
    }

    /// The config of `file`, with `change` made to the flags.
    fn config(file: &str, change: impl FnOnce(&mut ConfigArgs)) -> Result<Config> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        std::fs::write(&path, file).unwrap();
        let mut args = args(path, None);
        change(&mut args);
        resolve(args)
    }

    fn durability(file: &str, change: impl FnOnce(&mut ConfigArgs)) -> Durability {
        config(file, change).unwrap().durability
    }

    fn refusal(file: &str, change: impl FnOnce(&mut ConfigArgs)) -> String {
        let refused = config(file, change)
            .err()
            .expect("the config must be refused");
        format!("{refused:#}")
    }

    #[test]
    fn config_with_no_setting_the_mode_is_lazy_on_each_os() {
        let lazy = Durability::Lazy {
            interval: Duration::from_millis(1000),
            max_pending: 256,
        };
        assert_eq!(durability("", |_| ()), lazy);
        assert_eq!(DEFAULT_DURABILITY, DurabilityMode::Lazy);
    }

    /// The default in the code is the `Linux default:` and the `macOS default:` line of the
    /// measurement. A change of one side without the other fails here.
    #[test]
    fn the_linux_default_follows_the_measurement() {
        let doc = include_str!("../../../docs/measurements/durability.md");
        let value = |prefix: &str| {
            let mut lines = doc.lines().filter_map(|line| line.strip_prefix(prefix));
            let value = lines.next().unwrap_or_else(|| panic!("no line {prefix}"));
            assert!(lines.next().is_none(), "two lines {prefix}");
            match value.trim() {
                "lazy" => DurabilityMode::Lazy,
                "immediate" => DurabilityMode::Immediate,
                other => panic!("the default {other} is not a mode"),
            }
        };
        assert_eq!(value("Linux default: "), DEFAULT_DURABILITY);
        assert_eq!(value("macOS default: "), DEFAULT_DURABILITY);
    }

    #[test]
    fn config_durability_lazy_in_the_file_has_the_default_numbers() {
        let lazy = Durability::Lazy {
            interval: Duration::from_millis(1000),
            max_pending: 256,
        };
        assert_eq!(durability("durability = \"lazy\"\n", |_| ()), lazy);
    }

    #[test]
    fn config_the_durability_flag_wins_over_the_file() {
        let flag = |args: &mut ConfigArgs| args.durability = Some(DurabilityMode::Immediate);
        let file = "durability = \"lazy\"\n";
        assert_eq!(durability(file, flag), Durability::Immediate);
        let flag = |args: &mut ConfigArgs| args.durability = Some(DurabilityMode::Lazy);
        assert!(matches!(durability("", flag), Durability::Lazy { .. }));
    }

    #[test]
    fn config_the_sync_numbers_of_the_file_reach_lazy_mode() {
        let file = "durability = \"lazy\"\nsync_interval_ms = 250\nsync_max_pending = 8\n";
        let lazy = Durability::Lazy {
            interval: Duration::from_millis(250),
            max_pending: 8,
        };
        assert_eq!(durability(file, |_| ()), lazy);
        let flags = |args: &mut ConfigArgs| {
            args.sync_interval_ms = Some(5);
            args.sync_max_pending = Some(3);
        };
        let lazy = Durability::Lazy {
            interval: Duration::from_millis(5),
            max_pending: 3,
        };
        assert_eq!(durability(file, flags), lazy);
    }

    #[test]
    fn config_direct_mode_is_on_with_no_setting_and_the_file_can_switch_it_off() {
        let direct = |file: &str| config(file, |_| ()).unwrap().direct_mode;
        assert!(direct(""));
        assert!(direct("direct_mode = true\n"));
        assert!(!direct("direct_mode = false\n"));
    }

    #[test]
    fn config_the_direct_mode_variable_wins_over_the_file() {
        let variable = |value: &str| Some(OsString::from(value));
        assert!(!switch(DIRECT_MODE, variable("false"), Some(true), true).unwrap());
        assert!(!switch(DIRECT_MODE, variable("false"), None, true).unwrap());
        assert!(switch(DIRECT_MODE, variable("true"), Some(false), true).unwrap());
        assert!(switch(DIRECT_MODE, variable("true"), None, true).unwrap());
        // An empty variable is not set.
        assert!(switch(DIRECT_MODE, variable(""), Some(true), true).unwrap());
        assert!(!switch(DIRECT_MODE, variable(""), Some(false), true).unwrap());
        assert!(switch(DIRECT_MODE, None, None, true).unwrap());
        let refused = switch(DIRECT_MODE, variable("yes"), None, true).unwrap_err();
        assert!(refused.to_string().contains(DIRECT_MODE), "{refused}");
    }

    #[test]
    fn config_direct_mode_is_on_and_verify_direct_is_off_with_no_setting() {
        let read = |file: &str| {
            let config = config(file, |_| ()).unwrap();
            (config.direct_mode, config.verify_direct)
        };
        assert_eq!(read(""), (true, false));
        assert_eq!(read("verify_direct = true\n"), (true, true));
        assert_eq!(read("verify_direct = false\n"), (true, false));
        // Verify mode does not switch on direct mode.
        let off = "direct_mode = false\nverify_direct = true\n";
        assert_eq!(read(off), (false, true));
    }

    #[test]
    fn config_the_verify_direct_variable_wins_over_the_file() {
        let variable = |value: &str| Some(OsString::from(value));
        assert!(!switch(VERIFY_DIRECT, variable("false"), Some(true), false).unwrap());
        assert!(switch(VERIFY_DIRECT, variable("true"), Some(false), false).unwrap());
        assert!(!switch(VERIFY_DIRECT, None, None, false).unwrap());
        let refused = switch(VERIFY_DIRECT, variable("yes"), None, false).unwrap_err();
        assert!(refused.to_string().contains(VERIFY_DIRECT), "{refused}");
    }

    #[test]
    fn config_a_verify_direct_that_is_not_a_bool_is_refused_and_the_error_names_the_file() {
        let text = refusal("verify_direct = \"yes\"\n", |_| ());
        assert!(
            text.contains("the config file") && text.contains("config.toml"),
            "{text}"
        );
    }

    #[test]
    fn config_a_direct_mode_that_is_not_a_bool_is_refused_and_the_error_names_the_file() {
        let text = refusal("direct_mode = \"yes\"\n", |_| ());
        assert!(
            text.contains("the config file") && text.contains("config.toml"),
            "{text}"
        );
    }

    #[test]
    fn config_the_timings_file_of_the_file_is_read_and_the_flag_wins() {
        let timings =
            |file: &str, change: fn(&mut ConfigArgs)| config(file, change).unwrap().timings;
        assert_eq!(timings("", |_| ()), None);
        let file = "timings = \"/tmp/file.jsonl\"\n";
        assert_eq!(
            timings(file, |_| ()),
            Some(PathBuf::from("/tmp/file.jsonl"))
        );
        let flag = |args: &mut ConfigArgs| args.timings = Some(PathBuf::from("/tmp/flag.jsonl"));
        assert_eq!(timings(file, flag), Some(PathBuf::from("/tmp/flag.jsonl")));
        let text = refusal("timings = \"t.jsonl\"\n", |_| ());
        assert!(text.contains("`timings` must be absolute"), "{text}");
    }

    /// The two C/C++ roots of the file are read. A relative path is refused, as for each path
    /// of the file. A folder that does not exist is kept: the compile hook skips it.
    #[test]
    fn config_the_cpp_roots_of_the_file_are_read() {
        let empty = config("", |_| ()).unwrap();
        assert_eq!(empty.project_root, None);
        assert!(empty.extra_roots.is_empty());
        let file = "project_root = \"/w/proj\"\nextra_roots = [\"/deps/gt\", \"/missing\"]\n";
        let read = config(file, |_| ()).unwrap();
        assert_eq!(read.project_root, Some(PathBuf::from("/w/proj")));
        let extra = [PathBuf::from("/deps/gt"), PathBuf::from("/missing")];
        assert_eq!(read.extra_roots, extra);
        let text = refusal("project_root = \"proj\"\n", |_| ());
        assert!(text.contains("`project_root` must be absolute"), "{text}");
        let text = refusal("extra_roots = [\"/a\", \"deps\"]\n", |_| ());
        assert!(text.contains("`extra_roots` must be absolute"), "{text}");
    }

    #[test]
    fn config_an_unknown_durability_is_refused_with_the_file_name() {
        let text = refusal("durability = \"fast\"\n", |_| ());
        assert!(text.contains("config.toml, line 1"), "{text}");
        assert!(text.contains("fast"), "{text}");
    }

    #[test]
    fn config_sync_numbers_of_zero_are_refused() {
        let text = refusal("sync_interval_ms = 0\n", |_| ());
        assert!(
            text.contains("sync_interval_ms must be at least 1"),
            "{text}"
        );
        let text = refusal("sync_max_pending = 0\n", |_| ());
        assert!(
            text.contains("sync_max_pending must be at least 1"),
            "{text}"
        );
        let flag = |args: &mut ConfigArgs| args.sync_interval_ms = Some(0);
        let text = refusal("", flag);
        assert!(
            text.contains("sync_interval_ms must be at least 1"),
            "{text}"
        );
    }

    /// The size limit from a flag (or variable) and a config file.
    fn limit(flag: Option<u64>, file: &str) -> SizeLimit {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        std::fs::write(&path, file).unwrap();
        resolve(args(path, flag)).unwrap().size_limit
    }

    #[test]
    fn socket_names_come_from_a_fixed_hash_of_the_store_path() {
        let store = Path::new("/home/a/.local/share/slicecache/store");
        let folder = sockets_folder();
        assert_eq!(crsh_socket(store), folder.join("aeda8ea9a24d1649.crsh"));
        assert_eq!(
            sccache_socket(store),
            folder.join("aeda8ea9a24d1649-2.sock")
        );
        assert_eq!(
            previous_sccache_socket(store),
            folder.join("aeda8ea9a24d1649.sock")
        );
        assert_ne!(old_sccache_socket(store), sccache_socket(store));
    }

    #[test]
    fn config_and_store_refuses_an_absent_file_that_is_named() {
        let folder = tempfile::tempdir().unwrap();
        let absent = folder.path().join("absent.toml");
        let text = format!(
            "{:#}",
            config_and_store(&args(absent.clone(), None)).unwrap_err()
        );
        assert!(text.contains("does not exist"), "{text}");
        assert!(resolve(args(absent, None)).is_err(), "the same as resolve");
        let file = folder.path().join("config.toml");
        std::fs::write(&file, "").unwrap();
        let (config, store) = config_and_store(&args(file.clone(), None)).unwrap();
        assert_eq!(config, file);
        assert_eq!(store, PathBuf::from("/tmp/slicecache-test-store"));
    }

    #[test]
    fn the_helper_settings_come_from_the_file_only() {
        let folder = tempfile::tempdir().unwrap();
        let store = folder.path().join("store");
        let absent = folder.path().join("absent.toml");
        let settings = helper_settings(&absent, &store).unwrap();
        assert_eq!(settings.max_entry_bytes, 1 << 30);
        assert_eq!(settings.owner_socket, crsh_socket(&store));
        assert_eq!(settings.server_socket, sccache_socket(&store));
        let file = folder.path().join("config.toml");
        std::fs::write(&file, "max_entry_bytes = 1000\n").unwrap();
        let settings = helper_settings(&file, &store).unwrap();
        assert_eq!(settings.max_entry_bytes, 1000);
        assert_eq!(settings.owner_socket, crsh_socket(&store));
        std::fs::write(&file, "max_entry_bytes = 1000\nnot toml\n").unwrap();
        let text = format!("{:#}", helper_settings(&file, &store).unwrap_err());
        assert!(text.contains("config.toml, line 2"), "{text}");
    }

    #[test]
    fn with_no_size_limit_set_the_limit_follows_the_free_space() {
        let auto = SizeLimit::FreeShare {
            percent: 25,
            min: 10 << 30,
            max: 200 << 30,
        };
        assert_eq!(limit(None, ""), auto);
    }

    #[test]
    fn a_size_limit_that_the_user_sets_is_fixed() {
        assert_eq!(limit(Some(5 << 30), ""), SizeLimit::Fixed(5 << 30));
        assert_eq!(
            limit(None, "max_store_bytes = 1000\n"),
            SizeLimit::Fixed(1000)
        );
        // The flag wins over the file.
        assert_eq!(
            limit(Some(7), "max_store_bytes = 1000\n"),
            SizeLimit::Fixed(7)
        );
    }

    #[test]
    fn a_size_limit_of_zero_is_no_limit() {
        assert_eq!(limit(Some(0), ""), SizeLimit::Fixed(u64::MAX));
        assert_eq!(
            limit(None, "max_store_bytes = 0\n"),
            SizeLimit::Fixed(u64::MAX)
        );
    }

    /// Each `SLICECACHE_*` name in the code of this crate: in a string, it starts with a quote.
    fn names_in_the_code() -> std::collections::BTreeSet<String> {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![src];
        let mut names = std::collections::BTreeSet::new();
        while let Some(path) = files.pop() {
            if path.is_dir() {
                for entry in std::fs::read_dir(&path).unwrap() {
                    files.push(entry.unwrap().path());
                }
                continue;
            }
            names.extend(names_in(&std::fs::read_to_string(&path).unwrap()));
        }
        names
    }

    /// Each quoted `SLICECACHE_*` name in `text`. A name has upper case letters, digits and `_`.
    fn names_in(text: &str) -> Vec<String> {
        let mut names = Vec::new();
        for (at, _) in text.match_indices("\"SLICECACHE_") {
            let rest = &text[at + 1..];
            let end = rest
                .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
                .unwrap_or(rest.len());
            if end > "SLICECACHE_".len() {
                names.push(rest[..end].to_owned());
            }
        }
        names
    }

    #[test]
    fn config_a_relative_timings_file_in_the_environment_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let mut args = args(folder.path().join("config.toml"), None);
        args.timings = Some(PathBuf::from("timings.jsonl"));
        let text = format!("{:#}", check_absolute(&args).unwrap_err());
        assert!(text.contains("must be absolute"), "{text}");
        args.timings = Some(folder.path().join("timings.jsonl"));
        check_absolute(&args).unwrap();
    }

    #[test]
    fn a_name_in_the_code_can_have_digits() {
        // Not one literal, so that this file has no such name for the test of the lists.
        let name = format!("{}S3_REGION", "SLICECACHE_");
        assert_eq!(names_in(&format!("x(\"{name}\")")), [name]);
    }

    #[test]
    fn each_setting_is_passed_to_the_server_of_the_helper_or_not_on_purpose() {
        let mut names: Vec<String> = command()
            .get_arguments()
            .filter_map(|arg| Some(arg.get_env()?.to_string_lossy().into_owned()))
            .collect();
        names.push("SLICECACHE_GROUP_KEY".to_owned());
        names.extend(names_in_the_code());
        for name in names {
            let passed = SERVER_SETTINGS.contains(&name.as_str());
            let not_passed = NOT_FOR_THE_SERVER.contains(&name.as_str());
            assert!(passed != not_passed, "{name} must be in one list");
        }
    }

    /// The flags and variables of the settings.
    fn command() -> clap::Command {
        use clap::CommandFactory;
        #[derive(Parser)]
        struct NoFlags {
            #[command(flatten)]
            config: ConfigArgs,
        }
        NoFlags::command()
    }

    /// The keys of the config file: the list in the refusal of an unknown key.
    fn file_keys() -> Vec<String> {
        let refused = toml::from_str::<FileConfig>("not_a_key = 1").err().unwrap();
        let message = refused.message();
        let (_, list) = message.split_once("expected one of ").expect(message);
        list.split(", ")
            .map(|key| key.trim_matches('`').to_owned())
            .collect()
    }

    fn key_of(name: &str) -> String {
        name.strip_prefix("SLICECACHE_").unwrap().to_lowercase()
    }

    /// What the help of the setting `name` says about its key in the file.
    fn key_text(name: &str) -> String {
        match NO_FILE_KEY.iter().find(|(no_key, _)| *no_key == name) {
            Some((_, reason)) => format!("[key in the file: none, because {reason}]"),
            None => format!("[key in the file: {}]", key_of(name)),
        }
    }

    /// Each setting of the user has a key in the config file with its own name, or is in
    /// NO_FILE_KEY with a reason. Its help says which. Each key of the file is a setting.
    #[test]
    fn each_setting_has_a_key_in_the_file_or_a_reason() {
        let keys = file_keys();
        assert!(keys.contains(&"store".to_owned()), "{keys:?}");
        let mut settings = std::collections::BTreeSet::new();
        for arg in command().get_arguments() {
            let Some(name) = arg.get_env() else { continue };
            let name = name.to_str().unwrap().to_owned();
            let help = arg.get_long_help().or(arg.get_help()).unwrap().to_string();
            assert!(help.contains(&key_text(&name)), "{name}: {help}");
            assert!(help.contains("[default: "), "{name}: {help}");
            settings.insert(name);
        }
        let help = settings_help().replace(['\n'], " ");
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for setting in &NO_FLAG {
            let at = help.find(&format!("{} ", setting.name)).unwrap();
            let text = &help[at..];
            let end = text.find("[default: ").unwrap();
            assert!(text[..end].contains(&key_text(setting.name)), "{text}");
            assert_eq!(setting.key, key_of(setting.name));
            assert!(keys.contains(&key_of(setting.name)), "{}", setting.name);
            settings.insert(setting.name.to_owned());
        }
        for name in names_in_the_code() {
            if !INTERNAL.contains(&name.as_str()) {
                settings.insert(name);
            }
        }
        for name in &settings {
            let key = key_of(name);
            let no_key = NO_FILE_KEY.iter().any(|(no_key, _)| no_key == name);
            assert!(
                keys.contains(&key) != no_key,
                "{name}: give it the key `{key}` in the file, or a reason in NO_FILE_KEY"
            );
        }
        for key in &keys {
            let found = settings.iter().any(|name| key_of(name) == *key);
            assert!(found, "the key {key} of the file is no setting");
        }
        for (name, reason) in NO_FILE_KEY {
            assert!(settings.contains(name) && !reason.is_empty(), "{name}");
        }
        for name in INTERNAL {
            assert!(names_in_the_code().contains(name), "{name}");
        }
    }

    #[test]
    fn the_settings_help_has_no_line_that_clap_wraps() {
        for line in settings_help().lines() {
            assert!(line.chars().count() <= 100, "{line}");
        }
        assert_eq!(wrap("a b c", 2, 5), "  a b\n  c\n");
    }
}
