//! Nodes on loopback, with real connections. Most tests use the real time; the tests of the
//! connection lifetime use a clock that only the test moves.
#![allow(clippy::disallowed_methods)]

use async_trait::async_trait;
use bytes::Bytes;
use libp2p::futures::StreamExt;
use libp2p::futures::future::join_all;
use libp2p::identity::Keypair;
use libp2p::request_response::{self as rr, ProtocolSupport};
use libp2p::swarm::{NetworkBehaviour, SwarmEvent, dummy};
use libp2p::{Multiaddr, StreamProtocol, Swarm, SwarmBuilder, noise, tcp, yamux};
use slicecache_api::{
    ChunkId, Clock, Discovery, EntryKey, Error, Namespace, Offer, PeerId, PeerService, Result,
    Target, Transport,
};
use slicecache_core::{MemDiscovery, SystemClock, VirtualClock};
use slicecache_net_libp2p::{FixedList, GroupKey, IDLE_CLOSE, Mdns, Node, ROUND, identity};
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

const OURS: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const OTHER: &str = "ff0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const LONG: Duration = Duration::from_secs(60);

/// Has each key that starts with 'h', as one chunk with the bytes of the key. A key that starts
/// with 'w' is there too, but its answer waits until the test calls `release`. A key that
/// starts with 'g' is there too, and its answer waits until the test opens the gate.
#[derive(Default)]
struct Shop {
    calls: AtomicUsize,
    /// A find of a 'w' key has come.
    arrived: Notify,
    release: Notify,
    gate: Gate,
}

/// Closed until [`Gate::open`].
struct Gate(tokio::sync::Semaphore);

impl Default for Gate {
    fn default() -> Self {
        Gate(tokio::sync::Semaphore::new(0))
    }
}

impl Gate {
    fn open(&self) {
        self.0.close();
    }

    async fn pass(&self) {
        let _ = self.0.acquire().await; // it fails at once when the gate is open
    }
}

#[async_trait]
impl PeerService for Shop {
    async fn offer(&self, key: &EntryKey) -> Result<Option<Offer>> {
        self.calls.fetch_add(1, SeqCst);
        Ok(match key.key()[0] {
            b'h' => Some(Offer {
                len: key.key().len() as u64,
                chunks: vec![ChunkId([7; 33])],
            }),
            b'd' => return Err(Error::Damaged("a chunk".into())),
            b'f' => return Err(Error::Unavailable("a fault".into())),
            b's' => std::future::pending().await,
            b'g' => {
                self.gate.pass().await;
                Some(Offer {
                    len: key.key().len() as u64,
                    chunks: vec![ChunkId([7; 33])],
                })
            }
            b'w' => {
                self.arrived.notify_one();
                self.release.notified().await;
                Some(Offer {
                    len: key.key().len() as u64,
                    chunks: vec![ChunkId([7; 33])],
                })
            }
            _ => None,
        })
    }

    async fn chunks(&self, ids: &[ChunkId], max_bytes: usize) -> Result<Vec<Bytes>> {
        self.calls.fetch_add(1, SeqCst);
        match ids[0].0[0] {
            0 => Err(Error::Missing),
            1 => Ok(vec![noise_bytes(max_bytes + 5)]),
            2 => Ok(vec![vec![0; 20 << 20].into()]), // over all limits
            _ => Ok(ids.iter().map(|_| Bytes::from("chunk")).collect()),
        }
    }
}

fn noise_bytes(len: usize) -> Bytes {
    let words = (0..len.div_ceil(8) as u64).map(|i| i.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let mut bytes: Vec<u8> = words.flat_map(|word| word.to_le_bytes()).collect();
    bytes.truncate(len);
    bytes.into()
}

struct Machine {
    node: Node,
    shop: Arc<Shop>,
    targets: Arc<MemDiscovery>,
}

fn machine(group: &str) -> Machine {
    machine_of(Keypair::generate_ed25519(), group, 0)
}

fn machine_of(identity: Keypair, group: &str, port: u16) -> Machine {
    machine_with(identity, group, port, Arc::new(SystemClock::default()))
}

/// A machine whose time is `clock`.
fn machine_on(clock: &Arc<VirtualClock>) -> Machine {
    machine_with(Keypair::generate_ed25519(), OURS, 0, clock.clone())
}

fn machine_with(identity: Keypair, group: &str, port: u16, clock: Arc<dyn Clock>) -> Machine {
    let group = GroupKey::parse(group).unwrap();
    let node = Node::start(identity, group, port, clock).unwrap();
    let shop = Arc::new(Shop::default());
    let weak: Weak<Shop> = Arc::downgrade(&shop);
    node.serve(weak);
    let targets = Arc::new(MemDiscovery::default());
    node.discover(vec![targets.clone()]);
    Machine {
        node,
        shop,
        targets,
    }
}

impl Machine {
    fn id(&self) -> PeerId {
        PeerId(self.node.id().to_string())
    }

    /// The addresses on loopback that have `part`.
    async fn addresses(&self, part: &str) -> Vec<String> {
        let mut addresses = self.node.addresses();
        let on_loopback = |all: &[Multiaddr]| {
            let all = all.iter().map(Multiaddr::to_string);
            let found = all.filter(|one| one.contains("127.0.0.1") && one.contains(part));
            found.collect::<Vec<_>>()
        };
        let there = addresses.wait_for(|all| !on_loopback(all).is_empty());
        on_loopback(&timeout(LONG, there).await.unwrap().unwrap())
    }

    /// Dial these addresses in the next round, with no peer id.
    fn look_at(&self, addresses: Vec<String>) {
        let target = Target {
            peer: None,
            addresses,
        };
        self.targets.0.lock().unwrap().push(target);
    }

    async fn has_members(&self, members: &[&Machine]) {
        let mut wanted: Vec<_> = members.iter().map(|member| member.id().0).collect();
        wanted.sort();
        let mut now = self.node.members();
        let same = now.wait_for(|now| {
            let mut now: Vec<_> = now.iter().map(|peer| peer.0.clone()).collect();
            now.sort();
            now == wanted
        });
        timeout(LONG, same).await.expect("in time").unwrap();
    }

    /// Wait until this machine has `count` open connections.
    async fn has_connections(&self, count: usize) {
        let mut now = self.node.connections();
        let same = now.wait_for(|now| *now == count);
        timeout(LONG, same).await.expect("in time").unwrap();
    }

    async fn find(&self, peer: &Machine, name: &str) -> Result<Option<Offer>> {
        self.node.find(&peer.id(), &key(name)).await
    }

    /// Stop the node. A stop takes milliseconds on loopback, and ends when all connections are
    /// closed.
    async fn stopped(&self) {
        let stopped = timeout(Duration::from_secs(2), self.node.stop()).await;
        assert!(matches!(stopped, Ok(Ok(()))), "{stopped:?}");
        assert_eq!(*self.node.connections().borrow(), 0);
    }
}

fn key(name: &str) -> EntryKey {
    EntryKey::new(Namespace::parse("test").unwrap(), name.into()).unwrap()
}

async fn connected(part: &str) -> (Machine, Machine) {
    let (a, b) = (machine(OURS), machine(OURS));
    b.look_at(a.addresses(part).await);
    a.has_members(&[&b]).await;
    b.has_members(&[&a]).await;
    (a, b)
}

async fn check_exchange(from: &Machine, to: &Machine) {
    let offer = to.find(from, "here").await.unwrap().unwrap();
    assert_eq!((offer.len, offer.chunks.len()), (4, 1));
    let chunks = to.node.fetch(&from.id(), &offer.chunks).await;
    assert_eq!(chunks.unwrap(), ["chunk"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn peers_exchange_over_quic_and_over_tcp_in_both_directions() {
    for part in ["quic", "tcp"] {
        let (a, b) = connected(part).await;
        check_exchange(&a, &b).await;
        check_exchange(&b, &a).await;
        assert_eq!(b.find(&a, "nothing").await, Ok(None));
        assert_eq!(b.find(&a, "damaged").await, Ok(None));
        let fault = b.find(&a, "fault").await;
        assert!(matches!(fault, Err(Error::Unavailable(_))), "{fault:?}");
        let gone = b.node.fetch(&a.id(), &[ChunkId([0; 33])]).await;
        assert_eq!(gone, Err(Error::Missing));
    }
}

/// Only b dials. a sends its requests on the connection that b made, so no second one is made.
#[tokio::test(flavor = "multi_thread")]
async fn one_connection_carries_requests_both_ways() {
    for part in ["quic", "tcp"] {
        let (a, b) = connected(part).await;
        check_exchange(&a, &b).await;
        check_exchange(&b, &a).await;
        assert_eq!(*a.node.connections().borrow(), 1, "{part}");
        assert_eq!(*b.node.connections().borrow(), 1, "{part}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn tcp_is_used_when_quic_does_not_answer() {
    let (a, b) = (machine(OURS), machine(OURS));
    let silent = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let mut addresses = vec![format!("/ip4/127.0.0.1/udp/{port}/quic-v1")];
    addresses.extend(a.addresses("tcp").await);
    b.look_at(addresses);
    b.has_members(&[&a]).await;
    check_exchange(&a, &b).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn large_answers_arrive_and_too_large_ones_do_not() {
    let (a, b) = connected("quic").await;
    let before = b.node.traffic().received;
    let chunks = b.node.fetch(&a.id(), &[ChunkId([1; 33])]).await.unwrap();
    assert!(chunks == [noise_bytes((1 << 20) + 5)]);
    assert!(b.node.traffic().received > before);
    assert!(a.node.traffic().sent > 0);
    let too_large = b.node.fetch(&a.id(), &[ChunkId([2; 33])]).await;
    assert_eq!(too_large, Err(Error::Missing));
    let long = vec![ChunkId([9; 33]); 2000]; // over 64 KiB
    assert!(b.node.fetch(&a.id(), &long).await.is_err());
    check_exchange(&a, &b).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_with_no_answer_does_not_hold_up_others() {
    let (a, b) = connected("quic").await;
    let silent = timeout(Duration::from_secs(1), b.find(&a, "silent")).await;
    assert!(silent.is_err());
    check_exchange(&a, &b).await;
}

/// Wait for `n` rounds and a bit.
async fn rounds(n: u32) {
    sleep(ROUND * n + Duration::from_secs(1)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_with_another_group_key_gets_nothing_and_gives_nothing() {
    let (a, b) = (machine(OURS), machine(OTHER));
    b.look_at(a.addresses("quic").await);
    a.look_at(b.addresses("tcp").await);
    rounds(1).await;
    for (one, other) in [(&a, &b), (&b, &a)] {
        one.has_members(&[]).await;
        assert!(one.find(other, "here").await.is_err());
        assert_eq!(one.shop.calls.load(SeqCst), 0);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn another_libp2p_program_does_not_become_a_peer() {
    let a = machine(OURS);
    let mut program = stranger(&a, dummy::Behaviour).await;
    let closed = async {
        loop {
            let event = program.select_next_some().await;
            if let SwarmEvent::ConnectionClosed { .. } = event {
                break;
            }
        }
    };
    timeout(LONG, closed).await.expect("a closes it");
    a.has_members(&[]).await;
}

/// Another program that dials `to`.
async fn stranger<B: NetworkBehaviour>(to: &Machine, behaviour: B) -> Swarm<B>
where
    B::ToSwarm: std::fmt::Debug,
{
    let address = to.addresses("tcp").await.remove(0);
    let mut program = SwarmBuilder::with_new_identity()
        .with_tokio()
        .with_tcp(
            tcp::Config::default(),
            noise::Config::new,
            yamux::Config::default,
        )
        .unwrap()
        .with_behaviour(|_| behaviour)
        .unwrap()
        .with_swarm_config(|config| config.with_idle_connection_timeout(LONG))
        .build();
    program.dial(address.parse::<Multiaddr>().unwrap()).unwrap();
    program
}

/// Knows the protocol, but reads and says nothing.
#[derive(Clone)]
struct Silent;

impl rr::Codec for Silent {
    type Protocol = StreamProtocol;
    type Request = ();
    type Response = ();

    async fn read_request<T: Send>(&mut self, _: &StreamProtocol, _: &mut T) -> io::Result<()> {
        std::future::pending().await
    }

    async fn read_response<T: Send>(&mut self, _: &StreamProtocol, _: &mut T) -> io::Result<()> {
        std::future::pending().await
    }

    async fn write_request<T: Send>(
        &mut self,
        _: &StreamProtocol,
        _: &mut T,
        (): (),
    ) -> io::Result<()> {
        std::future::pending().await
    }

    async fn write_response<T: Send>(
        &mut self,
        _: &StreamProtocol,
        _: &mut T,
        (): (),
    ) -> io::Result<()> {
        std::future::pending().await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_cannot_use_up_connections_or_keep_a_member_out() {
    let (a, b) = (machine(OURS), machine(OURS));
    let address = a.addresses("tcp").await.remove(0);
    let port: u16 = address.rsplit('/').next().unwrap().parse().unwrap();
    for _ in 0..40 {
        let protocols = [(
            StreamProtocol::new("/slicecache/peer/1"),
            ProtocolSupport::Full,
        )];
        let silent = rr::Behaviour::with_codec(Silent, protocols, rr::Config::default());
        let mut program = stranger(&a, silent).await;
        tokio::spawn(async move { while program.next().await.is_some() {} });
    }
    let mut silent = Vec::new();
    for _ in 0..200 {
        silent.push(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
    }
    // a still connects to b, and has closed most of the silent ones long before their timeout.
    a.look_at(b.addresses("quic").await);
    timeout(Duration::from_secs(8), a.has_members(&[&b]))
        .await
        .expect("strangers do not count");
    let mut closed = 0;
    for mut one in silent {
        let mut hello = Vec::new();
        let end = timeout(Duration::from_millis(1), one.read_to_end(&mut hello));
        closed += usize::from(end.await.is_ok());
    }
    assert!(closed >= 100, "{closed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_very_parallel_build_gets_all_answers() {
    let (a, b) = connected("quic").await;
    let finds = (0..250).map(|i| {
        let name = format!("here {i}");
        let (a, b) = (&a, &b);
        async move { b.find(a, &name).await }
    });
    for found in join_all(finds).await {
        assert!(matches!(found, Ok(Some(_))), "{found:?}");
    }
}

/// libp2p closes an idle connection after 10 seconds, unless told otherwise.
#[tokio::test(flavor = "multi_thread")]
async fn connections_stay_when_idle_and_do_not_get_more() {
    let (a, b) = (machine(OURS), machine(OURS));
    // As with one config for all: each machine lists both.
    for one in [&a, &b] {
        for other in [&a, &b] {
            one.look_at(other.addresses("").await);
        }
    }
    a.has_members(&[&b]).await;
    b.has_members(&[&a]).await;
    // Both dial at the same time, so more connections of the start can still say hello.
    rounds(1).await;
    let mut changes = b.node.members();
    changes.mark_unchanged();
    let traffic = b.node.traffic();
    rounds(3).await;
    assert!(!changes.has_changed().unwrap());
    // Each new connection would say hello.
    assert_eq!(b.node.traffic(), traffic);
    check_exchange(&a, &b).await;
}

/// A member whose connection closed stays a member until a dial to it fails.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_that_cannot_be_dialed_again_is_removed() {
    let (a, b) = connected("quic").await;
    let gone = a.id();
    drop(a);
    b.has_connections(0).await;
    let members: Vec<_> = b.node.members().borrow().clone();
    assert_eq!(members, std::slice::from_ref(&gone));
    assert!(b.node.find(&gone, &key("here")).await.is_err());
    b.has_members(&[]).await;
}

/// After the close, b keeps a as a member that it dials on the next ask, and its rounds do not
/// dial a: a round must not undo a close that the other side made. So the first find after the
/// restart dials a, and needs no wait for a round.
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_that_restarts_is_connected_again_and_has_the_same_id() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("peer.key");
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);

    let a = machine_of(identity(&file).unwrap(), OURS, port);
    let b = machine(OURS);
    let list = FixedList(vec![
        "does.not.exist.invalid:1".into(),
        format!("localhost:{port}"),
    ]);
    b.node.discover(vec![Arc::new(list)]);
    b.has_members(&[&a]).await;
    let id = a.id();
    drop(a);
    b.has_connections(0).await;

    // In one process, the old QUIC socket closes a bit later.
    while std::net::UdpSocket::bind(("0.0.0.0", port)).is_err() {
        sleep(Duration::from_millis(50)).await;
    }
    let a = machine_of(identity(&file).unwrap(), OURS, port);
    assert_eq!(a.id(), id);
    rounds(1).await;
    assert_eq!(*b.node.connections().borrow(), 0);
    b.has_members(&[&a]).await;
    check_exchange(&a, &b).await;
    assert_eq!(*b.node.connections().borrow(), 1);
}

/// A machine with a runtime and a thread of its own, as a process of its own. Its end is the
/// end of a process: no task runs after it, so no close goes to its peers.
struct Process {
    machine: Option<Machine>,
    exit: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Process {
    /// Listen on `port` with `identity`, and dial `targets` (addresses with no peer id) in the
    /// first round.
    fn start(identity: Keypair, port: u16, targets: Vec<String>) -> Process {
        let (started, machine) = std::sync::mpsc::channel();
        let (exit, exited) = tokio::sync::oneshot::channel::<()>();
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let group = GroupKey::parse(OURS).unwrap();
                let clock = Arc::new(SystemClock::default());
                let node = Node::start(identity, group, port, clock).unwrap();
                let shop = Arc::new(Shop::default());
                let weak: Weak<Shop> = Arc::downgrade(&shop);
                node.serve(weak);
                let target = Target {
                    peer: None,
                    addresses: targets,
                };
                let targets = Arc::new(MemDiscovery(vec![target].into()));
                node.discover(vec![targets.clone()]);
                let machine = Machine {
                    node,
                    shop,
                    targets,
                };
                started.send(machine).unwrap();
                let _ = exited.await;
            });
            // As at the end of a process: the tasks are dropped and never run again.
            drop(runtime);
        });
        Process {
            machine: Some(machine.recv().unwrap()),
            exit: Some(exit),
            thread: Some(thread),
        }
    }

    fn machine(&self) -> &Machine {
        self.machine.as_ref().unwrap()
    }

    /// Stop the node, and then end at once as [`end`](Self::end) does: as a server that stops
    /// and whose process ends.
    async fn stop(self) {
        self.machine().stopped().await;
        self.end();
    }

    /// End with no close, then free the sockets.
    fn end(mut self) {
        let _ = self.exit.take().unwrap().send(());
        self.thread.take().unwrap().join().unwrap();
        drop(self.machine.take());
    }
}

/// A free port on loopback for both transports.
fn free_port() -> u16 {
    loop {
        let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = tcp.local_addr().unwrap().port();
        if std::net::UdpSocket::bind(("0.0.0.0", port)).is_ok() {
            return port;
        }
    }
}

/// Longer than two machines that dial each other at the same moment can take.
const LATER: Duration = Duration::from_secs(60);

/// a ends with no close (a crash, or the sccache server, which drops its runtime) and starts
/// again with the same key and port. Both a's dialed b over QUIC. b cannot see that the old
/// connection is dead before the QUIC idle time or a ping: the new process does not know the
/// connection ids of the old one, so it sends no stateless reset. A find of b on the old
/// connection must get its answer from the new a, each later find must go to the new a at
/// once, and the old connection must close.
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_that_restarts_with_no_close_is_asked_on_its_new_connection() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("peer.key");
    let port = free_port();
    let clock = VirtualClock::new();
    let b = machine_on(&clock); // it has no targets, so it dials nobody
    let to_b = b.addresses("quic").await;

    let old = Process::start(identity(&file).unwrap(), port, to_b.clone());
    old.machine().has_members(&[&b]).await;
    b.has_members(&[old.machine()]).await;
    check_exchange(old.machine(), &b).await;
    advance(&clock, 1, LATER).await;
    let id = old.machine().id();
    old.end();

    // This find waits on the dead connection when the hello of the new a closes it. It is sent
    // again on the new connection. The bound is well under the QUIC idle time, which would
    // also close the dead connection.
    let name = key("here in flight");
    let in_flight = timeout(Duration::from_secs(3), b.node.find(&id, &name));
    tokio::pin!(in_flight);
    assert!(libp2p::futures::poll!(&mut in_flight).is_pending());
    sleep(Duration::from_millis(100)).await;
    let new = Process::start(identity(&file).unwrap(), port, to_b);
    let found = in_flight.await;
    assert!(matches!(found, Ok(Ok(Some(_)))), "{found:?}");
    assert_eq!(new.machine().shop.calls.load(SeqCst), 1);
    asked_at_once(&b, new.machine()).await;
    new.end();
}

/// The same when b dialed the old a. Then b is the QUIC client of the old connection.
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_that_restarts_with_no_close_after_b_dialed_it_is_asked_at_once() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("peer.key");
    let port = free_port();
    let clock = VirtualClock::new();
    let b = machine_on(&clock);

    let old = Process::start(identity(&file).unwrap(), port, Vec::new());
    b.look_at(vec![format!("/ip4/127.0.0.1/udp/{port}/quic-v1")]);
    advance(&clock, 1, ROUND).await;
    b.has_members(&[old.machine()]).await;
    old.machine().has_members(&[&b]).await;
    check_exchange(old.machine(), &b).await;
    advance(&clock, 1, LATER).await;
    old.end();

    let new = Process::start(identity(&file).unwrap(), port, b.addresses("quic").await);
    asked_at_once(&b, new.machine()).await;
    new.end();
}

/// `a` has dialed `b` after a restart. Four finds of `b` in a row each get their answer in the
/// longest find deadline of the engine (1 s), and the old connection closes well before the
/// QUIC idle time (10 s).
async fn asked_at_once(b: &Machine, a: &Machine) {
    a.has_members(&[b]).await;
    for i in 0..4 {
        let found = timeout(Duration::from_secs(1), b.find(a, &format!("here {i}"))).await;
        assert!(matches!(found, Ok(Ok(Some(_)))), "find {i}: {found:?}");
    }
    timeout(Duration::from_secs(3), b.has_connections(1))
        .await
        .expect("the old connection closes");
    check_exchange(a, b).await;
}

/// b dialed a. One round later a dials b too, because it never dialed b's address: so a live
/// peer opens a second connection while a find of b waits on the first one. a says no hello
/// on it (b is its member), so nothing closes, and the find gets its answer with no resend.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_connection_of_a_live_peer_closes_nothing() {
    let clock = VirtualClock::new();
    let (a, b) = connected_on(&clock).await;
    let test = async {
        timeout(LONG, a.shop.arrived.notified())
            .await
            .expect("the find comes");
        a.look_at(b.addresses("quic").await);
        advance(&clock, 2, ROUND).await;
        a.has_connections(2).await;
        b.has_connections(2).await;
        a.shop.release.notify_one();
    };
    let (found, ()) = tokio::join!(b.find(&a, "wait"), test);
    assert!(matches!(found, Ok(Some(_))), "{found:?}");
    assert_eq!(a.shop.calls.load(SeqCst), 1);
    rounds_done(&clock, 2).await;
    assert_eq!(*a.node.connections().borrow(), 2);
    assert_eq!(*b.node.connections().borrow(), 2);
    check_exchange(&a, &b).await;
    check_exchange(&b, &a).await;
}

/// Two machines that dial each other at the same moment use both connections, and a later
/// time closes neither: each one says hello on both, and they opened at the same time.
#[tokio::test(flavor = "multi_thread")]
async fn connections_of_a_dial_at_the_same_moment_both_stay() {
    let clock = VirtualClock::new();
    let (a, b) = (machine_on(&clock), machine_on(&clock));
    a.look_at(b.addresses("quic").await);
    b.look_at(a.addresses("quic").await);
    advance(&clock, 2, ROUND).await;
    a.has_connections(2).await;
    b.has_connections(2).await;
    a.has_members(&[&b]).await;
    b.has_members(&[&a]).await;
    advance(&clock, 2, LATER).await;
    rounds_done(&clock, 2).await;
    check_exchange(&a, &b).await;
    check_exchange(&b, &a).await;
    assert_eq!(*a.node.connections().borrow(), 2);
    assert_eq!(*b.node.connections().borrow(), 2);
}

/// a closes the connection that a find of b waits on: here by hand, but a close by a's own rules
/// is the same to b. b gets an I/O error of the stream for the find, or a close. It must send
/// the find again one time, after the close event: before it, request-response can still pick
/// the connection that fails. So the find goes on a new connection, and gets its answer. The
/// clock does not move, so only the close event can send the find again.
async fn the_other_end_closes_while_a_find_waits(part: &str) {
    let clock = VirtualClock::new();
    let (a, b) = (machine_on(&clock), machine_on(&clock));
    b.look_at(a.addresses(part).await);
    advance(&clock, 2, ROUND).await;
    a.has_members(&[&b]).await;
    b.has_members(&[&a]).await;
    let test = async {
        timeout(LONG, a.shop.arrived.notified())
            .await
            .expect("the find comes");
        a.node.close_peer(&b.id());
        timeout(Duration::from_secs(10), a.shop.arrived.notified())
            .await
            .expect("the find comes again");
        // The first one has nobody to answer now. The second one is the find sent again.
        a.shop.release.notify_one();
        a.shop.release.notify_one();
    };
    let (found, ()) = tokio::join!(timeout(LONG, b.find(&a, "wait")), test);
    assert!(matches!(found, Ok(Ok(Some(_)))), "{found:?}");
    assert_eq!(a.shop.calls.load(SeqCst), 2);
    check_exchange(&a, &b).await;
}

/// b asks a 257 times at the same time over TCP, and a answers none until the gate opens. One
/// connection has room for 256 requests, so one request fails with an I/O error at once, and
/// the connection stays open. It is sent again after a short wait, and gets its answer. (Over
/// QUIC the request waits for a stream instead.)
#[tokio::test(flavor = "multi_thread")]
async fn a_request_with_no_room_on_an_open_connection_is_sent_again_after_a_short_wait() {
    let clock = VirtualClock::new();
    let (a, b) = (machine_on(&clock), machine_on(&clock));
    b.look_at(a.addresses("tcp").await);
    advance(&clock, 2, ROUND).await;
    a.has_members(&[&b]).await;
    b.has_members(&[&a]).await;
    let names: Vec<_> = (0..257).map(|i| format!("g{i}")).collect();
    let finds = names.iter().map(|name| b.find(&a, name));
    let mut finds: libp2p::futures::stream::FuturesUnordered<_> = finds.collect();
    // The two discovery loops sleep, and the wait of the request with no room is the third.
    tokio::select! {
        found = finds.next() => panic!("a find ended before the gate opened: {found:?}"),
        waits = timeout(LONG, clock.pending(3)) => waits.expect("a request waits"),
    }
    a.shop.gate.open();
    for _ in 0..256 {
        let found = timeout(LONG, finds.next()).await.unwrap().unwrap();
        assert!(matches!(found, Ok(Some(_))), "{found:?}");
    }
    clock.advance(Duration::from_millis(100));
    let found = timeout(LONG, finds.next()).await.unwrap().unwrap();
    assert!(matches!(found, Ok(Some(_))), "{found:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_find_whose_quic_connection_the_other_end_closes_gets_its_answer() {
    the_other_end_closes_while_a_find_waits("quic").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_find_whose_tcp_connection_the_other_end_closes_gets_its_answer() {
    the_other_end_closes_while_a_find_waits("tcp").await;
}

/// a dialed b. a stops, and its process ends at once. b must see the close well before the QUIC
/// idle time (10 s), and a find of b to a must fail at once: it must wait neither for a dial
/// to the stopped a (5 s until the QUIC handshake gives up) nor for its deadline. The shortest
/// find deadline of the engine is 250 ms.
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_that_stops_costs_no_find_timeout() {
    let b = machine(OURS);
    let a = Process::start(
        Keypair::generate_ed25519(),
        free_port(),
        b.addresses("quic").await,
    );
    a.machine().has_members(&[&b]).await;
    b.has_members(&[a.machine()]).await;
    check_exchange(a.machine(), &b).await;
    let id = a.machine().id();
    a.machine().stopped().await;
    // It does not dial b again.
    let after = timeout(Duration::from_millis(250), a.machine().find(&b, "here")).await;
    let stopped = |why: &str| why.contains("the network has stopped");
    assert!(
        matches!(&after, Ok(Err(Error::Unavailable(why))) if stopped(why)),
        "{after:?}"
    );
    a.end();
    for i in 0..3 {
        let name = key(&format!("here {i}"));
        let found = timeout(Duration::from_millis(250), b.node.find(&id, &name)).await;
        assert!(
            matches!(found, Ok(Err(Error::Unavailable(_)))),
            "find {i}: {found:?}"
        );
    }
    timeout(Duration::from_secs(2), b.has_connections(0))
        .await
        .expect("b sees the close");
    b.has_members(&[]).await;
}

/// a stops while a find of b waits there for its answer. The find fails at once: it is sent
/// again after the close, and a, which said that it stops, is not dialed.
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_that_stops_while_a_find_waits_there_ends_the_find_at_once() {
    let b = machine(OURS);
    let a = Process::start(
        Keypair::generate_ed25519(),
        free_port(),
        b.addresses("quic").await,
    );
    a.machine().has_members(&[&b]).await;
    b.has_members(&[a.machine()]).await;
    let id = a.machine().id();
    let name = key("wait");
    let find = b.node.find(&id, &name);
    tokio::pin!(find);
    tokio::select! {
        found = &mut find => panic!("the find ended: {found:?}"),
        () = a.machine().shop.arrived.notified() => (),
    }
    a.stop().await;
    let found = timeout(Duration::from_millis(250), find).await;
    assert!(matches!(found, Ok(Err(Error::Unavailable(_)))), "{found:?}");
}

#[test]
fn the_identity_is_private_and_a_damaged_one_is_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("peer.key");
    let first = identity(&file).unwrap().public();
    assert_eq!(identity(&file).unwrap().public(), first);
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    std::fs::write(&file, b"damaged").unwrap();
    let second = identity(&file).unwrap().public();
    assert_ne!(second, first);
    assert_eq!(identity(&file).unwrap().public(), second);
}

/// It needs a network with multicast, and macOS can ask for a permission.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a network with multicast"]
async fn mdns_finds_the_peer() {
    let (a, b) = (machine(OURS), machine(OURS));
    for one in [&a, &b] {
        let mdns = Mdns::start(one.node.id(), one.node.addresses()).unwrap();
        one.node
            .discover(vec![Arc::new(mdns) as Arc<dyn Discovery>]);
    }
    a.has_members(&[&b]).await;
    b.has_members(&[&a]).await;
    check_exchange(&a, &b).await;
}

/// Move `clock` by `d` when the discovery loops of all `machines` sleep, so that each loop makes
/// one round.
async fn advance(clock: &VirtualClock, machines: usize, d: Duration) {
    timeout(LONG, clock.pending(machines))
        .await
        .expect("the loops sleep");
    clock.advance(d);
}

/// Wait until each node has done the round that the last `advance` started. The loop sends one
/// more round only when the node took the one before it, and a node takes a round only after it
/// has done the one before it. So two more rounds are necessary.
async fn rounds_done(clock: &VirtualClock, machines: usize) {
    advance(clock, machines, ROUND).await;
    advance(clock, machines, ROUND).await;
    timeout(LONG, clock.pending(machines))
        .await
        .expect("the loops sleep");
}

/// Two machines on `clock`, connected over QUIC: b dialed a.
async fn connected_on(clock: &Arc<VirtualClock>) -> (Machine, Machine) {
    let (a, b) = (machine_on(clock), machine_on(clock));
    b.look_at(a.addresses("quic").await);
    // The first round can be over before the look_at, and the next one waits for the clock.
    advance(clock, 2, ROUND).await;
    a.has_members(&[&b]).await;
    b.has_members(&[&a]).await;
    (a, b)
}

/// The close costs one dial at the next ask, and no miss.
#[tokio::test(flavor = "multi_thread")]
async fn an_idle_member_is_closed_and_dialed_again_on_use() {
    let clock = VirtualClock::new();
    let (a, b) = connected_on(&clock).await;
    assert!(matches!(b.find(&a, "here").await, Ok(Some(_))));
    advance(&clock, 2, IDLE_CLOSE + ROUND).await;
    a.has_connections(0).await;
    b.has_connections(0).await;
    a.has_members(&[&b]).await;
    b.has_members(&[&a]).await;
    assert!(matches!(b.find(&a, "here").await, Ok(Some(_))));
    assert_eq!(*b.node.connections().borrow(), 1);
}

/// A member whose connection closed is still asked, but it is not connected: the stats count
/// only the members with an open connection.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_with_no_connection_is_not_connected() {
    let clock = VirtualClock::new();
    let (a, b) = connected_on(&clock).await;
    advance(&clock, 2, IDLE_CLOSE + ROUND).await;
    a.has_connections(0).await;
    assert_eq!(a.node.connected(), []);
    assert_eq!(a.node.askable(), [b.id()]);
    assert!(matches!(b.find(&a, "here").await, Ok(Some(_))));
    assert_eq!(b.node.connected(), [a.id()]);
}

/// A request that waits for its answer keeps its connection open in both directions: a close
/// would make it fail and be sent again, so the shop would count two calls.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_request_keeps_an_idle_connection_open() {
    let clock = VirtualClock::new();
    let (a, b) = connected_on(&clock).await;
    let mut counts = [a.node.connections(), b.node.connections()];
    for count in &mut counts {
        count.mark_unchanged();
    }
    let test = async {
        timeout(LONG, a.shop.arrived.notified())
            .await
            .expect("the find comes");
        advance(&clock, 2, IDLE_CLOSE + ROUND).await;
        rounds_done(&clock, 2).await;
        for count in &counts {
            assert!(!count.has_changed().unwrap());
            assert_eq!(*count.borrow(), 1);
        }
        a.shop.release.notify_one();
    };
    let (found, ()) = tokio::join!(b.find(&a, "wait"), test);
    assert!(matches!(found, Ok(Some(_))), "{found:?}");
    assert_eq!(a.shop.calls.load(SeqCst), 1);
    for count in &counts {
        assert!(!count.has_changed().unwrap());
    }
    // With nothing in flight, the same idle time closes it.
    advance(&clock, 2, IDLE_CLOSE + ROUND).await;
    a.has_connections(0).await;
    b.has_connections(0).await;
    a.has_members(&[&b]).await;
    b.has_members(&[&a]).await;
}

/// More than the 60 s that a peer must be idle before it can be evicted, and less than
/// `IDLE_CLOSE`.
const EVICTION_IDLE: Duration = Duration::from_secs(IDLE_CLOSE.as_secs() / 2);

/// a can keep one member open. When c connects, a closes b, the least recently used one, and b
/// stays a member. When a waits for an answer of b, nothing is closed: the cap is soft.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_member_evicts_the_least_recently_used_idle_one() {
    let clock = VirtualClock::new();
    let (a, b) = connected_on(&clock).await;
    a.node.set_open_peer_cap(1);
    assert!(matches!(a.find(&b, "here").await, Ok(Some(_))));
    advance(&clock, 2, EVICTION_IDLE).await;
    let c = machine_on(&clock);
    c.look_at(a.addresses("quic").await);
    advance(&clock, 3, ROUND).await;
    a.has_members(&[&b, &c]).await;
    b.has_connections(0).await;
    a.has_connections(1).await;
    a.has_members(&[&b, &c]).await;
    b.has_members(&[&a]).await;
    assert!(matches!(a.find(&c, "here").await, Ok(Some(_))));

    let clock = VirtualClock::new();
    let (a, b) = connected_on(&clock).await;
    a.node.set_open_peer_cap(1);
    let mut count = b.node.connections();
    count.mark_unchanged();
    let c = machine_on(&clock);
    let test = async {
        timeout(LONG, b.shop.arrived.notified())
            .await
            .expect("the find comes");
        // b is used only by the find that waits.
        advance(&clock, 3, EVICTION_IDLE).await;
        c.look_at(a.addresses("quic").await);
        advance(&clock, 3, ROUND).await;
        // a decides about an eviction before c is a member.
        a.has_members(&[&b, &c]).await;
        assert!(!count.has_changed().unwrap());
        b.shop.release.notify_one();
    };
    let (found, ()) = tokio::join!(a.find(&b, "wait"), test);
    assert!(matches!(found, Ok(Some(_))), "{found:?}");
    assert_eq!(b.shop.calls.load(SeqCst), 1);
    assert!(!count.has_changed().unwrap());
    assert_eq!(*a.node.connections().borrow(), 2);
}
