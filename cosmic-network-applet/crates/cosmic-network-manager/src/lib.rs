//! Talks to NetworkManager over D-Bus.
//!
//! [`Client::watch`] reads everything once and then follows NetworkManager's signals, so an idle
//! desktop costs no D-Bus calls. [`Client::serve_secrets`] answers NetworkManager's questions for
//! passwords, from the keyring first.

mod actions;
mod agent;
mod bus;
mod keyring;
mod profile;
mod tree;
mod watch;

use cosmic_network_core::{Error, Secrets};
use zbus::Connection;

pub use actions::Radios;
pub use agent::{AgentEvent, Prompt};
pub use profile::{Login, NewNetwork};
pub use watch::Watch;

#[derive(Debug, Clone)]
pub struct Client {
    system: Connection,
    agent: agent::Agent,
}

impl Client {
    pub async fn connect() -> Result<Self, Error> {
        let system = Connection::system().await.map_err(|e| bus::error(&e))?;
        let session = Connection::session()
            .await
            .inspect_err(|e| tracing::warn!("no session bus, so no keyring: {e}"))
            .ok();
        Ok(Self::new(system, session))
    }

    /// With NetworkManager on one bus and the keyring on the other.
    pub fn new(system: Connection, session: Option<Connection>) -> Self {
        Self {
            agent: agent::Agent::new(system.clone(), session),
            system,
        }
    }

    /// Answers a [`Prompt`]. `None` is the user's refusal.
    pub fn answer(&self, prompt: u64, secrets: Option<Secrets>) {
        self.agent.answer(prompt, secrets);
    }
}
