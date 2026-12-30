//! The exchange of entries with peers: get one after a local miss, and give one to a peer.

use crate::commit::Origin;
use crate::engine::{Engine, Tally, add, blocking, fault, reach};
use crate::health::Admit;
use crate::room::{Held, Room};
use async_trait::async_trait;
use bytes::Bytes;
use futures_util::future::{Either, select};
use futures_util::stream::{FuturesUnordered, StreamExt};
use slicecache_api::{Blob, ChunkId, EntryKey, Error, Hit, Offer, PeerId, PeerService, Result};
use std::collections::HashMap;
use std::pin::pin;
use std::time::Duration;

/// A peer says in this time if it has an entry, or the get goes on without it. This is the
/// longest find deadline: a peer that answers fast gets a shorter one (see `health.rs`). The
/// finds of a get run at the same time, so a peer that does not answer adds at most its find
/// deadline to a get.
pub const FIND_WAIT: Duration = Duration::from_secs(1);

/// A get has its entry from the peers in this time, or it is a miss. This holds for all of them
/// together, also when one sends chunk after chunk slowly. sccache itself waits for 60 s.
pub const COPY_WAIT: Duration = Duration::from_secs(30);

/// A peer sends one batch of chunks (at most 1 MiB) in this time, or the copy goes on without
/// it. This is the longest fetch deadline: a peer that answers fast gets a shorter one (see
/// `health.rs`). [`COPY_WAIT`] stays the limit of the whole get.
pub const FETCH_CEILING: Duration = Duration::from_secs(10);

/// A peer with 3 faults in a row is not asked again before this time is over. If it were,
/// each miss of a build would wait for it. Each new fault after the skip makes the next skip
/// twice as long (see `health.rs`).
pub const REST: Duration = Duration::from_secs(30);

/// The chunks that a copy holds in memory at a time: 2 MiB on average, at most 8 MiB.
const CHUNKS: usize = 256;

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

/// Which push of a copy failed.
enum Pushed {
    /// The link of a chunk that is here.
    Known(Error),
    /// The push of a fetched chunk.
    Fetched(Error),
}

impl Engine {
    /// Copy the entry from a peer into the store, and serve the blob of the copy. The time of
    /// the copy and of the start of its commit is the peer stage of `tally` (the sync of the
    /// copy is not waited for).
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
        let blob = match copied {
            Ok(Some(blob)) => blob,
            Ok(None) => return None,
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
        };
        match self.serve_copy(blob, tally).await {
            Ok(hit) => hit,
            Err(e) => {
                tracing::warn!("an entry of a peer cannot be read here: {e}");
                add(&self.counters.errors, 1);
                fault(tally);
                None
            }
        }
    }

    /// The committed blob of the copy. `None` when no peer gave the entry.
    ///
    /// A skipped peer is not asked, so it adds nothing to the get. The other peers are asked
    /// at the same time, each under its find deadline, so a peer that does not answer adds at
    /// most that deadline (never more than [`FIND_WAIT`]). The first peer that has the entry
    /// gives it; each fetch of chunks has the fetch deadline of the peer.
    async fn copy_from_any(&self, key: &EntryKey) -> Result<Option<Blob>> {
        let mut peers = self.parts.peers.candidates(key).await;
        let now = self.parts.clock.now();
        let mut asked = Asked {
            engine: self,
            probes: Vec::new(),
            copying: None,
        };
        peers.retain(|peer| match self.health.admit(peer, now) {
            Admit::Ask => true,
            Admit::Probe => {
                asked.probes.push(peer.clone());
                true
            }
            Admit::Skip => {
                self.parts.peer_counters.add_skipped();
                false
            }
        });
        let ask = |peer: PeerId| async move {
            let start = self.parts.clock.now();
            let deadline = self.health.find_deadline(&peer, start);
            let found = self.within(deadline, self.parts.transport.find(&peer, key));
            let found = found.await;
            (found, self.parts.clock.now().saturating_sub(start), peer)
        };
        let mut asks: FuturesUnordered<_> = peers.into_iter().map(ask).collect();
        // True after a copy of this get failed because of a fault of its peer.
        let mut failed = false;
        while let Some((found, took, peer)) = asks.next().await {
            let found = found.map_err(|Late| PeerFault::Late);
            let offer = match found.and_then(|found| found.map_err(PeerFault::Answer)) {
                Ok(Some(offer)) => offer,
                Ok(None) => {
                    asked.ok(&peer, took);
                    continue;
                }
                Err(why) => {
                    asked.fault(&peer, why);
                    continue;
                }
            };
            if failed {
                self.parts.peer_counters.add_switch();
            }
            // A get that ends in the middle of the copy makes it a fault of the peer (`Asked`),
            // because then the peer was too slow.
            asked.copying = Some(peer.clone());
            let copied = self.copy(&peer, key, offer).await;
            asked.copying = None;
            match copied {
                Ok((blob, space)) => {
                    asked.ok(&peer, took);
                    self.commit_blob(key, blob, space, Origin::Copy).await?;
                    return Ok(Some(blob));
                }
                Err(Fault::Peer(why)) => {
                    failed |= !matches!(why, PeerFault::Answer(Error::Missing));
                    asked.fault(&peer, why);
                }
                Err(Fault::Here(e)) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Write the blob of `offer` as a put does. Each chunk that is here already is read one time
    /// (the store checks its hash on that read) and then linked by id: it is not hashed here and
    /// not put again. Each fetched chunk is hashed one time, by the writer, before it is part of
    /// the blob. A chunk that cannot be read here (missing or damaged) is fetched, so a broken
    /// local chunk heals in the same get.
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

        // The length of each chunk that the writer can link: it is here, or this copy pushed it.
        // So a chunk that comes again in a later batch is not read again.
        let mut known: HashMap<ChunkId, u64> = HashMap::new();
        let mut len = 0;
        for ids in offer.chunks.chunks(CHUNKS) {
            let ids = ids.to_vec();
            let looked = blocking(move || {
                let mut missing = Vec::new();
                for id in &ids {
                    if known.contains_key(id) || missing.contains(id) {
                        continue;
                    }
                    match writer.local_len(id)? {
                        Some(len) => _ = known.insert(*id, len),
                        None => missing.push(*id), // a damaged one too
                    }
                }
                Ok((writer, known, ids, missing))
            });
            let (looked_writer, looked_known, ids, mut missing) =
                looked.await.map_err(Fault::Here)?;
            (writer, known) = (looked_writer, looked_known);

            let mut fetched = HashMap::new();
            while !missing.is_empty() {
                // A slow answer before the deadline is no fault; it makes the next deadline
                // of the peer longer, up to FETCH_CEILING.
                let start = self.parts.clock.now();
                let deadline = self.health.fetch_deadline(peer, start);
                let answer = self.parts.transport.fetch(peer, &missing);
                let answer = self.within(deadline, answer).await;
                let answer = answer.map_err(|Late| Fault::Peer(PeerFault::Late))?;
                let answer = answer.map_err(|e| Fault::Peer(PeerFault::Answer(e)))?;
                let now = self.parts.clock.now();
                self.health.fetched(peer, now.saturating_sub(start), now);
                if answer.is_empty() || answer.len() > missing.len() {
                    return Err(wrong("a peer sent another number of chunks"));
                }
                let ids = missing.drain(..answer.len());
                fetched.extend(ids.zip(answer));
            }
            let chunk_len = |id: &ChunkId| match known.get(id) {
                Some(len) => *len,
                None => fetched[id].len() as u64,
            };
            len += ids.iter().map(chunk_len).sum::<u64>();
            if len > offer.len {
                return Err(wrong("the chunks of a peer are longer than its entry"));
            }

            let pushed = blocking(move || {
                for id in &ids {
                    if let Some(len) = known.get(id) {
                        if let Err(e) = writer.push_known(id, *len) {
                            return Ok(Err(Pushed::Known(e)));
                        }
                        continue;
                    }
                    let bytes: &Bytes = &fetched[id];
                    if let Err(e) = writer.push_chunk(id, bytes) {
                        return Ok(Err(Pushed::Fetched(e)));
                    }
                    known.insert(*id, bytes.len() as u64);
                }
                Ok(Ok((writer, known)))
            });
            (writer, known) = pushed.await.map_err(Fault::Here)?.map_err(|e| match e {
                Pushed::Fetched(e @ Error::Damaged(_)) => {
                    add(&self.counters.bad_chunks, 1);
                    Fault::Peer(PeerFault::Answer(e))
                }
                // A chunk here went away (a collection): no fault of the peer.
                Pushed::Fetched(e) | Pushed::Known(e) => Fault::Here(e),
            })?;
        }
        if len != offer.len {
            return Err(wrong("the chunks of a peer are shorter than its entry"));
        }
        let blob = blocking(move || writer.finish()).await;
        Ok((blob.map_err(Fault::Here)?, space))
    }

    /// Count a fault of `peer`, and tell its health. After 3 faults in a row the peer is
    /// skipped. [`Error::Missing`] is no fault: the peer has just removed the entry, and is as
    /// fast as before.
    fn charge(&self, peer: &PeerId, why: PeerFault) {
        let late = Error::Unavailable("no answer in time".into());
        let error = match &why {
            PeerFault::Answer(Error::Missing) => return,
            PeerFault::Late => {
                self.parts.peer_counters.add_timeout();
                &late
            }
            PeerFault::Answer(e) => {
                self.parts.peer_counters.add_fault();
                e
            }
        };
        if self.health.fault(peer, error, self.parts.clock.now()) {
            tracing::warn!("the peer {} is skipped for a while: {why}", peer.0);
        } else {
            tracing::debug!("a fault of the peer {}: {why}", peer.0);
        }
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

/// The peers that one get asks. When the get ends, it ends each probe that it did not end
/// with a success or a fault, so the next get can test that peer. A copy that the get stops in
/// the middle (the client went away, or [`COPY_WAIT`] ended) is a fault of its peer, not a
/// timeout.
struct Asked<'a> {
    engine: &'a Engine,
    /// The peers that this get tests after their skip, and has not given a result for.
    probes: Vec<PeerId>,
    /// The peer of the copy that runs.
    copying: Option<PeerId>,
}

impl Asked<'_> {
    /// `peer` did its part: it said that it has nothing, or its copy ended well. Its find took
    /// `took`.
    fn ok(&mut self, peer: &PeerId, took: Duration) {
        self.probes.retain(|probe| probe != peer);
        let now = self.engine.parts.clock.now();
        self.engine.health.found(peer, took, now);
    }

    fn fault(&mut self, peer: &PeerId, why: PeerFault) {
        // `Missing` is no result of the probe.
        if !matches!(why, PeerFault::Answer(Error::Missing)) {
            self.probes.retain(|probe| probe != peer);
        }
        self.engine.charge(peer, why);
    }
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        if let Some(peer) = self.copying.take() {
            let why = Error::Unavailable("a copy did not end".into());
            self.fault(&peer, PeerFault::Answer(why));
        }
        for peer in self.probes.drain(..) {
            self.engine.health.probe_ended(&peer);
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
