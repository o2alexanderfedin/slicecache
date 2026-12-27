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

/// The reader stops after this many bytes. A longer file is not one that the daemon wrote.
const MAX_FILE: u64 = 16 << 20;

/// The pending log as a file. One lock guards the open file, so a line is never written to a
/// file that a rewrite has replaced.
pub struct FilePendingLog {
    path: PathBuf,
    /// `None` after a rewrite that could not open the new file. Then each append fails until a
    /// later rewrite opens it.
    file: Mutex<Option<File>>,
}

impl FilePendingLog {
    /// Open `path` to append to it. A new file gets mode 0600. A symbolic link at `path` is
    /// refused, and no folder is made.
    pub fn open(path: &Path) -> std::io::Result<FilePendingLog> {
        let file = open_append(path)?;
        Ok(FilePendingLog {
            path: path.to_path_buf(),
            file: Mutex::new(Some(file)),
        })
    }

    fn file(&self) -> MutexGuard<'_, Option<File>> {
        self.file.lock().unwrap_or_else(PoisonError::into_inner)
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
    /// One `write` of the whole line, with no buffer: a SIGKILL right after the call keeps it.
    fn append(&self, key: &EntryKey, root: &Root) -> Result<()> {
        let line = line(key, root);
        let mut file = self.file();
        let Some(file) = file.as_mut() else {
            let e = std::io::Error::other("the last rewrite could not open it again");
            return Err(self.fault("append to", e));
        };
        let written = file.write_all(line.as_bytes());
        written.map_err(|e| self.fault("append to", e))
    }

    fn rewrite(&self, pending: &dyn Fn() -> Vec<(EntryKey, Root)>) -> Result<()> {
        let mut file = self.file();
        let text: String = pending()
            .iter()
            .map(|(key, root)| line(key, root))
            .collect();
        let new_path = self.new_path();
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::TRUNC;
        let made = open_with(&new_path, flags).and_then(|fd| {
            // An old file of this name may have another mode.
            rustix::fs::fchmod(&fd, Mode::from_raw_mode(0o600))?;
            File::from(fd).write_all(text.as_bytes())
        });
        made.map_err(|e| self.fault("write", e))?;
        let renamed = std::fs::rename(&new_path, &self.path);
        renamed.map_err(|e| self.fault("rename over", e))?;
        // The old handle names the replaced file, so it must not be used any more.
        *file = None;
        *file = Some(open_append(&self.path).map_err(|e| self.fault("open", e))?);
        Ok(())
    }

    /// A last line with no newline is a torn tail and is ignored. A line that does not parse
    /// is skipped.
    fn read(&self) -> Result<Vec<(EntryKey, Root)>> {
        let _file = self.file();
        let opened = open_with(&self.path, OFlags::RDONLY);
        let fd = opened.map_err(|e| self.fault("open", e))?;
        let mut bytes = Vec::new();
        let read = File::from(fd).take(MAX_FILE).read_to_end(&mut bytes);
        read.map_err(|e| self.fault("read", e))?;
        let (records, skipped) = parse(&bytes);
        if skipped > 0 {
            let path = self.path.display();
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
