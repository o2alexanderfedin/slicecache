//! HTTP over a Unix socket: `PUT` and `GET /entry/{ns}/{key}`, where `{key}` is the key in
//! lowercase hex, and `GET /stats`.

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, HttpBody};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::TryStreamExt;
use futures_util::future::BoxFuture;
use slicecache_api::{Cache, EntryKey, Error, Frontend, Namespace, Result};
use slicecache_store_slicefs::{check_private, private_dir};
use std::fs::{File, Permissions, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The limit of macOS. Linux allows a few bytes more, but one limit is simpler.
const MAX_SOCKET_PATH: usize = 103;

/// A Unix socket that only this user can open, in a folder of mode 0700, with mode 0600, and
/// with a lock (`<socket>.lock`) so that only one process at a time replaces or removes it.
/// Drop removes the socket file and then gives the lock back.
pub struct PrivateSocket {
    listener: UnixListener,
    path: PathBuf,
    _lock: File,
}

impl PrivateSocket {
    /// Check the path of a socket and the mode of its folder, if it exists. This makes
    /// nothing, so a daemon can call it before it makes its store folder.
    pub fn check_path(path: &Path) -> Result<()> {
        let len = path.as_os_str().len();
        if len > MAX_SOCKET_PATH {
            return Err(Error::BadInput(format!(
                "the socket path {} has {len} bytes, the limit is {MAX_SOCKET_PATH}; \
                 give a shorter one with --socket",
                path.display()
            )));
        }
        let folder = folder_of(path)?;
        if folder.exists() {
            check_private(folder)?;
        }
        Ok(())
    }

    /// Listen on `path`. A socket file that a dead process left there is replaced.
    pub fn bind(path: &Path) -> Result<PrivateSocket> {
        Self::check_path(path)?;
        // No other user can open the folder, so nobody can connect before the mode is set.
        private_dir(folder_of(path)?)?;
        let lock = lock(path)?;
        remove_stale(path)?;
        let listener = UnixListener::bind(path).map_err(|e| io_error(path, e))?;
        let socket = PrivateSocket {
            listener,
            path: path.to_path_buf(),
            _lock: lock,
        };
        std::fs::set_permissions(path, Permissions::from_mode(0o600))
            .and_then(|()| socket.listener.set_nonblocking(true)) // tokio needs it
            .map_err(|e| io_error(path, e))?;
        Ok(socket)
    }

    /// A tokio listener on the socket. Call it inside a tokio runtime.
    pub fn tokio_listener(&self) -> std::io::Result<tokio::net::UnixListener> {
        tokio::net::UnixListener::from_std(self.listener.try_clone()?)
    }
}

impl Drop for PrivateSocket {
    fn drop(&mut self) {
        // When it fails, the next process finds a stale socket and replaces it.
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The HTTP front end on a [`PrivateSocket`].
pub struct HttpFrontend {
    socket: PrivateSocket,
}

impl HttpFrontend {
    /// See [`PrivateSocket::check_path`].
    pub fn check_path(path: &Path) -> Result<()> {
        PrivateSocket::check_path(path)
    }

    /// Listen on `path`. A socket file that a dead daemon left there is replaced.
    pub fn bind(path: &Path) -> Result<HttpFrontend> {
        Ok(HttpFrontend {
            socket: PrivateSocket::bind(path)?,
        })
    }
}

fn folder_of(path: &Path) -> Result<&Path> {
    path.parent()
        .ok_or_else(|| Error::BadInput(format!("{} is not a socket path", path.display())))
}

/// Lock `<socket>.lock`, so that only one daemon at a time replaces or removes the socket. The
/// lock file stays, because a new file would be another lock.
fn lock(path: &Path) -> Result<File> {
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    let mut options = File::options();
    let file = options.write(true).create(true).truncate(false).open(name);
    let file = file.map_err(|e| io_error(path, e))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(in_use(path)),
        Err(TryLockError::Error(e)) => Err(io_error(path, e)),
    }
}

fn in_use(path: &Path) -> Error {
    Error::Unavailable(format!("another process listens on {}", path.display()))
}

/// Remove the socket file of a dead process. Each other thing at `path` is an error and
/// stays.
fn remove_stale(path: &Path) -> Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(io_error(path, e)),
    };
    if !meta.file_type().is_socket() {
        return Err(Error::BadInput(format!(
            "{} exists and is not a socket",
            path.display()
        )));
    }
    match UnixStream::connect(path) {
        Ok(_) => Err(in_use(path)),
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
            std::fs::remove_file(path).map_err(|e| io_error(path, e))
        }
        Err(e) => Err(io_error(path, e)),
    }
}

#[async_trait]
impl Frontend for HttpFrontend {
    async fn serve(&self, cache: Arc<dyn Cache>, shutdown: BoxFuture<'static, ()>) -> Result<()> {
        let app = Router::new()
            .route("/entry/{ns}/{key}", get(get_entry).put(put_entry))
            .route("/stats", get(get_stats))
            .with_state(cache);
        let run = async {
            let listener = self.socket.tokio_listener()?;
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown)
                .await
        };
        run.await
            .map_err(|e| Error::Unavailable(format!("the HTTP front end: {e}")))
    }
}

async fn get_entry(
    State(cache): State<Arc<dyn Cache>>,
    UrlPath((ns, key)): UrlPath<(String, String)>,
) -> Response {
    let key = match entry_key(&ns, &key) {
        Ok(key) => key,
        Err(e) => return error_response(e),
    };
    match cache.get(&key).await {
        Some(hit) => ([(CONTENT_LENGTH, hit.len)], Body::from_stream(hit.body)).into_response(),
        None => (StatusCode::NOT_FOUND, "miss").into_response(),
    }
}

async fn put_entry(
    State(cache): State<Arc<dyn Cache>>,
    UrlPath((ns, key)): UrlPath<(String, String)>,
    body: Body,
) -> Response {
    let len = HttpBody::size_hint(&body).exact();
    let body = body.into_data_stream().map_err(std::io::Error::other);
    let put = async { cache.put(&entry_key(&ns, &key)?, len, Box::pin(body)).await };
    match put.await {
        Ok(()) => StatusCode::CREATED.into_response(),
        Err(e) => error_response(e),
    }
}

async fn get_stats(State(cache): State<Arc<dyn Cache>>) -> Response {
    let json = async {
        let stats = cache.stats().await?;
        serde_json::to_string(&stats).map_err(|e| Error::Unavailable(e.to_string()))
    };
    match json.await {
        Ok(json) => ([(CONTENT_TYPE, "application/json")], json).into_response(),
        Err(e) => error_response(e),
    }
}

fn entry_key(ns: &str, hex_key: &str) -> Result<EntryKey> {
    let key = hex::decode(hex_key).map_err(|e| Error::BadInput(format!("the key: {e}")))?;
    EntryKey::new(Namespace::parse(ns)?, key)
}

fn error_response(e: Error) -> Response {
    let status = match e {
        Error::BadInput(_) | Error::Incomplete(_) => StatusCode::BAD_REQUEST,
        Error::TooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
        Error::Full => StatusCode::INSUFFICIENT_STORAGE,
        Error::Missing | Error::Damaged(_) | Error::Unavailable(_) => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (status, e.to_string()).into_response()
}

fn io_error(path: &Path, e: std::io::Error) -> Error {
    Error::Unavailable(format!("the socket {}: {e}", path.display()))
}
