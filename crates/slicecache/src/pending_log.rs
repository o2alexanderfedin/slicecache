//! The pending log in the store folder: one text line per lazy client put that waits for its
//! sync, `<namespace> <hex key> <hex root>`. It is never synced; see [`PendingLog`].

use rustix::fs::{Mode, OFlags};
use slicecache_api::{EntryKey, Error, Namespace, PendingLog, Result, Root};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A longer line is skipped. The longest good line has about 2.2 KB.
const MAX_LINE: usize = 4096;

/// The size limit of the log. An append that would make the file at the path larger is refused,
/// so the file cannot grow without end when each rewrite fails. A rewrite writes its whole
/// snapshot (at most 4 times `sync_max_pending` lines). The reader stops at the limit, with a
/// warning.
const MAX_FILE: u64 = 16 << 20;

/// The pending log as a file. A rewrite writes its snapshot to a new file and renames that
/// file over the log. A put waits for its append, and on a busy disk a create, a rename or a
/// close can take seconds, so the lock of the appends guards only writes: a rewrite makes, renames
/// and closes its files outside it. While a rewrite runs, each append writes its line to the old
/// and to the new file, so at each moment the file at the path has each line.
pub struct FilePendingLog {
    path: PathBuf,
    files: Mutex<Files>,
    /// One rewrite at a time: they use the same temporary file.
    rewrites: Mutex<()>,
    /// `std::fs::rename`. A test gives one that waits or fails.
    rename: Rename,
    /// [`MAX_FILE`]. A test gives a smaller one.
    max_file: u64,
}

/// The open files of the log.
struct Files {
    /// The file at the path.
    current: File,
    /// The size of `current`.
    len: u64,
    /// The new file of a rewrite, from its snapshot to the end of its rename.
    next: Option<File>,
    /// The size of `next`.
    next_len: u64,
}

/// Renames a file over another.
type Rename = Box<dyn Fn(&Path, &Path) -> std::io::Result<()> + Send + Sync>;

impl FilePendingLog {
    /// Open `path` to append to it. A new file gets mode 0600. A symbolic link at `path` is
    /// refused, and no folder is made.
    pub fn open(path: &Path) -> std::io::Result<FilePendingLog> {
        let rename = Box::new(|from: &Path, to: &Path| std::fs::rename(from, to));
        Self::open_limited(path, rename, MAX_FILE)
    }

    fn open_limited(path: &Path, rename: Rename, max_file: u64) -> std::io::Result<FilePendingLog> {
        let current = open_append(path)?;
        let len = current.metadata()?.len();
        Ok(FilePendingLog {
            path: path.to_path_buf(),
            files: Mutex::new(Files {
                current,
                len,
                next: None,
                next_len: 0,
            }),
            rewrites: Mutex::new(()),
            rename,
            max_file,
        })
    }

    #[cfg(test)]
    fn open_with_rename(path: &Path, rename: Rename) -> std::io::Result<FilePendingLog> {
        Self::open_limited(path, rename, MAX_FILE)
    }

    /// The bytes of the file at the path, up to the limit, and true when the file has more.
    fn read_bytes(&self) -> Result<(Vec<u8>, bool)> {
        let opened = open_with(&self.path, OFlags::RDONLY);
        let fd = opened.map_err(|e| self.fault("open", e))?;
        let mut bytes = Vec::new();
        let read = File::from(fd)
            .take(self.max_file + 1)
            .read_to_end(&mut bytes);
        read.map_err(|e| self.fault("read", e))?;
        let cut = bytes.len() as u64 > self.max_file;
        bytes.truncate(self.max_file as usize);
        Ok((bytes, cut))
    }

    fn files(&self) -> MutexGuard<'_, Files> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fault(&self, what: &str, e: std::io::Error) -> Error {
        Error::Unavailable(format!("{what} {}: {e}", self.path.display()))
    }

    /// The temporary file of a rewrite, in the same folder.
    fn new_path(&self) -> PathBuf {
        let mut name = OsString::from(self.path.as_os_str());
        name.push(".new");
        PathBuf::from(name)
    }
}

fn open_with(path: &Path, flags: OFlags) -> std::io::Result<OwnedFd> {
    let flags = flags | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    Ok(rustix::fs::open(path, flags, Mode::from_raw_mode(0o600))?)
}

fn open_append(path: &Path) -> std::io::Result<File> {
    let flags = OFlags::WRONLY | OFlags::APPEND | OFlags::CREATE;
    Ok(File::from(open_with(path, flags)?))
}

fn line(key: &EntryKey, root: &Root) -> String {
    let (ns, key, root) = (key.namespace().as_str(), key.key(), &root.0);
    format!("{ns} {} {}\n", hex::encode(key), hex::encode(root))
}

impl PendingLog for FilePendingLog {
    /// One `write` of the whole line to each open file, with no buffer: a SIGKILL right after
    /// the call keeps it.
    fn append(&self, key: &EntryKey, root: &Root) -> Result<()> {
        let line = line(key, root);
        let added = line.len() as u64;
        let mut files = self.files();
        if files.len + added > self.max_file {
            let max = self.max_file;
            let path = self.path.display();
            return Err(Error::Unavailable(format!(
                "{path} has its limit of {max} bytes, because the rewrites failed"
            )));
        }
        let Files {
            current,
            len,
            next,
            next_len,
        } = &mut *files;
        let written = current.write_all(line.as_bytes());
        written.map_err(|e| self.fault("append to", e))?;
        *len += added;
        if let Some(next) = next {
            let written = next.write_all(line.as_bytes());
            written.map_err(|e| self.fault("append to", e))?;
            *next_len += added;
        }
        Ok(())
    }

    fn rewrite(&self, pending: &dyn Fn() -> Vec<(EntryKey, Root)>) -> Result<()> {
        let _one = self.rewrites.lock().unwrap_or_else(PoisonError::into_inner);
        let new_path = self.new_path();
        let flags = OFlags::WRONLY | OFlags::APPEND | OFlags::CREATE | OFlags::TRUNC;
        let made = open_with(&new_path, flags).and_then(|fd| {
            // An old file of this name may have another mode.
            rustix::fs::fchmod(&fd, Mode::from_raw_mode(0o600))?;
            Ok(File::from(fd))
        });
        let mut new = made.map_err(|e| self.fault("write", e))?;
        {
            // The snapshot and the start of the copies are one step for the appends: a line
            // that is not in the snapshot comes after it in the new file.
            let mut files = self.files();
            let text: String = pending()
                .iter()
                .map(|(key, root)| line(key, root))
                .collect();
            let written = new.write_all(text.as_bytes());
            written.map_err(|e| self.fault("write", e))?;
            files.next = Some(new);
            files.next_len = text.len() as u64;
        }
        let renamed = (self.rename)(&new_path, &self.path);
        let mut files = self.files();
        let new = files.next.take();
        // After a failed rename the old file is still at the path, and it has each line.
        let closed = match (&renamed, new) {
            (Ok(()), Some(new)) => {
                files.len = files.next_len;
                Some(std::mem::replace(&mut files.current, new))
            }
            (_, new) => new,
        };
        drop(files);
        drop(closed); // a close outside the lock
        renamed.map_err(|e| self.fault("rename over", e))
    }

    /// A last line with no newline is a torn tail and is ignored. A line that does not parse
    /// is skipped.
    fn read(&self) -> Result<Vec<(EntryKey, Root)>> {
        let _files = self.files();
        let (bytes, cut) = self.read_bytes()?;
        let path = self.path.display();
        if cut {
            let max = self.max_file;
            tracing::warn!(
                "{path} has more than {max} bytes, and only these were read, so the count of \
                 lost puts can be wrong"
            );
        }
        let (records, skipped) = parse(&bytes);
        if skipped > 0 {
            tracing::warn!("{skipped} lines of {path} do not parse and were skipped");
        }
        Ok(records)
    }
}

/// The last record of each key, and the number of lines that do not parse.
fn parse(bytes: &[u8]) -> (Vec<(EntryKey, Root)>, usize) {
    let mut lines: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
    lines.pop(); // empty after the last newline, or a torn tail
    let mut records: Vec<(EntryKey, Root)> = Vec::new();
    let mut at: HashMap<EntryKey, usize> = HashMap::new();
    let mut skipped = 0;
    for line in lines {
        let Some((key, root)) = record(line) else {
            skipped += 1;
            continue;
        };
        match at.get(&key) {
            Some(&i) => records[i].1 = root,
            None => {
                at.insert(key.clone(), records.len());
                records.push((key, root));
            }
        }
    }
    (records, skipped)
}

/// `<namespace> <hex key> <hex root>`, with single spaces and lowercase hex.
fn record(line: &[u8]) -> Option<(EntryKey, Root)> {
    if line.len() > MAX_LINE {
        return None;
    }
    let line = std::str::from_utf8(line).ok()?;
    let mut fields = line.split(' ');
    let (ns, key, root) = (fields.next()?, fields.next()?, fields.next()?);
    if fields.next().is_some() {
        return None;
    }
    let key = EntryKey::new(Namespace::parse(ns).ok()?, lower_hex(key)?).ok()?;
    let root = lower_hex(root)?.try_into().ok()?;
    Some((key, Root(root)))
}

fn lower_hex(text: &str) -> Option<Vec<u8>> {
    let lower = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    if !text.bytes().all(lower) {
        return None;
    }
    hex::decode(text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    /// Only a guard against a hang. A test that waits this long has failed.
    const GUARD: Duration = Duration::from_secs(30);

    fn key(ns: &str, bytes: &[u8]) -> EntryKey {
        EntryKey::new(Namespace::parse(ns).unwrap(), bytes.to_vec()).unwrap()
    }

    fn open_in(folder: &tempfile::TempDir) -> (FilePendingLog, PathBuf) {
        let path = folder.path().join("pending.log");
        (FilePendingLog::open(&path).unwrap(), path)
    }

    fn records() -> Vec<(EntryKey, Root)> {
        vec![
            (key("sccache", b"a"), Root([1; 33])),
            (key("go", &[0, 0xff, b' ', b'\n']), Root([2; 33])),
            (key("test", &[7; 1024]), Root([3; 33])),
        ]
    }

    #[test]
    fn pending_log_round_trip() {
        let folder = tempfile::tempdir().unwrap();
        let (log, _) = open_in(&folder);
        for (key, root) in records() {
            log.append(&key, &root).unwrap();
        }
        assert_eq!(log.read().unwrap(), records());
    }

    #[test]
    fn pending_log_ignores_a_torn_last_line() {
        let folder = tempfile::tempdir().unwrap();
        let (log, path) = open_in(&folder);
        log.append(&records()[0].0, &records()[0].1).unwrap();
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        let torn = line(&records()[1].0, &records()[1].1);
        file.write_all(&torn.as_bytes()[..torn.len() - 1]).unwrap();
        assert_eq!(log.read().unwrap(), records()[..1]);
    }

    #[test]
    fn pending_log_skips_bad_lines_and_keeps_the_good_ones() {
        let folder = tempfile::tempdir().unwrap();
        let (log, path) = open_in(&folder);
        let good = |i: usize| line(&records()[i].0, &records()[i].1);
        let root = hex::encode([1; 33]);
        let bad = [
            format!("test 6g {root}\n"),                    // bad hex
            format!("test 6A {root}\n"),                    // upper case
            format!("Test 61 {root}\n"),                    // a namespace that does not parse
            format!("test 61 {}\n", hex::encode([1; 32])),  // a root of 32 bytes
            format!("test 61 {}\n", hex::encode([1; 34])),  // a root of 34 bytes
            "test 61\n".to_owned(),                         // 2 fields
            format!("test 61 {root} 00\n"),                 // 4 fields
            format!("test  61 {root}\n"),                   // two spaces
            format!("test  {root}\n"),                      // an empty key
            format!("test {} {root}\n", "61".repeat(1025)), // a key of 1025 bytes
            format!("test {} {root}\n", "61".repeat(3000)), // a line over 4096 bytes
            "\n".to_owned(),
            "\u{fffd} 61\n".to_owned(),
        ];
        let mut text = good(0);
        text.extend(bad.iter().cloned());
        text.push_str(&good(1));
        let mut bytes = text.into_bytes();
        bytes.extend_from_slice(b"\xff\xfe 00\n");
        bytes.extend_from_slice(good(2).as_bytes());
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(log.read().unwrap(), records());
        assert_eq!(parse(&bytes).1, bad.len() + 1);
    }

    #[test]
    fn pending_log_a_huge_line_is_skipped_without_a_panic() {
        let folder = tempfile::tempdir().unwrap();
        let (log, path) = open_in(&folder);
        let mut bytes = vec![b'a'; 1 << 20];
        bytes.push(b'\n');
        bytes.extend_from_slice(line(&records()[0].0, &records()[0].1).as_bytes());
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(log.read().unwrap(), records()[..1]);
    }

    #[test]
    fn pending_log_gives_the_last_root_of_a_key() {
        let folder = tempfile::tempdir().unwrap();
        let (log, _) = open_in(&folder);
        let key = key("test", b"k");
        log.append(&key, &Root([1; 33])).unwrap();
        log.append(&records()[0].0, &records()[0].1).unwrap();
        log.append(&key, &Root([9; 33])).unwrap();
        let expected = vec![(key, Root([9; 33])), records()[0].clone()];
        assert_eq!(log.read().unwrap(), expected);
    }

    #[test]
    fn pending_log_an_append_after_a_rewrite_goes_to_the_new_file() {
        let folder = tempfile::tempdir().unwrap();
        let (log, path) = open_in(&folder);
        for (key, root) in records() {
            log.append(&key, &root).unwrap();
        }
        log.rewrite(&|| records()[1..2].to_vec()).unwrap();
        log.append(&records()[2].0, &records()[2].1).unwrap();
        assert_eq!(log.read().unwrap(), records()[1..]);
        // An empty snapshot leaves an empty file.
        log.rewrite(&Vec::new).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        assert!(!folder.path().join("pending.log.new").exists());
    }

    #[test]
    fn pending_log_files_have_mode_0600() {
        let folder = tempfile::tempdir().unwrap();
        let (log, path) = open_in(&folder);
        let mode = || std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(), 0o600);
        // An old temporary file with another mode does not give its mode to the log.
        let new_path = folder.path().join("pending.log.new");
        std::fs::write(&new_path, "old\n").unwrap();
        std::fs::set_permissions(&new_path, PermissionsExt::from_mode(0o644)).unwrap();
        log.rewrite(&|| records()).unwrap();
        assert_eq!(mode(), 0o600);
        assert_eq!(log.read().unwrap(), records());
    }

    /// A rename that says when it starts, and then waits until the test lets it go on.
    fn held_rename() -> (Rename, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (started, starts) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        let released = Mutex::new(released);
        let rename: Rename = Box::new(move |from, to| {
            let _ = started.send(());
            let _ = released.lock().unwrap().recv();
            std::fs::rename(from, to)
        });
        (rename, starts, release)
    }

    /// The records of a file, read without the log and its lock.
    fn records_in(path: &Path) -> Vec<(EntryKey, Root)> {
        parse(&std::fs::read(path).unwrap()).0
    }

    /// The create, the rename and the close of a rewrite can take seconds while other processes
    /// flush the disk (one rename took 5 s beside 24 F_FULLFSYNC loops), and a put waits for its
    /// append. So an append must not wait for them. At each moment the file at the path has
    /// each line that an append wrote, so a kill during a rewrite loses no record.
    #[test]
    fn pending_log_an_append_does_not_wait_for_the_rename_of_a_rewrite() {
        let folder = tempfile::tempdir().unwrap();
        let (path, new_path) = (
            folder.path().join("pending.log"),
            folder.path().join("pending.log.new"),
        );
        let (rename, starts, release) = held_rename();
        let log = Arc::new(FilePendingLog::open_with_rename(&path, rename).unwrap());
        let [a, b, c]: [(EntryKey, Root); 3] = records().try_into().unwrap();
        log.append(&a.0, &a.1).unwrap();
        let rewrite = {
            let (log, a) = (log.clone(), a.clone());
            std::thread::spawn(move || log.rewrite(&|| vec![a.clone()]))
        };
        starts.recv_timeout(GUARD).unwrap();

        // The rename of the rewrite waits now.
        let (done, ends) = mpsc::channel();
        let append = {
            let (log, b) = (log.clone(), b.clone());
            std::thread::spawn(move || {
                let appended = log.append(&b.0, &b.1);
                let _ = done.send(());
                appended
            })
        };
        let ended = ends.recv_timeout(GUARD).is_ok();
        // Before the rename: the old file at the path, and the new file with the snapshot first.
        let files = ended.then(|| (records_in(&path), records_in(&new_path)));
        release.send(()).unwrap();
        rewrite.join().unwrap().unwrap();
        append.join().unwrap().unwrap();
        assert!(ended, "the append waited for the rename of the rewrite");
        let (at_path, new) = files.unwrap();
        assert_eq!(at_path, vec![a.clone(), b.clone()]);
        assert_eq!(new, vec![a.clone(), b.clone()]);

        // After the rename: the new file has the line of that append, and gets the next one.
        assert_eq!(log.read().unwrap(), vec![a.clone(), b.clone()]);
        log.append(&c.0, &c.1).unwrap();
        assert_eq!(log.read().unwrap(), vec![a, b, c]);
        assert!(!new_path.exists());
    }

    /// A rewrite whose rename fails keeps the old file: it has each line, and the next appends
    /// go to it. A later rewrite works.
    #[test]
    fn pending_log_a_failed_rename_keeps_the_old_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("pending.log");
        let fails = Arc::new(AtomicBool::new(true));
        let rename: Rename = {
            let fails = fails.clone();
            Box::new(move |from, to| {
                if fails.load(SeqCst) {
                    return Err(std::io::Error::other("no rename"));
                }
                std::fs::rename(from, to)
            })
        };
        let log = FilePendingLog::open_with_rename(&path, rename).unwrap();
        let [a, b, c]: [(EntryKey, Root); 3] = records().try_into().unwrap();
        log.append(&a.0, &a.1).unwrap();
        log.append(&b.0, &b.1).unwrap();
        assert!(log.rewrite(&|| vec![b.clone()]).is_err());
        log.append(&c.0, &c.1).unwrap();
        assert_eq!(log.read().unwrap(), vec![a, b, c.clone()]);
        fails.store(false, SeqCst);
        log.rewrite(&|| vec![c.clone()]).unwrap();
        assert_eq!(log.read().unwrap(), vec![c]);
    }

    /// When each rewrite fails, the appends stop at the limit, so the file does not grow without
    /// end. A good rewrite makes room again.
    #[test]
    fn pending_log_an_append_over_the_limit_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("pending.log");
        let fails = Arc::new(AtomicBool::new(true));
        let rename: Rename = {
            let fails = fails.clone();
            Box::new(move |from, to| {
                if fails.load(SeqCst) {
                    return Err(std::io::Error::other("no rename"));
                }
                std::fs::rename(from, to)
            })
        };
        let [a, b, c]: [(EntryKey, Root); 3] = records().try_into().unwrap();
        let max = (line(&a.0, &a.1).len() + line(&b.0, &b.1).len()) as u64;
        let log = FilePendingLog::open_limited(&path, rename, max).unwrap();
        log.append(&a.0, &a.1).unwrap();
        log.append(&b.0, &b.1).unwrap();
        assert!(log.rewrite(&Vec::new).is_err());
        assert!(matches!(log.append(&c.0, &c.1), Err(Error::Unavailable(_))));
        assert_eq!(std::fs::metadata(&path).unwrap().len(), max);
        assert_eq!(log.read().unwrap(), vec![a.clone(), b.clone()]);
        fails.store(false, SeqCst);
        log.rewrite(&|| vec![b.clone()]).unwrap();
        log.append(&a.0, &a.1).unwrap();
        assert_eq!(log.read().unwrap(), vec![b, a]);
    }

    /// The limit counts the file that was there at the open.
    #[test]
    fn pending_log_the_limit_counts_an_old_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("pending.log");
        let [a, b, _]: [(EntryKey, Root); 3] = records().try_into().unwrap();
        std::fs::write(&path, line(&a.0, &a.1)).unwrap();
        let rename: Rename = Box::new(|from, to| std::fs::rename(from, to));
        let max = line(&a.0, &a.1).len() as u64;
        let log = FilePendingLog::open_limited(&path, rename, max).unwrap();
        assert!(log.append(&b.0, &b.1).is_err());
        assert_eq!(log.read().unwrap(), vec![a]);
    }

    /// A file over the limit is read up to the limit, and the read says that it cut the file.
    #[test]
    fn pending_log_a_file_over_the_limit_is_cut() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("pending.log");
        let [a, b, _]: [(EntryKey, Root); 3] = records().try_into().unwrap();
        let first = line(&a.0, &a.1);
        std::fs::write(&path, first.clone() + &line(&b.0, &b.1)).unwrap();
        let rename: Rename = Box::new(|from, to| std::fs::rename(from, to));
        let max = first.len() as u64;
        let log = FilePendingLog::open_limited(&path, rename, max).unwrap();
        assert_eq!(log.read_bytes().unwrap(), (first.into_bytes(), true));
        assert_eq!(log.read().unwrap(), vec![a]);
        // A file at the limit is not cut.
        let size = std::fs::metadata(&path).unwrap().len();
        let at_limit = FilePendingLog::open_limited(&path, Box::new(|_, _| Ok(())), size);
        let (bytes, cut) = at_limit.unwrap().read_bytes().unwrap();
        assert_eq!((bytes.len() as u64, cut), (size, false));
    }

    #[test]
    fn pending_log_a_symbolic_link_is_refused_and_its_target_stays() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("target");
        std::fs::write(&target, "keep\n").unwrap();
        let link = folder.path().join("pending.log");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(FilePendingLog::open(&link).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep\n");
    }
}
