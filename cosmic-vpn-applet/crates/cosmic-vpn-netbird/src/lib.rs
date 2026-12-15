//! NetBird, through its daemon's gRPC API on `/var/run/netbird.sock`.
//!
//! The daemon lets every local user connect, disconnect and change most settings of the
//! profiles they own; a few settings, such as allowing SSH, need root, and the daemon then
//! answers with a `PermissionDenied` the applet shows as it is.

mod convert;

pub mod proto {
    #![allow(clippy::all, clippy::pedantic, missing_debug_implementations)]
    tonic::include_proto!("daemon");
}

#[cfg(feature = "test-server")]
pub mod test_server {
    #![allow(clippy::all, clippy::pedantic, missing_debug_implementations)]
    include!(concat!(env!("OUT_DIR"), "/test_server/daemon.rs"));
}

use std::path::PathBuf;

use cosmic_vpn_core::{
    Backend, Command, Connection, Error, Event, Outcome, Status, ToggleKey, VpnKind,
};
use futures::stream::{BoxStream, StreamExt as _};
use hyper_util::rt::TokioIo;
use tonic::transport::{Channel, Endpoint, Uri};

use crate::proto::daemon_service_client::DaemonServiceClient;

pub const DEFAULT_SOCKET: &str = "/var/run/netbird.sock";
/// Overrides the socket, for tests and development.
pub const SOCKET_ENV: &str = "COSMIC_VPN_NETBIRD_SOCKET";

/// The daemon's socket: [`SOCKET_ENV`], or else [`DEFAULT_SOCKET`].
pub fn socket_path() -> PathBuf {
    std::env::var_os(SOCKET_ENV).map_or_else(|| PathBuf::from(DEFAULT_SOCKET), PathBuf::from)
}

/// Whether NetBird is installed here: its socket or its binary is there. Unlike
/// [`NetBird::default`], this needs no Tokio runtime.
pub fn installed() -> bool {
    installed_at(&socket_path())
}

fn installed_at(socket: &std::path::Path) -> bool {
    socket.exists()
        || [
            "/usr/bin/netbird",
            "/usr/local/bin/netbird",
            "/usr/sbin/netbird",
        ]
        .iter()
        .any(|path| std::path::Path::new(path).is_file())
}

#[derive(Debug, Clone)]
pub struct NetBird {
    socket: PathBuf,
    channel: Channel,
    username: String,
    /// NetBird's per-user state, `~/.config/netbird`.
    user_dir: Option<PathBuf>,
}

impl Default for NetBird {
    fn default() -> Self {
        Self::with_socket(socket_path())
    }
}

impl NetBird {
    /// Talks to the daemon on `socket`. Nothing connects until the first call.
    pub fn with_socket(socket: PathBuf) -> Self {
        let path = socket.clone();
        // The URI is a placeholder: the connector always dials the socket.
        let channel = Endpoint::from_static("http://localhost").connect_with_connector_lazy(
            tower::service_fn(move |_: Uri| {
                let path = path.clone();
                async move {
                    Ok::<_, std::io::Error>(TokioIo::new(
                        tokio::net::UnixStream::connect(path).await?,
                    ))
                }
            }),
        );
        let username = std::env::var("USER").unwrap_or_default();
        Self {
            socket,
            channel,
            username,
            user_dir: user_dir(),
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn with_user_dir(mut self, dir: PathBuf) -> Self {
        self.user_dir = Some(dir);
        self
    }

    #[doc(hidden)]
    #[must_use]
    pub fn with_username(mut self, username: &str) -> Self {
        username.clone_into(&mut self.username);
        self
    }

    fn client(&self) -> DaemonServiceClient<Channel> {
        DaemonServiceClient::new(self.channel.clone())
    }

    fn user(&self) -> Option<String> {
        Some(self.username.clone()).filter(|user| !user.is_empty())
    }

    async fn raw_status(&self) -> Result<proto::StatusResponse, Error> {
        let request = proto::StatusRequest {
            get_full_peer_status: true,
            ..Default::default()
        };
        Ok(self
            .client()
            .status(request)
            .await
            .map_err(error)?
            .into_inner())
    }

    async fn active_profile(&self) -> Result<proto::GetActiveProfileResponse, Error> {
        Ok(self
            .client()
            .get_active_profile(proto::GetActiveProfileRequest {})
            .await
            .map_err(error)?
            .into_inner())
    }

    async fn networks(&self) -> Result<Vec<proto::Network>, Error> {
        Ok(self
            .client()
            .list_networks(proto::ListNetworksRequest {})
            .await
            .map_err(error)?
            .into_inner()
            .routes)
    }

    async fn profiles(&self) -> Result<Vec<proto::Profile>, Error> {
        let request = proto::ListProfilesRequest {
            username: self.username.clone(),
        };
        Ok(self
            .client()
            .list_profiles(request)
            .await
            .map_err(error)?
            .into_inner()
            .profiles)
    }

    async fn config(
        &self,
        profile: &proto::GetActiveProfileResponse,
    ) -> Result<proto::GetConfigResponse, Error> {
        let request = proto::GetConfigRequest {
            profile_name: profile.profile_name.clone(),
            username: self.username.clone(),
        };
        Ok(self
            .client()
            .get_config(request)
            .await
            .map_err(error)?
            .into_inner())
    }

    async fn up(&self, profile: Option<String>) -> Result<(), Error> {
        let request = proto::UpRequest {
            profile_name: profile,
            username: self.user(),
            // Return at once; the status stream shows the connection coming up.
            r#async: true,
        };
        self.client().up(request).await.map_err(error)?;
        Ok(())
    }

    async fn down(&self) -> Result<(), Error> {
        self.client()
            .down(proto::DownRequest {})
            .await
            .map_err(error)?;
        Ok(())
    }

    /// Signs in if the daemon needs it and connects. When the user has to sign in on a web
    /// page, this returns that page; waiting for the sign-in and connecting go on in the
    /// background.
    async fn connect(&self) -> Result<Outcome, Error> {
        let profile = self
            .active_profile()
            .await
            .ok()
            .map(|profile| profile.profile_name);
        let request = proto::LoginRequest {
            is_unix_desktop_client: true,
            profile_name: profile.clone(),
            username: self.user(),
            ..Default::default()
        };
        let login = self
            .client()
            .login(request)
            .await
            .map_err(error)?
            .into_inner();
        if !login.needs_sso_login {
            self.up(profile).await?;
            return Ok(Outcome::Done);
        }
        let url = [login.verification_uri_complete, login.verification_uri]
            .into_iter()
            .find(|url| !url.is_empty())
            .ok_or_else(|| {
                Error::Protocol("NetBird asked for a sign-in but gave no page".to_owned())
            })?;
        let this = self.clone();
        let user_code = login.user_code;
        tokio::spawn(async move {
            let wait = proto::WaitSsoLoginRequest {
                user_code,
                hostname: String::new(),
            };
            match this.client().wait_sso_login(wait).await {
                Ok(_) => {
                    if let Err(error) = this.up(profile).await {
                        tracing::warn!(%error, "cannot connect NetBird after signing in");
                    }
                }
                Err(status) => {
                    tracing::warn!(error = %error(status), "NetBird sign-in did not finish");
                }
            }
        });
        Ok(Outcome::OpenUrl(url))
    }

    async fn select(&self, ids: Vec<String>, selected: bool) -> Result<(), Error> {
        let request = proto::SelectNetworksRequest {
            network_i_ds: ids,
            // Without append, selecting replaces the whole selection.
            append: true,
            all: false,
        };
        if selected {
            self.client()
                .select_networks(request)
                .await
                .map_err(error)?;
        } else {
            self.client()
                .deselect_networks(request)
                .await
                .map_err(error)?;
        }
        Ok(())
    }

    async fn set_exit_node(&self, id: Option<String>) -> Result<(), Error> {
        // The daemon drops any other exit node itself.
        if let Some(id) = id {
            return self.select(vec![id], true).await;
        }
        let selected: Vec<String> = self
            .networks()
            .await?
            .into_iter()
            .filter(|network| network.selected && convert::is_default_route(&network.range))
            .map(|network| network.id)
            .collect();
        if selected.is_empty() {
            return Ok(());
        }
        self.select(selected, false).await
    }

    async fn switch_profile(&self, name: String) -> Result<(), Error> {
        let previous = convert::connection(&self.raw_status().await?.status);
        let was_on = previous.is_on();
        if previous != Connection::Disconnected {
            self.down().await?;
        }
        let request = proto::SwitchProfileRequest {
            profile_name: Some(name.clone()),
            username: self.user(),
        };
        self.client().switch_profile(request).await.map_err(error)?;
        // The CLI reads the active profile from the user's own state, so keep it in step, as
        // NetBird's own UI does.
        if let Ok(profiles) = self.profiles().await
            && let Some(profile) = profiles.iter().find(|profile| profile.name == name)
        {
            let id = if profile.id.is_empty() {
                &profile.name
            } else {
                &profile.id
            };
            self.write_user_active_profile(id);
        }
        if was_on {
            self.up(Some(name)).await?;
        }
        Ok(())
    }

    async fn set_toggle(&self, key: ToggleKey, on: bool) -> Result<(), Error> {
        let profile = self.active_profile().await?;
        let mut request = proto::SetConfigRequest {
            username: self.username.clone(),
            profile_name: profile.profile_name.clone(),
            ..Default::default()
        };
        match key {
            ToggleKey::AcceptRoutes => request.disable_client_routes = Some(!on),
            ToggleKey::AcceptDns => request.disable_dns = Some(!on),
            ToggleKey::Ssh => request.server_ssh_allowed = Some(on),
            ToggleKey::BlockIncoming => request.block_inbound = Some(on),
            ToggleKey::BlockLan => request.block_lan_access = Some(on),
            ToggleKey::LazyConnections => request.lazy_connection_enabled = Some(on),
            ToggleKey::ExitNodeAllowLan => {
                return Err(Error::Daemon(format!(
                    "NetBird has no setting for {}",
                    key.label()
                )));
            }
        }
        self.client().set_config(request).await.map_err(error)?;
        // The daemon keeps the setting for the next connection; reconnect to use it now.
        if convert::connection(&self.raw_status().await?.status).is_on() {
            self.down().await?;
            self.up(Some(profile.profile_name)).await?;
        }
        Ok(())
    }
}

impl NetBird {
    /// Writes `active_profile.txt`, which the CLI reads, when NetBird already keeps state for
    /// this user.
    fn write_user_active_profile(&self, id: &str) {
        let Some(dir) = self.user_dir.as_ref().filter(|dir| dir.is_dir()) else {
            return;
        };
        if let Err(error) = std::fs::write(dir.join("active_profile.txt"), id) {
            tracing::debug!(%error, "cannot record the active NetBird profile");
        }
    }
}

impl Backend for NetBird {
    fn kind(&self) -> VpnKind {
        VpnKind::NetBird
    }

    fn installed(&self) -> bool {
        installed_at(&self.socket)
    }

    async fn status(&self) -> Result<Status, Error> {
        let status = self.raw_status().await?;
        let connected = convert::connection(&status.status) == Connection::Connected;
        let networks = if connected {
            self.networks().await.unwrap_or_else(|error| {
                tracing::debug!(%error, "cannot list NetBird networks");
                Vec::new()
            })
        } else {
            Vec::new()
        };
        let profiles = self.profiles().await;
        let config = match self.active_profile().await {
            Ok(profile) => self.config(&profile).await.ok(),
            Err(_) => None,
        };
        Ok(convert::status(
            &status,
            &networks,
            profiles,
            config.as_ref(),
        ))
    }

    async fn run(&self, command: Command) -> Result<Outcome, Error> {
        match command {
            Command::Connect | Command::Login => return self.connect().await,
            Command::Disconnect => self.down().await?,
            Command::SetExitNode(id) => self.set_exit_node(id).await?,
            Command::SetNetwork { id, selected } => self.select(vec![id], selected).await?,
            Command::SwitchProfile(name) => self.switch_profile(name).await?,
            Command::SetToggle(key, on) => self.set_toggle(key, on).await?,
        }
        Ok(Outcome::Done)
    }

    async fn watch(&self) -> Result<BoxStream<'static, Event>, Error> {
        let request = proto::StatusRequest::default();
        let stream = self
            .client()
            .subscribe_status(request)
            .await
            .map_err(error)?
            .into_inner();
        Ok(stream
            .take_while(|item| {
                if let Err(status) = item {
                    tracing::debug!(%status, "the NetBird watch ended");
                }
                std::future::ready(item.is_ok())
            })
            .map(|_| Event::Changed)
            .boxed())
    }
}

/// Words a gRPC error for the user. By value, to fit `map_err`.
#[allow(clippy::needless_pass_by_value)]
fn error(status: tonic::Status) -> Error {
    match status.code() {
        tonic::Code::Unavailable => Error::NotRunning(
            "NetBird is not running. Start it with: sudo systemctl enable --now netbird".to_owned(),
        ),
        tonic::Code::PermissionDenied => Error::PermissionDenied {
            message: status.message().to_owned(),
            fix: None,
        },
        tonic::Code::Unimplemented => {
            Error::Daemon("This NetBird is too old for the applet. Update NetBird.".to_owned())
        }
        _ if status.message().is_empty() => {
            Error::Daemon(format!("NetBird answered {}", status.code()))
        }
        _ => Error::Daemon(status.message().to_owned()),
    }
}

/// `~/.config/netbird`, where the CLI keeps the user's active profile.
fn user_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|base| base.join("netbird"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grpc_errors_read_well() {
        assert!(matches!(
            error(tonic::Status::unavailable("x")),
            Error::NotRunning(_)
        ));
        assert_eq!(
            error(tonic::Status::permission_denied("needs root")),
            Error::PermissionDenied {
                message: "needs root".into(),
                fix: None
            }
        );
        assert!(
            matches!(error(tonic::Status::unimplemented("")), Error::Daemon(m) if m.contains("too old"))
        );
        assert_eq!(
            error(tonic::Status::internal("boom")),
            Error::Daemon("boom".into())
        );
        assert!(
            matches!(error(tonic::Status::internal("")), Error::Daemon(m) if m.starts_with("NetBird answered"))
        );
    }
}
