//! `slicecache share-target`: equal disk blocks of cargo build folders use the disk one time.
//!
//! Each file becomes a clone of an earlier file, and only the blocks that differ are written.
//! The files stay separate files, so a build that changes one does not change the other.

use anyhow::{Context, Result, anyhow, bail};
use rustix::fs::{fgetxattr, flistxattr, fsetxattr, fsync, statvfs};
use rustix::process::getuid;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{File, FileTimes, Metadata, Permissions, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::fs::{FileExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};
use std::time::SystemTime;

/// The block size of APFS, and the usual one of Btrfs and XFS.
const BLOCK: usize = 4096;
/// Bytes that are compared in one go.
const WINDOW: usize = 256 * BLOCK;
/// Fewer equal blocks are not worth a new file.
const MIN_BLOCKS: usize = 4;
/// The files that one block remembers. Some blocks, such as zeros, are in most files.
const REMEMBERED: usize = 4;

/// Cargo makes it in each profile folder, such as `target/debug`, and locks it in each build.
const CARGO_LOCK: &str = ".cargo-lock";
const TEMP: &str = ".slicecache-share-temp";
/// Files with this attribute were shared before. A build makes new files without it.
const MARK: &str = "user.slicecache.shared";

/// Share the blocks of `folders`, or of the `target` folders of all worktrees of the git
/// repository here. Returns the report.
pub fn run(folders: Vec<PathBuf>) -> Result<String> {
    let named = !folders.is_empty();
    let folders = if named { folders } else { worktree_targets()? };
    let mut profiles = Vec::new();
    for folder in &folders {
        let path = folder.canonicalize();
        let path = path.with_context(|| folder.display().to_string())?;
        let before = profiles.len();
        find_profiles(&path, &mut profiles)?;
        if named && profiles.len() == before {
            bail!("{} has no cargo build in it", folder.display());
        }
    }
    if profiles.is_empty() {
        bail!("no worktree of this repository has a cargo build");
    }
    let mut seen = HashSet::new();
    profiles.retain(|path| seen.insert(path.clone()));

    // They are held to the end, so a build that starts now waits.
    let _locks = lock(&profiles)?;
    // A list of the outer folders has the inner ones too, and each file must be there once.
    let all = profiles.clone();
    profiles.retain(|p| !all.iter().any(|q| p != q && p.starts_with(q)));
    let _dates = FolderDates::read(&profiles)?;
    check_clones(&profiles)?;

    let free = free_bytes(&profiles)?;
    let mut files = list(&profiles)?;
    // A file can use only files before it, and those do not change any more.
    files.sort_by_key(|f| (!f.marked, f.profile, f.meta.mtime(), f.meta.mtime_nsec()));
    let total: u64 = files.iter().map(|f| f.meta.len()).sum();
    let sources = find_sources(&files);

    let (shared, changed) = share_all(&files, &sources)?;
    rustix::fs::sync(); // before it, the old blocks are not free yet
    let gained = free_bytes(&profiles)? as i128 - free as i128;
    Ok(format!(
        "shared {} of {} MiB in {changed} files of {} build folders\n\
         free disk space changed by {} MiB (other programs change it too)\n",
        shared >> 20,
        total >> 20,
        profiles.len(),
        gained / (1 << 20),
    ))
}

fn worktree_targets() -> Result<Vec<PathBuf>> {
    let out = Command::new("git")
        .args(["worktree", "list", "--porcelain", "-z"])
        .output()
        .context("run git")?;
    if !out.status.success() {
        bail!(
            "git cannot list the worktrees; give the target folders as arguments: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    use std::os::unix::ffi::OsStrExt;
    let targets: Vec<_> = out
        .stdout
        .split(|byte| *byte == 0)
        .filter_map(|line| line.strip_prefix(b"worktree "))
        .map(|path| Path::new(std::ffi::OsStr::from_bytes(path)).join("target"))
        .filter(|target| target.is_dir())
        .collect();
    if targets.is_empty() {
        bail!("no worktree of this repository has a target folder");
    }
    Ok(targets)
}

/// The folders below `path` that cargo locks. One can be inside another one.
fn find_profiles(path: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    if path.join(CARGO_LOCK).is_file() {
        found.push(path.to_path_buf());
    }
    let entries = path.read_dir();
    for entry in entries.with_context(|| path.display().to_string())? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            find_profiles(&entry.path(), found)?;
        }
    }
    Ok(())
}

/// Take all locks that a build can hold.
fn lock(profiles: &[PathBuf]) -> Result<Vec<File>> {
    let mut locks = Vec::new();
    for profile in profiles {
        for name in [CARGO_LOCK, ".cargo-build-lock", ".cargo-artifact-lock"] {
            let path = profile.join(name);
            if !path.exists() {
                continue; // an older cargo has only the first one
            }
            let file = File::open(&path).with_context(|| path.display().to_string())?;
            match file.try_lock() {
                Ok(()) => locks.push(file),
                Err(TryLockError::WouldBlock) => {
                    bail!("a build uses {}; nothing was changed", profile.display())
                }
                Err(TryLockError::Error(e)) => {
                    return Err(e).with_context(|| format!("lock {}", path.display()));
                }
            }
        }
    }
    Ok(locks)
}

/// The dates of all folders. Drop puts them back, because cargo compiles a crate again when its
/// build script watches a folder and the date of the folder changed.
struct FolderDates(Vec<(PathBuf, SystemTime)>);

impl FolderDates {
    fn read(folders: &[PathBuf]) -> Result<FolderDates> {
        let mut dates = Vec::new();
        let mut open = folders.to_vec();
        while let Some(folder) = open.pop() {
            let name = || folder.display().to_string();
            for entry in folder.read_dir().with_context(name)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    open.push(entry.path());
                }
            }
            let date = folder.metadata().with_context(name)?.modified()?;
            dates.push((folder, date));
        }
        Ok(FolderDates(dates))
    }
}

impl Drop for FolderDates {
    fn drop(&mut self) {
        for (folder, date) in &self.0 {
            // With a wrong date cargo only compiles more.
            let _ = File::open(folder).and_then(|f| f.set_modified(*date));
        }
    }
}

/// Clone a small file from the first folder to each folder.
fn check_clones(profiles: &[PathBuf]) -> Result<()> {
    let source = profiles[0].join(CARGO_LOCK);
    for profile in profiles {
        let temp = profile.join(TEMP);
        remove(&temp)?;
        let cloned = clone(&File::open(&source)?, &temp);
        remove(&temp)?;
        cloned.map_err(|e| {
            anyhow!(
                "the file system cannot share blocks between {} and {} ({e}); nothing was \
                 changed. It works on APFS, and on Btrfs and XFS, inside one volume",
                profiles[0].display(),
                profile.display()
            )
        })?;
    }
    Ok(())
}

/// Make the new file `to`, which shares all blocks of `from`.
fn clone(from: &File, to: &Path) -> std::io::Result<()> {
    #[cfg(target_vendor = "apple")]
    rustix::fs::fclonefileat(from, rustix::fs::CWD, to, rustix::fs::CloneFlags::empty())?;
    #[cfg(target_os = "linux")]
    rustix::fs::ioctl_ficlone(File::create_new(to)?, from)?;
    Ok(())
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

fn free_bytes(profiles: &[PathBuf]) -> Result<u64> {
    let fs = statvfs(&profiles[0])?;
    Ok(fs.f_bavail * fs.f_frsize)
}

/// One file, which can have more than one name.
struct Shareable {
    names: Vec<PathBuf>,
    meta: Metadata,
    profile: usize,
    marked: bool,
}

fn list(profiles: &[PathBuf]) -> Result<Vec<Shareable>> {
    let mut files = BTreeMap::new();
    for (i, profile) in profiles.iter().enumerate() {
        list_folder(profile, i, &mut files)?;
    }
    let user = getuid().as_raw();
    // A name that is not in these folders would keep the old blocks.
    let complete = |f: &Shareable| f.names.len() as u64 == f.meta.nlink() && f.meta.uid() == user;
    let usable = |f: &Shareable| complete(f) && !is_locked(&f.meta);
    let mut files: Vec<_> = files.into_values().filter(usable).collect();
    for file in &mut files {
        file.marked = is_marked(file);
    }
    Ok(files)
}

/// A clone has the flags of its source. With `uchg` or `uappnd` nobody can change or remove it.
#[cfg(target_vendor = "apple")]
fn is_locked(meta: &Metadata) -> bool {
    std::os::macos::fs::MetadataExt::st_flags(meta) & 0x6 != 0
}

#[cfg(not(target_vendor = "apple"))]
fn is_locked(_: &Metadata) -> bool {
    false
}

fn list_folder(
    folder: &Path,
    profile: usize,
    files: &mut BTreeMap<(u64, u64), Shareable>,
) -> Result<()> {
    for entry in folder
        .read_dir()
        .with_context(|| folder.display().to_string())?
    {
        let entry = entry?;
        let (path, kind) = (entry.path(), entry.file_type()?);
        if kind.is_dir() {
            list_folder(&path, profile, files)?;
        } else if entry
            .file_name()
            .as_encoded_bytes()
            .starts_with(TEMP.as_bytes())
        {
            remove(&path)?; // of a run that was interrupted
        } else if kind.is_file() {
            let meta = entry.metadata()?;
            if meta.len() >= (MIN_BLOCKS * BLOCK) as u64 {
                let file = files.entry((meta.dev(), meta.ino())).or_insert(Shareable {
                    names: Vec::new(),
                    meta,
                    profile,
                    marked: false,
                });
                file.names.push(path);
            }
        }
    }
    Ok(())
}

/// A copy of a file has another inode than its mark, and a file that was written again in place
/// has another size or date.
fn mark(meta: &Metadata) -> String {
    let (ino, len) = (meta.ino(), meta.len());
    format!("{ino} {len} {}.{}", meta.mtime(), meta.mtime_nsec())
}

fn is_marked(file: &Shareable) -> bool {
    let mut value = [0; 96];
    File::open(&file.names[0])
        .ok()
        .and_then(|f| fgetxattr(f, MARK, &mut value[..]).ok())
        .is_some_and(|len| value[..len] == *mark(&file.meta).as_bytes())
}

/// Without a mark the next run only does the work again, so a failure is no error.
fn set_mark(file: &File) {
    if let Ok(meta) = file.metadata() {
        let flags = rustix::fs::XattrFlags::empty();
        let _ = fsetxattr(file, MARK, mark(&meta).as_bytes(), flags);
    }
}

/// The other extended attributes. On Linux they include ACLs and capabilities.
fn attributes(file: &File) -> std::io::Result<BTreeMap<Vec<u8>, Vec<u8>>> {
    let mut buffer = vec![0; 64 * 1024]; // the limit of Linux for the names and for a value
    let len = flistxattr(file, &mut buffer[..])?;
    let names = buffer[..len].to_vec();
    let mut found = BTreeMap::new();
    for name in names.split(|byte| *byte == 0) {
        if !name.is_empty() && name != MARK.as_bytes() {
            // A value that is too long is an error.
            let len = fgetxattr(file, name, &mut buffer[..])?;
            found.insert(name.to_vec(), buffer[..len].to_vec());
        }
    }
    Ok(found)
}

/// For each file the earlier file with the most equal blocks at equal places, if it has
/// enough of them. This compares hashes only; [`share`] compares the bytes.
fn find_sources(files: &[Shareable]) -> Vec<Option<usize>> {
    let hashes = hash_all(files);
    let mut seen: HashMap<u64, [u32; REMEMBERED]> = HashMap::new();
    let mut sources = Vec::with_capacity(files.len());
    for (i, hashes) in hashes.iter().enumerate() {
        let mut equal: HashMap<u32, usize> = HashMap::new();
        if !files[i].marked {
            for hash in hashes {
                for file in seen.get(hash).into_iter().flatten() {
                    if *file != u32::MAX {
                        *equal.entry(*file).or_default() += 1;
                    }
                }
            }
        }
        // With equal counts the first file wins, so that all copies use one source.
        let best = equal
            .into_iter()
            .max_by_key(|(file, n)| (*n, std::cmp::Reverse(*file)));
        let enough = MIN_BLOCKS.max(hashes.len() / 4);
        sources.push(best.filter(|(_, n)| *n >= enough).map(|(f, _)| f as usize));
        for hash in hashes {
            let files = seen.entry(*hash).or_insert([u32::MAX; REMEMBERED]);
            files.rotate_right(1);
            files[0] = i as u32;
        }
    }
    sources
}

/// The hash of each block and its place. A file that cannot be read has none.
fn hash_all(files: &[Shareable]) -> Vec<Vec<u64>> {
    on_all_cores(files.len(), |i| {
        hash_file(&files[i].names[0]).unwrap_or_default()
    })
}

fn hash_file(path: &Path) -> std::io::Result<Vec<u64>> {
    let file = File::open(path)?;
    let mut window = vec![0; WINDOW];
    let mut hashes = Vec::new();
    loop {
        let offset = hashes.len() * BLOCK;
        let len = read_window(&file, &mut window, offset as u64)?;
        for block in window[..len].chunks(BLOCK) {
            let mut hasher = DefaultHasher::new();
            (hashes.len(), block).hash(&mut hasher);
            hashes.push(hasher.finish());
        }
        if len < WINDOW {
            return Ok(hashes);
        }
    }
}

/// Fill `window` from `offset`. It is shorter only at the end of the file.
fn read_window(file: &File, window: &mut [u8], offset: u64) -> std::io::Result<usize> {
    let mut len = 0;
    while len < window.len() {
        match file.read_at(&mut window[len..], offset + len as u64)? {
            0 => break,
            n => len += n,
        }
    }
    Ok(len)
}

/// Share each file that has a source, on all cores. Returns the shared bytes and the number of
/// files. After an error no more files start.
fn share_all(files: &[Shareable], sources: &[Option<usize>]) -> Result<(u64, usize)> {
    struct Progress {
        done: Vec<bool>,
        failed: bool,
    }
    let progress = Mutex::new(Progress {
        done: vec![false; files.len()],
        failed: false,
    });
    let one_done = Condvar::new();
    let share_one = |i: usize| {
        let Some(source) = sources[i] else {
            return Ok(0);
        };
        // The source is an earlier file, so another thread has it already and this ends.
        let wait = |p: &mut Progress| !p.done[source] && !p.failed;
        let guard = one_done.wait_while(progress.lock().unwrap(), wait).unwrap();
        if guard.failed {
            return Ok(0);
        }
        drop(guard);
        let path = &files[i].names[0];
        share(&files[i], &files[source]).with_context(|| {
            let path = path.display();
            format!("share {path} (all files are complete, and a new run goes on)")
        })
    };
    let results = on_all_cores(files.len(), |i| {
        let shared = share_one(i);
        let mut progress = progress.lock().unwrap();
        progress.done[i] = true;
        progress.failed |= shared.is_err();
        one_done.notify_all();
        shared
    });
    let (mut bytes, mut changed) = (0, 0);
    for shared in results {
        let shared = shared?;
        bytes += shared;
        changed += usize::from(shared > 0);
    }
    Ok((bytes, changed))
}

/// Call `work` with each number below `count`, in order, and collect the results.
fn on_all_cores<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let worker = || {
        let numbers = std::iter::repeat_with(|| next.fetch_add(1, Relaxed));
        let mine = numbers.take_while(|i| *i < count);
        mine.map(|i| (i, work(i))).collect::<Vec<_>>()
    };
    let mut results: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        let join = |w: std::thread::ScopedJoinHandle<'_, _>| w.join().expect("no panic");
        workers.into_iter().flat_map(join).collect()
    });
    results.sort_by_key(|(i, _)| *i);
    results.into_iter().map(|(_, result)| result).collect()
}

/// Replace `file` with a clone of `source` that has the bytes of `file`. Returns the bytes
/// that are shared now, or 0 when the file is left as it is.
fn share(file: &Shareable, source: &Shareable) -> Result<u64> {
    // Two threads can work in one folder, so the name has the inode of the file.
    let temp = file.names[0].with_file_name(format!("{TEMP}-{}", file.meta.ino()));
    let shared = replace(file, source, &temp);
    if !matches!(shared, Ok(n) if n > 0) {
        remove(&temp)?;
    }
    use std::io::ErrorKind::{NotFound, PermissionDenied};
    match shared {
        // A folder that is read-only, or a file that is gone: the other files can go on.
        Err(e) if matches!(e.kind(), NotFound | PermissionDenied) => Ok(0),
        shared => Ok(shared?),
    }
}

fn replace(file: &Shareable, source: &Shareable, temp: &Path) -> std::io::Result<u64> {
    let path = &file.names[0];
    let meta = &file.meta;
    let old = File::open(path)?;
    let from = File::open(&source.names[0])?;
    clone(&from, temp)?;
    // The clone has the mode of the source, which can be read-only.
    std::fs::set_permissions(temp, Permissions::from_mode(0o600))?;
    let new = File::options().read(true).write(true).open(temp)?;

    // These cannot be copied in a safe way, so a file that has its own is left alone, and so is
    // one whose attributes cannot be read.
    let same = matches!((attributes(&new), attributes(&old)), (Ok(a), Ok(b)) if a == b);
    if !same || new.metadata()?.gid() != meta.gid() {
        return Ok(0);
    }
    let shared = write_difference(&old, &new, meta.len())?;
    if shared == 0 || !equal(&old, &new)? {
        return Ok(0);
    }
    new.set_times(
        FileTimes::new()
            .set_accessed(meta.accessed()?)
            .set_modified(meta.modified()?),
    )?;
    set_mark(&new);
    new.set_permissions(Permissions::from_mode(meta.mode() & 0o7777))?;
    fsync(&new)?;

    // All links are made before the first rename, so that an error does not split the file.
    let temp_of = |i: usize| match i {
        0 => temp.to_path_buf(),
        _ => file.names[i].with_file_name(format!("{TEMP}-{}-{i}", meta.ino())),
    };
    let names = 1..file.names.len();
    let undo = || {
        for i in names.clone() {
            let _ = std::fs::remove_file(temp_of(i)); // it may not exist
        }
    };
    for i in names.clone() {
        std::fs::hard_link(temp, temp_of(i)).inspect_err(|_| undo())?;
    }

    // A program, such as a test, may have changed the file after it was read.
    let now = std::fs::symlink_metadata(path)?;
    let id = |m: &Metadata| {
        (
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    };
    if id(&now) != id(meta) {
        undo();
        return Ok(0);
    }
    for (i, name) in file.names.iter().enumerate() {
        std::fs::rename(temp_of(i), name)?;
    }
    set_mark(&from);
    Ok(shared)
}

/// Make the bytes of `new` those of `old`, and write only blocks that differ. Returns the
/// bytes that were equal before.
fn write_difference(old: &File, new: &File, len: u64) -> std::io::Result<u64> {
    let (mut want, mut have) = (vec![0; WINDOW], vec![0; WINDOW]);
    let (mut offset, mut shared) = (0, 0);
    loop {
        let n = read_window(old, &mut want, offset)?;
        let m = read_window(new, &mut have, offset)?;
        for (i, block) in want[..n].chunks(BLOCK).enumerate() {
            let start = i * BLOCK;
            let end = start + block.len();
            if end <= m && have[start..end] == *block {
                shared += block.len() as u64;
            } else {
                new.write_all_at(block, offset + start as u64)?;
            }
        }
        offset += n as u64;
        if n < WINDOW {
            break;
        }
    }
    new.set_len(len)?;
    Ok(shared)
}

fn equal(a: &File, b: &File) -> std::io::Result<bool> {
    let (mut x, mut y) = (vec![0; WINDOW], vec![0; WINDOW]);
    let mut offset = 0;
    loop {
        let n = read_window(a, &mut x, offset)?;
        let m = read_window(b, &mut y, offset)?;
        if x[..n] != y[..m] {
            return Ok(false);
        }
        if n < WINDOW {
            return Ok(true);
        }
        offset += n as u64;
    }
}
