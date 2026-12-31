//! Two daemons that share their caches over the network, on one host.

mod common;

use common::{
    Client, Daemon, GROUP_KEY, Sandbox, free_port, give_back, lock_port, unused, xorshift,
};
use serde_json::Value;
use std::net::UdpSocket;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const MIB: usize = 1 << 20;

fn stats(client: &Client) -> Value {
    let out = client.command(&["stats", "--json"]).output().unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

fn number(client: &Client, name: &str) -> u64 {
    stats(client)[name].as_u64().unwrap()
}

fn wait_for_peers(client: &Client, wanted: u64) {
    wait_for(client, "peers", wanted);
}

/// Wait until the stat `name` of `client` is `wanted`. Shows the stats and the daemon logs when
/// it does not come.
fn wait_for(client: &Client, name: &str, wanted: u64) {
    let start = Instant::now();
    while number(client, name) != wanted {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "{}\n{}",
            stats(client),
            client.logs()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Daemons with stores of these names. Each one has the list of all.
fn group(sandbox: &Sandbox, names: &[&str]) -> Vec<Client> {
    let ports: Vec<_> = names.iter().map(|_| free_port()).collect();
    let list: Vec<_> = ports
        .iter()
        .map(|port| format!("127.0.0.1:{port}"))
        .collect();
    let client = |(name, port): (&&str, &u16)| {
        let client = sandbox.store(name).env("SLICECACHE_GROUP_KEY", GROUP_KEY);
        client
            .flag("--mdns", "false")
            .flag("--peers", list.join(","))
            .flag("--peer-port", port.to_string())
    };
    names.iter().zip(&ports).map(client).collect()
}

fn pair(sandbox: &Sandbox) -> (Daemon, Daemon) {
    let clients = group(sandbox, &["a", "b"]);
    let (a, b) = (clients[0].start(), clients[1].start());
    wait_for_peers(&a.client, 1);
    wait_for_peers(&b.client, 1);
    (a, b)
}

#[test]
fn an_entry_comes_from_the_other_daemon_and_a_new_version_moves_only_what_changed() {
    let sandbox = Sandbox::new();
    let (a, b) = pair(&sandbox);
    let mut bytes = xorshift(1, 20 * MIB);
    a.put("one", &bytes);
    a.put("empty", b"");
    assert!(b.get("one").as_ref() == Some(&bytes));
    assert_eq!(b.get("empty").unwrap(), b"");
    assert_eq!(b.get("unknown"), None);
    let after_one = stats(&b.client);
    assert_eq!(after_one["bytes_served_peers"], 20 * MIB);
    assert_eq!(
        (&after_one["hits"], &after_one["misses"]),
        (&2.into(), &1.into())
    );
    let received = after_one["bytes_received"].as_u64().unwrap();
    assert!(
        (20 * MIB as u64..21 * MIB as u64).contains(&received),
        "{received}"
    );
    assert!(number(&a.client, "bytes_sent") >= received);

    bytes[5 * MIB] ^= 1;
    bytes.splice(9 * MIB..9 * MIB, *b"some new bytes");
    a.put("two", &bytes);
    assert!(b.get("two") == Some(bytes));
    let more = number(&b.client, "bytes_received") - received;
    assert!(more < 300_000, "{more}");
}

/// A lazy put is offered to the peers before its sync. Here the sync of a comes only after an
/// hour, as it can come after many seconds on a busy disk, and b still copies the entries.
#[test]
fn a_lazy_put_goes_to_the_peers_before_its_sync() {
    let sandbox = Sandbox::new();
    let clients = group(&sandbox, &["a", "b"]);
    let lazy = clients[0].clone();
    let lazy = lazy.env("SLICECACHE_DURABILITY", "lazy");
    let lazy = lazy.env("SLICECACHE_SYNC_INTERVAL_MS", "3600000");
    let (a, b) = (lazy.start(), clients[1].start());
    wait_for_peers(&a.client, 1);
    wait_for_peers(&b.client, 1);
    let bytes = xorshift(2, 3 * MIB);
    a.put("one", &bytes);
    a.put("empty", b"");
    assert_eq!(number(&a.client, "pending_puts"), 2);
    assert!(b.get("one").as_ref() == Some(&bytes));
    assert_eq!(b.get("empty").unwrap(), b"");
    assert_eq!(number(&a.client, "pending_puts"), 2, "no sync came between");
    let got = stats(&b.client);
    assert_eq!(
        (&got["hits"], &got["peer_timeouts"]),
        (&2.into(), &0.into())
    );
}

#[test]
fn a_daemon_goes_on_when_its_peer_is_killed_and_finds_it_again() {
    let sandbox = Sandbox::new();
    let (a, b) = pair(&sandbox);
    a.put("one", b"first");
    assert_eq!(b.get("one").unwrap(), b"first");
    let again = a.client.clone();
    a.kill9();
    // b has the entry, so it needs no peer for it: also while it still commits its copy in the
    // background (immediate mode), a get of b finds the copy.
    let logs = || format!("{}\n{}", stats(&b.client), b.client.logs());
    let one = b.get("one");
    assert!(one.as_deref() == Some(b"first"), "{}", logs());
    let start = Instant::now();
    for key in 0..20 {
        assert_eq!(b.get(&format!("unknown {key}")), None);
    }
    // The connection to the killed peer closes, and the next ask cannot dial it and removes
    // it. So at most the first gets wait for the dead peer, each for at most its find deadline
    // (1 s at most); after 3 faults in a row it would be skipped too.
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
    let one = b.get("one");
    assert!(one.as_deref() == Some(b"first"), "{}", logs());

    let a = again.start();
    a.put("new", b"second");
    let start = Instant::now();
    while b.get("new").is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(90),
            "{}",
            stats(&b.client)
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// A daemon that stops (SIGTERM) tells its peer first. The peer then has no peer at once, well
/// before the QUIC idle time (10 s) would show the end, and it does not ask the stopped daemon:
/// its gets wait for no find deadline and count no peer timeout.
#[test]
fn a_daemon_that_stops_costs_its_peer_no_find_timeout() {
    let sandbox = Sandbox::new();
    let (a, b) = pair(&sandbox);
    a.put("one", b"first");
    assert_eq!(b.get("one").unwrap(), b"first");
    a.terminate();
    let start = Instant::now();
    for key in 0..20 {
        assert_eq!(b.get(&format!("unknown {key}")), None);
    }
    let took = start.elapsed();
    let got = stats(&b.client);
    let logs = b.client.logs();
    assert_eq!(got["peer_timeouts"], 0, "{got}\n{logs}");
    assert_eq!(got["peers"], 0, "{got}\n{logs}");
    assert!(took < Duration::from_secs(5), "{took:?}");
}

/// A port probe of [`free_port`] must leave nothing on the port. Other test threads start
/// processes at the same time, and a new process gets a copy of each socket of this one: until
/// its exec, and for its whole life when the socket has no close-on-exec flag yet (on macOS
/// that flag comes in a second call after the socket). A probe that bound the port left such a
/// copy, and a daemon that got the port then ran with no network.
#[test]
fn a_port_probe_leaves_no_copy_in_a_process_that_starts_at_the_same_time() {
    let stop = Arc::new(AtomicBool::new(false));
    let threads: Vec<_> = (0..2)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Relaxed) {
                    Command::new("true").status().unwrap();
                }
            })
        })
        .collect();
    // The check below binds each port, and a new process can keep a copy of that socket too.
    // So these are ports that free_port never gives (it gives 20000 to 31999), below the ports
    // that the system gives (32768 and up on Linux). The lock keeps another test process that
    // runs this test at the same time from a port while it is checked here.
    let (mut free, mut held) = (0, Vec::new());
    for port in 32_000..32_768 {
        let Some(lock) = lock_port(port) else {
            continue;
        };
        if unused(port) {
            free += 1;
            if UdpSocket::bind(("0.0.0.0", port)).is_err() {
                held.push(port);
            }
        }
        give_back(lock).unwrap();
    }
    stop.store(true, Relaxed);
    threads
        .into_iter()
        .for_each(|thread| thread.join().unwrap());
    assert!(free > 0, "the probe finds no free port");
    assert!(
        held.is_empty(),
        "of {free} free ports, these were held after the probe: {held:?}"
    );
}

#[test]
fn nothing_listens_without_a_group_key() {
    let sandbox = Sandbox::new();
    let port = free_port();
    let client = sandbox.store("a").flag("--peer-port", port.to_string());
    let daemon = client.start();
    daemon.put("key", b"bytes");
    std::net::TcpListener::bind(("0.0.0.0", port)).unwrap();
    std::net::UdpSocket::bind(("0.0.0.0", port)).unwrap();
    assert!(!sandbox.path("a/peer.key").exists());
}

#[test]
fn a_port_that_is_in_use_does_not_stop_the_daemon() {
    let sandbox = Sandbox::new();
    let used = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = used.local_addr().unwrap().port().to_string();
    let client = sandbox.store("a").env("SLICECACHE_GROUP_KEY", GROUP_KEY);
    let client = client.flag("--mdns", "false").flag("--peer-port", port);
    let daemon = client.start();
    daemon.put("key", b"bytes");
    assert_eq!(daemon.get("key").unwrap(), b"bytes");
}

/// A put of `bytes` under `key` in the namespace `ns`, as `Client::try_put` does in `test`.
fn put_in(sandbox: &Sandbox, client: &Client, ns: &str, key: &str, bytes: &[u8]) {
    let file = tempfile::NamedTempFile::new_in(sandbox.path("")).unwrap();
    std::fs::write(file.path(), bytes).unwrap();
    let mut c = client.command(&["put", "--namespace", ns, key]);
    let out = c.arg(file.path()).output().unwrap();
    assert!(out.status.success(), "put {ns} {key}: {out:?}");
}

/// A get of `key` in the namespace `ns`, as `Client::get` does in `test`. `None` is a miss.
fn get_in(sandbox: &Sandbox, client: &Client, ns: &str, key: &str) -> Option<Vec<u8>> {
    let dir = tempfile::tempdir_in(sandbox.path("")).unwrap();
    let file = dir.path().join("out");
    let mut c = client.command(&["get", "--namespace", ns, key, "--output"]);
    let out = c.arg(&file).output().unwrap();
    match out.status.code() {
        Some(0) => Some(std::fs::read(&file).unwrap()),
        Some(1) => {
            assert_eq!(out.stderr, b"miss\n");
            assert!(!file.exists(), "a miss writes no file");
            None
        }
        _ => panic!("get {ns} {key}: {out:?}"),
    }
}

/// D-23: entries of the namespace `sccache-direct` stay on the machine that made them. B does
/// not ask A for one, and A does not offer one. An entry of another namespace still comes from
/// A, so the peers work. This test passes with the rule of B's lookup alone; the rule of A's
/// offer has its own unit test in daemon.rs.
#[test]
fn direct_entries_stay_local() {
    let sandbox = Sandbox::new();
    let (a, b) = pair(&sandbox);
    let direct = xorshift(2, 64 << 10);
    let plain = xorshift(3, 64 << 10);
    put_in(&sandbox, &a.client, "sccache-direct", "k1", &direct);
    put_in(&sandbox, &a.client, "test", "k2", &plain);
    let own = get_in(&sandbox, &a.client, "sccache-direct", "k1");
    assert!(own == Some(direct), "A does not have its own direct entry");

    // The proofs of the group also count as received bytes. Each daemon counts the other as a
    // peer after a proof, and A's puts and get ran since then, so only a request moves bytes now.
    let before = number(&b.client, "bytes_received");
    let got = get_in(&sandbox, &b.client, "sccache-direct", "k1");
    assert!(got.is_none(), "B got the direct entry from A");
    let after = stats(&b.client);
    assert_eq!(after["bytes_received"], before, "B asked A: {after}");
    assert_eq!(after["bytes_served_peers"], 0, "{after}");

    assert!(get_in(&sandbox, &b.client, "test", "k2") == Some(plain));
    assert!(number(&b.client, "bytes_received") > before);
}
