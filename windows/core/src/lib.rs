//! The StreamPlay streaming engine, ported from the Android app's `stream` and `data` packages.
//!
//! Nothing here depends on the GUI or on libmpv, so it can be tested on its own.

pub mod block_cache;
pub mod bridge;
pub mod request;
pub mod ring_cache;
pub mod session;
pub mod sniffer;
pub mod store;
pub mod text;
