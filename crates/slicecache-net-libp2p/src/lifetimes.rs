//! When a connection to a member closes because nobody uses it.
//!
//! Two rules, both on the injected clock (libp2p has no LRU, and its idle timer runs on the real
//! time):
//! - Idle close: a peer that nobody used for [`IDLE_CLOSE`] and that has no request in flight
//!   is closed. It stays a member, and the next ask dials it again.
//! - Eviction: when more peers are open than the cap ([`MAX_OPEN_PEERS`]), the least recently
//!   used peer with no request in flight and no use for [`MIN_IDLE_FOR_EVICTION`] is closed.
//!   When no peer is such a peer, all stay open: the cap is soft.
//!
//! A use is a find or a fetch, in each direction. A ping or a Hello is not a use: the caller does
//! not call [`Lifetimes::used`] for them. The caller gives the time; there is no clock here.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::Duration;

/// A member connection with no use for this time closes. Longer than a pause between the steps
/// of a build.
pub const IDLE_CLOSE: Duration = Duration::from_secs(15 * 60);

/// More open member peers than this make the least recently used idle one close. Above the
/// expected size of a group.
pub const MAX_OPEN_PEERS: usize = 64;

/// A peer used in this time is never evicted, so a peer that the build of now uses stays.
pub const MIN_IDLE_FOR_EVICTION: Duration = Duration::from_secs(60);

/// The use of each peer: the last use, the requests in flight and if a connection is open.
pub struct Lifetimes<K> {
    peers: HashMap<K, Life>,
    /// More open peers than this make one peer evicted. [`MAX_OPEN_PEERS`] except in tests.
    pub cap: usize,
}

#[derive(Default)]
struct Life {
    last_use: Duration,
    /// Requests in both directions.
    in_flight: usize,
    open: bool,
}

impl<K: Copy + Eq + Hash> Default for Lifetimes<K> {
    fn default() -> Self {
        Lifetimes {
            peers: HashMap::new(),
            cap: MAX_OPEN_PEERS,
        }
    }
}

impl<K: Copy + Eq + Hash> Lifetimes<K> {
    /// A connection to `peer` is open. That is a use at `now`.
    pub fn opened(&mut self, peer: K, now: Duration) {
        let life = self.peers.entry(peer).or_default();
        life.open = true;
        life.last_use = now;
    }

    /// No connection to `peer` is open. Its requests in flight stay counted until they end.
    pub fn closed(&mut self, peer: K) {
        if let Some(life) = self.peers.get_mut(&peer) {
            life.open = false;
        }
        self.tidy(peer);
    }

    /// A find or a fetch to or from `peer` at `now`. A peer with no connection and nothing in
    /// flight is not kept, so this does nothing for it.
    pub fn used(&mut self, peer: K, now: Duration) {
        if let Some(life) = self.peers.get_mut(&peer) {
            life.last_use = now;
        }
    }

    /// A request to or from `peer` starts.
    pub fn started(&mut self, peer: K) {
        self.peers.entry(peer).or_default().in_flight += 1;
    }

    /// A request to or from `peer` has its answer, or failed.
    pub fn ended(&mut self, peer: K) {
        if let Some(life) = self.peers.get_mut(&peer) {
            life.in_flight = life.in_flight.saturating_sub(1);
        }
        self.tidy(peer);
    }

    pub fn open_count(&self) -> usize {
        self.peers.values().filter(|life| life.open).count()
    }

    /// The open peers with nothing in flight and no use for [`IDLE_CLOSE`].
    pub fn to_close_idle(&self, now: Duration) -> Vec<K> {
        let idle = self.idle(now, IDLE_CLOSE);
        idle.map(|(peer, _)| peer).collect()
    }

    /// When more peers are open than the cap: the least recently used open peer with nothing in
    /// flight and no use for [`MIN_IDLE_FOR_EVICTION`].
    pub fn to_evict(&self, now: Duration) -> Option<K> {
        if self.open_count() <= self.cap {
            return None;
        }
        let idle = self.idle(now, MIN_IDLE_FOR_EVICTION);
        idle.min_by_key(|(_, last_use)| *last_use)
            .map(|(peer, _)| peer)
    }

    fn idle(&self, now: Duration, idle_for: Duration) -> impl Iterator<Item = (K, Duration)> {
        let idle = self.peers.iter().filter(move |(_, life)| {
            life.open && life.in_flight == 0 && now.saturating_sub(life.last_use) >= idle_for
        });
        idle.map(|(peer, life)| (*peer, life.last_use))
    }

    /// A peer with no connection and nothing in flight needs no entry.
    fn tidy(&mut self, peer: K) {
        if self
            .peers
            .get(&peer)
            .is_some_and(|life| !life.open && life.in_flight == 0)
        {
            self.peers.remove(&peer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn an_idle_peer_is_closed_only_with_nothing_in_flight() {
        let mut lives = Lifetimes::default();
        lives.opened(1, Duration::ZERO);
        assert_eq!(lives.to_close_idle(IDLE_CLOSE), [1]);
        lives.started(1);
        assert!(lives.to_close_idle(IDLE_CLOSE).is_empty());
        lives.ended(1);
        assert_eq!(lives.to_close_idle(IDLE_CLOSE), [1]);
        lives.ended(1); // never below 0
        lives.started(1);
        assert!(lives.to_close_idle(IDLE_CLOSE).is_empty());
    }

    #[test]
    fn a_peer_used_lately_is_not_idle() {
        let mut lives = Lifetimes::default();
        lives.opened(1, Duration::ZERO);
        lives.used(1, SECOND);
        assert!(lives.to_close_idle(IDLE_CLOSE).is_empty());
        assert_eq!(lives.to_close_idle(IDLE_CLOSE + SECOND), [1]);
    }

    #[test]
    fn the_least_recently_used_idle_peer_is_evicted() {
        let mut lives = Lifetimes::default();
        for peer in 0..=MAX_OPEN_PEERS {
            // Peer 7 is the oldest.
            let at = if peer == 7 { 0 } else { peer as u64 + 10 };
            lives.opened(peer, Duration::from_secs(at));
        }
        let now = MIN_IDLE_FOR_EVICTION + Duration::from_secs(MAX_OPEN_PEERS as u64 + 10);
        assert_eq!(lives.to_evict(now), Some(7));
    }

    #[test]
    fn a_peer_in_use_or_used_lately_is_never_evicted() {
        let mut lives = Lifetimes::default();
        for peer in 0..=MAX_OPEN_PEERS {
            lives.opened(peer, Duration::from_secs(peer as u64 + 1));
        }
        let now = MIN_IDLE_FOR_EVICTION + Duration::from_secs(MAX_OPEN_PEERS as u64 + 1);
        lives.started(0);
        lives.used(1, now - MIN_IDLE_FOR_EVICTION + SECOND);
        assert_eq!(lives.to_evict(now), Some(2));
    }

    #[test]
    fn the_cap_is_soft() {
        let mut lives = Lifetimes::default();
        for peer in 0..MAX_OPEN_PEERS {
            lives.opened(peer, Duration::ZERO);
        }
        // At the cap, even very old idle peers stay.
        assert_eq!(lives.to_evict(IDLE_CLOSE), None);
        lives.opened(MAX_OPEN_PEERS, Duration::ZERO);
        for peer in 0..=MAX_OPEN_PEERS {
            lives.used(peer, IDLE_CLOSE);
        }
        assert_eq!(lives.to_evict(IDLE_CLOSE + SECOND), None);
    }

    #[test]
    fn a_closed_peer_is_not_counted_as_open() {
        let mut lives = Lifetimes {
            cap: 1,
            ..Lifetimes::default()
        };
        lives.opened(1, Duration::ZERO);
        lives.opened(2, Duration::ZERO);
        assert_eq!(lives.open_count(), 2);
        lives.started(1);
        lives.closed(2);
        assert_eq!(lives.open_count(), 1);
        assert!(lives.to_close_idle(IDLE_CLOSE).is_empty());
        assert_eq!(lives.to_evict(IDLE_CLOSE), None);
        // A request that was in flight at the close still counts, and its end is counted right.
        lives.closed(1);
        lives.opened(1, IDLE_CLOSE);
        lives.ended(1);
        assert_eq!(lives.to_close_idle(2 * IDLE_CLOSE), [1]);
    }
}
