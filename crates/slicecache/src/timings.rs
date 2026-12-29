//! The stage times of each request, one JSON line per request, in the file that
//! `SLICECACHE_TIMINGS` names. A thread of its own writes the file, so a request never waits
//! for it: when the queue is full, the record is dropped and counted. The drop of the writer
//! waits until the records in the queue are written and flushed.

use rustix::fs::{Mode, OFlags};
use serde::Serialize;
use slicecache_api::{Op, Outcome, StageRecord, Timings};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::Duration;

/// The records that can wait for the writer. A record that does not fit is dropped.
pub const QUEUE: usize = 4096;

/// The version of the line format.
const VERSION: u32 = 1;

/// Writes each record as one JSON line.
pub struct JsonlTimings {
    /// `None` only in [`Drop::drop`].
    queue: Option<SyncSender<StageRecord>>,
    /// The writer thread; `None` only in [`Drop::drop`].
    writer: Option<JoinHandle<()>>,
    /// The records that were dropped since the start.
    dropped: Arc<AtomicU64>,
}

impl JsonlTimings {
    /// Open `path` to append to it, and start the writer. A new file gets mode 0600. A symbolic
    /// link at `path` is refused, and no folder is made.
    pub fn open(path: &Path) -> std::io::Result<Arc<JsonlTimings>> {
        let flags = OFlags::WRONLY | OFlags::APPEND | OFlags::CREATE;
        let flags = flags | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let fd = rustix::fs::open(path, flags, Mode::from_raw_mode(0o600))?;
        Self::start(Box::new(File::from(fd)), QUEUE)
    }

    /// Start a writer to `sink` that holds at most `capacity` records that wait.
    pub(crate) fn start(
        sink: Box<dyn Write + Send>,
        capacity: usize,
    ) -> std::io::Result<Arc<JsonlTimings>> {
        let (queue, records) = sync_channel(capacity);
        let dropped = Arc::new(AtomicU64::new(0));
        let counted = dropped.clone();
        let writer = std::thread::Builder::new()
            .name("slicecache-timings".into())
            .spawn(move || write_all(records, sink, &counted))?;
        Ok(Arc::new(JsonlTimings {
            queue: Some(queue),
            writer: Some(writer),
            dropped,
        }))
    }

    /// The records that were dropped since the start, because the queue was full or the file
    /// could not be written. The file gets this count in its dropped lines; only the tests
    /// read it here.
    #[cfg(test)]
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Relaxed)
    }
}

impl Timings for JsonlTimings {
    fn record(&self, record: StageRecord) {
        let sent = self
            .queue
            .as_ref()
            .is_some_and(|queue| queue.try_send(record).is_ok());
        if !sent {
            self.dropped.fetch_add(1, Relaxed);
        }
    }
}

impl Drop for JsonlTimings {
    /// Close the queue, then wait until the writer has written the records that wait, its
    /// last dropped line and its flush. Without it, the records of the end of a run are lost
    /// when the process ends (for example at `sccache --stop-server`).
    fn drop(&mut self) {
        drop(self.queue.take()); // the writer ends when the queue is closed and empty
        if let Some(writer) = self.writer.take()
            && writer.join().is_err()
        {
            tracing::warn!("the writer of the stage times failed at its end");
        }
    }
}

/// Write the records until the last sender is gone. After each run of records, when the queue
/// is empty, write a dropped line if the count changed, then flush. A write error ends the
/// thread: the later records are dropped and counted.
fn write_all(records: Receiver<StageRecord>, sink: Box<dyn Write + Send>, dropped: &AtomicU64) {
    let mut out = BufWriter::new(sink);
    let mut reported = 0;
    let mut written = Ok(());
    while let Ok(record) = records.recv() {
        written = line(&mut out, &record);
        while written.is_ok() {
            let Ok(record) = records.try_recv() else {
                break;
            };
            written = line(&mut out, &record);
        }
        written = written.and_then(|()| report(&mut out, dropped, &mut reported));
        if let Err(e) = &written {
            tracing::warn!("the stage times are not written any more: {e}");
            return;
        }
    }
    if let Err(e) = written.and_then(|()| report(&mut out, dropped, &mut reported)) {
        tracing::warn!("the stage times are not written any more: {e}");
    }
}

/// Write a dropped line if the count is not `reported`, then flush.
fn report(out: &mut impl Write, dropped: &AtomicU64, reported: &mut u64) -> std::io::Result<()> {
    let count = dropped.load(Relaxed);
    if count != *reported {
        writeln!(out, r#"{{"v":{VERSION},"op":"dropped","count":{count}}}"#)?;
        *reported = count;
    }
    out.flush()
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

#[cfg(test)]
mod tests {
    use super::*;
    use slicecache_api::{EntryKey, Namespace, Stages};
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;
    use std::sync::mpsc::{Sender, channel};

    fn record(key: &[u8]) -> StageRecord {
        let ns = Namespace::parse("test").unwrap();
        StageRecord {
            op: Op::Get,
            outcome: Outcome::Hit,
            key: EntryKey::new(ns, key.to_vec()).unwrap(),
            bytes: 10,
            at: Duration::from_micros(7),
            stages: Stages::default(),
            total: Duration::from_micros(9),
        }
    }

    /// Wait at most 5 s until `read` gives text with `count` lines.
    fn wait_for_lines(read: impl Fn() -> String, count: usize) -> String {
        for _ in 0..100 {
            let text = read();
            if text.lines().count() >= count {
                return text;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("fewer than {count} lines: {:?}", read());
    }

    /// A sink that waits for a signal before its first write, and says when it waits.
    struct Gate {
        waits: Sender<()>,
        open: Option<Receiver<()>>,
        out: Arc<Mutex<Vec<u8>>>,
    }

    impl Write for Gate {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if let Some(open) = self.open.take() {
                self.waits.send(()).unwrap();
                open.recv().unwrap();
            }
            self.out.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn timings_a_full_queue_drops_and_counts_and_never_waits() {
        const CAPACITY: usize = 4;
        let (waits, waiting) = channel();
        let (release, open) = channel();
        let out = Arc::new(Mutex::new(Vec::new()));
        let gate = Gate {
            waits,
            open: Some(open),
            out: out.clone(),
        };
        let timings = JsonlTimings::start(Box::new(gate), CAPACITY).unwrap();
        // The writer takes this one and then waits in the sink.
        timings.record(record(b"first"));
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        for _ in 0..CAPACITY + 10 {
            timings.record(record(b"more"));
        }
        assert_eq!(timings.dropped(), 10);
        release.send(()).unwrap();

        let read = || String::from_utf8(out.lock().unwrap().clone()).unwrap();
        let text = wait_for_lines(read, 1 + CAPACITY + 1);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1 + CAPACITY + 1, "{text}");
        for line in &lines[..1 + CAPACITY] {
            let line: serde_json::Value = serde_json::from_str(line).unwrap();
            assert_eq!(line["op"], "get");
        }
        assert_eq!(lines[1 + CAPACITY], r#"{"v":1,"op":"dropped","count":10}"#);
    }

    /// A sink that is slow on each write.
    struct Slow(Arc<Mutex<Vec<u8>>>);

    impl Write for Slow {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            std::thread::sleep(Duration::from_millis(200));
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn timings_a_drop_waits_until_every_record_is_written() {
        let out = Arc::new(Mutex::new(Vec::new()));
        let timings = JsonlTimings::start(Box::new(Slow(out.clone())), QUEUE).unwrap();
        for _ in 0..5 {
            timings.record(record(b"k"));
        }
        drop(timings);
        // No wait here: the drop has joined the writer.
        let text = String::from_utf8(out.lock().unwrap().clone()).unwrap();
        assert_eq!(text.lines().count(), 5, "{text}");
        assert!(text.ends_with('\n'), "{text}");
    }

    #[test]
    fn timings_a_symbolic_link_is_refused_and_its_target_stays() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("target");
        std::fs::write(&target, "keep\n").unwrap();
        let link = folder.path().join("timings.jsonl");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(JsonlTimings::open(&link).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep\n");
    }

    #[test]
    fn timings_a_new_file_has_mode_0600() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("timings.jsonl");
        let _timings = JsonlTimings::open(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn timings_an_old_file_is_appended_to() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("timings.jsonl");
        std::fs::write(&path, "old\n").unwrap();
        let timings = JsonlTimings::open(&path).unwrap();
        timings.record(record(b"k"));
        let text = wait_for_lines(|| std::fs::read_to_string(&path).unwrap(), 2);
        assert!(text.starts_with("old\n{\"v\":1,"), "{text}");
    }

    #[test]
    fn timings_no_folder_is_made() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("absent/timings.jsonl");
        assert!(JsonlTimings::open(&path).is_err());
        assert!(!folder.path().join("absent").exists());
    }

    #[test]
    fn timings_a_line_has_the_hex_key_and_whole_microseconds() {
        let mut rec = record(&[0x00, 0xff]);
        rec.at = Duration::from_micros(1500) + Duration::from_nanos(999);
        rec.stages.read = Duration::from_micros(1500);
        rec.total = Duration::from_nanos(1_500_400);
        let mut out = Vec::new();
        line(&mut out, &rec).unwrap();
        let expected = concat!(
            r#"{"v":1,"op":"get","outcome":"hit","ns":"test","key":"00ff","bytes":10,"#,
            r#""at_us":1500,"lookup_us":0,"read_us":1500,"body_us":0,"peer_us":0,"#,
            r#""write_us":0,"sync_us":0,"total_us":1500}"#,
            "\n"
        );
        assert_eq!(String::from_utf8(out).unwrap(), expected);
    }
}
