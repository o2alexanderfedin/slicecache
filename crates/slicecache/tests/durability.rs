//! Lazy durability on the real daemon: a put is acknowledged before its sync.

mod common;

use common::{Client, Sandbox, xorshift};
use serde_json::Value;
use std::sync::mpsc;
use std::time::Duration;

/// What `stats --json` prints.
fn json(client: &Client) -> Value {
    let out = client.command(&["stats", "--json"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn a_lazy_put_is_a_hit_before_its_sync_and_survives_sigterm() {
    let sandbox = Sandbox::new();
    let store = sandbox.store("store");
    // No batch starts by itself during the test: only the stop syncs.
    let lazy = store
        .clone()
        .env("SLICECACHE_DURABILITY", "lazy")
        .env("SLICECACHE_SYNC_INTERVAL_MS", "3600000")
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
    std::thread::spawn(move || stopped.send(daemon.terminate()));
    let status = stop.recv_timeout(Duration::from_secs(20));
    let status = status.expect("the stop must not wait for the sync interval");
    assert_eq!(status.code(), Some(0));

    let daemon = store.start();
    for (key, bytes) in &entries {
        assert!(daemon.get(key).as_ref() == Some(bytes), "{key}");
    }
    assert_eq!(json(&store)["entries"], 3);
}
