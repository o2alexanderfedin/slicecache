use libp2p::identity::Keypair;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Result, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// The key of this machine in the file `path`. A new one is made when there is none, or when it
/// cannot be read as a key. Only one process at a time may call this for a path.
pub fn identity(path: &Path) -> Result<Keypair> {
    match std::fs::read(path) {
        Ok(bytes) => match Keypair::from_protobuf_encoding(&bytes) {
            Ok(key) => return Ok(key),
            Err(e) => tracing::warn!("{} is damaged, so it is made new: {e}", path.display()),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    let key = Keypair::generate_ed25519();
    let bytes = key.to_protobuf_encoding().map_err(std::io::Error::other)?;
    let new = path.with_extension("new");
    let _ = std::fs::remove_file(&new); // the rest of a process that was killed here
    let mut options = OpenOptions::new();
    let mut file = options
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    std::fs::rename(&new, path)?;
    Ok(key)
}
