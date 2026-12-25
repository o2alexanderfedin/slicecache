//! The CRSH protocol v1 with no ccache: the frames, the server on a real Unix socket, and the
//! client.

use bytes::Bytes;
use slicecache_crsh::codec::{
    self, Answer, Greeting, Info, Key, ReadError, Request, capability, op, status,
};

/// A runtime for one test.
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(future)
}

/// Deterministic random numbers.
struct XorShift(u64);

impl XorShift {
    fn new(seed: u64) -> Self {
        XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }

    fn text(&mut self, len: usize) -> String {
        let chars = ['a', 'z', ' ', 'é', '€', '😀'];
        (0..len)
            .map(|_| chars[self.below(chars.len() as u64) as usize])
            .collect()
    }
}

fn key(bytes: &[u8]) -> Key {
    Key::new(bytes.to_vec()).unwrap()
}

async fn encode_request(request: &Request) -> Vec<u8> {
    let mut out = Vec::new();
    codec::write_request(&mut out, request).await.unwrap();
    out
}

async fn encode_answer(answer: &Answer) -> Vec<u8> {
    let mut out = Vec::new();
    codec::write_answer(&mut out, answer).await.unwrap();
    out
}

async fn decode_request(mut bytes: &[u8]) -> Result<Option<Request>, ReadError> {
    codec::read_request(&mut bytes, u64::MAX).await
}

async fn decode_answer(op: u8, mut bytes: &[u8]) -> Result<Answer, ReadError> {
    codec::read_answer(&mut bytes, op, u64::MAX).await
}

fn requests() -> Vec<Request> {
    vec![
        Request::Get(key(b"k")),
        Request::Put {
            key: key(&[7; 20]),
            overwrite: true,
            value: Bytes::from_static(b"value"),
        },
        Request::Put {
            key: key(&[0; 255]),
            overwrite: false,
            value: Bytes::new(),
        },
        Request::Remove(key(b"gone")),
        Request::Stop,
        Request::Info,
        Request::Exists(key(&[0xff])),
    ]
}

/// Each operation with each answer that it can get.
fn answers() -> Vec<(u8, Answer)> {
    let info = |n: usize| {
        Answer::Info(Info {
            identity: "slicecache 1".to_owned(),
            diagnostics: (0..n).map(|i| format!("line {i}")).collect(),
        })
    };
    let err = || Answer::Err("no owner".to_owned());
    vec![
        (op::GET, Answer::Value(Bytes::from_static(b"bytes"))),
        (op::GET, Answer::Value(Bytes::new())),
        (op::GET, Answer::Noop),
        (op::GET, err()),
        (op::PUT, Answer::Ok),
        (op::PUT, Answer::Noop),
        (op::PUT, err()),
        (op::REMOVE, Answer::Ok),
        (op::REMOVE, Answer::Noop),
        (op::REMOVE, err()),
        (op::STOP, Answer::Ok),
        (op::EXISTS, Answer::Exists(true)),
        (op::EXISTS, Answer::Exists(false)),
        (op::EXISTS, err()),
        (op::INFO, info(0)),
        (op::INFO, info(1)),
        (op::INFO, info(255)),
    ]
}

#[test]
fn each_request_round_trips() {
    block_on(async {
        for request in requests() {
            let bytes = encode_request(&request).await;
            assert_eq!(bytes[0], request.op());
            let back = decode_request(&bytes).await.unwrap();
            assert_eq!(back, Some(request));
        }
    });
}

#[test]
fn each_answer_round_trips() {
    block_on(async {
        for (op, answer) in answers() {
            let bytes = encode_answer(&answer).await;
            assert_eq!(decode_answer(op, &bytes).await.unwrap(), answer, "op {op}");
        }
    });
}

#[test]
fn answers_have_the_bytes_of_the_spec() {
    block_on(async {
        assert_eq!(encode_answer(&Answer::Ok).await, [status::OK]);
        assert_eq!(encode_answer(&Answer::Noop).await, [status::NOOP]);
        assert_eq!(encode_answer(&Answer::Exists(true)).await, [0, 1]);
        assert_eq!(encode_answer(&Answer::Exists(false)).await, [0, 0]);
        let err = encode_answer(&Answer::Err("ab".to_owned())).await;
        assert_eq!(err, [status::ERR, 2, b'a', b'b']);
        let value = encode_answer(&Answer::Value(Bytes::from_static(b"xyz"))).await;
        let mut wanted = vec![status::OK];
        wanted.extend_from_slice(&3u64.to_ne_bytes());
        wanted.extend_from_slice(b"xyz");
        assert_eq!(value, wanted);
        let info = Answer::Info(Info {
            identity: "id".to_owned(),
            diagnostics: vec!["d".to_owned()],
        });
        // No status byte.
        assert_eq!(encode_answer(&info).await, [2, b'i', b'd', 1, 1, b'd']);
    });
}

#[test]
fn a_greeting_round_trips_with_0_to_255_capabilities() {
    block_on(async {
        for count in [0usize, 1, 3, 255] {
            let greeting = Greeting {
                version: codec::VERSION,
                capabilities: (0..count).map(|c| c as u8).collect(),
            };
            let mut bytes = Vec::new();
            codec::write_greeting(&mut bytes, &greeting).await.unwrap();
            assert_eq!(bytes.len(), 2 + count);
            let back = codec::read_greeting(&mut bytes.as_slice()).await.unwrap();
            assert_eq!(back, greeting);
        }
        let ours = Greeting {
            version: 1,
            capabilities: vec![
                capability::GET_PUT_REMOVE,
                capability::INFO,
                capability::EXISTS,
            ],
        };
        let mut bytes = Vec::new();
        codec::write_greeting(&mut bytes, &ours).await.unwrap();
        assert_eq!(bytes, [1, 3, 0, 1, 2]);
    });
}

#[test]
fn lengths_are_in_host_byte_order() {
    block_on(async {
        let len: u64 = 0x0102_0304_0506_0708;
        let mut frame = vec![op::PUT, 1, b'k', 1];
        frame.extend_from_slice(&len.to_ne_bytes());
        let read = codec::read_request(&mut frame.as_slice(), 10).await;
        match read {
            Err(ReadError::TooLarge { len: got, limit }) => assert_eq!((got, limit), (len, 10)),
            other => panic!("{other:?}"),
        }
        let put = Request::Put {
            key: key(b"k"),
            overwrite: true,
            value: Bytes::from_static(b"12345"),
        };
        let bytes = encode_request(&put).await;
        assert_eq!(bytes[4..12], 5u64.to_ne_bytes());
    });
}

#[test]
fn keys_have_1_to_255_bytes() {
    for len in [1, 254, 255] {
        assert_eq!(Key::new(vec![9; len]).unwrap().as_bytes().len(), len);
    }
    assert!(Key::new(vec![9; 256]).is_err());
    assert!(Key::new(Vec::new()).is_err());
}

#[test]
fn a_long_message_is_cut_at_a_char_boundary() {
    block_on(async {
        let text = "é".repeat(300); // 600 bytes
        let bytes = encode_answer(&Answer::Err(text)).await;
        let len = usize::from(bytes[1]);
        assert_eq!(len, 254, "255 would cut a char");
        assert_eq!(bytes.len(), 2 + len);
        let back = decode_answer(op::GET, &bytes).await.unwrap();
        assert_eq!(back, Answer::Err("é".repeat(127)));
    });
}

#[test]
fn a_value_over_the_limit_is_refused_before_it_is_read() {
    block_on(async {
        let put = Request::Put {
            key: key(b"k"),
            overwrite: true,
            value: Bytes::from(vec![1; 100]),
        };
        let bytes = encode_request(&put).await;
        let read = codec::read_request(&mut bytes.as_slice(), 99).await;
        assert!(
            matches!(read, Err(ReadError::TooLarge { len: 100, .. })),
            "{read:?}"
        );
        // The header alone: the value never came.
        let read = codec::read_request(&mut &bytes[..12], 99).await;
        assert!(matches!(read, Err(ReadError::TooLarge { .. })), "{read:?}");
        let answer = encode_answer(&Answer::Value(Bytes::from(vec![1; 100]))).await;
        let read = codec::read_answer(&mut answer.as_slice(), op::GET, 99).await;
        assert!(matches!(read, Err(ReadError::TooLarge { .. })), "{read:?}");
    });
}

#[test]
fn an_unknown_op_or_status_is_an_error() {
    block_on(async {
        let read = decode_request(&[0x07]).await;
        assert!(matches!(read, Err(ReadError::UnknownOp(0x07))), "{read:?}");
        let read = decode_answer(op::GET, &[0x09]).await;
        assert!(
            matches!(read, Err(ReadError::UnknownStatus(0x09))),
            "{read:?}"
        );
    });
}

#[test]
fn every_truncated_frame_is_an_error_and_never_a_panic() {
    block_on(async {
        for request in requests() {
            let bytes = encode_request(&request).await;
            assert_eq!(decode_request(&[]).await.unwrap(), None, "a clean end");
            for cut in 1..bytes.len() {
                let read = decode_request(&bytes[..cut]).await;
                assert!(
                    matches!(read, Err(ReadError::Truncated)),
                    "{request:?} at {cut}"
                );
            }
        }
        for (op, answer) in answers() {
            let bytes = encode_answer(&answer).await;
            for cut in 0..bytes.len() {
                let read = decode_answer(op, &bytes[..cut]).await;
                assert!(
                    matches!(read, Err(ReadError::Truncated)),
                    "{answer:?} at {cut}"
                );
            }
        }
        let mut greeting = Vec::new();
        let ours = Greeting {
            version: 1,
            capabilities: vec![0, 1, 2],
        };
        codec::write_greeting(&mut greeting, &ours).await.unwrap();
        for cut in 0..greeting.len() {
            let read = codec::read_greeting(&mut &greeting[..cut]).await;
            assert!(matches!(read, Err(ReadError::Truncated)), "at {cut}");
        }
    });
}

#[test]
fn random_frames_survive_encode_then_decode() {
    block_on(async {
        for seed in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] {
            let mut random = XorShift::new(seed);
            for _ in 0..1000 {
                let key_len = 1 + random.below(255) as usize;
                let key = Key::new(random.bytes(key_len)).unwrap();
                let value_len = random.below(300) as usize;
                let value = Bytes::from(random.bytes(value_len));
                let (request, op, answer) = match random.below(6) {
                    0 => (Request::Get(key), op::GET, Answer::Value(value)),
                    1 => {
                        let overwrite = random.below(2) == 1;
                        let request = Request::Put {
                            key,
                            overwrite,
                            value,
                        };
                        (request, op::PUT, Answer::Noop)
                    }
                    2 => {
                        let text_len = random.below(200) as usize;
                        let text = random.text(text_len);
                        (Request::Remove(key), op::REMOVE, Answer::Err(text))
                    }
                    3 => (Request::Stop, op::STOP, Answer::Ok),
                    4 => {
                        let count = random.below(256) as usize;
                        let diagnostics = (0..count).map(|_| random.text(20)).collect();
                        let info = Info {
                            identity: random.text(30),
                            diagnostics,
                        };
                        (Request::Info, op::INFO, Answer::Info(info))
                    }
                    _ => {
                        let found = random.below(2) == 1;
                        (Request::Exists(key), op::EXISTS, Answer::Exists(found))
                    }
                };
                let bytes = encode_request(&request).await;
                assert_eq!(decode_request(&bytes).await.unwrap(), Some(request));
                let bytes = encode_answer(&answer).await;
                let back = decode_answer(op, &bytes).await.unwrap();
                // Messages may be cut, so compare the encoded forms.
                assert_eq!(encode_answer(&back).await, bytes);
            }
        }
    });
}

// The server, over a real Unix socket, with bytes written by hand.

mod server {
    use super::block_on;
    use async_trait::async_trait;
    use bytes::Bytes;
    use futures_util::StreamExt;
    use slicecache_api::{BodyStream, Cache, EntryKey, Hit, Stats};
    use slicecache_crsh::codec::{op, status};
    use slicecache_crsh::{Backend, CacheBackend, Ended, Fault, Info, Server, StopMode};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{UnixListener, UnixStream};
    use tokio::sync::Notify;
    use tokio::task::JoinHandle;

    /// Keeps values, removes them, and says if a key is there.
    #[derive(Default)]
    pub struct MapBackend(pub Mutex<HashMap<Vec<u8>, Bytes>>);

    #[async_trait]
    impl Backend for MapBackend {
        async fn get(&self, key: &[u8]) -> Result<Option<Bytes>, Fault> {
            Ok(self.0.lock().unwrap().get(key).cloned())
        }

        async fn put(&self, key: &[u8], value: Bytes, overwrite: bool) -> Result<bool, Fault> {
            let mut map = self.0.lock().unwrap();
            if !overwrite && map.contains_key(key) {
                return Ok(false);
            }
            map.insert(key.to_vec(), value);
            Ok(true)
        }

        async fn remove(&self, key: &[u8]) -> Result<bool, Fault> {
            Ok(self.0.lock().unwrap().remove(key).is_some())
        }
    }

    /// Each call is a fault.
    struct FaultBackend;

    #[async_trait]
    impl Backend for FaultBackend {
        async fn get(&self, _: &[u8]) -> Result<Option<Bytes>, Fault> {
            Err(Fault::new("x".repeat(400)))
        }

        async fn put(&self, _: &[u8], _: Bytes, _: bool) -> Result<bool, Fault> {
            Err(Fault::new("store fault"))
        }

        async fn remove(&self, _: &[u8]) -> Result<bool, Fault> {
            Err(Fault::new("store fault"))
        }
    }

    /// A put waits until the test releases it. A get answers at once.
    #[derive(Default)]
    struct HeldBackend {
        release: Notify,
        held: Notify,
    }

    #[async_trait]
    impl Backend for HeldBackend {
        async fn get(&self, _: &[u8]) -> Result<Option<Bytes>, Fault> {
            Ok(Some(Bytes::from_static(b"free")))
        }

        async fn put(&self, _: &[u8], _: Bytes, _: bool) -> Result<bool, Fault> {
            self.held.notify_one();
            self.release.notified().await;
            Ok(true)
        }

        async fn remove(&self, _: &[u8]) -> Result<bool, Fault> {
            Ok(false)
        }
    }

    /// A cache in memory that keeps the pieces of each put.
    #[derive(Default)]
    struct MemCache(Mutex<HashMap<EntryKey, Vec<Bytes>>>);

    #[async_trait]
    impl Cache for MemCache {
        async fn get(&self, key: &EntryKey) -> Option<Hit> {
            let pieces = self.0.lock().unwrap().get(key)?.clone();
            let len = pieces.iter().map(|p| p.len() as u64).sum();
            let body: BodyStream = futures_util::stream::iter(pieces.into_iter().map(Ok)).boxed();
            Some(Hit { len, body })
        }

        async fn put(
            &self,
            key: &EntryKey,
            _len: Option<u64>,
            body: BodyStream,
        ) -> slicecache_api::Result<()> {
            let pieces: Vec<_> = body.map(|piece| piece.unwrap()).collect().await;
            self.0.lock().unwrap().insert(key.clone(), pieces);
            Ok(())
        }

        async fn stats(&self) -> slicecache_api::Result<Stats> {
            Ok(Stats::default())
        }
    }

    /// A server on a socket in a temp folder.
    pub struct Running {
        _folder: TempDir,
        pub path: PathBuf,
        pub served: JoinHandle<std::io::Result<Ended>>,
    }

    pub fn start(backend: Arc<dyn Backend>, max_value: u64, mode: StopMode) -> Running {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("s.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = Server::new(backend, max_value, mode);
        let served = tokio::spawn(server.serve(listener, Box::pin(std::future::pending())));
        Running {
            _folder: folder,
            path,
            served,
        }
    }

    /// Connect and read the greeting.
    pub async fn connect(path: &PathBuf) -> (UnixStream, Vec<u8>) {
        let mut stream = UnixStream::connect(path).await.unwrap();
        let mut head = [0; 2];
        stream.read_exact(&mut head).await.unwrap();
        let mut caps = vec![0; usize::from(head[1])];
        stream.read_exact(&mut caps).await.unwrap();
        let mut greeting = head.to_vec();
        greeting.extend(caps);
        (stream, greeting)
    }

    fn get(key: &[u8]) -> Vec<u8> {
        let mut frame = vec![op::GET, key.len() as u8];
        frame.extend_from_slice(key);
        frame
    }

    fn exists(key: &[u8]) -> Vec<u8> {
        let mut frame = get(key);
        frame[0] = op::EXISTS;
        frame
    }

    fn remove(key: &[u8]) -> Vec<u8> {
        let mut frame = get(key);
        frame[0] = op::REMOVE;
        frame
    }

    fn put(key: &[u8], flags: u8, value: &[u8]) -> Vec<u8> {
        let mut frame = vec![op::PUT, key.len() as u8];
        frame.extend_from_slice(key);
        frame.push(flags);
        frame.extend_from_slice(&(value.len() as u64).to_ne_bytes());
        frame.extend_from_slice(value);
        frame
    }

    pub async fn read_n(stream: &mut UnixStream, n: usize) -> Vec<u8> {
        let mut bytes = vec![0; n];
        stream.read_exact(&mut bytes).await.unwrap();
        bytes
    }

    /// ok, the length and the value of a get.
    async fn read_value(stream: &mut UnixStream) -> Vec<u8> {
        assert_eq!(read_n(stream, 1).await, [status::OK]);
        let len = u64::from_ne_bytes(read_n(stream, 8).await.try_into().unwrap());
        read_n(stream, len as usize).await
    }

    /// err and its message.
    async fn read_err(stream: &mut UnixStream) -> String {
        assert_eq!(read_n(stream, 1).await, [status::ERR]);
        let len = read_n(stream, 1).await[0];
        String::from_utf8(read_n(stream, usize::from(len)).await).unwrap()
    }

    /// The server closed the connection.
    async fn closed(stream: &mut UnixStream) -> bool {
        let mut byte = [0];
        matches!(stream.read(&mut byte).await, Ok(0) | Err(_))
    }

    async fn call(stream: &mut UnixStream, frame: &[u8]) {
        stream.write_all(frame).await.unwrap();
    }

    fn map() -> Arc<MapBackend> {
        Arc::new(MapBackend::default())
    }

    #[test]
    fn the_greeting_lists_get_put_remove_info_and_exists() {
        block_on(async {
            let server = start(map(), 1 << 20, StopMode::CloseConnection);
            let (_stream, greeting) = connect(&server.path).await;
            assert_eq!(greeting, [1, 3, 0, 1, 2]);
        });
    }

    #[test]
    fn get_answers_the_value_a_miss_is_noop_and_a_fault_is_err() {
        block_on(async {
            let backend = map();
            backend
                .0
                .lock()
                .unwrap()
                .insert(b"k".to_vec(), Bytes::from_static(b"v1"));
            let server = start(backend, 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &get(b"k")).await;
            assert_eq!(read_value(&mut s).await, b"v1");
            call(&mut s, &get(b"absent")).await;
            assert_eq!(
                read_n(&mut s, 1).await,
                [status::NOOP],
                "never ok with 0 bytes"
            );

            let server = start(Arc::new(FaultBackend), 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &get(b"k")).await;
            assert_eq!(read_err(&mut s).await, "x".repeat(255));
        });
    }

    #[test]
    fn put_replaces_and_overwrite_0_keeps_a_present_value() {
        block_on(async {
            let server = start(map(), 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &put(b"k", 1, b"first")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::OK]);
            call(&mut s, &put(b"k", 1, b"second")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::OK]);
            call(&mut s, &get(b"k")).await;
            assert_eq!(read_value(&mut s).await, b"second");
            call(&mut s, &put(b"k", 0, b"third")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::NOOP]);
            call(&mut s, &get(b"k")).await;
            assert_eq!(read_value(&mut s).await, b"second");
            call(&mut s, &put(b"new", 0, b"x")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::OK]);
        });
    }

    #[test]
    fn a_put_over_the_limit_is_err_and_the_connection_closes() {
        block_on(async {
            let backend = map();
            let server = start(backend.clone(), 10, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            // The header only: the client sends no byte of the value.
            let frame = put(b"k", 1, &[0; 11]);
            call(&mut s, &frame[..frame.len() - 11]).await;
            assert!(read_err(&mut s).await.contains("limit"));
            assert!(closed(&mut s).await);
            assert!(backend.0.lock().unwrap().is_empty());
        });
    }

    #[test]
    fn an_empty_key_is_err_and_the_connection_goes_on() {
        block_on(async {
            let server = start(map(), 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            for frame in [get(b""), put(b"", 1, b"v"), remove(b""), exists(b"")] {
                call(&mut s, &frame).await;
                assert!(read_err(&mut s).await.contains("key"));
            }
            call(&mut s, &get(b"k")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::NOOP]);
        });
    }

    #[test]
    fn remove_is_ok_then_noop_and_noop_on_the_cache_adapter() {
        block_on(async {
            let backend = map();
            backend
                .0
                .lock()
                .unwrap()
                .insert(b"k".to_vec(), Bytes::from_static(b"v"));
            let server = start(backend, 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &remove(b"k")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::OK]);
            call(&mut s, &remove(b"k")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::NOOP]);

            let cache = Arc::new(CacheBackend::new(Arc::new(MemCache::default())));
            let server = start(cache, 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &put(b"k", 1, b"v")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::OK]);
            call(&mut s, &remove(b"k")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::NOOP]);
        });
    }

    #[test]
    fn exists_answers_a_bool_or_err() {
        block_on(async {
            let backend = map();
            backend
                .0
                .lock()
                .unwrap()
                .insert(b"k".to_vec(), Bytes::from_static(b"v"));
            let server = start(backend, 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &exists(b"k")).await;
            assert_eq!(read_n(&mut s, 2).await, [status::OK, 1]);
            call(&mut s, &exists(b"absent")).await;
            assert_eq!(read_n(&mut s, 2).await, [status::OK, 0]);

            let server = start(Arc::new(FaultBackend), 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &exists(b"k")).await;
            assert_eq!(read_err(&mut s).await.len(), 255);
        });
    }

    #[test]
    fn info_answers_identity_and_lines_with_no_status_byte() {
        struct WithInfo;

        #[async_trait]
        impl Backend for WithInfo {
            async fn get(&self, _: &[u8]) -> Result<Option<Bytes>, Fault> {
                Ok(None)
            }
            async fn put(&self, _: &[u8], _: Bytes, _: bool) -> Result<bool, Fault> {
                Ok(true)
            }
            async fn remove(&self, _: &[u8]) -> Result<bool, Fault> {
                Ok(false)
            }
            async fn info(&self) -> Info {
                Info {
                    identity: "id".to_owned(),
                    diagnostics: vec!["a".to_owned(), "bc".to_owned()],
                }
            }
        }

        block_on(async {
            let server = start(Arc::new(WithInfo), 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &[op::INFO]).await;
            let wanted = [2, b'i', b'd', 2, 1, b'a', 2, b'b', b'c'];
            assert_eq!(read_n(&mut s, wanted.len()).await, wanted);
            // The adapter of the cache names slicecache.
            let cache = Arc::new(CacheBackend::new(Arc::new(MemCache::default())));
            let server = start(cache, 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &[op::INFO]).await;
            let len = read_n(&mut s, 1).await[0];
            let identity = String::from_utf8(read_n(&mut s, usize::from(len)).await).unwrap();
            assert!(identity.starts_with("slicecache "), "{identity}");
        });
    }

    #[test]
    fn stop_ends_a_helper_and_only_the_connection_of_an_owner() {
        block_on(async {
            let server = start(map(), 1 << 20, StopMode::EndServing);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &[op::STOP]).await;
            assert_eq!(read_n(&mut s, 1).await, [status::OK]);
            assert_eq!(server.served.await.unwrap().unwrap(), Ended::Stopped);

            let server = start(map(), 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &[op::STOP]).await;
            assert_eq!(read_n(&mut s, 1).await, [status::OK]);
            assert!(closed(&mut s).await);
            let (_s, greeting) = connect(&server.path).await;
            assert_eq!(greeting, [1, 3, 0, 1, 2]);
            assert!(!server.served.is_finished());
        });
    }

    #[test]
    fn an_unknown_op_is_err_then_close_and_cut_frames_only_close() {
        block_on(async {
            let server = start(map(), 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &[0x07]).await;
            assert!(read_err(&mut s).await.contains("0x07"));
            assert!(closed(&mut s).await);
            for frame in [get(b"key"), put(b"key", 1, b"value"), exists(b"key")] {
                for cut in 1..frame.len() {
                    let (mut s, _) = connect(&server.path).await;
                    call(&mut s, &frame[..cut]).await;
                    s.shutdown().await.unwrap();
                    assert!(closed(&mut s).await, "{frame:?} cut at {cut}");
                }
            }
            // The server still serves.
            let (mut s, _) = connect(&server.path).await;
            call(&mut s, &get(b"key")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::NOOP]);
        });
    }

    #[test]
    fn a_held_put_does_not_hold_a_get_on_another_connection() {
        block_on(async {
            let backend = Arc::new(HeldBackend::default());
            let server = start(backend.clone(), 1 << 20, StopMode::CloseConnection);
            let (mut slow, _) = connect(&server.path).await;
            call(&mut slow, &put(b"k", 1, b"v")).await;
            backend.held.notified().await;
            let (mut fast, _) = connect(&server.path).await;
            call(&mut fast, &get(b"k")).await;
            assert_eq!(read_value(&mut fast).await, b"free");
            backend.release.notify_one();
            assert_eq!(read_n(&mut slow, 1).await, [status::OK]);
        });
    }

    #[test]
    fn twelve_connections_at_once_each_get_their_own_answers() {
        block_on(async {
            let server = start(map(), 1 << 20, StopMode::CloseConnection);
            let tasks: Vec<_> = (0..12u8)
                .map(|i| {
                    let path = server.path.clone();
                    tokio::spawn(async move {
                        let (mut s, _) = connect(&path).await;
                        let value = vec![i; 1000 + usize::from(i)];
                        call(&mut s, &put(&[i], 1, &value)).await;
                        assert_eq!(read_n(&mut s, 1).await, [status::OK]);
                        call(&mut s, &get(&[i])).await;
                        assert_eq!(read_value(&mut s).await, value);
                    })
                })
                .collect();
            for task in tasks {
                task.await.unwrap();
            }
        });
    }

    #[test]
    fn the_cache_adapter_stores_hex_keys_in_pieces_in_the_ccache_namespace() {
        block_on(async {
            let mem = Arc::new(MemCache::default());
            let cache = Arc::new(CacheBackend::new(mem.clone()));
            let server = start(cache, 1 << 20, StopMode::CloseConnection);
            let (mut s, _) = connect(&server.path).await;
            let value: Vec<u8> = (0..600 * 1024).map(|i| i as u8).collect();
            call(&mut s, &put(&[0xab, 0x01], 1, &value)).await;
            assert_eq!(read_n(&mut s, 1).await, [status::OK]);
            {
                let entries = mem.0.lock().unwrap();
                let (key, pieces) = entries.iter().next().unwrap();
                assert_eq!(key.namespace().as_str(), "ccache");
                assert_eq!(key.key(), b"ab01");
                let lens: Vec<_> = pieces.iter().map(|p| p.len()).collect();
                assert_eq!(lens, [256 * 1024, 256 * 1024, 88 * 1024]);
            }
            call(&mut s, &get(&[0xab, 0x01])).await;
            assert_eq!(read_value(&mut s).await, value);
            call(&mut s, &put(&[0xab, 0x01], 0, b"other")).await;
            assert_eq!(read_n(&mut s, 1).await, [status::NOOP]);
            call(&mut s, &exists(&[0xab, 0x01])).await;
            assert_eq!(read_n(&mut s, 2).await, [status::OK, 1]);
            call(&mut s, &exists(&[0xab])).await;
            assert_eq!(read_n(&mut s, 2).await, [status::OK, 0]);
        });
    }
}

// The client, against the server and against fake servers that write bytes by hand.

mod client {
    use super::block_on;
    use super::server::{MapBackend, start};
    use bytes::Bytes;
    use slicecache_crsh::{Client, ClientError, Key, StopMode};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{UnixListener, UnixStream};
    use tokio::task::JoinHandle;

    fn key(bytes: &[u8]) -> Key {
        Key::new(bytes.to_vec()).unwrap()
    }

    /// A fake server: it sends `greeting`, then runs `then` on the connection.
    fn fake<F, Fut>(greeting: &'static [u8], then: F) -> (TempDir, PathBuf, JoinHandle<()>)
    where
        F: FnOnce(UnixStream) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send,
    {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fake.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            stream.write_all(greeting).await.unwrap();
            then(stream).await;
        });
        (folder, path, task)
    }

    async fn connect(path: &Path) -> Result<Client, ClientError> {
        Client::connect(path, 1 << 20).await
    }

    #[test]
    fn connect_refuses_another_version_or_a_greeting_without_0x00() {
        block_on(async {
            for greeting in [&[2u8, 1, 0][..], &[1, 2, 1, 2][..], &[1, 0][..]] {
                let greeting: &'static [u8] = Box::leak(greeting.to_vec().into_boxed_slice());
                let (_folder, path, _task) = fake(greeting, |_| async {});
                let refused = connect(&path).await;
                assert!(
                    matches!(refused, Err(ClientError::Protocol(_))),
                    "{greeting:?}"
                );
            }
        });
    }

    #[test]
    fn exists_and_info_are_refused_locally_when_the_server_does_not_list_them() {
        block_on(async {
            let (_folder, path, task) = fake(&[1, 1, 0], |mut stream| async move {
                let mut got = Vec::new();
                stream.read_to_end(&mut got).await.unwrap();
                assert!(got.is_empty(), "nothing is sent: {got:?}");
            });
            let mut client = connect(&path).await.unwrap();
            assert_eq!(client.capabilities(), [0]);
            let exists = client.exists(&key(b"k")).await;
            assert!(
                matches!(exists, Err(ClientError::Unsupported(_))),
                "{exists:?}"
            );
            let info = client.info().await;
            assert!(matches!(info, Err(ClientError::Unsupported(_))), "{info:?}");
            drop(client);
            task.await.unwrap();
        });
    }

    #[test]
    fn an_answer_cut_by_the_server_is_an_io_error_and_never_a_value() {
        block_on(async {
            let (_folder, path, _task) = fake(&[1, 1, 0], |mut stream| async move {
                let mut request = [0; 3];
                stream.read_exact(&mut request).await.unwrap();
                let mut answer = vec![0];
                answer.extend_from_slice(&10u64.to_ne_bytes());
                answer.extend_from_slice(b"abc");
                stream.write_all(&answer).await.unwrap();
            });
            let mut client = connect(&path).await.unwrap();
            let got = client.get(&key(b"k")).await;
            assert!(matches!(got, Err(ClientError::Io(_))), "{got:?}");
        });
    }

    #[test]
    fn an_answer_over_the_limit_is_an_error_and_is_not_read() {
        block_on(async {
            let backend = Arc::new(MapBackend::default());
            let big = Bytes::from(vec![1; 2000]);
            backend.0.lock().unwrap().insert(b"big".to_vec(), big);
            let server = start(backend, 1 << 20, StopMode::CloseConnection);
            let mut client = Client::connect(&server.path, 1000).await.unwrap();
            let got = client.get(&key(b"big")).await;
            assert!(matches!(got, Err(ClientError::Protocol(_))), "{got:?}");
        });
    }

    #[test]
    fn every_operation_round_trips_against_the_server() {
        block_on(async {
            let server = start(
                Arc::new(MapBackend::default()),
                1 << 20,
                StopMode::EndServing,
            );
            let mut client = connect(&server.path).await.unwrap();
            assert_eq!(client.capabilities(), [0, 1, 2]);
            let k = key(b"k");
            assert_eq!(client.get(&k).await.unwrap(), None);
            assert!(!client.exists(&k).await.unwrap());
            let value = Bytes::from_static(b"value");
            assert!(client.put(&k, value.clone(), true).await.unwrap());
            assert!(
                !client
                    .put(&k, Bytes::from_static(b"x"), false)
                    .await
                    .unwrap()
            );
            assert_eq!(client.get(&k).await.unwrap(), Some(value));
            assert!(client.exists(&k).await.unwrap());
            let info = client.info().await.unwrap();
            assert!(info.identity.starts_with("slicecache-crsh "), "{info:?}");
            assert!(client.remove(&k).await.unwrap());
            assert!(!client.remove(&k).await.unwrap());
            client.stop().await.unwrap();
            let ended = server.served.await.unwrap().unwrap();
            assert_eq!(ended, slicecache_crsh::Ended::Stopped);
        });
    }

    #[test]
    fn an_err_answer_is_refused_with_its_text() {
        block_on(async {
            let (_folder, path, _task) = fake(&[1, 1, 0], |mut stream| async move {
                let mut request = [0; 3];
                stream.read_exact(&mut request).await.unwrap();
                stream
                    .write_all(&[2, 4, b'n', b'o', b'p', b'e'])
                    .await
                    .unwrap();
                let mut rest = Vec::new();
                let _ = stream.read_to_end(&mut rest).await;
            });
            let mut client = connect(&path).await.unwrap();
            let got = client.get(&key(b"k")).await;
            assert!(
                matches!(&got, Err(ClientError::Refused(text)) if text == "nope"),
                "{got:?}"
            );
        });
    }
}
