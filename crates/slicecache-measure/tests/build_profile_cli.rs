//! End-to-end test of `slicecache-measure profile-build` through the built binary.

use serde_json::Value;
use std::path::Path;
use std::process::Command;

const T: &str = "[2026-12-26T01:00:00Z DEBUG sccache::compiler::compiler]";

fn hex(text: &str) -> String {
    text.bytes().map(|b| format!("{b:02x}")).collect()
}

fn write(dir: &Path, name: &str, text: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn record(op: &str, outcome: &str, key: &str, read: u64, total: u64) -> String {
    format!(
        "{{\"v\":1,\"op\":\"{op}\",\"outcome\":\"{outcome}\",\"ns\":\"sccache-plain\",\
         \"key\":\"{}\",\"bytes\":10,\"at_us\":1,\"lookup_us\":50,\"read_us\":{read},\
         \"body_us\":0,\"peer_us\":0,\"write_us\":0,\"sync_us\":0,\"total_us\":{total}}}\n",
        hex(key)
    )
}

#[test]
fn profile_build_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let log = [
        format!("{T} [private/dir/one.o]: generate_hash_key took 0.010 s"),
        format!("{T} [private/dir/one.o]: Hash key: secretkey1"),
        format!("{T} [private/dir/one.o]: Cache hit in 0.050 s"),
        format!("{T} [private/dir/one.o]: Extracted outputs in 0.004000 s"),
        format!("{T} [private/dir/two.o]: generate_hash_key took 0.020 s"),
        format!("{T} [private/dir/two.o]: Hash key: secretkey2"),
        format!("{T} [private/dir/two.o]: Cache miss in 0.001 s"),
        format!("{T} [secret_crate]: dep-info run took 0.080000 s"),
        format!("{T} [secret_crate]: generate_hash_key took 0.090 s"),
        format!("{T} [secret_crate]: Hash key: secretkey3"),
        format!("{T} [secret_crate]: Cache hit in 0.010 s"),
        format!("{T} [secret_crate]: Extracted outputs in 0.001000 s"),
    ]
    .join("\n");
    let log = write(d, "server.log", &(log + "\n"));
    let timings = write(
        d,
        "timings.jsonl",
        &(record("get", "hit", "secretkey1", 2000, 30_000)
            + &record("get", "miss", "secretkey2", 0, 100)
            + &record("get", "hit", "secretkey3", 1000, 5000)),
    );
    let build_time = write(d, "build.time", "real 10.00\nuser 6.00\nsys 1.00\n");
    let server_time = write(d, "server.time", "real 12.00\nuser 3.00\nsys 1.00\n");
    let clients = d.join("clients");
    std::fs::create_dir(&clients).unwrap();
    write(&clients, "c1.time", "real 0.10\nuser 0.20\nsys 0.10\n");
    write(&clients, "c2.time", "real 0.10\nuser 0.30\nsys 0.20\n");
    let stats = write(
        d,
        "stats.json",
        "{\"hits\":2,\"misses\":1,\"puts\":0,\"errors\":0}\n",
    );
    let out = d.join("profile.json");

    let status = Command::new(env!("CARGO_BIN_EXE_slicecache-measure"))
        .arg("profile-build")
        .arg("--log")
        .arg(&log)
        .arg("--timings")
        .arg(&timings)
        .arg("--build-time")
        .arg(&build_time)
        .arg("--server-time")
        .arg(&server_time)
        .args(["--server-own", "0:01.50"])
        .arg("--client-times")
        .arg(&clients)
        .arg("--stats")
        .arg(&stats)
        .arg("--out")
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());

    let text = std::fs::read_to_string(&out).unwrap();
    let p: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(p["v"], 1);
    assert_eq!(p["valid"], true, "{p}");
    assert_eq!(p["compiles"]["hits"], 2);
    assert_eq!(p["compiles"]["misses"], 1);
    assert_eq!(p["compiles"]["joined"], 3);
    assert_eq!(p["compiles"]["unjoined_records"], 0);
    assert_eq!(p["stages"]["hit"]["extract"]["n"], 2);
    assert_eq!(p["stages"]["hit"]["dep_info"]["n"], 1);
    assert_eq!(p["stages"]["hit"]["read"]["n"], 2);
    let near = |v: &Value, x: f64| (v.as_f64().unwrap() - x).abs() < 1e-6;
    assert!(near(&p["cpu"]["build_s"], 7.0));
    assert!(near(&p["cpu"]["client_s"], 0.8));
    assert!(near(&p["cpu"]["build_other_s"], 6.2));
    assert!(near(&p["cpu"]["server_own_s"], 1.5));
    assert!(near(&p["cpu"]["compiler_s"], 2.5));
    assert_eq!(p["cpu"]["client_files"], 2);

    let tmp = d.to_str().unwrap();
    for secret in [
        "private",
        "one.o",
        "secret_crate",
        "secretkey",
        &hex("secretkey1"),
        tmp,
        "clients",
        "c1.time",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn profile_build_refuses_records_of_another_version() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let log = write(d, "server.log", "");
    let timings = write(d, "t.jsonl", "{\"v\":2,\"op\":\"dropped\",\"count\":0}\n");
    let output = Command::new(env!("CARGO_BIN_EXE_slicecache-measure"))
        .arg("profile-build")
        .arg("--log")
        .arg(&log)
        .arg("--timings")
        .arg(&timings)
        .arg("--out")
        .arg(d.join("p.json"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("version"), "{err}");
}

/// A build with no sccache server (no cache, or ccache) has no log: the profile then has only
/// the CPU split of its time files.
#[test]
fn profile_build_runs_without_a_log() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let build_time = write(d, "build.time", "real 10.00\nuser 6.00\nsys 1.00\n");
    let out = d.join("p.json");
    let output = Command::new(env!("CARGO_BIN_EXE_slicecache-measure"))
        .arg("profile-build")
        .arg("--build-time")
        .arg(&build_time)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let p: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(p["valid"], true, "{p}");
    assert_eq!(p["compiles"]["count"], 0);
    assert!((p["cpu"]["build_s"].as_f64().unwrap() - 7.0).abs() < 1e-6);
    assert!(p["cpu"]["server_total_s"].is_null());
}
