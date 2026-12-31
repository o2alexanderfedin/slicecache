use serde::{Deserialize, Serialize};
use slicecache_api::{Error, Result};
use std::fs::{DirBuilder, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The format of the folder that this build reads and writes.
const FORMAT: u32 = 1;

/// The zstd level of a new store: the default of SliceFS, which the measurements used.
const ZSTD_LEVEL: i32 = 1;

const LOCK: &str = "daemon.lock";
const HEADER: &str = "store.json";
const NEW_HEADER: &str = "store.json.tmp";

/// What `store.json` says about the store. It is written one time, with the new folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub format: u32,
    /// The SliceFS name of the hash of the chunks.
    pub hash: String,
    pub zstd_level: i32,
}

/// The folder of one cache: `store.json` (the [`Header`]), `daemon.lock`, `chunks/` (the
/// SliceFS store), `index.redb` and, by default, the socket.
///
/// A folder that is not a store of this format is refused before anything is written to it,
/// because a wrong path can name any folder of the user.
///
/// SliceFS lets two processes open one store, so the lock of this folder is the only thing
/// that keeps a second daemon out. Drop gives the lock back, and so does the kernel when the
/// process dies.
pub struct StoreFolder {
    path: PathBuf,
    header: Header,
    _lock: File,
}

impl StoreFolder {
    /// Open and lock the folder, and make it when it is absent.
    pub fn open(path: &Path) -> Result<StoreFolder> {
        private_dir(path)?;
        // The list comes first: when another daemon makes the store at this moment and the
        // list has more of its files, its header is there too.
        let foreign = foreign_name(path)?;
        if let (None, Some(name)) = (read_header(path)?, foreign) {
            let why = format!("has no {HEADER}, but it has {name:?}");
            return Err(refused(path, &why));
        }
        let lock = lock(path)?;
        let header = match read_header(path)? {
            Some(header) => header,
            None => new_header(path)?,
        };
        let folder = StoreFolder {
            path: path.to_path_buf(),
            header,
            _lock: lock,
        };
        // Only now, because a folder with `chunks/` and no header is foreign.
        private_dir(&folder.chunks_dir())?;
        Ok(folder)
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn chunks_dir(&self) -> PathBuf {
        self.path.join("chunks")
    }

    pub fn index_path(&self) -> PathBuf {
        self.path.join("index.redb")
    }

    /// The lazy puts that wait for their sync, for the count of lost puts after a crash.
    pub fn pending_log_path(&self) -> PathBuf {
        self.path.join("pending.log")
    }

    /// The private key that gives this machine its name in the network.
    pub fn peer_key_path(&self) -> PathBuf {
        self.path.join("peer.key")
    }

    /// True when a process has the store folder `path`: it holds the lock until it ends. False
    /// also when the lock file cannot be read.
    pub fn in_use(path: &Path) -> bool {
        let Ok(file) = File::open(path.join(LOCK)) else {
            return false;
        };
        match file.try_lock() {
            // Give it back at once: a process that another thread starts now could keep a
            // copy of the open file, and with it the lock, until its exec.
            Ok(()) => {
                let _ = file.unlock();
                false
            }
            Err(TryLockError::WouldBlock) => true,
            Err(TryLockError::Error(_)) => false,
        }
    }

    /// The socket of the daemon on the store folder `path`. A client calls it too, so it
    /// needs no open folder.
    pub fn default_socket(path: &Path) -> PathBuf {
        path.join("daemon.sock")
    }
}

/// The name of something in the folder that a new store does not have. A daemon that stopped
/// before it wrote the header can leave the other names.
fn foreign_name(folder: &Path) -> Result<Option<String>> {
    let fault = |e| Error::Unavailable(format!("list the folder {}: {e}", folder.display()));
    for entry in std::fs::read_dir(folder).map_err(fault)? {
        let name = entry.map_err(fault)?.file_name();
        if name != LOCK && name != NEW_HEADER {
            return Ok(Some(name.to_string_lossy().into_owned()));
        }
    }
    Ok(None)
}

/// The header, when there is one. One that this build cannot use is an error.
fn read_header(folder: &Path) -> Result<Option<Header>> {
    /// Another format can have other fields, so the format is read on its own.
    #[derive(Deserialize)]
    struct Format {
        format: u32,
    }

    let path = folder.join(HEADER);
    let text = match std::fs::read(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            let text = format!("read {}: {e}", path.display());
            return Err(Error::Unavailable(text));
        }
    };
    let unreadable = |e| refused(folder, &format!("has a {HEADER} that cannot be read ({e})"));
    let Format { format } = serde_json::from_slice(&text).map_err(unreadable)?;
    if format != FORMAT {
        let why = format!("has format {format}, and this slicecache uses format {FORMAT}");
        return Err(refused(folder, &why));
    }
    let header: Header = serde_json::from_slice(&text).map_err(unreadable)?;
    let hash = chunk_store::DEFAULT_HASHER.name();
    if header.hash != hash {
        let why = format!("has the hash {:?}, not {hash:?}", header.hash);
        return Err(refused(folder, &why));
    }
    if !(1..=22).contains(&header.zstd_level) {
        let why = format!("has the zstd level {}, not 1 to 22", header.zstd_level);
        return Err(refused(folder, &why));
    }
    Ok(Some(header))
}

fn refused(folder: &Path, why: &str) -> Error {
    Error::BadInput(format!(
        "the folder {} {why}; it was not changed. Use another folder, or delete this one if \
         it is a slicecache store: a cache can be built again",
        folder.display()
    ))
}

/// Write the header of a new store. It is there as a whole or not at all, also after a power
/// loss.
fn new_header(folder: &Path) -> Result<Header> {
    let header = Header {
        format: FORMAT,
        hash: chunk_store::DEFAULT_HASHER.name().to_owned(),
        zstd_level: ZSTD_LEVEL,
    };
    let write = || {
        let mut text = serde_json::to_vec(&header)?;
        text.push(b'\n');
        let temp = folder.join(NEW_HEADER);
        let mut file = File::create(&temp)?;
        file.write_all(&text)?;
        file.sync_all()?;
        std::fs::rename(&temp, folder.join(HEADER))?;
        File::open(folder)?.sync_all()
    };
    write().map_err(|e: std::io::Error| {
        Error::Unavailable(format!("write {}: {e}", folder.join(HEADER).display()))
    })?;
    Ok(header)
}

fn lock(folder: &Path) -> Result<File> {
    let path = folder.join(LOCK);
    let fault = |e| Error::Unavailable(format!("lock {}: {e}", path.display()));
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(fault)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(Error::Unavailable(format!(
            "another slicecache daemon uses the store folder {}",
            folder.display()
        ))),
        Err(TryLockError::Error(e)) => Err(fault(e)),
    }
}

/// Make the folder `path`, which only the user can open. A folder that is there already must
/// pass [`check_private`].
pub fn private_dir(path: &Path) -> Result<()> {
    let made = DirBuilder::new().recursive(true).mode(0o700).create(path);
    made.map_err(|e| Error::Unavailable(format!("make the folder {}: {e}", path.display())))?;
    check_private(path)
}

/// Refuse a folder that other users can open. The mode is never changed, because the folder
/// can have another purpose. There is no check of the owner: a folder of another user with
/// mode 0700 cannot be opened at all.
pub fn check_private(path: &Path) -> Result<()> {
    let meta = std::fs::metadata(path)
        .map_err(|e| Error::Unavailable(format!("the folder {}: {e}", path.display())))?;
    if meta.permissions().mode() & 0o077 != 0 {
        return Err(Error::BadInput(format!(
            "other users can open the folder {0}; use another one, or run: chmod 700 {0}",
            path.display()
        )));
    }
    Ok(())
}
