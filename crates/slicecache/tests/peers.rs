//! Two daemons that share their caches over the network, on one host.

mod common;

use common::{Client, Daemon, GROUP_KEY, Sandbox, free_port, xorshift};
use serde_json::Value;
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
    let start = Instant::now();
    while number(client, "peers") != wanted {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "{}",
            stats(client)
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

#[test]
fn a_daemon_goes_on_when_its_peer_is_killed_and_finds_it_again() {
    let sandbox = Sandbox::new();
    let (a, b) = pair(&sandbox);
    a.put("one", b"first");
    assert_eq!(b.get("one").unwrap(), b"first");
    let again = a.client.clone();
    a.kill9();
    let start = Instant::now();
    for key in 0..20 {
        assert_eq!(b.get(&format!("unknown {key}")), None);
    }
    // Only the first get waits for the dead peer, for a second.
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(b.get("one").unwrap(), b"first");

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
