//! A cache that opens in the background, so that its user can start at once and never fails.

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use slicecache_api::{
    BodyStream, Cache, Clock, EntryKey, Error, Hit, Op, Outcome, StageRecord, Stages, Stats,
    Timings,
};
use slicecache_sccache::DirectCounters;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout};

/// For this time after the start, a failed open is tried again at once: another process can
/// still have the store. No request waits for the open: a compile waits for its get and its put,
/// and `--stop-server` for the stats.
const PATIENCE: Duration = Duration::from_secs(5);
const FIRST_RETRIES: Duration = Duration::from_millis(50);
/// After the patience: the retries of an open that failed because the store folder was busy
/// ([`Busy`]), for example while an old server still ends. Each one is cheap, and the cache
/// takes the store soon after it is free.
const BUSY_RETRIES: Duration = Duration::from_millis(250);
/// After the patience: the retries of an open that failed for another reason.
const LATER_RETRIES: Duration = Duration::from_secs(10);
/// The build waits for a put, so a disk that does not answer must not hold it for ever.
const PUT_LIMIT: Duration = Duration::from_secs(60);

/// An open that failed because the store folder cannot be opened or locked now, for example
/// because another process has it. Such an open is cheap, so it is tried again more often than
/// other failed opens (`BUSY_RETRIES`).
#[derive(Debug)]
pub struct Busy(pub Error);

impl std::fmt::Display for Busy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Busy {}

#[derive(Clone)]
enum State {
    /// Not open yet, in the patience: a failed open is tried again at once. It has the last
    /// error, if there is one. Requests do not wait for it.
    Opening(String),
    /// Not open after the patience. The retries go on, less often. Requests do not wait for it
    /// either.
    Failed(String),
    Open(Arc<dyn Cache>),
}

/// The requests that the cache answered itself because it was not open: each get was a miss,
/// and each put was not stored, so it is a lost put (a miss later). The cache that opens counts
/// only the requests that reach it, so it must add these: see [`EarlyMisses::add_to`].
#[derive(Clone, Default)]
pub struct EarlyMisses {
    misses: Arc<AtomicU64>,
    lost_puts: Arc<AtomicU64>,
}

impl EarlyMisses {
    /// `cache`, with these misses and lost puts and the counts of `direct` in its stats. Only
    /// this makes a
    /// [`Counted`], which is what the open of [`LateCache::start`] must give.
    pub fn add_to(&self, cache: Arc<dyn Cache>, direct: DirectCounters) -> Counted {
        Counted(Arc::new(WithEarlyMisses {
            cache,
            early: self.clone(),
            direct,
        }))
    }
}

/// A cache whose stats count the early misses and the direct entries of the sccache storage.
pub struct Counted(Arc<dyn Cache>);

impl Counted {
    /// The cache, for each other way to it (a socket that gives its stats, for example).
    pub fn cache(&self) -> Arc<dyn Cache> {
        self.0.clone()
    }
}

struct WithEarlyMisses {
    cache: Arc<dyn Cache>,
    early: EarlyMisses,
    direct: DirectCounters,
}

#[async_trait]
impl Cache for WithEarlyMisses {
    async fn get(&self, key: &EntryKey) -> Option<Hit> {
        self.cache.get(key).await
    }

    async fn put(
        &self,
        key: &EntryKey,
        len: Option<u64>,
        body: BodyStream,
    ) -> slicecache_api::Result<()> {
        self.cache.put(key, len, body).await
    }

    async fn stats(&self) -> slicecache_api::Result<Stats> {
        let mut stats = self.cache.stats().await?;
        stats.misses += self.early.misses.load(Relaxed);
        stats.lost_puts += self.early.lost_puts.load(Relaxed);
        stats.direct_puts += self.direct.puts();
        stats.direct_dropped += self.direct.dropped();
        stats.direct_remove_failed += self.direct.remove_failed();
        stats.direct_hits += self.direct.hits();
        stats.direct_misses_no_entry += self.direct.misses_no_entry();
        stats.direct_misses_changed += self.direct.misses_changed();
        stats.direct_misses_not_allowed += self.direct.misses_not_allowed();
        stats.direct_misses_fault += self.direct.misses_fault();
        stats.verify_checks += self.direct.verify_checks();
        stats.verify_mismatches += self.direct.verify_mismatches();
        stats.verify_failed += self.direct.verify_failed();
        for (rule, n) in self.direct.not_allowed() {
            *stats.direct_not_allowed.entry(rule).or_default() += n;
        }
        Ok(stats)
    }
}

/// Where the stage records of the requests that a [`LateCache`] answers itself go: the gets
/// before the open, and the puts that it refuses. The open cache writes the records of the
/// other requests, so give it the same `timings` and `clock`: then the times of all records
/// have the same zero.
#[derive(Clone)]
pub struct Records {
    pub timings: Arc<dyn Timings>,
    pub clock: Arc<dyn Clock>,
}

/// The record of a request while the late cache has it. It is sent at its drop, so exactly one
/// time, unless the request went on to the open cache, which sends its own. A request that is
/// dropped before it has an outcome is an error, as in the engine.
struct Early<'a> {
    records: Option<&'a Records>,
    op: Op,
    key: &'a EntryKey,
    at: Duration,
    outcome: Outcome,
}

impl<'a> Early<'a> {
    fn new(records: Option<&'a Records>, op: Op, key: &'a EntryKey) -> Early<'a> {
        let at = records.map_or(Duration::ZERO, |records| records.clock.now());
        Early {
            records,
            op,
            key,
            at,
            outcome: Outcome::Error,
        }
    }

    /// The open cache has the request now, and writes its record.
    fn hand_over(mut self) {
        self.records = None;
    }
}

impl Drop for Early<'_> {
    fn drop(&mut self) {
        let Some(records) = self.records else {
            return;
        };
        records.timings.record(StageRecord {
            op: self.op,
            outcome: self.outcome,
            key: self.key.clone(),
            bytes: 0,
            at: self.at,
            stages: Stages::default(), // no stage of the store ran
            total: records.clock.now().saturating_sub(self.at),
        });
    }
}

/// Until the cache is open, each get is a miss, each put is not stored (it is a lost put), and
/// the stats are an error. No request waits for the open: a compile waits for its get and its
/// put (sccache answers a compile after its put), and the stop of the server for its stats. A
/// slow open thus costs misses, not compile time.
pub struct LateCache {
    state: watch::Receiver<State>,
    early_misses: EarlyMisses,
    records: Option<Records>,
    /// Runs at the drop. See [`at_end`](Self::at_end).
    at_end: Option<Box<dyn FnOnce() + Send + Sync>>,
}

/// The last user has gone: the retries of the open end, and `at_end` runs.
impl Drop for LateCache {
    fn drop(&mut self) {
        if let Some(at_end) = self.at_end.take() {
            at_end();
        }
    }
}

impl LateCache {
    /// Call `open` in the background until it gives a cache. Call this inside a tokio runtime.
    /// A get before the open is a miss to the build too, so `open` gives its cache through
    /// [`EarlyMisses::add_to`]; each other way to its stats must use [`Counted::cache`].
    /// `records` takes a record of each request that this cache answers itself.
    pub fn start(
        open: impl Fn(&EarlyMisses) -> Result<Counted> + Send + Sync + 'static,
        records: Option<Records>,
    ) -> LateCache {
        let patience_ends = Instant::now() + PATIENCE;
        let (sender, state) = watch::channel(State::Opening("it starts".into()));
        let (open, early_misses) = (Arc::new(open), EarlyMisses::default());
        let early = early_misses.clone();
        tokio::spawn(async move {
            // The reason in the log, so that a retry that fails for the same reason says
            // nothing new.
            let mut logged = None;
            // After the drop of the cache nobody uses the store: for example the sccache
            // server ends, and must not take it then.
            while !sender.is_closed() {
                let (open, early) = (open.clone(), early.clone());
                // A panic is an error here too: a damaged index can cause one.
                let opened = tokio::task::spawn_blocking(move || open(&early)).await;
                let error = match opened.unwrap_or_else(|e| Err(anyhow!("{e}"))) {
                    Ok(Counted(cache)) => {
                        if logged.is_some() {
                            tracing::info!("slicecache has the store now, so the cache works");
                        }
                        sender.send_replace(State::Open(cache));
                        return;
                    }
                    Err(e) => e,
                };
                let text = format!("{error:#}");
                let busy = error.downcast_ref::<Busy>().is_some();
                let can_pass = busy || matches!(error.downcast_ref(), Some(Error::Unavailable(_)));
                if can_pass && Instant::now() < patience_ends {
                    sender.send_replace(State::Opening(text));
                    sleep(FIRST_RETRIES).await;
                    continue;
                }
                // The state stays `Failed` during the retries, so no request waits for them.
                if logged.as_ref() != Some(&text) {
                    if busy {
                        tracing::warn!(
                            "nothing is cached until the store is free; slicecache tries again \
                             each {BUSY_RETRIES:?}: {text}"
                        );
                    } else {
                        tracing::error!("slicecache did not start, so nothing is cached: {text}");
                    }
                    logged = Some(text.clone());
                }
                sender.send_replace(State::Failed(text));
                sleep(if busy { BUSY_RETRIES } else { LATER_RETRIES }).await;
            }
        });
        LateCache {
            state,
            early_misses,
            records,
            at_end: None,
        }
    }

    /// Run `at_end` when the cache drops, after its last user. The sccache server drops its
    /// storage, and with it this cache, when it ends.
    pub fn at_end(mut self, at_end: impl FnOnce() + Send + Sync + 'static) -> LateCache {
        self.at_end = Some(Box::new(at_end));
        self
    }

    /// Why there is no cache now. `None` when it is open.
    pub fn fault(&self) -> Option<String> {
        match &*self.state.borrow() {
            State::Open(_) => None,
            State::Opening(why) | State::Failed(why) => Some(why.clone()),
        }
    }

    /// The cache if it is open now. No request waits for the open.
    fn open_now(&self) -> Option<Arc<dyn Cache>> {
        match &*self.state.borrow() {
            State::Open(cache) => Some(cache.clone()),
            State::Opening(_) | State::Failed(_) => None,
        }
    }
}

#[async_trait]
impl Cache for LateCache {
    async fn get(&self, key: &EntryKey) -> Option<Hit> {
        let mut early = Early::new(self.records.as_ref(), Op::Get, key);
        match self.open_now() {
            Some(cache) => {
                early.hand_over();
                cache.get(key).await
            }
            None => {
                self.early_misses.misses.fetch_add(1, Relaxed);
                early.outcome = Outcome::Miss;
                None
            }
        }
    }

    async fn put(
        &self,
        key: &EntryKey,
        len: Option<u64>,
        body: BodyStream,
    ) -> slicecache_api::Result<()> {
        // The compile waits for its put, so a put never waits for the open: the store can take
        // seconds to open on a busy disk. A put that comes before is not stored. It costs a
        // miss later, so it counts as a lost put, and sccache counts a write error.
        let early = Early::new(self.records.as_ref(), Op::Put, key);
        let Some(cache) = self.open_now() else {
            self.early_misses.lost_puts.fetch_add(1, Relaxed);
            let why = self.fault().unwrap_or_default();
            return Err(Error::Unavailable(format!("the store is not open: {why}"))); // its record is an error
        };
        early.hand_over();
        let late = |_| Error::Unavailable(format!("the put did not end in {PUT_LIMIT:?}"));
        timeout(PUT_LIMIT, cache.put(key, len, body))
            .await
            .map_err(late)?
    }

    async fn stats(&self) -> slicecache_api::Result<Stats> {
        match self.open_now() {
            Some(cache) => cache.stats().await,
            None => Err(Error::Unavailable(self.fault().unwrap_or_default())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{FutureExt, StreamExt, stream};
    use slicecache_api::Namespace;
    use slicecache_core::{MemTimings, VirtualClock};
    use std::sync::atomic::{AtomicU32, Ordering};

    /// It has no entry, and a put never ends.
    struct Stuck;

    #[async_trait]
    impl Cache for Stuck {
        async fn get(&self, _: &EntryKey) -> Option<Hit> {
            None
        }
        async fn put(
            &self,
            _: &EntryKey,
            _: Option<u64>,
            _: BodyStream,
        ) -> slicecache_api::Result<()> {
            std::future::pending().await
        }
        async fn stats(&self) -> slicecache_api::Result<Stats> {
            Ok(Stats::default())
        }
    }

    /// It has no entry, and takes each put.
    struct Takes;

    #[async_trait]
    impl Cache for Takes {
        async fn get(&self, _: &EntryKey) -> Option<Hit> {
            None
        }
        async fn put(
            &self,
            _: &EntryKey,
            _: Option<u64>,
            _: BodyStream,
        ) -> slicecache_api::Result<()> {
            Ok(())
        }
        async fn stats(&self) -> slicecache_api::Result<Stats> {
            Ok(Stats::default())
        }
    }

    fn key() -> EntryKey {
        EntryKey::new(Namespace::parse("test").unwrap(), vec![1]).unwrap()
    }

    /// Opens at call number `at`, and gives `error` before that.
    fn opens_at(at: u32, error: fn() -> anyhow::Error) -> LateCache {
        opens_at_with(at, error, None)
    }

    /// [`opens_at`], with `records`.
    fn opens_at_with(at: u32, error: fn() -> anyhow::Error, records: Option<Records>) -> LateCache {
        let calls = AtomicU32::new(1);
        let open = move |early: &EarlyMisses| {
            if calls.fetch_add(1, Ordering::SeqCst) < at {
                return Err(error());
            }
            Ok(early.add_to(Arc::new(Stuck), DirectCounters::default()))
        };
        LateCache::start(open, records)
    }

    fn busy() -> anyhow::Error {
        Error::Unavailable("busy".into()).into()
    }

    /// Wait until the cache is open: no request waits for that.
    async fn opened(cache: &LateCache) {
        let mut state = cache.state.clone();
        let open = state
            .wait_for(|state| matches!(state, State::Open(_)))
            .await;
        assert!(open.is_ok(), "the open ended");
    }

    #[tokio::test(start_paused = true)]
    async fn a_store_that_is_busy_for_a_short_time_is_taken_soon() {
        let cache = opens_at(5, busy);
        let start = Instant::now();
        opened(&cache).await;
        assert!(
            start.elapsed() <= FIRST_RETRIES * 4,
            "{:?}",
            start.elapsed()
        );
        assert!(cache.stats().await.is_ok());
        assert_eq!(cache.fault(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_store_that_stays_busy_is_a_miss_after_a_limit_and_is_used_when_it_is_free() {
        let cache = opens_at(200, busy);
        let start = Instant::now();
        assert!(cache.stats().await.is_err());
        assert!(cache.get(&key()).await.is_none());
        assert_eq!(start.elapsed(), Duration::ZERO, "a request waited");
        sleep(PATIENCE + FIRST_RETRIES).await;
        assert_eq!(cache.fault().unwrap(), "busy");
        sleep(LATER_RETRIES * 200).await;
        assert!(cache.stats().await.is_ok());
    }

    /// Another process has the store folder past the patience: for example an old server
    /// that still syncs at its end. The requests meanwhile do not wait, and the cache takes the
    /// store soon after it is free.
    #[tokio::test(start_paused = true)]
    async fn a_busy_store_folder_is_taken_soon_after_it_is_free() {
        let free = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let is_free = free.clone();
        let cache = LateCache::start(
            move |early| {
                if !is_free.load(Ordering::SeqCst) {
                    let why = "another slicecache daemon uses the store folder";
                    return Err(Busy(Error::Unavailable(why.into())).into());
                }
                Ok(early.add_to(Arc::new(Takes), DirectCounters::default()))
            },
            None,
        );
        // Not a whole number of seconds, so that no retry of a longer interval is due.
        sleep(PATIENCE + Duration::from_millis(63_700)).await;
        let start = Instant::now();
        assert!(cache.get(&key()).await.is_none());
        let body = stream::empty().boxed();
        assert!(cache.put(&key(), None, body).await.is_err());
        assert_eq!(start.elapsed(), Duration::ZERO, "a request waited");
        free.store(true, Ordering::SeqCst);
        sleep(Duration::from_millis(500)).await;
        assert_eq!(cache.fault(), None, "the free store was not taken");
    }

    /// The open of a store can take seconds, for example after a kill on a busy disk. A compile
    /// waits for its get and its put, and the stop of the server for the stats, so none of them
    /// may wait for the open: the get is a miss, the put is not stored, and the stats are an
    /// error. The miss and the lost put count when the cache has opened.
    #[tokio::test(start_paused = true)]
    async fn no_request_waits_for_a_slow_open() {
        let (release, released) = std::sync::mpsc::channel::<()>();
        let released = std::sync::Mutex::new(released);
        let cache = LateCache::start(
            move |early| {
                let _ = released.lock().unwrap().recv(); // the open runs until the test ends it
                Ok(early.add_to(Arc::new(Takes), DirectCounters::default()))
            },
            None,
        );
        let got = cache.get(&key()).now_or_never();
        let put = cache
            .put(&key(), None, stream::empty().boxed())
            .now_or_never();
        let stats = cache.stats().now_or_never();
        release.send(()).unwrap();
        assert!(matches!(got, Some(None)), "the get waited for the open");
        assert!(
            matches!(put, Some(Err(Error::Unavailable(_)))),
            "the put waited for the open, or was stored: {put:?}"
        );
        assert!(
            matches!(stats, Some(Err(Error::Unavailable(_)))),
            "the stats waited for the open: {stats:?}"
        );
        opened(&cache).await;
        let stats = cache.stats().await.unwrap();
        assert_eq!((stats.misses, stats.lost_puts), (1, 1), "{stats:?}");
        // A get to the open cache is counted there, and not here again.
        assert!(cache.get(&key()).await.is_none());
        assert_eq!(cache.stats().await.unwrap().misses, 1);
    }

    /// The records of the requests that the late cache answers itself, on a clock that the
    /// test moves.
    fn records() -> (Records, Arc<MemTimings>, Arc<VirtualClock>) {
        let (timings, clock) = (Arc::new(MemTimings::default()), VirtualClock::new());
        let records = Records {
            timings: timings.clone(),
            clock: clock.clone(),
        };
        (records, timings, clock)
    }

    /// A busy machine can open the store after the gets of a build. Such a get is a miss, and
    /// a measurement must see it and its wait.
    #[tokio::test(start_paused = true)]
    async fn a_get_before_a_slow_open_ends_has_a_miss_record() {
        let (records, timings, clock) = records();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let released = std::sync::Mutex::new(released);
        let open = move |early: &EarlyMisses| {
            let _ = released.lock().unwrap().recv(); // the open runs until the test ends it
            Ok(early.add_to(Arc::new(Takes), DirectCounters::default()))
        };
        let cache = LateCache::start(open, Some(records));
        tokio::time::advance(PATIENCE + FIRST_RETRIES).await;
        clock.advance(Duration::from_secs(7));
        assert!(cache.get(&key()).await.is_none());
        release.send(()).unwrap();
        let all = timings.records();
        assert_eq!(all.len(), 1, "{all:?}");
        let record = &all[0];
        assert_eq!((record.op, record.outcome), (Op::Get, Outcome::Miss));
        assert_eq!((&record.key, record.bytes), (&key(), 0));
        assert_eq!(
            record.at,
            Duration::from_secs(7),
            "the time of the shared clock"
        );
        assert_eq!(record.stages, Stages::default());
    }

    #[tokio::test(start_paused = true)]
    async fn a_put_that_the_late_cache_refuses_has_an_error_record() {
        let (records, timings, _) = records();
        let cache = opens_at_with(u32::MAX, busy, Some(records));
        let body = stream::empty().boxed();
        assert!(cache.put(&key(), Some(3), body).await.is_err());
        let all = timings.records();
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!((all[0].op, all[0].outcome), (Op::Put, Outcome::Error));
        assert_eq!(all[0].bytes, 0, "no byte of the body was read");
    }

    /// The open cache writes the record of each request that it gets, so the late cache must
    /// not write one too.
    #[tokio::test(start_paused = true)]
    async fn a_request_to_the_open_cache_has_no_record_of_the_late_cache() {
        let (records, timings, _) = records();
        let open =
            |early: &EarlyMisses| Ok(early.add_to(Arc::new(Takes), DirectCounters::default()));
        let cache = LateCache::start(open, Some(records));
        opened(&cache).await;
        assert!(cache.get(&key()).await.is_none());
        let body = stream::empty().boxed();
        assert_eq!(cache.put(&key(), Some(0), body).await, Ok(()));
        assert!(timings.records().is_empty(), "{:?}", timings.records());
    }

    #[tokio::test(start_paused = true)]
    async fn a_put_to_a_store_that_stays_busy_fails_at_once() {
        let cache = opens_at(u32::MAX, busy);
        let start = Instant::now();
        let body = stream::empty().boxed();
        assert!(cache.put(&key(), None, body).await.is_err());
        assert_eq!(start.elapsed(), Duration::ZERO);
        sleep(PATIENCE * 2).await;
        let (start, body) = (Instant::now(), stream::empty().boxed());
        assert!(cache.put(&key(), None, body).await.is_err());
        assert_eq!(start.elapsed(), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn a_wrong_setting_and_a_panic_do_not_wait() {
        for error in [(|| anyhow!("wrong")) as fn() -> _, || panic!("damaged")] {
            let cache = opens_at(2, error);
            let start = Instant::now();
            assert!(cache.stats().await.is_err());
            assert!(start.elapsed() < PATIENCE);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_put_that_hangs_ends_with_an_error() {
        let cache = opens_at(1, busy);
        opened(&cache).await;
        let body = stream::empty().boxed();
        let put = cache.put(&key(), None, body).await;
        assert!(
            matches!(&put, Err(Error::Unavailable(why)) if why.contains("did not end")),
            "{put:?}"
        );
    }
}
