// The derived code of `Behaviour` has an arm for events of the limits, and there are none.
#![allow(unreachable_code)]

use crate::lifetimes::{Lifetimes, MAX_OPEN_PEERS};
use crate::proof::GroupKey;
use crate::wire::{
    Answer, CHUNK_BYTES, PROTOCOL, Pipe, Request, Traffic, decode_answer, decode_request,
    encode_answer, encode_request,
};
use async_trait::async_trait;
use bytes::Bytes;
use futures_util::StreamExt;
use futures_util::future::join_all;
use libp2p::core::ConnectedPoint;
use libp2p::identity::Keypair;
use libp2p::multiaddr::Protocol;
use libp2p::request_response::{
    self as rr, Message, OutboundFailure, OutboundRequestId, ProtocolSupport, ResponseChannel,
};
use libp2p::swarm::dial_opts::DialOpts;
use libp2p::swarm::{ConnectionId, DialError, NetworkBehaviour, SwarmEvent};
use libp2p::{Multiaddr, PeerId, Swarm, SwarmBuilder, connection_limits, noise, tcp, yamux};
use libp2p_ping as ping;
use slicecache_api::{
    self as api, ChunkId, Clock, Discovery, EntryKey, Error, Offer, PeerService, Result, Target,
    Transport,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

/// The time between two looks for machines that are not connected.
pub const ROUND: Duration = Duration::from_secs(5);

/// A connection closes when its peer does not prove the group key in this time.
const PROVE_WAIT: Duration = Duration::from_secs(10);

/// A machine that is not in the group is not dialed again before this time is over.
const STRANGER_REST: Duration = Duration::from_secs(300);

/// Longer than any get waits. After it the connection itself is in doubt, for example because
/// the machine sleeps.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(40);

/// Machines that have connected to here and have proved nothing yet.
const MAX_UNPROVEN: usize = 32;

/// Connections that are not encrypted yet, for each direction. Without a limit, anyone in the
/// network could use up the open files of this process.
const MAX_PENDING: u32 = 64;

/// Requests at the same time on one connection, in both directions together. The limit of QUIC.
const MAX_STREAMS: usize = 256;

/// Two machines can dial each other at the same time, and one can have restarted.
const MAX_CONNECTIONS_OF_A_PEER: u32 = 4;

/// Connections of one peer that open in this time can all be connections of its new process:
/// it can dial twice at the same moment (a fixed list and mDNS), and its hello can come on
/// either one. So a hello closes only the connections that are older than this
/// ([`Task::close_older`]).
const DIAL_RACE: Duration = Duration::from_secs(2);

/// Established connections, to all machines. A hard limit against abuse: the cap of open member
/// peers of the lifetime rules is the working limit, and it is far below this one.
const MAX_ESTABLISHED: u32 = 256;

/// Calls of peers that use the store at the same time. The own builds need it too.
const MAX_SERVED: usize = 8;

/// The addresses of a member that are kept to dial it again, newest first.
const MAX_DIAL_BACK: usize = 4;

/// The time between two pings on a connection.
const PING_INTERVAL: Duration = Duration::from_secs(15);

/// A ping with no answer in this time closes its connection. Well under [`REQUEST_TIMEOUT`].
const PING_TIMEOUT: Duration = Duration::from_secs(10);

type Service = Arc<Mutex<Option<Weak<dyn PeerService>>>>;

#[derive(NetworkBehaviour)]
struct Behaviour {
    limits: connection_limits::Behaviour,
    messages: rr::Behaviour<Pipe>,
    /// Finds a dead connection with no request: QUIC has its own keep-alive, but TCP has none,
    /// and yamux sends no ping on an idle connection. See [`ping_closes`].
    ping: ping::Behaviour,
}

/// True when a ping result closes its connection: a timeout, or an I/O error of the ping
/// stream. A peer that does not know the ping protocol (slicecache 0.6.0) keeps its connection.
fn ping_closes(result: &std::result::Result<Duration, ping::Failure>) -> bool {
    match result {
        Ok(_) | Err(ping::Failure::Unsupported) => false,
        Err(ping::Failure::Timeout | ping::Failure::Other { .. }) => true,
    }
}

/// This machine in the network, and its [`Transport`]. Without a [`Node`] nothing listens.
pub struct Node {
    id: PeerId,
    group: GroupKey,
    clock: Arc<dyn Clock>,
    calls: mpsc::UnboundedSender<Call>,
    rounds: mpsc::Sender<Vec<Target>>,
    members: watch::Receiver<Vec<api::PeerId>>,
    /// The members with an open connection.
    open: watch::Receiver<Vec<api::PeerId>>,
    addresses: watch::Receiver<Vec<Multiaddr>>,
    connections: watch::Receiver<usize>,
    open_peer_cap: watch::Sender<usize>,
    service: Service,
    traffic: Arc<Traffic>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
}

/// A request to a peer.
struct Call {
    peer: PeerId,
    request: Vec<u8>,
    answer: oneshot::Sender<Result<Vec<u8>>>,
}

impl Node {
    /// Listen for QUIC and TCP on `port`; 0 is any free port for each. Nobody is dialed before
    /// [`discover`](Self::discover). Call it inside a tokio runtime.
    pub fn start(
        identity: Keypair,
        group: GroupKey,
        port: u16,
        clock: Arc<dyn Clock>,
    ) -> Result<Node> {
        let fault = |e: &dyn std::fmt::Debug| Error::Unavailable(format!("the network: {e:?}"));
        let traffic = Arc::new(Traffic::default());
        let config = rr::Config::default()
            .with_request_timeout(REQUEST_TIMEOUT)
            .with_max_concurrent_streams(MAX_STREAMS);
        let protocols = [(PROTOCOL, ProtocolSupport::Full)];
        let limits = connection_limits::ConnectionLimits::default()
            .with_max_pending_incoming(Some(MAX_PENDING))
            .with_max_pending_outgoing(Some(MAX_PENDING))
            .with_max_established(Some(MAX_ESTABLISHED));
        let behaviour = Behaviour {
            limits: connection_limits::Behaviour::new(limits),
            messages: rr::Behaviour::with_codec(Pipe(traffic.clone()), protocols, config),
            ping: ping::Behaviour::new(
                ping::Config::new()
                    .with_interval(PING_INTERVAL)
                    .with_timeout(PING_TIMEOUT),
            ),
        };
        let mut swarm = SwarmBuilder::with_existing_identity(identity)
            .with_tokio()
            .with_tcp(
                tcp::Config::default(),
                noise::Config::new,
                yamux::Config::default,
            )
            .map_err(|e| fault(&e))?
            .with_quic()
            .with_behaviour(|_| behaviour)
            .map_err(|e| fault(&e))?
            // A build can come after hours, and then the peers must be there at once. Our own
            // rules close an idle connection, on the injected clock (the module `lifetimes`).
            .with_swarm_config(|config| {
                config.with_idle_connection_timeout(Duration::from_secs(u32::MAX.into()))
            })
            .build();
        for address in [
            format!("/ip4/0.0.0.0/udp/{port}/quic-v1"),
            format!("/ip4/0.0.0.0/tcp/{port}"),
        ] {
            let address = address.parse().expect("an address");
            swarm.listen_on(address).map_err(|e| fault(&e))?;
        }

        let id = *swarm.local_peer_id();
        let (calls, called) = mpsc::unbounded_channel();
        let (rounds, targets) = mpsc::channel(1);
        let (answers, answered) = mpsc::unbounded_channel();
        let (members_tx, members) = watch::channel(Vec::new());
        let (open_tx, open) = watch::channel(Vec::new());
        let (addresses_tx, addresses) = watch::channel(Vec::new());
        let (connections_tx, connections) = watch::channel(0);
        let (open_peer_cap, _) = watch::channel(MAX_OPEN_PEERS);
        let service = Service::default();
        let task = Task {
            swarm,
            group: group.clone(),
            clock: clock.clone(),
            members: members_tx,
            open: open_tx,
            addresses: addresses_tx,
            connections: connections_tx,
            service: service.clone(),
            served: Arc::new(Semaphore::new(MAX_SERVED)),
            answers,
            waiting: HashMap::new(),
            dials: HashMap::new(),
            known: HashMap::new(),
            unproven: HashMap::new(),
            strangers: HashMap::new(),
            dial_back: HashMap::new(),
            dormant: HashSet::new(),
            lifetimes: Lifetimes::default(),
            open_peer_cap: open_peer_cap.subscribe(),
            since: HashMap::new(),
        };
        let task = tokio::spawn(task.run(called, answered, targets));
        Ok(Node {
            id,
            group,
            clock,
            calls,
            rounds,
            members,
            open,
            addresses,
            connections,
            open_peer_cap,
            service,
            traffic,
            tasks: Mutex::new(vec![task]),
        })
    }

    pub fn id(&self) -> PeerId {
        self.id
    }

    /// The addresses where this machine listens. They change with the network.
    pub fn addresses(&self) -> watch::Receiver<Vec<Multiaddr>> {
        self.addresses.clone()
    }

    /// The peers that can be asked: connected, or dialed again on the next ask.
    pub fn members(&self) -> watch::Receiver<Vec<api::PeerId>> {
        self.members.clone()
    }

    /// The number of open connections, to all machines. For tests: they wait for a count.
    #[doc(hidden)]
    pub fn connections(&self) -> watch::Receiver<usize> {
        self.connections.clone()
    }

    /// The number of open member peers above which the least recently used idle one closes. For
    /// tests: it is not a setting, and nothing reads it from flags, env or TOML.
    #[doc(hidden)]
    pub fn set_open_peer_cap(&self, cap: usize) {
        self.open_peer_cap.send_replace(cap);
    }

    /// Answer the peers with `service`. Before this they get a miss.
    pub fn serve(&self, service: Weak<dyn PeerService>) {
        *self.service.lock().unwrap() = Some(service);
    }

    /// Connect to the machines that `discoveries` find, now and in each [`ROUND`].
    pub fn discover(&self, discoveries: Vec<Arc<dyn Discovery>>) {
        let (rounds, clock) = (self.rounds.clone(), self.clock.clone());
        let task = tokio::spawn(async move {
            loop {
                let mut targets = Vec::new();
                let found = discoveries.iter().map(|discovery| discovery.targets());
                for found in join_all(found).await {
                    targets.extend(found);
                }
                if rounds.send(targets).await.is_err() {
                    return;
                }
                clock.sleep(ROUND).await;
            }
        });
        self.tasks.lock().unwrap().push(task);
    }

    async fn call(&self, peer: &api::PeerId, request: Request) -> Result<Answer> {
        let unknown = |_| Error::BadInput(format!("{:?} is not a peer id", peer.0));
        let peer = peer.0.parse().map_err(unknown)?;
        let request = encode_request(&request, &self.group.proof(&self.id, &peer));
        let (answer, answered) = oneshot::channel();
        let call = Call {
            peer,
            request,
            answer,
        };
        let gone = || Error::Unavailable("the network has stopped".into());
        self.calls.send(call).map_err(|_| gone())?;
        let bytes = answered.await.map_err(|_| gone())??;
        match decode_answer(&bytes) {
            Some(Answer::Failed) => Err(Error::Unavailable("the peer has a fault".into())),
            Some(answer) => Ok(answer),
            None => Err(wrong_answer()),
        }
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        for task in self.tasks.lock().unwrap().iter() {
            task.abort();
        }
    }
}

fn wrong_answer() -> Error {
    Error::Damaged("the answer of a peer makes no sense".into())
}

#[async_trait]
impl Transport for Node {
    /// The members with an open connection.
    fn connected(&self) -> Vec<api::PeerId> {
        self.open.borrow().clone()
    }

    /// The members: connected, or dialed again on the next ask.
    fn askable(&self) -> Vec<api::PeerId> {
        self.members.borrow().clone()
    }

    async fn find(&self, peer: &api::PeerId, key: &EntryKey) -> Result<Option<Offer>> {
        match self.call(peer, Request::Find(key.clone())).await? {
            Answer::Offer(offer) => Ok(Some(offer)),
            Answer::Missing => Ok(None),
            _ => Err(wrong_answer()),
        }
    }

    async fn fetch(&self, peer: &api::PeerId, ids: &[ChunkId]) -> Result<Vec<Bytes>> {
        match self.call(peer, Request::Fetch(ids.to_vec())).await? {
            Answer::Chunks(chunks) => Ok(chunks),
            Answer::Missing => Err(Error::Missing),
            _ => Err(wrong_answer()),
        }
    }

    fn traffic(&self) -> api::Traffic {
        api::Traffic {
            received: self.traffic.received.load(Relaxed),
            sent: self.traffic.sent.load(Relaxed),
        }
    }
}

/// Who waits for the answer to a request.
enum Waiting {
    Hello,
    Call {
        answer: oneshot::Sender<Result<Vec<u8>>>,
        /// The request, to send it again one time if its connection closes. None after that.
        again: Option<Vec<u8>>,
    },
}

struct Unproven {
    until: Duration,
    /// It connected to here.
    inbound: bool,
}

/// The peer that asked, and its answer.
type Reply = (PeerId, ResponseChannel<Vec<u8>>, Vec<u8>);

/// Owns the connections. It never waits for the store or for one peer.
struct Task {
    swarm: Swarm<Behaviour>,
    group: GroupKey,
    clock: Arc<dyn Clock>,
    members: watch::Sender<Vec<api::PeerId>>,
    /// The members that are not dormant. Each change of `members` or `dormant` sets it again
    /// ([`Task::tell_open`]).
    open: watch::Sender<Vec<api::PeerId>>,
    addresses: watch::Sender<Vec<Multiaddr>>,
    connections: watch::Sender<usize>,
    service: Service,
    served: Arc<Semaphore>,
    /// For finished answers. Only the swarm can send them.
    answers: mpsc::UnboundedSender<Reply>,
    waiting: HashMap<OutboundRequestId, Waiting>,
    /// Dials to a machine with no known id: the address, and the ones to try after it.
    dials: HashMap<ConnectionId, (Multiaddr, VecDeque<Multiaddr>)>,
    /// Who answered at an address. It can be this machine.
    known: HashMap<Multiaddr, PeerId>,
    /// Connected, but the group key is not proved.
    unproven: HashMap<PeerId, Unproven>,
    /// Not in the group, and the time when they may be dialed again.
    strangers: HashMap<PeerId, Duration>,
    /// Where a peer can be dialed, newest first: from targets, from outbound connections, and
    /// from the remote address of inbound ones (both transports dial from the listen port).
    /// Only for members and for peers that are connected.
    dial_back: HashMap<PeerId, VecDeque<Multiaddr>>,
    /// Members with no connection. The next ask dials them; a failed dial removes them.
    dormant: HashSet<PeerId>,
    /// When an open member is idle, and which one to close to make room.
    lifetimes: Lifetimes<PeerId>,
    open_peer_cap: watch::Receiver<usize>,
    /// Each open connection: its peer, and when it opened.
    since: HashMap<ConnectionId, (PeerId, Duration)>,
}

impl Task {
    async fn run(
        mut self,
        mut called: mpsc::UnboundedReceiver<Call>,
        mut answered: mpsc::UnboundedReceiver<Reply>,
        mut targets: mpsc::Receiver<Vec<Target>>,
    ) {
        loop {
            tokio::select! {
                event = self.swarm.select_next_some() => self.on_event(event),
                Some(call) = called.recv() => self.on_call(call),
                Some((peer, channel, answer)) = answered.recv() => {
                    self.lifetimes.ended(peer);
                    self.reply(channel, answer);
                }
                Some(targets) = targets.recv() => self.on_round(targets),
            }
        }
    }

    /// Each call is a find or a fetch, so it is a use of the peer. A resend is not one more use.
    fn on_call(&mut self, call: Call) {
        let again = Some(call.request.clone());
        self.ask(call.peer, call.request, call.answer, again);
        self.lifetimes.used(call.peer, self.clock.now());
    }

    /// Send on a connection of `peer`. A dormant member is dialed first, and the request goes on
    /// the new connection. Other peers that are not connected get no dial.
    fn ask(
        &mut self,
        peer: PeerId,
        request: Vec<u8>,
        answer: oneshot::Sender<Result<Vec<u8>>>,
        again: Option<Vec<u8>>,
    ) {
        let addresses = if self.swarm.is_connected(&peer) {
            Vec::new()
        } else if self.dormant.contains(&peer) {
            let book = self.dial_back.get(&peer).into_iter().flatten();
            book.cloned().collect()
        } else {
            let gone = Error::Unavailable("the peer is not connected".into());
            let _ = answer.send(Err(gone)); // the get can be over
            return;
        };
        let messages = &mut self.swarm.behaviour_mut().messages;
        let id = messages.send_request_with_addresses(&peer, request, addresses);
        self.waiting.insert(id, Waiting::Call { answer, again });
        self.lifetimes.started(peer);
    }

    fn send(&mut self, peer: &PeerId, request: Vec<u8>, waiting: Waiting) {
        let id = self
            .swarm
            .behaviour_mut()
            .messages
            .send_request(peer, request);
        self.waiting.insert(id, waiting);
    }

    fn on_round(&mut self, targets: Vec<Target>) {
        let now = self.clock.now();
        self.strangers.retain(|_, until| *until > now);
        let late = self
            .unproven
            .iter()
            .filter(|(_, unproven)| unproven.until <= now);
        for peer in late.map(|(peer, _)| *peer).collect::<Vec<_>>() {
            self.close(&peer);
        }
        // Either side may do it. The close makes the peer dormant, and the next ask dials it.
        for peer in self.lifetimes.to_close_idle(now) {
            if self.dial_back.contains_key(&peer) {
                tracing::debug!("the connection to {peer} closes: nobody used it for a long time");
                self.close(&peer);
            }
        }
        for target in targets {
            let addresses = target.addresses.iter();
            let addresses = addresses.filter_map(|address| address.parse().ok());
            match target.peer {
                Some(peer) => {
                    if let Ok(peer) = peer.0.parse() {
                        self.dial_peer(peer, addresses.collect());
                    }
                }
                None => self.dial_any(addresses.collect()),
            }
        }
    }

    /// All addresses at the same time; the first one that works stays. A dormant member is not
    /// dialed: a round must not undo a close that the other side made. The next ask dials it.
    fn dial_peer(&mut self, peer: PeerId, addresses: Vec<Multiaddr>) {
        if self.is_member(&peer) {
            for address in addresses.iter().rev() {
                self.remember(peer, address.clone());
            }
        }
        let me = *self.swarm.local_peer_id();
        if peer == me
            || self.swarm.is_connected(&peer)
            || self.strangers.contains_key(&peer)
            || self.dormant.contains(&peer)
        {
            return;
        }
        let dial = DialOpts::peer_id(peer).addresses(addresses).build();
        if let Err(e) = self.swarm.dial(dial) {
            tracing::debug!("{peer} is not dialed: {e}"); // such as: the last dial still runs
        }
    }

    /// One address after the other, because libp2p takes only one when it does not know the id.
    fn dial_any(&mut self, mut addresses: VecDeque<Multiaddr>) {
        let me = *self.swarm.local_peer_id();
        let runs = |address| self.dials.values().any(|(now, _)| now == address);
        let done = |address| {
            self.known.get(address).is_some_and(|peer| {
                *peer == me
                    || self.swarm.is_connected(peer)
                    || self.strangers.contains_key(peer)
                    || self.dormant.contains(peer)
            })
        };
        if addresses
            .iter()
            .any(|address| runs(address) || done(address))
        {
            return;
        }
        while let Some(address) = addresses.pop_front() {
            let dial = DialOpts::unknown_peer_id().address(address.clone()).build();
            let connection = dial.connection_id();
            match self.swarm.dial(dial) {
                Ok(()) => {
                    self.dials.insert(connection, (address, addresses));
                    return;
                }
                Err(e) => tracing::debug!("{address} is not dialed: {e}"),
            }
        }
    }

    /// A connection to the member `peer` is open. When this makes too many open member peers,
    /// the least recently used idle one closes. A peer with no address to dial stays. Each open
    /// member has an address in normal use: the remote address of an inbound connection is kept
    /// too ([`Task::remember`]), and it can be a port where the peer does not listen, for
    /// example behind NAT. So a peer that this machine cannot dial again can close too; it
    /// comes back when it dials here.
    fn opened(&mut self, peer: PeerId) {
        let now = self.clock.now();
        self.lifetimes.opened(peer, now);
        self.lifetimes.cap = *self.open_peer_cap.borrow();
        if let Some(old) = self.lifetimes.to_evict(now)
            && self.dial_back.contains_key(&old)
        {
            tracing::debug!("the connection to {old} closes: it is the least recently used one");
            self.close(&old);
        }
    }

    fn close(&mut self, peer: &PeerId) {
        let _ = self.swarm.disconnect_peer_id(*peer); // it can be gone already
    }

    /// `peer` said hello on `hello`. Only a process that does not have this machine as a member
    /// says hello: a process that started again, or one that forgot this machine after it lost
    /// all its connections to it. So the connections of `peer` that opened more than
    /// [`DIAL_RACE`] before `hello` are of no use to it, and close here. Without this, a dead
    /// connection of an old process stays open until the QUIC idle time or a ping finds it, and
    /// request-response sends every second request on it. The new process cannot reset it: it
    /// does not know the connection ids of the old process. A live process that opens one more
    /// connection says no hello, so nothing that it uses closes. A request of this machine on
    /// a closed connection fails with a close, and is sent again one time.
    fn close_older(&mut self, peer: PeerId, hello: ConnectionId) {
        let Some(&(_, new)) = self.since.get(&hello) else {
            return; // it has closed
        };
        let older = self
            .since
            .iter()
            .filter(|(_, (one, opened))| *one == peer && new.saturating_sub(*opened) > DIAL_RACE);
        for connection in older.map(|(id, _)| *id).collect::<Vec<_>>() {
            tracing::info!(
                "an older connection to the peer {peer} closes: the peer said hello on a new one"
            );
            self.since.remove(&connection); // so that a second hello does not close it again
            self.swarm.close_connection(connection);
        }
    }

    fn stranger(&mut self, peer: PeerId, why: &str) {
        tracing::info!("{peer} is not in our group: {why}");
        self.strangers
            .insert(peer, self.clock.now() + STRANGER_REST);
        // It must not stay as a dormant member that the next ask dials.
        self.forget(&peer);
        self.close(&peer);
    }

    /// Not a member any more, and not dialed again.
    fn forget(&mut self, peer: &PeerId) {
        self.dormant.remove(peer);
        self.dial_back.remove(peer);
        if self.is_member(peer) {
            let gone = peer.to_string();
            self.members
                .send_modify(|members| members.retain(|member| member.0 != gone));
        }
        self.tell_open();
    }

    /// Set the members with an open connection: all members that are not dormant.
    fn tell_open(&self) {
        let dormant: HashSet<String> = self.dormant.iter().map(ToString::to_string).collect();
        let members = self.members.borrow();
        let open = members.iter().filter(|member| !dormant.contains(&member.0));
        let open: Vec<_> = open.cloned().collect();
        drop(members);
        self.open.send_if_modified(|now| {
            let changed = *now != open;
            *now = open;
            changed
        });
    }

    /// Keep `address` to dial `peer` again.
    fn remember(&mut self, peer: PeerId, mut address: Multiaddr) {
        if let Some(Protocol::P2p(_)) = address.iter().last() {
            address.pop();
        }
        let book = self.dial_back.entry(peer).or_default();
        book.retain(|known| *known != address);
        book.push_front(address);
        book.truncate(MAX_DIAL_BACK);
    }

    fn is_member(&self, peer: &PeerId) -> bool {
        let peer = peer.to_string();
        self.members.borrow().iter().any(|member| member.0 == peer)
    }

    fn on_event(&mut self, event: SwarmEvent<BehaviourEvent>) {
        match event {
            SwarmEvent::NewListenAddr { .. }
            | SwarmEvent::ExpiredListenAddr { .. }
            | SwarmEvent::ListenerClosed { .. } => {
                let now = self.swarm.listeners().cloned().collect();
                self.addresses.send_replace(now);
            }
            SwarmEvent::ConnectionEstablished {
                peer_id,
                connection_id,
                endpoint,
                num_established,
                ..
            } => {
                self.connections.send_modify(|count| *count += 1);
                if let Some((address, _)) = self.dials.remove(&connection_id) {
                    self.known.insert(address, peer_id);
                }
                let inbound = endpoint.is_listener();
                let member = self.is_member(&peer_id);
                let new = !member && !self.unproven.contains_key(&peer_id);
                let strangers = self.unproven.values().filter(|one| one.inbound).count();
                if num_established.get() > MAX_CONNECTIONS_OF_A_PEER
                    || (new && inbound && strangers >= MAX_UNPROVEN)
                {
                    self.swarm.close_connection(connection_id);
                    return;
                }
                self.since
                    .insert(connection_id, (peer_id, self.clock.now()));
                let address = match endpoint {
                    ConnectedPoint::Dialer { address, .. } => address,
                    ConnectedPoint::Listener { send_back_addr, .. } => send_back_addr,
                };
                self.remember(peer_id, address);
                self.dormant.remove(&peer_id);
                self.tell_open();
                if member {
                    self.opened(peer_id);
                }
                if new {
                    let until = self.clock.now() + PROVE_WAIT;
                    self.unproven.insert(peer_id, Unproven { until, inbound });
                }
                if !member {
                    let proof = self.group.proof(self.swarm.local_peer_id(), &peer_id);
                    let hello = encode_request(&Request::Hello, &proof);
                    self.send(&peer_id, hello, Waiting::Hello);
                }
            }
            SwarmEvent::ConnectionClosed {
                peer_id,
                connection_id,
                num_established,
                ..
            } => {
                self.since.remove(&connection_id);
                if num_established == 0 {
                    self.unproven.remove(&peer_id);
                    self.lifetimes.closed(peer_id);
                    if !self.is_member(&peer_id) {
                        self.dial_back.remove(&peer_id);
                    } else if self.dial_back.contains_key(&peer_id) {
                        tracing::info!(
                            "the peer {peer_id} is not connected: the next ask dials it"
                        );
                        self.dormant.insert(peer_id);
                    } else {
                        tracing::info!("the peer {peer_id} is gone");
                        self.forget(&peer_id);
                    }
                    self.tell_open();
                }
                // After the change of the members, so that a test that sees the count sees it too.
                self.connections.send_modify(|count| *count -= 1);
            }
            SwarmEvent::OutgoingConnectionError {
                connection_id,
                error,
                ..
            } => {
                let Some((address, next)) = self.dials.remove(&connection_id) else {
                    return;
                };
                if matches!(error, DialError::LocalPeerId { .. }) {
                    self.known.insert(address, *self.swarm.local_peer_id());
                    return;
                }
                tracing::debug!("{address} does not answer: {error}");
                self.known.remove(&address);
                self.dial_any(next);
            }
            SwarmEvent::Behaviour(BehaviourEvent::Messages(event)) => self.on_message(event),
            // A ping is no use of a peer.
            SwarmEvent::Behaviour(BehaviourEvent::Ping(event)) if ping_closes(&event.result) => {
                tracing::debug!("a connection to {} is dead: {:?}", event.peer, event.result);
                self.swarm.close_connection(event.connection);
            }
            _ => (),
        }
    }

    fn on_message(&mut self, event: rr::Event<Vec<u8>, Vec<u8>>) {
        match event {
            rr::Event::Message {
                peer,
                connection_id,
                message,
            } => match message {
                Message::Request {
                    request, channel, ..
                } => self.on_request(peer, connection_id, &request, channel),
                Message::Response {
                    request_id,
                    response,
                } => match self.waiting.remove(&request_id) {
                    Some(Waiting::Hello) => self.on_hello(peer, &response),
                    Some(Waiting::Call { answer, .. }) => {
                        self.lifetimes.ended(peer);
                        _ = answer.send(Ok(response));
                    }
                    None => (),
                },
            },
            rr::Event::OutboundFailure {
                peer,
                request_id,
                error,
                ..
            } => {
                match error {
                    OutboundFailure::UnsupportedProtocols => {
                        self.stranger(peer, "it is another program, or another version");
                    }
                    OutboundFailure::Timeout => self.close(&peer),
                    OutboundFailure::DialFailure
                        if self.dormant.contains(&peer) && !self.swarm.is_connected(&peer) =>
                    {
                        tracing::info!("the peer {peer} is gone: it cannot be dialed again");
                        self.forget(&peer);
                    }
                    _ => (),
                }
                let Some(Waiting::Call { answer, again }) = self.waiting.remove(&request_id) else {
                    return;
                };
                self.lifetimes.ended(peer);
                match (error, again) {
                    // A close is no fault of the peer, for example a close by the other side.
                    (OutboundFailure::ConnectionClosed, Some(request)) => {
                        tracing::debug!("a request to {peer} is sent again: its connection closed");
                        self.ask(peer, request, answer, None);
                    }
                    (error, _) => {
                        let text = format!("a request to a peer failed: {error}");
                        let _ = answer.send(Err(Error::Unavailable(text))); // the get can be over
                    }
                }
            }
            _ => (),
        }
    }

    fn on_hello(&mut self, peer: PeerId, answer: &[u8]) {
        let me = *self.swarm.local_peer_id();
        match decode_answer(answer) {
            Some(Answer::Hello(proof)) if self.group.check(&proof, &peer, &me) => {
                self.unproven.remove(&peer);
                self.strangers.remove(&peer);
                if self.swarm.is_connected(&peer) && !self.is_member(&peer) {
                    tracing::info!("the peer {peer} is connected");
                    // Before the change of the members, so that a test that sees the new member
                    // sees the eviction that it caused.
                    self.opened(peer);
                    let member = api::PeerId(peer.to_string());
                    self.members.send_modify(|members| members.push(member));
                    self.tell_open();
                }
            }
            _ => self.stranger(peer, "it has another group key"),
        }
    }

    /// The proof is checked before anything else is done with the request. It came on
    /// `connection`.
    fn on_request(
        &mut self,
        peer: PeerId,
        connection: ConnectionId,
        request: &[u8],
        channel: ResponseChannel<Vec<u8>>,
    ) {
        let me = *self.swarm.local_peer_id();
        let request = match decode_request(request) {
            Some((request, proof)) if self.group.check(&proof, &peer, &me) => request,
            _ => return self.stranger(peer, "it has another group key"),
        };
        if request == Request::Hello {
            self.close_older(peer, connection);
            let answer = encode_answer(&Answer::Hello(self.group.proof(&me, &peer)));
            return self.reply(channel, answer.expect("a short answer"));
        }
        // A find or a fetch. It is in flight until its answer goes through `answers`.
        self.lifetimes.started(peer);
        self.lifetimes.used(peer, self.clock.now());
        let service = self.service.lock().unwrap().clone();
        let (served, answers) = (self.served.clone(), self.answers.clone());
        tokio::spawn(async move {
            let _permit = served.acquire_owned().await;
            let answer = match service.and_then(|service| service.upgrade()) {
                Some(service) => serve(&*service, request).await,
                None => Answer::Missing,
            };
            let answer = encode_answer(&answer).or_else(|e| {
                tracing::warn!("an entry cannot go to a peer: {e}");
                encode_answer(&Answer::Missing)
            });
            let _ = answers.send((peer, channel, answer.expect("a short answer")));
        });
    }

    fn reply(&mut self, channel: ResponseChannel<Vec<u8>>, answer: Vec<u8>) {
        let _ = self
            .swarm
            .behaviour_mut()
            .messages
            .send_response(channel, answer); // the peer can be gone
    }
}

async fn serve(service: &dyn PeerService, request: Request) -> Answer {
    let answer = match &request {
        Request::Hello => unreachable!("it needs no service"),
        Request::Find(key) => {
            let offer = service.offer(key).await;
            offer.map(|offer| offer.map_or(Answer::Missing, Answer::Offer))
        }
        Request::Fetch(ids) => {
            let chunks = service.chunks(ids, CHUNK_BYTES).await;
            chunks.map(Answer::Chunks)
        }
    };
    answer.unwrap_or_else(|e| match e {
        Error::Missing => Answer::Missing,
        // Only this entry has a fault, so the peer can go on to ask for others.
        Error::Damaged(why) => {
            tracing::warn!("an entry that a peer wants is damaged here: {why}");
            Answer::Missing
        }
        e => {
            tracing::warn!("a peer gets no data because of a fault: {e}");
            Answer::Failed
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ping_timeout_or_error_closes_and_an_unknown_ping_does_not() {
        assert!(!ping_closes(&Ok(Duration::from_millis(3))));
        assert!(ping_closes(&Err(ping::Failure::Timeout)));
        let error = Box::new(std::io::Error::other("the stream broke"));
        assert!(ping_closes(&Err(ping::Failure::Other { error })));
        assert!(!ping_closes(&Err(ping::Failure::Unsupported)));
    }
}
