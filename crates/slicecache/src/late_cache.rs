//! A cache that opens in the background, so that its user can start at once and never fails.

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use slicecache_api::{BodyStream, Cache, EntryKey, Error, Hit, Stats};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout, timeout_at};

/// For this time after the start, a call waits for the cache, and a failed open is tried again
/// at once: another process can still have the store.
const PATIENCE: Duration = Duration::from_secs(5);
const FIRST_RETRIES: Duration = Duration::from_millis(50);
const LATER_RETRIES: Duration = Duration::from_secs(10);
/// The build waits for a put, so a disk that does not answer must not hold it for ever.
const PUT_LIMIT: Duration = Duration::from_secs(60);

#[derive(Clone)]
enum State {
    /// Not open yet. It has the last error, if there is one.
    Opening(String),
    /// Not open, and nobody waits any more. The retries go on.
    Failed(String),
    Open(Arc<dyn Cache>),
}

/// Until the cache is open, each get is a miss and nothing is stored.
pub struct LateCache {
    state: watch::Receiver<State>,
    patience_ends: Instant,
}

impl LateCache {
    /// Call `open` in the background until it gives a cache. Call this inside a tokio runtime.
    pub fn start(open: impl Fn() -> Result<Arc<dyn Cache>> + Send + Sync + 'static) -> LateCache {
        let patience_ends = Instant::now() + PATIENCE;
        let (sender, state) = watch::channel(State::Opening("it starts".into()));
        let open = Arc::new(open);
        tokio::spawn(async move {
            loop {
                let open = open.clone();
                // A panic is an error here too: a damaged index can cause one.
                let opened = tokio::task::spawn_blocking(move || open()).await;
                let error = match opened.unwrap_or_else(|e| Err(anyhow!("{e}"))) {
                    Ok(cache) => {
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
        }
    }

    /// Why there is no cache now. `None` when it is open.
    pub fn fault(&self) -> Option<String> {
        match &*self.state.borrow() {
            State::Open(_) => None,
            State::Opening(why) | State::Failed(why) => Some(why.clone()),
        }
    }

    async fn cache(&self) -> slicecache_api::Result<Arc<dyn Cache>> {
        let mut state = self.state.clone();
        let settled = state.wait_for(|state| !matches!(state, State::Opening(_)));
        // At the end of the time, the state says what the last error was.
        let _ = timeout_at(self.patience_ends, settled).await;
        match &*self.state.borrow() {
            State::Open(cache) => Ok(cache.clone()),
            State::Opening(why) | State::Failed(why) => Err(Error::Unavailable(why.clone())),
        }
    }
}

#[async_trait]
impl Cache for LateCache {
    async fn get(&self, key: &EntryKey) -> Option<Hit> {
        self.cache().await.ok()?.get(key).await
    }

    async fn put(
        &self,
        key: &EntryKey,
        len: Option<u64>,
        body: BodyStream,
    ) -> slicecache_api::Result<()> {
        let cache = self.cache().await?;
        let late = |_| Error::Unavailable(format!("the put did not end in {PUT_LIMIT:?}"));
        timeout(PUT_LIMIT, cache.put(key, len, body))
            .await
            .map_err(late)?
    }

    async fn stats(&self) -> slicecache_api::Result<Stats> {
        self.cache().await?.stats().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{StreamExt, stream};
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

    fn key() -> EntryKey {
        EntryKey::new(Namespace::parse("test").unwrap(), vec![1]).unwrap()
    }

    /// Opens at call number `at`, and gives `error` before that.
    fn opens_at(at: u32, error: fn() -> anyhow::Error) -> LateCache {
        let calls = AtomicU32::new(1);
        LateCache::start(move || {
            if calls.fetch_add(1, Ordering::SeqCst) < at {
                return Err(error());
            }
            Ok(Arc::new(Stuck) as _)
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
