//! Each configured server as the applet runs it: how to reach it, what it knows of it, and the
//! subscription that follows it.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cosmic::iced::Subscription;
use cosmic_syncthing_client::discover::Local;
use cosmic_syncthing_client::{Endpoint, Server, follow};
use cosmic_syncthing_core::{Error, Link, ServerState, Update};
use futures::StreamExt as _;

use crate::config::ServerConfig;

/// What reaching a server takes. When it changes, the server is followed anew.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Signature {
    url: String,
    key: String,
    pin: Option<String>,
}

impl fmt::Debug for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signature")
            .field("url", &self.url)
            .field("pin", &self.pin)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Runtime {
    pub state: ServerState,
    pub client: Option<Server>,
    signature: Option<Signature>,
    /// Folders and files of this server are on this computer.
    pub local_files: bool,
}

/// How to reach `server`, or why it cannot be reached. `keys_loaded` says whether the keyring
/// has answered yet.
pub fn reach(
    server: &ServerConfig,
    local: Option<&Local>,
    key: Option<&str>,
    keys_loaded: bool,
) -> Result<(Endpoint, String, Option<String>), Error> {
    if server.local {
        let local = local.ok_or_else(|| {
            Error::Service("This computer has no Syncthing set up for this user.".to_owned())
        })?;
        let endpoint = Endpoint::parse(&local.url).map_err(Error::Service)?;
        return Ok((endpoint, local.api_key.clone(), local.cert_sha256.clone()));
    }
    let endpoint = Endpoint::parse(&server.url).map_err(Error::Service)?;
    match key {
        Some(key) => Ok((endpoint, key.to_owned(), server.cert_sha256.clone())),
        None if keys_loaded => Err(Error::NoKey),
        None => Err(Error::Unreachable("waiting for the keyring".to_owned())),
    }
}

impl Runtime {
    /// A runtime that only shows `state`, for pictures and tests.
    pub fn showing(state: ServerState, local_files: bool) -> Self {
        Self {
            state,
            local_files,
            ..Self::default()
        }
    }

    /// The runtime after the server's settings or key changed: it keeps what it knows while
    /// the way to reach the server stays the same.
    #[must_use]
    pub fn renewed(
        &self,
        reach: Result<(Endpoint, String, Option<String>), Error>,
        local_server: bool,
    ) -> Self {
        match reach {
            Ok((endpoint, key, pin)) => {
                let signature = Signature {
                    url: endpoint.url(),
                    key: key.clone(),
                    pin: pin.clone(),
                };
                if self.signature.as_ref() == Some(&signature) {
                    return self.clone();
                }
                let local_files = local_server || endpoint.is_loopback();
                Self {
                    state: ServerState::default(),
                    client: Some(Server::new(endpoint, &key, pin.as_deref())),
                    signature: Some(signature),
                    local_files,
                }
            }
            Err(error) => Self {
                state: ServerState {
                    link: Link::Down(error),
                    ..ServerState::default()
                },
                ..Self::default()
            },
        }
    }

    /// Follows the server while the subscription lives.
    pub fn watch(&self, id: &str, looking: &Arc<AtomicBool>) -> Option<Watch> {
        Some(Watch {
            id: id.to_owned(),
            signature: self.signature.clone()?,
            server: self.client.clone()?,
            looking: looking.clone(),
        })
    }

    #[must_use]
    pub fn apply(&self, update: Update) -> Self {
        Self {
            state: self.state.apply(update),
            ..self.clone()
        }
    }

    pub fn web_ui(&self) -> Option<String> {
        self.client.as_ref().map(|client| client.endpoint().url())
    }
}

#[derive(Debug, Clone)]
pub struct Watch {
    id: String,
    signature: Signature,
    server: Server,
    looking: Arc<AtomicBool>,
}

impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.signature.hash(state);
    }
}

impl Watch {
    /// The server's updates, with its ID.
    pub fn subscription(self) -> Subscription<(String, Update)> {
        Subscription::run_with(self, |watch| {
            let id = watch.id.clone();
            follow(watch.server.clone(), watch.looking.clone())
                .map(move |update| (id.clone(), update))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn local() -> Local {
        Local {
            url: "http://127.0.0.1:8384".into(),
            api_key: "local-key".into(),
            config: PathBuf::from("/config.xml"),
            cert_sha256: None,
        }
    }

    fn nas() -> ServerConfig {
        ServerConfig {
            id: "nas".into(),
            url: "https://nas.lan:8384".into(),
            cert_sha256: Some("AB".into()),
            ..ServerConfig::default()
        }
    }

    #[test]
    fn the_local_server_is_reached_through_its_config() {
        let (endpoint, key, pin) =
            reach(&ServerConfig::local(), Some(&local()), None, true).unwrap();
        assert_eq!(endpoint.port, 8384);
        assert_eq!((key.as_str(), pin), ("local-key", None));
        assert!(matches!(
            reach(&ServerConfig::local(), None, None, true),
            Err(Error::Service(_))
        ));
    }

    #[test]
    fn the_local_server_over_https_is_pinned_to_its_certificate() {
        let secure = Local {
            url: "https://127.0.0.1:8384".into(),
            cert_sha256: Some("AB:CD".into()),
            ..local()
        };
        let (endpoint, _, pin) = reach(&ServerConfig::local(), Some(&secure), None, true).unwrap();
        assert!(endpoint.tls);
        assert_eq!(pin.as_deref(), Some("AB:CD"));
    }

    #[test]
    fn a_remote_server_waits_for_its_key() {
        assert!(matches!(
            reach(&nas(), None, None, false),
            Err(Error::Unreachable(_))
        ));
        assert_eq!(reach(&nas(), None, None, true), Err(Error::NoKey));
        let (_, key, pin) = reach(&nas(), None, Some("k"), true).unwrap();
        assert_eq!((key.as_str(), pin.as_deref()), ("k", Some("AB")));
        let broken = ServerConfig {
            url: "ftp://x".into(),
            ..nas()
        };
        assert!(matches!(
            reach(&broken, None, Some("k"), true),
            Err(Error::Service(_))
        ));
    }

    #[test]
    fn a_runtime_keeps_its_state_while_the_way_stays_the_same() {
        let looking = Arc::new(AtomicBool::new(false));
        let first = Runtime::default().renewed(reach(&nas(), None, Some("k"), true), false);
        assert!(!first.local_files);
        assert_eq!(first.web_ui().as_deref(), Some("https://nas.lan:8384/"));
        let online = first.apply(Update::Snapshot(Box::default()));
        assert!(online.state.is_online());
        let same = online.renewed(reach(&nas(), None, Some("k"), true), false);
        assert!(same.state.is_online());
        let rekeyed = online.renewed(reach(&nas(), None, Some("other"), true), false);
        assert!(!rekeyed.state.is_online());
        assert!(rekeyed.watch("nas", &looking).is_some());

        let failed = online.renewed(Err(Error::NoKey), false);
        assert_eq!(failed.state.link, Link::Down(Error::NoKey));
        assert!(failed.watch("nas", &looking).is_none());
        assert!(failed.web_ui().is_none());
    }

    #[test]
    fn the_key_stays_out_of_logs() {
        let runtime = Runtime::default().renewed(reach(&nas(), None, Some("hush"), true), false);
        assert!(!format!("{runtime:?}").contains("hush"));
    }

    #[test]
    fn loopback_servers_have_their_files_here() {
        let here = ServerConfig {
            url: "http://localhost:8385".into(),
            ..nas()
        };
        let runtime = Runtime::default().renewed(reach(&here, None, Some("k"), true), false);
        assert!(runtime.local_files);
        let local = Runtime::default().renewed(
            reach(&ServerConfig::local(), Some(&local()), None, true),
            true,
        );
        assert!(local.local_files);
    }
}
