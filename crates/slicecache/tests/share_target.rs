//! `slicecache share-target` on folders that look like cargo build folders, and on a real
//! cargo project.
//!
//! Most Linux disks cannot share blocks. There each test checks that nothing was changed.

mod common;

use common::{Sandbox, xorshift};
use std::collections::BTreeMap;
use std::fs::File;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

const KIB: usize = 1024;
const TEMP: &str = ".slicecache-share-temp-123";

/// What must stay the same: content, date, mode and the names of one file.
type State = BTreeMap<PathBuf, (Vec<u8>, i64, i64, u32, u64)>;

fn state(folder: &Path) -> State {
    let mut out = State::new();
    for path in files(folder) {
        let m = std::fs::metadata(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let file = (bytes, m.mtime(), m.mtime_nsec(), m.mode(), m.nlink());
        out.insert(path, file);
    }
    out
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.push(path);
        }
    }
    out
}

fn inodes(folder: &Path) -> BTreeMap<PathBuf, u64> {
    let inode = |path: PathBuf| {
        let inode = std::fs::metadata(&path).unwrap().ino();
        (path, inode)
    };
    files(folder).into_iter().map(inode).collect()
}

/// `<name>/debug` as cargo makes it, with no files.
fn target(sandbox: &Sandbox, name: &str) -> PathBuf {
    let target = sandbox.path(name);
    std::fs::create_dir_all(target.join("debug/deps")).unwrap();
    File::create(target.join("debug/.cargo-lock")).unwrap();
    target
}

fn write(path: PathBuf, bytes: &[u8], mode: u32, age: u64) -> PathBuf {
    std::fs::write(&path, bytes).unwrap();
    let date = SystemTime::now() - Duration::from_secs(age);
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(date)
        .unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(mode)).unwrap();
    path
}

fn share(sandbox: &Sandbox, folders: &[&Path]) -> Output {
    let mut command = sandbox.client().command(&["share-target"]);
    command.args(folders).output().unwrap()
}

/// The report, or `None` when this disk cannot share blocks.
fn shared(out: Output) -> Option<String> {
    let stderr = String::from_utf8(out.stderr).unwrap();
    if stderr.contains("cannot share blocks") {
        assert_eq!(out.status.code(), Some(2), "{stderr}");
        // CI sets the variable when the disk can share blocks, as APFS can. Only for the tests,
        // so `--help` does not show it.
        let clones = std::env::var_os("SLICECACHE_TEST_CLONES").is_some();
        assert!(!clones && !cfg!(target_os = "macos"), "{stderr}");
        return None;
    }
    assert!(out.status.success(), "{stderr}");
    Some(String::from_utf8(out.stdout).unwrap())
}

#[test]
fn equal_blocks_are_shared_and_the_files_stay_the_same() {
    let sandbox = Sandbox::new();
    let (one, two) = (target(&sandbox, "one"), target(&sandbox, "two"));
    let bytes = xorshift(1, 3000 * KIB + 123);
    write(one.join("debug/deps/liba-1.rlib"), &bytes, 0o644, 100);
    // The same bytes but for one changed byte and a longer end, with another name.
    let mut other = bytes.clone();
    other[1_000_000] ^= 1;
    other.extend_from_slice(b"more");
    let a = write(two.join("debug/deps/liba-2.rlib"), &other, 0o555, 50);
    std::fs::hard_link(&a, two.join("debug/liba.rlib")).unwrap();
    // A shorter one, and one with no equal block.
    write(two.join("debug/deps/short"), &bytes[..999 * KIB], 0o600, 40);
    write(
        two.join("debug/deps/new"),
        &xorshift(2, 500 * KIB),
        0o644,
        30,
    );
    // A run that was interrupted.
    std::fs::write(two.join("debug/deps").join(TEMP), b"half").unwrap();

    let mut before = state(sandbox.path("").as_path());
    let old = inodes(&two);
    let report = shared(share(&sandbox, &[&one, &two]));
    if report.is_some() {
        before.remove(&two.join("debug/deps").join(TEMP));
    }
    assert!(state(sandbox.path("").as_path()) == before);
    let Some(report) = report else { return };
    assert!(
        report.starts_with("shared 3 of 7 MiB in 2 files"),
        "{report}"
    );

    let new = inodes(&two);
    let changed = |name: &str| old[&two.join(name)] != new[&two.join(name)];
    assert!(changed("debug/deps/liba-2.rlib") && changed("debug/deps/short"));
    assert!(!changed("debug/deps/new"));
    assert_eq!(new[&a], new[&two.join("debug/liba.rlib")], "still one file");

    // A build that writes one copy does not change the other.
    std::fs::set_permissions(&a, PermissionsExt::from_mode(0o644)).unwrap();
    std::fs::write(&a, b"a new build").unwrap();
    assert!(std::fs::read(one.join("debug/deps/liba-1.rlib")).unwrap() == bytes);
}

#[test]
fn a_second_run_changes_nothing_until_a_build_writes_new_files() {
    let sandbox = Sandbox::new();
    let (one, two) = (target(&sandbox, "one"), target(&sandbox, "two"));
    let bytes = xorshift(1, 2000 * KIB);
    write(one.join("debug/a"), &bytes, 0o644, 100);
    let copy = write(two.join("debug/a"), &bytes, 0o644, 50);
    if shared(share(&sandbox, &[&one, &two])).is_none() {
        return;
    }
    let before = (inodes(&one), inodes(&two));
    let report = shared(share(&sandbox, &[&one, &two])).unwrap();
    assert!(report.starts_with("shared 0 of"), "{report}");
    assert_eq!((inodes(&one), inodes(&two)), before);

    // Written in place, so it keeps the attribute of the first run.
    write(copy, &bytes, 0o644, 10);
    let report = shared(share(&sandbox, &[&one, &two])).unwrap();
    assert!(report.starts_with("shared 1 of"), "{report}");
}

#[test]
fn a_file_with_a_name_outside_the_folders_is_left_alone() {
    let sandbox = Sandbox::new();
    let (one, two) = (target(&sandbox, "one"), target(&sandbox, "two"));
    let bytes = xorshift(1, 2000 * KIB);
    write(one.join("debug/a"), &bytes, 0o644, 100);
    let linked = write(two.join("debug/a"), &bytes, 0o644, 50);
    std::fs::hard_link(&linked, sandbox.path("outside")).unwrap();
    let before = inodes(&two);
    shared(share(&sandbox, &[&one, &two]));
    assert_eq!(inodes(&two), before);
}

/// Two folders with one equal file. Returns the second file.
fn two_equal(sandbox: &Sandbox) -> (PathBuf, PathBuf, PathBuf) {
    let (one, two) = (target(sandbox, "one"), target(sandbox, "two"));
    let bytes = xorshift(1, 2000 * KIB);
    write(one.join("debug/deps/a"), &bytes, 0o644, 100);
    let copy = write(two.join("debug/deps/a"), &bytes, 0o644, 50);
    (one, two, copy)
}

#[test]
fn a_file_with_its_own_attributes_is_left_alone() {
    let sandbox = Sandbox::new();
    let (one, two, copy) = two_equal(&sandbox);
    // The name is the same, so only the value tells them apart.
    for (path, value) in [(&one.join("debug/deps/a"), b"1"), (&copy, b"2")] {
        let file = File::open(path).unwrap();
        let flags = rustix::fs::XattrFlags::empty();
        if rustix::fs::fsetxattr(&file, "user.mine", value, flags).is_err() {
            return; // this disk has no attributes
        }
    }
    let before = inodes(&two);
    if let Some(report) = shared(share(&sandbox, &[&one, &two])) {
        assert!(report.starts_with("shared 0 of"), "{report}");
    }
    assert_eq!(inodes(&two), before);
}

#[cfg(target_os = "macos")] // Linux has no values of this size
#[test]
fn a_file_with_a_very_long_attribute_does_not_stop_the_others() {
    let sandbox = Sandbox::new();
    let (one, two, copy) = two_equal(&sandbox);
    let bytes = xorshift(2, 2000 * KIB);
    write(one.join("debug/deps/b"), &bytes, 0o644, 20);
    write(two.join("debug/deps/b"), &bytes, 0o644, 10);
    let file = File::open(&copy).unwrap();
    let flags = rustix::fs::XattrFlags::empty();
    rustix::fs::fsetxattr(&file, "user.mine", &[1; 100 * 1024], flags).unwrap();
    if let Some(report) = shared(share(&sandbox, &[&one, &two])) {
        assert!(report.contains("in 1 files"), "{report}");
    }
}

#[test]
fn a_file_that_cannot_be_replaced_does_not_stop_the_others_and_stays_whole() {
    let sandbox = Sandbox::new();
    let (one, two, copy) = two_equal(&sandbox);
    let fixed = two.join("debug/fixed");
    std::fs::create_dir(&fixed).unwrap();
    std::fs::hard_link(&copy, fixed.join("a")).unwrap();
    let bytes = xorshift(2, 2000 * KIB);
    write(one.join("debug/deps/b"), &bytes, 0o644, 20);
    write(two.join("debug/deps/b"), &bytes, 0o644, 10);
    std::fs::set_permissions(&fixed, PermissionsExt::from_mode(0o555)).unwrap();
    let before = state(&two);
    let report = shared(share(&sandbox, &[&one, &two]));
    std::fs::set_permissions(&fixed, PermissionsExt::from_mode(0o755)).unwrap();
    assert!(
        state(&two) == before,
        "both names are one file, with no temp file"
    );
    if let Some(report) = report {
        assert!(report.contains("in 1 files"), "{report}");
    }
}

#[test]
fn a_copy_of_a_shared_folder_is_shared_too() {
    let sandbox = Sandbox::new();
    let (one, two, copy) = two_equal(&sandbox);
    if shared(share(&sandbox, &[&one, &two])).is_none() {
        return;
    }
    // With the attributes and the date, as `cp -a` does.
    let three = target(&sandbox, "three");
    let cp = Command::new("cp")
        .arg(if cfg!(target_os = "macos") {
            "-p"
        } else {
            "-a"
        })
        .args([&copy, &three.join("debug/deps/a")])
        .status();
    assert!(cp.unwrap().success());
    let report = shared(share(&sandbox, &[&one, &two, &three])).unwrap();
    assert!(report.contains("in 1 files"), "{report}");
}

#[test]
fn the_dates_of_folders_stay() {
    let sandbox = Sandbox::new();
    let (one, two, copy) = two_equal(&sandbox);
    let date = |path: &Path| std::fs::metadata(path).unwrap().modified().unwrap();
    let folders = [copy.parent().unwrap().to_path_buf(), two.join("debug")];
    let before = folders.each_ref().map(|f| date(f));
    shared(share(&sandbox, &[&one, &two]));
    assert_eq!(folders.each_ref().map(|f| date(f)), before);
}

#[test]
fn a_build_in_an_inner_folder_is_seen() {
    let sandbox = Sandbox::new();
    let (one, two, _) = two_equal(&sandbox);
    let inner = target(&sandbox, "two/debug/inner");
    let build = File::open(inner.join("debug/.cargo-lock")).unwrap();
    build.lock_shared().unwrap();
    let out = share(&sandbox, &[&one, &two]);
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("a build uses"), "{stderr}");
}

#[test]
fn a_folder_that_a_build_uses_is_refused() {
    let sandbox = Sandbox::new();
    let (one, two) = (target(&sandbox, "one"), target(&sandbox, "two"));
    let bytes = xorshift(1, 2000 * KIB);
    write(one.join("debug/a"), &bytes, 0o644, 100);
    write(two.join("debug/a"), &bytes, 0o644, 50);
    let before = inodes(&two);
    // A build has a shared lock on this file.
    let build = File::open(two.join("debug/.cargo-lock")).unwrap();
    build.lock_shared().unwrap();
    let out = share(&sandbox, &[&one, &two]);
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr.contains("a build uses"), "{stderr}");
    assert_eq!(inodes(&two), before);
}

#[test]
fn a_folder_with_no_build_is_an_error() {
    let sandbox = Sandbox::new();
    let out = share(&sandbox, &[&sandbox.path("")]);
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr.contains("no cargo build"), "{stderr}");
}

/// With no arguments, in a repository with two worktrees that differ in one line.
#[test]
fn cargo_compiles_nothing_again_and_each_worktree_keeps_its_own_code() {
    let sandbox = Sandbox::new();
    let (one, two) = (sandbox.path("one"), sandbox.path("two"));
    let run = |dir: &Path, program: &str, args: &[&str]| {
        let mut command = Command::new(program);
        command.current_dir(dir).args(args);
        command.env_remove("CARGO_TARGET_DIR");
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            command.env_remove(name);
        }
        let out = command.output().unwrap();
        assert!(out.status.success(), "{program} {args:?}: {out:?}");
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    let cargo = env!("CARGO");
    std::fs::create_dir_all(one.join("src")).unwrap();
    let manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    std::fs::write(one.join("Cargo.toml"), manifest).unwrap();
    std::fs::write(one.join(".gitignore"), "target\n").unwrap();
    let code = |text: &str| format!("fn main() {{ println!(\"{text}\"); }}\n");
    std::fs::write(one.join("src/main.rs"), code("one")).unwrap();
    run(&one, "git", &["init", "-q"]);
    run(&one, "git", &["add", "."]);
    let user = ["-c", "user.name=t", "-c", "user.email=t@localhost"];
    let commit = ["-c", "commit.gpgsign=false", "commit", "-qm", "one"];
    run(&one, "git", &[&user[..], &commit[..]].concat());
    run(&one, "git", &["worktree", "add", "-q", "../two"]);
    std::fs::write(two.join("src/main.rs"), code("two")).unwrap();
    run(&one, cargo, &["build"]);
    run(&two, cargo, &["build"]);
    // A worktree with no build does not matter.
    run(&one, "git", &["worktree", "add", "-q", "../three"]);
    std::fs::create_dir(sandbox.path("three/target")).unwrap();

    let path = std::env::var_os("PATH").unwrap();
    let mut command = sandbox
        .client()
        .env("PATH", path)
        .command(&["share-target"]);
    let report = shared(command.current_dir(&two).output().unwrap());
    if let Some(report) = &report {
        assert!(report.contains("of 2 build folders"), "{report}");
        assert!(!report.contains("in 0 files"), "{report}");
    }
    for (dir, text) in [(&one, "one\n"), (&two, "two\n")] {
        let (_, log) = run(dir, cargo, &["build"]);
        assert!(!log.contains("Compiling"), "{log}");
        assert_eq!(run(dir, cargo, &["run", "-q"]).0, text);
    }
}
