//! End-to-end test of `slicecache-measure baseline` through the built binary.

use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn baseline(state: &Path, dir: &Path) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_slicecache-measure"))
        .arg("baseline")
        .arg("--state")
        .arg(state)
        .arg(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn zstd1(bytes: &[u8]) -> u64 {
    zstd::bulk::compress(bytes, 1).unwrap().len() as u64
}

/// Bytes that compress, and differ by the seed.
fn object(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| (i % 61) as u8 ^ seed.wrapping_mul(7))
        .collect()
}

#[test]
fn whole_file_duplicates_count_once_over_runs() {
    let work = tempfile::tempdir().unwrap();
    let state = work.path().join("state.json");
    let first = work.path().join("first");
    let second = work.path().join("second");
    let same = object(1, 5000);
    let before = object(2, 7000);
    let after = object(3, 7001);
    put(&first, "CMakeFiles/a.dir/same.c.o", &same);
    put(&first, "CMakeFiles/b.dir/changed.cpp.o", &before);
    put(&first, "notes.txt", b"not an object file");
    put(&second, "CMakeFiles/a.dir/same.c.o", &same);
    put(&second, "CMakeFiles/b.dir/changed.cpp.o", &after);
    put(&second, "libx.a", &object(4, 3000));

    // A missing state file starts empty.
    assert!(!state.exists());
    let r1 = baseline(&state, &first);
    assert_eq!(r1["files"], 2);
    assert_eq!(r1["distinct"], 2);
    assert_eq!(r1["run_new"], 2);

    let r2 = baseline(&state, &second);
    let sizes = (same.len() + before.len() + after.len()) as u64;
    let packed = zstd1(&same) + zstd1(&before) + zstd1(&after);
    assert_eq!(r2["files"], 4);
    assert_eq!(r2["distinct"], 3);
    assert_eq!(r2["raw_bytes"], sizes);
    assert_eq!(r2["zstd_bytes"], packed);
    assert_eq!(r2["run_files"], 2);
    assert_eq!(r2["run_new"], 1);
    assert_eq!(r2["run_zstd_bytes"], zstd1(&after));
    assert!(packed < sizes, "the test objects must compress");

    // The same folder again adds no content.
    let r3 = baseline(&state, &second);
    assert_eq!(r3["distinct"], 3);
    assert_eq!(r3["raw_bytes"], sizes);
    assert_eq!(r3["zstd_bytes"], packed);
    assert_eq!(r3["run_new"], 0);
    assert_eq!(r3["run_zstd_bytes"], 0);
}

/// A cache entry of a compile holds the object and the files that the compile writes beside
/// it: the dependency file (CMake names it `<object>.d`, sccache's default is `<stem>.d`), and
/// `.dwo`, `.gcno`, `.su`, `.ci`, `.dia` when flags ask for them. The baseline counts them too,
/// but not a `.d` or `.dwo` with no object (cargo writes `.d` files in the same build folder).
#[test]
fn the_files_beside_an_object_count_and_lone_ones_do_not() {
    let work = tempfile::tempdir().unwrap();
    let state = work.path().join("state.json");
    let dir = work.path().join("build");
    let obj = object(1, 5000);
    let (cmake_d, plain_d, dwo) = (object(2, 900), object(3, 800), object(4, 3000));
    put(&dir, "CMakeFiles/a.dir/a.cpp.o", &obj);
    put(&dir, "CMakeFiles/a.dir/a.cpp.o.d", &cmake_d);
    put(&dir, "CMakeFiles/a.dir/a.cpp.dwo", &dwo);
    put(&dir, "b.o", &object(5, 4000));
    put(&dir, "b.d", &plain_d);
    put(&dir, "target/debug/deps/x-1234.d", &object(6, 700));
    put(&dir, "lone.dwo", &object(7, 600));

    let r = baseline(&state, &dir);
    assert_eq!(r["files"], 2, "objects");
    assert_eq!(r["distinct"], 2);
    assert_eq!(r["side_files"], 3, "{r}");
    assert_eq!(r["side_distinct"], 3);
    let sizes = obj.len() + cmake_d.len() + dwo.len() + 4000 + plain_d.len();
    assert_eq!(r["raw_bytes"], sizes as u64);
    let packed = zstd1(&obj) + zstd1(&cmake_d) + zstd1(&dwo) + zstd1(&object(5, 4000));
    assert_eq!(r["zstd_bytes"], packed + zstd1(&plain_d));
}

/// A state file of an older version, with no fields for the side files, still loads.
#[test]
fn an_old_state_file_loads() {
    let work = tempfile::tempdir().unwrap();
    let state = work.path().join("state.json");
    std::fs::write(
        &state,
        br#"{"files":1,"distinct":1,"raw_bytes":5,"zstd_bytes":4,"hashes":["00"]}"#,
    )
    .unwrap();
    let dir = work.path().join("build");
    put(&dir, "x.o", &object(1, 100));
    let r = baseline(&state, &dir);
    assert_eq!(r["files"], 2);
    assert_eq!(r["side_files"], 0);
}

#[test]
fn a_state_file_in_the_build_folder_is_refused() {
    let work = tempfile::tempdir().unwrap();
    put(work.path(), "x.o", b"object");
    let out = Command::new(env!("CARGO_BIN_EXE_slicecache-measure"))
        .arg("baseline")
        .arg("--state")
        .arg(work.path().join("state.json"))
        .arg(work.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!work.path().join("state.json").exists());
}

// The guards of the phase-8 scripts (T-08-01, T-08-07). Each call below must stop before the
// script makes a folder, builds or reaches a machine. HOME is a temporary folder, so no real
// cache or project of the owner can be touched even if a guard fails.

fn script(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/measure")
        .join(name)
}

fn run_script(name: &str, home: &Path, vars: &[(&str, &Path)], args: &[&str]) -> (bool, String) {
    let mut c = Command::new("bash");
    c.arg(script(name)).args(args).env_clear();
    c.env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("NICE", "0");
    // If a guard breaks, the script stops at its check for programs, before any build.
    c.env("SCCACHE_BIN", "/nonexistent");
    for (k, v) in vars {
        c.env(k, v);
    }
    let out = c.output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_measure_scripts_parse() {
    for name in ["cmake-front.sh", "cmake-peer.sh", "lib.sh"] {
        let out = Command::new("bash")
            .arg("-n")
            .arg(script(name))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn cmake_front_refuses_a_work_folder_of_the_owner() {
    let sandbox = tempfile::tempdir().unwrap();
    let home = sandbox.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let refused = [
        (home.clone(), "must not be HOME"),
        (home.join(".cache/m"), "belongs to the owner"),
        (home.join("Library/Caches/m"), "belongs to the owner"),
        (
            home.join(".local/share/slicecache/m"),
            "belongs to the owner",
        ),
        (home.join("projects/clang2rust/m"), "belongs to the owner"),
        (home.join(".cargo/m"), "belongs to the owner"),
        (repo.join("target/cmake-front-guard"), "lies in the repo"),
    ];
    for (work, why) in refused {
        let (ok, err) = run_script(
            "cmake-front.sh",
            &home,
            &[("WORK", &work), ("PROJECT", Path::new("tiny"))],
            &["count"],
        );
        assert!(!ok, "WORK {} was accepted", work.display());
        assert!(err.contains(why), "WORK {}: {err}", work.display());
        // HOME itself exists already; every other WORK must not be made.
        assert!(
            work == home || !work.exists(),
            "WORK {} was made",
            work.display()
        );
    }
}

#[test]
fn cmake_peer_refuses_a_machine_that_is_not_allowed() {
    let sandbox = tempfile::tempdir().unwrap();
    for (machines, why) in [
        ("lpm-ci-runner,slicecache-b", "is not allowed"),
        ("slicecache-a,lpm-ci-runner-2", "is not allowed"),
        ("slicecache-a,slicecache-a", "two different names"),
        ("slicecache-a,slicecache-b,lpm-ci-runner", "is not allowed"),
    ] {
        let (ok, err) = run_script(
            "cmake-peer.sh",
            sandbox.path(),
            &[("MACHINES", Path::new(machines))],
            &["cleanup"],
        );
        assert!(!ok, "MACHINES {machines} was accepted");
        assert!(err.contains(why), "MACHINES {machines}: {err}");
    }
}
