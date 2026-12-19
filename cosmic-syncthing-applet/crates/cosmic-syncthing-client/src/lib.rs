//! Talks to Syncthing's REST API, finds the local Syncthing and follows its events.

mod api;
pub mod discover;
mod follow;
mod http;
pub mod service;
mod tls;

pub use api::Server;
pub use follow::{TRAFFIC_FAST, TRAFFIC_SLOW, follow, retry_after};
pub use http::Endpoint;
pub use tls::{fingerprint, same_fingerprint};
