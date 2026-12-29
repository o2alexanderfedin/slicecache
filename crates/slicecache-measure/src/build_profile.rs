//! Turn the raw output of one build into a profile: the sccache log of the server, the stage
//! records that `SLICECACHE_TIMINGS` writes, the `/usr/bin/time -p` files and the slicecache
//! stats. The profile holds only fixed stage names and numbers: no cache key, no output name and
//! no path.
//!
//! The log lines come from `env_logger`: `[<time> <LEVEL> <module>] [<out>]: <message>`, where
//! `<out>` is the output path of a C/C++ compile or the crate name of a Rust compile. A compile
//! is the run of lines of one `<out>` from its first stage line to its last; see [`Parser`].

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// The log messages that the parser reads, as format strings of the fork source
/// (`third_party/sccache`), with the file that holds each. `{}` stands for a value.
pub const TEMPLATES: &[(&str, &str)] = &[
    (KEY, "src/compiler/compiler.rs"),
    (HASH_KEY, "src/compiler/compiler.rs"),
    (HIT, "src/compiler/compiler.rs"),
    (MISS, "src/compiler/compiler.rs"),
    (COMPILE, "src/compiler/compiler.rs"),
    (ARTIFACT, "src/compiler/compiler.rs"),
    (EXTRACT, "src/compiler/compiler.rs"),
    (CACHE_WRITE, "src/server.rs"),
    (DEP_INFO, "src/compiler/rust.rs"),
    (FILE_NAMES, "src/compiler/rust.rs"),
    (HASH_EXTERNS, "src/compiler/rust.rs"),
    (HASH_SOURCES, "src/compiler/rust.rs"),
    (DEP_INFO_REUSED, "src/compiler/rust.rs"),
];

const KEY: &str = "generate_hash_key took {}";
const HASH_KEY: &str = "Hash key: {}";
const HIT: &str = "Cache hit in {}";
const MISS: &str = "Cache miss in {}";
const COMPILE: &str = "Compiled in {}, storing in cache";
const ARTIFACT: &str = "Created cache artifact in {}";
const EXTRACT: &str = "Extracted outputs in {}";
const CACHE_WRITE: &str = "Cache write finished in {}";
const DEP_INFO: &str = "dep-info run took {}";
const FILE_NAMES: &str = "file-names run took {}";
const HASH_EXTERNS: &str = "hashing {} externs took {}";
const HASH_SOURCES: &str = "hashing {} source files took {}";
const DEP_INFO_REUSED: &str = "dep-info reused";

/// The namespaces in which `slicecache-sccache` stores the entries of sccache.
const SCCACHE_NAMESPACES: [&str; 2] = ["sccache-plain", "sccache-zstd"];

/// The stage record format version that this parser reads.
const RECORD_VERSION: u64 = 1;

/// The inputs of one profile. All are optional.
#[derive(Debug, Default)]
pub struct Inputs {
    /// The sccache log of the server; empty for a build with no sccache server.
    pub log: String,
    /// The JSONL stage records of `SLICECACHE_TIMINGS` (format version 1).
    pub timings: Option<String>,
    /// The `/usr/bin/time -p` output of the build.
    pub build_time: Option<String>,
    /// The `/usr/bin/time -p` output of the sccache server.
    pub server_time: Option<String>,
    /// The `ps -o cputime=` text of the server: its own CPU time.
    pub server_own: Option<String>,
    /// The `/usr/bin/time -p` outputs of the clients, one text per client.
    pub client_times: Option<Vec<String>>,
    /// The `slicecache stats --json` output after the build.
    pub stats: Option<String>,
    /// A macOS `sample` file of the server, split into sampled shares.
    pub sample: Option<String>,
}

/// The distribution of one stage.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dist {
    pub n: usize,
    pub sum_s: f64,
    pub mean_ms: f64,
    pub p50_ms: f64,
    pub p90_ms: f64,
    pub max_ms: f64,
}

/// Parse a log duration `<secs>.<frac> s` (any number of fraction digits) to microseconds.
/// Digits after the sixth are cut.
pub fn parse_duration_us(text: &str) -> Option<u64> {
    let number = text.strip_suffix(" s")?;
    let (secs, frac) = number.split_once('.').unwrap_or((number, ""));
    if secs.is_empty() || !secs.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut micros = String::from(&frac[..frac.len().min(6)]);
    while micros.len() < 6 {
        micros.push('0');
    }
    Some(secs.parse::<u64>().ok()? * 1_000_000 + micros.parse::<u64>().ok()?)
}

/// True when a log duration `<secs>.<frac> s` has at least 6 fraction digits.
fn in_micros(text: &str) -> bool {
    text.strip_suffix(" s")
        .and_then(|n| n.split_once('.'))
        .is_some_and(|(_, frac)| frac.len() >= 6)
}

/// Parse a `ps -o cputime=` text `[[dd-]hh:]mm:ss.ss` to seconds.
pub fn parse_cputime(text: &str) -> Result<f64> {
    let text = text.trim();
    let bad = || anyhow::anyhow!("not a ps cputime: {text:?}");
    let (days, rest) = match text.split_once('-') {
        Some((d, rest)) => (d.parse::<f64>().map_err(|_| bad())?, rest),
        None => (0.0, text),
    };
    let parts: Vec<&str> = rest.split(':').collect();
    let num = |s: &str| s.parse::<f64>().map_err(|_| bad());
    let (hours, mins, secs) = match parts.as_slice() {
        [m, s] => (0.0, num(m)?, num(s)?),
        [h, m, s] => (num(h)?, num(m)?, num(s)?),
        _ => return Err(bad()),
    };
    Ok(((days * 24.0 + hours) * 60.0 + mins) * 60.0 + secs)
}

/// The distribution of durations in microseconds, with nearest-rank percentiles.
pub fn dist(values_us: &[u64]) -> Dist {
    let mut sorted = values_us.to_vec();
    sorted.sort_unstable();
    let n = sorted.len();
    let sum: u64 = sorted.iter().sum();
    let ms = |us: u64| us as f64 / 1000.0;
    let rank = |p: f64| -> f64 {
        if n == 0 {
            return 0.0;
        }
        let r = ((p / 100.0) * n as f64).ceil() as usize;
        ms(sorted[r.clamp(1, n) - 1])
    };
    Dist {
        n,
        sum_s: sum as f64 / 1e6,
        mean_ms: if n == 0 { 0.0 } else { ms(sum) / n as f64 },
        p50_ms: rank(50.0),
        p90_ms: rank(90.0),
        max_ms: sorted.last().map_or(0.0, |&v| ms(v)),
    }
}

/// Make the profile of one build.
pub fn profile(inputs: &Inputs) -> Result<Value> {
    let parsed = Parser::parse(&inputs.log);
    let records = match &inputs.timings {
        Some(text) => Some(Records::parse(text)?),
        None => None,
    };
    let stats = match &inputs.stats {
        Some(text) => Some(serde_json::from_str::<StatsCounts>(text).context("parse the stats")?),
        None => None,
    };
    let cpu = cpu_split(inputs)?;

    let mut groups = Groups::default();
    for &(stage, us) in &parsed.loose {
        groups.add("all", stage, us);
    }
    for compile in &parsed.compiles {
        let group = compile.outcome.map(Outcome::group);
        for &(stage, us) in &compile.stages {
            groups.add("all", stage, us);
            if let Some(g) = group {
                groups.add(g, stage, us);
            }
        }
    }

    // Join the records to the compiles by key.
    let empty = Records::default();
    let recs = records.as_ref().unwrap_or(&empty);
    let mut by_key: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, c) in parsed.compiles.iter().enumerate() {
        if let (false, Some(key)) = (c.ambiguous, &c.key) {
            by_key.entry(key.as_str()).or_default().push(i);
        }
    }
    let mut joined: Vec<Vec<&Record>> = vec![Vec::new(); parsed.compiles.len()];
    let mut unjoined = 0usize;
    for rec in &recs.list {
        for (stage, us) in rec.stages() {
            groups.add("all", stage, us);
        }
        let target = SCCACHE_NAMESPACES
            .contains(&rec.ns.as_str())
            .then(|| unhex(&rec.key))
            .flatten()
            .and_then(|key| by_key.get(key.as_str()))
            .and_then(|list| {
                // The first compile of this key with no record of this op, else the last.
                list.iter()
                    .copied()
                    .find(|&i| joined[i].iter().all(|r| r.op != rec.op))
                    .or(list.last().copied())
            });
        match target {
            Some(i) => joined[i].push(rec),
            None => unjoined += 1,
        }
    }
    let mut joined_compiles = 0usize;
    let mut other_below_resolution = 0usize;
    for (compile, recs) in parsed.compiles.iter().zip(&joined) {
        if recs.is_empty() {
            continue;
        }
        joined_compiles += 1;
        let Some(outcome) = compile.outcome else {
            continue;
        };
        for rec in recs {
            for (stage, us) in rec.stages() {
                groups.add(outcome.group(), stage, us);
            }
        }
        // The time sccache spends around the storage get of a hit: unzip and copy.
        let get_total: u64 = recs
            .iter()
            .filter(|r| r.op == Op::Get)
            .map(|r| r.total_us)
            .sum();
        // A hit time in whole milliseconds (`fmt_duration_as_secs` of the fork) minus a get
        // time in microseconds is mostly the cut of the hit time: left out and counted.
        let hit_us = compile.stage(Stage::Hit);
        if let (Outcome::Hit, Some(hit_us), true) =
            (outcome, hit_us, recs.iter().any(|r| r.op == Op::Get))
        {
            if compile.hit_in_ms {
                other_below_resolution += 1;
            } else {
                let other = hit_us.saturating_sub(get_total);
                groups.add("hit", Stage::Other, other);
                groups.add("all", Stage::Other, other);
            }
        }
    }

    let mut reasons: Vec<&str> = Vec::new();
    match (&stats, &records) {
        (Some(stats), _) => reasons.extend(check_records(recs, stats)),
        (None, Some(_)) => reasons.push("records: no stats"),
        (None, None) => {}
    }

    let mut out = json!({
        "v": 1,
        "cpu": cpu,
        "compiles": {
            "count": parsed.compiles.len(),
            "hits": parsed.hits,
            "misses": parsed.misses,
            "joined": joined_compiles,
            "ambiguous": parsed.compiles.iter().filter(|c| c.ambiguous).count(),
            "unjoined_records": unjoined,
            "other_below_resolution": other_below_resolution,
        },
        "stages": groups.finish(),
        "rust": { "dep_info_reused": parsed.dep_info_reused },
        "records": {
            "gets": recs.list.iter().filter(|r| r.op == Op::Get).count(),
            "puts": recs.list.iter().filter(|r| r.op == Op::Put).count(),
            "dropped": recs.dropped,
            "by_outcome": recs.by_outcome(),
        },
        "valid": reasons.is_empty(),
        "invalid_reasons": reasons,
    });
    if let Some(text) = &inputs.sample {
        // Sampled shares, not timed stages: `kind` says so.
        out["sample"] = crate::sample::split(text)?;
    }
    Ok(out)
}

/// The record check: each failed rule gives one reason.
fn check_records(recs: &Records, stats: &StatsCounts) -> Vec<&'static str> {
    let count = |op: Op, outcomes: &[&str]| {
        recs.list
            .iter()
            .filter(|r| r.op == op && outcomes.contains(&r.outcome.as_str()))
            .count() as u64
    };
    let mut reasons = Vec::new();
    if count(Op::Get, &["hit", "peer"]) != stats.hits {
        reasons.push("records: hits");
    }
    if count(Op::Put, &["stored"]) != stats.puts {
        reasons.push("records: puts");
    }
    if count(Op::Get, &["miss", "error"]) > stats.misses {
        reasons.push("records: misses");
    }
    if recs.dropped > 0 {
        reasons.push("records: dropped");
    }
    reasons
}

/// The counts of `slicecache stats --json` that the record check uses.
#[derive(Deserialize)]
struct StatsCounts {
    hits: u64,
    misses: u64,
    puts: u64,
}

/// The CPU split of one build, in seconds. A number whose inputs are missing is `None`.
#[derive(Debug, Default, Serialize)]
struct Cpu {
    wall_s: Option<f64>,
    build_s: Option<f64>,
    client_s: Option<f64>,
    /// The files of client times.
    client_files: Option<usize>,
    /// The client calls in these files.
    client_calls: Option<usize>,
    /// The step of the client times (0.01 s with `/usr/bin/time -p`). Each value of a call is
    /// cut to this step, so `client_s` can be off by up to 2 steps per call.
    client_resolution_s: Option<f64>,
    build_other_s: Option<f64>,
    server_total_s: Option<f64>,
    server_own_s: Option<f64>,
    compiler_s: Option<f64>,
    total_s: Option<f64>,
}

fn cpu_split(inputs: &Inputs) -> Result<Cpu> {
    let round = |x: f64| (x * 1e6).round() / 1e6;
    let build = inputs
        .build_time
        .as_deref()
        .map(TimeFile::parse)
        .transpose()?;
    let server = inputs
        .server_time
        .as_deref()
        .map(TimeFile::parse)
        .transpose()?;
    let own = inputs
        .server_own
        .as_deref()
        .map(parse_cputime)
        .transpose()?;
    let (client, client_calls, client_resolution) = match &inputs.client_times {
        Some(texts) => {
            let (mut sum, mut calls, mut step) = (0.0, 0, None::<f64>);
            for (i, text) in texts.iter().enumerate() {
                let time =
                    TimeFile::parse(text).with_context(|| format!("client time file {}", i + 1))?;
                sum += time.cpu();
                calls += time.calls;
                step = Some(step.map_or(time.resolution, |s| s.max(time.resolution)));
            }
            (Some(sum), Some(calls), step)
        }
        None => (None, None, None),
    };
    let build_s = build.as_ref().map(TimeFile::cpu);
    let server_s = server.as_ref().map(TimeFile::cpu);
    let both = |a: Option<f64>, b: Option<f64>, f: fn(f64, f64) -> f64| Some(f(a?, b?));
    Ok(Cpu {
        wall_s: build.as_ref().and_then(|t| t.real).map(round),
        build_s: build_s.map(round),
        client_s: client.map(round),
        client_files: inputs.client_times.as_ref().map(Vec::len),
        client_calls,
        client_resolution_s: client_resolution,
        build_other_s: both(build_s, client, |a, b| a - b).map(round),
        server_total_s: server_s.map(round),
        server_own_s: own.map(round),
        compiler_s: both(server_s, own, |a, b| a - b).map(round),
        total_s: both(build_s, server_s, |a, b| a + b).map(round),
    })
}

/// The output of `/usr/bin/time -p`. A file can hold more than one call (`client-time.sh`
/// appends, and a pid can be used again): the times of all calls add up.
struct TimeFile {
    real: Option<f64>,
    user: f64,
    sys: f64,
    /// The number of calls: the `user` lines, which must be as many as the `sys` lines.
    calls: usize,
    /// The step of the coarsest `user` or `sys` value, in seconds: 0.01 for the two
    /// decimals of `/usr/bin/time -p`.
    resolution: f64,
}

/// The step of a decimal number as written: 0.01 for `0.00`, 1 for `3`.
fn step_of(text: &str) -> f64 {
    let decimals = text.split_once('.').map_or(0, |(_, frac)| frac.len());
    10f64.powi(-i32::try_from(decimals).unwrap_or(i32::MAX))
}

impl TimeFile {
    fn parse(text: &str) -> Result<TimeFile> {
        let (mut real, mut user, mut sys) = (Vec::new(), Vec::new(), Vec::new());
        let mut resolution: f64 = 0.0;
        for line in text.lines() {
            let mut words = line.split_whitespace();
            if let (Some(name @ ("real" | "user" | "sys")), Some(text), None) =
                (words.next(), words.next(), words.next())
                && let Ok(v) = text.parse::<f64>()
            {
                match name {
                    "real" => real.push(v),
                    "user" => user.push(v),
                    _ => sys.push(v),
                }
                if name != "real" {
                    resolution = resolution.max(step_of(text));
                }
            }
        }
        if user.is_empty() || user.len() != sys.len() {
            bail!(
                "a time file has {} `user` and {} `sys` lines (expected `/usr/bin/time -p` output)",
                user.len(),
                sys.len()
            );
        }
        Ok(TimeFile {
            real: (!real.is_empty()).then(|| real.iter().sum()),
            user: user.iter().sum(),
            sys: sys.iter().sum(),
            calls: user.len(),
            resolution,
        })
    }

    fn cpu(&self) -> f64 {
        self.user + self.sys
    }
}

/// The stages of the profile. The names are the keys of the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Key,
    Hit,
    Miss,
    Compile,
    Artifact,
    CacheWrite,
    Extract,
    DepInfo,
    FileNames,
    HashExterns,
    HashSources,
    Lookup,
    Read,
    Body,
    Peer,
    Write,
    Sync,
    GetTotal,
    PutTotal,
    Other,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::Key => "key",
            Stage::Hit => "hit",
            Stage::Miss => "miss",
            Stage::Compile => "compile",
            Stage::Artifact => "artifact",
            Stage::CacheWrite => "cache_write",
            Stage::Extract => "extract",
            Stage::DepInfo => "dep_info",
            Stage::FileNames => "file_names",
            Stage::HashExterns => "hash_externs",
            Stage::HashSources => "hash_sources",
            Stage::Lookup => "lookup",
            Stage::Read => "read",
            Stage::Body => "body",
            Stage::Peer => "peer",
            Stage::Write => "write",
            Stage::Sync => "sync",
            Stage::GetTotal => "get_total",
            Stage::PutTotal => "put_total",
            Stage::Other => "other",
        }
    }

    /// A stage that runs before the cache lookup of a compile.
    fn before_lookup(self) -> bool {
        matches!(
            self,
            Stage::Key
                | Stage::DepInfo
                | Stage::FileNames
                | Stage::HashExterns
                | Stage::HashSources
        )
    }

    /// For a stage after the lookup: the outcome of the compiles it belongs to.
    fn after_lookup(self) -> Option<Outcome> {
        match self {
            Stage::Compile | Stage::Artifact | Stage::CacheWrite => Some(Outcome::Miss),
            Stage::Extract => Some(Outcome::Hit),
            _ => None,
        }
    }

    /// The last line of a compile with this outcome.
    fn ends_compile(self) -> bool {
        matches!(self, Stage::CacheWrite | Stage::Extract)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Hit,
    Miss,
}

impl Outcome {
    fn group(self) -> &'static str {
        match self {
            Outcome::Hit => "hit",
            Outcome::Miss => "miss",
        }
    }
}

/// One line of the log that the parser reads.
#[derive(Debug, PartialEq)]
enum Event {
    Stage(Stage, u64),
    HashKey(String),
    DepInfoReused,
}

/// Split `[<time> <LEVEL> <module>] [<out>]: <message>` into `<out>` and `<message>`.
fn split_line(line: &str) -> Option<(&str, &str)> {
    if !line.starts_with('[') {
        return None;
    }
    let rest = &line[line.find("] [")? + 3..];
    let end = rest.find("]: ")?;
    Some((&rest[..end], &rest[end + 3..]))
}

/// Match `message` against a template with `{}` holes; give the text of each hole (not empty).
fn match_template<'a>(template: &str, message: &'a str) -> Option<Vec<&'a str>> {
    let mut literals = template.split("{}");
    let first = literals.next().unwrap_or("");
    let mut rest = message.strip_prefix(first)?;
    let literals: Vec<&str> = literals.collect();
    let mut holes = Vec::new();
    for (i, lit) in literals.iter().enumerate() {
        let hole = if i + 1 == literals.len() {
            let hole = rest.strip_suffix(lit)?;
            rest = "";
            hole
        } else {
            let at = rest.find(lit)?;
            let hole = &rest[..at];
            rest = &rest[at + lit.len()..];
            hole
        };
        if hole.is_empty() {
            return None;
        }
        holes.push(hole);
    }
    rest.is_empty().then_some(holes)
}

fn parse_event(message: &str) -> Option<Event> {
    const TIMED: [(&str, Stage); 11] = [
        (KEY, Stage::Key),
        (HIT, Stage::Hit),
        (MISS, Stage::Miss),
        (COMPILE, Stage::Compile),
        (ARTIFACT, Stage::Artifact),
        (EXTRACT, Stage::Extract),
        (CACHE_WRITE, Stage::CacheWrite),
        (DEP_INFO, Stage::DepInfo),
        (FILE_NAMES, Stage::FileNames),
        (HASH_EXTERNS, Stage::HashExterns),
        (HASH_SOURCES, Stage::HashSources),
    ];
    if message == DEP_INFO_REUSED {
        return Some(Event::DepInfoReused);
    }
    if let Some(holes) = match_template(HASH_KEY, message) {
        return Some(Event::HashKey(holes[0].to_string()));
    }
    TIMED.iter().find_map(|&(template, stage)| {
        let holes = match_template(template, message)?;
        Some(Event::Stage(stage, parse_duration_us(holes.last()?)?))
    })
}

/// One compile: the lines of one `<out>` from its first stage line to its last.
#[derive(Debug, Default)]
struct Compile {
    key: Option<String>,
    outcome: Option<Outcome>,
    stages: Vec<(Stage, u64)>,
    ambiguous: bool,
    /// Its "Cache hit in" time has fewer than 6 decimals (whole milliseconds).
    hit_in_ms: bool,
}

impl Compile {
    fn has(&self, stage: Stage) -> bool {
        self.stages.iter().any(|&(s, _)| s == stage)
    }

    fn stage(&self, stage: Stage) -> Option<u64> {
        self.stages
            .iter()
            .find(|&&(s, _)| s == stage)
            .map(|&(_, us)| us)
    }
}

/// The log parser. Per `<out>` it keeps one open compile and the compiles that are closed but
/// still wait for a last line (the write of a miss, the extract of a hit).
///
/// - A line from before the lookup (Rust stages, `generate_hash_key took`) opens a new compile
///   when the open one already had its lookup (the old one closes), or already had this stage or
///   its key line (then two compiles of the same `<out>` overlap, and both are marked
///   ambiguous; while the open compile is ambiguous, such lines go into it).
/// - A hit or miss line goes to the open compile; a second one marks it ambiguous.
/// - A line from after the lookup goes to the open compile, else to the oldest closed compile of
///   the same `<out>`, whose outcome fits and that lacks the stage. With no such compile it
///   counts only in the `all` sums.
#[derive(Default)]
struct Parser {
    compiles: Vec<Compile>,
    open: HashMap<String, usize>,
    pending: HashMap<String, Vec<usize>>,
    loose: Vec<(Stage, u64)>,
    hits: u64,
    misses: u64,
    dep_info_reused: u64,
}

impl Parser {
    fn parse(log: &str) -> Parser {
        let mut parser = Parser::default();
        for line in log.lines() {
            if let Some((out, message)) = split_line(line)
                && let Some(event) = parse_event(message)
            {
                let hit_in_ms = matches!(event, Event::Stage(Stage::Hit, _))
                    && match_template(HIT, message).is_some_and(|h| !in_micros(h[0]));
                parser.event(out, event);
                // A hit line always leaves its compile open (see `event`).
                if hit_in_ms && let Some(&i) = parser.open.get(out) {
                    parser.compiles[i].hit_in_ms = true;
                }
            }
        }
        parser
    }

    fn new_compile(&mut self, out: &str) -> usize {
        self.compiles.push(Compile::default());
        let i = self.compiles.len() - 1;
        self.open.insert(out.to_string(), i);
        i
    }

    fn close(&mut self, out: &str) {
        if let Some(i) = self.open.remove(out) {
            let c = &self.compiles[i];
            if c.outcome.is_some() && !c.stages.iter().any(|&(s, _)| s.ends_compile()) {
                self.pending.entry(out.to_string()).or_default().push(i);
            }
        }
    }

    /// The compile that takes a line from before the lookup with this stage (`None` for the key
    /// line and the reuse line, which only open a compile when none is open).
    fn before_lookup(&mut self, out: &str, stage: Option<Stage>) -> usize {
        let Some(&i) = self.open.get(out) else {
            return self.new_compile(out);
        };
        let c = &self.compiles[i];
        if c.outcome.is_some() {
            self.close(out);
            return self.new_compile(out);
        }
        let again = match stage {
            Some(s) => c.has(s) || c.has(Stage::Key),
            None => false,
        };
        if again && !c.ambiguous {
            self.compiles[i].ambiguous = true;
            let j = self.new_compile(out);
            self.compiles[j].ambiguous = true;
            return j;
        }
        i
    }

    fn event(&mut self, out: &str, event: Event) {
        match event {
            Event::DepInfoReused => {
                self.dep_info_reused += 1;
                self.before_lookup(out, None);
            }
            Event::HashKey(key) => {
                let i = self.before_lookup(out, None);
                let c = &mut self.compiles[i];
                match &c.key {
                    None => c.key = Some(key),
                    Some(_) => c.ambiguous = true,
                }
            }
            Event::Stage(stage, us) if stage.before_lookup() => {
                let i = self.before_lookup(out, Some(stage));
                self.compiles[i].stages.push((stage, us));
            }
            Event::Stage(stage @ (Stage::Hit | Stage::Miss), us) => {
                let outcome = if stage == Stage::Hit {
                    self.hits += 1;
                    Outcome::Hit
                } else {
                    self.misses += 1;
                    Outcome::Miss
                };
                let i = match self.open.get(out) {
                    None => self.new_compile(out),
                    Some(&i) if self.compiles[i].outcome.is_some() => {
                        self.compiles[i].ambiguous = true;
                        i
                    }
                    Some(&i) => i,
                };
                let c = &mut self.compiles[i];
                c.outcome.get_or_insert(outcome);
                c.stages.push((stage, us));
            }
            Event::Stage(stage, us) => self.after_lookup(out, stage, us),
        }
    }

    fn after_lookup(&mut self, out: &str, stage: Stage, us: u64) {
        let want = stage.after_lookup();
        let fits = |c: &Compile| c.outcome.is_some() && c.outcome == want && !c.has(stage);
        let open = self
            .open
            .get(out)
            .copied()
            .filter(|&i| fits(&self.compiles[i]));
        let target = open.or_else(|| {
            let list = self.pending.get(out)?;
            list.iter().copied().find(|&i| fits(&self.compiles[i]))
        });
        let Some(i) = target else {
            self.loose.push((stage, us));
            return;
        };
        self.compiles[i].stages.push((stage, us));
        if stage.ends_compile() {
            if open.is_some() {
                self.open.remove(out);
            } else if let Some(list) = self.pending.get_mut(out) {
                list.retain(|&j| j != i);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Get,
    Put,
}

/// One stage record (format version 1).
#[derive(Debug)]
struct Record {
    op: Op,
    outcome: String,
    ns: String,
    key: String,
    lookup_us: u64,
    read_us: u64,
    body_us: u64,
    peer_us: u64,
    write_us: u64,
    sync_us: u64,
    total_us: u64,
}

impl Record {
    /// The stages that ran for this record: a get has lookup and total, a hit also read and
    /// body, a peer get also peer; a put has write, sync and total.
    fn stages(&self) -> Vec<(Stage, u64)> {
        match self.op {
            Op::Get => {
                let mut v = vec![(Stage::Lookup, self.lookup_us)];
                if matches!(self.outcome.as_str(), "hit" | "peer") {
                    v.push((Stage::Read, self.read_us));
                    v.push((Stage::Body, self.body_us));
                }
                if self.outcome == "peer" {
                    v.push((Stage::Peer, self.peer_us));
                }
                v.push((Stage::GetTotal, self.total_us));
                v
            }
            Op::Put => vec![
                (Stage::Write, self.write_us),
                (Stage::Sync, self.sync_us),
                (Stage::PutTotal, self.total_us),
            ],
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawRecord {
    v: u64,
    op: String,
    outcome: Option<String>,
    ns: Option<String>,
    key: Option<String>,
    lookup_us: Option<u64>,
    read_us: Option<u64>,
    body_us: Option<u64>,
    peer_us: Option<u64>,
    write_us: Option<u64>,
    sync_us: Option<u64>,
    total_us: Option<u64>,
    count: Option<u64>,
}

#[derive(Debug, Default)]
struct Records {
    list: Vec<Record>,
    dropped: u64,
}

impl Records {
    /// A last line with no line end that is not a record is a part of a line that a killed
    /// writer left: it counts as dropped. Any other line that is not a record is an error.
    fn parse(text: &str) -> Result<Records> {
        let mut records = Records::default();
        let mut cut = 0;
        let last = text.lines().count();
        for (n, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let line_no = n + 1;
            let raw: RawRecord = match serde_json::from_str(line) {
                Ok(raw) => raw,
                Err(_) if line_no == last && !text.ends_with('\n') => {
                    cut += 1;
                    continue;
                }
                Err(e) => {
                    return Err(e).context(format!("stage record line {line_no} is not a record"));
                }
            };
            if raw.v != RECORD_VERSION {
                bail!(
                    "stage record line {line_no} has format version {}; this tool reads version {RECORD_VERSION}",
                    raw.v
                );
            }
            let need = |v: Option<u64>, name: &str| {
                v.with_context(|| format!("stage record line {line_no} has no `{name}`"))
            };
            let op = match raw.op.as_str() {
                "dropped" => {
                    records.dropped = records.dropped.max(need(raw.count, "count")?);
                    continue;
                }
                "get" => Op::Get,
                "put" => Op::Put,
                other => bail!("stage record line {line_no} has an unknown op {other:?}"),
            };
            let text = |v: Option<String>, name: &str| {
                v.with_context(|| format!("stage record line {line_no} has no `{name}`"))
            };
            records.list.push(Record {
                op,
                outcome: text(raw.outcome, "outcome")?,
                ns: text(raw.ns, "ns")?,
                key: text(raw.key, "key")?,
                lookup_us: need(raw.lookup_us, "lookup_us")?,
                read_us: need(raw.read_us, "read_us")?,
                body_us: need(raw.body_us, "body_us")?,
                peer_us: need(raw.peer_us, "peer_us")?,
                write_us: need(raw.write_us, "write_us")?,
                sync_us: need(raw.sync_us, "sync_us")?,
                total_us: need(raw.total_us, "total_us")?,
            });
        }
        records.dropped += cut;
        Ok(records)
    }

    /// Counts per op and outcome. The outcome names are fixed by the record format; an unknown
    /// one counts as `other` so that no free text reaches the output.
    fn by_outcome(&self) -> Value {
        const KNOWN: [&str; 6] = ["hit", "peer", "miss", "error", "stored", "refused"];
        let mut get: BTreeMap<&str, u64> = BTreeMap::new();
        let mut put: BTreeMap<&str, u64> = BTreeMap::new();
        for r in &self.list {
            let name = KNOWN
                .iter()
                .find(|&&k| k == r.outcome)
                .copied()
                .unwrap_or("other");
            let map = if r.op == Op::Get { &mut get } else { &mut put };
            *map.entry(name).or_default() += 1;
        }
        json!({ "get": get, "put": put })
    }
}

/// Decode lowercase hex to text; `None` if it is not hex of UTF-8.
fn unhex(hex: &str) -> Option<String> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

/// Stage values per group (`hit`, `miss`, `all`) and stage.
#[derive(Default)]
struct Groups(BTreeMap<&'static str, BTreeMap<Stage, Vec<u64>>>);

impl Groups {
    fn add(&mut self, group: &'static str, stage: Stage, us: u64) {
        self.0
            .entry(group)
            .or_default()
            .entry(stage)
            .or_default()
            .push(us);
    }

    fn finish(&self) -> Value {
        let mut out = serde_json::Map::new();
        for group in ["hit", "miss", "all"] {
            let mut stages = serde_json::Map::new();
            if let Some(map) = self.0.get(group) {
                for (stage, values) in map {
                    stages.insert(stage.name().to_string(), json!(dist(values)));
                }
            }
            out.insert(group.to_string(), Value::Object(stages));
        }
        Value::Object(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "[2026-12-26T01:00:00Z DEBUG sccache::compiler::compiler]";
    const S: &str = "[2026-12-26T01:00:00Z DEBUG sccache::server]";

    /// Two C/C++ hits, one miss and two Rust compiles of the same crate name that overlap,
    /// in the order the fork logs them (the Rust stage lines come before `generate_hash_key
    /// took`). Some lines the parser must ignore.
    fn log() -> String {
        [
            format!("{T} [obj/a.o]: get_cached_or_compile: [\"-c\", \"a.c\"]"),
            format!("{T} [obj/a.o]: generate_hash_key took 0.010 s"),
            format!("{T} [obj/a.o]: Hash key: abc123"),
            format!("{T} [obj/b.o]: generate_hash_key took 0.020 s"),
            format!("{T} [obj/b.o]: Hash key: def456"),
            format!("{T} [obj/a.o]: Cache hit in 0.050000 s"),
            format!("{T} [obj/a.o]: Extracted outputs in 0.004000 s"),
            format!("{T} [obj/b.o]: Cache hit in 0.030000 s"),
            format!("{T} [obj/b.o]: Extracted outputs in 0.002000 s"),
            "[2026-12-26T01:00:00Z WARN sccache::server] something else".to_string(),
            format!("{T} [obj/c.o]: generate_hash_key took 0.030 s"),
            format!("{T} [obj/c.o]: Hash key: 0f0f99"),
            format!("{T} [obj/c.o]: Cache miss in 0.001 s"),
            format!("{T} [obj/c.o]: Compiled in 1.500 s, storing in cache"),
            format!("{T} [obj/c.o]: Created cache artifact in 0.010 s"),
            format!("{S} [obj/c.o]: Cache write finished in 0.120 s"),
            format!("{T} [build_script_build]: dep-info run took 0.080000 s"),
            format!("{T} [build_script_build]: dep-info run took 0.090000 s"),
            format!("{T} [build_script_build]: file-names run took 0.070000 s"),
            format!("{T} [build_script_build]: hashing 3 externs took 0.001000 s"),
            format!("{T} [build_script_build]: hashing 5 source files took 0.002000 s"),
            format!("{T} [build_script_build]: generate_hash_key took 0.100 s"),
            format!("{T} [build_script_build]: generate_hash_key took 0.110 s"),
            format!("{T} [build_script_build]: Hash key: 77aa"),
            format!("{T} [build_script_build]: Hash key: 88bb"),
            "plain text with no logger tag".to_string(),
        ]
        .join("\n")
            + "\n"
    }

    fn hex(text: &str) -> String {
        text.bytes().map(|b| format!("{b:02x}")).collect()
    }

    fn record(op: &str, outcome: &str, key: &str, stages: [u64; 7]) -> String {
        let [lookup, read, body, peer, write, sync, total] = stages;
        format!(
            "{{\"v\":1,\"op\":\"{op}\",\"outcome\":\"{outcome}\",\"ns\":\"sccache-plain\",\
             \"key\":\"{}\",\"bytes\":10,\"at_us\":1,\"lookup_us\":{lookup},\"read_us\":{read},\
             \"body_us\":{body},\"peer_us\":{peer},\"write_us\":{write},\"sync_us\":{sync},\
             \"total_us\":{total}}}",
            hex(key)
        )
    }

    fn records() -> String {
        [
            record("get", "hit", "abc123", [100, 2000, 0, 0, 0, 0, 30_000]),
            record("get", "hit", "def456", [100, 2000, 500, 0, 0, 0, 40_000]),
            record("get", "miss", "0f0f99", [80, 0, 0, 0, 0, 0, 500]),
            record(
                "put",
                "stored",
                "0f0f99",
                [0, 0, 0, 0, 3000, 100_000, 110_000],
            ),
            record("get", "hit", "zzz", [100, 2000, 0, 0, 0, 0, 9000]),
            record("get", "hit", "77aa", [100, 2000, 0, 0, 0, 0, 9000]),
        ]
        .join("\n")
            + "\n"
    }

    fn stats(hits: u64, misses: u64, puts: u64) -> String {
        format!("{{\"hits\":{hits},\"misses\":{misses},\"puts\":{puts},\"errors\":0}}")
    }

    fn run(inputs: &Inputs) -> Value {
        profile(inputs).unwrap()
    }

    fn with_log() -> Inputs {
        Inputs {
            log: log(),
            ..Inputs::default()
        }
    }

    fn with_records() -> Inputs {
        Inputs {
            timings: Some(records()),
            ..with_log()
        }
    }

    #[test]
    fn build_profile_counts_hits_misses_and_ambiguous_compiles() {
        let p = run(&with_log());
        assert_eq!(p["v"], 1);
        assert_eq!(p["compiles"]["hits"], 2);
        assert_eq!(p["compiles"]["misses"], 1);
        assert_eq!(p["compiles"]["ambiguous"], 2);
    }

    #[test]
    fn build_profile_key_stage_sums_every_line_also_ambiguous_ones() {
        let p = run(&with_log());
        let key = &p["stages"]["all"]["key"];
        assert_eq!(key["n"], 5);
        let sum = key["sum_s"].as_f64().unwrap();
        assert!((sum - 0.270).abs() < 1e-9, "{sum}");
        let dep = &p["stages"]["all"]["dep_info"];
        assert_eq!(dep["n"], 2);
        assert!((dep["sum_s"].as_f64().unwrap() - 0.170).abs() < 1e-9);
        assert_eq!(p["stages"]["all"]["file_names"]["n"], 1);
        assert_eq!(p["stages"]["all"]["hash_externs"]["n"], 1);
        assert_eq!(p["stages"]["all"]["hash_sources"]["n"], 1);
        assert_eq!(p["stages"]["all"]["cache_write"]["n"], 1);
    }

    #[test]
    fn build_profile_groups_log_stages_by_outcome() {
        let p = run(&with_log());
        assert_eq!(p["stages"]["hit"]["key"]["n"], 2);
        assert_eq!(p["stages"]["hit"]["extract"]["n"], 2);
        assert!((p["stages"]["hit"]["extract"]["sum_s"].as_f64().unwrap() - 0.006).abs() < 1e-9);
        assert_eq!(p["stages"]["miss"]["key"]["n"], 1);
        assert_eq!(p["stages"]["miss"]["compile"]["n"], 1);
        assert_eq!(p["stages"]["miss"]["artifact"]["n"], 1);
        assert_eq!(p["stages"]["miss"]["cache_write"]["n"], 1);
        assert!(p["stages"]["hit"].get("dep_info").is_none());
    }

    #[test]
    fn build_profile_joins_records_by_hex_of_the_hash_key() {
        let p = run(&with_records());
        assert_eq!(p["compiles"]["joined"], 3);
        // `zzz` is in no compile; `77aa` belongs to an ambiguous compile.
        assert_eq!(p["compiles"]["unjoined_records"], 2);
        let hit = &p["stages"]["hit"];
        assert_eq!(hit["read"]["n"], 2);
        assert!((hit["read"]["sum_s"].as_f64().unwrap() - 0.004).abs() < 1e-9);
        assert_eq!(hit["lookup"]["n"], 2);
        let miss = &p["stages"]["miss"];
        assert_eq!(miss["write"]["n"], 1);
        assert!((miss["sync"]["sum_s"].as_f64().unwrap() - 0.100).abs() < 1e-9);
        assert_eq!(miss["lookup"]["n"], 1);
        // The records that joined no compile are still in `all`.
        assert_eq!(p["stages"]["all"]["read"]["n"], 4);
    }

    #[test]
    fn build_profile_other_is_the_hit_time_minus_the_record_total_never_below_zero() {
        let p = run(&with_records());
        let other = &p["stages"]["hit"]["other"];
        assert_eq!(other["n"], 2);
        // a.o: 50 ms - 30 ms = 20 ms; b.o: 30 ms - 40 ms is below zero, so 0.
        assert!((other["sum_s"].as_f64().unwrap() - 0.020).abs() < 1e-9);
        assert!((other["max_ms"].as_f64().unwrap() - 20.0).abs() < 1e-9);
    }

    #[test]
    fn build_profile_other_is_left_out_when_the_hit_time_has_whole_milliseconds() {
        // The fork prints "Cache hit in" with 3 decimals: a hit time cut to whole ms minus a
        // get time in us is not a real stage.
        let coarse = log()
            .replace("Cache hit in 0.050000 s", "Cache hit in 0.050 s")
            .replace("Cache hit in 0.030000 s", "Cache hit in 0.030 s");
        let p = run(&Inputs {
            log: coarse,
            ..with_records()
        });
        assert!(
            p["stages"]["hit"]["other"].is_null(),
            "{}",
            p["stages"]["hit"]
        );
        assert!(p["stages"]["all"]["other"].is_null());
        assert_eq!(p["compiles"]["other_below_resolution"], 2);
        // The hit stage itself stays.
        assert_eq!(p["stages"]["hit"]["hit"]["n"], 2);
        assert_eq!(
            run(&with_records())["compiles"]["other_below_resolution"],
            0
        );
    }

    #[test]
    fn build_profile_counts_records_by_op_and_outcome() {
        let p = run(&with_records());
        assert_eq!(p["records"]["gets"], 5);
        assert_eq!(p["records"]["puts"], 1);
        assert_eq!(p["records"]["dropped"], 0);
        assert_eq!(p["records"]["by_outcome"]["get"]["hit"], 4);
        assert_eq!(p["records"]["by_outcome"]["get"]["miss"], 1);
        assert_eq!(p["records"]["by_outcome"]["put"]["stored"], 1);
    }

    #[test]
    fn build_profile_refuses_a_record_of_another_format_version() {
        let inputs = Inputs {
            timings: Some(records().replace("\"v\":1", "\"v\":2")),
            ..with_log()
        };
        let err = profile(&inputs).unwrap_err().to_string();
        assert!(err.contains("version"), "{err}");
    }

    #[test]
    fn build_profile_a_cut_last_record_counts_as_dropped() {
        // A server that was killed can leave a part of its last line, with no line end.
        let cut = records() + "{\"v\":1,\"op\":\"get\",\"outc";
        let p = run(&Inputs {
            timings: Some(cut),
            stats: Some(stats(4, 1, 1)),
            ..with_log()
        });
        assert_eq!(p["records"]["gets"], 5);
        assert_eq!(p["records"]["dropped"], 1);
        assert_eq!(p["invalid_reasons"], json!(["records: dropped"]));
        // A bad line that has its line end is still refused.
        let bad = records() + "{\"v\":1,\"op\":\"get\",\"outc\n";
        assert!(
            profile(&Inputs {
                timings: Some(bad),
                ..with_log()
            })
            .is_err()
        );
    }

    #[test]
    fn build_profile_rust_counts_reused_dep_info() {
        let text = [
            format!("{T} [foo]: dep-info reused"),
            format!("{T} [foo]: hashing 2 externs took 0.000300 s"),
            format!("{T} [foo]: generate_hash_key took 0.001 s"),
            format!("{T} [foo]: Hash key: k1"),
            format!("{T} [foo]: Cache hit in 0.002 s"),
            format!("{T} [foo]: Extracted outputs in 0.000100 s"),
            // The next compile of the same crate name, after the first has ended.
            format!("{T} [foo]: dep-info run took 0.050000 s"),
            format!("{T} [foo]: generate_hash_key took 0.060 s"),
            format!("{T} [foo]: Hash key: k2"),
            format!("{T} [foo]: Cache miss in 0.001 s"),
        ]
        .join("\n");
        let p = run(&Inputs {
            log: text,
            ..Inputs::default()
        });
        assert_eq!(p["rust"]["dep_info_reused"], 1);
        assert_eq!(p["compiles"]["ambiguous"], 0);
        assert_eq!(p["compiles"]["hits"], 1);
        assert_eq!(p["compiles"]["misses"], 1);
        assert_eq!(p["stages"]["hit"]["hash_externs"]["n"], 1);
        assert_eq!(p["stages"]["miss"]["dep_info"]["n"], 1);
    }

    #[test]
    fn build_profile_a_late_cache_write_goes_to_the_earlier_miss() {
        let text = [
            format!("{T} [bar]: generate_hash_key took 0.001 s"),
            format!("{T} [bar]: Hash key: k1"),
            format!("{T} [bar]: Cache miss in 0.001 s"),
            format!("{T} [bar]: Compiled in 0.500 s, storing in cache"),
            // The next compile of the same name starts before the write of the first ends.
            format!("{T} [bar]: dep-info run took 0.050000 s"),
            format!("{S} [bar]: Cache write finished in 0.040 s"),
            format!("{T} [bar]: generate_hash_key took 0.060 s"),
            format!("{T} [bar]: Hash key: k2"),
            format!("{T} [bar]: Cache hit in 0.001 s"),
            format!("{T} [bar]: Extracted outputs in 0.000100 s"),
        ]
        .join("\n");
        let p = run(&Inputs {
            log: text,
            ..Inputs::default()
        });
        assert_eq!(p["compiles"]["ambiguous"], 0);
        assert_eq!(p["stages"]["miss"]["cache_write"]["n"], 1);
        assert!(p["stages"]["hit"].get("cache_write").is_none());
        assert_eq!(p["stages"]["hit"]["dep_info"]["n"], 1);
    }

    #[test]
    fn build_profile_parses_log_durations_with_any_fraction() {
        assert_eq!(parse_duration_us("0.012 s"), Some(12_000));
        assert_eq!(parse_duration_us("1.000250 s"), Some(1_000_250));
        assert_eq!(parse_duration_us("2.5 s"), Some(2_500_000));
        assert_eq!(parse_duration_us("3 s"), Some(3_000_000));
        assert_eq!(parse_duration_us("0.1234567 s"), Some(123_456));
        assert_eq!(parse_duration_us("0.012"), None);
        assert_eq!(parse_duration_us("x.1 s"), None);
    }

    #[test]
    fn build_profile_parses_ps_cputime() {
        assert_eq!(parse_cputime("1:02.50").unwrap(), 62.5);
        assert_eq!(parse_cputime("01:00:01.00").unwrap(), 3601.0);
        assert_eq!(parse_cputime("1-00:00:00.00").unwrap(), 86400.0);
        assert_eq!(parse_cputime("  0:00.25\n").unwrap(), 0.25);
        assert!(parse_cputime("abc").is_err());
    }

    #[test]
    fn build_profile_splits_the_cpu_time() {
        let time =
            |real: f64, user: f64, sys: f64| format!("real {real}\nuser {user}\nsys {sys}\n");
        let p = run(&Inputs {
            build_time: Some(time(10.0, 6.0, 1.0)),
            server_time: Some(time(30.0, 20.0, 2.0)),
            server_own: Some("0:05.50".into()),
            client_times: Some(vec![time(0.9, 0.5, 0.25), time(0.9, 0.5, 0.25)]),
            ..with_log()
        });
        let cpu = &p["cpu"];
        let near = |v: &Value, x: f64| (v.as_f64().unwrap() - x).abs() < 1e-6;
        assert!(near(&cpu["wall_s"], 10.0));
        assert!(near(&cpu["build_s"], 7.0));
        assert!(near(&cpu["client_s"], 1.5));
        assert!(near(&cpu["build_other_s"], 5.5));
        assert!(near(&cpu["server_total_s"], 22.0));
        assert!(near(&cpu["server_own_s"], 5.5));
        assert!(near(&cpu["compiler_s"], 16.5));
        assert!(near(&cpu["total_s"], 29.0));
        assert_eq!(cpu["client_files"], 2);
    }

    #[test]
    fn build_profile_client_cpu_sums_every_call_of_a_file() {
        // client-time.sh appends: a reused pid gives a file with two calls.
        let two_calls = "real 0.50\nuser 0.20\nsys 0.10\nreal 0.40\nuser 0.30\nsys 0.05\n";
        let p = run(&Inputs {
            build_time: Some("real 10\nuser 6\nsys 1\n".into()),
            client_times: Some(vec![
                two_calls.into(),
                "real 1\nuser 0.10\nsys 0.00\n".into(),
            ]),
            ..with_log()
        });
        let cpu = &p["cpu"];
        assert!(
            (cpu["client_s"].as_f64().unwrap() - 0.75).abs() < 1e-6,
            "{cpu}"
        );
        assert!((cpu["build_other_s"].as_f64().unwrap() - 6.25).abs() < 1e-6);
        assert_eq!(cpu["client_files"], 2);
        assert_eq!(cpu["client_calls"], 3);
    }

    #[test]
    fn build_profile_reports_the_resolution_of_the_client_times() {
        let coarse = run(&Inputs {
            client_times: Some(vec!["real 0.01\nuser 0.00\nsys 0.01\n".into()]),
            ..with_log()
        });
        assert!((coarse["cpu"]["client_resolution_s"].as_f64().unwrap() - 0.01).abs() < 1e-12);
        // The coarsest value of all files counts.
        let mixed = run(&Inputs {
            client_times: Some(vec![
                "real 0.001\nuser 0.000120\nsys 0.000031\n".into(),
                "real 0.1\nuser 0.1\nsys 0.0\n".into(),
            ]),
            ..with_log()
        });
        assert!((mixed["cpu"]["client_resolution_s"].as_f64().unwrap() - 0.1).abs() < 1e-12);
        assert!(run(&with_log())["cpu"]["client_resolution_s"].is_null());
    }

    #[test]
    fn build_profile_a_time_file_with_unequal_user_and_sys_lines_is_refused() {
        let err = profile(&Inputs {
            client_times: Some(vec!["real 1\nuser 0.1\nsys 0.1\nuser 0.2\n".into()]),
            ..with_log()
        })
        .unwrap_err();
        assert!(format!("{err:#}").contains("client time file 1"), "{err:#}");
    }

    #[test]
    fn build_profile_cpu_numbers_are_null_without_their_inputs() {
        let p = run(&Inputs {
            build_time: Some("real 1\nuser 2\nsys 1\n".into()),
            ..with_log()
        });
        assert_eq!(p["cpu"]["build_s"], 3.0);
        assert!(p["cpu"]["client_s"].is_null());
        assert!(p["cpu"]["build_other_s"].is_null());
        assert!(p["cpu"]["compiler_s"].is_null());
        assert!(p["cpu"]["total_s"].is_null());
    }

    #[test]
    fn build_profile_valid_when_records_match_the_stats() {
        let p = run(&Inputs {
            stats: Some(stats(4, 1, 1)),
            ..with_records()
        });
        assert_eq!(p["valid"], true, "{p}");
        assert_eq!(p["invalid_reasons"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn build_profile_each_failed_record_rule_adds_one_reason() {
        let reasons = |inputs: &Inputs| -> Vec<String> {
            let p = run(inputs);
            assert_eq!(p["valid"], false);
            p["invalid_reasons"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r.as_str().unwrap().to_string())
                .collect()
        };
        let with_stats = |s: String| Inputs {
            stats: Some(s),
            ..with_records()
        };
        assert_eq!(reasons(&with_stats(stats(5, 1, 1))), ["records: hits"]);
        assert_eq!(reasons(&with_stats(stats(4, 1, 2))), ["records: puts"]);
        assert_eq!(reasons(&with_stats(stats(4, 0, 1))), ["records: misses"]);
        let dropped = Inputs {
            timings: Some(records() + "{\"v\":1,\"op\":\"dropped\",\"count\":3}\n"),
            stats: Some(stats(4, 1, 1)),
            ..with_log()
        };
        assert_eq!(reasons(&dropped), ["records: dropped"]);
        assert_eq!(run(&dropped)["records"]["dropped"], 3);
        assert_eq!(
            reasons(&with_stats(stats(9, 0, 0))),
            ["records: hits", "records: puts", "records: misses"]
        );
    }

    #[test]
    fn build_profile_records_without_stats_are_not_valid() {
        let p = run(&with_records());
        assert_eq!(p["valid"], false);
        assert_eq!(p["invalid_reasons"][0], "records: no stats");
    }

    #[test]
    fn build_profile_distribution_uses_nearest_rank() {
        let values: Vec<u64> = (1..=10).map(|ms| ms * 1000).collect();
        let d = dist(&values);
        assert_eq!(d.n, 10);
        assert!((d.sum_s - 0.055).abs() < 1e-9);
        assert!((d.mean_ms - 5.5).abs() < 1e-9);
        assert!((d.p50_ms - 5.0).abs() < 1e-9);
        assert!((d.p90_ms - 9.0).abs() < 1e-9);
        assert!((d.max_ms - 10.0).abs() < 1e-9);
        assert_eq!(dist(&[]).n, 0);
    }

    #[test]
    fn build_profile_output_holds_no_names_or_keys() {
        let p = run(&Inputs {
            stats: Some(stats(4, 1, 1)),
            ..with_records()
        });
        let text = p.to_string();
        for secret in [
            "obj/",
            "a.o",
            "abc123",
            "def456",
            "0f0f99",
            "77aa",
            "88bb",
            "build_script_build",
            &hex("abc123"),
            &hex("0f0f99"),
        ] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }

    #[test]
    fn build_profile_adds_the_sample_split_only_when_given() {
        let graph = "Call graph:\n    10 Thread_1\n    + 10 secret_frame  (in x)\n    +   4 ZSTD_decompress  (in x)\n";
        let p = run(&Inputs {
            sample: Some(graph.into()),
            ..with_log()
        });
        assert_eq!(p["sample"]["kind"], "sampled shares");
        assert_eq!(p["sample"]["busy"], 10);
        assert_eq!(p["sample"]["kinds"]["decode"], 4);
        assert!(!p.to_string().contains("secret_frame"));
        assert!(run(&with_log()).get("sample").is_none());
    }

    #[test]
    fn build_profile_every_template_is_in_the_fork_source() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/sccache");
        assert!(TEMPLATES.len() >= 13);
        for (template, file) in TEMPLATES {
            let source = std::fs::read_to_string(root.join(file))
                .unwrap_or_else(|e| panic!("read {file}: {e}"));
            let literal = format!("\"[{{}}]: {template}\"");
            assert!(source.contains(&literal), "{literal} is not in {file}");
        }
    }
}
