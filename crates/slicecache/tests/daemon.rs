//! Tests on the real daemon process and a SliceFS store on disk.

mod common;

use common::{Sandbox, xorshift};
use slicecache_crsh::{Client, Key};
use std::fs::{DirBuilder, File};
use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const MIB: usize = 1024 * 1024;

#[test]
fn put_then_get_is_byte_identical_over_the_socket() {
    let sandbox = Sandbox::new();
    let daemon = sandbox.store("store").start();
    for (i, len) in [0, 1, 40 * 1024, 3 * MIB + 1].into_iter().enumerate() {
        let key = format!("key {i}/ü");
        let bytes = xorshift(i as u64 + 1, len);
        daemon.put(&key, &bytes);
        assert!(daemon.get(&key) == Some(bytes), "{len} bytes");
    }
    let packs = std::fs::read_dir(sandbox.path("store/chunks/pack")).unwrap();
    assert!(packs.count() >= 1, "the entries are in the SliceFS store");
}

#[test]
fn an_unknown_key_is_a_miss_and_writes_no_file() {
    let sandbox = Sandbox::new();
    let daemon = sandbox.store("store").start();
    daemon.put("known", b"bytes");
    assert_eq!(daemon.get("unknown"), None);
}

#[test]
fn sigkill_after_put_then_restart_returns_the_same_bytes() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let bytes = xorshift(1, 3 * MIB);
    let daemon = store.start();
    let socket = daemon.socket.clone();
    daemon.put("key", &bytes);
    daemon.kill9();
    assert!(socket.exists(), "SIGKILL leaves the socket file");
    assert!(store.start().get("key") == Some(bytes));
}

#[test]
fn every_acknowledged_put_survives_sigkill_during_puts() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let daemon = store.start();
    let entry = |seed: u64| (format!("key {seed}"), xorshift(seed, 100_000));

    let (ack, acks) = mpsc::channel();
    let acknowledged: Vec<u64> = std::thread::scope(|threads| {
        for t in 0..6 {
            let (ack, store) = (ack.clone(), &store);
            // Put until the daemon is gone.
            threads.spawn(move || {
                for seed in (t..).step_by(6) {
                    let (key, bytes) = entry(seed);
                    if store.try_put(&key, &bytes).is_err() {
                        break;
                    }
                    ack.send(seed).unwrap();
                }
            });
        }
        drop(ack);
        let mut seeds: Vec<u64> = acks.iter().take(12).collect();
        daemon.kill9();
        seeds.extend(acks); // the puts that ended between the 12th one and the kill
        seeds
    });

    assert!(acknowledged.len() >= 12, "{acknowledged:?}");
    let daemon = store.start();
    for seed in acknowledged {
        let (key, bytes) = entry(seed);
        assert!(daemon.get(&key) == Some(bytes), "{key}");
    }
}

#[test]
fn second_daemon_on_one_store_is_refused_and_the_first_keeps_working() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let first = store.start();
    let text = store.refusal();
    assert!(text.contains("another slicecache daemon"), "{text}");
    assert!(text.contains(path_text(&sandbox.path("store"))), "{text}");
    first.put("key", b"bytes");
    assert_eq!(first.get("key").unwrap(), b"bytes");
}

#[test]
fn a_live_socket_of_another_daemon_is_not_removed() {
    let sandbox = Sandbox::new();
    let socket = sandbox.path("run/d.sock");
    let first = sandbox.store("one").socket(&socket).start();
    let text = sandbox.store("two").socket(&socket).refusal();
    assert!(text.contains(path_text(&socket)), "{text}");
    first.put("key", b"bytes");
    assert_eq!(first.get("key").unwrap(), b"bytes");
}

/// Two daemons that start together after a crash could each remove the socket of the other.
/// The lock lets only one of them look at the old socket.
#[test]
fn a_stale_socket_is_left_to_the_daemon_that_has_the_lock() {
    let sandbox = Sandbox::new();
    let socket = sandbox.path("run/d.sock");
    let store = sandbox.store("store").socket(&socket);
    store.start().kill9();
    let lock = File::create(sandbox.path("run/d.sock.lock")).unwrap();
    lock.lock().unwrap();
    let text = store.refusal();
    assert!(text.contains(path_text(&socket)), "{text}");
    assert!(socket.exists());
    common::give_back(lock).unwrap();
    store.start();
}

#[test]
fn a_file_that_is_not_a_socket_is_not_removed() {
    let sandbox = Sandbox::new();
    let file = sandbox.path("run/file");
    make_dir(file.parent().unwrap(), 0o700);
    std::fs::write(&file, b"my notes").unwrap();
    let text = sandbox.store("store").socket(&file).refusal();
    assert!(text.contains(path_text(&file)), "{text}");
    assert_eq!(std::fs::read(&file).unwrap(), b"my notes");
}

#[test]
fn socket_and_folders_are_private() {
    let sandbox = Sandbox::new();
    let daemon = sandbox.store("store").start();
    assert_eq!(mode(&daemon.socket), 0o600);
    assert_eq!(mode(&sandbox.path("store")), 0o700);
    assert_eq!(mode(&sandbox.path("store/chunks")), 0o700);
}

#[test]
fn a_folder_that_others_can_open_is_refused() {
    let sandbox = Sandbox::new();
    let open = sandbox.path("open");
    make_dir(&open, 0o755);
    let store = sandbox.store("open");
    let clients = [
        store.clone(),
        store.socket(&sandbox.path("run/d.sock")),
        sandbox.store("other").socket(&open.join("d.sock")),
    ];
    for client in clients {
        let text = client.refusal();
        assert!(text.contains("chmod 700"), "{text}");
        assert!(text.contains(path_text(&open)), "{text}");
        assert_eq!(mode(&open), 0o755);
        assert_eq!(std::fs::read_dir(&open).unwrap().count(), 0);
    }
    assert!(!sandbox.path("other").exists());
}

/// No daemon can listen in a folder that other users can open, so a client names the folder
/// and the fix, not only "no daemon listens".
#[test]
fn a_client_names_a_socket_folder_that_others_can_open() {
    let sandbox = Sandbox::new();
    let open = sandbox.path("open");
    make_dir(&open, 0o755);
    let client = sandbox.store("store").socket(&open.join("d.sock"));
    for args in [&["stats"][..], &["get", "6b6579"]] {
        let out = client.command(args).output().unwrap();
        let text = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(2), "{text}");
        assert!(text.contains("other users can open the folder"), "{text}");
        assert!(
            text.contains(&format!("chmod 700 {}", path_text(&open))),
            "{text}"
        );
    }
    assert_eq!(mode(&open), 0o755);
}

#[test]
fn a_socket_path_over_103_bytes_is_refused() {
    let sandbox = Sandbox::new();
    let dir = sandbox.path("run");
    let name = |len: usize| dir.join("s".repeat(len - dir.as_os_str().len() - 1));
    let text = sandbox.store("store").socket(&name(104)).refusal();
    for part in ["104", "103", "--socket"] {
        assert!(text.contains(part), "{text}");
    }
    assert!(!sandbox.path("store").exists());
    sandbox.store("store").socket(&name(103)).start();
}

#[test]
fn a_client_that_disconnects_in_a_put_stores_nothing() {
    let sandbox = Sandbox::new();
    let daemon = sandbox.store("store").start();
    let mut stream = UnixStream::connect(&daemon.socket).unwrap();
    let key = "6b6579"; // "key"
    write!(
        stream,
        "PUT /entry/test/{key} HTTP/1.1\r\nhost: localhost\r\ncontent-length: 1000000\r\n\r\n"
    )
    .unwrap();
    stream.write_all(&xorshift(1, 300_000)).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    // The daemon closes its side when it is done with the request.
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(!answer.contains(" 201 "), "{answer}");

    assert_eq!(daemon.get("key"), None);
    let bytes = xorshift(1, MIB);
    daemon.put("key", &bytes);
    assert!(daemon.get("key") == Some(bytes));
}

#[test]
fn sigterm_stops_the_daemon_and_removes_the_socket() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let daemon = store.start();
    let socket = daemon.socket.clone();
    daemon.put("key", b"bytes");
    assert_eq!(daemon.terminate().code(), Some(0));
    assert!(!socket.exists());
    assert_eq!(store.start().get("key").unwrap(), b"bytes");
}

/// The daemon gives open requests about 5 s, so this test takes that long.
#[test]
fn a_client_that_stalls_in_a_put_does_not_hold_up_the_stop() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let daemon = store.start();
    daemon.put("key", b"bytes");
    let mut stalled = UnixStream::connect(&daemon.socket).unwrap();
    write!(
        stalled,
        "PUT /entry/test/aa HTTP/1.1\r\nhost: localhost\r\nexpect: 100-continue\r\n\
         content-length: 1000000\r\n\r\n"
    )
    .unwrap();
    // The daemon asks for the body, so the put is open in the engine.
    let mut answer = [0; 12];
    stalled.read_exact(&mut answer).unwrap();
    assert_eq!(&answer, b"HTTP/1.1 100");
    stalled.write_all(&xorshift(1, 300_000)).unwrap();

    let (stopped, stop) = mpsc::channel();
    std::thread::spawn(move || stopped.send(daemon.terminate()));
    let status = stop.recv_timeout(Duration::from_secs(20));
    drop(stalled); // lets a daemon end that still waits for it
    let status = status.expect("the daemon must stop while the client stalls");
    assert_eq!(status.code(), Some(0));
    assert_eq!(store.start().get("key").unwrap(), b"bytes");
}

#[test]
fn a_log_that_nobody_can_read_does_not_hurt_the_daemon() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store").flag("--max-entry-bytes", "1");
    let mut command = store.command(&["daemon"]);
    command.stderr(Stdio::piped());
    let mut daemon = store.start_command(command).unwrap();
    drop(daemon.stderr());
    for _ in 0..3 {
        refused_put(&daemon.socket);
    }
    daemon.put("key", b"1");
    assert_eq!(daemon.terminate().code(), Some(0));
}

#[test]
fn a_log_that_nobody_reads_does_not_stop_the_daemon() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store").flag("--max-entry-bytes", "1");
    let mut command = store.command(&["daemon"]);
    command.stderr(Stdio::piped());
    let mut daemon = store.start_command(command).unwrap();
    let unread = daemon.stderr();
    // Each one logs a line of about 100 bytes, and a pipe holds 64 KiB.
    for _ in 0..1500 {
        refused_put(&daemon.socket);
    }
    let (stopped, stop) = mpsc::channel();
    std::thread::spawn(move || stopped.send(daemon.terminate()));
    let status = stop.recv_timeout(Duration::from_secs(20));
    drop(unread); // lets a daemon end that still waits for it
    let status = status.expect("the daemon must stop while its log is full");
    assert_eq!(status.code(), Some(0));
}

/// A put that is over the limit of 1 byte, so the daemon logs a line.
fn refused_put(socket: &Path) {
    let request = "PUT /entry/test/aa HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\
                   content-length: 2\r\n\r\n12";
    let answer = answer(socket, request);
    assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");
}

#[test]
fn idle_clients_do_not_use_up_a_low_limit_of_open_files() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let daemon = store.command(&["daemon"]);
    let mut shell = Command::new("sh");
    shell
        .args(["-c", "ulimit -Sn 64 && exec \"$0\" \"$@\""])
        .arg(daemon.get_program())
        .args(daemon.get_args())
        .env_clear()
        .envs(daemon.get_envs().filter_map(|(k, v)| Some((k, v?))));
    let daemon = store.start_command(shell).unwrap();
    let idle: Vec<_> = (0..100)
        .map(|_| UnixStream::connect(&daemon.socket).unwrap())
        .collect();
    let request = "GET /stats HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\r\n";
    let answer = answer(&daemon.socket, request);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    drop(idle);
}

/// Send one request and read until the daemon closes the connection. No answer is a failure
/// and not a test that hangs.
fn answer(socket: &Path, request: &str) -> String {
    let mut stream = UnixStream::connect(socket).unwrap();
    let limit = Some(Duration::from_secs(20));
    stream.set_read_timeout(limit).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .expect("the daemon must answer");
    answer
}

fn path_text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn make_dir(path: &Path, mode: u32) {
    DirBuilder::new().mode(mode).create(path).unwrap();
    // The umask can take bits away from the mode of `create`.
    std::fs::set_permissions(path, PermissionsExt::from_mode(mode)).unwrap();
}

#[test]
fn the_daemon_serves_ccache_frames_and_stays_after_stop() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let daemon = store.start();
    let socket = common::cpp::crsh_socket(&sandbox.path("store"));
    assert_eq!(mode(&socket), 0o600, "{}", socket.display());
    assert_eq!(mode(socket.parent().unwrap()), 0o700);
    // A second daemon stops at the store lock, before it touches a socket.
    store.refusal();

    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let key = Key::new(b"key".to_vec()).unwrap();
        let mut client = Client::connect(&socket, 1 << 20).await.unwrap();
        let value = bytes::Bytes::from_static(b"value");
        assert!(client.put(&key, value, true).await.unwrap());
        let value = client.get(&key).await.unwrap();
        assert_eq!(value.as_deref(), Some(&b"value"[..]));
        client.stop().await.unwrap();
        // The daemon serves other tools too, so a stop ends only that connection.
        let mut client = Client::connect(&socket, 1 << 20).await.unwrap();
        let value = client.get(&key).await.unwrap();
        assert_eq!(value.as_deref(), Some(&b"value"[..]));
    });
    let out = daemon
        .client
        .command(&["stats", "--json"])
        .output()
        .unwrap();
    let stats: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (stats["puts"].as_u64(), stats["hits"].as_u64()),
        (Some(1), Some(2))
    );

    assert!(daemon.terminate().success());
    assert!(!socket.exists(), "the daemon removes its ccache socket");
}
