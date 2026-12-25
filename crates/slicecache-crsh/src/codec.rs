//! The frames of the protocol, in both directions. Readers take any `AsyncRead`, writers any
//! `AsyncWrite`; writers do not flush. All integers are in the byte order of the host, as the
//! spec says.
//!
//! A reader never panics: an input that ends early is [`ReadError::Truncated`], and a value
//! length over the limit of the caller is [`ReadError::TooLarge`] before any byte of the value
//! is read.

use bytes::Bytes;
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The version of the protocol in the greeting.
pub const VERSION: u8 = 1;

/// The longest key: its length is one byte.
pub const MAX_KEY: usize = 255;

/// The longest message: its length is one byte.
pub const MAX_MSG: usize = 255;

/// Operation codes.
pub mod op {
    pub const GET: u8 = 0x00;
    pub const PUT: u8 = 0x01;
    pub const REMOVE: u8 = 0x02;
    pub const STOP: u8 = 0x03;
    pub const INFO: u8 = 0x04;
    pub const EXISTS: u8 = 0x05;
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
    pub const INFO: u8 = 0x01;
    pub const EXISTS: u8 = 0x02;
}

/// Bit 0 of the flags of a put.
const OVERWRITE: u8 = 0x01;

/// The key of a request: 1 to 255 bytes. A key that a reader got can be empty, so that a
/// server can answer err to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key(Vec<u8>);

impl Key {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Result<Key, KeyError> {
        let bytes = bytes.into();
        if !(1..=MAX_KEY).contains(&bytes.len()) {
            return Err(KeyError(bytes.len()));
        }
        Ok(Key(bytes))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// A key with a length that the protocol does not allow.
#[derive(Debug, thiserror::Error)]
#[error("a key has 1 to {MAX_KEY} bytes, this one has {0}")]
pub struct KeyError(pub usize);

/// A request of a client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Get(Key),
    Put {
        key: Key,
        overwrite: bool,
        value: Bytes,
    },
    Remove(Key),
    Stop,
    Info,
    Exists(Key),
}

impl Request {
    /// The operation code.
    pub fn op(&self) -> u8 {
        match self {
            Request::Get(_) => op::GET,
            Request::Put { .. } => op::PUT,
            Request::Remove(_) => op::REMOVE,
            Request::Stop => op::STOP,
            Request::Info => op::INFO,
            Request::Exists(_) => op::EXISTS,
        }
    }
}

/// What a server says at the start of each connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Greeting {
    pub version: u8,
    pub capabilities: Vec<u8>,
}

/// The answer to `info`: who the server is, and lines for the log of ccache.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub identity: String,
    pub diagnostics: Vec<String>,
}

/// An answer. Which forms an operation can get: get = `Value`, `Noop` or `Err`; put, remove
/// and stop = `Ok`, `Noop` or `Err`; exists = `Exists` or `Err`; info = `Info`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Ok,
    Noop,
    /// A short text, cut to [`MAX_MSG`] bytes when it is written.
    Err(String),
    /// ok and the value of a get.
    Value(Bytes),
    /// ok and the answer of an exists.
    Exists(bool),
    /// The answer of an info: it has no status byte.
    Info(Info),
}

/// A frame that cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("the frame ends too early")]
    Truncated,
    #[error("unknown operation {0:#04x}")]
    UnknownOp(u8),
    #[error("unknown status {0:#04x}")]
    UnknownStatus(u8),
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

pub async fn write_greeting<W: AsyncWrite + Unpin>(
    w: &mut W,
    greeting: &Greeting,
) -> io::Result<()> {
    let count = greeting.capabilities.len().min(255);
    let mut out = vec![greeting.version, count as u8];
    out.extend_from_slice(&greeting.capabilities[..count]);
    w.write_all(&out).await
}

pub async fn read_greeting<R: AsyncRead + Unpin>(r: &mut R) -> Result<Greeting, ReadError> {
    let version = r.read_u8().await?;
    let count = r.read_u8().await?;
    let mut capabilities = vec![0; usize::from(count)];
    r.read_exact(&mut capabilities).await?;
    Ok(Greeting {
        version,
        capabilities,
    })
}

pub async fn write_request<W: AsyncWrite + Unpin>(w: &mut W, request: &Request) -> io::Result<()> {
    let mut head = vec![request.op()];
    match request {
        Request::Get(key) | Request::Remove(key) | Request::Exists(key) => {
            put_bytes(&mut head, &key.0)
        }
        Request::Put {
            key,
            overwrite,
            value,
        } => {
            put_bytes(&mut head, &key.0);
            head.push(if *overwrite { OVERWRITE } else { 0 });
            head.extend_from_slice(&(value.len() as u64).to_ne_bytes());
            w.write_all(&head).await?;
            return w.write_all(value).await;
        }
        Request::Stop | Request::Info => (),
    }
    w.write_all(&head).await
}

/// The next request, or `None` when the input ends cleanly before it. A put value over
/// `max_value` bytes is [`ReadError::TooLarge`], and its bytes stay unread.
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
        op::INFO => Request::Info,
        op::EXISTS => Request::Exists(read_key(r).await?),
        other => return Err(ReadError::UnknownOp(other)),
    }))
}

pub async fn write_answer<W: AsyncWrite + Unpin>(w: &mut W, answer: &Answer) -> io::Result<()> {
    let mut head = Vec::new();
    match answer {
        Answer::Ok => head.push(status::OK),
        Answer::Noop => head.push(status::NOOP),
        Answer::Err(text) => {
            head.push(status::ERR);
            put_msg(&mut head, text);
        }
        Answer::Value(value) => {
            head.push(status::OK);
            head.extend_from_slice(&(value.len() as u64).to_ne_bytes());
            w.write_all(&head).await?;
            return w.write_all(value).await;
        }
        Answer::Exists(found) => head.extend_from_slice(&[status::OK, u8::from(*found)]),
        Answer::Info(info) => {
            put_msg(&mut head, &info.identity);
            let count = info.diagnostics.len().min(255);
            head.push(count as u8);
            for line in &info.diagnostics[..count] {
                put_msg(&mut head, line);
            }
        }
    }
    w.write_all(&head).await
}

/// The answer to the operation `op`. A value over `max_value` bytes is
/// [`ReadError::TooLarge`], and its bytes stay unread.
pub async fn read_answer<R: AsyncRead + Unpin>(
    r: &mut R,
    op: u8,
    max_value: u64,
) -> Result<Answer, ReadError> {
    if op == op::INFO {
        let identity = read_msg(r).await?;
        let count = r.read_u8().await?;
        let mut diagnostics = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            diagnostics.push(read_msg(r).await?);
        }
        return Ok(Answer::Info(Info {
            identity,
            diagnostics,
        }));
    }
    match r.read_u8().await? {
        status::OK => Ok(match op {
            op::GET => Answer::Value(read_value(r, max_value).await?),
            op::EXISTS => match r.read_u8().await? {
                0 => Answer::Exists(false),
                1 => Answer::Exists(true),
                other => return Err(ReadError::UnknownStatus(other)),
            },
            _ => Answer::Ok,
        }),
        status::NOOP if op != op::EXISTS => Ok(Answer::Noop),
        status::ERR => Ok(Answer::Err(read_msg(r).await?)),
        other => Err(ReadError::UnknownStatus(other)),
    }
}

/// A length byte and the bytes.
fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(bytes.len() as u8);
    out.extend_from_slice(bytes);
}

/// A message: its length in one byte, then the text, cut at a char boundary.
fn put_msg(out: &mut Vec<u8>, text: &str) {
    let mut end = text.len().min(MAX_MSG);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    put_bytes(out, &text.as_bytes()[..end]);
}

async fn read_key<R: AsyncRead + Unpin>(r: &mut R) -> Result<Key, ReadError> {
    Ok(Key(read_bytes(r).await?))
}

async fn read_bytes<R: AsyncRead + Unpin>(r: &mut R) -> Result<Vec<u8>, ReadError> {
    let len = r.read_u8().await?;
    let mut bytes = vec![0; usize::from(len)];
    r.read_exact(&mut bytes).await?;
    Ok(bytes)
}

async fn read_msg<R: AsyncRead + Unpin>(r: &mut R) -> Result<String, ReadError> {
    Ok(String::from_utf8_lossy(&read_bytes(r).await?).into_owned())
}

/// A value: its length as a u64, then the bytes. The memory grows only with the bytes that
/// come.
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
