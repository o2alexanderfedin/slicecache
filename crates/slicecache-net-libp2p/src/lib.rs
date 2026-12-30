//! The peers of slicecache over libp2p: QUIC, and TCP when QUIC does not work.
//!
//! A peer is a machine that proves the group key. [`Node`] is the transport. A [`Discovery`]
//! only says where a machine may be: [`FixedList`] and [`Mdns`] are here.
//!
//! [`Discovery`]: slicecache_api::Discovery

mod discovery;
mod identity;
mod lifetimes;
mod node;
mod proof;
mod wire;

pub use discovery::{FixedList, Mdns};
pub use identity::identity;
pub use lifetimes::IDLE_CLOSE;
pub use node::{Node, ROUND};
pub use proof::GroupKey;
