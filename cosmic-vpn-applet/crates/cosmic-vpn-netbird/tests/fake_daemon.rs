//! The backend against a stand-in NetBird daemon on a temporary Unix socket.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use cosmic_vpn_core::{Backend as _, Command, Connection, Error, Event, Outcome, ToggleKey};
use cosmic_vpn_netbird::NetBird;
use cosmic_vpn_netbird::proto;
use cosmic_vpn_netbird::test_server::daemon_service_server::{DaemonService, DaemonServiceServer};
use futures::StreamExt as _;
use tonic::{Request, Response, Status};

#[derive(Debug)]
struct State {
    status: String,
    needs_sso: bool,
    networks: Vec<proto::Network>,
    profiles: Vec<proto::Profile>,
    config: proto::GetConfigResponse,
    calls: Vec<String>,
    set_configs: Vec<proto::SetConfigRequest>,
    selections: Vec<(bool, Vec<String>, bool)>,
    refuse_ssh: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            status: "Connected".into(),
            needs_sso: false,
            networks: vec![
                proto::Network {
                    id: "exit-de".into(),
                    range: "0.0.0.0/0".into(),
                    selected: true,
                    ..Default::default()
                },
                proto::Network {
                    id: "office".into(),
                    range: "10.0.0.0/24".into(),
                    selected: false,
                    ..Default::default()
                },
            ],
            profiles: vec![
                proto::Profile {
                    name: "default".into(),
                    is_active: true,
                    id: "default".into(),
                    ..Default::default()
                },
                proto::Profile {
                    name: "work".into(),
                    is_active: false,
                    id: "work-id".into(),
                    ..Default::default()
                },
            ],
            config: proto::GetConfigResponse {
                disable_dns: true,
                ..Default::default()
            },
            calls: Vec::new(),
            set_configs: Vec::new(),
            selections: Vec::new(),
            refuse_ssh: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Fake(Arc<Mutex<State>>);

impl Fake {
    fn call(&self, name: &str) {
        self.0.lock().unwrap().calls.push(name.to_owned());
    }

    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().calls.clone()
    }

    fn status_response(&self) -> proto::StatusResponse {
        proto::StatusResponse {
            status: self.0.lock().unwrap().status.clone(),
            daemon_version: "0.85.1".into(),
            full_status: Some(proto::FullStatus {
                local_peer_state: Some(proto::LocalPeerState {
                    ip: "100.92.0.1/16".into(),
                    fqdn: "laptop.netbird.cloud".into(),
                    ..Default::default()
                }),
                peers: vec![proto::PeerState {
                    ip: "100.92.0.2".into(),
                    pub_key: "a".into(),
                    conn_status: "Connected".into(),
                    fqdn: "server.netbird.cloud".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }
    }
}

type Answer<T> = Result<Response<T>, Status>;

#[tonic::async_trait]
impl DaemonService for Fake {
    async fn login(&self, request: Request<proto::LoginRequest>) -> Answer<proto::LoginResponse> {
        let request = request.into_inner();
        assert!(request.is_unix_desktop_client);
        assert_eq!(request.username.as_deref(), Some("tester"));
        self.call(&format!(
            "login {}",
            request.profile_name.unwrap_or_default()
        ));
        let needs_sso = self.0.lock().unwrap().needs_sso;
        Ok(Response::new(proto::LoginResponse {
            needs_sso_login: needs_sso,
            user_code: "CODE".into(),
            verification_uri: "https://login.example/".into(),
            verification_uri_complete: if needs_sso {
                "https://login.example/?code=CODE".into()
            } else {
                String::new()
            },
        }))
    }

    async fn wait_sso_login(
        &self,
        request: Request<proto::WaitSsoLoginRequest>,
    ) -> Answer<proto::WaitSsoLoginResponse> {
        self.call(&format!("wait {}", request.into_inner().user_code));
        Ok(Response::new(proto::WaitSsoLoginResponse {
            email: "me@example.com".into(),
        }))
    }

    async fn up(&self, request: Request<proto::UpRequest>) -> Answer<proto::UpResponse> {
        let request = request.into_inner();
        assert!(request.r#async);
        self.call(&format!("up {}", request.profile_name.unwrap_or_default()));
        self.0.lock().unwrap().status = "Connected".into();
        Ok(Response::new(proto::UpResponse {}))
    }

    async fn status(
        &self,
        request: Request<proto::StatusRequest>,
    ) -> Answer<proto::StatusResponse> {
        assert!(request.into_inner().get_full_peer_status);
        Ok(Response::new(self.status_response()))
    }

    type SubscribeStatusStream =
        futures::stream::BoxStream<'static, Result<proto::StatusResponse, Status>>;

    async fn subscribe_status(
        &self,
        _: Request<proto::StatusRequest>,
    ) -> Answer<Self::SubscribeStatusStream> {
        let first = self.status_response();
        let stream =
            futures::stream::iter([Ok(first.clone()), Ok(first), Err(Status::internal("bye"))]);
        Ok(Response::new(stream.boxed()))
    }

    async fn down(&self, _: Request<proto::DownRequest>) -> Answer<proto::DownResponse> {
        self.call("down");
        self.0.lock().unwrap().status = "Idle".into();
        Ok(Response::new(proto::DownResponse {}))
    }

    async fn get_config(
        &self,
        request: Request<proto::GetConfigRequest>,
    ) -> Answer<proto::GetConfigResponse> {
        let request = request.into_inner();
        assert_eq!(
            (request.profile_name.as_str(), request.username.as_str()),
            ("default", "tester")
        );
        Ok(Response::new(self.0.lock().unwrap().config.clone()))
    }

    async fn set_config(
        &self,
        request: Request<proto::SetConfigRequest>,
    ) -> Answer<proto::SetConfigResponse> {
        let request = request.into_inner();
        let mut state = self.0.lock().unwrap();
        if state.refuse_ssh && request.server_ssh_allowed.is_some() {
            return Err(Status::permission_denied(
                "enabling the SSH server requires root",
            ));
        }
        state.calls.push("set_config".into());
        state.set_configs.push(request);
        Ok(Response::new(proto::SetConfigResponse {}))
    }

    async fn list_networks(
        &self,
        _: Request<proto::ListNetworksRequest>,
    ) -> Answer<proto::ListNetworksResponse> {
        Ok(Response::new(proto::ListNetworksResponse {
            routes: self.0.lock().unwrap().networks.clone(),
        }))
    }

    async fn select_networks(
        &self,
        request: Request<proto::SelectNetworksRequest>,
    ) -> Answer<proto::SelectNetworksResponse> {
        let request = request.into_inner();
        self.0
            .lock()
            .unwrap()
            .selections
            .push((true, request.network_i_ds, request.append));
        Ok(Response::new(proto::SelectNetworksResponse {}))
    }

    async fn deselect_networks(
        &self,
        request: Request<proto::SelectNetworksRequest>,
    ) -> Answer<proto::SelectNetworksResponse> {
        let request = request.into_inner();
        self.0
            .lock()
            .unwrap()
            .selections
            .push((false, request.network_i_ds, request.append));
        Ok(Response::new(proto::SelectNetworksResponse {}))
    }

    async fn list_profiles(
        &self,
        request: Request<proto::ListProfilesRequest>,
    ) -> Answer<proto::ListProfilesResponse> {
        assert_eq!(request.into_inner().username, "tester");
        Ok(Response::new(proto::ListProfilesResponse {
            profiles: self.0.lock().unwrap().profiles.clone(),
        }))
    }

    async fn switch_profile(
        &self,
        request: Request<proto::SwitchProfileRequest>,
    ) -> Answer<proto::SwitchProfileResponse> {
        let name = request.into_inner().profile_name.unwrap_or_default();
        let mut state = self.0.lock().unwrap();
        state.calls.push(format!("switch {name}"));
        for profile in &mut state.profiles {
            profile.is_active = profile.name == name;
        }
        Ok(Response::new(proto::SwitchProfileResponse::default()))
    }

    async fn get_active_profile(
        &self,
        _: Request<proto::GetActiveProfileRequest>,
    ) -> Answer<proto::GetActiveProfileResponse> {
        Ok(Response::new(proto::GetActiveProfileResponse {
            profile_name: "default".into(),
            username: "tester".into(),
            id: "default".into(),
        }))
    }
}

struct Daemon {
    dir: tempfile::TempDir,
    fake: Fake,
    netbird: NetBird,
}

fn start(state: State) -> Daemon {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("netbird.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    let fake = Fake(Arc::new(Mutex::new(state)));
    let service = DaemonServiceServer::new(fake.clone());
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(service)
            .serve_with_incoming(tokio_stream::wrappers::UnixListenerStream::new(listener))
            .await
            .unwrap();
    });
    let user_dir = dir.path().join("netbird");
    std::fs::create_dir(&user_dir).unwrap();
    let netbird = NetBird::with_socket(socket)
        .with_username("tester")
        .with_user_dir(user_dir);
    Daemon { dir, fake, netbird }
}

#[tokio::test]
async fn status_gathers_everything() {
    let daemon = start(State::default());
    let status = daemon.netbird.status().await.unwrap();
    assert_eq!(status.connection, Connection::Connected);
    assert_eq!(status.device.as_ref().unwrap().ips, ["100.92.0.1"]);
    assert_eq!(status.peers.len(), 1);
    assert_eq!(status.exit_nodes.len(), 1);
    assert_eq!(status.networks.len(), 1);
    assert_eq!(status.profiles.len(), 2);
    assert_eq!(status.toggle(ToggleKey::AcceptDns), Some(false));
}

#[tokio::test]
async fn disconnected_status_skips_the_networks() {
    let daemon = start(State {
        status: "Idle".into(),
        ..State::default()
    });
    let status = daemon.netbird.status().await.unwrap();
    assert_eq!(status.connection, Connection::Disconnected);
    assert!(status.exit_nodes.is_empty() && status.networks.is_empty());
}

#[tokio::test]
async fn connect_logs_in_then_brings_it_up() {
    let daemon = start(State {
        status: "Idle".into(),
        ..State::default()
    });
    assert_eq!(
        daemon.netbird.run(Command::Connect).await.unwrap(),
        Outcome::Done
    );
    assert_eq!(daemon.fake.calls(), ["login default", "up default"]);
    daemon.netbird.run(Command::Disconnect).await.unwrap();
    assert_eq!(daemon.fake.calls().last().unwrap(), "down");
}

#[tokio::test]
async fn sso_opens_the_page_and_connects_after() {
    let daemon = start(State {
        status: "NeedsLogin".into(),
        needs_sso: true,
        ..State::default()
    });
    let outcome = daemon.netbird.run(Command::Login).await.unwrap();
    assert_eq!(
        outcome,
        Outcome::OpenUrl("https://login.example/?code=CODE".into())
    );
    for _ in 0..100 {
        if daemon.fake.calls().len() >= 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        daemon.fake.calls(),
        ["login default", "wait CODE", "up default"]
    );
}

#[tokio::test]
async fn exit_nodes_and_networks_append_to_the_selection() {
    let daemon = start(State::default());
    let netbird = &daemon.netbird;
    netbird
        .run(Command::SetExitNode(Some("exit-ch".into())))
        .await
        .unwrap();
    netbird.run(Command::SetExitNode(None)).await.unwrap();
    netbird
        .run(Command::SetNetwork {
            id: "office".into(),
            selected: true,
        })
        .await
        .unwrap();
    netbird
        .run(Command::SetNetwork {
            id: "office".into(),
            selected: false,
        })
        .await
        .unwrap();
    let selections = daemon.fake.0.lock().unwrap().selections.clone();
    assert_eq!(
        selections,
        [
            (true, vec!["exit-ch".to_owned()], true),
            (false, vec!["exit-de".to_owned()], true),
            (true, vec!["office".to_owned()], true),
            (false, vec!["office".to_owned()], true),
        ]
    );
}

#[tokio::test]
async fn clearing_no_exit_node_does_nothing() {
    let mut state = State::default();
    state.networks[0].selected = false;
    let daemon = start(state);
    daemon
        .netbird
        .run(Command::SetExitNode(None))
        .await
        .unwrap();
    assert!(daemon.fake.0.lock().unwrap().selections.is_empty());
}

#[tokio::test]
async fn switching_profiles_reconnects() {
    let daemon = start(State::default());
    daemon
        .netbird
        .run(Command::SwitchProfile("work".into()))
        .await
        .unwrap();
    assert_eq!(daemon.fake.calls(), ["down", "switch work", "up work"]);
    let recorded = daemon.dir.path().join("netbird/active_profile.txt");
    assert_eq!(std::fs::read_to_string(recorded).unwrap(), "work-id");

    let daemon = start(State {
        status: "Idle".into(),
        ..State::default()
    });
    daemon
        .netbird
        .run(Command::SwitchProfile("work".into()))
        .await
        .unwrap();
    assert_eq!(daemon.fake.calls(), ["switch work"]);
}

#[tokio::test]
async fn toggles_set_the_config_and_reconnect() {
    let daemon = start(State::default());
    daemon
        .netbird
        .run(Command::SetToggle(ToggleKey::AcceptDns, true))
        .await
        .unwrap();
    daemon
        .netbird
        .run(Command::SetToggle(ToggleKey::BlockLan, true))
        .await
        .unwrap();
    assert_eq!(
        daemon.fake.calls(),
        [
            "set_config",
            "down",
            "up default",
            "set_config",
            "down",
            "up default"
        ]
    );
    let configs = daemon.fake.0.lock().unwrap().set_configs.clone();
    assert_eq!(configs[0].disable_dns, Some(false));
    assert_eq!(configs[0].profile_name, "default");
    assert_eq!(configs[0].username, "tester");
    assert_eq!(configs[1].block_lan_access, Some(true));
    assert_eq!(configs[1].disable_dns, None);

    assert!(
        daemon
            .netbird
            .run(Command::SetToggle(ToggleKey::ExitNodeAllowLan, true))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn toggles_while_disconnected_only_set_the_config() {
    let daemon = start(State {
        status: "Idle".into(),
        ..State::default()
    });
    daemon
        .netbird
        .run(Command::SetToggle(ToggleKey::LazyConnections, true))
        .await
        .unwrap();
    assert_eq!(daemon.fake.calls(), ["set_config"]);
}

#[tokio::test]
async fn refusals_carry_the_daemons_words() {
    let daemon = start(State {
        refuse_ssh: true,
        ..State::default()
    });
    let error = daemon
        .netbird
        .run(Command::SetToggle(ToggleKey::Ssh, true))
        .await
        .unwrap_err();
    assert_eq!(
        error,
        Error::PermissionDenied {
            message: "enabling the SSH server requires root".into(),
            fix: None
        }
    );
}

#[tokio::test]
async fn watch_follows_the_status_stream() {
    let daemon = start(State::default());
    let events: Vec<Event> = daemon.netbird.watch().await.unwrap().collect().await;
    assert_eq!(events, [Event::Changed, Event::Changed]);
}

#[tokio::test]
async fn a_missing_daemon_is_not_running() {
    let dir = tempfile::tempdir().unwrap();
    let netbird = NetBird::with_socket(dir.path().join("none.sock"));
    assert!(matches!(netbird.status().await, Err(Error::NotRunning(_))));
    assert!(matches!(netbird.watch().await, Err(Error::NotRunning(_))));
    assert!(!netbird.installed() || std::path::Path::new("/usr/bin/netbird").exists());
}
