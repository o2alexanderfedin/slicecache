//! The engine of slicecache. It knows only the traits of `slicecache-api`.
//!
//! The in-memory parts and the virtual clock are here too, because the tests of other
//! crates use them.

mod clock;
mod commit;
mod engine;
mod mem;
mod virtual_clock;

pub use clock::SystemClock;
pub use commit::GroupCommit;
pub use engine::{Chunkers, Engine, Limits, Parts};
pub use mem::{FixedChunker, MemIndex, MemStore};
pub use virtual_clock::VirtualClock;
