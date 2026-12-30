//! The engine of slicecache. It knows only the traits of `slicecache-api`.
//!
//! The in-memory parts and the virtual clock are here too, because the tests of other
//! crates use them.

mod clock;
mod commit;
pub mod contract;
mod engine;
mod evict;
mod fetch;
mod health;
mod mem;
mod peers;
mod room;
mod virtual_clock;

pub use clock::SystemClock;
pub use commit::{GroupCommit, PendingPuts};
pub use engine::{Chunkers, Durability, Engine, Limits, Parts};
pub use evict::{BLIND_FOR, CHECK_EVERY, KEEP_FOR, LruLimit, SizeLimit};
pub use fetch::{COPY_WAIT, FETCH_CEILING, FIND_WAIT, REST};
pub use health::{FETCH_FLOOR, FIND_FLOOR, REST_CAP};
pub use mem::{
    FixedChunker, MemClient, MemDiscovery, MemFrontend, MemIndex, MemPendingLog, MemStore,
    MemTimings, MemTransport,
};
pub use peers::AskAllPeers;
pub use virtual_clock::VirtualClock;
