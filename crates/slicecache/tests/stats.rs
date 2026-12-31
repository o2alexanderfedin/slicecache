//! `slicecache stats` on the real daemon.

mod common;

use common::{Client, Sandbox, xorshift};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::process::Output;

const MIB: usize = 1024 * 1024;

fn stats(client: &Client, args: &[&str]) -> Output {
    client.command(&["stats"]).args(args).output().unwrap()
}

/// What `stats` prints.
fn text(client: &Client, args: &[&str]) -> String {
    let out = stats(client, args);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// What `stats --json` prints: one object on one line.
fn json(client: &Client) -> Value {
    let text = text(client, &["--json"]);
    assert_eq!(text.find('\n'), Some(text.len() - 1), "{text:?}");
    serde_json::from_str(&text).unwrap()
}

/// Two puts of the same random bytes, two hits and one miss.
fn use_the_cache(client: &Client) {
    let bytes = xorshift(1, MIB);
    client.put("one", &bytes);
    client.put("two", &bytes);
    for _ in 0..2 {
        assert!(client.get("one").as_ref() == Some(&bytes));
    }
    assert_eq!(client.get("unknown"), None);
}

#[test]
fn stats_count_hits_misses_puts_and_bytes() {
    let sandbox = Sandbox::new();
    let daemon = sandbox.store("store").start();
    use_the_cache(&daemon.client);
    let mut stats = json(&daemon.client);
    let stats = stats.as_object_mut().unwrap();
    stats.remove("uptime_seconds").unwrap().as_u64().unwrap();
    // zstd cannot make the random bytes smaller, so they are on disk one time.
    let disk = stats.remove("disk_bytes").unwrap().as_u64().unwrap();
    assert!((MIB as u64..2 * MIB as u64).contains(&disk), "{disk}");
    let expected = json!({
        "hits": 2,
        "misses": 1,
        "puts": 2,
        "errors": 0,
        "evicted": 0,
        "refused": 0,
        "bytes_served_local": 2 * MIB,
        "bytes_served_peers": 0,
        "bytes_received": 0,
        "bytes_sent": 0,
        "bad_chunks": 0,
        "peers": 0,
        "entries": 2,
        "entry_bytes": 2 * MIB,
        "lost_puts": 0,
        "pending_puts": 0,
        "direct_puts": 0,
        "direct_dropped": 0,
        "direct_remove_failed": 0,
        "direct_hits": 0,
        "direct_misses_no_entry": 0,
        "direct_misses_changed": 0,
        "direct_misses_not_allowed": 0,
        "direct_misses_fault": 0,
        "direct_not_allowed": {},
        "verify_checks": 0,
        "verify_mismatches": 0,
        "verify_failed": 0,
        "peer_timeouts": 0,
        "peer_faults": 0,
        "peers_skipped": 0,
        "peer_switches": 0,
    });
    assert_eq!(Value::Object(stats.clone()), expected);
    // The pending log is private, and empty when the puts are immediate.
    let log = std::fs::metadata(sandbox.path("store/pending.log")).unwrap();
    assert_eq!((log.permissions().mode() & 0o777, log.len()), (0o600, 0));
}

#[test]
fn the_text_has_the_same_numbers_as_the_json() {
    let sandbox = Sandbox::new();
    let daemon = sandbox.store("store").start();
    use_the_cache(&daemon.client);
    let before = json(&daemon.client);
    let text = text(&daemon.client, &[]);
    let after = json(&daemon.client);

    let lines: Vec<&str> = text.lines().collect();
    let uptime = lines[0].strip_prefix("Since the daemon started (");
    let uptime = uptime.and_then(|rest| rest.strip_suffix(" s)"));
    let uptime: u64 = uptime.expect(&text).parse().unwrap();
    let uptimes = [&before, &after].map(|json| json["uptime_seconds"].as_u64().unwrap());
    assert!((uptimes[0]..=uptimes[1]).contains(&uptime), "{text}");

    let expected = [
        ("hits", "hits"),
        ("misses", "misses"),
        ("puts", "puts"),
        ("errors", "errors"),
        ("lost puts", "lost_puts"),
        ("direct puts", "direct_puts"),
        ("direct entries dropped", "direct_dropped"),
        ("direct removals lost", "direct_remove_failed"),
        ("direct hits", "direct_hits"),
        ("direct misses, no entry", "direct_misses_no_entry"),
        ("direct misses, changed", "direct_misses_changed"),
        ("direct misses, not allowed", "direct_misses_not_allowed"),
        ("direct misses, fault", "direct_misses_fault"),
        ("direct verify checks", "verify_checks"),
        ("direct verify mismatches", "verify_mismatches"),
        ("direct verify failed", "verify_failed"),
        ("evicted entries", "evicted"),
        ("not stored (full)", "refused"),
        ("served from local store", "bytes_served_local"),
        ("served from peers", "bytes_served_peers"),
        ("received from peers", "bytes_received"),
        ("sent to peers", "bytes_sent"),
        ("wrong chunks of peers", "bad_chunks"),
        ("peer timeouts", "peer_timeouts"),
        ("other peer faults", "peer_faults"),
        ("peers skipped by breaker", "peers_skipped"),
        ("switched to another peer", "peer_switches"),
        ("Peers", ""),
        ("connected", "peers"),
        ("Store", ""),
        ("entries", "entries"),
        ("entry bytes", "entry_bytes"),
        ("bytes on disk", "disk_bytes"),
        ("pending puts", "pending_puts"),
    ];
    assert_eq!(lines.len(), 1 + expected.len(), "{text}");
    for (line, (label, field)) in lines[1..].iter().zip(expected) {
        let number = line.trim().strip_prefix(label).expect(&text).trim();
        match field {
            "" => assert_eq!(number, "", "{text}"),
            _ => assert_eq!(number, before[field].to_string(), "{field}"),
        }
    }
}

#[test]
fn counters_start_at_zero_after_a_restart_and_the_store_totals_stay() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let daemon = store.start();
    use_the_cache(&store);
    let before = json(&store);
    daemon.terminate();
    let _daemon = store.start();
    let after = json(&store);
    for counter in [
        "hits",
        "misses",
        "puts",
        "errors",
        "evicted",
        "refused",
        "bytes_served_local",
        "bytes_served_peers",
        "lost_puts",
        "pending_puts",
    ] {
        assert_eq!(after[counter], 0, "{counter}");
    }
    for total in ["entries", "entry_bytes"] {
        assert_eq!(after[total], before[total], "{total}");
    }
    assert!(after["disk_bytes"].as_u64().unwrap() >= MIB as u64);
}

#[test]
fn stats_without_a_daemon_is_a_clear_error() {
    let sandbox = Sandbox::new();
    let out = stats(&sandbox.store("store"), &[]);
    let text = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{text}");
    let socket = sandbox.path("store/daemon.sock");
    for part in [
        socket.to_str().unwrap(),
        "start one with: slicecache daemon",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert!(!sandbox.path("store").exists());
}
