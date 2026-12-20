//! The settings: flags, then environment, then a TOML file, then defaults.
//!
//! Only this file reads the environment.

use anyhow::{Context, Result, bail};
use clap::{Args, Parser};
use serde::Deserialize;
use slicecache_store_slicefs::StoreFolder;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const MAX_ENTRY_BYTES: u64 = 1 << 30;

/// The default of sccache too.
const MAX_STORE_BYTES: u64 = 10 << 30;

/// The settings of one daemon. Each subcommand uses the same ones, so a client finds the
/// daemon that was started with them.
pub struct Config {
    pub store: PathBuf,
    pub socket: PathBuf,
    /// The daemon refuses a larger entry.
    pub max_entry_bytes: u64,
    /// Over this size, the entries that were not used for the longest time go. `None`: no limit.
    pub max_store_bytes: Option<u64>,
}

/// Flags and environment. clap reads a variable when its flag is absent.
#[derive(Args)]
pub struct ConfigArgs {
    /// The config file [default: slicecache/config.toml in $XDG_CONFIG_HOME or ~/.config]
    #[arg(long, global = true, value_name = "FILE", env = "SLICECACHE_CONFIG")]
    config: Option<PathBuf>,
    /// The folder of the cache [default: slicecache in the cache folder of the user]
    #[arg(long, global = true, value_name = "DIR", env = "SLICECACHE_STORE")]
    store: Option<PathBuf>,
    /// The socket of the daemon [default: daemon.sock in the store folder]
    #[arg(long, global = true, value_name = "PATH", env = "SLICECACHE_SOCKET")]
    socket: Option<PathBuf>,
    /// The size of the largest entry that the daemon takes [default: 1073741824]
    #[arg(
        long,
        global = true,
        value_name = "N",
        env = "SLICECACHE_MAX_ENTRY_BYTES"
    )]
    max_entry_bytes: Option<u64>,
    /// The disk space of the cache. Over it, old entries are removed. 0 is no limit
    /// [default: 10737418240]
    #[arg(
        long,
        global = true,
        value_name = "N",
        env = "SLICECACHE_MAX_STORE_BYTES"
    )]
    max_store_bytes: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    store: Option<PathBuf>,
    socket: Option<PathBuf>,
    max_entry_bytes: Option<u64>,
    max_store_bytes: Option<u64>,
}

/// The settings of a program that has no flags of slicecache.
pub fn from_environment() -> Result<Config> {
    #[derive(Parser)]
    struct NoFlags {
        #[command(flatten)]
        config: ConfigArgs,
    }
    let args = NoFlags::try_parse_from(["slicecache"])?.config;
    // cargo starts this program in many folders, and the server runs in another one.
    for path in [&args.config, &args.store, &args.socket]
        .into_iter()
        .flatten()
    {
        if !path.is_absolute() {
            bail!("the path {path:?} in the environment must be absolute");
        }
    }
    resolve(args)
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
    let max_store_bytes = max_store_bytes.unwrap_or(MAX_STORE_BYTES);
    Ok(Config {
        store,
        socket,
        max_entry_bytes: max_entry_bytes.unwrap_or(MAX_ENTRY_BYTES),
        max_store_bytes: (max_store_bytes > 0).then_some(max_store_bytes),
    })
}

/// `None` when there is no such file.
fn read_file(path: &Path) -> Result<Option<FileConfig>> {
    let name = || format!("the config file {}", path.display());
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(name),
    };
    let file: FileConfig = toml::from_str(&text).with_context(name)?;
    // The daemon and a client can run in different folders, so a relative path would give
    // them different stores.
    for (key, value) in [("store", &file.store), ("socket", &file.socket)] {
        if let Some(value) = value.as_ref().filter(|value| !value.is_absolute()) {
            bail!(
                "{}: the path {value:?} of `{key}` must be absolute, and `~` is not expanded",
                name()
            );
        }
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
