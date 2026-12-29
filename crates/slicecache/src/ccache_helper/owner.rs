//! The backend of the helper: it forwards each request to the process that owns the store,
//! within a deadline below the 10 s that ccache waits, and starts that process when nobody
//! answers.

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::FutureExt;
use futures_util::future::{BoxFuture, Shared};
use slicecache_api::Clock;
use slicecache_crsh::{Backend, Client, ClientError, Fault, Info, Key};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// ccache waits 10 s (`data-timeout`) for an answer and then counts a timeout; an err before
/// that is a plain miss. So a get gets its answer in 5 s.
pub const GET_DEADLINE: Duration = Duration::from_secs(5);
/// A put sends more bytes than a get, but it must also end below the 10 s of ccache.
pub const PUT_DEADLINE: Duration = Duration::from_secs(8);
/// After a timeout or a failed start, each request is err at once for this time. So a slow or
/// absent owner costs one wait, not one wait per compile.
pub const FAULT_MEMORY: Duration = Duration::from_secs(2);
/// When a server runs but its owner socket does not come within the deadline of a request,
/// each request is err at once for this time. The server can have failed to open the store
/// (another process has it) or to bind the socket, and then each wait would cost the deadline.
/// When the owner socket accepts a connection meanwhile, the memory ends (a slow open).
pub const LATE_OWNER_MEMORY: Duration = Duration::from_secs(30);
/// The time between two connects while the owner starts.
const RETRY_STEP: Duration = Duration::from_millis(50);
/// While a request waits for the owner socket of a server that runs, it checks after this many
/// connects that the server still runs.
const SERVER_CHECK_STEPS: u32 = 20;
/// The most idle owner connections that the helper keeps.
const POOL: usize = 4;

/// Starts the store owner.
pub trait Starter: Send + Sync {
    /// Ends when the owner runs (ok) or cannot start (a short text). The start goes on when
    /// the future is dropped.
    fn start(&self) -> BoxFuture<'static, Result<(), String>>;
}

/// Writes one line to the log of the helper.
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

type Start = Shared<BoxFuture<'static, Result<(), String>>>;

/// The two sockets of a store.
pub struct Sockets {
    /// The CRSH socket of the store owner.
    pub owner: PathBuf,
    /// The socket of the sccache server of the store. When it answers and the owner socket does
    /// not, that server is still opening the store.
    pub server: PathBuf,
}

/// Forwards each request to the owner of the store, on its CRSH socket. It never opens the
/// store itself.
pub struct OwnerBackend {
    /// The sockets, or the text of a settings error, which is then each answer.
    sockets: Result<Sockets, String>,
    config: PathBuf,
    max_value: u64,
    clock: Arc<dyn Clock>,
    starter: Arc<dyn Starter>,
    log: Log,
    state: Mutex<State>,
    /// The start in progress, or the last one. All requests that find no owner wait for the
    /// same start.
    start: Mutex<Option<Start>>,
}

struct State {
    /// Idle connections to the owner.
    pool: Vec<Client>,
    /// The fault memory: its end, its text, and if it is that of a late owner socket.
    fault: Option<(Duration, String, bool)>,
    /// For `info`: ok when the last connect reached the owner, else why not.
    owner: Result<(), String>,
}

enum Op {
    Get(Key),
    Put(Key, Bytes, bool),
    Remove(Key),
    Exists(Key),
}

enum Reply {
    Value(Option<Bytes>),
    Done(bool),
}

impl Op {
    fn deadline(&self) -> Duration {
        match self {
            Op::Put(..) => PUT_DEADLINE,
            _ => GET_DEADLINE,
        }
    }

    async fn send(&self, client: &mut Client) -> Result<Reply, ClientError> {
        match self {
            Op::Get(key) => client.get(key).await.map(Reply::Value),
            Op::Put(key, value, overwrite) => client
                .put(key, value.clone(), *overwrite)
                .await
                .map(Reply::Done),
            Op::Remove(key) => client.remove(key).await.map(Reply::Done),
            Op::Exists(key) => client.exists(key).await.map(Reply::Done),
        }
    }
}

impl OwnerBackend {
    pub fn new(
        sockets: Result<Sockets, String>,
        config: PathBuf,
        max_value: u64,
        clock: Arc<dyn Clock>,
        starter: Arc<dyn Starter>,
        log: Log,
    ) -> OwnerBackend {
        let state = State {
            pool: Vec::new(),
            fault: None,
            owner: Err(sockets
                .as_ref()
                .err()
                .cloned()
                .unwrap_or("no request yet".to_owned())),
        };
        OwnerBackend {
            sockets,
            config,
            max_value,
            clock,
            starter,
            log,
            state: Mutex::new(state),
            start: Mutex::new(None),
        }
    }

    async fn forward(&self, op: Op) -> Result<Reply, Fault> {
        if let Some((text, late)) = self.remembered() {
            // The owner socket of a late server can come during the memory: a connect to it
            // does not wait, so the memory still costs no deadline.
            if !(late && self.owner_listens().await) {
                return Err(Fault(text));
            }
            self.state.lock().unwrap().fault = None;
        }
        let sockets = self
            .sockets
            .as_ref()
            .map_err(|text| Fault::new(text.clone()))?;
        let deadline = self.clock.sleep(op.deadline());
        // Set while the request waits for the owner socket of a server that ran before it.
        let late = AtomicBool::new(false);
        tokio::select! {
            answer = self.exchange(sockets, &op, &late) => answer,
            () = deadline => {
                let secs = op.deadline().as_secs();
                Err(match late.load(Ordering::SeqCst) {
                    true => self.remember(
                        format!(
                            "a sccache server runs but has not opened the store owner socket \
                             in {secs} s; see its log"
                        ),
                        LATE_OWNER_MEMORY,
                        true,
                    ),
                    false => self.remember(
                        format!("the store owner did not answer in {secs} s"),
                        FAULT_MEMORY,
                        false,
                    ),
                })
            }
        }
    }

    async fn exchange(
        &self,
        sockets: &Sockets,
        op: &Op,
        late: &AtomicBool,
    ) -> Result<Reply, Fault> {
        let pooled = self.state.lock().unwrap().pool.pop();
        if let Some(mut client) = pooled {
            match op.send(&mut client).await {
                // The owner closed it, for example after a restart: use a new connection.
                Err(ClientError::Io(_)) => (),
                answer => return self.done(client, answer),
            }
        }
        let mut client = self.connect(sockets, late).await?;
        let answer = op.send(&mut client).await;
        self.done(client, answer)
    }

    /// The connection goes back to the pool, unless its link had a fault.
    fn done(&self, client: Client, answer: Result<Reply, ClientError>) -> Result<Reply, Fault> {
        let answer = match answer {
            Ok(reply) => Ok(reply),
            Err(ClientError::Refused(text)) => Err(Fault(text)),
            Err(e) => return Err(Fault::new(format!("the store owner: {e}"))),
        };
        let mut state = self.state.lock().unwrap();
        if state.pool.len() < POOL {
            state.pool.push(client);
        }
        answer
    }

    /// A connection to the owner. When nobody answers, start the owner (one start for all
    /// requests) and connect again until it answers. A server that runs but still opens the
    /// store gets no start: its owner socket comes soon, so wait for it until the deadline of
    /// the request (`late` says so).
    async fn connect(&self, sockets: &Sockets, late: &AtomicBool) -> Result<Client, Fault> {
        let owner = &sockets.owner;
        if let Some(found) = self.try_connect(owner).await {
            return found;
        }
        let mut started = !self.server_answers(sockets).await;
        if started {
            self.start(sockets).await?;
        }
        // Only a server that ran before this request and has no owner socket: a server that
        // this request started can be slow to open the store, and gets the short memory.
        late.store(!started, Ordering::SeqCst);
        let mut steps = 0;
        loop {
            if let Some(found) = self.try_connect(owner).await {
                late.store(false, Ordering::SeqCst);
                return found;
            }
            self.clock.sleep(RETRY_STEP).await;
            steps += 1;
            // The server can end meanwhile (its idle time): then start one, once per request.
            if !started && steps % SERVER_CHECK_STEPS == 0 && !self.server_answers(sockets).await {
                started = true;
                late.store(false, Ordering::SeqCst);
                self.start(sockets).await?;
            }
        }
    }

    /// Start the owner. A start fails also when a server runs already (it came meanwhile):
    /// that is no fault.
    async fn start(&self, sockets: &Sockets) -> Result<(), Fault> {
        match self.start_once().await {
            Err(text) if !self.server_answers(sockets).await => Err(self.remember(
                format!("cannot start the store owner: {text}"),
                FAULT_MEMORY,
                false,
            )),
            _ => Ok(()),
        }
    }

    /// `None` when no owner runs: no socket file, or nobody listens on it.
    async fn try_connect(&self, owner: &Path) -> Option<Result<Client, Fault>> {
        if let Some(why) = open_folder(owner) {
            self.state.lock().unwrap().owner = Err(why.clone());
            return Some(Err(Fault(why)));
        }
        let found = Client::connect(owner, self.max_value).await;
        let mut state = self.state.lock().unwrap();
        match found {
            Ok(client) => {
                // The folder can have come between the check and the connect.
                if let Some(why) = open_folder(owner) {
                    state.owner = Err(why.clone());
                    return Some(Err(Fault(why)));
                }
                state.owner = Ok(());
                Some(Ok(client))
            }
            Err(ClientError::Io(e))
                if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) =>
            {
                state.owner = Err("no store owner runs".to_owned());
                None
            }
            Err(e) => {
                let text = format!("the store owner: {e}");
                state.owner = Err(text.clone());
                Some(Err(Fault(text)))
            }
        }
    }

    /// True when the owner socket accepts a connection. A request uses it only after the checks
    /// of [`Self::try_connect`].
    async fn owner_listens(&self) -> bool {
        let Ok(sockets) = self.sockets.as_ref() else {
            return false;
        };
        tokio::net::UnixStream::connect(&sockets.owner)
            .await
            .is_ok()
    }

    /// True when the sccache server of the store accepts a connection.
    async fn server_answers(&self, sockets: &Sockets) -> bool {
        tokio::net::UnixStream::connect(&sockets.server)
            .await
            .is_ok()
    }

    fn start_once(&self) -> Start {
        let mut slot = self.start.lock().unwrap();
        match slot.as_ref() {
            Some(start) if start.peek().is_none() => start.clone(),
            _ => slot.insert(self.starter.start().shared()).clone(),
        }
    }

    /// The text of the fault memory while it is on, and if it is that of a late owner socket.
    fn remembered(&self) -> Option<(String, bool)> {
        let state = self.state.lock().unwrap();
        let (end, text, late) = state.fault.as_ref()?;
        (self.clock.now() < *end).then(|| (text.clone(), *late))
    }

    /// Turn the fault memory on for `memory`; `late` when it is that of a late owner socket.
    /// Only a new fault gets a log line, not each request.
    fn remember(&self, text: String, memory: Duration, late: bool) -> Fault {
        let now = self.clock.now();
        let new = {
            let mut state = self.state.lock().unwrap();
            let new = !state.fault.as_ref().is_some_and(|(end, ..)| now < *end);
            state.fault = Some((now + memory, text.clone(), late));
            state.owner = Err(text.clone());
            new
        };
        if new {
            (self.log)(&text);
        }
        Fault(text)
    }
}

fn key(bytes: &[u8]) -> Result<Key, Fault> {
    Key::new(bytes).map_err(|e| Fault::new(e.to_string()))
}

fn wrong() -> Fault {
    Fault::new("a wrong answer of the store owner")
}

#[async_trait]
impl Backend for OwnerBackend {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>, Fault> {
        match self.forward(Op::Get(self::key(key)?)).await? {
            Reply::Value(value) => Ok(value),
            Reply::Done(_) => Err(wrong()),
        }
    }

    async fn put(&self, key: &[u8], value: Bytes, overwrite: bool) -> Result<bool, Fault> {
        match self
            .forward(Op::Put(self::key(key)?, value, overwrite))
            .await?
        {
            Reply::Done(stored) => Ok(stored),
            Reply::Value(_) => Err(wrong()),
        }
    }

    async fn remove(&self, key: &[u8]) -> Result<bool, Fault> {
        match self.forward(Op::Remove(self::key(key)?)).await? {
            Reply::Done(removed) => Ok(removed),
            Reply::Value(_) => Err(wrong()),
        }
    }

    async fn exists(&self, key: &[u8]) -> Result<bool, Fault> {
        match self.forward(Op::Exists(self::key(key)?)).await? {
            Reply::Done(found) => Ok(found),
            Reply::Value(_) => Err(wrong()),
        }
    }

    /// From the state only: ccache asks it when its log is on, and it must not wait.
    async fn info(&self) -> Info {
        let owner = match &self.state.lock().unwrap().owner {
            Ok(()) => "owner: reached".to_owned(),
            Err(why) => format!("owner: not reached ({why})"),
        };
        Info {
            identity: format!("slicecache {}", env!("CARGO_PKG_VERSION")),
            diagnostics: vec![owner, format!("config: {}", self.config.display())],
        }
    }
}

/// Why the folder of the owner socket is not safe to use, if it exists: it must be ours and
/// closed to other users. Another user can make the folder in `/tmp` first and listen there;
/// the owner refuses such a folder, and the helper must not talk to the socket in it. A
/// symbolic link is refused too, as the sccache front does: its target can change.
fn open_folder(owner: &Path) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let folder = owner.parent()?;
    let meta = match std::fs::symlink_metadata(folder) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => return Some(format!("the folder {}: {e}", folder.display())),
    };
    if meta.is_symlink() {
        return Some(format!(
            "the folder {} of the store owner socket is a symbolic link; \
             the helper does not use it",
            folder.display()
        ));
    }
    match crate::config::own_real_folder(&meta) && meta.permissions().mode() & 0o077 == 0 {
        true => None,
        false => Some(format!(
            "other users own or can open the folder {} of the store owner socket; \
             the helper does not use it",
            folder.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slicecache_core::VirtualClock;
    use slicecache_crsh::{Server, StopMode};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use tokio::sync::Semaphore;

    const MS: Duration = Duration::from_millis(1);

    /// A fake store owner: a map, a count of the requests, and a get or put that can wait
    /// forever or fail.
    #[derive(Default)]
    struct FakeOwner {
        map: Mutex<HashMap<Vec<u8>, Bytes>>,
        hang: AtomicBool,
        fail: bool,
        requests: AtomicUsize,
    }

    impl FakeOwner {
        async fn request(&self) -> Result<(), Fault> {
            self.requests.fetch_add(1, Ordering::SeqCst);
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

        /// Wait until the owner got `n` requests.
        async fn got(&self, n: usize) {
            for _ in 0..100_000 {
                if self.requests() >= n {
                    return;
                }
                tokio::task::yield_now().await;
            }
            panic!("the owner did not get {n} requests");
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
    /// gives an error (no owner, or `refuse` as a server that runs already does).
    struct FakeStarter {
        calls: AtomicUsize,
        gate: Arc<Semaphore>,
        path: PathBuf,
        owner: Option<Arc<FakeOwner>>,
        refuse: AtomicBool,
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
            let refuse = self.refuse.load(Ordering::SeqCst);
            async move {
                gate.acquire().await.unwrap().forget();
                if refuse {
                    return Err("a server runs already".to_owned());
                }
                match owner {
                    Some(owner) => {
                        serve(&path, owner);
                        Ok(())
                    }
                    None => Err("no sccache next to the helper".to_owned()),
                }
            }
            .boxed()
        }
    }

    struct Test {
        _folder: tempfile::TempDir,
        path: PathBuf,
        /// The sccache socket of the store; nobody listens on it unless a test binds it.
        server: PathBuf,
        clock: Arc<VirtualClock>,
        starter: Arc<FakeStarter>,
        log: Arc<Mutex<Vec<String>>>,
        backend: Arc<OwnerBackend>,
    }

    /// A backend for the owner socket of a temp folder. `owner` is what a start binds.
    fn test(owner: Option<Arc<FakeOwner>>) -> Test {
        let folder = tempfile::tempdir().unwrap();
        // As the folder of a real owner socket: closed to other users.
        std::fs::set_permissions(
            folder.path(),
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )
        .unwrap();
        let path = folder.path().join("owner.crsh");
        let server = folder.path().join("server.sock");
        let clock = VirtualClock::new();
        let gate = Arc::new(Semaphore::new(0));
        let starter = Arc::new(FakeStarter {
            calls: AtomicUsize::new(0),
            gate,
            path: path.clone(),
            owner,
            refuse: AtomicBool::new(false),
        });
        let log = Arc::new(Mutex::new(Vec::new()));
        let lines = log.clone();
        let backend = Arc::new(OwnerBackend::new(
            Ok(Sockets {
                owner: path.clone(),
                server: server.clone(),
            }),
            PathBuf::from("/c/config.toml"),
            1 << 20,
            clock.clone(),
            starter.clone(),
            Arc::new(move |line: &str| lines.lock().unwrap().push(line.to_owned())),
        ));
        Test {
            _folder: folder,
            path,
            server,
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

    /// Another user can make the socket folder in `/tmp` first and listen there. Then the
    /// helper must not send entries to that socket or take objects from it.
    #[tokio::test]
    async fn an_owner_socket_in_a_folder_that_others_can_open_gets_no_request() {
        use std::os::unix::fs::PermissionsExt;
        let t = test(None);
        let owner = Arc::new(FakeOwner::default());
        serve(&t.path, owner.clone());
        let folder = t.path.parent().unwrap();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        let fault = t.backend.get(b"k").await.unwrap_err();
        assert!(fault.0.contains("other users"), "{fault:?}");
        assert_eq!(owner.requests(), 0);
        assert_eq!(
            t.starter.calls(),
            0,
            "no start for a folder that is not private"
        );
    }

    /// A symbolic link as the socket folder is refused, even when its target is a private
    /// folder of this user: the link can be made to point to another folder later.
    #[test]
    fn a_socket_folder_that_is_a_symbolic_link_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let top = tempfile::tempdir().unwrap();
        let real = top.path().join("real");
        std::fs::create_dir(&real).unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o700)).unwrap();
        let link = top.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(open_folder(&real.join("owner.crsh")), None);
        let why = open_folder(&link.join("owner.crsh")).expect("a link is refused");
        assert!(why.contains("symbolic link"), "{why}");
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
            owner.got(1).await;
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
        owner.got(2).await;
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

    /// A sccache server that runs but has not yet bound the owner socket: it accepts each
    /// connection and closes it.
    fn serve_sccache(path: &Path) -> tokio::task::JoinHandle<()> {
        let listener = tokio::net::UnixListener::bind(path).unwrap();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                drop(stream);
            }
        })
    }

    /// Wait in real time until a connect to the socket `path` is refused, as for a server that
    /// ended. The listener of this process can be closed and still accept for a short time:
    /// a child that another test forked has a copy of each descriptor of this process until
    /// its exec, and on a busy machine an exec can take seconds. The virtual clock passes a
    /// second in a few real milliseconds, so without this wait the request can do its one
    /// server check in that time and see a server.
    async fn server_ended(path: &Path) {
        let start = std::time::Instant::now();
        while tokio::net::UnixStream::connect(path).await.is_ok() {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "{} still accepts 60 s after its listener was closed",
                path.display()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Advance the clock in retry steps until the request ends, at most `limit` in all.
    async fn run_until_done<T>(
        clock: &VirtualClock,
        request: &tokio::task::JoinHandle<T>,
        limit: Duration,
    ) {
        let mut passed = Duration::ZERO;
        while !request.is_finished() && passed < limit {
            settle().await;
            clock.advance(RETRY_STEP);
            passed += RETRY_STEP;
            tokio::task::yield_now().await;
        }
    }

    /// The race: no server answers, a start fails because a server came meanwhile, and that
    /// server binds the owner socket late.
    #[tokio::test]
    async fn a_failed_start_waits_for_a_server_that_runs_and_binds_late() {
        let t = test(None);
        let b = t.backend.clone();
        let request = tokio::spawn(async move { b.get(b"k").await });
        waiting(&t.backend, 1).await;
        serve_sccache(&t.server);
        t.starter.gate.add_permits(1);
        run_until_done(&t.clock, &request, Duration::from_secs(1)).await;
        assert!(!request.is_finished(), "it waits for the owner socket");
        assert!(
            t.log.lock().unwrap().is_empty(),
            "{:?}",
            t.log.lock().unwrap()
        );

        serve(&t.path, Arc::new(FakeOwner::default()));
        run_until_done(&t.clock, &request, Duration::from_secs(1)).await;
        assert_eq!(request.await.unwrap(), Ok(None), "a miss, not an err");
        assert!(
            t.log.lock().unwrap().is_empty(),
            "{:?}",
            t.log.lock().unwrap()
        );
        assert_eq!(t.starter.calls(), 1);
        assert_eq!(t.backend.get(b"k").await, Ok(None), "no fault memory");
    }

    /// While a server runs and opens the store, requests wait for its owner socket and start
    /// no `sccache --start-server` each.
    #[tokio::test]
    async fn requests_while_a_server_binds_late_start_nothing() {
        let t = test(None);
        serve_sccache(&t.server);
        t.starter.gate.add_permits(100);
        let mut requests = Vec::new();
        for _ in 0..4 {
            let b = t.backend.clone();
            requests.push(tokio::spawn(async move { b.get(b"k").await }));
            settle().await;
            t.clock.advance(RETRY_STEP);
            settle().await;
        }
        assert_eq!(t.starter.calls(), 0, "no start while the server answers");
        serve(&t.path, Arc::new(FakeOwner::default()));
        for request in requests {
            run_until_done(&t.clock, &request, Duration::from_secs(1)).await;
            assert_eq!(request.await.unwrap(), Ok(None));
        }
        assert_eq!(t.starter.calls(), 0);
    }

    /// A server that ends (its idle time, for example) while a request waits for its owner
    /// socket: the request starts a new one.
    #[tokio::test]
    async fn a_server_that_ends_during_the_wait_is_started_again() {
        let t = test(Some(Arc::new(FakeOwner::default())));
        t.starter.refuse.store(true, Ordering::SeqCst);
        let sccache = serve_sccache(&t.server);
        t.starter.gate.add_permits(100);
        let b = t.backend.clone();
        let request = tokio::spawn(async move { b.get(b"k").await });
        run_until_done(&t.clock, &request, Duration::from_millis(500)).await;
        assert!(!request.is_finished(), "it waits for the owner socket");
        t.starter.refuse.store(false, Ordering::SeqCst);
        sccache.abort();
        settle().await;
        server_ended(&t.server).await;
        run_until_done(&t.clock, &request, Duration::from_secs(2)).await;
        assert!(request.is_finished(), "no new start");
        assert_eq!(request.await.unwrap(), Ok(None));
        assert_eq!(t.starter.calls(), 1);
    }

    /// A server that runs and never binds the owner socket (it cannot open the store): the
    /// wait costs one deadline, then requests are err at once for a long time, and the log
    /// says why.
    #[tokio::test]
    async fn a_server_that_never_binds_is_remembered_for_long_and_named() {
        let t = test(None);
        serve_sccache(&t.server);
        let b = t.backend.clone();
        let request = tokio::spawn(async move { b.get(b"k").await });
        run_until_done(
            &t.clock,
            &request,
            GET_DEADLINE - Duration::from_millis(100),
        )
        .await;
        assert!(!request.is_finished(), "not before the deadline");
        run_until_done(&t.clock, &request, Duration::from_millis(200)).await;
        let text = request.await.unwrap().unwrap_err().0;
        assert!(
            text.contains("has not opened the store owner socket"),
            "{text}"
        );
        assert_eq!(*t.log.lock().unwrap(), [text]);
        t.clock
            .advance(LATE_OWNER_MEMORY - Duration::from_millis(200));
        let answer = t.backend.get(b"k").now_or_never().expect("at once");
        assert!(answer.is_err(), "the fault memory is on");
        assert_eq!(t.starter.calls(), 0);

        t.clock.advance(Duration::from_millis(200));
        serve(&t.path, Arc::new(FakeOwner::default()));
        assert_eq!(t.backend.get(b"k").await, Ok(None), "tried again");
    }

    /// The owner socket of a late server comes during the long fault memory (a slow open of
    /// the store): the next request uses it at once. Before, each request was err until the end
    /// of the memory, 30 s of misses with a working owner (seen after an owner kill under load).
    #[tokio::test]
    async fn an_owner_that_comes_during_the_long_memory_is_used_at_once() {
        let t = test(None);
        serve_sccache(&t.server);
        let b = t.backend.clone();
        let request = tokio::spawn(async move { b.get(b"k").await });
        run_until_done(
            &t.clock,
            &request,
            GET_DEADLINE + Duration::from_millis(100),
        )
        .await;
        let text = request.await.unwrap().unwrap_err().0;
        assert!(
            text.contains("has not opened the store owner socket"),
            "{text}"
        );
        t.clock.advance(Duration::from_secs(1));
        let answer = t.backend.get(b"k").now_or_never().expect("at once");
        assert!(answer.is_err(), "no owner yet: the fault memory is on");
        serve(&t.path, Arc::new(FakeOwner::default()));
        assert_eq!(t.backend.get(b"k").await, Ok(None), "the owner at once");
        assert_eq!(t.starter.calls(), 0);
    }

    /// The owner socket of a late server comes, and then the owner does not answer: that is a
    /// slow owner, with the short fault memory, and no late server.
    #[tokio::test]
    async fn an_owner_that_binds_late_and_hangs_is_a_slow_owner() {
        let t = test(None);
        serve_sccache(&t.server);
        let b = t.backend.clone();
        let request = tokio::spawn(async move { b.get(b"k").await });
        run_until_done(&t.clock, &request, Duration::from_millis(500)).await;
        let owner = Arc::new(FakeOwner::default());
        owner.hang.store(true, Ordering::SeqCst);
        serve(&t.path, owner.clone());
        run_until_done(&t.clock, &request, GET_DEADLINE).await;
        assert!(request.is_finished());
        let text = request.await.unwrap().unwrap_err().0;
        assert!(text.contains("did not answer"), "{text}");
        t.clock.advance(FAULT_MEMORY);
        owner.hang.store(false, Ordering::SeqCst);
        assert_eq!(t.backend.get(b"k").await, Ok(None), "tried again");
    }

    /// After a start of this request (here it fails because a server came meanwhile), a slow
    /// open of the store is not the fault of a server that runs on with no owner socket: the
    /// fault memory is the short one.
    #[tokio::test]
    async fn after_a_start_of_this_request_the_fault_memory_is_short() {
        let t = test(None);
        t.starter.refuse.store(true, Ordering::SeqCst);
        let b = t.backend.clone();
        let request = tokio::spawn(async move { b.get(b"k").await });
        waiting(&t.backend, 1).await;
        serve_sccache(&t.server); // as the start does
        t.starter.gate.add_permits(1);
        run_until_done(&t.clock, &request, GET_DEADLINE + RETRY_STEP).await;
        let text = request.await.unwrap().unwrap_err().0;
        assert!(text.contains("did not answer"), "{text}");
        t.clock.advance(FAULT_MEMORY);
        serve(&t.path, Arc::new(FakeOwner::default()));
        assert_eq!(t.backend.get(b"k").await, Ok(None), "tried again");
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
            refuse: AtomicBool::new(false),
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
