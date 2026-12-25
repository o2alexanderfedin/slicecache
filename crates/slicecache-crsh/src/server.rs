//! The server side: a [`Server`] serves a [`Backend`] on a Unix socket, and [`CacheBackend`]
//! is a backend over a slicecache [`Cache`].

use crate::codec::{self, Answer, Greeting, Info, Key, ReadError, Request, capability};
use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::future::BoxFuture;
use futures_util::{StreamExt, TryStreamExt, stream};
use slicecache_api::{Cache, EntryKey, Error, Namespace};
use std::io;
use std::sync::Arc;
use tokio::io::{AsyncWriteExt, BufStream};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Notify;

/// A fault of the backend. The client gets it as err with this text, cut to
/// [`codec::MAX_MSG`] bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault(pub String);

impl Fault {
    pub fn new(text: impl Into<String>) -> Fault {
        Fault(text.into())
    }
}

/// What a server serves. Keys have 1 to 255 bytes: the server answers err to an empty key
/// and does not call the backend.
#[async_trait]
pub trait Backend: Send + Sync {
    /// `None` is a miss.
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>, Fault>;

    /// True when the value is stored, false when it is not (for example `overwrite` is false
    /// and the key is there).
    async fn put(&self, key: &[u8], value: Bytes, overwrite: bool) -> Result<bool, Fault>;

    /// True when the key was removed, false when it was not there or cannot be removed.
    async fn remove(&self, key: &[u8]) -> Result<bool, Fault>;

    /// True when the key is there. ccache asks it only before it shares a local entry.
    async fn exists(&self, key: &[u8]) -> Result<bool, Fault> {
        Ok(self.get(key).await?.is_some())
    }

    /// Who serves, and lines for the log of ccache. ccache asks it only when its log is on.
    async fn info(&self) -> Info {
        Info {
            identity: format!("slicecache-crsh {}", env!("CARGO_PKG_VERSION")),
            diagnostics: Vec::new(),
        }
    }
}

/// The capabilities of the greeting: get, put and remove; info; exists.
pub const CAPABILITIES: [u8; 3] = [
    capability::GET_PUT_REMOVE,
    capability::INFO,
    capability::EXISTS,
];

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

/// Serves the protocol on a Unix socket, one task per connection, so that a slow request on
/// one connection never holds another one.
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
            capabilities: CAPABILITIES.to_vec(),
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
        let greeting = Greeting {
            version: codec::VERSION,
            capabilities: self.capabilities.clone(),
        };
        if codec::write_greeting(&mut io, &greeting).await.is_err() || io.flush().await.is_err() {
            return;
        }
        loop {
            let (answer, go_on) = match codec::read_request(&mut io, self.max_value).await {
                Ok(Some(Request::Stop)) => {
                    if self.stop == StopMode::EndServing {
                        stopped.notify_one();
                    }
                    (Answer::Ok, false)
                }
                Ok(Some(request)) => (self.answer(request).await, true),
                Ok(None) | Err(ReadError::Io(_) | ReadError::Truncated) => return,
                // The rest of the frame is not read, so the connection cannot go on.
                Err(e) => (Answer::Err(e.to_string()), false),
            };
            let sent = codec::write_answer(&mut io, &answer).await;
            if sent.is_err() || io.flush().await.is_err() || !go_on {
                return;
            }
        }
    }

    /// One function per operation. An empty key is err, and the connection goes on.
    async fn answer(&self, request: Request) -> Answer {
        match request {
            Request::Get(key) => self.get(&key).await,
            Request::Put {
                key,
                overwrite,
                value,
            } => self.put(&key, value, overwrite).await,
            Request::Remove(key) => match checked(&key) {
                Ok(key) => done(self.backend.remove(key).await),
                Err(answer) => answer,
            },
            Request::Exists(key) => self.exists(&key).await,
            Request::Info => Answer::Info(self.backend.info().await),
            Request::Stop => Answer::Ok,
        }
    }

    async fn get(&self, key: &Key) -> Answer {
        let key = match checked(key) {
            Ok(key) => key,
            Err(answer) => return answer,
        };
        match self.backend.get(key).await {
            Ok(Some(value)) => Answer::Value(value),
            Ok(None) => Answer::Noop,
            Err(fault) => Answer::Err(fault.0),
        }
    }

    async fn put(&self, key: &Key, value: Bytes, overwrite: bool) -> Answer {
        match checked(key) {
            Ok(key) => done(self.backend.put(key, value, overwrite).await),
            Err(answer) => answer,
        }
    }

    async fn exists(&self, key: &Key) -> Answer {
        let key = match checked(key) {
            Ok(key) => key,
            Err(answer) => return answer,
        };
        match self.backend.exists(key).await {
            Ok(found) => Answer::Exists(found),
            Err(fault) => Answer::Err(fault.0),
        }
    }
}

/// The bytes of a key, or err for an empty key: the store needs one byte or more.
fn checked(key: &Key) -> Result<&[u8], Answer> {
    match key.as_bytes() {
        [] => Err(Answer::Err("the key is empty".to_owned())),
        bytes => Ok(bytes),
    }
}

fn transient(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::ConnectionAborted | io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
    )
}

/// ok for true, noop for false.
fn done(result: Result<bool, Fault>) -> Answer {
    match result {
        Ok(true) => Answer::Ok,
        Ok(false) => Answer::Noop,
        Err(fault) => Answer::Err(fault.0),
    }
}

/// The namespace of ccache entries.
pub const NAMESPACE: &str = "ccache";

/// The size of the pieces of a put. The engine copies each piece, so it must not get all bytes
/// in one.
const PIECE: usize = 256 * 1024;

/// The entries of ccache in a slicecache [`Cache`]: namespace [`NAMESPACE`], the key in
/// lowercase hex.
pub struct CacheBackend {
    cache: Arc<dyn Cache>,
}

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

    /// The body of a hit is dropped unread.
    async fn exists(&self, key: &[u8]) -> Result<bool, Fault> {
        Ok(self.cache.get(&entry_key(key)?).await.is_some())
    }

    async fn info(&self) -> Info {
        Info {
            identity: format!("slicecache {}", env!("CARGO_PKG_VERSION")),
            diagnostics: Vec::new(),
        }
    }
}
