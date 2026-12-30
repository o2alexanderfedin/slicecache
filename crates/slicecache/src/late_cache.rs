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
use tokio::time::{Instant, sleep, timeout, timeout_at};

/// For this time after the start, a get and a call for the stats wait for the cache, and a
/// failed open is tried again at once: another process can still have the store.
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
/// A put waits for an open that runs, but only until this time after the start. So an open
/// that hangs holds the build for this time in total, and not each put for it.
const OPEN_LIMIT: Duration = Duration::from_secs(60);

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
    /// Not open yet. It has the last error, if there is one.
    Opening(String),
    /// Not open, and nobody waits any more. The retries go on.
    Failed(String),
    Open(Arc<dyn Cache>),
}

/// The gets that were a miss because the cache was not open. The cache that opens counts only
/// the gets that reach it, so it must add these to its misses: see [`EarlyMisses::add_to`].
#[derive(Clone, Default)]
pub struct EarlyMisses(Arc<AtomicU64>);

impl EarlyMisses {
    /// `cache`, with these misses and the counts of `direct` in its stats. Only this makes a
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
        stats.misses += self.early.0.load(Relaxed);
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
/// dropped while it waits is an error, as in the engine.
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

/// Until the cache is open, each get is a miss. A put waits while an open runs, and stores
/// nothing when the cache cannot open.
pub struct LateCache {
    state: watch::Receiver<State>,
    patience_ends: Instant,
    open_limit_ends: Instant,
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
        let (patience_ends, open_limit_ends) =
            (Instant::now() + PATIENCE, Instant::now() + OPEN_LIMIT);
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
            patience_ends,
            open_limit_ends,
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

    /// The cache, after a wait until it is open or failed, but not after `deadline`.
    async fn cache(&self, deadline: Instant) -> slicecache_api::Result<Arc<dyn Cache>> {
        let mut state = self.state.clone();
        let settled = state.wait_for(|state| !matches!(state, State::Opening(_)));
        // At the end of the time, the state says what the last error was.
        let _ = timeout_at(deadline, settled).await;
        match &*self.state.borrow() {
            State::Open(cache) => Ok(cache.clone()),
            State::Opening(why) | State::Failed(why) => Err(Error::Unavailable(why.clone())),
        }
    }
}

#[async_trait]
impl Cache for LateCache {
    async fn get(&self, key: &EntryKey) -> Option<Hit> {
        let mut early = Early::new(self.records.as_ref(), Op::Get, key);
        match self.cache(self.patience_ends).await {
            Ok(cache) => {
                early.hand_over();
                cache.get(key).await
            }
            Err(_) => {
                self.early_misses.0.fetch_add(1, Relaxed);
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
        // A put has the bytes of a compile that is done, so it waits also for an open that is
        // slower than the patience: a busy machine or a large store can make it so. A store
        // that another process keeps, or that cannot open, has failed soon after the patience,
        // so a put to it ends at once.
        let early = Early::new(self.records.as_ref(), Op::Put, key);
        let cache = self.cache(self.open_limit_ends).await?; // its record is an error
        early.hand_over();
        let late = |_| Error::Unavailable(format!("the put did not end in {PUT_LIMIT:?}"));
        timeout(PUT_LIMIT, cache.put(key, len, body))
            .await
            .map_err(late)?
    }

    async fn stats(&self) -> slicecache_api::Result<Stats> {
        self.cache(self.patience_ends).await?.stats().await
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

    #[tokio::test(start_paused = true)]
    async fn a_call_waits_for_a_store_that_is_busy_for_a_short_time() {
        let cache = opens_at(5, busy);
        assert!(cache.stats().await.is_ok());
        assert_eq!(cache.fault(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_store_that_stays_busy_is_a_miss_after_a_limit_and_is_used_when_it_is_free() {
        let cache = opens_at(200, busy);
        let start = Instant::now();
        assert!(cache.stats().await.is_err());
        assert!(cache.get(&key()).await.is_none());
        assert!(start.elapsed() <= PATIENCE + FIRST_RETRIES);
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

    /// The open of a store can take longer than the patience, for example when the machine is
    /// busy. The put of a compile that ends meanwhile must not be lost.
    #[tokio::test(start_paused = true)]
    async fn a_put_waits_for_an_open_that_is_slow_but_works() {
        let (release, released) = std::sync::mpsc::channel::<()>();
        let released = std::sync::Mutex::new(released);
        let cache = LateCache::start(
            move |early| {
                let _ = released.lock().unwrap().recv(); // the open runs until the test ends it
                Ok(early.add_to(Arc::new(Takes), DirectCounters::default()))
            },
            None,
        );
        // By hand: time does not go on by itself while the open runs.
        tokio::time::advance(PATIENCE + FIRST_RETRIES).await;
        assert!(
            cache.get(&key()).await.is_none(),
            "a get does not wait any more"
        );
        let (key, body) = (key(), stream::empty().boxed());
        let mut put = cache.put(&key, None, body);
        let early = (&mut put).now_or_never();
        release.send(()).unwrap();
        assert!(
            early.is_none(),
            "the put did not wait for the open: {early:?}"
        );
        assert_eq!(put.await, Ok(()));
    }

    /// A get that ends before the open is a miss to the build, and the put of that compile
    /// waits for the open and is counted. So the stats must count the miss too.
    #[tokio::test(start_paused = true)]
    async fn a_get_before_a_slow_open_ends_is_counted_as_a_miss() {
        let (release, released) = std::sync::mpsc::channel::<()>();
        let released = std::sync::Mutex::new(released);
        let cache = LateCache::start(
            move |early| {
                let _ = released.lock().unwrap().recv(); // the open runs until the test ends it
                Ok(early.add_to(Arc::new(Takes), DirectCounters::default()))
            },
            None,
        );
        tokio::time::advance(PATIENCE + FIRST_RETRIES).await;
        assert!(cache.get(&key()).await.is_none());
        let key = key();
        let put = cache.put(&key, None, stream::empty().boxed());
        release.send(()).unwrap();
        assert_eq!(put.await, Ok(()));
        // A get to the open cache is counted there, and not here again.
        assert!(cache.get(&key).await.is_none());
        let stats = cache.stats().await.unwrap();
        assert_eq!(stats.misses, 1, "{stats:?}");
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

    /// sccache can drop a get that waits (its read timeout). Its record is an error, as in the
    /// engine, and it is sent one time.
    #[tokio::test(start_paused = true)]
    async fn a_get_that_is_dropped_while_it_waits_has_one_error_record() {
        let (records, timings, _) = records();
        let cache = opens_at_with(u32::MAX, busy, Some(records));
        let key = key();
        let mut get = cache.get(&key);
        assert!((&mut get).now_or_never().is_none());
        drop(get);
        let all = timings.records();
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!((all[0].op, all[0].outcome), (Op::Get, Outcome::Error));
    }

    /// The open cache writes the record of each request that it gets, so the late cache must
    /// not write one too.
    #[tokio::test(start_paused = true)]
    async fn a_request_to_the_open_cache_has_no_record_of_the_late_cache() {
        let (records, timings, _) = records();
        let open =
            |early: &EarlyMisses| Ok(early.add_to(Arc::new(Takes), DirectCounters::default()));
        let cache = LateCache::start(open, Some(records));
        assert!(cache.get(&key()).await.is_none());
        let body = stream::empty().boxed();
        assert_eq!(cache.put(&key(), Some(0), body).await, Ok(()));
        assert!(timings.records().is_empty(), "{:?}", timings.records());
    }

    #[tokio::test(start_paused = true)]
    async fn an_open_that_hangs_holds_puts_only_until_a_limit_after_the_start() {
        let (release, released) = std::sync::mpsc::channel::<()>();
        let released = std::sync::Mutex::new(released);
        let cache = LateCache::start(
            move |early| {
                let _ = released.lock().unwrap().recv(); // the open runs until the test ends it
                Ok(early.add_to(Arc::new(Takes), DirectCounters::default()))
            },
            None,
        );
        tokio::time::advance(PATIENCE + FIRST_RETRIES).await;
        let (key, body) = (key(), stream::empty().boxed());
        let mut waits = cache.put(&key, None, body);
        let early = (&mut waits).now_or_never();
        tokio::time::advance(OPEN_LIMIT).await;
        let ended = waits.now_or_never();
        let late = cache
            .put(&key, None, stream::empty().boxed())
            .now_or_never();
        release.send(()).unwrap();
        assert!(
            early.is_none(),
            "the put did not wait for the open: {early:?}"
        );
        assert!(
            matches!(ended, Some(Err(Error::Unavailable(_)))),
            "{ended:?}"
        );
        assert!(matches!(late, Some(Err(Error::Unavailable(_)))), "{late:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_put_to_a_store_that_stays_busy_fails_soon_after_the_patience() {
        let cache = opens_at(u32::MAX, busy);
        let start = Instant::now();
        let body = stream::empty().boxed();
        assert!(cache.put(&key(), None, body).await.is_err());
        assert!(start.elapsed() <= PATIENCE + FIRST_RETRIES);
        let body = stream::empty().boxed();
        assert!(cache.put(&key(), None, body).await.is_err());
        assert!(start.elapsed() <= PATIENCE + FIRST_RETRIES);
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
        let body = stream::empty().boxed();
        assert!(cache.put(&key(), None, body).await.is_err());
    }
}
