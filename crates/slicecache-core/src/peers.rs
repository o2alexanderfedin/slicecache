use async_trait::async_trait;
use slicecache_api::{EntryKey, PeerId, PeerLookup, Transport};
use std::sync::Arc;

/// Every peer that can be asked may have every entry.
pub struct AskAllPeers(pub Arc<dyn Transport>);

#[async_trait]
impl PeerLookup for AskAllPeers {
    async fn candidates(&self, _: &EntryKey) -> Vec<PeerId> {
        self.0.askable()
    }
}
