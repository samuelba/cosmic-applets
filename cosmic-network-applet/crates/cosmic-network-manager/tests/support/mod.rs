//! A bus of its own with stand-ins for NetworkManager and the keyring.
#![allow(dead_code)]

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use cosmic_network_manager::{Client, Watch};
use futures::StreamExt;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use zbus::message::{Message, Type};
use zbus::names::BusName;
use zbus::{Connection, MessageStream, ObjectPath, OwnedObjectPath, OwnedVariant, Variant};

pub const NM: &str = "org.freedesktop.NetworkManager";
pub const NM_PATH: &str = "/org/freedesktop/NetworkManager";
pub const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
pub const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
pub const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
pub const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
pub const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
pub const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
pub const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
pub const AGENT: &str = "org.freedesktop.NetworkManager.SecretAgent";
pub const ADAPTER: &str = "org.bluez.Adapter1";
pub const SECRETS: &str = "org.freedesktop.secrets";

pub type Values = HashMap<String, OwnedVariant>;
pub type Settings = HashMap<String, Values>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Values>>;

pub fn values<const N: usize>(values: [(&str, Variant<'_>); N]) -> Values {
    values
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.try_into_owned().unwrap()))
        .collect()
}

pub fn object(path: &str) -> Variant<'_> {
    Variant::from(ObjectPath::try_from(path).unwrap())
}

pub fn objects<'a>(paths: &[&'a str]) -> Variant<'a> {
    Variant::from(
        paths
            .iter()
            .map(|path| ObjectPath::try_from(*path).unwrap())
            .collect::<Vec<_>>(),
    )
}

pub fn device(name: &str) -> String {
    format!("/org/freedesktop/NetworkManager/Devices/{name}")
}

pub fn profile(name: &str) -> String {
    format!("/org/freedesktop/NetworkManager/Settings/{name}")
}

/// Waits for something that another task does.
pub async fn eventually<F: Future<Output = bool>>(what: &str, check: impl Fn() -> F) {
    for _ in 0..200 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never happened: {what}");
}

/// A message bus that knows no services to start.
pub struct Bus {
    _daemon: Child,
    _dir: tempfile::TempDir,
    address: String,
}

impl Bus {
    pub async fn start() -> Self {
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

    pub async fn connect(&self) -> Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }

    pub async fn client(&self) -> Client {
        Client::new(self.connect().await, Some(self.connect().await))
    }
}

/// A service with objects, which writes down what it is asked.
#[derive(Clone)]
pub struct Service {
    pub bus: Connection,
    name: &'static str,
    root: &'static str,
    objects: Arc<Mutex<Objects>>,
    calls: Arc<Mutex<Vec<String>>>,
}

impl Service {
    async fn new(bus: &Bus, name: &'static str, root: &'static str) -> Self {
        Self {
            bus: bus.connect().await,
            name,
            root,
            objects: Arc::default(),
            calls: Arc::default(),
        }
    }

    /// Takes the name and answers calls until the name is let go.
    async fn serve<F, Fut>(&self, answer: F)
    where
        F: Fn(Message) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let mut calls = MessageStream::from(&self.bus);
        self.bus.request_name(self.name).await.unwrap();
        let this = self.clone();
        tokio::spawn(async move {
            while let Some(Ok(call)) = calls.next().await {
                if call.message_type() != Type::MethodCall {
                    continue;
                }
                if !this.common(&call).await {
                    tokio::spawn(answer(call));
                }
            }
        });
    }

    async fn common(&self, call: &Message) -> bool {
        let header = call.header();
        let member = header.member().unwrap().to_string();
        let path = header.path().unwrap().to_string();
        self.calls.lock().await.push(format!("{member} {path}"));
        match member.as_str() {
            "GetManagedObjects" if path == self.root => {
                let objects = self.objects.lock().await;
                self.bus.reply(&header, &*objects).await.unwrap();
            }
            "Set" => {
                let (interface, name, value): (String, String, OwnedVariant) =
                    call.body().deserialize().unwrap();
                self.set(&path, &interface, HashMap::from([(name, value)]))
                    .await;
                self.bus.reply(&header, &()).await.unwrap();
            }
            "Get" => {
                let (interface, name): (String, String) = call.body().deserialize().unwrap();
                let objects = self.objects.lock().await;
                let path = OwnedObjectPath::try_from(path).unwrap();
                let value = objects
                    .get(&path)
                    .map(|object| object[&interface][&name].try_clone().unwrap());
                if let Some(value) = value {
                    self.bus.reply(&header, &value).await.unwrap();
                } else {
                    let gone = "org.freedesktop.DBus.Error.UnknownObject";
                    self.bus.reply_error(&header, gone, &"gone").await.unwrap();
                }
            }
            _ => return false,
        }
        true
    }

    pub async fn calls(&self) -> Vec<String> {
        self.calls.lock().await.clone()
    }

    pub async fn forget_calls(&self) {
        self.calls.lock().await.clear();
    }

    pub async fn add<const N: usize>(&self, path: &str, interfaces: [(&str, Values); N]) {
        let path = OwnedObjectPath::try_from(path).unwrap();
        let mut objects = self.objects.lock().await;
        let object = objects.entry(path.clone()).or_default();
        object.extend(interfaces.map(|(name, values)| (name.to_owned(), values)));
        self.emit(
            self.root,
            "org.freedesktop.DBus.ObjectManager",
            "InterfacesAdded",
            &(&path, &*object),
        )
        .await;
    }

    pub async fn remove(&self, path: &str) {
        let path = OwnedObjectPath::try_from(path).unwrap();
        let Some(object) = self.objects.lock().await.remove(&path) else {
            return;
        };
        let interfaces: Vec<String> = object.into_keys().collect();
        self.emit(
            self.root,
            "org.freedesktop.DBus.ObjectManager",
            "InterfacesRemoved",
            &(&path, interfaces),
        )
        .await;
    }

    pub async fn set(&self, path: &str, interface: &str, changed: Values) {
        self.emit(
            path,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(interface, &changed, Vec::<String>::new()),
        )
        .await;
        let path = OwnedObjectPath::try_from(path).unwrap();
        self.objects
            .lock()
            .await
            .entry(path)
            .or_default()
            .entry(interface.to_owned())
            .or_default()
            .extend(changed);
    }

    pub async fn emit(
        &self,
        path: &str,
        interface: &str,
        signal: &str,
        body: &(impl zbus::export::serde::Serialize + zbus::DynamicType),
    ) {
        self.bus
            .emit_signal(None::<BusName<'_>>, path, interface, signal, body)
            .await
            .unwrap();
    }

    pub async fn has(&self, path: &str) -> bool {
        let path = OwnedObjectPath::try_from(path).unwrap();
        self.objects.lock().await.contains_key(&path)
    }

    pub async fn stop(&self) {
        self.bus.release_name(self.name).await.unwrap();
    }

    pub async fn start_again(&self) {
        self.bus.request_name(self.name).await.unwrap();
    }
}

/// How the next activation ends.
#[derive(Debug, Clone, Default)]
pub enum Outcome {
    #[default]
    Up,
    /// With the reason of the connection, and that of the device.
    Fails(u32, Option<u32>),
    /// It never gets anywhere.
    Hangs,
    Refused(&'static str),
    /// A VPN that takes only this password. It asks for it like the OpenVPN plugin.
    NeedsPassword(&'static str),
}

/// NetworkManager, as far as the applet sees it.
#[derive(Clone)]
pub struct Nm {
    pub service: Service,
    settings: Arc<Mutex<HashMap<String, Settings>>>,
    pub outcome: Arc<Mutex<Outcome>>,
    /// Who registered as a secret agent.
    pub agents: Arc<Mutex<Vec<String>>>,
    /// What an agent said no with.
    pub refusals: Arc<Mutex<Vec<String>>>,
    count: Arc<Mutex<u32>>,
}

impl Nm {
    pub async fn start(bus: &Bus) -> Self {
        let this = Self {
            service: Service::new(bus, NM, "/org/freedesktop").await,
            settings: Arc::default(),
            outcome: Arc::default(),
            agents: Arc::default(),
            refusals: Arc::default(),
            count: Arc::default(),
        };
        this.service
            .add(
                NM_PATH,
                [(
                    NM,
                    values([
                        ("WirelessEnabled", true.into()),
                        ("WirelessHardwareEnabled", true.into()),
                        ("WwanEnabled", false.into()),
                        ("Connectivity", 4_u32.into()),
                        ("PrimaryConnection", object("/")),
                    ]),
                )],
            )
            .await;
        let answering = this.clone();
        this.service
            .serve(move |call| {
                let nm = answering.clone();
                async move { nm.answer(&call).await }
            })
            .await;
        this
    }

    pub async fn wired(&self, name: &str, state: u32) {
        self.service
            .add(
                &device(name),
                [
                    (
                        DEVICE,
                        values([
                            ("Interface", name.into()),
                            ("DeviceType", 1_u32.into()),
                            ("State", state.into()),
                            ("HwAddress", "AA:00:00:00:00:01".into()),
                            ("ActiveConnection", object("/")),
                            ("AvailableConnections", objects(&[])),
                        ]),
                    ),
                    (
                        WIRED,
                        values([("Speed", 1000_u32.into()), ("Carrier", (state > 20).into())]),
                    ),
                ],
            )
            .await;
    }

    /// A radio with one network in range.
    pub async fn wifi(&self, name: &str, ssid: &str) {
        let point = "/org/freedesktop/NetworkManager/AccessPoint/1";
        self.service
            .add(
                point,
                [(
                    ACCESS_POINT,
                    values([
                        ("Ssid", ssid.as_bytes().to_vec().into()),
                        ("HwAddress", "02:00:00:00:00:01".into()),
                        ("Strength", 70_u8.into()),
                        ("Flags", 1_u32.into()),
                        ("WpaFlags", 0_u32.into()),
                        ("RsnFlags", 0x188_u32.into()),
                        ("LastSeen", 1_i32.into()),
                    ]),
                )],
            )
            .await;
        self.service
            .add(
                &device(name),
                [
                    (
                        DEVICE,
                        values([
                            ("Interface", name.into()),
                            ("DeviceType", 2_u32.into()),
                            ("State", 30_u32.into()),
                            ("ActiveConnection", object("/")),
                            ("AvailableConnections", objects(&[])),
                        ]),
                    ),
                    (
                        WIRELESS,
                        values([
                            ("Bitrate", 866_700_u32.into()),
                            ("AccessPoints", objects(&[point])),
                            ("ActiveAccessPoint", object("/")),
                        ]),
                    ),
                ],
            )
            .await;
    }

    pub async fn profile(&self, name: &str, kind: &str, more: Vec<(&str, Values)>) {
        let mut settings = Settings::from([(
            "connection".to_owned(),
            values([
                ("id", name.into()),
                ("uuid", format!("uuid-{name}").into()),
                ("type", kind.into()),
            ]),
        )]);
        settings.extend(
            more.into_iter()
                .map(|(group, values)| (group.to_owned(), values)),
        );
        self.settings.lock().await.insert(profile(name), settings);
        self.service
            .add(
                &profile(name),
                [(PROFILE, values([("Flags", 0_u32.into())]))],
            )
            .await;
    }

    /// An OpenVPN profile that keeps its password as these flags say.
    pub async fn vpn(&self, name: &str, password_flags: &str) {
        let data = HashMap::from([
            ("password-flags".to_owned(), password_flags.to_owned()),
            ("username".to_owned(), "sam".to_owned()),
        ]);
        self.profile(name, "vpn", vec![("vpn", values([("data", data.into())]))])
            .await;
    }

    pub async fn rename(&self, name: &str, new: &str) {
        self.settings
            .lock()
            .await
            .get_mut(&profile(name))
            .unwrap()
            .get_mut("connection")
            .unwrap()
            .extend(values([("id", new.into())]));
        self.service
            .emit(&profile(name), PROFILE, "Updated", &())
            .await;
    }

    async fn answer(&self, call: &Message) {
        let header = call.header();
        let bus = &self.service.bus;
        let path = header.path().unwrap().to_string();
        match header.member().unwrap().as_str() {
            "GetSettings" => {
                let settings = self.settings.lock().await;
                match settings.get(&path) {
                    Some(settings) => bus.reply(&header, settings).await.unwrap(),
                    None => self.refuse(call, "Settings.PermissionDenied").await,
                }
            }
            "ActivateConnection" => {
                let (profile, device, _): (OwnedObjectPath, OwnedObjectPath, OwnedObjectPath) =
                    call.body().deserialize().unwrap();
                if let Outcome::Refused(name) = &*self.outcome.lock().await {
                    return self.refuse(call, name).await;
                }
                let profile = match profile.as_str() {
                    "/" => self.settings.lock().await.keys().min().unwrap().clone(),
                    profile => profile.to_owned(),
                };
                let active = self.active(&profile, device.as_str()).await;
                bus.reply(&header, &ObjectPath::try_from(active.as_str()).unwrap())
                    .await
                    .unwrap();
                self.bring_up(&active, &profile, device.as_str()).await;
            }
            "AddAndActivateConnection" => {
                let (settings, device, _): (Settings, OwnedObjectPath, OwnedObjectPath) =
                    call.body().deserialize().unwrap();
                let name: String = settings["connection"]["id"]
                    .try_clone()
                    .unwrap()
                    .try_into()
                    .unwrap();
                self.profile(&name, "802-11-wireless", Vec::new()).await;
                let profile = profile(&name);
                let active = self.active(&profile, device.as_str()).await;
                bus.reply(
                    &header,
                    &(
                        ObjectPath::try_from(profile.as_str()).unwrap(),
                        ObjectPath::try_from(active.as_str()).unwrap(),
                    ),
                )
                .await
                .unwrap();
                self.bring_up(&active, &profile, device.as_str()).await;
            }
            "Delete" => {
                self.service.remove(&path).await;
                bus.reply(&header, &()).await.unwrap();
            }
            "DeactivateConnection" => {
                let (active,): (OwnedObjectPath,) = call.body().deserialize().unwrap();
                bus.reply(&header, &()).await.unwrap();
                self.end(active.as_str(), 2).await;
            }
            "RegisterWithCapabilities" => {
                if let Outcome::Refused(name) = &*self.outcome.lock().await {
                    return self.refuse(call, name).await;
                }
                let sender = header.sender().unwrap().to_string();
                self.agents.lock().await.push(sender);
                bus.reply(&header, &()).await.unwrap();
            }
            "Disconnect" | "RequestScan" => bus.reply(&header, &()).await.unwrap(),
            other => panic!("NetworkManager has no {other}"),
        }
    }

    async fn refuse(&self, call: &Message, name: &str) {
        self.service
            .bus
            .reply_error(&call.header(), format!("{NM}.{name}"), &"not allowed")
            .await
            .unwrap();
    }

    /// An active connection that is starting.
    pub async fn active(&self, profile: &str, device: &str) -> String {
        let path = {
            let mut count = self.count.lock().await;
            *count += 1;
            format!("/org/freedesktop/NetworkManager/ActiveConnection/{count}")
        };
        let (uuid, name, kind) = {
            let settings = self.settings.lock().await;
            let text = |key: &str| -> String {
                settings[profile]["connection"][key]
                    .try_clone()
                    .unwrap()
                    .try_into()
                    .unwrap()
            };
            (text("uuid"), text("id"), text("type"))
        };
        self.service
            .add(
                &path,
                [(
                    ACTIVE,
                    values([
                        ("Uuid", uuid.into()),
                        ("Id", name.into()),
                        ("Type", kind.into()),
                        ("State", 1_u32.into()),
                        ("StateFlags", 0_u32.into()),
                        ("Connection", object(profile)),
                        ("Devices", objects(&[device])),
                        ("Ip4Config", object("/")),
                        ("Ip6Config", object("/")),
                    ]),
                )],
            )
            .await;
        path
    }

    pub async fn up(&self, active: &str, device: &str) {
        if device != "/" {
            self.device_state(device, 100, 0).await;
            self.service
                .set(
                    device,
                    DEVICE,
                    values([("ActiveConnection", object(active))]),
                )
                .await;
        }
        self.state(active, 2, 1).await;
    }

    pub async fn device_state(&self, device: &str, state: u32, reason: u32) {
        self.service
            .set(device, DEVICE, values([("State", state.into())]))
            .await;
        self.service
            .emit(device, DEVICE, "StateChanged", &(state, 30_u32, reason))
            .await;
    }

    async fn state(&self, active: &str, state: u32, reason: u32) {
        self.service
            .set(active, ACTIVE, values([("State", state.into())]))
            .await;
        self.service
            .emit(active, ACTIVE, "StateChanged", &(state, reason))
            .await;
    }

    pub async fn end(&self, active: &str, reason: u32) {
        self.state(active, 4, reason).await;
        self.service.remove(active).await;
    }

    async fn bring_up(&self, active: &str, profile: &str, device: &str) {
        let outcome = self.outcome.lock().await.clone();
        match outcome {
            Outcome::Up => self.up(active, device).await,
            Outcome::Fails(reason, device_reason) => {
                if let Some(device_reason) = device_reason {
                    // What the connection before it says on its way out.
                    self.device_state(device, 110, 60).await;
                    self.device_state(device, 40, 0).await;
                    self.end(active, reason).await;
                    self.device_state(device, 120, device_reason).await;
                } else {
                    self.end(active, reason).await;
                }
            }
            Outcome::Hangs => {}
            Outcome::Refused(_) => unreachable!(),
            Outcome::NeedsPassword(password) => {
                if self.sign_in(profile, password).await {
                    self.up(active, device).await;
                } else {
                    self.end(active, 9).await;
                }
            }
        }
    }

    /// The steps in which NetworkManager and its OpenVPN plugin ask for a password. Only a
    /// refused one is asked for by name.
    async fn sign_in(&self, profile: &str, password: &str) -> bool {
        let mut given = self.ask(profile, "vpn", &[], 0).await;
        if given.is_none() {
            given = self.ask(profile, "vpn", &[], 0x1).await;
        }
        while let Some(secrets) = given {
            if secrets.get("password").map(String::as_str) == Some(password) {
                return true;
            }
            let hints = ["password", "x-vpn-message:Enter password"];
            given = self.ask(profile, "vpn", &hints, 0x1).await;
        }
        false
    }

    /// Asks the agent that registered last. `None` when it refuses.
    pub async fn ask(
        &self,
        profile: &str,
        setting: &str,
        hints: &[&str],
        flags: u32,
    ) -> Option<HashMap<String, String>> {
        let agent = self.agents.lock().await.last().unwrap().clone();
        let reply = {
            let settings = self.settings.lock().await;
            let settings: Settings = settings[profile]
                .iter()
                .map(|(group, values)| {
                    let values = values
                        .iter()
                        .map(|(key, value)| (key.clone(), value.try_clone().unwrap()))
                        .collect();
                    (group.clone(), values)
                })
                .collect();
            settings
        };
        let reply = self
            .service
            .bus
            .call_method(
                Some(agent.as_str()),
                "/org/freedesktop/NetworkManager/SecretAgent",
                Some(AGENT),
                "GetSecrets",
                &(
                    reply,
                    ObjectPath::try_from(profile).unwrap(),
                    setting,
                    hints,
                    flags,
                ),
            )
            .await;
        match reply {
            Ok(reply) => {
                let mut settings: Settings = reply.body().deserialize().unwrap();
                let mut values = settings.remove(setting).unwrap();
                if setting == "vpn" {
                    return values.remove("secrets").unwrap().try_into().ok();
                }
                Some(
                    values
                        .into_iter()
                        .map(|(key, value)| (key, value.try_into().unwrap()))
                        .collect(),
                )
            }
            Err(zbus::Error::MethodError(name, ..)) => {
                self.refusals.lock().await.push(name.to_string());
                None
            }
            Err(e) => panic!("{e}"),
        }
    }

    pub async fn cancel(&self, profile: &str, setting: &str) {
        let agent = self.agents.lock().await.last().unwrap().clone();
        self.service
            .bus
            .call_method(
                Some(agent.as_str()),
                "/org/freedesktop/NetworkManager/SecretAgent",
                Some(AGENT),
                "CancelGetSecrets",
                &(ObjectPath::try_from(profile).unwrap(), setting),
            )
            .await
            .unwrap();
    }
}

/// Attributes and the secret.
type Item = (HashMap<String, String>, String);
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

/// A keyring that holds its items as attributes and a value.
#[derive(Clone)]
pub struct Keyring {
    pub service: Service,
    pub items: Arc<Mutex<Vec<Item>>>,
    pub locked: Arc<Mutex<bool>>,
}

impl Keyring {
    pub async fn start(bus: &Bus) -> Self {
        let this = Self {
            service: Service::new(bus, SECRETS, "/").await,
            items: Arc::default(),
            locked: Arc::default(),
        };
        let answering = this.clone();
        this.service
            .serve(move |call| {
                let keyring = answering.clone();
                async move { keyring.answer(&call).await }
            })
            .await;
        this
    }

    pub async fn put(&self, attributes: &[(&str, &str)], secret: &str) {
        let attributes: HashMap<String, String> = attributes
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        let mut items = self.items.lock().await;
        items.retain(|(old, _)| *old != attributes);
        items.push((attributes.clone(), secret.to_owned()));
        let path = format!("/org/freedesktop/secrets/item/{}", items.len() - 1);
        self.service
            .add(
                &path,
                [(
                    "org.freedesktop.Secret.Item",
                    values([("Attributes", attributes.into())]),
                )],
            )
            .await;
    }

    /// A password as nm-applet or GNOME stores it.
    pub async fn put_password(&self, uuid: &str, secret: &str) {
        self.put(
            &[
                ("xdg:schema", "org.freedesktop.NetworkManager.Connection"),
                ("connection-uuid", uuid),
                ("setting-name", "vpn"),
                ("setting-key", "password"),
            ],
            secret,
        )
        .await;
    }

    pub async fn secrets(&self) -> Vec<String> {
        let items = self.items.lock().await;
        items.iter().map(|(_, secret)| secret.clone()).collect()
    }

    async fn answer(&self, call: &Message) {
        let header = call.header();
        let bus = &self.service.bus;
        let item = |index: usize| {
            OwnedObjectPath::try_from(format!("/org/freedesktop/secrets/item/{index}")).unwrap()
        };
        let nothing = ObjectPath::try_from("/").unwrap();
        match header.member().unwrap().as_str() {
            "OpenSession" => {
                let session = ObjectPath::try_from("/org/freedesktop/secrets/session/1").unwrap();
                bus.reply(&header, &(Variant::from(""), session))
                    .await
                    .unwrap();
            }
            "Close" => bus.reply(&header, &()).await.unwrap(),
            "SearchItems" => {
                let (wanted,): (HashMap<String, String>,) = call.body().deserialize().unwrap();
                let found: Vec<_> = self
                    .items
                    .lock()
                    .await
                    .iter()
                    .enumerate()
                    .filter(|(_, (item, _))| {
                        wanted
                            .iter()
                            .all(|(key, value)| item.get(key) == Some(value))
                    })
                    .map(|(index, _)| item(index))
                    .collect();
                let reply = if *self.locked.lock().await {
                    (Vec::new(), found)
                } else {
                    (found, Vec::new())
                };
                bus.reply(&header, &reply).await.unwrap();
            }
            "GetSecrets" => {
                let (paths, session): (Vec<OwnedObjectPath>, OwnedObjectPath) =
                    call.body().deserialize().unwrap();
                let items = self.items.lock().await;
                let secrets: HashMap<_, _> = items
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| paths.contains(&item(*index)))
                    .map(|(index, (_, secret))| {
                        let secret = (&session, Vec::<u8>::new(), secret.as_bytes(), "text/plain");
                        (item(index), secret)
                    })
                    .collect();
                bus.reply(&header, &secrets).await.unwrap();
            }
            "CreateItem" => {
                let (mut values, secret, _): (Values, Secret, bool) =
                    call.body().deserialize().unwrap();
                let attributes: HashMap<String, String> = values
                    .remove("org.freedesktop.Secret.Item.Attributes")
                    .unwrap()
                    .try_into()
                    .unwrap();
                let attributes: Vec<(&str, &str)> = attributes
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str()))
                    .collect();
                self.put(&attributes, &String::from_utf8(secret.2).unwrap())
                    .await;
                bus.reply(&header, &(item(0), nothing)).await.unwrap();
            }
            other => panic!("the keyring has no {other}"),
        }
    }
}

/// The Bluetooth service with one adapter.
pub async fn bluez(bus: &Bus, on: bool) -> Service {
    let service = Service::new(bus, "org.bluez", "/").await;
    service
        .add(
            "/org/bluez/hci0",
            [(ADAPTER, values([("Powered", on.into())]))],
        )
        .await;
    service
        .serve(|call| async move { panic!("bluez has no {:?}", call.header().member()) })
        .await;
    service
}

/// The next snapshots, until one is as wanted.
pub async fn until(
    watch: &mut Watch,
    wanted: impl Fn(&cosmic_network_core::Snapshot) -> bool,
) -> cosmic_network_core::Snapshot {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let snapshot = watch.next().await.unwrap();
            if wanted(&snapshot) {
                return snapshot;
            }
        }
    })
    .await
    .expect("the state never came")
}
