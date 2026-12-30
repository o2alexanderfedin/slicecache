//! The health of each peer: how long the engine waits for it, and when it does not ask it.
//!
//! - Deadlines. Each find and each fetch of chunks has a deadline for its peer: 4 times the
//!   average time of the recent answers of that peer, between a floor and a ceiling. A peer
//!   with no recent answer gets the ceiling ([`FIND_WAIT`], [`FETCH_CEILING`]). A slow answer
//!   that comes before its deadline is no fault, and it makes the next deadline longer. A call
//!   with no answer in its deadline is a fault, and it makes the next deadline longer too.
//! - Breaker. After [`FAULTS_TO_SKIP`] faults in a row of one part of a get ([`Part`]) a peer
//!   is skipped: no get asks it for [`REST`]. Then one get tests it (a probe). A good probe
//!   ends the skip; a fault in the probe skips the peer again for twice as long, up to
//!   [`REST_CAP`]. A success of the peer sets the count back to 0: a find answer sets the
//!   count of find faults back, and only a copy that ended well sets the count of copy faults
//!   back. Most finds of a build get "nothing", so a peer whose copies fail is skipped also
//!   when such answers come between the copies. [`Error::Missing`] is never a fault: the peer
//!   has just removed the entry, and is as fast as before.
//!
//! So a frozen peer costs a get at most its deadline, at most 3 times in a row, and then
//! nothing until its skip ends. The part has no clock: each call gets the time of the
//! injected clock.

use crate::fetch::{FETCH_CEILING, FIND_WAIT, REST};
use slicecache_api::{Error, PeerId};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// The shortest find deadline. It covers one dial on a LAN and a lookup on a busy peer.
pub const FIND_FLOOR: Duration = Duration::from_millis(250);

/// The shortest fetch deadline. One batch is at most 1 MiB, read from the store of the peer.
pub const FETCH_FLOOR: Duration = Duration::from_secs(1);

/// The longest skip of a peer. A peer that comes back is used again within one long build
/// step.
pub const REST_CAP: Duration = Duration::from_secs(10 * 60);

/// The faults in a row after which a peer is skipped.
pub(crate) const FAULTS_TO_SKIP: u32 = 3;

/// A deadline is this many times the average answer time of the peer.
pub(crate) const MULTIPLIER: u32 = 4;

/// An average older than this counts as none, and the ceiling is the deadline. It is equal to
/// `IDLE_CLOSE` of slicecache-net-libp2p: after that time the connection to the peer can be
/// closed, so the next ask can need a new dial. This crate cannot use the net crate, so a
/// change of one value must change the other.
pub(crate) const STALE: Duration = Duration::from_secs(15 * 60);

/// The part of a get in which a peer did well or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// The find: does the peer have the entry?
    Find,
    /// The copy of the entry: the fetches of its chunks.
    Copy,
}

/// What a get does with a peer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Admit {
    /// Ask it.
    Ask,
    /// Ask it as the one test after its skip. The get must end the probe: with a success, a
    /// fault, or [`PeerHealth::probe_ended`].
    Probe,
    /// Do not ask it.
    Skip,
}

/// The health of all peers, on the times of the injected clock.
#[derive(Default)]
pub(crate) struct PeerHealth(Mutex<HashMap<PeerId, Health>>);

/// A smoothed answer time.
#[derive(Clone, Copy)]
struct Average {
    value: Duration,
    /// The time of the last sample.
    at: Duration,
}

impl Average {
    /// The new average is 3/4 of the old one and 1/4 of `sample`. An old average counts as
    /// none, so `sample` is then the new average.
    fn add(average: &mut Option<Average>, sample: Duration, now: Duration) {
        let value = match Average::recent(*average, now) {
            Some(old) => old * 3 / 4 + sample / 4,
            None => sample,
        };
        *average = Some(Average { value, at: now });
    }

    fn recent(average: Option<Average>, now: Duration) -> Option<Duration> {
        let average = average?;
        (now.saturating_sub(average.at) <= STALE).then_some(average.value)
    }

    /// [`MULTIPLIER`] times the recent average between `floor` and `ceiling`; the ceiling when
    /// there is no recent average.
    fn deadline(
        average: Option<Average>,
        now: Duration,
        floor: Duration,
        ceiling: Duration,
    ) -> Duration {
        match Average::recent(average, now) {
            Some(value) => (value * MULTIPLIER).clamp(floor, ceiling),
            None => ceiling,
        }
    }
}

#[derive(Default)]
struct Health {
    find: Option<Average>,
    fetch: Option<Average>,
    /// The find faults since the last find answer.
    find_faults: u32,
    /// The copy faults since the last copy that ended well.
    copy_faults: u32,
    /// A copy fault began the skip, or came in it. Then only a copy that ends well ends it.
    copy_skip: bool,
    /// The skips since the last success; 0 when the peer is not skipped.
    trips: u32,
    /// The end of the skip.
    skip_until: Duration,
    /// A get tests the peer after its skip.
    probing: bool,
}

impl Health {
    /// Skip the peer because of a fault in `part`, for longer after each trip with no success
    /// between.
    fn trip(&mut self, part: Part, now: Duration) {
        self.trips += 1;
        let doublings = (self.trips - 1).min(16);
        self.skip_until = now + (REST * (1 << doublings)).min(REST_CAP);
        self.find_faults = 0;
        self.copy_faults = 0;
        self.copy_skip |= part == Part::Copy;
        self.probing = false;
    }
}

impl PeerHealth {
    fn with<T>(&self, peer: &PeerId, f: impl FnOnce(&mut Health) -> T) -> T {
        let mut peers = self.0.lock().unwrap();
        f(peers.entry(peer.clone()).or_default())
    }

    /// What a get that begins at `now` does with `peer`. A probe is given to one get only,
    /// until that get ends it.
    pub(crate) fn admit(&self, peer: &PeerId, now: Duration) -> Admit {
        self.with(peer, |health| {
            if health.trips == 0 {
                Admit::Ask
            } else if now < health.skip_until || health.probing {
                Admit::Skip
            } else {
                health.probing = true;
                Admit::Probe
            }
        })
    }

    /// The time that a find of `peer` may take. It is never more than [`FIND_WAIT`], so a
    /// peer that does not answer adds at most that to a get.
    pub(crate) fn find_deadline(&self, peer: &PeerId, now: Duration) -> Duration {
        self.with(peer, |health| {
            Average::deadline(health.find, now, FIND_FLOOR, FIND_WAIT)
        })
    }

    /// The time that one fetch of chunks from `peer` may take. It is never more than
    /// [`FETCH_CEILING`].
    pub(crate) fn fetch_deadline(&self, peer: &PeerId, now: Duration) -> Duration {
        self.with(peer, |health| {
            Average::deadline(health.fetch, now, FETCH_FLOOR, FETCH_CEILING)
        })
    }

    /// The copy from `peer` ended well, and its find took `took`. This sets both fault counts
    /// back to 0 and ends a skip.
    pub(crate) fn found(&self, peer: &PeerId, took: Duration, now: Duration) {
        self.with(peer, |health| {
            Average::add(&mut health.find, took, now);
            health.find_faults = 0;
            health.copy_faults = 0;
            health.trips = 0;
            health.copy_skip = false;
            health.probing = false;
        })
    }

    /// One fetch of chunks from `peer` took `took`. This is only a sample of the time: a peer
    /// that sends the first batch of each copy and then stops must still be skipped, so only
    /// [`found`](Self::found) sets the count of copy faults back.
    pub(crate) fn fetched(&self, peer: &PeerId, took: Duration, now: Duration) {
        self.with(peer, |health| Average::add(&mut health.fetch, took, now))
    }

    /// `peer` said in `took` that it does not have the entry. That is a good find: it sets the
    /// count of find faults back to 0. It tells nothing about copies, so the count of copy
    /// faults stays, and a skip that a copy fault began goes on. True when the answer ends the
    /// part of the peer in a probe; when false, the get must end its probe with
    /// [`probe_ended`](Self::probe_ended).
    pub(crate) fn nothing(&self, peer: &PeerId, took: Duration, now: Duration) -> bool {
        self.with(peer, |health| {
            Average::add(&mut health.find, took, now);
            health.find_faults = 0;
            if health.copy_skip {
                return false;
            }
            health.trips = 0;
            health.probing = false;
            true
        })
    }

    /// A call of `part` to `peer` had no answer after `waited`, its deadline. Its answer takes
    /// at least that long, so `waited` is a sample of the time, and the next deadline is longer:
    /// a peer that became slower gets a deadline that it meets, and does not wait for the end of
    /// [`STALE`]. With no recent average the deadline was the ceiling already, and nothing
    /// changes.
    pub(crate) fn waited(&self, peer: &PeerId, part: Part, waited: Duration, now: Duration) {
        self.with(peer, |health| {
            let average = match part {
                Part::Find => &mut health.find,
                Part::Copy => &mut health.fetch,
            };
            if Average::recent(*average, now).is_some() {
                Average::add(average, waited, now);
            }
        })
    }

    /// `peer` did not answer in time, or answered with `why`, in `part` of a get. True when
    /// this fault starts a skip. [`Error::Missing`] is no fault. A fault in a probe starts the
    /// next, longer skip at once. A fault of a peer that is skipped (a get asked it before the
    /// skip began) changes nothing, so many gets at the same time do not make the skip longer.
    pub(crate) fn fault(&self, peer: &PeerId, part: Part, why: &Error, now: Duration) -> bool {
        if matches!(why, Error::Missing) {
            return false;
        }
        self.with(peer, |health| {
            if health.probing {
                health.trip(part, now);
                return true;
            }
            if health.trips > 0 {
                return false;
            }
            let faults = match part {
                Part::Find => &mut health.find_faults,
                Part::Copy => &mut health.copy_faults,
            };
            *faults += 1;
            if *faults < FAULTS_TO_SKIP {
                return false;
            }
            health.trip(part, now);
            true
        })
    }

    /// The get that tests `peer` ended with no answer of it (the get ended for another
    /// reason). The next get tests it.
    pub(crate) fn probe_ended(&self, peer: &PeerId) {
        self.with(peer, |health| health.probing = false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::{FETCH_CEILING, FIND_WAIT, REST};

    const MS: Duration = Duration::from_millis(1);
    const SECOND: Duration = Duration::from_secs(1);

    fn peer(name: &str) -> PeerId {
        PeerId(name.into())
    }

    fn broken() -> Error {
        Error::Unavailable("broken".into())
    }

    /// Three faults of `p` at `now`; the third one starts a skip.
    fn trip(health: &PeerHealth, p: &PeerId, now: Duration) {
        assert!(!health.fault(p, Part::Find, &broken(), now));
        assert!(!health.fault(p, Part::Find, &broken(), now));
        assert!(health.fault(p, Part::Find, &broken(), now));
    }

    #[test]
    fn a_new_peer_gets_the_ceilings() {
        let health = PeerHealth::default();
        assert_eq!(health.find_deadline(&peer("a"), Duration::ZERO), FIND_WAIT);
        assert_eq!(
            health.fetch_deadline(&peer("a"), Duration::ZERO),
            FETCH_CEILING
        );
        assert_eq!(health.admit(&peer("a"), Duration::ZERO), Admit::Ask);
    }

    #[test]
    fn the_deadline_is_four_times_the_average_between_floor_and_ceiling() {
        let health = PeerHealth::default();
        let now = Duration::ZERO;
        let cases = [
            (2 * SECOND, 8 * SECOND),
            (Duration::ZERO, FETCH_FLOOR),
            (9 * SECOND, FETCH_CEILING),
        ];
        for (n, (took, deadline)) in cases.into_iter().enumerate() {
            let p = peer(&format!("fetch {n}"));
            health.fetched(&p, took, now);
            assert_eq!(health.fetch_deadline(&p, now), deadline, "{took:?}");
            assert_eq!(health.find_deadline(&p, now), FIND_WAIT, "{took:?}");
        }
        for (n, (took, deadline)) in [(100 * MS, 400 * MS), (Duration::ZERO, FIND_FLOOR)]
            .into_iter()
            .enumerate()
        {
            let p = peer(&format!("find {n}"));
            health.found(&p, took, now);
            assert_eq!(health.find_deadline(&p, now), deadline, "{took:?}");
            assert_eq!(health.fetch_deadline(&p, now), FETCH_CEILING, "{took:?}");
        }
    }

    #[test]
    fn the_average_moves_a_quarter_to_each_sample() {
        let (health, p, now) = (PeerHealth::default(), peer("a"), Duration::ZERO);
        health.fetched(&p, 4 * SECOND, now);
        health.fetched(&p, Duration::ZERO, now);
        // The average is 3 s, and 12 s is over the ceiling.
        assert_eq!(health.fetch_deadline(&p, now), FETCH_CEILING);
        health.fetched(&p, Duration::ZERO, now);
        // The average is 2.25 s.
        assert_eq!(health.fetch_deadline(&p, now), 9 * SECOND);
    }

    #[test]
    fn an_old_estimate_counts_as_none() {
        let (health, p) = (PeerHealth::default(), peer("a"));
        health.found(&p, 100 * MS, Duration::ZERO);
        health.fetched(&p, SECOND, Duration::ZERO);
        assert_eq!(health.find_deadline(&p, STALE), 400 * MS);
        assert_eq!(health.fetch_deadline(&p, STALE), 4 * SECOND);
        let later = STALE + MS;
        assert_eq!(health.find_deadline(&p, later), FIND_WAIT);
        assert_eq!(health.fetch_deadline(&p, later), FETCH_CEILING);
        // A new sample starts a new average.
        health.fetched(&p, 2 * SECOND, later);
        assert_eq!(health.fetch_deadline(&p, later), 8 * SECOND);
    }

    /// Fast answers of `p`, then answers that take `slow`: each call with no answer in its
    /// deadline is a fault and makes the next deadline longer. The number of such calls before
    /// one gets its answer.
    fn calls_until_an_answer(
        health: &PeerHealth,
        p: &PeerId,
        part: Part,
        slow: Duration,
        now: &mut Duration,
    ) -> u32 {
        let deadline = |now| match part {
            Part::Find => health.find_deadline(p, now),
            Part::Copy => health.fetch_deadline(p, now),
        };
        let mut late = 0;
        while deadline(*now) < slow {
            let waited = deadline(*now);
            *now += waited;
            health.waited(p, part, waited, *now);
            health.fault(p, part, &broken(), *now);
            late += 1;
        }
        late
    }

    #[test]
    fn a_timeout_makes_the_next_deadline_longer() {
        // A peer that answered in 20 ms and now answers in twice the floor is never skipped.
        let (health, p) = (PeerHealth::default(), peer("a"));
        let mut now = Duration::ZERO;
        health.nothing(&p, 20 * MS, now);
        assert_eq!(health.find_deadline(&p, now), FIND_FLOOR);
        let late = calls_until_an_answer(&health, &p, Part::Find, 2 * FIND_FLOOR, &mut now);
        assert_eq!(late, 2);
        assert_eq!(health.admit(&p, now), Admit::Ask);
        // The same for fetches.
        health.fetched(&p, 50 * MS, now);
        assert_eq!(health.fetch_deadline(&p, now), FETCH_FLOOR);
        let slow = FETCH_FLOOR * 3 / 2;
        let late = calls_until_an_answer(&health, &p, Part::Copy, slow, &mut now);
        assert_eq!(late, 2);
        assert_eq!(health.admit(&p, now), Admit::Ask);
    }

    #[test]
    fn a_peer_that_became_slower_is_used_again_after_one_skip() {
        let (health, p) = (PeerHealth::default(), peer("a"));
        let mut now = Duration::ZERO;
        health.nothing(&p, 20 * MS, now);
        let slow = 800 * MS;
        let late = calls_until_an_answer(&health, &p, Part::Find, slow, &mut now);
        assert_eq!(late, FAULTS_TO_SKIP, "three faults skip the peer");
        assert_eq!(health.admit(&p, now), Admit::Skip);
        // The probe after the skip has a deadline that the answer meets.
        let end = now + REST;
        assert_eq!(health.admit(&p, end), Admit::Probe);
        assert!(health.find_deadline(&p, end) >= slow);
    }

    #[test]
    fn a_timeout_with_no_recent_answer_changes_no_estimate() {
        // The deadline is the ceiling then. A later fast answer gives the floor at once.
        let (health, p) = (PeerHealth::default(), peer("a"));
        health.waited(&p, Part::Find, FIND_WAIT, FIND_WAIT);
        health.nothing(&p, Duration::ZERO, FIND_WAIT);
        assert_eq!(health.find_deadline(&p, FIND_WAIT), FIND_FLOOR);
    }

    #[test]
    fn three_faults_in_a_row_skip_the_peer_for_rest() {
        let (health, p, now) = (PeerHealth::default(), peer("a"), 5 * SECOND);
        assert!(!health.fault(&p, Part::Find, &broken(), now));
        assert!(!health.fault(&p, Part::Find, &broken(), now));
        assert_eq!(health.admit(&p, now), Admit::Ask);
        assert!(health.fault(&p, Part::Find, &broken(), now));
        assert_eq!(health.admit(&p, now), Admit::Skip);
        assert_eq!(health.admit(&p, now + REST - MS), Admit::Skip);
        assert_eq!(health.admit(&p, now + REST), Admit::Probe);
        assert_eq!(health.admit(&p, now + REST), Admit::Skip, "a probe runs");
        assert_eq!(
            health.admit(&p, now + 2 * REST),
            Admit::Skip,
            "a probe runs"
        );
        assert_eq!(health.admit(&peer("b"), now), Admit::Ask);
    }

    #[test]
    fn a_success_resets_the_count() {
        let (health, p, now) = (PeerHealth::default(), peer("a"), Duration::ZERO);
        health.fault(&p, Part::Find, &broken(), now);
        health.fault(&p, Part::Find, &broken(), now);
        health.found(&p, MS, now);
        assert!(!health.fault(&p, Part::Find, &broken(), now));
        assert!(!health.fault(&p, Part::Find, &broken(), now));
        assert_eq!(health.admit(&p, now), Admit::Ask);
    }

    #[test]
    fn a_fetch_sample_alone_does_not_reset_the_count() {
        // A peer that answers the first batch of each copy and then freezes must not stay in
        // use for ever.
        let (health, p, now) = (PeerHealth::default(), peer("a"), Duration::ZERO);
        health.fault(&p, Part::Copy, &broken(), now);
        health.fetched(&p, MS, now);
        health.fault(&p, Part::Copy, &broken(), now);
        health.fetched(&p, MS, now);
        assert!(health.fault(&p, Part::Copy, &broken(), now));
        assert_eq!(health.admit(&p, now), Admit::Skip);
    }

    #[test]
    fn a_nothing_answer_does_not_reset_the_copy_faults() {
        // Most finds of a build get "nothing". A peer that answers them but whose copies fail
        // must still be skipped.
        let (health, p, now) = (PeerHealth::default(), peer("a"), Duration::ZERO);
        assert!(!health.fault(&p, Part::Copy, &broken(), now));
        health.nothing(&p, MS, now);
        assert!(!health.fault(&p, Part::Copy, &broken(), now));
        health.nothing(&p, MS, now);
        assert!(health.fault(&p, Part::Copy, &broken(), now));
        assert_eq!(health.admit(&p, now), Admit::Skip);
        // A probe that gets "nothing" did not test a copy: the skip goes on, and the next get
        // tests the peer.
        assert_eq!(health.admit(&p, REST), Admit::Probe);
        assert!(!health.nothing(&p, MS, REST));
        health.probe_ended(&p);
        assert_eq!(health.admit(&p, REST), Admit::Probe);
        // A copy that ends well ends the skip.
        health.found(&p, MS, REST);
        assert_eq!(health.admit(&p, REST), Admit::Ask);
    }

    #[test]
    fn a_nothing_answer_resets_the_find_faults_and_ends_their_skip() {
        let (health, p, now) = (PeerHealth::default(), peer("a"), Duration::ZERO);
        health.fault(&p, Part::Find, &broken(), now);
        health.fault(&p, Part::Find, &broken(), now);
        assert!(health.nothing(&p, MS, now));
        assert!(!health.fault(&p, Part::Find, &broken(), now));
        assert!(!health.fault(&p, Part::Find, &broken(), now));
        assert_eq!(health.admit(&p, now), Admit::Ask);
        assert!(health.fault(&p, Part::Find, &broken(), now));
        assert_eq!(health.admit(&p, REST), Admit::Probe);
        assert!(health.nothing(&p, MS, REST));
        assert_eq!(health.admit(&p, REST), Admit::Ask);
    }

    #[test]
    fn a_failed_probe_doubles_the_skip_up_to_the_cap() {
        let (health, p) = (PeerHealth::default(), peer("a"));
        let mut now = Duration::ZERO;
        trip(&health, &p, now);
        let skips = [30, 60, 120, 240, 480, 600, 600].map(Duration::from_secs);
        for (n, skip) in skips.into_iter().enumerate() {
            assert_eq!(health.admit(&p, now + skip - MS), Admit::Skip, "skip {n}");
            now += skip;
            assert_eq!(health.admit(&p, now), Admit::Probe, "skip {n}");
            assert!(health.fault(&p, Part::Find, &broken(), now), "skip {n}");
        }
        assert_eq!(REST_CAP, Duration::from_secs(600));
    }

    #[test]
    fn a_good_probe_ends_the_skip() {
        let (health, p) = (PeerHealth::default(), peer("a"));
        trip(&health, &p, Duration::ZERO);
        assert_eq!(health.admit(&p, REST), Admit::Probe);
        assert!(health.fault(&p, Part::Find, &broken(), REST));
        let now = 3 * REST;
        assert_eq!(health.admit(&p, now), Admit::Probe);
        health.found(&p, MS, now);
        assert_eq!(health.admit(&p, now), Admit::Ask);
        assert_eq!(health.admit(&p, now), Admit::Ask);
        // The next trip starts again at REST.
        trip(&health, &p, now);
        assert_eq!(health.admit(&p, now + REST - MS), Admit::Skip);
        assert_eq!(health.admit(&p, now + REST), Admit::Probe);
    }

    #[test]
    fn a_probe_that_ends_with_no_answer_lets_the_next_get_probe() {
        let (health, p) = (PeerHealth::default(), peer("a"));
        trip(&health, &p, Duration::ZERO);
        assert_eq!(health.admit(&p, REST), Admit::Probe);
        health.probe_ended(&p);
        assert_eq!(health.admit(&p, REST), Admit::Probe);
    }

    #[test]
    fn faults_during_a_skip_change_nothing() {
        // Many gets of a build can ask a frozen peer at the same time. Only the third fault
        // starts the skip; the later ones do not make it longer.
        let (health, p) = (PeerHealth::default(), peer("a"));
        trip(&health, &p, Duration::ZERO);
        for _ in 0..5 {
            assert!(!health.fault(&p, Part::Find, &broken(), SECOND));
        }
        assert_eq!(health.admit(&p, REST), Admit::Probe);
        assert!(health.fault(&p, Part::Find, &broken(), REST));
        assert_eq!(health.admit(&p, 3 * REST - MS), Admit::Skip);
        assert_eq!(health.admit(&p, 3 * REST), Admit::Probe);
    }

    #[test]
    fn missing_is_no_fault() {
        let (health, p, now) = (PeerHealth::default(), peer("a"), Duration::ZERO);
        for _ in 0..5 {
            assert!(!health.fault(&p, Part::Find, &Error::Missing, now));
        }
        assert_eq!(health.admit(&p, now), Admit::Ask);
        trip(&health, &p, now);
        assert_eq!(health.admit(&p, REST), Admit::Probe);
        assert!(!health.fault(&p, Part::Find, &Error::Missing, REST));
        assert_eq!(health.admit(&p, REST), Admit::Skip, "the probe still runs");
    }
}
