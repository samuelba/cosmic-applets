//! Talks to Docker's and Podman's API over their Unix sockets, follows their events, and starts
//! Podman's socket.

mod api;
pub mod discover;
mod follow;
pub mod service;
mod socket;

pub use api::Api;
pub use follow::{DISK_EVERY, USAGE_EVERY, follow, retry_after};
pub use socket::Socket;
