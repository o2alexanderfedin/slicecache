//! `SLICECACHE_TIMINGS`: one JSON line of stage times per request, through the real daemon and
//! the real sccache server.

mod common;

use common::{Sandbox, xorshift};
use serde_json::Value;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

const MIB: usize = 1024 * 1024;

/// The names of the fields of a request line, in the order of the format.
const FIELDS: [&str; 14] = [
    "v",
    "op",
    "outcome",
    "ns",
    "key",
    "bytes",
    "at_us",
    "lookup_us",
    "read_us",
    "body_us",
    "peer_us",
    "write_us",
    "sync_us",
    "total_us",
];

/// The lines of `file` whose `op` is `op`. The file may not exist yet.
fn lines(file: &Path, op: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let lines = text
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap());
    lines.filter(|line| line["op"] == op).collect()
}

/// The one line of `lines` for `key`.
fn line_of<'a>(lines: &'a [Value], key: &str) -> &'a Value {
    let key = hex::encode(key);
    let found: Vec<&Value> = lines.iter().filter(|line| line["key"] == key).collect();
    assert_eq!(found.len(), 1, "{lines:?}");
    found[0]
}

fn us(line: &Value, field: &str) -> u64 {
    line[field]
        .as_u64()
        .unwrap_or_else(|| panic!("{field} in {line}"))
}

fn assert_fields(line: &Value) {
    let mut names: Vec<&str> = line
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut expected = FIELDS.to_vec();
    names.sort_unstable();
    expected.sort_unstable();
    assert_eq!(names, expected, "{line}");
    assert_eq!(line["v"], 1);
}

#[test]
fn timings_a_get_through_the_daemon_writes_one_line_with_its_stages() {
    let sandbox = Sandbox::new();
    let file = sandbox.path("timings.jsonl");
    let daemon = sandbox
        .store("store")
        .env("SLICECACHE_TIMINGS", &file)
        .start();
    let bytes = xorshift(7, MIB);
    daemon.put("k1", &bytes);
    assert!(daemon.get("k1").as_ref() == Some(&bytes));
    assert_eq!(daemon.get("unknown"), None);
    // The daemon writes every record before it ends: one read after its end, no wait.
    assert!(daemon.terminate().success());
    let (gets, puts) = (lines(&file, "get"), lines(&file, "put"));
    assert_eq!(gets.len(), 2, "{gets:?}");

    // A hit is written when its body ends, so the order of the lines is not fixed.
    let (hit, miss) = (line_of(&gets, "k1"), line_of(&gets, "unknown"));
    assert_fields(hit);
    assert_fields(miss);
    assert_eq!(hit["outcome"], "hit", "{hit}");
    assert_eq!(hit["bytes"], MIB as u64);
    assert_eq!(hit["ns"], "test");
    assert!(
        us(hit, "total_us") >= us(hit, "lookup_us") + us(hit, "read_us") + us(hit, "body_us"),
        "{hit}"
    );
    assert_eq!(miss["outcome"], "miss", "{miss}");
    assert_eq!(miss["bytes"], 0);
    assert!(us(miss, "at_us") >= us(hit, "at_us"));

    assert_eq!(puts.len(), 1, "{puts:?}");
    let put = line_of(&puts, "k1");
    assert_fields(put);
    assert_eq!(put["op"], "put");
    assert_eq!(put["outcome"], "stored", "{put}");
    assert_eq!(put["bytes"], MIB as u64);
    assert!(us(put, "sync_us") > 0, "a real sync takes time: {put}");
    assert!(
        us(put, "total_us") >= us(put, "write_us") + us(put, "sync_us"),
        "{put}"
    );
    assert!(us(put, "at_us") <= us(hit, "at_us"));
}

#[test]
fn timings_without_the_variable_no_file_is_written() {
    let sandbox = Sandbox::new();
    let daemon = sandbox.store("store").start();
    let bytes = xorshift(8, 1000);
    daemon.put("k1", &bytes);
    assert!(daemon.get("k1").as_ref() == Some(&bytes));
    daemon.terminate();
    let mut found = Vec::new();
    let mut folders = vec![sandbox.path("")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.to_string_lossy().contains("timings") {
                found.push(path);
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
}

/// A cargo project with one library and a program, built through the sccache server of
/// slicecache. The server ends with the test.
struct Project {
    sandbox: Sandbox,
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = self.sccache("--stop-server");
        if std::thread::panicking() {
            return;
        }
        let lock = self.sandbox.path("store/daemon.lock");
        if lock.exists() {
            common::wait_for_unlock(&lock).unwrap(); // the server has it to its end
        }
    }
}

impl Project {
    fn new() -> Project {
        let sandbox = Sandbox::new();
        let file = |name: &str, text: &str| {
            let path = sandbox.path("src").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let package = |name: &str| format!("[package]\nname = \"{name}\"\nedition = \"2024\"\n");
        file(
            "Cargo.toml",
            &(package("app") + "[dependencies]\none = { path = \"one\" }\n[workspace]\n"),
        );
        file("src/main.rs", "fn main() { print!(\"{}\", one::text()) }");
        file("one/Cargo.toml", &package("one"));
        file(
            "one/src/lib.rs",
            "pub fn text() -> String { \"ab\".into() }",
        );
        std::fs::create_dir_all(sandbox.path("home")).unwrap();
        Project { sandbox }
    }

    fn timings(&self) -> PathBuf {
        self.sandbox.path("timings.jsonl")
    }

    fn command(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.current_dir(self.sandbox.path("src"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.sandbox.path("home"))
            .env("RUSTUP_HOME", rustup_home())
            .env("SCCACHE_DIR", self.sandbox.path("sccache-dir"))
            .env("CARGO_INCREMENTAL", "0")
            .env("RUSTC_WRAPPER", env!("CARGO_BIN_EXE_sccache"))
            .env("SLICECACHE_STORE", self.sandbox.path("store"))
            .env("SCCACHE_CACHE_LINKED", "0")
            .env("SLICECACHE_TIMINGS", self.timings())
            // The default mode of durability is lazy; these tests read the stages of immediate
            // puts.
            .env("SLICECACHE_DURABILITY", "immediate");
        if let Some(toolchain) = std::env::var_os("RUSTUP_TOOLCHAIN") {
            c.env("RUSTUP_TOOLCHAIN", toolchain);
        }
        c
    }

    fn sccache(&self, flag: &str) -> Output {
        let out = self
            .command(env!("CARGO_BIN_EXE_sccache"))
            .arg(flag)
            .output();
        out.unwrap()
    }

    /// Start the server and wait until its store is open: only then does `slicecache stats`
    /// answer. A get before that is a miss with no record (late_cache.rs), and on a loaded
    /// machine the open took 8 s, longer than the gets of this small build.
    fn start_server(&self) {
        assert!(self.sccache("--start-server").status.success());
        for _ in 0..200 {
            let stats = self
                .sandbox
                .store("store")
                .command(&["stats", "--json"])
                .output();
            if serde_json::from_slice::<Value>(&stats.unwrap().stdout).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the store of the server did not open");
    }

    fn build(&self) {
        let out = self.command(env!("CARGO")).arg("build").output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
    }
}

fn rustup_home() -> PathBuf {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap()).join(".rustup");
    std::env::var_os("RUSTUP_HOME").map_or_else(home, PathBuf::from)
}

/// The sum of the counts of `name` in `sccache --show-stats --stats-format=json`.
fn stats_sum(stats: &Value, name: &str) -> u64 {
    let counts = stats["stats"][name]["counts"].as_object();
    counts.map_or(0, |counts| counts.values().filter_map(Value::as_u64).sum())
}

#[test]
fn timings_the_sccache_server_writes_a_line_per_get() {
    let project = Project::new();
    project.start_server();
    project.build();
    let stats = project
        .command(env!("CARGO_BIN_EXE_sccache"))
        .args(["--show-stats", "--stats-format=json"])
        .output()
        .unwrap();
    let stats: Value = serde_json::from_slice(&stats.stdout).unwrap();
    let lookups = stats_sum(&stats, "cache_hits") + stats_sum(&stats, "cache_misses");
    assert!(lookups > 0, "{stats}");
    // The server writes every record before it ends: one read after its end, no wait.
    assert!(project.sccache("--stop-server").status.success());
    common::wait_for_unlock(&project.sandbox.path("store/daemon.lock")).unwrap();
    let sccache = |line: &Value| line["ns"] == "sccache-plain" || line["ns"] == "sccache-zstd";
    let gets: Vec<Value> = lines(&project.timings(), "get")
        .into_iter()
        .filter(sccache)
        .collect();
    for line in &gets {
        assert_fields(line);
    }
    // One line per lookup, also for a get that comes before the store is open (a busy machine
    // can open it after the gets of this build): see the next test.
    assert_eq!(gets.len() as u64, lookups, "{gets:?}");
}

/// A busy machine can open the store after the gets of a build. Such a get is a miss that the
/// server answers before its store is open, and it must have its line too. Another process
/// keeps the store for the whole build here, so each get comes before the open.
#[test]
fn timings_a_get_before_the_store_is_open_writes_a_miss_line() {
    let project = Project::new();
    let store = project.sandbox.path("store");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&store)
        .unwrap();
    let held = std::fs::File::create(store.join("daemon.lock")).unwrap();
    held.lock().unwrap();
    project.build();
    common::give_back(held).unwrap();
    let stats = project
        .command(env!("CARGO_BIN_EXE_sccache"))
        .args(["--show-stats", "--stats-format=json"])
        .output()
        .unwrap();
    let stats: Value = serde_json::from_slice(&stats.stdout).unwrap();
    let lookups = stats_sum(&stats, "cache_hits") + stats_sum(&stats, "cache_misses");
    assert!(lookups > 0, "{stats}");
    // The server opens the store at its next try. Only then it has the lock to its end, and
    // the wait for the lock below is a wait for the end of the server.
    common::cpp::poll(Duration::from_secs(60), "the store is open", || {
        UnixStream::connect(store.join("daemon.sock")).is_ok()
    });
    assert!(project.sccache("--stop-server").status.success());
    common::wait_for_unlock(&store.join("daemon.lock")).unwrap();
    let gets = lines(&project.timings(), "get");
    assert_eq!(gets.len() as u64, lookups, "{gets:?}");
    for line in &gets {
        assert_fields(line);
        assert_eq!(line["outcome"], "miss", "{line}");
        assert_eq!(line["bytes"], 0, "{line}");
        assert_eq!(us(line, "lookup_us") + us(line, "read_us"), 0, "{line}");
    }
    // The server refused the put of the compile, because the store was not open.
    let puts = lines(&project.timings(), "put");
    assert!(!puts.is_empty(), "no put line");
    for line in &puts {
        assert_fields(line);
        assert_eq!(line["outcome"], "error", "{line}");
    }
}
