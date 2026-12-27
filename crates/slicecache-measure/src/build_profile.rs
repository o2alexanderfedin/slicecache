//! Turn the raw output of one build into a profile: the sccache log of the server, the stage
//! records that `SLICECACHE_TIMINGS` writes, the `/usr/bin/time -p` files and the slicecache
//! stats. The profile holds only fixed stage names and numbers: no cache key, no output name and
//! no path.

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

/// The log messages that the parser reads, as format strings of the fork source
/// (`third_party/sccache`), with the file that holds each. `{}` stands for a value.
pub const TEMPLATES: &[(&str, &str)] = &[];

/// The inputs of one profile. Only the log is required.
#[derive(Debug, Default)]
pub struct Inputs {
    /// The sccache log of the server.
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
pub fn parse_duration_us(_text: &str) -> Option<u64> {
    todo!()
}

/// Parse a `ps -o cputime=` text `[[dd-]hh:]mm:ss.ss` to seconds.
pub fn parse_cputime(_text: &str) -> Result<f64> {
    todo!()
}

/// The distribution of durations in microseconds, with nearest-rank percentiles.
pub fn dist(_values_us: &[u64]) -> Dist {
    todo!()
}

/// Make the profile of one build.
pub fn profile(_inputs: &Inputs) -> Result<Value> {
    todo!()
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
            format!("{T} [obj/a.o]: Cache hit in 0.050 s"),
            format!("{T} [obj/a.o]: Extracted outputs in 0.004000 s"),
            format!("{T} [obj/b.o]: Cache hit in 0.030 s"),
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
            record("put", "stored", "0f0f99", [0, 0, 0, 0, 3000, 100_000, 110_000]),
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
        let time = |real: f64, user: f64, sys: f64| format!("real {real}\nuser {user}\nsys {sys}\n");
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
            "obj/", "a.o", "abc123", "def456", "0f0f99", "77aa", "88bb", "build_script_build",
            &hex("abc123"), &hex("0f0f99"),
        ] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }

    #[test]
    fn build_profile_every_template_is_in_the_fork_source() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/sccache");
        assert!(TEMPLATES.len() >= 13);
        for (template, file) in TEMPLATES {
            let source = std::fs::read_to_string(root.join(file))
                .unwrap_or_else(|e| panic!("read {file}: {e}"));
            let literal = format!("\"[{{}}]: {template}\"");
            assert!(source.contains(&literal), "{literal} is not in {file}");
        }
    }
}
