//! The engine of slicecache. It knows only the traits of `slicecache-api`.

mod engine;

pub use engine::{Chunkers, Engine, Limits, Parts};
