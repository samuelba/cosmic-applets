//! The keyring client against a made-up keyring on a bus of its own.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;

use cosmic_applet_secrets::{Error, Keyring};
use futures::StreamExt as _;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use zbus::message::{Message, Type};
use zbus::{Connection, MessageStream, ObjectPath, OwnedObjectPath, OwnedVariant, Variant};

const SCHEMA: (&str, &str) = ("xdg:schema", "dev.example.Test");

type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);
type Attributes = HashMap<String, String>;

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
        let mut daemon = Command::new("dbus-daemon")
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
struct Store {
    /// Removed items stay as `None`, so paths keep their index.
    items: Vec<Option<(Attributes, String)>>,
    locked: bool,
    /// Whether the user dismisses the unlock prompt.
    dismiss: bool,
    prompts: usize,
}

impl Store {
    fn search(&self, wanted: &Attributes) -> (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) {
        let found: Vec<OwnedObjectPath> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let (attributes, _) = entry.as_ref()?;
                wanted
                    .iter()
                    .all(|(key, value)| attributes.get(key) == Some(value))
                    .then(|| item(index))
            })
            .collect();
        if self.locked {
            (Vec::new(), found)
        } else {
            (found, Vec::new())
        }
    }

    fn secrets_of(
        &self,
        paths: &[OwnedObjectPath],
        session: &OwnedObjectPath,
    ) -> HashMap<OwnedObjectPath, Secret> {
        self.items
            .iter()
            .enumerate()
            .filter(|(index, _)| paths.contains(&item(*index)))
            .filter_map(|(index, entry)| {
                let (_, secret) = entry.as_ref()?;
                let value = (
                    session.clone(),
                    Vec::new(),
                    secret.as_bytes().to_vec(),
                    "text/plain".to_owned(),
                );
                Some((item(index), value))
            })
            .collect()
    }
}

#[derive(Clone)]
struct Fake {
    bus: Connection,
    store: Arc<Mutex<Store>>,
}

fn item(index: usize) -> OwnedObjectPath {
    OwnedObjectPath::try_from(format!("/org/freedesktop/secrets/item/{index}")).unwrap()
}

impl Fake {
    async fn start(bus: &Bus) -> Self {
        let fake = Self {
            bus: bus.connect().await,
            store: Arc::default(),
        };
        let mut calls = MessageStream::from(&fake.bus);
        fake.bus
            .request_name("org.freedesktop.secrets")
            .await
            .unwrap();
        let serving = fake.clone();
        tokio::spawn(async move {
            while let Some(Ok(call)) = calls.next().await {
                if call.message_type() == Type::MethodCall {
                    serving.answer(&call).await;
                }
            }
        });
        fake
    }

    async fn answer(&self, call: &Message) {
        let header = call.header();
        let nothing = ObjectPath::try_from("/").unwrap();
        let prompt = ObjectPath::try_from("/org/freedesktop/secrets/prompt/1").unwrap();
        let mut store = self.store.lock().await;
        match header.member().unwrap().as_str() {
            "OpenSession" => {
                let session = ObjectPath::try_from("/org/freedesktop/secrets/session/1").unwrap();
                self.bus
                    .reply(&header, &(Variant::from(""), session))
                    .await
                    .unwrap();
            }
            "Close" => self.bus.reply(&header, &()).await.unwrap(),
            "SearchItems" => {
                let (wanted,): (Attributes,) = call.body().deserialize().unwrap();
                let reply = store.search(&wanted);
                self.bus.reply(&header, &reply).await.unwrap();
            }
            "Unlock" => self
                .bus
                .reply(&header, &(Vec::<OwnedObjectPath>::new(), &prompt))
                .await
                .unwrap(),
            "Prompt" => {
                store.prompts += 1;
                self.bus.reply(&header, &()).await.unwrap();
                let dismissed = store.dismiss;
                if !dismissed {
                    store.locked = false;
                }
                let unlocked: Vec<OwnedObjectPath> = (0..store.items.len()).map(item).collect();
                self.bus
                    .emit_signal(
                        None::<&str>,
                        &prompt,
                        "org.freedesktop.Secret.Prompt",
                        "Completed",
                        &(dismissed, Variant::from(unlocked)),
                    )
                    .await
                    .unwrap();
            }
            "GetSecrets" => {
                let (paths, session): (Vec<OwnedObjectPath>, OwnedObjectPath) =
                    call.body().deserialize().unwrap();
                let secrets = store.secrets_of(&paths, &session);
                self.bus.reply(&header, &secrets).await.unwrap();
            }
            "CreateItem" => {
                let (mut properties, secret, replace): (
                    HashMap<String, OwnedVariant>,
                    Secret,
                    bool,
                ) = call.body().deserialize().unwrap();
                assert!(replace);
                let attributes: Attributes = properties
                    .remove("org.freedesktop.Secret.Item.Attributes")
                    .unwrap()
                    .try_into()
                    .unwrap();
                for entry in &mut store.items {
                    if entry.as_ref().is_some_and(|(old, _)| *old == attributes) {
                        *entry = None;
                    }
                }
                store
                    .items
                    .push(Some((attributes, String::from_utf8(secret.2).unwrap())));
                let created = item(store.items.len() - 1);
                self.bus.reply(&header, &(created, nothing)).await.unwrap();
            }
            "Delete" => {
                let path = header.path().unwrap().to_string();
                let index: usize = path.rsplit('/').next().unwrap().parse().unwrap();
                store.items[index] = None;
                self.bus.reply(&header, &nothing).await.unwrap();
            }
            other => panic!("the keyring has no {other}"),
        }
    }

    async fn secrets(&self) -> Vec<String> {
        let store = self.store.lock().await;
        store
            .items
            .iter()
            .flatten()
            .map(|(_, secret)| secret.clone())
            .collect()
    }
}

async fn setup() -> (Bus, Fake, Keyring) {
    let bus = Bus::start().await;
    let fake = Fake::start(&bus).await;
    let keyring = Keyring::new(Some(bus.connect().await));
    (bus, fake, keyring)
}

#[tokio::test]
async fn a_stored_secret_is_found_again_and_replaced() {
    let (_bus, fake, keyring) = setup().await;
    let nas = [SCHEMA, ("server", "nas")];
    assert_eq!(keyring.find(&nas).await, Ok(None));
    keyring.store("Syncthing nas", &nas, "first").await.unwrap();
    keyring
        .store("Syncthing nas", &nas, "second")
        .await
        .unwrap();
    keyring
        .store("Syncthing vps", &[SCHEMA, ("server", "vps")], "other")
        .await
        .unwrap();
    assert_eq!(keyring.find(&nas).await, Ok(Some("second".to_owned())));
    assert_eq!(fake.secrets().await, ["second", "other"]);
}

#[tokio::test]
async fn a_deleted_secret_is_gone() {
    let (_bus, fake, keyring) = setup().await;
    let nas = [SCHEMA, ("server", "nas")];
    keyring.store("Syncthing nas", &nas, "key").await.unwrap();
    keyring.delete(&nas).await.unwrap();
    assert_eq!(keyring.find(&nas).await, Ok(None));
    assert!(fake.secrets().await.is_empty());
    keyring.delete(&nas).await.unwrap();
}

#[tokio::test]
async fn a_locked_keyring_is_asked_to_unlock() {
    let (_bus, fake, keyring) = setup().await;
    let nas = [SCHEMA, ("server", "nas")];
    keyring.store("Syncthing nas", &nas, "key").await.unwrap();
    fake.store.lock().await.locked = true;
    assert_eq!(keyring.find(&nas).await, Ok(Some("key".to_owned())));
    assert_eq!(fake.store.lock().await.prompts, 1);
}

#[tokio::test]
async fn a_dismissed_prompt_leaves_it_locked() {
    let (_bus, fake, keyring) = setup().await;
    let nas = [SCHEMA, ("server", "nas")];
    keyring.store("Syncthing nas", &nas, "key").await.unwrap();
    {
        let mut store = fake.store.lock().await;
        store.locked = true;
        store.dismiss = true;
    }
    assert_eq!(keyring.find(&nas).await, Err(Error::Locked));
    assert_eq!(keyring.delete(&nas).await, Err(Error::Locked));
}

#[tokio::test]
async fn without_a_bus_there_is_no_keyring() {
    let keyring = Keyring::new(None);
    assert_eq!(keyring.find(&[SCHEMA]).await, Err(Error::NoKeyring));
    assert_eq!(
        keyring.store("x", &[SCHEMA], "y").await,
        Err(Error::NoKeyring)
    );
    assert_eq!(keyring.delete(&[SCHEMA]).await, Err(Error::NoKeyring));
}

#[tokio::test]
async fn a_bus_without_a_keyring_says_so() {
    let bus = Bus::start().await;
    let keyring = Keyring::new(Some(bus.connect().await));
    assert!(matches!(keyring.find(&[SCHEMA]).await, Err(Error::Bus(_))));
}
