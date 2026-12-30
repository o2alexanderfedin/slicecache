//! The exchange of entries with peers: get one after a local miss, and give one to a peer.

use crate::commit::Origin;
use crate::engine::{Engine, Tally, add, blocking, fault, reach};
use crate::room::{Held, Room};
use async_trait::async_trait;
use bytes::Bytes;
use futures_util::future::{Either, select};
use futures_util::stream::{FuturesUnordered, StreamExt};
use slicecache_api::{Blob, ChunkId, EntryKey, Error, Hit, Offer, PeerId, PeerService, Result};
use std::collections::HashMap;
use std::pin::pin;
use std::sync::Mutex;
use std::time::Duration;

/// A peer says in this time if it has an entry, or the get goes on without it.
pub const FIND_WAIT: Duration = Duration::from_secs(1);

/// A get has its entry from the peers in this time, or it is a miss. This holds for all of them
/// together, also when one sends chunk after chunk slowly. sccache itself waits for 60 s.
pub const COPY_WAIT: Duration = Duration::from_secs(30);

/// A peer sends one batch of chunks (at most 1 MiB) in this time, or the copy goes on without
/// it. This is the deadline of each fetch; [`COPY_WAIT`] stays the limit of the whole get.
pub const FETCH_CEILING: Duration = Duration::from_secs(10);

/// A peer that failed is not asked again before this time is over. If it were, each miss of a
/// build would wait for it.
pub const REST: Duration = Duration::from_secs(30);

/// The chunks that a copy holds in memory at a time: 2 MiB on average, at most 8 MiB.
const CHUNKS: usize = 256;

/// The peers that failed, each with the time when it may be asked again.
#[derive(Default)]
pub(crate) struct Resting(Mutex<HashMap<PeerId, Duration>>);

impl Resting {
    fn add(&self, peer: PeerId, until: Duration) {
        self.0.lock().unwrap().insert(peer, until);
    }

    fn has(&self, peer: &PeerId, now: Duration) -> bool {
        let mut resting = self.0.lock().unwrap();
        resting.retain(|_, until| *until > now);
        resting.contains_key(peer)
    }
}

/// Why a copy failed.
enum Fault {
    Peer(PeerFault),
    /// Another peer would not help.
    Here(Error),
}

/// What a peer did wrong.
enum PeerFault {
    /// It gave no answer within its deadline.
    Late,
    /// It answered with an error, or with wrong data.
    Answer(Error),
}

impl std::fmt::Display for PeerFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PeerFault::Late => f.write_str("no answer in time"),
            PeerFault::Answer(e) => e.fmt(f),
        }
    }
}

/// A call that had no answer within its deadline.
struct Late;

impl Engine {
    /// Copy the entry from a peer into the store, and read it there. The time of the copy,
    /// with its commit, is the peer stage of `tally`.
    pub(crate) async fn get_from_peers(
        &self,
        key: &EntryKey,
        tally: &mut Option<Tally>,
    ) -> Option<Hit> {
        let start = tally.as_ref().map(|tally| tally.clock.now());
        let copied = self.within(COPY_WAIT, self.copy_from_any(key)).await;
        let copied =
            copied.unwrap_or_else(|Late| Err(Error::Unavailable("no answer in time".into())));
        if let (Some(tally), Some(start)) = (tally.as_mut(), start) {
            tally.stages.peer += tally.since(start);
        }
        match copied {
            Ok(true) => (),
            Ok(false) => return None,
            Err(Error::Full) => {
                add(&self.counters.refused, 1);
                return None;
            }
            Err(e) => {
                tracing::warn!("an entry of a peer is a miss because of a fault: {e}");
                add(&self.counters.errors, 1);
                fault(tally);
                return None;
            }
        }
        match self.find(key, true, tally).await {
            Ok(hit) => hit,
            Err(e) => {
                tracing::warn!("an entry of a peer cannot be read here: {e}");
                add(&self.counters.errors, 1);
                fault(tally);
                None
            }
        }
    }

    /// False when no peer gave the entry.
    async fn copy_from_any(&self, key: &EntryKey) -> Result<bool> {
        let mut peers = self.parts.peers.candidates(key).await;
        let now = self.parts.clock.now();
        peers.retain(|peer| {
            let resting = self.resting.has(peer, now);
            if resting {
                self.parts.peer_counters.add_skipped();
            }
            !resting
        });
        let ask = |peer: PeerId| async move {
            let find = self.parts.transport.find(&peer, key);
            (self.within(FIND_WAIT, find).await, peer)
        };
        let mut asks: FuturesUnordered<_> = peers.into_iter().map(ask).collect();
        // True after a copy of this get failed because of a fault of its peer.
        let mut failed = false;
        while let Some((found, peer)) = asks.next().await {
            let found = found.map_err(|Late| PeerFault::Late);
            let offer = match found.and_then(|found| found.map_err(PeerFault::Answer)) {
                Ok(Some(offer)) => offer,
                Ok(None) => continue,
                Err(why) => {
                    self.rest(peer, why);
                    continue;
                }
            };
            // It rests also when this get ends in the middle of the copy, because then the peer
            // was too slow.
            if failed {
                self.parts.peer_counters.add_switch();
            }
            let slow = RestOnDrop(Some((self, peer.clone())));
            let copied = self.copy(&peer, key, offer).await;
            slow.disarm();
            match copied {
                Ok((blob, space)) => {
                    self.commit_blob(key, blob, space, Origin::Copy).await?;
                    return Ok(true);
                }
                Err(Fault::Peer(why)) => {
                    failed |= !matches!(why, PeerFault::Answer(Error::Missing));
                    self.rest(peer, why);
                }
                Err(Fault::Here(e)) => return Err(e),
            }
        }
        Ok(false)
    }

    /// Write the blob of `offer` as a put does. A chunk that is here already is put again too,
    /// because only then a collection that runs keeps it.
    async fn copy(
        &self,
        peer: &PeerId,
        key: &EntryKey,
        offer: Offer,
    ) -> std::result::Result<(Blob, Option<Held>), Fault> {
        let limit = self.limits.max_entry_bytes;
        if offer.len > limit {
            return Err(Fault::Here(Error::TooLarge { limit }));
        }
        let wrong = |what: &str| Fault::Peer(PeerFault::Answer(Error::Damaged(what.into())));
        let store = self.parts.store.clone();
        let chunker = self.parts.chunkers.for_namespace(key.namespace());
        let mut space = self.room.as_ref().map(Room::for_put);
        let begin = blocking(move || {
            reach(&mut space, offer.len)?;
            Ok((store.begin(chunker)?, space))
        });
        let (mut writer, space) = begin.await.map_err(Fault::Here)?;

        let mut len = 0;
        for ids in offer.chunks.chunks(CHUNKS) {
            let (mut chunks, mut missing) = self.local_chunks(ids).await.map_err(Fault::Here)?;
            while !missing.is_empty() {
                let fetched = self.parts.transport.fetch(peer, &missing);
                let fetched = self.within(FETCH_CEILING, fetched).await;
                let fetched = fetched.map_err(|Late| Fault::Peer(PeerFault::Late))?;
                let fetched = fetched.map_err(|e| Fault::Peer(PeerFault::Answer(e)))?;
                if fetched.is_empty() || fetched.len() > missing.len() {
                    return Err(wrong("a peer sent another number of chunks"));
                }
                let ids = missing.drain(..fetched.len());
                chunks.extend(ids.zip(fetched));
            }
            len += ids.iter().map(|id| chunks[id].len() as u64).sum::<u64>();
            if len > offer.len {
                return Err(wrong("the chunks of a peer are longer than its entry"));
            }
            let ids = ids.to_vec();
            let pushed = blocking(move || {
                for id in &ids {
                    writer.push_chunk(id, &chunks[id])?;
                }
                Ok(writer)
            });
            writer = pushed.await.map_err(|e| match e {
                Error::Damaged(_) => {
                    add(&self.counters.bad_chunks, 1);
                    Fault::Peer(PeerFault::Answer(e))
                }
                e => Fault::Here(e),
            })?;
        }
        if len != offer.len {
            return Err(wrong("the chunks of a peer are shorter than its entry"));
        }
        let blob = blocking(move || writer.finish()).await;
        Ok((blob.map_err(Fault::Here)?, space))
    }

    /// The chunks of `ids` that are here, and the ids of the others, each one time.
    async fn local_chunks(
        &self,
        ids: &[ChunkId],
    ) -> Result<(HashMap<ChunkId, Bytes>, Vec<ChunkId>)> {
        let (store, ids) = (self.parts.store.clone(), ids.to_vec());
        blocking(move || {
            let (mut here, mut missing) = (HashMap::new(), Vec::new());
            for id in ids {
                if here.contains_key(&id) || missing.contains(&id) {
                    continue;
                }
                match store.read_chunk(&id) {
                    Ok(bytes) => _ = here.insert(id, bytes),
                    Err(_) => missing.push(id), // a damaged one too
                }
            }
            Ok((here, missing))
        })
        .await
    }

    /// Put a peer to rest after a fault, and count the fault.
    fn rest(&self, peer: PeerId, why: PeerFault) {
        match &why {
            // It has removed the entry in the meantime, and is as fast as before.
            PeerFault::Answer(Error::Missing) => return,
            PeerFault::Late => self.parts.peer_counters.add_timeout(),
            PeerFault::Answer(_) => self.parts.peer_counters.add_fault(),
        }
        tracing::warn!("the peer {} is not asked for a while: {why}", peer.0);
        self.resting.add(peer, self.parts.clock.now() + REST);
    }

    /// The answer of `call`, or [`Late`] when it has none within `d` on the injected clock. An
    /// answer that comes at the same moment as the deadline still counts.
    async fn within<T>(
        &self,
        d: Duration,
        call: impl Future<Output = T>,
    ) -> std::result::Result<T, Late> {
        match select(pin!(call), self.parts.clock.sleep(d)).await {
            Either::Left((answer, _)) => Ok(answer),
            Either::Right(_) => Err(Late),
        }
    }
}

struct RestOnDrop<'a>(Option<(&'a Engine, PeerId)>);

impl RestOnDrop<'_> {
    fn disarm(mut self) {
        self.0 = None;
    }
}

impl Drop for RestOnDrop<'_> {
    fn drop(&mut self) {
        if let Some((engine, peer)) = self.0.take() {
            let why = Error::Unavailable("a copy did not end".into());
            engine.rest(peer, PeerFault::Answer(why));
        }
    }
}

#[async_trait]
impl PeerService for Engine {
    async fn offer(&self, key: &EntryKey) -> Result<Option<Offer>> {
        let (store, index) = (self.parts.store.clone(), self.parts.index.clone());
        let (key, uses) = (key.clone(), self.uses.clone());
        let now = self.parts.clock.now();
        blocking(move || {
            let Some(entry) = index.get(&key)? else {
                return Ok(None);
            };
            // This also keeps the entry while the peer copies it.
            if let Some(uses) = uses {
                uses.hit(&key, now);
            }
            let chunks = store.chunks(&entry.root)?;
            let len = entry.len;
            Ok(Some(Offer { len, chunks }))
        })
        .await
    }

    async fn chunks(&self, ids: &[ChunkId], max_bytes: usize) -> Result<Vec<Bytes>> {
        let (store, ids) = (self.parts.store.clone(), ids.to_vec());
        blocking(move || {
            let (mut chunks, mut len) = (Vec::new(), 0);
            for id in &ids {
                if len >= max_bytes {
                    break;
                }
                match store.read_chunk(id) {
                    Ok(bytes) => {
                        len += bytes.len();
                        chunks.push(bytes);
                    }
                    Err(e) if chunks.is_empty() => return Err(e),
                    Err(_) => break, // the next call gives the error
                }
            }
            Ok(chunks)
        })
        .await
    }
}
