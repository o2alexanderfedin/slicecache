use std::sync::Arc;
use std::time::Duration;

/// Our clock, given to SliceFS. So one clock drives the engine and the store.
pub(crate) struct SliceClock(pub(crate) Arc<dyn slicecache_api::Clock>);

impl storage_engine::Clock for SliceClock {
    fn now(&self) -> Duration {
        self.0.now()
    }

    fn sleep(&self, d: Duration) {
        self.0.sleep_blocking(d);
    }
}
