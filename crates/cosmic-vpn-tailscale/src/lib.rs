//! Tailscale, through tailscaled's LocalAPI on `/var/run/tailscale/tailscaled.sock`.
//!
//! Reading the status works for every user. Changing anything, listing accounts and Taildrop
//! need the user to be tailscaled's operator (`sudo tailscale set --operator=$USER`); without
//! that, tailscaled answers 403 and the error carries a fix.

mod client;
mod convert;
mod taildrop;
mod types;

pub use taildrop::{FileTarget, WaitingFile, unique_path};

use std::path::PathBuf;
use std::time::Duration;

use cosmic_vpn_core::{
    Backend, Command, Connection, Error, Event, Outcome, Status, ToggleKey, VpnKind,
};
use futures::stream::{BoxStream, StreamExt as _};
use hyper::Method;
use serde_json::{Value, json};

use crate::client::Client;
use crate::types::{PrefsJson, ProfileJson, StatusJson};

pub const DEFAULT_SOCKET: &str = "/var/run/tailscale/tailscaled.sock";
/// Overrides the socket, for tests and development.
pub const SOCKET_ENV: &str = "COSMIC_VPN_TAILSCALE_SOCKET";
/// What the watch asks for: the current state first, and no private keys. (Newer tailscaled
/// refuses the rate-limit bit, 256.)
const WATCH_MASK: u32 = 2 | 16;
/// How long sign-in waits for tailscaled to come up with the page to visit.
const LOGIN_WAIT: Duration = Duration::from_secs(30);
const LOGIN_POLL: Duration = Duration::from_millis(500);

/// tailscaled's socket: [`SOCKET_ENV`], or else [`DEFAULT_SOCKET`].
pub fn socket_path() -> PathBuf {
    std::env::var_os(SOCKET_ENV).map_or_else(|| PathBuf::from(DEFAULT_SOCKET), PathBuf::from)
}

/// Whether Tailscale is installed here: its socket or its binary is there.
pub fn installed() -> bool {
    socket_path().exists() || client::find_program("tailscale").is_some()
}

#[derive(Debug, Clone)]
pub struct Tailscale {
    client: Client,
    login_wait: Duration,
}

impl Default for Tailscale {
    fn default() -> Self {
        Self::with_socket(socket_path())
    }
}

impl Tailscale {
    pub fn with_socket(socket: PathBuf) -> Self {
        Self {
            client: Client::new(socket),
            login_wait: LOGIN_WAIT,
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn with_login_wait(mut self, wait: Duration) -> Self {
        self.login_wait = wait;
        self
    }

    async fn raw_status(&self) -> Result<StatusJson, Error> {
        self.client.get_json("status").await
    }

    async fn profiles(&self) -> Result<Vec<cosmic_vpn_core::Profile>, Error> {
        let list: Vec<ProfileJson> = self.client.get_json("profiles/").await?;
        let current: ProfileJson = self.client.get_json("profiles/current").await?;
        Ok(convert::profiles(&list, &current.id))
    }

    /// Changes preferences: each field also needs `<Field>Set: true`, or tailscaled leaves it.
    async fn set_prefs(&self, fields: &[(&str, Value)]) -> Result<(), Error> {
        let mut patch = serde_json::Map::new();
        for (field, value) in fields {
            patch.insert((*field).to_owned(), value.clone());
            patch.insert(format!("{field}Set"), Value::Bool(true));
        }
        self.client
            .call(Method::PATCH, "prefs", Some(&Value::Object(patch)))
            .await
            .map(drop)
    }

    /// Starts an interactive sign-in and waits for the page the user has to open.
    async fn login(&self) -> Result<Outcome, Error> {
        self.client
            .call(Method::POST, "login-interactive", None)
            .await?;
        let deadline = tokio::time::Instant::now() + self.login_wait;
        loop {
            let status = self.raw_status().await?;
            if !status.auth_url.is_empty() {
                return Ok(Outcome::OpenUrl(status.auth_url));
            }
            if status.backend_state == "Running" || tokio::time::Instant::now() >= deadline {
                return Ok(Outcome::Done);
            }
            tokio::time::sleep(LOGIN_POLL).await;
        }
    }

    fn toggle_field(key: ToggleKey) -> Option<&'static str> {
        Some(match key {
            ToggleKey::AcceptRoutes => "RouteAll",
            ToggleKey::AcceptDns => "CorpDNS",
            ToggleKey::Ssh => "RunSSH",
            ToggleKey::BlockIncoming => "ShieldsUp",
            ToggleKey::ExitNodeAllowLan => "ExitNodeAllowLANAccess",
            ToggleKey::BlockLan | ToggleKey::LazyConnections => return None,
        })
    }
}

impl Backend for Tailscale {
    fn kind(&self) -> VpnKind {
        VpnKind::Tailscale
    }

    fn installed(&self) -> bool {
        self.client.socket().exists() || client::find_program("tailscale").is_some()
    }

    async fn status(&self) -> Result<Status, Error> {
        let json = self.raw_status().await?;
        let prefs: Option<PrefsJson> = match self.client.get_json("prefs").await {
            Ok(prefs) => Some(prefs),
            Err(error) => {
                tracing::debug!(%error, "cannot read Tailscale preferences");
                None
            }
        };
        let profiles = self.profiles().await;
        Ok(convert::status(&json, prefs.as_ref(), profiles))
    }

    async fn run(&self, command: Command) -> Result<Outcome, Error> {
        match command {
            Command::Connect => {
                self.set_prefs(&[("WantRunning", json!(true))]).await?;
                if matches!(
                    convert::connection(&self.raw_status().await?),
                    Connection::NeedsLogin { .. }
                ) {
                    return self.login().await;
                }
            }
            Command::Disconnect => self.set_prefs(&[("WantRunning", json!(false))]).await?,
            Command::Login => return self.login().await,
            Command::SetExitNode(id) => {
                self.set_prefs(&[
                    ("ExitNodeID", json!(id.unwrap_or_default())),
                    ("ExitNodeIP", json!("")),
                ])
                .await?;
            }
            Command::SwitchProfile(id) => {
                self.client
                    .call(
                        Method::POST,
                        &format!("profiles/{}", client::escape(&id)),
                        None,
                    )
                    .await?;
            }
            Command::SetToggle(key, on) => {
                let field = Self::toggle_field(key).ok_or_else(|| {
                    Error::Daemon(format!("Tailscale has no setting for {}", key.label()))
                })?;
                self.set_prefs(&[(field, json!(on))]).await?;
            }
            Command::SetNetwork { .. } => {
                return Err(Error::Daemon(
                    "Tailscale uses all subnet routes or none; turn on \"Use subnet routes\""
                        .to_owned(),
                ));
            }
        }
        Ok(Outcome::Done)
    }

    async fn watch(&self) -> Result<BoxStream<'static, Event>, Error> {
        let chunks = self
            .client
            .stream(&format!("watch-ipn-bus?mask={WATCH_MASK}"))
            .await?;
        let lines = lines(chunks);
        Ok(lines
            .flat_map(|line| futures::stream::iter(events(&line)))
            .boxed())
    }
}

/// Splits a stream of chunks into lines; it ends at the first error.
fn lines(
    chunks: impl futures::Stream<Item = Result<bytes::Bytes, Error>> + Send + 'static,
) -> impl futures::Stream<Item = Vec<u8>> + Send + 'static {
    futures::stream::unfold(
        (Box::pin(chunks), Vec::<u8>::new()),
        |(mut chunks, mut buffer)| async move {
            loop {
                if let Some(end) = buffer.iter().position(|&byte| byte == b'\n') {
                    let rest = buffer.split_off(end + 1);
                    let mut line = std::mem::replace(&mut buffer, rest);
                    line.pop();
                    return Some((line, (chunks, buffer)));
                }
                match chunks.next().await {
                    Some(Ok(chunk)) => buffer.extend_from_slice(&chunk),
                    Some(Err(error)) => {
                        tracing::debug!(%error, "the Tailscale watch ended");
                        return None;
                    }
                    None => return None,
                }
            }
        },
    )
}

/// What one notification from the IPN bus means for the applet.
fn events(line: &[u8]) -> Vec<Event> {
    let Ok(Value::Object(notify)) = serde_json::from_slice::<Value>(line) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    if [
        "State",
        "Prefs",
        "NetMap",
        "LoginFinished",
        "Health",
        "ErrMessage",
    ]
    .iter()
    .any(|key| notify.contains_key(*key))
    {
        events.push(Event::Changed);
    }
    if notify.contains_key("FilesWaiting") {
        events.push(Event::FilesWaiting);
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_become_events() {
        assert_eq!(events(br#"{"State": 6}"#), [Event::Changed]);
        assert_eq!(events(br#"{"FilesWaiting": {}}"#), [Event::FilesWaiting]);
        assert_eq!(
            events(br#"{"NetMap": {}, "FilesWaiting": {}}"#),
            [Event::Changed, Event::FilesWaiting]
        );
        assert!(events(br#"{"Engine": {}}"#).is_empty());
        assert!(events(b"not json").is_empty());
    }

    #[tokio::test]
    async fn chunks_split_into_lines() {
        let chunks = futures::stream::iter([
            Ok(bytes::Bytes::from_static(b"{\"a\":1}\n{\"b\"")),
            Ok(bytes::Bytes::from_static(b":2}\n\n{\"c\":3}\n")),
            Err(Error::NotRunning("gone".into())),
            Ok(bytes::Bytes::from_static(b"{\"never\":1}\n")),
        ]);
        let lines: Vec<Vec<u8>> = lines(chunks).collect().await;
        assert_eq!(
            lines,
            [
                b"{\"a\":1}".to_vec(),
                b"{\"b\":2}".to_vec(),
                Vec::new(),
                b"{\"c\":3}".to_vec()
            ]
        );
    }

    #[test]
    fn toggles_map_to_prefs() {
        assert_eq!(
            Tailscale::toggle_field(ToggleKey::AcceptDns),
            Some("CorpDNS")
        );
        assert_eq!(Tailscale::toggle_field(ToggleKey::BlockLan), None);
    }
}
