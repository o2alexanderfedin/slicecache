use slicecache_api::{Error, Result};
use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

/// The folder of one cache: `chunks/` (the SliceFS store), `index.redb` and, by default,
/// the socket.
pub struct StoreFolder {
    path: PathBuf,
}

impl StoreFolder {
    /// Open the folder, and make it when it is absent.
    pub fn open(path: &Path) -> Result<StoreFolder> {
        let folder = StoreFolder {
            path: path.to_path_buf(),
        };
        private_dir(path)?;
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

/// Make the folder `path`, which only the user can open.
pub fn private_dir(path: &Path) -> Result<()> {
    let made = DirBuilder::new().recursive(true).mode(0o700).create(path);
    made.map_err(|e| Error::Unavailable(format!("make the folder {}: {e}", path.display())))
}
