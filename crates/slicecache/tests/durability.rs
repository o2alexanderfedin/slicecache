//! Lazy durability on the real daemon: a put is acknowledged before its sync.

mod common;

use common::{Client, Daemon, Sandbox, xorshift};
use serde_json::Value;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// What `stats --json` prints.
fn json(client: &Client) -> Value {
    let out = client.command(&["stats", "--json"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A number of `stats --json`.
fn counter(client: &Client, name: &str) -> u64 {
    let value = json(client)[name].as_u64();
    value.unwrap_or_else(|| panic!("stats has no number {name}"))
}

/// The client of a lazy daemon on the same store.
fn lazy(store: &Client, interval_ms: &str, max_pending: &str) -> Client {
    store
        .clone()
        .env("SLICECACHE_DURABILITY", "lazy")
        .env("SLICECACHE_SYNC_INTERVAL_MS", interval_ms)
        .env("SLICECACHE_SYNC_MAX_PENDING", max_pending)
}

/// The key and the bytes of a put.
fn entry(seed: u64) -> (String, Vec<u8>) {
    (format!("key {seed}"), xorshift(seed, 100_000))
}

/// Get each key: its exact bytes or a miss. Other or partial bytes fail the test.
/// Returns the number of hits and the number of misses.
fn hits_and_misses(daemon: &Daemon, seeds: &[u64]) -> (u64, u64) {
    let (mut hits, mut misses) = (0, 0);
    for &seed in seeds {
        let (key, bytes) = entry(seed);
        match daemon.get(&key) {
            Some(got) => {
                assert!(got == bytes, "{key}: other bytes ({} bytes)", got.len());
                hits += 1;
            }
            None => misses += 1,
        }
    }
    (hits, misses)
}

#[test]
fn a_lazy_put_is_a_hit_before_its_sync_and_survives_sigterm() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    // No batch starts by itself during the test: only the stop syncs.
    let interval = Duration::from_secs(3600);
    let lazy = store
        .clone()
        .env("SLICECACHE_DURABILITY", "lazy")
        .env(
            "SLICECACHE_SYNC_INTERVAL_MS",
            interval.as_millis().to_string(),
        )
        .env("SLICECACHE_SYNC_MAX_PENDING", "100000");
    let daemon = lazy.start();
    let entries = [
        ("one byte", xorshift(1, 1)),
        ("40 KiB", xorshift(2, 40 << 10)),
        ("3 MiB and one byte", xorshift(3, (3 << 20) + 1)),
    ];
    for (key, bytes) in &entries {
        daemon.put(key, bytes);
    }
    for (key, bytes) in &entries {
        assert!(daemon.get(key).as_ref() == Some(bytes), "{key}");
    }
    // The index has none of them yet, so the hits came from the pending puts.
    assert_eq!(json(&lazy)["entries"], 0);

    let (stopped, stop) = mpsc::channel();
    let start = Instant::now();
    std::thread::spawn(move || stopped.send(daemon.terminate()));
    // The stop syncs the store, and that is work on the disk: beside other processes that
    // flush the disk, one rename of a SliceFS pack took 8 s
    // (.planning/debug/timings-and-put-stall-under-load.md). So the limit is not a time for
    // the stop: it only tells a stop that waits for the interval from one that does not.
    let status = stop.recv_timeout(interval / 10);
    let status = status.expect("the stop must not wait for the sync interval");
    eprintln!("the stop took {:?}", start.elapsed());
    assert_eq!(status.code(), Some(0));

    let daemon = store.start();
    for (key, bytes) in &entries {
        assert!(daemon.get(key).as_ref() == Some(bytes), "{key}");
    }
    assert_eq!(json(&store)["entries"], 3);
}

#[test]
fn sigkill_loses_whole_puts_and_counts_them() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    // No batch starts by itself during the test.
    let lazy = lazy(&store, "3600000", "100000");
    let daemon = lazy.start();
    let seeds: Vec<u64> = (0..12).collect();
    for &seed in &seeds {
        let (key, bytes) = entry(seed);
        daemon.put(&key, &bytes);
    }
    // 1.2 MB is far below the size of a full pack (8 MiB and 32 MiB), so nothing is on the
    // disk: all 12 puts wait for their sync.
    assert_eq!(counter(&lazy, "pending_puts"), 12);
    assert_eq!(counter(&lazy, "entries"), 0);
    daemon.kill9();

    let daemon = store.start();
    let (hits, misses) = hits_and_misses(&daemon, &seeds);
    let lost = counter(&store, "lost_puts");
    eprintln!("after the SIGKILL: {hits} hits, {misses} misses, lost_puts {lost}");
    assert!(
        (misses..=12).contains(&lost),
        "{misses} misses, lost_puts {lost}"
    );

    // The first start cleared the log, so the next one counts nothing.
    assert_eq!(daemon.terminate().code(), Some(0));
    let _daemon = store.start();
    assert_eq!(counter(&store, "lost_puts"), 0);
}

#[test]
fn sigkill_during_puts_never_serves_wrong_bytes() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let lazy = lazy(&store, "200", "64");
    let daemon = lazy.start();

    let (ack, acks) = mpsc::channel();
    let acknowledged: Vec<u64> = std::thread::scope(|threads| {
        for t in 0..6 {
            let (ack, lazy) = (ack.clone(), &lazy);
            // Put until the daemon is gone.
            threads.spawn(move || {
                for seed in (t..).step_by(6) {
                    let (key, bytes) = entry(seed);
                    if lazy.try_put(&key, &bytes).is_err() {
                        break;
                    }
                    ack.send(seed).unwrap();
                }
            });
        }
        drop(ack);
        let mut seeds: Vec<u64> = acks.iter().take(12).collect();
        // At least one batch is durable before the kill.
        let start = Instant::now();
        while counter(&lazy, "entries") == 0 {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "no batch in 60 s"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        daemon.kill9();
        seeds.extend(acks); // the puts that ended between the poll and the kill
        seeds
    });

    let daemon = store.start();
    let (hits, misses) = hits_and_misses(&daemon, &acknowledged);
    let lost = counter(&store, "lost_puts");
    let most = acknowledged.len() as u64 + 6; // one put in flight per thread
    eprintln!(
        "after the SIGKILL: {} acknowledged, {hits} hits, {misses} misses, lost_puts {lost}",
        acknowledged.len()
    );
    assert!(hits >= 1, "the batch before the kill is durable");
    assert!(
        (misses..=most).contains(&lost),
        "{misses} misses, lost_puts {lost}"
    );
}

#[test]
fn sigkill_after_an_overwrite_gives_an_acknowledged_value_or_a_miss() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    let lazy = lazy(&store, "3600000", "100000");
    let (a, b) = (xorshift(41, 100_000), xorshift(42, 100_000));
    let daemon = lazy.start();
    daemon.put("key", &a);
    // The stop commits A.
    assert_eq!(daemon.terminate().code(), Some(0));

    let daemon = lazy.start();
    assert_eq!(counter(&lazy, "entries"), 1);
    daemon.put("key", &b);
    assert!(
        daemon.get("key") == Some(b.clone()),
        "the pending put of B wins"
    );
    assert_eq!(counter(&lazy, "pending_puts"), 1);
    daemon.kill9();

    let daemon = store.start();
    let got = daemon.get("key");
    let lost = counter(&store, "lost_puts");
    let case = match got {
        Some(got) if got == a => "A",
        Some(got) if got == b => "B",
        None => "a miss",
        Some(got) => panic!("other bytes: {} bytes, neither A nor B", got.len()),
    };
    eprintln!("after the SIGKILL the key gives {case}; lost_puts {lost}");
    // B is in the pending log. Only an index entry with the root of B makes it not lost.
    let want = if case == "B" { 0 } else { 1 };
    assert_eq!(lost, want, "the key gives {case}");
}

#[test]
fn with_no_setting_the_mode_is_lazy() {
    let sandbox = Sandbox::new();
    // The harness pins immediate; this test removes the pin, so the daemon uses its default.
    // The long interval makes sure that no batch starts by itself during the test.
    let client = sandbox
        .store("store")
        .without_env("SLICECACHE_DURABILITY")
        .env("SLICECACHE_SYNC_INTERVAL_MS", "3600000")
        .env("SLICECACHE_SYNC_MAX_PENDING", "100000");
    let daemon = client.start();
    let (key, bytes) = entry(7);
    daemon.put(&key, &bytes);
    // Lazy on each OS: the put waits for its sync and has no index entry yet.
    assert_eq!(counter(&client, "pending_puts"), 1);
    assert_eq!(counter(&client, "entries"), 0);
    assert!(daemon.get(&key) == Some(bytes), "the put is a hit");
}
