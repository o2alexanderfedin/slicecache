//! The messages. A request is its kind, the proof of the sender, and the rest. An answer is
//! compressed with zstd: its kind and the rest.

use crate::proof::Proof;
use bytes::{Buf, BufMut, Bytes};
use futures_util::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use libp2p::StreamProtocol;
use libp2p::request_response::Codec;
use slicecache_api::{ChunkId, EntryKey, Namespace, Offer};
use std::io::{Error, ErrorKind, Read, Result};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// It has the version. A machine with another one is not a peer.
pub(crate) const PROTOCOL: StreamProtocol = StreamProtocol::new("/slicecache/peer/1");

const MAX_REQUEST: usize = 64 << 10;

/// On the wire, and also after decompression. This is the list of an entry of 4 GB.
const MAX_ANSWER: usize = 16 << 20;

/// An answer has no more chunks after it has this many bytes of them.
pub(crate) const CHUNK_BYTES: usize = 1 << 20;

/// An answer waits in memory, so speed is more important than its size.
const ZSTD_LEVEL: i32 = 1;

const ID: usize = size_of::<ChunkId>();

/// The byte after the proof of a hello that makes it a [`Request::Bye`].
const BYE: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    /// The answer proves that the peer has the group key.
    Hello,
    /// The sender stops. It is a hello with one more byte: a peer of an older version (0.6.0
    /// too) reads a hello, answers it, and does all else as before.
    Bye,
    Find(EntryKey),
    Fetch(Vec<ChunkId>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Hello(Proof),
    /// The peer does not have the entry, or not all chunks any more.
    Missing,
    Offer(Offer),
    Chunks(Vec<Bytes>),
    /// The peer has a fault.
    Failed,
}

pub(crate) fn encode_request(request: &Request, proof: &Proof) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(match request {
        Request::Hello | Request::Bye => 0,
        Request::Find(_) => 1,
        Request::Fetch(_) => 2,
    });
    out.extend(proof);
    match request {
        Request::Hello => (),
        Request::Bye => out.push(BYE),
        Request::Find(key) => {
            let ns = key.namespace().as_str();
            out.push(ns.len() as u8); // at most 32
            out.extend(ns.as_bytes());
            out.extend(key.key());
        }
        Request::Fetch(ids) => put_ids(&mut out, ids),
    }
    out
}

/// The proof is not checked yet. `None`: this is not a request.
pub(crate) fn decode_request(mut bytes: &[u8]) -> Option<(Request, Proof)> {
    let kind = bytes.try_get_u8().ok()?;
    let mut proof = Proof::default();
    bytes.try_copy_to_slice(&mut proof).ok()?;
    let request = match (kind, bytes) {
        // Other bytes after a hello are for later versions.
        (0, [BYE]) => Request::Bye,
        (0, _) => Request::Hello,
        (1, _) => {
            let len = bytes.try_get_u8().ok()?;
            let (ns, key) = bytes.split_at_checked(len.into())?;
            let ns = Namespace::parse(std::str::from_utf8(ns).ok()?).ok()?;
            Request::Find(EntryKey::new(ns, key.to_vec()).ok()?)
        }
        (2, _) => Request::Fetch(get_ids(bytes)?),
        _ => return None,
    };
    Some((request, proof))
}

pub(crate) fn encode_answer(answer: &Answer) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    match answer {
        Answer::Hello(proof) => {
            out.push(0);
            out.extend(proof);
        }
        Answer::Missing => out.push(1),
        Answer::Offer(offer) => {
            out.push(2);
            out.put_u64_le(offer.len);
            put_ids(&mut out, &offer.chunks);
        }
        Answer::Chunks(chunks) => {
            out.push(3);
            for chunk in chunks {
                out.put_u32_le(chunk.len() as u32);
                out.extend(chunk);
            }
        }
        Answer::Failed => out.push(4),
    }
    if out.len() > MAX_ANSWER {
        return Err(too_long());
    }
    zstd::bulk::compress(&out, ZSTD_LEVEL)
}

/// `None`: this is not an answer.
pub(crate) fn decode_answer(bytes: &[u8]) -> Option<Answer> {
    let mut plain = Vec::new();
    let unpack = zstd::Decoder::new(bytes).ok()?;
    let len = unpack.take(MAX_ANSWER as u64 + 1).read_to_end(&mut plain);
    if len.ok()? > MAX_ANSWER {
        return None;
    }
    let mut rest = Bytes::from(plain);
    Some(match rest.try_get_u8().ok()? {
        0 => Answer::Hello(rest[..].try_into().ok()?),
        1 => Answer::Missing,
        2 => Answer::Offer(Offer {
            len: rest.try_get_u64_le().ok()?,
            chunks: get_ids(&rest)?,
        }),
        3 => {
            let mut chunks = Vec::new();
            while rest.has_remaining() {
                let len = rest.try_get_u32_le().ok()? as usize;
                if len > rest.len() {
                    return None;
                }
                chunks.push(rest.split_to(len));
            }
            Answer::Chunks(chunks)
        }
        4 => Answer::Failed,
        _ => return None,
    })
}

fn put_ids(out: &mut Vec<u8>, ids: &[ChunkId]) {
    out.extend(ids.iter().flat_map(|id| id.0));
}

fn get_ids(bytes: &[u8]) -> Option<Vec<ChunkId>> {
    let (ids, rest) = bytes.as_chunks::<ID>();
    rest.is_empty()
        .then(|| ids.iter().map(|id| ChunkId(*id)).collect())
}

pub(crate) fn too_long() -> Error {
    Error::new(ErrorKind::InvalidData, Refused("the message is too long"))
}

/// A message that breaks a rule of this protocol. The same request to the same peer gets the
/// same message, so a request that fails with it is not sent again.
#[derive(Debug)]
struct Refused(&'static str);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Refused {}

/// True when this protocol refused the message: see [`Refused`]. Other errors are errors of
/// the stream or of its connection.
pub(crate) fn is_refused(error: &Error) -> bool {
    error.get_ref().is_some_and(|inner| inner.is::<Refused>())
}

/// Bytes of messages since the start.
#[derive(Default)]
pub(crate) struct Traffic {
    pub received: AtomicU64,
    pub sent: AtomicU64,
}

/// Moves messages as plain bytes. One message is one direction of a stream.
#[derive(Clone)]
pub(crate) struct Pipe(pub Arc<Traffic>);

impl Pipe {
    async fn read(
        &self,
        io: &mut (impl AsyncRead + Unpin + Send),
        limit: usize,
    ) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut limited = io.take(limit as u64 + 1);
        let read = limited.read_to_end(&mut bytes).await;
        self.0.received.fetch_add(bytes.len() as u64, Relaxed);
        if read? > limit {
            return Err(too_long());
        }
        Ok(bytes)
    }

    async fn write(&self, io: &mut (impl AsyncWrite + Unpin + Send), bytes: &[u8]) -> Result<()> {
        io.write_all(bytes).await?;
        self.0.sent.fetch_add(bytes.len() as u64, Relaxed);
        Ok(())
    }
}

impl Codec for Pipe {
    type Protocol = StreamProtocol;
    type Request = Vec<u8>;
    type Response = Vec<u8>;

    async fn read_request<T>(&mut self, _: &StreamProtocol, io: &mut T) -> Result<Vec<u8>>
    where
        T: AsyncRead + Unpin + Send,
    {
        self.read(io, MAX_REQUEST).await
    }

    async fn read_response<T>(&mut self, _: &StreamProtocol, io: &mut T) -> Result<Vec<u8>>
    where
        T: AsyncRead + Unpin + Send,
    {
        self.read(io, MAX_ANSWER).await
    }

    async fn write_request<T>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
        request: Vec<u8>,
    ) -> Result<()>
    where
        T: AsyncWrite + Unpin + Send,
    {
        self.write(io, &request).await
    }

    async fn write_response<T>(
        &mut self,
        _: &StreamProtocol,
        io: &mut T,
        answer: Vec<u8>,
    ) -> Result<()>
    where
        T: AsyncWrite + Unpin + Send,
    {
        self.write(io, &answer).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> EntryKey {
        EntryKey::new(Namespace::parse("sccache-plain").unwrap(), vec![0, 255, 7]).unwrap()
    }

    #[test]
    fn messages_come_back_equal() {
        let ids = vec![ChunkId([1; 33]), ChunkId([2; 33])];
        let requests = [
            Request::Hello,
            Request::Bye,
            Request::Find(key()),
            Request::Fetch(ids.clone()),
        ];
        for request in requests {
            let bytes = encode_request(&request, &[9; 32]);
            assert_eq!(decode_request(&bytes), Some((request, [9; 32])));
        }
        let answers = [
            Answer::Hello([3; 32]),
            Answer::Missing,
            Answer::Offer(Offer {
                len: 1 << 40,
                chunks: ids,
            }),
            Answer::Chunks(vec![Bytes::from("one"), Bytes::new(), Bytes::from("three")]),
            Answer::Failed,
        ];
        for answer in answers {
            let bytes = encode_answer(&answer).unwrap();
            assert_eq!(decode_answer(&bytes), Some(answer));
        }
    }

    #[test]
    fn a_message_that_is_cut_or_has_wrong_bytes_is_refused() {
        let find = encode_request(&Request::Find(key()), &[0; 32]);
        for len in 0..34 {
            assert_eq!(decode_request(&find[..len]), None, "{len}");
        }
        let fetch = encode_request(&Request::Fetch(vec![ChunkId([1; 33])]), &[0; 32]);
        assert_eq!(decode_request(&fetch[..fetch.len() - 1]), None);
        let plain: [&[u8]; 6] = [
            b"",
            b"\x09",
            b"\0abc",
            b"\x02abc",
            b"\x03\xff\xff\xff\xffx",
            b"\x03\x01",
        ];
        for plain in plain {
            let bytes = zstd::bulk::compress(plain, 1).unwrap();
            assert_eq!(decode_answer(&bytes), None, "{plain:?}");
        }
        assert_eq!(decode_answer(b"not zstd"), None);
    }

    #[test]
    fn a_small_message_that_gets_huge_is_refused() {
        let bomb = zstd::bulk::compress(&vec![1; MAX_ANSWER + 1], 1).unwrap();
        assert!(bomb.len() < 10_000);
        assert_eq!(decode_answer(&bomb), None);
    }

    /// A peer of an older version reads each request of kind 0 as a hello, whatever comes after
    /// the proof (0.6.0 does too). So a bye is a hello there, and its answer is the same.
    #[test]
    fn a_bye_is_a_hello_with_one_more_byte() {
        let hello = encode_request(&Request::Hello, &[9; 32]);
        let bye = encode_request(&Request::Bye, &[9; 32]);
        assert_eq!(
            (bye.len(), &bye[..hello.len()]),
            (hello.len() + 1, &hello[..])
        );
        let mut later = hello.clone();
        later.extend([BYE, 0]);
        assert_eq!(decode_request(&later), Some((Request::Hello, [9; 32])));
    }

    #[test]
    fn only_a_message_that_breaks_the_protocol_is_refused() {
        assert!(is_refused(&too_long()));
        assert!(!is_refused(&Error::new(ErrorKind::InvalidData, "other")));
        assert!(!is_refused(&Error::from(ErrorKind::ConnectionReset)));
    }
}
