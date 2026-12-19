use async_trait::async_trait;
use futures_util::future::join_all;
use slicecache_api::{Discovery, EntryKey, PeerId, PeerLookup, Transport};
use std::sync::Arc;

/// Asks all known peers at the same time.
pub struct AskAllPeers {
    discovery: Arc<dyn Discovery>,
    transport: Arc<dyn Transport>,
}

impl AskAllPeers {
    pub fn new(discovery: Arc<dyn Discovery>, transport: Arc<dyn Transport>) -> Self {
        AskAllPeers {
            discovery,
            transport,
        }
    }
}

#[async_trait]
impl PeerLookup for AskAllPeers {
    async fn peers_with(&self, key: &EntryKey) -> Vec<PeerId> {
        let mut peers = self.discovery.peers();
        let answers = join_all(peers.iter().map(|p| self.transport.has_entry(p, key))).await;
        // A peer that gives an error does not have the entry for us.
        let mut has = answers.into_iter().map(|answer| answer.unwrap_or(false));
        peers.retain(|_| has.next() == Some(true));
        peers
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MemDiscovery, MemTransport};
    use slicecache_api::Namespace;

    fn key(text: &str) -> EntryKey {
        EntryKey::new(Namespace::parse("test").unwrap(), text.into()).unwrap()
    }

    #[tokio::test]
    async fn every_peer_is_asked_and_only_those_with_the_entry_are_named() {
        let [has, has_another, fails] = ["has", "another", "fails"].map(|p| PeerId(p.into()));
        let transport = Arc::new(MemTransport::default());
        transport.add_entry(has.clone(), key("key"));
        transport.add_entry(has_another.clone(), key("another key"));
        transport.add_entry(fails.clone(), key("key"));
        transport.fail_peer(fails.clone());
        let discovery = MemDiscovery(vec![fails, has_another, has.clone()]);
        let lookup = AskAllPeers::new(Arc::new(discovery), transport.clone());
        assert_eq!(lookup.peers_with(&key("key")).await, [has]);
        assert_eq!(transport.calls(), 3);
    }

    #[tokio::test]
    async fn no_peers_means_no_transport_call() {
        let transport = Arc::new(MemTransport::default());
        let discovery = Arc::new(MemDiscovery(Vec::new()));
        let lookup = AskAllPeers::new(discovery, transport.clone());
        assert_eq!(lookup.peers_with(&key("key")).await, []);
        assert_eq!(transport.calls(), 0);
    }
}
