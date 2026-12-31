//! The exchange of entries with peers: get one after a local miss, and give one to a peer.

use crate::commit::Origin;
use crate::engine::{Engine, Tally, add, blocking, fault, reach};
use crate::health::{Admit, Part};
use crate::room::{Held, Room};
use async_trait::async_trait;
use bytes::Bytes;
use futures_util::future::{Either, select};
use futures_util::stream::{FuturesUnordered, StreamExt};
use slicecache_api::{
    Blob, BlobWriter, ChunkId, EntryKey, Error, Hit, Offer, PeerId, PeerService, Result,
};
use std::collections::{HashMap, VecDeque};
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
    /// It gave no answer within its deadline, which is this time.
    Late(Duration),
    /// It answered with an error, or with wrong data.
    Answer(Error),
}

impl std::fmt::Display for PeerFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PeerFault::Late(_) => f.write_str("no answer in time"),
            PeerFault::Answer(e) => e.fmt(f),
        }
    }
}

/// A call that had no answer within its deadline.
struct Late;

/// How the push of a batch of chunks ended.
enum Pushed {
    /// Each chunk that is here or came is in the writer.
    All,
    /// The link of a chunk that is here failed.
    Known(Error),
    /// The push of a fetched chunk failed.
    Fetched(Error),
    /// The chunks are longer than the entry of the offer.
    TooLong,
}

/// A copy of one offer. A copy that a peer stops goes on with the next peer that offered the
/// same chunk list.
struct Copying {
    writer: Box<dyn BlobWriter>,
    /// The length of each chunk that the writer can link: it is here, or this copy pushed it.
    /// So a chunk that comes again in a later batch is not read again.
    known: HashMap<ChunkId, u64>,
    space: Option<Held>,
    offer: Offer,
    /// The index in the chunk list of the next chunk to push.
    next: usize,
    /// The bytes of the chunks before `next`.
    len: u64,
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
    ///
    /// The finds go on while a copy runs, and each offer is kept in the order it came. When the
    /// peer of the copy fails, the copy goes on at once with the next offer: with the same
    /// writer from the same chunk when the offer has the same chunk list, else with a new
    /// writer (the chunks that the first writer took are in the store, so they are linked, not
    /// fetched again). When no offer is kept, the get waits for the finds that still run.
    async fn copy_from_any(&self, key: &EntryKey) -> Result<Option<Blob>> {
        let mut peers = self.parts.peers.candidates(key).await;
        let now = self.parts.clock.now();
        let mut asked = Asked {
            engine: self,
            probes: Vec::new(),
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
        // The offers that no copy has used yet, in the order they came.
        let mut offers = VecDeque::new();
        // The copy that the last peer did not end, for the next peer with the same offer.
        let mut left: Option<Box<Copying>> = None;
        // True after a copy of this get failed because of a fault of its peer.
        let mut failed = false;
        loop {
            let (peer, offer, took) = match offers.pop_front() {
                Some(next) => next,
                None => match asks.next().await {
                    Some(found) => match asked.answer(found) {
                        Some(next) => next,
                        None => continue,
                    },
                    None => return Ok(None),
                },
            };
            if failed {
                self.parts.peer_counters.add_switch();
            }
            let copy = match left.take() {
                Some(copy) if copy.offer == offer => copy,
                old => {
                    // First its space goes back, so the new copy can take it.
                    drop(old);
                    self.begin_copy(key, offer).await?
                }
            };
            // A get that ends while the copy waits for a fetch makes it a fault of the peer
            // (`FetchInFlight`), because then the peer was too slow.
            let copied = {
                let mut copying = pin!(self.copy(&peer, copy));
                loop {
                    if asks.is_empty() {
                        break copying.await;
                    }
                    match select(copying.as_mut(), asks.next()).await {
                        Either::Left((copied, _)) => break copied,
                        Either::Right((Some(found), _)) => offers.extend(asked.answer(found)),
                        Either::Right((None, _)) => (),
                    }
                }
            };
            match copied {
                Ok((blob, space)) => {
                    asked.ok(&peer, took);
                    self.commit_blob(key, blob, space, Origin::Copy).await?;
                    return Ok(Some(blob));
                }
                Err((copy, Fault::Peer(why))) => {
                    failed |= !matches!(why, PeerFault::Answer(Error::Missing));
                    asked.fault(&peer, Part::Copy, why);
                    left = copy;
                }
                Err((_, Fault::Here(e))) => return Err(e),
            }
        }
    }

    /// A new copy of `offer`: its space is taken and its writer is open.
    async fn begin_copy(&self, key: &EntryKey, offer: Offer) -> Result<Box<Copying>> {
        let limit = self.limits.max_entry_bytes;
        if offer.len > limit {
            return Err(Error::TooLarge { limit });
        }
        let store = self.parts.store.clone();
        let chunker = self.parts.chunkers.for_namespace(key.namespace());
        let mut space = self.room.as_ref().map(Room::for_put);
        let begin = blocking(move || {
            reach(&mut space, offer.len)?;
            Ok((store.begin(chunker)?, space, offer))
        });
        let (writer, space, offer) = begin.await?;
        Ok(Box::new(Copying {
            writer,
            known: HashMap::new(),
            space,
            offer,
            next: 0,
            len: 0,
        }))
    }

    /// Write the rest of the blob of a copy with the chunks of `peer`, as a put does. Each chunk
    /// that is here already is read one time (the store checks its hash on that read) and then
    /// linked by id: it is not hashed here and not put again. Each fetched chunk is hashed one
    /// time, by the writer, before it is part of the blob. A chunk that cannot be read here
    /// (missing or damaged) is fetched, so a broken local chunk heals in the same get.
    ///
    /// On a fault of the peer the writer keeps each chunk that came before the fault, and the
    /// copy comes back, so the next peer with the same offer goes on from there. The copy does
    /// not come back when the offer itself is wrong, or on a local fault.
    async fn copy(
        &self,
        peer: &PeerId,
        mut copy: Box<Copying>,
    ) -> std::result::Result<(Blob, Option<Held>), (Option<Box<Copying>>, Fault)> {
        let here = |e| (None, Fault::Here(e));
        let wrong = |what: &str| {
            let why = PeerFault::Answer(Error::Damaged(what.into()));
            (None, Fault::Peer(why))
        };
        while copy.next < copy.offer.chunks.len() {
            let end = copy.offer.chunks.len().min(copy.next + CHUNKS);
            let ids = copy.offer.chunks[copy.next..end].to_vec();
            let (mut writer, mut known) = (copy.writer, copy.known);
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
            let (writer, known, ids, mut missing) = looked.await.map_err(here)?;

            // The chunks that came, and the fault of the peer that stopped the fetch.
            let mut fetched = HashMap::new();
            let mut stopped = None;
            while !missing.is_empty() {
                let answer = match self.fetch(peer, &missing).await {
                    Ok(answer) => answer,
                    Err(why) => {
                        stopped = Some(why);
                        break;
                    }
                };
                if answer.is_empty() || answer.len() > missing.len() {
                    let what = "a peer sent another number of chunks";
                    stopped = Some(PeerFault::Answer(Error::Damaged(what.into())));
                    break;
                }
                let ids = missing.drain(..answer.len());
                fetched.extend(ids.zip(answer));
            }

            // Push the chunks in order, up to the first one that did not come.
            let (limit, mut len) = (copy.offer.len, copy.len);
            let pushed = blocking(move || {
                let (mut writer, mut known) = (writer, known);
                let mut n = 0;
                let result = loop {
                    let Some(id) = ids.get(n) else {
                        break Pushed::All;
                    };
                    let chunk_len = if let Some(chunk_len) = known.get(id) {
                        if let Err(e) = writer.push_known(id, *chunk_len) {
                            break Pushed::Known(e);
                        }
                        *chunk_len
                    } else if let Some(bytes) = fetched.get(id) {
                        let bytes: &Bytes = bytes;
                        if let Err(e) = writer.push_chunk(id, bytes) {
                            break Pushed::Fetched(e);
                        }
                        known.insert(*id, bytes.len() as u64);
                        bytes.len() as u64
                    } else {
                        break Pushed::All; // it did not come: the next peer sends it
                    };
                    n += 1;
                    len += chunk_len;
                    if len > limit {
                        break Pushed::TooLong;
                    }
                };
                Ok((writer, known, n, len, result))
            });
            let (writer, known, n, len, result) = pushed.await.map_err(here)?;
            (copy.writer, copy.known) = (writer, known);
            copy.next += n;
            copy.len = len;
            match result {
                Pushed::All => (),
                Pushed::TooLong => {
                    return Err(wrong("the chunks of a peer are longer than its entry"));
                }
                Pushed::Fetched(e @ Error::Damaged(_)) => {
                    add(&self.counters.bad_chunks, 1);
                    // The chunk and the rest of its batch come from the next peer.
                    return Err((Some(copy), Fault::Peer(PeerFault::Answer(e))));
                }
                // A chunk here went away (a collection): no fault of the peer.
                Pushed::Fetched(e) | Pushed::Known(e) => return Err(here(e)),
            }
            if let Some(why) = stopped {
                return Err((Some(copy), Fault::Peer(why)));
            }
        }
        if copy.len != copy.offer.len {
            return Err(wrong("the chunks of a peer are shorter than its entry"));
        }
        let (writer, space) = (copy.writer, copy.space);
        let blob = blocking(move || writer.finish()).await;
        Ok((blob.map_err(here)?, space))
    }

    /// One fetch of chunks from `peer`, under its fetch deadline. A slow answer before the
    /// deadline is no fault; it makes the next deadline of the peer longer, up to
    /// [`FETCH_CEILING`].
    async fn fetch(
        &self,
        peer: &PeerId,
        ids: &[ChunkId],
    ) -> std::result::Result<Vec<Bytes>, PeerFault> {
        let start = self.parts.clock.now();
        let deadline = self.health.fetch_deadline(peer, start);
        let in_flight = FetchInFlight {
            engine: self,
            peer,
            answered: false,
        };
        let answer = self.parts.transport.fetch(peer, ids);
        let answer = self.within(deadline, answer).await;
        in_flight.answered();
        let answer = answer.map_err(|Late| PeerFault::Late(deadline))?;
        let answer = answer.map_err(PeerFault::Answer)?;
        let now = self.parts.clock.now();
        self.health.fetched(peer, now.saturating_sub(start), now);
        Ok(answer)
    }

    /// Count a fault of `peer`, and tell its health. After 3 faults in a row the peer is
    /// skipped. [`Error::Missing`] is no fault: the peer has just removed the entry, and is as
    /// fast as before. A call with no answer in time makes the next deadline of the peer longer.
    fn charge(&self, peer: &PeerId, part: Part, why: PeerFault) {
        let late = Error::Unavailable("no answer in time".into());
        let now = self.parts.clock.now();
        let error = match &why {
            PeerFault::Answer(Error::Missing) => return,
            PeerFault::Late(waited) => {
                self.parts.peer_counters.add_timeout();
                self.health.waited(peer, part, *waited, now);
                &late
            }
            PeerFault::Answer(e) => {
                self.parts.peer_counters.add_fault();
                e
            }
        };
        if self.health.fault(peer, part, error, now) {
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

/// A fetch of chunks that waits for the answer of its peer. When the get ends before that
/// answer (the client went away, or [`COPY_WAIT`] ended), the drop counts a fault of the peer,
/// not a timeout: the peer held up the get. A get that ends while the copy does local work
/// (reads of local chunks, pushes, the end of the blob) is no fault of the peer.
struct FetchInFlight<'a> {
    engine: &'a Engine,
    peer: &'a PeerId,
    answered: bool,
}

impl FetchInFlight<'_> {
    fn answered(mut self) {
        self.answered = true;
    }
}

impl Drop for FetchInFlight<'_> {
    fn drop(&mut self) {
        if !self.answered {
            let why = Error::Unavailable("a copy did not end".into());
            self.engine
                .charge(self.peer, Part::Copy, PeerFault::Answer(why));
        }
    }
}

/// The peers that one get asks. When the get ends, it ends each probe that it did not end
/// with a success or a fault, so the next get can test that peer.
struct Asked<'a> {
    engine: &'a Engine,
    /// The peers that this get tests after their skip, and has not given a result for.
    probes: Vec<PeerId>,
}

impl Asked<'_> {
    /// The offer of a find answer, with the peer and the time of the find. An answer with no
    /// offer is the result of the find. It is a good find, but it does not end a skip that copy
    /// faults began: then the probe has no result yet.
    fn answer(
        &mut self,
        (found, took, peer): (
            std::result::Result<Result<Option<Offer>>, Late>,
            Duration,
            PeerId,
        ),
    ) -> Option<(PeerId, Offer, Duration)> {
        let found = found.map_err(|Late| PeerFault::Late(took));
        match found.and_then(|found| found.map_err(PeerFault::Answer)) {
            Ok(Some(offer)) => Some((peer, offer, took)),
            Ok(None) => {
                let now = self.engine.parts.clock.now();
                if self.engine.health.nothing(&peer, took, now) {
                    self.probes.retain(|probe| *probe != peer);
                }
                None
            }
            Err(why) => {
                self.fault(&peer, Part::Find, why);
                None
            }
        }
    }

    /// The copy from `peer` ended well. Its find took `took`.
    fn ok(&mut self, peer: &PeerId, took: Duration) {
        self.probes.retain(|probe| probe != peer);
        let now = self.engine.parts.clock.now();
        self.engine.health.found(peer, took, now);
    }

    fn fault(&mut self, peer: &PeerId, part: Part, why: PeerFault) {
        // `Missing` is no result of the probe.
        if !matches!(why, PeerFault::Answer(Error::Missing)) {
            self.probes.retain(|probe| probe != peer);
        }
        self.engine.charge(peer, part, why);
    }
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        for peer in self.probes.drain(..) {
            self.engine.health.probe_ended(&peer);
        }
    }
}

#[async_trait]
impl PeerService for Engine {
    /// The entry of `key` in the index, or a lazy put of it that waits for its sync. The sync
    /// of a batch can take seconds on a busy disk, and the peers must not miss the puts of a
    /// build for that time. A peer checks each chunk by its hash, so a put that is lost later
    /// cannot give it wrong bytes. A copy from a peer whose commit still runs (immediate mode)
    /// is not offered; only a local get reads it.
    async fn offer(&self, key: &EntryKey) -> Result<Option<Offer>> {
        let (store, index) = (self.parts.store.clone(), self.parts.index.clone());
        let (key, uses) = (key.clone(), self.uses.clone());
        let now = self.parts.clock.now();
        let pending = self.pending_entry(&key);
        blocking(move || {
            let pending = match pending {
                Some(entry) => match store.chunks(&entry.root) {
                    Ok(chunks) => Some((entry, chunks)),
                    // A reopen dropped the blob before its sync, and the batch counts it as
                    // lost. An older entry of the key can still be offered.
                    Err(Error::Missing) => None,
                    Err(e) => return Err(e),
                },
                None => None,
            };
            let (entry, chunks) = match pending {
                Some(found) => found,
                None => {
                    let Some(entry) = index.get(&key)? else {
                        return Ok(None);
                    };
                    let chunks = store.chunks(&entry.root)?;
                    (entry, chunks)
                }
            };
            // This also keeps the entry while the peer copies it.
            if let Some(uses) = uses {
                uses.hit(&key, now);
            }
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
