use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use slicecache_api::Clock;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{oneshot, watch};

/// Time that only [`advance`](Self::advance) moves.
pub struct VirtualClock(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// The number of sleeps that wait.
    pending: watch::Sender<usize>,
}

#[derive(Default)]
struct State {
    now: Duration,
    last_id: u64,
    /// The sleeps that wait, by deadline and id.
    sleeps: BTreeMap<(Duration, u64), oneshot::Sender<()>>,
}

/// Takes a sleep out of the clock when it is dropped.
struct Pending {
    clock: Arc<Shared>,
    id: (Duration, u64),
}

impl Drop for Pending {
    fn drop(&mut self) {
        let mut state = self.clock.state.lock().unwrap();
        state.sleeps.remove(&self.id);
        self.clock.pending.send_replace(state.sleeps.len());
    }
}

impl VirtualClock {
    #[allow(clippy::new_without_default)] // the clock is always shared
    pub fn new() -> Arc<Self> {
        Arc::new(VirtualClock(Arc::default()))
    }

    /// Move the time and wake each sleep whose deadline has come. When this returns, these
    /// sleeps are not pending any more.
    pub fn advance(&self, d: Duration) {
        let mut state = self.0.state.lock().unwrap();
        state.now += d;
        let first_later = (state.now, u64::MAX);
        let later = state.sleeps.split_off(&first_later);
        for (_, wake) in std::mem::replace(&mut state.sleeps, later) {
            // It fails when the sleep is dropped at this moment.
            let _ = wake.send(());
        }
        self.0.pending.send_replace(state.sleeps.len());
    }

    /// Wait until at least `n` sleeps wait, async and blocking ones.
    pub async fn pending(&self, n: usize) {
        let mut pending = self.0.pending.subscribe();
        let enough = pending.wait_for(|now| *now >= n).await;
        enough.expect("the clock has the sender");
    }

    /// `None` when the deadline is now.
    fn start(&self, d: Duration) -> Option<(Pending, oneshot::Receiver<()>)> {
        if d.is_zero() {
            return None;
        }
        let (wake, woken) = oneshot::channel();
        let mut state = self.0.state.lock().unwrap();
        state.last_id += 1;
        let id = (state.now + d, state.last_id);
        state.sleeps.insert(id, wake);
        self.0.pending.send_replace(state.sleeps.len());
        let clock = self.0.clone();
        Some((Pending { clock, id }, woken))
    }
}

impl Clock for VirtualClock {
    fn now(&self) -> Duration {
        self.0.state.lock().unwrap().now
    }

    fn sleep(&self, d: Duration) -> BoxFuture<'static, ()> {
        let started = self.start(d);
        async move {
            if let Some((_pending, woken)) = started {
                let _ = woken.await;
            }
        }
        .boxed()
    }

    fn sleep_blocking(&self, d: Duration) {
        if let Some((_pending, woken)) = self.start(d) {
            let _ = woken.blocking_recv();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[tokio::test]
    async fn a_sleep_ends_only_when_the_clock_passes_its_deadline() {
        let clock = VirtualClock::new();
        let mut sleep = clock.sleep(3 * SECOND);
        // The deadline is fixed now, although nothing polled the sleep.
        clock.advance(2 * SECOND);
        assert!((&mut sleep).now_or_never().is_none());
        clock.advance(SECOND);
        sleep.await;
        assert_eq!(clock.now(), 3 * SECOND);
        clock.sleep(Duration::ZERO).await;
    }

    #[tokio::test]
    async fn a_dropped_sleep_is_not_pending() {
        let clock = VirtualClock::new();
        let first = clock.sleep(SECOND);
        let second = clock.sleep(SECOND);
        clock.pending(2).await;
        drop(first);
        assert!(clock.pending(2).now_or_never().is_none());
        assert!(clock.pending(1).now_or_never().is_some());
        clock.advance(SECOND);
        assert!(clock.pending(1).now_or_never().is_none());
        second.await;
    }

    #[tokio::test]
    async fn a_blocking_sleep_ends_when_the_clock_moves() {
        let clock = VirtualClock::new();
        let sleeper = clock.clone();
        let thread = std::thread::spawn(move || {
            sleeper.sleep_blocking(SECOND);
            sleeper.now()
        });
        clock.pending(1).await;
        clock.advance(SECOND / 2);
        assert!(clock.pending(1).now_or_never().is_some());
        clock.advance(SECOND / 2);
        assert_eq!(thread.join().unwrap(), SECOND);
    }
}
