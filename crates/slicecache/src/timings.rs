//! The stage times of each request, one JSON line per request, in the file that
//! `SLICECACHE_TIMINGS` names. A thread of its own writes the file, so a request never waits
//! for it.

use serde::Serialize;
use slicecache_api::{Op, Outcome, StageRecord, Timings};
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::Duration;

/// The records that can wait for the writer. A record that does not fit is dropped.
pub const QUEUE: usize = 4096;

/// The version of the line format.
const VERSION: u32 = 1;

/// Writes each record as one JSON line.
pub struct JsonlTimings {
    queue: SyncSender<StageRecord>,
}

impl JsonlTimings {
    /// Open `path` to append to it (it is made with mode 0600 if it is not there), and start
    /// the writer.
    pub fn open(path: &Path) -> std::io::Result<Arc<JsonlTimings>> {
        let file = OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(path)?;
        Self::start(Box::new(file), QUEUE)
    }

    /// Start a writer to `sink` that holds at most `capacity` records that wait.
    pub(crate) fn start(
        sink: Box<dyn Write + Send>,
        capacity: usize,
    ) -> std::io::Result<Arc<JsonlTimings>> {
        let (queue, records) = sync_channel(capacity);
        std::thread::Builder::new()
            .name("slicecache-timings".into())
            .spawn(move || write_all(records, sink))?;
        Ok(Arc::new(JsonlTimings { queue }))
    }
}

impl Timings for JsonlTimings {
    fn record(&self, record: StageRecord) {
        let _ = self.queue.try_send(record); // a full queue drops the record
    }
}

/// Write the records until the last sender is gone.
fn write_all(records: Receiver<StageRecord>, sink: Box<dyn Write + Send>) {
    let mut out = BufWriter::new(sink);
    while let Ok(record) = records.recv() {
        let mut written = line(&mut out, &record);
        while let Ok(record) = records.try_recv() {
            written = written.and_then(|()| line(&mut out, &record));
        }
        if let Err(e) = written.and_then(|()| out.flush()) {
            tracing::warn!("the stage times are not written any more: {e}");
            return;
        }
    }
}

/// A line of a request. The order of the fields is the order of the format.
#[derive(Serialize)]
struct Line<'a> {
    v: u32,
    op: &'static str,
    outcome: &'static str,
    ns: &'a str,
    key: String,
    bytes: u64,
    at_us: u64,
    lookup_us: u64,
    read_us: u64,
    body_us: u64,
    peer_us: u64,
    write_us: u64,
    sync_us: u64,
    total_us: u64,
}

fn line(out: &mut impl Write, record: &StageRecord) -> std::io::Result<()> {
    let stages = &record.stages;
    let line = Line {
        v: VERSION,
        op: match record.op {
            Op::Get => "get",
            Op::Put => "put",
        },
        outcome: match record.outcome {
            Outcome::Hit => "hit",
            Outcome::Peer => "peer",
            Outcome::Miss => "miss",
            Outcome::Error => "error",
            Outcome::Stored => "stored",
            Outcome::Refused => "refused",
        },
        ns: record.key.namespace().as_str(),
        key: hex::encode(record.key.key()),
        bytes: record.bytes,
        at_us: micros(record.at),
        lookup_us: micros(stages.lookup),
        read_us: micros(stages.read),
        body_us: micros(stages.body),
        peer_us: micros(stages.peer),
        write_us: micros(stages.write),
        sync_us: micros(stages.sync),
        total_us: micros(record.total),
    };
    serde_json::to_writer(&mut *out, &line)?;
    out.write_all(b"\n")
}

/// Whole microseconds.
fn micros(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}
