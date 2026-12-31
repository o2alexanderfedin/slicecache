//! slicecache: a build cache that stores each piece of data one time.

pub mod ccache_helper;
mod client;
mod compiler_version;
mod config;
mod cpp_paths;
mod daemon;
mod http;
mod keep_alive;
mod late_cache;
mod pending_log;
mod sccache_main;
mod setup;
mod share_target;
mod timings;

pub use sccache_main::sccache_main;

/// The socket paths of a store, for the tests: they must not make them by hand.
#[doc(hidden)]
pub use config::{crsh_socket, old_sccache_socket, previous_sccache_socket, sccache_socket};

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use config::ConfigArgs;
use slicecache_api::{EntryKey, Namespace, Stats};
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::process::ExitCode;

const START: &str = "To start: `slicecache setup`. To share the cache with your other machines: \
                     `slicecache setup --share` on the first one, and `slicecache setup --join` \
                     on the others. All of them have the same group key: `group_key` in the \
                     config file, or SLICECACHE_GROUP_KEY";

/// A build cache that keeps each piece of data one time and shares it with your other machines
#[derive(Parser)]
#[command(version, after_help = format!("{START}\n\n{}", config::settings_help()))]
struct Cli {
    #[command(flatten)]
    config: ConfigArgs,
    #[command(subcommand)]
    command: Command,
}

// Each subcommand shows the settings with no flag too: clap gives the text after the flags of
// `Cli` only to `slicecache --help`.
#[derive(Subcommand)]
enum Command {
    /// Install the programs and switch the cache on for all cargo projects and CMake builds of this user
    #[command(after_help = config::settings_help())]
    Setup(setup::SetupArgs),
    /// Serve the cache until SIGTERM or SIGINT
    #[command(after_help = config::settings_help())]
    Daemon,
    /// Store a file under a key
    #[command(after_help = config::settings_help())]
    Put {
        #[command(flatten)]
        key: KeyArgs,
        /// The file to store
        file: PathBuf,
    },
    /// Get the bytes of a key. A miss has exit code 1
    #[command(after_help = config::settings_help())]
    Get {
        #[command(flatten)]
        key: KeyArgs,
        /// Write to this file and not to stdout
        #[arg(long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Show what the cache did since the daemon started and what it holds now
    #[command(after_help = config::settings_help())]
    Stats {
        /// Print one JSON object on one line
        #[arg(long)]
        json: bool,
    },
    /// Share equal disk blocks between cargo target folders. It needs no daemon
    #[command(after_help = config::settings_help())]
    ShareTarget {
        /// The target folders [default: of all git worktrees of this repository]
        folders: Vec<PathBuf>,
    },
}

#[derive(Args)]
struct KeyArgs {
    /// The namespace of the key: 1 to 32 characters of a-z, 0-9, - and _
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

/// The program `slicecache`.
pub fn main() -> ExitCode {
    run(Cli::parse()).unwrap_or_else(|e| {
        eprintln!("slicecache: {e:#}");
        ExitCode::from(2)
    })
}

fn run(cli: Cli) -> Result<ExitCode> {
    // Before the settings, because it uses none of them.
    if let Command::ShareTarget { folders } = cli.command {
        let report = share_target::run(folders)?;
        std::io::stdout().write_all(report.as_bytes())?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Command::Setup(args) = cli.command {
        setup::run(args, &cli.config)?;
        return Ok(ExitCode::SUCCESS);
    }
    let config = config::resolve(cli.config)?;
    let socket = &config.socket;
    match cli.command {
        Command::Daemon => daemon::run(&config)?,
        Command::Put { key, file } => client::put(socket, &key.parse()?, &file)?,
        Command::Get { key, output } => {
            if !client::get(socket, &key.parse()?, output.as_deref())? {
                eprintln!("miss");
                return Ok(ExitCode::from(1));
            }
        }
        Command::Stats { json } => {
            let stats = client::stats(socket)?;
            let text = if json {
                serde_json::to_string(&stats)? + "\n"
            } else {
                stats_text(&stats)
            };
            std::io::stdout().write_all(text.as_bytes())?;
        }
        Command::Setup(_) | Command::ShareTarget { .. } => unreachable!("they ran above"),
    }
    Ok(ExitCode::SUCCESS)
}

fn stats_text(stats: &Stats) -> String {
    // A label longer than the column still gets a blank before its number.
    let line = |label: &str, number: u64| format!("  {label:<23} {number}\n");
    let rules = stats.direct_not_allowed.iter();
    let rules = rules.map(|(rule, n)| line(&format!("direct not allowed: {rule}"), *n));
    [
        format!("Since the daemon started ({} s)\n", stats.uptime_seconds),
        line("hits", stats.hits),
        line("misses", stats.misses),
        line("puts", stats.puts),
        line("errors", stats.errors),
        line("lost puts", stats.lost_puts),
        line("direct puts", stats.direct_puts),
        line("direct entries dropped", stats.direct_dropped),
        line("direct removals lost", stats.direct_remove_failed),
        line("direct hits", stats.direct_hits),
        line("direct misses, no entry", stats.direct_misses_no_entry),
        line("direct misses, changed", stats.direct_misses_changed),
        line(
            "direct misses, not allowed",
            stats.direct_misses_not_allowed,
        ),
        line("direct misses, fault", stats.direct_misses_fault),
        line("direct verify checks", stats.verify_checks),
        line("direct verify mismatches", stats.verify_mismatches),
        line("direct verify failed", stats.verify_failed),
    ]
    .into_iter()
    .chain(rules)
    .chain([
        line("evicted entries", stats.evicted),
        line("not stored (full)", stats.refused),
        line("served from local store", stats.bytes_served_local),
        line("served from peers", stats.bytes_served_peers),
        line("received from peers", stats.bytes_received),
        line("sent to peers", stats.bytes_sent),
        line("wrong chunks of peers", stats.bad_chunks),
        line("peer timeouts", stats.peer_timeouts),
        line("other peer faults", stats.peer_faults),
        line("peers skipped by breaker", stats.peers_skipped),
        line("switched to another peer", stats.peer_switches),
        "Peers\n".to_owned(),
        line("connected", stats.peers),
        "Store\n".to_owned(),
        line("entries", stats.entries),
        line("entry bytes", stats.entry_bytes),
        line("bytes on disk", stats.disk_bytes),
        line("pending puts", stats.pending_puts),
    ])
    .collect::<Vec<_>>()
    .concat()
}
