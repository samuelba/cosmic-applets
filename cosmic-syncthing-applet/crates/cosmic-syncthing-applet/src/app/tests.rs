use cosmic::Application as _;
use cosmic_syncthing_core::{Folder, FolderState, Rates, ServerState, Summary};

use super::*;

fn nas() -> ServerConfig {
    ServerConfig {
        id: "nas".into(),
        name: "NAS".into(),
        url: "https://nas.lan:8384".into(),
        ..ServerConfig::default()
    }
}

fn app(servers: Vec<ServerConfig>) -> App {
    let mut app = App::with_config(
        Core::default(),
        Config {
            servers,
            ..Config::default()
        },
    );
    // With a popup, nothing is told by a notification.
    app.popup = Some(Id::unique());
    app
}

fn folder(id: &str, state: FolderState, need: u64) -> Folder {
    Folder {
        id: id.into(),
        label: id.into(),
        summary: Summary {
            state,
            global_bytes: 1000,
            need_bytes: need,
            ..Summary::default()
        },
        ..Folder::default()
    }
}

fn online(folders: Vec<Folder>) -> Runtime {
    let state = ServerState {
        link: Link::Online,
        folders,
        ..ServerState::default()
    };
    Runtime::showing(state, true)
}

fn failed() -> Result<(), Error> {
    Err(Error::Service("It broke.".into()))
}

#[test]
fn only_the_last_action_on_a_folder_reports() {
    let mut app = app(vec![nas()]);
    let target = Target::Folder("nas".into(), "docs".into());
    app.busy.insert(target.clone(), 2);
    let _ = app.done(&target, 1, failed());
    assert!(app.is_busy(&target) && app.notices.is_empty());
    let _ = app.done(&target, 2, failed());
    assert!(!app.is_busy(&target));
    assert_eq!(app.notices[&target], "It broke.");
    let _ = app.update(Message::Dismiss(target));
    assert!(app.notices.is_empty());
}

#[test]
fn a_server_without_a_client_starts_nothing() {
    let mut app = app(vec![nas()]);
    let _ = app.update(Message::PauseFolder("nas".into(), "docs".into(), true));
    assert!(app.busy.is_empty());
    let _ = app.update(Message::RunService(Command::Restart));
    assert!(app.is_busy(&Target::Service));
}

#[test]
fn remote_servers_wait_for_the_keyring() {
    let mut app = app(vec![nas()]);
    assert!(matches!(
        app.runtimes["nas"].state.link,
        Link::Down(Error::Unreachable(_))
    ));
    let _ = app.update(Message::Keys(keys::Keys::default()));
    assert_eq!(app.runtimes["nas"].state.link, Link::Down(Error::NoKey));
    let found = keys::Keys(HashMap::from([("nas".into(), "hush".into())]));
    assert!(!format!("{:?}", Message::Keys(found.clone())).contains("hush"));
    let _ = app.update(Message::Keys(found));
    assert!(app.runtimes["nas"].client.is_some());
}

#[test]
fn a_server_added_by_another_panel_wants_its_key() {
    let mut app = app(vec![nas()]);
    let _ = app.update(Message::Keys(keys::Keys(HashMap::from([(
        "nas".into(),
        "k".into(),
    )]))));
    assert!(app.keys_missing().is_empty());
    let office = ServerConfig {
        id: "office".into(),
        ..nas()
    };
    let config = Config {
        servers: vec![nas(), office, ServerConfig::local()],
        ..app.config.clone()
    };
    let _ = app.update(Message::Config(config));
    assert_eq!(app.keys_missing(), ["office".to_owned()]);
    let _ = app.update(Message::SetEnabled("office".into(), false));
    assert!(app.keys_missing().is_empty());
}

#[test]
fn a_refused_key_is_looked_up_again_once() {
    let down = Link::Down(Error::Unauthorized);
    assert!(refused(&Link::Online, &down));
    assert!(refused(&Link::Connecting, &down));
    assert!(!refused(&down, &down));
    assert!(!refused(&Link::Online, &Link::Down(Error::NoKey)));
}

#[test]
fn turned_off_servers_are_not_followed() {
    let mut app = app(vec![nas()]);
    let _ = app.update(Message::SetEnabled("nas".into(), false));
    assert!(app.runtimes.is_empty());
    assert_eq!(app.panel().0, vec![Status::Unreachable]);
    let _ = app.update(Message::SetEnabled("nas".into(), true));
    assert!(app.runtimes.contains_key("nas"));
}

#[test]
fn the_panel_shows_the_worst_or_each_server() {
    let laptop = ServerConfig {
        id: "laptop".into(),
        name: "Laptop".into(),
        ..nas()
    };
    let mut app = app(vec![nas(), laptop]);
    app.set_state("nas", online(vec![folder("a", FolderState::Idle, 0)]));
    app.set_state(
        "laptop",
        online(vec![folder("b", FolderState::Syncing, 250)]),
    );
    assert_eq!(app.panel(), (vec![Status::Syncing], None));

    app.config.panel_mode = PanelMode::PerServer;
    app.config.panel_extra = PanelExtra::Percent;
    assert_eq!(
        app.panel(),
        (vec![Status::Idle, Status::Syncing], Some("75 %".to_owned()))
    );

    app.config.panel_extra = PanelExtra::Rate;
    assert_eq!(app.panel().1, None);
    let mut fast = app.runtimes["nas"].clone();
    fast.state.rates = Rates {
        down: 2048.0,
        up: 0.0,
    };
    app.set_state("nas", fast);
    assert!(app.panel().1.unwrap().starts_with('↓'));
    assert!(app.tooltip().contains("Laptop: Syncing 75 %"));
}

#[test]
fn the_panel_is_colored_unless_turned_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(vec![nas()]);
    app.config_handler = Some(
        cosmic::cosmic_config::Config::with_custom_path(
            APP_ID,
            config::VERSION,
            dir.path().to_owned(),
        )
        .unwrap(),
    );
    assert!(app.config.panel_colors);
    let _ = app.update(Message::SetPanelColors(false));
    assert!(!app.config.panel_colors);
}

#[test]
fn hidden_folders_do_not_count() {
    let mut app = app(vec![nas()]);
    app.set_state("nas", online(vec![folder("big", FolderState::Syncing, 10)]));
    assert_eq!(app.panel().0, vec![Status::Syncing]);
    let _ = app.update(Message::SetHidden("nas".into(), "big".into(), true));
    assert_eq!(app.hidden("nas"), ["big".to_owned()]);
    app.set_state("nas", online(vec![folder("big", FolderState::Syncing, 10)]));
    assert_eq!(app.panel().0, vec![Status::Idle]);
}

#[test]
fn folders_start_open_and_the_rest_closed() {
    let mut app = app(vec![nas()]);
    let folders = Fold::Folders("nas".into());
    let devices = Fold::Devices("nas".into());
    assert!(app.is_open(&folders) && !app.is_open(&devices));
    let _ = app.update(Message::Toggle(folders.clone()));
    let _ = app.update(Message::Toggle(devices.clone()));
    assert!(!app.is_open(&folders) && app.is_open(&devices));
    let _ = app.update(Message::Toggle(devices.clone()));
    assert!(!app.is_open(&devices));
}

#[test]
fn a_new_server_is_checked_and_its_certificate_trusted() {
    let mut app = app(Vec::new());
    let _ = app.update(Message::EditServer(None));
    assert_eq!(app.page, Page::Server);
    let _ = app.update(Message::FormInput(Field::Url, Typed("ftp://x".into())));
    let _ = app.update(Message::FormSubmit);
    assert!(app.form.as_ref().unwrap().error.is_some());

    let _ = app.update(Message::FormInput(
        Field::Url,
        Typed("https://nas.lan:8384".into()),
    ));
    let _ = app.update(Message::FormInput(Field::Key, Typed("secret".into())));
    let _ = app.update(Message::FormSubmit);
    assert!(app.form.as_ref().unwrap().checking);
    let _ = app.update(Message::FormInput(Field::Name, Typed("ignored".into())));
    assert_eq!(app.form.as_ref().unwrap().name, "");

    let _ = app.update(Message::FormChecked(Err(Error::Untrusted {
        fingerprint: "AB:CD".into(),
    })));
    assert_eq!(app.form.as_ref().unwrap().offered.as_deref(), Some("AB:CD"));
    let _ = app.update(Message::FormTrust);
    assert_eq!(app.form.as_ref().unwrap().pin.as_deref(), Some("AB:CD"));

    let _ = app.update(Message::FormChecked(Ok("v2.0.0".into())));
    assert_eq!(app.page, Page::Settings);
    assert!(app.form.is_none());
    let server = &app.config.servers[0];
    assert_eq!(server.name, "nas.lan");
    assert_eq!(server.cert_sha256.as_deref(), Some("AB:CD"));
    assert!(app.runtimes[&server.id].client.is_some());

    let saved = server.clone();
    let _ = app.update(Message::KeySaved(saved.clone(), Err("locked".into())));
    assert_eq!(app.config.servers, std::slice::from_ref(&saved));
    assert!(app.notices[&Target::Server(saved.id.clone())].contains("locked"));
    app.config.servers.clear();
    let _ = app.update(Message::KeySaved(saved, Ok(())));
    assert!(app.config.servers.is_empty());
}

#[test]
fn other_panels_read_a_new_server_from_the_config_once_its_key_is_kept() {
    use cosmic::cosmic_config::CosmicConfigEntry as _;

    let dir = tempfile::tempdir().unwrap();
    let open = || {
        cosmic::cosmic_config::Config::with_custom_path(
            APP_ID,
            config::VERSION,
            dir.path().to_owned(),
        )
        .unwrap()
    };
    let on_disk = || Config::get_entry(&open()).unwrap_or_else(|(_, config)| config);
    let mut app = app(Vec::new());
    app.config_handler = Some(open());
    let _ = app.update(Message::EditServer(None));
    let _ = app.update(Message::FormInput(
        Field::Url,
        Typed("http://nas.lan:8384".into()),
    ));
    let _ = app.update(Message::FormInput(Field::Key, Typed("secret".into())));
    let _ = app.update(Message::FormSubmit);
    let _ = app.update(Message::FormChecked(Ok("v2.0.0".into())));
    let server = app.config.servers[0].clone();
    assert!(on_disk().servers.is_empty());

    let _ = app.update(Message::KeySaved(server.clone(), Ok(())));
    assert_eq!(on_disk().servers, [server]);
    assert!(
        !std::fs::read_to_string(open().user_path().unwrap().join("servers"))
            .unwrap()
            .contains("secret")
    );
}

#[test]
fn an_unreachable_server_can_be_saved_anyway() {
    let mut app = app(Vec::new());
    let _ = app.update(Message::EditServer(None));
    let _ = app.update(Message::FormInput(
        Field::Url,
        Typed("http://nas.lan:8384".into()),
    ));
    let _ = app.update(Message::FormInput(Field::Key, Typed("secret".into())));
    let _ = app.update(Message::FormSubmit);
    let _ = app.update(Message::FormChecked(Err(Error::Unauthorized)));
    assert!(!app.form.as_ref().unwrap().can_save_anyway);
    let _ = app.update(Message::FormSubmit);
    let _ = app.update(Message::FormChecked(Err(Error::Unreachable("down".into()))));
    assert!(app.form.as_ref().unwrap().can_save_anyway);
    let _ = app.update(Message::FormSaveAnyway);
    assert_eq!(app.config.servers.len(), 1);
}

#[test]
fn a_server_can_be_removed() {
    let mut app = app(vec![nas()]);
    let _ = app.update(Message::EditServer(Some("nas".into())));
    assert_eq!(app.form.as_ref().unwrap().url, "https://nas.lan:8384");
    let _ = app.update(Message::FormRemove);
    assert!(app.config.servers.is_empty() && app.runtimes.is_empty());
    assert_eq!(app.page, Page::Settings);
}

#[test]
fn closing_the_popup_forgets_what_it_showed() {
    let mut app = app(vec![nas()]);
    let id = app.popup.unwrap();
    app.looking.store(true, Ordering::Relaxed);
    app.notices.insert(Target::Service, "x".into());
    let _ = app.update(Message::Page(Page::Settings));
    let _ = app.update(Message::PopupClosed(id));
    assert_eq!(app.page, Page::Main);
    assert!(app.notices.is_empty() && !app.looking.load(Ordering::Relaxed));
}

#[test]
fn every_page_can_be_drawn() {
    let mut app = app(vec![ServerConfig::local(), nas()]);
    let docs = Folder {
        path: "/home/me/docs".into(),
        errors: vec![cosmic_syncthing_core::FileError {
            path: "a.txt".into(),
            error: "denied".into(),
        }],
        ..folder("docs", FolderState::Syncing, 100)
    };
    app.set_state("nas", online(vec![docs]));
    app.toggled.insert(Fold::Server("nas".into()));
    app.toggled.insert(Fold::Devices("nas".into()));
    app.toggled.insert(Fold::Recent("nas".into()));
    app.toggled
        .insert(Fold::Errors("nas".into(), "docs".into()));
    for page in [
        Page::Main,
        Page::Settings,
        Page::Folders("nas".into()),
        Page::Folders("local".into()),
    ] {
        app.page = page;
        let _ = view::popup(&app);
    }
    let _ = app.update(Message::EditServer(Some("nas".into())));
    let _ = view::popup(&app);
}
