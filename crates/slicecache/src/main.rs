//! slicecache: a build cache that stores each piece of data one time.

mod client;
mod daemon;
mod http;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use slicecache_api::{EntryKey, Namespace};
use slicecache_store_slicefs::StoreFolder;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// The folder of the cache
    #[arg(long, global = true, value_name = "DIR")]
    store: Option<PathBuf>,
    /// The socket of the daemon [default: daemon.sock in the store folder]
    #[arg(long, global = true, value_name = "PATH")]
    socket: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the cache until SIGTERM or SIGINT
    Daemon,
    /// Store a file under a key
    Put {
        #[command(flatten)]
        key: KeyArgs,
        file: PathBuf,
    },
    /// Get the bytes of a key. A miss has exit code 1
    Get {
        #[command(flatten)]
        key: KeyArgs,
        /// Write to this file and not to stdout
        #[arg(long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
}

#[derive(Args)]
struct KeyArgs {
    #[arg(long, default_value = "manual")]
    namespace: String,
    /// The bytes of the key, as they are
    key: OsString,
}

impl KeyArgs {
    fn parse(self) -> Result<EntryKey> {
        let ns = Namespace::parse(&self.namespace)?;
        Ok(EntryKey::new(ns, self.key.into_vec())?)
    }
}

impl Cli {
    fn store(&self) -> Result<PathBuf> {
        absolute(self.store.as_deref().context("--store DIR is missing")?)
    }

    fn socket(&self) -> Result<PathBuf> {
        match &self.socket {
            Some(path) => absolute(path),
            None => Ok(StoreFolder::default_socket(&self.store()?)),
        }
    }
}

fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).with_context(|| format!("the path {path:?}"))
}

fn main() -> ExitCode {
    run(Cli::parse()).unwrap_or_else(|e| {
        eprintln!("slicecache: {e:#}");
        ExitCode::from(2)
    })
}

fn run(cli: Cli) -> Result<ExitCode> {
    let socket = cli.socket()?;
    match cli.command {
        Command::Daemon => daemon::run(&cli.store()?, &socket)?,
        Command::Put { key, file } => client::put(&socket, &key.parse()?, &file)?,
        Command::Get { key, output } => {
            if !client::get(&socket, &key.parse()?, output.as_deref())? {
                eprintln!("miss");
                return Ok(ExitCode::from(1));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
