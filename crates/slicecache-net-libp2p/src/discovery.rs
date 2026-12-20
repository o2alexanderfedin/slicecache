use async_trait::async_trait;
use futures_util::future::{join_all, poll_fn};
use libp2p::core::transport::ListenerId;
use libp2p::mdns;
use libp2p::swarm::behaviour::{ExpiredListenAddr, FromSwarm, NewListenAddr};
use libp2p::swarm::{NetworkBehaviour, ToSwarm};
use libp2p::{Multiaddr, PeerId};
use slicecache_api::{Discovery, Target};
use std::collections::HashMap;
use std::io::Result;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Machines that the user lists as `host:port`. The own machine can be in the list.
pub struct FixedList(pub Vec<String>);

#[async_trait]
impl Discovery for FixedList {
    /// Looks the names up each time, because the address of a machine can change.
    async fn targets(&self) -> Vec<Target> {
        // All at the same time, because a name that does not exist can take seconds.
        let lookups = self.0.iter().map(tokio::net::lookup_host);
        let mut targets = Vec::new();
        for (host, found) in self.0.iter().zip(join_all(lookups).await) {
            let found = match found {
                Ok(found) => found.filter(SocketAddr::is_ipv4).collect::<Vec<_>>(),
                Err(e) => {
                    tracing::debug!("the peer {host} has no address now: {e}");
                    continue;
                }
            };
            let quic = found
                .iter()
                .map(|to| format!("/ip4/{}/udp/{}/quic-v1", to.ip(), to.port()));
            let tcp = found
                .iter()
                .map(|to| format!("/ip4/{}/tcp/{}", to.ip(), to.port()));
            targets.push(Target {
                peer: None,
                addresses: quic.chain(tcp).collect(),
            });
        }
        targets
    }
}

/// Anyone in the network can announce peers that do not exist.
const MAX_FOUND: usize = 256;

type Found = Arc<Mutex<HashMap<PeerId, Vec<Multiaddr>>>>;

/// Machines in the same network, found with multicast DNS.
pub struct Mdns {
    found: Found,
    task: JoinHandle<()>,
}

impl Mdns {
    /// Tell the network that `id` listens on `addresses`, and look for others. Call it inside a
    /// tokio runtime.
    pub fn start(id: PeerId, addresses: watch::Receiver<Vec<Multiaddr>>) -> Result<Mdns> {
        let mdns = mdns::tokio::Behaviour::new(mdns::Config::default(), id)?;
        let found = Found::default();
        let task = tokio::spawn(run(mdns, addresses, found.clone()));
        Ok(Mdns { found, task })
    }
}

impl Drop for Mdns {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// libp2p wants this behaviour inside of the swarm. It needs only the listen addresses from it,
/// so it can be a [`Discovery`] like the others.
async fn run(
    mut mdns: mdns::tokio::Behaviour,
    mut addresses: watch::Receiver<Vec<Multiaddr>>,
    found: Found,
) {
    let listener_id = ListenerId::next();
    let mut told = Vec::new();
    addresses.mark_changed();
    loop {
        let event = tokio::select! {
            event = poll_fn(|cx| mdns.poll(cx)) => event,
            changed = addresses.changed() => {
                if changed.is_err() {
                    return; // the node is gone
                }
                let now = addresses.borrow_and_update().clone();
                for addr in now.iter().filter(|addr| !told.contains(*addr)) {
                    let new = NewListenAddr { listener_id, addr };
                    mdns.on_swarm_event(FromSwarm::NewListenAddr(new));
                }
                for addr in told.iter().filter(|addr| !now.contains(*addr)) {
                    let old = ExpiredListenAddr { listener_id, addr };
                    mdns.on_swarm_event(FromSwarm::ExpiredListenAddr(old));
                }
                told = now;
                continue;
            }
        };
        let mut found = found.lock().unwrap();
        match event {
            ToSwarm::GenerateEvent(mdns::Event::Discovered(list)) => {
                for (peer, address) in list {
                    if found.len() < MAX_FOUND || found.contains_key(&peer) {
                        found.entry(peer).or_default().push(address);
                    }
                }
            }
            ToSwarm::GenerateEvent(mdns::Event::Expired(list)) => {
                for (peer, address) in list {
                    if let Some(known) = found.get_mut(&peer) {
                        known.retain(|known| *known != address);
                    }
                }
                found.retain(|_, known| !known.is_empty());
            }
            _ => (), // the same addresses again, one by one
        }
    }
}

#[async_trait]
impl Discovery for Mdns {
    async fn targets(&self) -> Vec<Target> {
        let found = self.found.lock().unwrap();
        let target = |(peer, addresses): (&PeerId, &Vec<Multiaddr>)| Target {
            peer: Some(slicecache_api::PeerId(peer.to_string())),
            addresses: addresses.iter().map(Multiaddr::to_string).collect(),
        };
        found.iter().map(target).collect()
    }
}
