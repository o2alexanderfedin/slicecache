//! The sccache server ends after its idle time with no request. Requests that it serves outside
//! sccache (ccache frames on the CRSH socket, and `slicecache stats`, `put` and `get` on the
//! socket of slicecache) start that time again, as the requests of sccache do.

use async_trait::async_trait;
use bytes::Bytes;
use slicecache_api::{BodyStream, Cache, EntryKey, Hit, Stats};
use slicecache_crsh::{Backend, Fault, Info};
use std::sync::Arc;

/// What each request calls first: the server has work now.
pub type Pulse = Arc<dyn Fn() + Send + Sync>;

/// A [`Cache`] or a ccache [`Backend`] that calls a [`Pulse`] at the start of each request.
pub struct KeepAlive<T> {
    inner: T,
    pulse: Pulse,
}

impl<T> KeepAlive<T> {
    pub fn new(inner: T, pulse: Pulse) -> KeepAlive<T> {
        KeepAlive { inner, pulse }
    }
}

#[async_trait]
impl Cache for KeepAlive<Arc<dyn Cache>> {
    async fn get(&self, key: &EntryKey) -> Option<Hit> {
        (self.pulse)();
        self.inner.get(key).await
    }

    async fn put(
        &self,
        key: &EntryKey,
        len: Option<u64>,
        body: BodyStream,
    ) -> slicecache_api::Result<()> {
        (self.pulse)();
        self.inner.put(key, len, body).await
    }

    async fn stats(&self) -> slicecache_api::Result<Stats> {
        (self.pulse)();
        self.inner.stats().await
    }
}

/// Each method goes to `B`, also `exists` and `info`, which have defaults that `B` can change.
#[async_trait]
impl<B: Backend> Backend for KeepAlive<B> {
    async fn get(&self, key: &[u8]) -> Result<Option<Bytes>, Fault> {
        (self.pulse)();
        self.inner.get(key).await
    }

    async fn put(&self, key: &[u8], value: Bytes, overwrite: bool) -> Result<bool, Fault> {
        (self.pulse)();
        self.inner.put(key, value, overwrite).await
    }

    async fn remove(&self, key: &[u8]) -> Result<bool, Fault> {
        (self.pulse)();
        self.inner.remove(key).await
    }

    async fn exists(&self, key: &[u8]) -> Result<bool, Fault> {
        (self.pulse)();
        self.inner.exists(key).await
    }

    async fn info(&self) -> Info {
        (self.pulse)();
        self.inner.info().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{StreamExt, stream};
    use slicecache_api::Namespace;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A pulse that counts its calls.
    fn counter() -> (Pulse, Arc<AtomicU32>) {
        let count = Arc::new(AtomicU32::new(0));
        let counted = count.clone();
        let pulse: Pulse = Arc::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        (pulse, count)
    }

    /// Answers that no default gives, so a test sees that the call reached it.
    struct Marked;

    #[async_trait]
    impl Backend for Marked {
        async fn get(&self, _: &[u8]) -> Result<Option<Bytes>, Fault> {
            Ok(Some(Bytes::from_static(b"got")))
        }

        async fn put(&self, _: &[u8], _: Bytes, _: bool) -> Result<bool, Fault> {
            Ok(true)
        }

        async fn remove(&self, _: &[u8]) -> Result<bool, Fault> {
            Ok(true)
        }

        /// Not the default, which would say true after the get above.
        async fn exists(&self, _: &[u8]) -> Result<bool, Fault> {
            Ok(false)
        }

        async fn info(&self) -> Info {
            Info {
                identity: "marked".to_owned(),
                diagnostics: Vec::new(),
            }
        }
    }

    #[async_trait]
    impl Cache for Marked {
        async fn get(&self, _: &EntryKey) -> Option<Hit> {
            Some(Hit {
                len: 0,
                body: stream::empty().boxed(),
            })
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
            Ok(Stats {
                puts: 7,
                ..Stats::default()
            })
        }
    }

    #[tokio::test]
    async fn each_ccache_request_pulses_once_and_reaches_the_backend() {
        let (pulse, count) = counter();
        let backend = KeepAlive::new(Marked, pulse);
        let pulses = || count.load(Ordering::SeqCst);
        assert_eq!(pulses(), 0);
        assert_eq!(
            backend.get(b"k").await,
            Ok(Some(Bytes::from_static(b"got")))
        );
        assert_eq!(pulses(), 1);
        assert_eq!(backend.put(b"k", Bytes::new(), true).await, Ok(true));
        assert_eq!(pulses(), 2);
        assert_eq!(backend.remove(b"k").await, Ok(true));
        assert_eq!(pulses(), 3);
        assert_eq!(backend.exists(b"k").await, Ok(false));
        assert_eq!(pulses(), 4);
        assert_eq!(backend.info().await.identity, "marked");
        assert_eq!(pulses(), 5);
    }

    #[tokio::test]
    async fn each_cache_request_pulses_once_and_reaches_the_cache() {
        let (pulse, count) = counter();
        let cache = KeepAlive::new(Arc::new(Marked) as Arc<dyn Cache>, pulse);
        let pulses = || count.load(Ordering::SeqCst);
        let key = EntryKey::new(Namespace::parse("test").unwrap(), b"k".to_vec()).unwrap();
        assert!(cache.get(&key).await.is_some());
        assert_eq!(pulses(), 1);
        let body = stream::empty().boxed();
        assert!(cache.put(&key, Some(0), body).await.is_ok());
        assert_eq!(pulses(), 2);
        assert_eq!(cache.stats().await.unwrap().puts, 7);
        assert_eq!(pulses(), 3);
    }
}
