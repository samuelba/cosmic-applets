use cosmic::Application as _;
use cosmic_network_core::{Addresses, Interface, InterfaceKind, Security, Status, Wanted};
use cosmic_network_manager::Prompt;

use super::*;

fn app() -> App {
    let (mut app, _) = App::init(Core::default(), ());
    // With a popup, nothing is told by a notification.
    app.popup = Some(Id::unique());
    app
}

fn device() -> Target {
    Target::Device("/d".into())
}

fn start(app: &mut App, run: u64) {
    let work = Work::Connect("uuid".to_owned());
    app.busy.insert(device(), Busy { run, work });
}

fn failed() -> Result<(), Error> {
    Err(Error::Failed("It broke.".into()))
}

fn cafe() -> Network {
    Network {
        ssid: Ssid::from("Cafe"),
        security: Security::Psk,
        access_point: "/ap".into(),
        strength: 50,
        active: false,
        saved: Vec::new(),
    }
}

#[test]
fn only_the_last_action_on_an_interface_reports() {
    let mut app = app();
    start(&mut app, 2);
    app.done(device(), 1, failed());
    assert!(app.busy.contains_key(&device()) && app.notices.is_empty());
    app.done(device(), 2, failed());
    assert!(app.busy.is_empty());
    assert_eq!(app.notices[&device()], "It broke.");
    let _ = app.update(Message::Dismiss(device()));
    assert!(app.notices.is_empty());
}

#[test]
fn a_replaced_connection_is_no_failure() {
    let mut app = app();
    start(&mut app, 1);
    app.done(device(), 1, Err(Error::Replaced));
    assert!(app.busy.is_empty() && app.notices.is_empty());
}

#[test]
fn a_failed_login_keeps_what_was_typed() {
    let mut app = app();
    let _ = app.update(Message::Join("/d".into(), Box::new(cafe())));
    let typed = Typed("long enough".into());
    let _ = app.update(Message::JoinInput(JoinField::Password, typed.clone()));
    app.join.as_mut().unwrap().working = true;
    start(&mut app, 1);
    app.done(device(), 1, failed());
    let form = app.join.as_ref().unwrap();
    assert!(!form.working && form.password == typed);
    assert_eq!(form.error.as_deref(), Some("It broke."));
    assert!(app.notices.is_empty());

    app.join.as_mut().unwrap().working = true;
    start(&mut app, 2);
    app.done(device(), 2, Ok(()));
    assert!(app.join.is_none());
}

#[test]
fn a_second_click_on_a_network_folds_its_login_away() {
    let mut app = app();
    let join = || Message::Join("/d".into(), Box::new(cafe()));
    let _ = app.update(join());
    assert!(app.join.is_some());
    let _ = app.update(join());
    assert!(app.join.is_none());
}

#[test]
fn losing_networkmanager_clears_what_it_asked() {
    let mut app = app();
    start(&mut app, 1);
    let _ = app.update(Message::Network(Event::Lost));
    assert!(app.busy.is_empty());
    assert!(!app.overview.as_ref().unwrap().running);
}

#[test]
fn a_question_takes_the_place_of_the_login_it_is_about() {
    let mut app = app();
    let _ = app.update(Message::Join("/d".into(), Box::new(cafe())));
    app.join.as_mut().unwrap().working = true;
    let ask = |id, name: &str| {
        Message::Network(Event::Agent(AgentEvent::Ask(Prompt {
            id,
            profile: "/p".into(),
            uuid: "u".into(),
            name: name.into(),
            wanted: Wanted::default(),
            user: None,
            rejected: true,
        })))
    };
    let _ = app.update(ask(1, "Work"));
    assert!(app.join.is_some());
    let _ = app.update(ask(2, "Cafe"));
    assert!(app.join.is_none());
    let _ = app.update(Message::Network(Event::Agent(AgentEvent::Withdraw(1))));
    assert_eq!(app.prompts.len(), 1);
    assert_eq!(app.prompts[0].prompt.id, 2);
}

#[test]
fn a_login_goes_to_the_access_point_that_is_there_now() {
    let mut app = app();
    let _ = app.update(Message::Join("/d".into(), Box::new(cafe())));
    let typed = Typed("long enough".into());
    let _ = app.update(Message::JoinInput(JoinField::Password, typed));
    let scanned = |access_point: &str| {
        let mut interface = Interface {
            device: "/d".into(),
            name: "wlan0".into(),
            kind: InterfaceKind::Wifi,
            physical: true,
            status: Status::Disconnected,
            connection: None,
            profiles: Vec::new(),
            networks: vec![cafe()],
            speed_mbps: 0,
            strength: None,
            hw_address: String::new(),
            addresses: Addresses::default(),
            primary: false,
        };
        interface.networks[0].access_point = access_point.into();
        Message::Network(Event::Overview(Box::new(Overview {
            running: true,
            interfaces: vec![interface],
            ..Overview::default()
        })))
    };
    let _ = app.update(scanned("/ap/new"));
    let ready = app.join.as_ref().unwrap().ready().unwrap();
    assert_eq!(ready.access_point, "/ap/new");
}
