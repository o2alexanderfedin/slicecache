//! A cache that opens in the background, so that its user can start at once and never fails.

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use slicecache_api::{BodyStream, Cache, EntryKey, Error, Hit, Stats};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout, timeout_at};

/// For this time after the start, a get and a call for the stats wait for the cache, and a
/// failed open is tried again at once: another process can still have the store.
const PATIENCE: Duration = Duration::from_secs(5);
const FIRST_RETRIES: Duration = Duration::from_millis(50);
const LATER_RETRIES: Duration = Duration::from_secs(10);
/// The build waits for a put, so a disk that does not answer must not hold it for ever.
const PUT_LIMIT: Duration = Duration::from_secs(60);
/// A put waits for an open that runs, but only until this time after the start. So an open
/// that hangs holds the build for this time in total, and not each put for it.
const OPEN_LIMIT: Duration = Duration::from_secs(60);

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
    /// `cache`, with these misses in its stats. Only this makes a [`Counted`], which is what
    /// the open of [`LateCache::start`] must give.
    pub fn add_to(&self, cache: Arc<dyn Cache>) -> Counted {
        Counted(Arc::new(WithEarlyMisses {
            cache,
            early: self.clone(),
        }))
    }
}

/// A cache whose stats count the early misses.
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
        Ok(stats)
    }
}

/// Until the cache is open, each get is a miss. A put waits while an open runs, and stores
/// nothing when the cache cannot open.
pub struct LateCache {
    state: watch::Receiver<State>,
    patience_ends: Instant,
    open_limit_ends: Instant,
    early_misses: EarlyMisses,
}

impl LateCache {
    /// Call `open` in the background until it gives a cache. Call this inside a tokio runtime.
    /// A get before the open is a miss to the build too, so `open` gives its cache through
    /// [`EarlyMisses::add_to`]; each other way to its stats must use [`Counted::cache`].
    pub fn start(
        open: impl Fn(&EarlyMisses) -> Result<Counted> + Send + Sync + 'static,
    ) -> LateCache {
        let (patience_ends, open_limit_ends) =
            (Instant::now() + PATIENCE, Instant::now() + OPEN_LIMIT);
        let (sender, state) = watch::channel(State::Opening("it starts".into()));
        let (open, early_misses) = (Arc::new(open), EarlyMisses::default());
        let early = early_misses.clone();
        tokio::spawn(async move {
            loop {
                let (open, early) = (open.clone(), early.clone());
                // A panic is an error here too: a damaged index can cause one.
                let opened = tokio::task::spawn_blocking(move || open(&early)).await;
                let error = match opened.unwrap_or_else(|e| Err(anyhow!("{e}"))) {
                    Ok(Counted(cache)) => {
                        sender.send_replace(State::Open(cache));
                        return;
                    }
                    Err(e) => e,
                };
                let text = format!("{error:#}");
                let can_pass = matches!(error.downcast_ref(), Some(Error::Unavailable(_)));
                if can_pass && Instant::now() < patience_ends {
                    sender.send_replace(State::Opening(text));
                    sleep(FIRST_RETRIES).await;
                } else {
                    tracing::error!("slicecache did not start, so nothing is cached: {text}");
                    sender.send_replace(State::Failed(text));
                    sleep(LATER_RETRIES).await;
                }
            }
        });
        LateCache {
            state,
            patience_ends,
            open_limit_ends,
            early_misses,
        }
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
        match self.cache(self.patience_ends).await {
            Ok(cache) => cache.get(key).await,
            Err(_) => {
                self.early_misses.0.fetch_add(1, Relaxed);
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
        let cache = self.cache(self.open_limit_ends).await?;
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
        let calls = AtomicU32::new(1);
        LateCache::start(move |early| {
            if calls.fetch_add(1, Ordering::SeqCst) < at {
                return Err(error());
            }
            Ok(early.add_to(Arc::new(Stuck)))
        })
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

    /// The open of a store can take longer than the patience, for example when the machine is
    /// busy. The put of a compile that ends meanwhile must not be lost.
    #[tokio::test(start_paused = true)]
    async fn a_put_waits_for_an_open_that_is_slow_but_works() {
        let (release, released) = std::sync::mpsc::channel::<()>();
        let released = std::sync::Mutex::new(released);
        let cache = LateCache::start(move |early| {
            let _ = released.lock().unwrap().recv(); // the open runs until the test ends it
            Ok(early.add_to(Arc::new(Takes)))
        });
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
        let cache = LateCache::start(move |early| {
            let _ = released.lock().unwrap().recv(); // the open runs until the test ends it
            Ok(early.add_to(Arc::new(Takes)))
        });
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

    #[tokio::test(start_paused = true)]
    async fn an_open_that_hangs_holds_puts_only_until_a_limit_after_the_start() {
        let (release, released) = std::sync::mpsc::channel::<()>();
        let released = std::sync::Mutex::new(released);
        let cache = LateCache::start(move |early| {
            let _ = released.lock().unwrap().recv(); // the open runs until the test ends it
            Ok(early.add_to(Arc::new(Takes)))
        });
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
