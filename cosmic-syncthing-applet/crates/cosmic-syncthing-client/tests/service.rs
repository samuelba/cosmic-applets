//! Starting and stopping Syncthing through a made-up systemd on a bus of its own.

use std::process::Stdio;
use std::sync::Arc;

use cosmic_syncthing_client::service::{Command, Service, UnitState};
use futures::StreamExt as _;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Child;
use tokio::sync::Mutex;
use zbus::message::{Message, Type};
use zbus::{Connection, MessageStream, ObjectPath, Variant};

const UNIT_PATH: &str = "/org/freedesktop/systemd1/unit/syncthing_2eservice";

struct Bus {
    _daemon: Child,
    _dir: tempfile::TempDir,
    address: String,
}

impl Bus {
    async fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("bus.conf");
        std::fs::write(
            &config,
            format!(
                r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <listen>unix:dir={}</listen>
  <policy context="default">
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>"#,
                dir.path().display()
            ),
        )
        .unwrap();
        let mut daemon = tokio::process::Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("the tests need dbus-daemon");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .await
            .unwrap();
        Self {
            _daemon: daemon,
            _dir: dir,
            address: address.trim().to_owned(),
        }
    }

    async fn connect(&self) -> Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }
}

#[derive(Default)]
struct Unit {
    load: &'static str,
    active: &'static str,
    calls: Vec<String>,
}

async fn systemd(bus: &Bus, load: &'static str, active: &'static str) -> Arc<Mutex<Unit>> {
    let unit = Arc::new(Mutex::new(Unit {
        load,
        active,
        calls: Vec::new(),
    }));
    let connection = bus.connect().await;
    let mut calls = MessageStream::from(&connection);
    connection
        .request_name("org.freedesktop.systemd1")
        .await
        .unwrap();
    let state = unit.clone();
    tokio::spawn(async move {
        while let Some(Ok(call)) = calls.next().await {
            if call.message_type() == Type::MethodCall {
                answer(&connection, &call, &state).await;
            }
        }
    });
    unit
}

async fn answer(bus: &Connection, call: &Message, unit: &Mutex<Unit>) {
    let header = call.header();
    let member = header.member().unwrap().to_string();
    let mut unit = unit.lock().await;
    let job = ObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap();
    match member.as_str() {
        "LoadUnit" => {
            let (name,): (String,) = call.body().deserialize().unwrap();
            assert_eq!(name, "syncthing.service");
            let path = ObjectPath::try_from(UNIT_PATH).unwrap();
            bus.reply(&header, &path).await.unwrap();
        }
        "Get" => {
            let (_, property): (String, String) = call.body().deserialize().unwrap();
            let value = if property == "LoadState" {
                unit.load
            } else {
                unit.active
            };
            bus.reply(&header, &Variant::from(value)).await.unwrap();
        }
        "StartUnit" | "StopUnit" | "RestartUnit" => {
            let (name, mode): (String, String) = call.body().deserialize().unwrap();
            unit.calls.push(format!("{member} {name} {mode}"));
            unit.active = if member == "StopUnit" {
                "inactive"
            } else {
                "active"
            };
            bus.reply(&header, &job).await.unwrap();
        }
        other => panic!("systemd has no {other}"),
    }
}

#[tokio::test]
async fn a_stopped_unit_starts_and_stops() {
    let bus = Bus::start().await;
    let unit = systemd(&bus, "loaded", "inactive").await;
    let service = Service::new(Some(bus.connect().await));
    assert_eq!(service.state().await, UnitState::Inactive);
    service.run(Command::Start).await.unwrap();
    assert_eq!(service.state().await, UnitState::Active);
    service.run(Command::Restart).await.unwrap();
    service.run(Command::Stop).await.unwrap();
    assert_eq!(service.state().await, UnitState::Inactive);
    assert_eq!(
        unit.lock().await.calls,
        [
            "StartUnit syncthing.service replace",
            "RestartUnit syncthing.service replace",
            "StopUnit syncthing.service replace",
        ]
    );
}

#[tokio::test]
async fn a_unit_that_is_not_there_is_missing() {
    let bus = Bus::start().await;
    systemd(&bus, "not-found", "inactive").await;
    let service = Service::new(Some(bus.connect().await));
    assert_eq!(service.state().await, UnitState::Missing);
}

#[tokio::test]
async fn without_systemd_nothing_can_be_done() {
    let bus = Bus::start().await;
    let service = Service::new(Some(bus.connect().await));
    assert_eq!(service.state().await, UnitState::Missing);
    assert!(service.run(Command::Start).await.is_err());
    let none = Service::new(None);
    assert_eq!(none.state().await, UnitState::Missing);
    assert!(none.run(Command::Stop).await.is_err());
}
