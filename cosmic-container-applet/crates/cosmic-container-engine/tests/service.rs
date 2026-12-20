//! Starting Podman's socket through a made-up systemd on a bus of its own.

use std::process::Stdio;
use std::sync::Arc;

use cosmic_container_engine::service::{PODMAN_SOCKET, start_podman_socket};
use futures::StreamExt as _;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Child;
use tokio::sync::Mutex;
use zbus::message::Type;
use zbus::{Connection, MessageStream, ObjectPath};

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

/// A systemd that records the units it is asked to start.
async fn systemd(bus: &Bus) -> Arc<Mutex<Vec<String>>> {
    let started = Arc::new(Mutex::new(Vec::new()));
    let connection = bus.connect().await;
    let mut calls = MessageStream::from(&connection);
    connection
        .request_name("org.freedesktop.systemd1")
        .await
        .unwrap();
    let record = started.clone();
    tokio::spawn(async move {
        while let Some(Ok(call)) = calls.next().await {
            if call.message_type() != Type::MethodCall {
                continue;
            }
            let header = call.header();
            assert_eq!(header.member().unwrap().as_str(), "StartUnit");
            let (name, mode): (String, String) = call.body().deserialize().unwrap();
            record.lock().await.push(format!("{name} {mode}"));
            let job = ObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap();
            connection.reply(&header, &job).await.unwrap();
        }
    });
    started
}

#[tokio::test]
async fn the_socket_is_started_for_this_user() {
    let bus = Bus::start().await;
    let started = systemd(&bus).await;
    start_podman_socket(Some(bus.connect().await))
        .await
        .unwrap();
    assert_eq!(*started.lock().await, [format!("{PODMAN_SOCKET} replace")]);
}

#[tokio::test]
async fn without_systemd_it_says_why() {
    let bus = Bus::start().await;
    let error = start_podman_socket(Some(bus.connect().await))
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("systemd cannot start podman.socket")
    );
}
