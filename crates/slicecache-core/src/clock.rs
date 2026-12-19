// This is the one place in the core that reads real time. Each other part gets a `Clock`.
#![allow(clippy::disallowed_methods)]

use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use slicecache_api::Clock;
use std::time::{Duration, Instant};

/// Real time. It starts at zero when the clock is made.
pub struct SystemClock(Instant);

impl Default for SystemClock {
    fn default() -> Self {
        SystemClock(Instant::now())
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }

    /// Call it inside a tokio runtime.
    fn sleep(&self, d: Duration) -> BoxFuture<'static, ()> {
        tokio::time::sleep(d).boxed()
    }

    fn sleep_blocking(&self, d: Duration) {
        std::thread::sleep(d);
    }
}
