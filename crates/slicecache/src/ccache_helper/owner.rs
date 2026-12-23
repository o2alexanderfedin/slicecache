//! The backend of the helper: it forwards each request to the process that owns the store,
//! within a deadline below the 10 s that ccache waits, and starts that process when nobody
//! answers.

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt;
    use slicecache_core::VirtualClock;
    use slicecache_crsh::{Server, StopMode};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use tokio::sync::{Notify, Semaphore};

    const MS: Duration = Duration::from_millis(1);

    /// A fake store owner: a map, a count of the requests, and a get or put that can wait
    /// forever or fail.
    #[derive(Default)]
    struct FakeOwner {
        map: Mutex<HashMap<Vec<u8>, Bytes>>,
        hang: AtomicBool,
        fail: bool,
        requests: AtomicUsize,
        got: Notify,
    }

    impl FakeOwner {
        async fn request(&self) -> Result<(), Fault> {
            self.requests.fetch_add(1, Ordering::SeqCst);
            self.got.notify_one();
            if self.hang.load(Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            match self.fail {
                true => Err(Fault::new("the owner fails")),
                false => Ok(()),
            }
        }

        fn requests(&self) -> usize {
            self.requests.load(Ordering::SeqCst)
        }
    }

    #[async_trait]
    impl Backend for FakeOwner {
        async fn get(&self, key: &[u8]) -> Result<Option<Bytes>, Fault> {
            self.request().await?;
            Ok(self.map.lock().unwrap().get(key).cloned())
        }

        async fn put(&self, key: &[u8], value: Bytes, overwrite: bool) -> Result<bool, Fault> {
            self.request().await?;
            let mut map = self.map.lock().unwrap();
            if !overwrite && map.contains_key(key) {
                return Ok(false);
            }
            map.insert(key.to_vec(), value);
            Ok(true)
        }

        async fn remove(&self, key: &[u8]) -> Result<bool, Fault> {
            self.request().await?;
            Ok(self.map.lock().unwrap().remove(key).is_some())
        }
    }

    fn serve(path: &Path, owner: Arc<FakeOwner>) {
        let listener = tokio::net::UnixListener::bind(path).unwrap();
        let server = Server::new(owner, 1 << 20, StopMode::CloseConnection);
        tokio::spawn(server.serve(listener, std::future::pending().boxed()));
    }

    /// Counts its calls. Each start waits for a permit of `gate`, then binds `owner` (ok) or
    /// gives an error (no owner).
    struct FakeStarter {
        calls: AtomicUsize,
        gate: Arc<Semaphore>,
        path: PathBuf,
        owner: Option<Arc<FakeOwner>>,
    }

    impl FakeStarter {
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl Starter for FakeStarter {
        fn start(&self) -> BoxFuture<'static, Result<(), String>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let (gate, path, owner) = (self.gate.clone(), self.path.clone(), self.owner.clone());
            async move {
                gate.acquire().await.unwrap().forget();
                match owner {
                    Some(owner) => Ok(serve(&path, owner)),
                    None => Err("no sccache next to the helper".to_owned()),
                }
            }
            .boxed()
        }
    }

    struct Test {
        _folder: tempfile::TempDir,
        path: PathBuf,
        clock: Arc<VirtualClock>,
        starter: Arc<FakeStarter>,
        log: Arc<Mutex<Vec<String>>>,
        backend: Arc<OwnerBackend>,
    }

    /// A backend for the owner socket of a temp folder. `owner` is what a start binds.
    fn test(owner: Option<Arc<FakeOwner>>) -> Test {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("owner.crsh");
        let clock = VirtualClock::new();
        let gate = Arc::new(Semaphore::new(0));
        let starter = Arc::new(FakeStarter {
            calls: AtomicUsize::new(0),
            gate,
            path: path.clone(),
            owner,
        });
        let log = Arc::new(Mutex::new(Vec::new()));
        let lines = log.clone();
        let backend = Arc::new(OwnerBackend::new(
            Ok(path.clone()),
            PathBuf::from("/c/config.toml"),
            1 << 20,
            clock.clone(),
            starter.clone(),
            Arc::new(move |line: &str| lines.lock().unwrap().push(line.to_owned())),
        ));
        Test {
            _folder: folder,
            path,
            clock,
            starter,
            log,
            backend,
        }
    }

    /// Let the other tasks of this thread run.
    async fn settle() {
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
    }

    fn pool(backend: &OwnerBackend) -> usize {
        backend.state.lock().unwrap().pool.len()
    }

    #[tokio::test]
    async fn requests_go_to_the_owner_and_a_noop_stays_a_noop() {
        let t = test(None);
        let owner = Arc::new(FakeOwner::default());
        serve(&t.path, owner.clone());
        let b = &t.backend;
        let value = Bytes::from_static(b"value");
        assert_eq!(b.put(b"k", value.clone(), false).await, Ok(true));
        assert_eq!(b.get(b"k").await, Ok(Some(value.clone())));
        assert_eq!(b.exists(b"k").await, Ok(true));
        assert_eq!(b.put(b"k", value, false).await, Ok(false), "noop");
        assert_eq!(b.remove(b"k").await, Ok(true));
        assert_eq!(b.get(b"k").await, Ok(None));
        assert_eq!(b.remove(b"k").await, Ok(false));
        assert_eq!(owner.requests(), 7);
        assert_eq!(t.starter.calls(), 0);
        assert_eq!(pool(b), 1, "one connection, used again each time");

        let t = test(None);
        serve(
            &t.path,
            Arc::new(FakeOwner {
                fail: true,
                ..FakeOwner::default()
            }),
        );
        assert_eq!(
            t.backend.get(b"k").await,
            Err(Fault::new("the owner fails"))
        );
        assert_eq!(
            pool(&t.backend),
            1,
            "an err of the owner is no fault of the link"
        );
    }

    #[tokio::test]
    async fn a_get_ends_at_its_deadline_and_a_put_at_its_own() {
        for put in [false, true] {
            let t = test(None);
            let owner = Arc::new(FakeOwner::default());
            owner.hang.store(true, Ordering::SeqCst);
            serve(&t.path, owner.clone());
            let b = t.backend.clone();
            let request = tokio::spawn(async move {
                match put {
                    true => b
                        .put(b"k", Bytes::from_static(b"v"), true)
                        .await
                        .map(|_| ()),
                    false => b.get(b"k").await.map(|_| ()),
                }
            });
            owner.got.notified().await;
            let deadline = if put { PUT_DEADLINE } else { GET_DEADLINE };
            t.clock.advance(deadline - MS);
            settle().await;
            assert!(!request.is_finished(), "put {put}: not before the deadline");
            t.clock.advance(MS);
            let answer = request.await.unwrap();
            assert!(answer.is_err(), "put {put}: {answer:?}");
            assert_eq!(
                pool(&t.backend),
                0,
                "the connection with the fault is dropped"
            );
        }
    }

    #[tokio::test]
    async fn after_a_timeout_requests_answer_err_at_once_for_a_while() {
        let t = test(None);
        let owner = Arc::new(FakeOwner::default());
        serve(&t.path, owner.clone());
        assert_eq!(t.backend.get(b"k").await, Ok(None));
        assert_eq!(pool(&t.backend), 1);
        owner.hang.store(true, Ordering::SeqCst);
        let b = t.backend.clone();
        let request = tokio::spawn(async move { b.get(b"k").await });
        owner.got.notified().await;
        t.clock.advance(GET_DEADLINE);
        assert!(request.await.unwrap().is_err());
        assert_eq!(
            t.log.lock().unwrap().len(),
            1,
            "{:?}",
            t.log.lock().unwrap()
        );

        // At once, with no request to the owner.
        for _ in 0..3 {
            let answer = t.backend.get(b"k").now_or_never().expect("at once");
            assert!(answer.is_err());
        }
        t.clock.advance(FAULT_MEMORY - MS);
        assert!(
            t.backend
                .get(b"k")
                .now_or_never()
                .expect("at once")
                .is_err()
        );
        assert_eq!(owner.requests(), 2);
        assert_eq!(t.log.lock().unwrap().len(), 1, "one line per fault");

        t.clock.advance(MS);
        owner.hang.store(false, Ordering::SeqCst);
        assert_eq!(
            t.backend.get(b"k").await,
            Ok(None),
            "the owner is tried again"
        );
        assert_eq!(owner.requests(), 3);
    }

    /// Wait until `n` requests wait for the start in progress.
    async fn waiting(backend: &OwnerBackend, n: usize) {
        for _ in 0..100_000 {
            let start = backend.start.lock().unwrap().clone();
            if start.and_then(|start| start.strong_count()) == Some(n + 2) {
                return;
            }
            tokio::task::yield_now().await;
        }
        panic!("{n} requests do not wait for the start");
    }

    #[tokio::test]
    async fn with_no_owner_many_requests_cause_one_start() {
        let t = test(Some(Arc::new(FakeOwner::default())));
        let requests: Vec<_> = (0..8)
            .map(|_| {
                let b = t.backend.clone();
                tokio::spawn(async move { b.get(b"k").await })
            })
            .collect();
        waiting(&t.backend, 8).await;
        t.starter.gate.add_permits(1);
        for request in requests {
            assert_eq!(request.await.unwrap(), Ok(None), "a miss");
        }
        assert_eq!(t.starter.calls(), 1);
        let info = t.backend.info().now_or_never().unwrap();
        assert!(
            info.diagnostics.contains(&"owner: reached".to_owned()),
            "{info:?}"
        );
    }

    #[tokio::test]
    async fn a_failed_start_is_err_at_once_and_is_remembered() {
        let t = test(None);
        let requests: Vec<_> = (0..8)
            .map(|_| {
                let b = t.backend.clone();
                tokio::spawn(async move { b.get(b"k").await })
            })
            .collect();
        waiting(&t.backend, 8).await;
        t.starter.gate.add_permits(1);
        for request in requests {
            let answer = request.await.unwrap();
            let text = answer.unwrap_err().0;
            assert!(text.contains("no sccache next to the helper"), "{text}");
        }
        assert_eq!(t.starter.calls(), 1);
        assert_eq!(
            t.log.lock().unwrap().len(),
            1,
            "{:?}",
            t.log.lock().unwrap()
        );
        assert!(
            t.backend
                .get(b"k")
                .now_or_never()
                .expect("at once")
                .is_err()
        );
        assert_eq!(t.starter.calls(), 1);
        let info = t.backend.info().now_or_never().unwrap();
        let line = info
            .diagnostics
            .iter()
            .find(|line| line.starts_with("owner: not reached ("));
        assert!(line.is_some(), "{info:?}");

        t.clock.advance(FAULT_MEMORY);
        t.starter.gate.add_permits(1);
        assert!(t.backend.get(b"k").await.is_err());
        assert_eq!(t.starter.calls(), 2, "tried again after the fault memory");
    }

    #[tokio::test]
    async fn info_comes_from_the_state_with_no_owner_io() {
        let t = test(None);
        let info = t.backend.info().now_or_never().expect("at once");
        assert_eq!(
            info.identity,
            format!("slicecache {}", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(
            info.diagnostics,
            [
                "owner: not reached (no request yet)",
                "config: /c/config.toml"
            ]
        );
        assert_eq!(t.starter.calls(), 0);
    }

    #[tokio::test]
    async fn a_settings_error_is_the_answer_to_each_request() {
        let clock = VirtualClock::new();
        let starter = Arc::new(FakeStarter {
            calls: AtomicUsize::new(0),
            gate: Arc::new(Semaphore::new(0)),
            path: PathBuf::from("/none"),
            owner: None,
        });
        let backend = OwnerBackend::new(
            Err("the config file x, line 2: bad".to_owned()),
            PathBuf::from("/c/config.toml"),
            1 << 20,
            clock,
            starter.clone(),
            Arc::new(|_: &str| ()),
        );
        let answer = backend.get(b"k").now_or_never().expect("at once");
        assert_eq!(answer, Err(Fault::new("the config file x, line 2: bad")));
        assert_eq!(starter.calls(), 0);
    }
}
