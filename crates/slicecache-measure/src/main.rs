//! `slicecache-measure`: measure dedup of an sccache directory in a SliceFS store.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use slicecache_measure::account::{self, MeasureConfig, Mode};
use slicecache_measure::baseline;
use slicecache_measure::build_profile;
use slicecache_measure::compare;
use slicecache_measure::entry::Limits;
use slicecache_measure::store::{Profile, check_output_path};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "slicecache-measure", version, about)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Store every entry of an sccache directory in a new SliceFS store and write the accounting.
    Ingest {
        /// The sccache directory. It is only read.
        #[arg(long)]
        cache: PathBuf,
        /// A new, empty directory for the SliceFS store.
        #[arg(long)]
        store: PathBuf,
        /// What bytes go into the store for each entry.
        #[arg(long, value_enum, default_value = "raw")]
        mode: Mode,
        /// Chunk profile MIN/AVG/MAX in KiB.
        #[arg(long, default_value = "4/8/32")]
        profile: Profile,
        /// The zstd level of new store objects.
        #[arg(long, default_value_t = 1)]
        zstd_level: i32,
        /// In decoded mode, count members that re-encode at zstd level 3 to the stored frame.
        #[arg(long)]
        check_reencode: bool,
        /// Where to write the JSON accounting.
        #[arg(long)]
        json: PathBuf,
    },
    /// Compare two sccache directories key by key and say how differing entries differ.
    Compare {
        /// The first sccache directory. It is only read.
        #[arg(long)]
        a: PathBuf,
        /// The second sccache directory. It is only read.
        #[arg(long)]
        b: PathBuf,
        /// Where to write the JSON report.
        #[arg(long)]
        json: PathBuf,
    },
    /// Add the object files of a build folder, and the files a compile writes beside them (as
    /// the dependency file), to a cumulative baseline: whole-file duplicates
    /// are dropped by BLAKE3, and each new file counts with its zstd level 1 size. Prints JSON.
    Baseline {
        /// The state file. It is created when missing.
        #[arg(long)]
        state: PathBuf,
        /// The build folder. It is only read.
        dir: PathBuf,
    },
    /// Turn the sccache log, the stage records and the time files of one build into one JSON
    /// profile: CPU split, stage distributions for hits and misses, and a check of the records
    /// against the slicecache stats. The profile holds no cache key, output name or path.
    ProfileBuild {
        /// The sccache server log (`SCCACHE_LOG=warn,sccache::compiler=debug,sccache::server=debug`).
        /// A build with no sccache server has none: the profile then has no compiles.
        #[arg(long)]
        log: Option<PathBuf>,
        /// The stage records that `SLICECACHE_TIMINGS` wrote (JSONL, format version 1).
        #[arg(long)]
        timings: Option<PathBuf>,
        /// The `/usr/bin/time -p` output of the build.
        #[arg(long)]
        build_time: Option<PathBuf>,
        /// The `/usr/bin/time -p` output of the sccache server.
        #[arg(long)]
        server_time: Option<PathBuf>,
        /// The own CPU time of the server, as `ps -o cputime=` prints it.
        #[arg(long)]
        server_own: Option<String>,
        /// A folder with one `/usr/bin/time -p` output per client call.
        #[arg(long)]
        client_times: Option<PathBuf>,
        /// The `slicecache stats --json` output after the build.
        #[arg(long)]
        stats: Option<PathBuf>,
        /// A macOS `sample <server pid> <secs> -file <file>` output, split into sampled shares.
        #[arg(long)]
        sample: Option<PathBuf>,
        /// Where to write the JSON profile.
        #[arg(long)]
        out: PathBuf,
    },
}

fn read_text(path: &std::path::Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))
}

fn read_opt(path: Option<&PathBuf>) -> Result<Option<String>> {
    path.map(|p| read_text(p)).transpose()
}

/// The texts of the regular files of `dir`, in name order.
fn read_dir_texts(dir: &std::path::Path) -> Result<Vec<String>> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("read {}", dir.display()))? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            paths.push(entry.path());
        }
    }
    paths.sort();
    paths.iter().map(|p| read_text(p)).collect()
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Ingest {
            cache,
            store,
            mode,
            profile,
            zstd_level,
            check_reencode,
            json,
        } => {
            check_output_path(&[cache.as_path()], &json)?;
            let cfg = MeasureConfig {
                cache,
                store,
                mode,
                profile,
                zstd_level,
                check_reencode,
            };
            let acc = account::measure(&cfg)?;
            let text = serde_json::to_string_pretty(&acc)?;
            std::fs::write(&json, text + "\n")
                .with_context(|| format!("write {}", json.display()))?;
            println!("cache          {}", acc.cache_dir);
            println!(
                "profile        {} (zstd level {})",
                acc.profile, acc.zstd_level
            );
            println!("orig           {} bytes", acc.orig_bytes);
            println!("logical        {} bytes", acc.logical_bytes);
            println!(
                "whole dups     {} files, {} bytes",
                acc.whole_entry_dups.count, acc.whole_entry_dups.bytes
            );
            println!("unique chunks  {} bytes", acc.chunks.unique_bytes);
            println!("stored payload {} bytes", acc.stored_payload_bytes);
            println!("index          {} bytes", acc.index_bytes);
            println!("store apparent {} bytes", acc.store_apparent_bytes);
            println!("store alloc    {} bytes", acc.store_allocated_bytes);
            println!("apparent/orig  {:.4}", acc.ratios.apparent_over_orig);
            if let Err(msg) = acc.check_identities() {
                bail!("{msg} (JSON written to {})", json.display());
            }
            Ok(())
        }
        Cmd::Compare { a, b, json } => {
            check_output_path(&[a.as_path(), b.as_path()], &json)?;
            let report = compare::compare(&a, &b, &Limits::default())?;
            let text = serde_json::to_string_pretty(&report)?;
            std::fs::write(&json, text + "\n")
                .with_context(|| format!("write {}", json.display()))?;
            let k = &report.keys;
            let v = &report.verdicts;
            println!("a              {}", report.a);
            println!("b              {}", report.b);
            println!(
                "keys           a {}, b {}, common {}, only a {}, only b {}",
                k.a, k.b, k.common, k.only_a, k.only_b
            );
            println!("identical      {}", report.identical);
            println!("differ         {}", report.differ);
            println!(
                "verdicts       order_only {}, header_only {}, member_bytes_differ {}, \
                 member_set_differ {}, non_zip_differ {}, unreadable {}",
                v.order_only,
                v.header_only,
                v.member_bytes_differ,
                v.member_set_differ,
                v.non_zip_differ,
                v.unreadable
            );
            println!("verdict        {}", report.summary_verdict);
            println!("cause          {}", report.cause);
            Ok(())
        }
        Cmd::ProfileBuild {
            log,
            timings,
            build_time,
            server_time,
            server_own,
            client_times,
            stats,
            sample,
            out,
        } => {
            let inputs = build_profile::Inputs {
                log: read_opt(log.as_ref())?.unwrap_or_default(),
                timings: read_opt(timings.as_ref())?,
                build_time: read_opt(build_time.as_ref())?,
                server_time: read_opt(server_time.as_ref())?,
                server_own,
                client_times: client_times.as_deref().map(read_dir_texts).transpose()?,
                stats: read_opt(stats.as_ref())?,
                sample: read_opt(sample.as_ref())?,
            };
            let profile = build_profile::profile(&inputs)?;
            std::fs::write(&out, serde_json::to_string_pretty(&profile)? + "\n")
                .with_context(|| format!("write {}", out.display()))?;
            Ok(())
        }
        Cmd::Baseline { state, dir } => {
            if state.starts_with(&dir) {
                bail!(
                    "the state file {} lies in the build folder",
                    state.display()
                );
            }
            let report = baseline::run(&state, &dir)?;
            println!("{}", serde_json::to_string(&report)?);
            Ok(())
        }
    }
}
