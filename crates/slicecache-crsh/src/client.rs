//! The client side: one connection to a server of the protocol. It has no time limit of its
//! own: the caller puts one around each call.

use crate::codec::{self, Answer, Info, Key, ReadError, Request, capability};
use bytes::Bytes;
use std::io;
use std::path::Path;
use tokio::io::{AsyncWriteExt, BufStream};
use tokio::net::UnixStream;

/// An error of a [`Client`].
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// The server answered err.
    #[error("{0}")]
    Refused(String),
    /// A frame that the codec does not take.
    #[error("the server does not speak the protocol: {0}")]
    Protocol(String),
    /// The server did not list the capability, so nothing was sent.
    #[error("the server does not do {0}")]
    Unsupported(&'static str),
    #[error("{0}")]
    Io(io::Error),
}

impl From<ReadError> for ClientError {
    fn from(e: ReadError) -> Self {
        match e {
            ReadError::Io(e) => ClientError::Io(e),
            // The connection ended in a frame.
            ReadError::Truncated => ClientError::Io(io::ErrorKind::UnexpectedEof.into()),
            other => ClientError::Protocol(other.to_string()),
        }
    }
}

impl From<io::Error> for ClientError {
    fn from(e: io::Error) -> Self {
        ClientError::Io(e)
    }
}

/// One connection to a server.
pub struct Client {
    io: BufStream<UnixStream>,
    capabilities: Vec<u8>,
    max_value: u64,
}

impl Client {
    /// Connect and read the greeting. It must have version 1 and list get, put and remove. An
    /// answer with a value over `max_value` bytes is an error, and is not read.
    pub async fn connect(path: &Path, max_value: u64) -> Result<Client, ClientError> {
        let mut io = BufStream::new(UnixStream::connect(path).await?);
        let greeting = codec::read_greeting(&mut io).await?;
        let capabilities = greeting.capabilities;
        if greeting.version != codec::VERSION || !capabilities.contains(&capability::GET_PUT_REMOVE)
        {
            return Err(ClientError::Protocol(format!(
                "version {}, capabilities {capabilities:?}",
                greeting.version
            )));
        }
        Ok(Client {
            io,
            capabilities,
            max_value,
        })
    }

    /// The capabilities of the greeting.
    pub fn capabilities(&self) -> &[u8] {
        &self.capabilities
    }

    /// `None` is a miss.
    pub async fn get(&mut self, key: &Key) -> Result<Option<Bytes>, ClientError> {
        match self.call(&Request::Get(key.clone())).await? {
            Answer::Value(value) => Ok(Some(value)),
            _ => Ok(None),
        }
    }

    /// True when the server stored the value, false for noop.
    pub async fn put(
        &mut self,
        key: &Key,
        value: Bytes,
        overwrite: bool,
    ) -> Result<bool, ClientError> {
        let request = Request::Put {
            key: key.clone(),
            overwrite,
            value,
        };
        Ok(self.call(&request).await? == Answer::Ok)
    }

    /// True when the server removed the key, false for noop.
    pub async fn remove(&mut self, key: &Key) -> Result<bool, ClientError> {
        Ok(self.call(&Request::Remove(key.clone())).await? == Answer::Ok)
    }

    pub async fn exists(&mut self, key: &Key) -> Result<bool, ClientError> {
        self.check(capability::EXISTS, "exists")?;
        match self.call(&Request::Exists(key.clone())).await? {
            Answer::Exists(found) => Ok(found),
            other => Err(ClientError::Protocol(format!("{other:?} to exists"))),
        }
    }

    pub async fn info(&mut self) -> Result<Info, ClientError> {
        self.check(capability::INFO, "info")?;
        match self.call(&Request::Info).await? {
            Answer::Info(info) => Ok(info),
            other => Err(ClientError::Protocol(format!("{other:?} to info"))),
        }
    }

    pub async fn stop(&mut self) -> Result<(), ClientError> {
        self.call(&Request::Stop).await.map(drop)
    }

    fn check(&self, capability: u8, name: &'static str) -> Result<(), ClientError> {
        match self.capabilities.contains(&capability) {
            true => Ok(()),
            false => Err(ClientError::Unsupported(name)),
        }
    }

    /// Send one request and read its answer. err is [`ClientError::Refused`].
    async fn call(&mut self, request: &Request) -> Result<Answer, ClientError> {
        codec::write_request(&mut self.io, request).await?;
        self.io.flush().await?;
        let answer = codec::read_answer(&mut self.io, request.op(), self.max_value).await?;
        match answer {
            Answer::Err(text) => Err(ClientError::Refused(text)),
            answer => Ok(answer),
        }
    }
}
