use slicecache_api::{Error, Result};
use std::fs::{DirBuilder, File, OpenOptions, TryLockError};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The folder of one cache: `daemon.lock`, `chunks/` (the SliceFS store), `index.redb` and,
/// by default, the socket.
///
/// SliceFS lets two processes open one store, so the lock of this folder is the only thing
/// that keeps a second daemon out. Drop gives the lock back, and so does the kernel when the
/// process dies.
pub struct StoreFolder {
    path: PathBuf,
    _lock: File,
}

impl StoreFolder {
    /// Open and lock the folder, and make it when it is absent.
    pub fn open(path: &Path) -> Result<StoreFolder> {
        private_dir(path)?;
        let folder = StoreFolder {
            path: path.to_path_buf(),
            _lock: lock(path)?,
        };
        private_dir(&folder.chunks_dir())?;
        Ok(folder)
    }

    pub fn chunks_dir(&self) -> PathBuf {
        self.path.join("chunks")
    }

    pub fn index_path(&self) -> PathBuf {
        self.path.join("index.redb")
    }

    /// The socket of the daemon on the store folder `path`. A client calls it too, so it
    /// needs no open folder.
    pub fn default_socket(path: &Path) -> PathBuf {
        path.join("daemon.sock")
    }
}

fn lock(folder: &Path) -> Result<File> {
    let path = folder.join("daemon.lock");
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
