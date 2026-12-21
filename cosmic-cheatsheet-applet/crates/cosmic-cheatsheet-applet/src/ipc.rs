//! How `cosmic-cheatsheet-applet --open` reaches the applet in the panel: on the session bus. Each
//! panel instance asks for the name and the bus queues the others, so one sheet opens, and the next
//! takes over when that panel goes away.

use cosmic::iced::Subscription;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::{SinkExt, StreamExt};
use zbus::Connection;
use zbus::fdo::RequestNameFlags;
use zbus::interface;

use crate::app::APP_ID;

/// The applet's name on the bus, and its interface's.
pub const BUS_NAME: &str = APP_ID;
const PATH: &str = "/dev/samuelba/CosmicCheatsheetApplet";

struct Sheet {
    toggles: UnboundedSender<()>,
}

#[interface(name = "dev.samuelba.CosmicCheatsheetApplet")]
impl Sheet {
    /// Opens the sheet, or closes it when it is open.
    fn toggle(&self) {
        let _ = self.toggles.unbounded_send(());
    }
}

/// Answers `Toggle` on `bus` and asks for the name, waiting in the queue when another panel has
/// it. Each call goes to `toggles`.
async fn serve(bus: &Connection, toggles: UnboundedSender<()>) -> zbus::Result<()> {
    bus.object_server().at(PATH, Sheet { toggles }).await?;
    bus.request_name_with_flags(BUS_NAME, RequestNameFlags::empty())
        .await?;
    Ok(())
}

/// Asks the applet on `bus` to open its sheet, or close it.
async fn toggle(bus: &Connection) -> zbus::Result<()> {
    bus.call_method(Some(BUS_NAME), PATH, Some(BUS_NAME), "Toggle", &())
        .await
        .map(|_| ())
}

/// A message each time `--open` asks for the sheet. Without a session bus there are none.
pub fn subscription() -> Subscription<()> {
    Subscription::run_with((), |()| {
        cosmic::iced::stream::channel(4, async |mut out| {
            let (send, mut toggles) = unbounded();
            let bus = match Connection::session().await {
                Ok(bus) => bus,
                Err(error) => {
                    tracing::warn!(%error, "no session bus, so --open cannot reach the sheet");
                    return std::future::pending().await;
                }
            };
            if let Err(error) = serve(&bus, send).await {
                tracing::warn!(%error, "cannot take the name for --open");
                return std::future::pending().await;
            }
            while toggles.next().await.is_some() {
                if out.send(()).await.is_err() {
                    break;
                }
            }
            drop(bus);
        })
    })
}

/// Whether `error` says that nothing has the applet's name: the applet is not in a panel.
fn nobody_there(error: &zbus::Error) -> bool {
    const NAMES: [&str; 2] = [
        "org.freedesktop.DBus.Error.ServiceUnknown",
        "org.freedesktop.DBus.Error.NameHasNoOwner",
    ];
    match error {
        zbus::Error::FDO(error) => matches!(
            **error,
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
        ),
        zbus::Error::MethodError(name, ..) => NAMES.contains(&name.as_str()),
        _ => false,
    }
}

/// What `--open` says when the applet does not answer.
fn problem(error: &zbus::Error) -> String {
    if nobody_there(error) {
        "The Cheat sheet applet is not in the panel. Add it in COSMIC Settings: Desktop, Panel, \
         Applets."
            .to_owned()
    } else {
        format!("Cannot reach the Cheat sheet applet: {error}")
    }
}

/// `cosmic-cheatsheet-applet --open`: opens the sheet of the applet in the panel, or closes it. Says
/// so in a notification when it cannot, as a shortcut has nowhere else to say it.
pub fn open() -> bool {
    let done = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())
        .and_then(|runtime| {
            runtime.block_on(async {
                let bus = Connection::session()
                    .await
                    .map_err(|error| problem(&error))?;
                toggle(&bus).await.map_err(|error| problem(&error))
            })
        });
    match done {
        Ok(()) => true,
        Err(problem) => {
            eprintln!("cosmic-cheatsheet-applet: {problem}");
            // Shown before the process ends, unlike the applet's own notifications.
            let _ = notify_rust::Notification::new()
                .appname("Cheat sheet")
                .icon(APP_ID)
                .summary("The cheat sheet cannot open")
                .body(&problem)
                .show();
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::process::{Child, Command};

    use super::*;

    /// A session bus of the test's own.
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
  <type>session</type>
  <listen>unix:dir={}</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>"#,
                    dir.path().display()
                ),
            )
            .unwrap();
            let mut daemon = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--print-address=1"])
                .stdout(std::process::Stdio::piped())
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

    async fn next(toggles: &mut futures::channel::mpsc::UnboundedReceiver<()>) -> bool {
        tokio::time::timeout(Duration::from_secs(5), toggles.next())
            .await
            .is_ok_and(|toggled| toggled.is_some())
    }

    #[tokio::test]
    async fn one_panel_answers_and_the_next_takes_over() {
        let bus = Bus::start().await;
        let client = bus.connect().await;
        let message = problem(&toggle(&client).await.unwrap_err());
        assert!(message.contains("not in the panel"), "{message}");

        let first = bus.connect().await;
        let (send, mut first_toggles) = unbounded();
        serve(&first, send).await.unwrap();
        let second = bus.connect().await;
        let (send, mut second_toggles) = unbounded();
        serve(&second, send).await.unwrap();

        toggle(&client).await.unwrap();
        assert!(next(&mut first_toggles).await);
        assert!(second_toggles.try_recv().is_err());

        drop(first);
        drop(first_toggles);
        // The bus hands the name on once it sees the first one go.
        let mut handed = false;
        for _ in 0..50 {
            if toggle(&client).await.is_ok() {
                handed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(handed);
        assert!(next(&mut second_toggles).await);
    }

    #[test]
    fn other_problems_say_what_they_are() {
        let message = problem(&zbus::Error::Failure("broken".into()));
        assert!(message.starts_with("Cannot reach"), "{message}");
    }
}
