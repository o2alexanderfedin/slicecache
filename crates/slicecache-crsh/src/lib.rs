//! The protocol of ccache storage helpers (CRSH), version 1, as `doc/remote_storage_helper_spec.md`
//! of ccache 4.14 says: the frames ([`codec`]), a server over a [`Backend`], a client, and a
//! backend over a slicecache `Cache`.

mod client;
pub mod codec;
mod server;

pub use client::{Client, ClientError};
pub use codec::{Info, Key};
pub use server::{Backend, CAPABILITIES, CacheBackend, Ended, Fault, NAMESPACE, Server, StopMode};
