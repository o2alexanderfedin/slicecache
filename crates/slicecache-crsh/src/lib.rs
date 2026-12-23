//! The protocol of ccache storage helpers (CRSH), version 1, as `doc/remote_storage_helper_spec.md`
//! of ccache 4.14 says: the frames, a server over a [`Backend`], a client, and a backend over a
//! slicecache [`Cache`].
//!
//! All integers are in the byte order of the host, as the spec says.

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::future::BoxFuture;
use futures_util::{StreamExt, TryStreamExt, stream};
use slicecache_api::{Cache, EntryKey, Error, Namespace};
use std::io;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufStream};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Notify;

/// The version of the protocol in the greeting.
pub const VERSION: u8 = 1;

/// The longest key and the longest message: their length is one byte.
pub const MAX_KEY: usize = 255;
pub const MAX_MSG: usize = 255;

/// Operation codes.
pub mod op {
    pub const GET: u8 = 0x00;
    pub const PUT: u8 = 0x01;
    pub const REMOVE: u8 = 0x02;
    pub const STOP: u8 = 0x03;
}

/// Status codes of an answer.
pub mod status {
    pub const OK: u8 = 0x00;
    pub const NOOP: u8 = 0x01;
    pub const ERR: u8 = 0x02;
}

/// Capability codes of the greeting.
pub mod capability {
    /// get, put and remove. ccache needs it.
    pub const GET_PUT_REMOVE: u8 = 0x00;
}

/// Bit 0 of the flags of a put.
const OVERWRITE: u8 = 0x01;

/// A fault of the backend. ccache gets it as `err` with this text, cut to [`MAX_MSG`] bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault(pub String);

impl Fault {
    pub fn new(text: impl Into<String>) -> Fault {
        Fault(text.into())
    }
}

/// What a server serves.
#[async_trait]
pub trait Backend: Send + Sync {
    /// `None` is a miss.
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>, Fault>;

    /// True when the value is stored, false when it is not (for example `overwrite` is false
    /// and the key is there).
    async fn put(&self, key: &[u8], value: Bytes, overwrite: bool) -> Result<bool, Fault>;

    /// True when the key was removed, false when it was not there or cannot be removed.
    async fn remove(&self, key: &[u8]) -> Result<bool, Fault>;
}

/// What a `stop` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopMode {
    /// Answer ok and end [`Server::serve`]: a helper that ccache stops.
    EndServing,
    /// Answer ok and close only that connection: a process that serves other tools too.
    CloseConnection,
}

/// Why [`Server::serve`] ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Stopped,
    Shutdown,
}

/// Serves CRSH frames on a Unix socket, one task per connection.
pub struct Server {
    backend: Arc<dyn Backend>,
    max_value: u64,
    capabilities: Vec<u8>,
    stop: StopMode,
}

impl Server {
    /// A put with a value over `max_value` bytes gets err, before the server reads the value.
    pub fn new(backend: Arc<dyn Backend>, max_value: u64, stop: StopMode) -> Server {
        Server {
            backend,
            max_value,
            capabilities: vec![capability::GET_PUT_REMOVE],
            stop,
        }
    }

    /// Serve until `shutdown` ends, or until a `stop` with [`StopMode::EndServing`].
    pub async fn serve(
        self,
        listener: UnixListener,
        mut shutdown: BoxFuture<'static, ()>,
    ) -> io::Result<Ended> {
        let server = Arc::new(self);
        let stopped = Arc::new(Notify::new());
        loop {
            tokio::select! {
                accepted = listener.accept() => match accepted {
                    Ok((stream, _)) => {
                        let (server, stopped) = (server.clone(), stopped.clone());
                        tokio::spawn(async move { server.connection(stream, &stopped).await });
                    }
                    Err(e) if transient(&e) => continue,
                    Err(e) => return Err(e),
                },
                () = &mut shutdown => return Ok(Ended::Shutdown),
                () = stopped.notified() => return Ok(Ended::Stopped),
            }
        }
    }

    async fn connection(&self, stream: UnixStream, stopped: &Notify) {
        let mut io = BufStream::new(stream);
        let mut greeting = vec![VERSION, self.capabilities.len() as u8];
        greeting.extend_from_slice(&self.capabilities);
        if send(&mut io, &greeting).await.is_err() {
            return;
        }
        loop {
            let request = match read_request(&mut io, self.max_value).await {
                Ok(Some(request)) => request,
                Ok(None) | Err(ReadError::Io(_)) => return,
                Err(e) => {
                    // The rest of the frame is not read, so the connection cannot go on.
                    let _ = send(&mut io, &err(&e.to_string())).await;
                    return;
                }
            };
            let answer = match request {
                Request::Get(key) => match self.backend.get(&key).await {
                    Ok(Some(value)) => {
                        let mut head = vec![status::OK];
                        head.extend_from_slice(&(value.len() as u64).to_ne_bytes());
                        let sent = io.write_all(&head).await;
                        if sent.is_err() || io.write_all(&value).await.is_err() {
                            return;
                        }
                        Vec::new()
                    }
                    Ok(None) => vec![status::NOOP],
                    Err(fault) => err(&fault.0),
                },
                Request::Put {
                    key,
                    overwrite,
                    value,
                } => done(self.backend.put(&key, value, overwrite).await),
                Request::Remove(key) => done(self.backend.remove(&key).await),
                Request::Stop => {
                    let _ = send(&mut io, &[status::OK]).await;
                    if self.stop == StopMode::EndServing {
                        stopped.notify_one();
                    }
                    return;
                }
            };
            if send(&mut io, &answer).await.is_err() {
                return;
            }
        }
    }
}

fn transient(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::ConnectionAborted | io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
    )
}

/// ok for true, noop for false.
fn done(result: Result<bool, Fault>) -> Vec<u8> {
    match result {
        Ok(true) => vec![status::OK],
        Ok(false) => vec![status::NOOP],
        Err(fault) => err(&fault.0),
    }
}

fn err(text: &str) -> Vec<u8> {
    let mut out = vec![status::ERR];
    put_msg(&mut out, text);
    out
}

/// A message: its length in one byte, then the text, cut at a char boundary.
fn put_msg(out: &mut Vec<u8>, text: &str) {
    let mut end = text.len().min(MAX_MSG);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    out.push(end as u8);
    out.extend_from_slice(&text.as_bytes()[..end]);
}

async fn send<W: AsyncWrite + Unpin>(w: &mut W, bytes: &[u8]) -> io::Result<()> {
    w.write_all(bytes).await?;
    w.flush().await
}

/// A request of a client.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Get(Vec<u8>),
    Put {
        key: Vec<u8>,
        overwrite: bool,
        value: Bytes,
    },
    Remove(Vec<u8>),
    Stop,
}

/// A frame that cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("the frame ends too early")]
    Truncated,
    #[error("unknown operation {0:#04x}")]
    UnknownOp(u8),
    #[error("the value has {len} bytes, the limit is {limit}")]
    TooLarge { len: u64, limit: u64 },
    #[error("{0}")]
    Io(io::Error),
}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::UnexpectedEof => ReadError::Truncated,
            _ => ReadError::Io(e),
        }
    }
}

/// The next request, or `None` when the client closed the connection between two requests.
pub async fn read_request<R: AsyncRead + Unpin>(
    r: &mut R,
    max_value: u64,
) -> Result<Option<Request>, ReadError> {
    let mut code = [0];
    if r.read(&mut code).await? == 0 {
        return Ok(None);
    }
    Ok(Some(match code[0] {
        op::GET => Request::Get(read_key(r).await?),
        op::PUT => {
            let key = read_key(r).await?;
            let flags = r.read_u8().await?;
            let value = read_value(r, max_value).await?;
            Request::Put {
                key,
                overwrite: flags & OVERWRITE != 0,
                value,
            }
        }
        op::REMOVE => Request::Remove(read_key(r).await?),
        op::STOP => Request::Stop,
        other => return Err(ReadError::UnknownOp(other)),
    }))
}

async fn read_key<R: AsyncRead + Unpin>(r: &mut R) -> Result<Vec<u8>, ReadError> {
    let len = r.read_u8().await?;
    let mut key = vec![0; usize::from(len)];
    r.read_exact(&mut key).await?;
    Ok(key)
}

/// A value: its length as a u64, then the bytes. A length over `limit` is an error before any
/// byte of the value is read, and the memory grows only with the bytes that come.
async fn read_value<R: AsyncRead + Unpin>(r: &mut R, limit: u64) -> Result<Bytes, ReadError> {
    let mut len = [0; 8];
    r.read_exact(&mut len).await?;
    let len = u64::from_ne_bytes(len);
    if len > limit {
        return Err(ReadError::TooLarge { len, limit });
    }
    let mut value = Vec::with_capacity(len.min(1 << 20) as usize);
    let read = r.take(len).read_to_end(&mut value).await?;
    if (read as u64) < len {
        return Err(ReadError::Truncated);
    }
    Ok(Bytes::from(value))
}

async fn read_msg<R: AsyncRead + Unpin>(r: &mut R) -> Result<String, ReadError> {
    let bytes = read_key(r).await?; // the same frame: a u8 length and the bytes
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// An error of a [`Client`].
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// The server answered err.
    #[error("{0}")]
    Refused(String),
    #[error("the server does not speak the protocol: {0}")]
    Protocol(String),
    #[error("{0}")]
    Io(io::Error),
}

impl From<ReadError> for ClientError {
    fn from(e: ReadError) -> Self {
        match e {
            ReadError::Io(e) => ClientError::Io(e),
            other => ClientError::Protocol(other.to_string()),
        }
    }
}

impl From<io::Error> for ClientError {
    fn from(e: io::Error) -> Self {
        ClientError::Io(e)
    }
}

/// One connection to a CRSH server.
pub struct Client {
    io: BufStream<UnixStream>,
    max_value: u64,
}

impl Client {
    /// Connect and read the greeting. An answer with a value over `max_value` bytes is an
    /// error, and is not read.
    pub async fn connect(path: &Path, max_value: u64) -> Result<Client, ClientError> {
        let mut io = BufStream::new(UnixStream::connect(path).await?);
        let version = io.read_u8().await.map_err(ReadError::from)?;
        let count = io.read_u8().await.map_err(ReadError::from)?;
        let mut capabilities = vec![0; usize::from(count)];
        io.read_exact(&mut capabilities)
            .await
            .map_err(ReadError::from)?;
        if version != VERSION || !capabilities.contains(&capability::GET_PUT_REMOVE) {
            return Err(ClientError::Protocol(format!(
                "version {version}, capabilities {capabilities:?}"
            )));
        }
        Ok(Client { io, max_value })
    }

    /// `None` is a miss.
    pub async fn get(&mut self, key: &[u8]) -> Result<Option<Bytes>, ClientError> {
        let mut frame = vec![op::GET];
        put_key(&mut frame, key)?;
        send(&mut self.io, &frame).await?;
        match self.read_status().await? {
            status::OK => Ok(Some(read_value(&mut self.io, self.max_value).await?)),
            _ => Ok(None),
        }
    }

    /// True when the server stored the value.
    pub async fn put(
        &mut self,
        key: &[u8],
        value: &[u8],
        overwrite: bool,
    ) -> Result<bool, ClientError> {
        let mut frame = vec![op::PUT];
        put_key(&mut frame, key)?;
        frame.push(if overwrite { OVERWRITE } else { 0 });
        frame.extend_from_slice(&(value.len() as u64).to_ne_bytes());
        self.io.write_all(&frame).await?;
        send(&mut self.io, value).await?;
        Ok(self.read_status().await? == status::OK)
    }

    pub async fn stop(&mut self) -> Result<(), ClientError> {
        send(&mut self.io, &[op::STOP]).await?;
        self.read_status().await.map(drop)
    }

    /// ok or noop. err is [`ClientError::Refused`].
    async fn read_status(&mut self) -> Result<u8, ClientError> {
        match self.io.read_u8().await.map_err(ReadError::from)? {
            status::ERR => Err(ClientError::Refused(read_msg(&mut self.io).await?)),
            code @ (status::OK | status::NOOP) => Ok(code),
            other => Err(ClientError::Protocol(format!("status {other:#04x}"))),
        }
    }
}

fn put_key(out: &mut Vec<u8>, key: &[u8]) -> Result<(), ClientError> {
    if !(1..=MAX_KEY).contains(&key.len()) {
        return Err(ClientError::Protocol(format!(
            "a key has 1 to {MAX_KEY} bytes, this one has {}",
            key.len()
        )));
    }
    out.push(key.len() as u8);
    out.extend_from_slice(key);
    Ok(())
}

/// The entries of ccache in a slicecache [`Cache`]: namespace `ccache`, the key in lowercase hex.
pub struct CacheBackend {
    cache: Arc<dyn Cache>,
}

/// The namespace of ccache entries.
pub const NAMESPACE: &str = "ccache";

/// The size of the pieces of a put. The engine copies each piece, so it must not get all bytes
/// in one.
const PIECE: usize = 256 * 1024;

impl CacheBackend {
    pub fn new(cache: Arc<dyn Cache>) -> CacheBackend {
        CacheBackend { cache }
    }
}

fn entry_key(key: &[u8]) -> Result<EntryKey, Fault> {
    let namespace = Namespace::parse(NAMESPACE).map_err(|e| Fault(e.to_string()))?;
    EntryKey::new(namespace, hex::encode(key).into_bytes()).map_err(|e| Fault(e.to_string()))
}

#[async_trait]
impl Backend for CacheBackend {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>, Fault> {
        let Some(hit) = self.cache.get(&entry_key(key)?).await else {
            return Ok(None);
        };
        // All bytes before the answer: a fault after the first byte could not become err.
        let mut value = BytesMut::with_capacity(hit.len.min(1 << 20) as usize);
        let mut body = hit.body;
        while let Some(piece) = body.try_next().await.map_err(|e| Fault(e.to_string()))? {
            value.extend_from_slice(&piece);
        }
        if value.len() as u64 != hit.len {
            return Err(Fault::new(
                "the entry has another length than its index says",
            ));
        }
        Ok(Some(value.freeze()))
    }

    async fn put(&self, key: &[u8], mut value: Bytes, overwrite: bool) -> Result<bool, Fault> {
        let key = entry_key(key)?;
        if !overwrite && self.cache.get(&key).await.is_some() {
            return Ok(false);
        }
        let len = Some(value.len() as u64);
        let pieces = std::iter::from_fn(move || {
            let piece = value.split_to(value.len().min(PIECE));
            (!piece.is_empty()).then_some(Ok(piece))
        });
        match self
            .cache
            .put(&key, len, stream::iter(pieces).boxed())
            .await
        {
            Ok(()) => Ok(true),
            // A full cache is no fault: the entry is not stored.
            Err(Error::Full) => Ok(false),
            Err(e) => Err(Fault(e.to_string())),
        }
    }

    /// The cache cannot remove one key, and the spec allows noop.
    async fn remove(&self, _key: &[u8]) -> Result<bool, Fault> {
        Ok(false)
    }
}
