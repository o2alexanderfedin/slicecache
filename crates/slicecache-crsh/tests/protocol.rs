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
