//! Answers NetworkManager's questions for secrets: from the keyring, or else from the user.
//!
//! NetworkManager asks for a VPN's secrets in steps: first without allowing a question to the
//! user, then with one, and again whenever the VPN refuses what it got. It does not say that it
//! was refused, so the agent remembers what it gave out: a secret asked for twice was wrong.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use cosmic_network_core::{ActiveState, Error, Secrets, Snapshot, Wanted, agent_keeps, wanted};
use futures::StreamExt;
use tokio::sync::{mpsc, oneshot};
use zbus::message::Header;
use zbus::names::UniqueName;
use zbus::{Connection, DBusError, OwnedObjectPath, OwnedVariant, Variant, interface};

use crate::Client;
use crate::bus::{self, NM, Properties, Settings, get};
use crate::keyring::{Entry, Keyring};
use crate::profile::ENTERPRISE;

const AGENT_PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";
const MANAGER_PATH: &str = "/org/freedesktop/NetworkManager/AgentManager";
const MANAGER: &str = "org.freedesktop.NetworkManager.AgentManager";
/// `NMSecretAgentCapabilities`: it understands the hints of VPN plugins.
const VPN_HINTS: u32 = 0x1;

/// `NMSecretAgentGetSecretsFlags`: the user may be asked.
const ALLOW_INTERACTION: u32 = 0x1;
/// `NMSecretAgentGetSecretsFlags`: what there was did not work. Never set for a VPN.
const REQUEST_NEW: u32 = 0x2;

/// `NMSettingSecretFlags`: ask for it every time.
const NOT_SAVED: u32 = 0x2;

const VPN: &str = "vpn";

/// A question for the user. [`Client::answer`] answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub id: u64,
    /// The profile's path.
    pub profile: String,
    pub uuid: String,
    pub name: String,
    pub wanted: Wanted,
    /// The user name in the profile, if it has one.
    pub user: Option<String>,
    /// What was used before did not work.
    pub rejected: bool,
}

#[derive(Debug, Clone)]
pub enum AgentEvent {
    Ask(Prompt),
    /// The question with this number needs no answer any more.
    Withdraw(u64),
}

const REGISTER_PATIENCE: Duration = Duration::from_secs(10);
/// How long to wait before registering again: at first, and at most.
const REGISTER_AGAIN: Duration = Duration::from_millis(500);
const REGISTER_AT_MOST: Duration = Duration::from_secs(60);

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent")]
enum Refusal {
    NotAuthorized(String),
    NoSecrets(String),
    UserCanceled(String),
    AgentCanceled(String),
}

/// What happened since a connection was started.
#[derive(Debug, Default)]
struct Attempt {
    /// The secrets that NetworkManager got.
    given: BTreeSet<String>,
    /// Whether the keyring had any of them.
    stored: bool,
    /// What the user typed and wants kept, once it has proven right. By the setting it is for.
    typed: BTreeMap<String, (Entry, Secrets)>,
}

#[derive(Debug, Default)]
struct State {
    events: Option<mpsc::UnboundedSender<AgentEvent>>,
    last_id: u64,
    /// The profile and the setting of each request that NetworkManager still waits for.
    waiting: HashMap<u64, (String, String)>,
    /// The requests that the user was asked about.
    open: HashMap<u64, oneshot::Sender<Option<Secrets>>>,
    attempts: HashMap<String, Attempt>,
    /// Profiles whose stored login was refused.
    distrusted: HashSet<String>,
    /// The active connections that are up.
    up: HashSet<String>,
    /// The profiles that are coming up.
    coming: HashSet<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Agent {
    bus: Connection,
    keyring: Keyring,
    state: Arc<Mutex<State>>,
}

/// One question from NetworkManager.
struct Request {
    id: u64,
    profile: String,
    setting: String,
    hinted: bool,
    interactive: bool,
    renew: bool,
    wanted: Wanted,
    name: String,
    entry: Entry,
    user: Option<String>,
    flags: BTreeMap<String, u32>,
}

impl Request {
    fn new(
        id: u64,
        settings: &Settings,
        profile: String,
        setting: String,
        hints: &[String],
        flags: u32,
    ) -> Self {
        let empty = Properties::new();
        let values = settings.get(&setting).unwrap_or(&empty);
        let connection = settings.get("connection").unwrap_or(&empty);
        let vpn_data: BTreeMap<String, String> = settings
            .get(VPN)
            .and_then(|vpn| get::<HashMap<String, String>>(vpn, "data"))
            .unwrap_or_default()
            .into_iter()
            .collect();
        let wanted = wanted(&setting, hints, &vpn_data);
        let name: String = get(connection, "id").unwrap_or_default();
        let flags_of = |key: &str| match setting.as_str() {
            VPN => vpn_data
                .get(&format!("{key}-flags"))
                .and_then(|flags| flags.parse().ok()),
            _ if key.starts_with("wep-key") => get(values, "wep-key-flags"),
            _ => get(values, &format!("{key}-flags")),
        };
        Self {
            id,
            hinted: wanted.fields.iter().any(|field| hints.contains(&field.key)),
            interactive: flags & ALLOW_INTERACTION != 0,
            renew: flags & REQUEST_NEW != 0,
            flags: wanted
                .fields
                .iter()
                .map(|field| (field.key.clone(), flags_of(&field.key).unwrap_or_default()))
                .collect(),
            entry: Entry {
                uuid: get(connection, "uuid").unwrap_or_default(),
                title: format!("Network secret for {name}/{setting}"),
                setting: setting.clone(),
            },
            user: match setting.as_str() {
                VPN => vpn_data.get("username").cloned(),
                ENTERPRISE => get(values, "identity"),
                _ => None,
            },
            name,
            profile,
            setting,
            wanted,
        }
    }

    fn asks_for(&self, key: &str) -> bool {
        self.flags.contains_key(key)
    }

    fn reply(&self, secrets: &Secrets) -> Settings {
        let values: HashMap<String, OwnedVariant> = if self.setting == VPN {
            let secrets: HashMap<String, String> = secrets.0.clone().into_iter().collect();
            HashMap::from([("secrets".to_owned(), OwnedVariant::from(secrets))])
        } else {
            secrets
                .0
                .iter()
                .filter_map(|(key, secret)| {
                    let secret = Variant::from(secret.as_str()).try_into_owned().ok()?;
                    Some((key.clone(), secret))
                })
                .collect()
        };
        HashMap::from([(self.setting.clone(), values)])
    }
}

impl Agent {
    pub(crate) fn new(bus: Connection, session: Option<Connection>) -> Self {
        Self {
            bus,
            keyring: Keyring::new(session),
            state: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn answer(&self, id: u64, secrets: Option<Secrets>) {
        let open = self.state().open.remove(&id);
        if let Some(reply) = open {
            // NetworkManager may have given up on it meanwhile.
            let _ = reply.send(secrets);
        }
    }

    /// Saves what the user typed for the connections that came up with it.
    pub(crate) fn settle(&self, snapshot: &Snapshot) {
        let mut state = self.state();
        let up: Vec<_> = snapshot
            .active
            .iter()
            .filter(|active| active.state == ActiveState::Activated)
            .collect();
        for active in &up {
            if state.up.contains(&active.path) {
                continue;
            }
            state.distrusted.remove(&active.profile);
            let attempt = state.attempts.remove(&active.profile).unwrap_or_default();
            for (entry, secrets) in attempt.typed.into_values() {
                let keyring = self.keyring.clone();
                tokio::spawn(async move { keyring.save(&entry, &secrets).await });
            }
        }
        // Another program may have started it, so `failed` is not called for it.
        let coming: HashSet<String> = snapshot
            .active
            .iter()
            .filter(|active| active.state == ActiveState::Activating)
            .map(|active| active.profile.clone())
            .collect();
        for gone in state
            .coming
            .difference(&coming)
            .cloned()
            .collect::<Vec<_>>()
        {
            state.attempts.remove(&gone);
        }
        state.coming = coming;
        state.up = up.into_iter().map(|active| active.path.clone()).collect();
    }

    /// A connection did not come up, so what was typed for it is not kept.
    pub(crate) fn failed(&self, profile: &str, login: bool) {
        let mut state = self.state();
        state.attempts.remove(profile);
        if login {
            state.distrusted.insert(profile.to_owned());
        }
    }

    /// After a restart of NetworkManager the paths name other profiles.
    pub(crate) fn restart(&self) {
        let mut state = self.state();
        state.attempts.clear();
        state.distrusted.clear();
        state.up.clear();
        state.coming.clear();
        state.waiting.clear();
        for (id, _) in std::mem::take(&mut state.open) {
            state.send(AgentEvent::Withdraw(id));
        }
    }

    async fn register(&self) -> zbus::Result<()> {
        // A user can have the applet in several panels, and each name may be taken once.
        let name = format!("dev.samuelba.CosmicNetworkApplet.p{}", std::process::id());
        bus::proxy(&self.bus, NM, MANAGER_PATH, MANAGER)
            .await?
            .call("RegisterWithCapabilities", &(name, VPN_HINTS))
            .await
    }

    async fn registers(&self) -> bool {
        match tokio::time::timeout(REGISTER_PATIENCE, self.register()).await {
            Ok(Ok(())) => true,
            Ok(Err(e)) => {
                tracing::warn!("NetworkManager asks others for secrets: {e}");
                false
            }
            Err(_) => {
                tracing::warn!("NetworkManager does not take the applet's answers for secrets");
                false
            }
        }
    }

    async fn secrets(&self, request: &Request) -> Result<Secrets, Refusal> {
        let refuse = || Refusal::NoSecrets("no secrets for this connection".to_owned());
        // A WireGuard peer's key has a place of its own in the settings.
        if request
            .wanted
            .fields
            .iter()
            .any(|field| field.key.starts_with("peers."))
        {
            return Err(refuse());
        }
        let (given, distrusted) = {
            let mut state = self.state();
            let state = &mut *state;
            let first_step = match request.setting.as_str() {
                VPN => !request.interactive,
                _ => !request.renew,
            };
            if first_step {
                state.attempts.remove(&request.profile);
            }
            let attempt = state.attempts.entry(request.profile.clone()).or_default();
            let given = attempt.given.clone();
            if attempt.stored
                && request.hinted
                && request.flags.keys().any(|key| given.contains(key))
            {
                state.distrusted.insert(request.profile.clone());
            }
            (given, state.distrusted.contains(&request.profile))
        };
        let refused = |key: &str| request.renew || request.hinted && given.contains(key);

        let mut known = if distrusted || request.renew {
            Secrets::default()
        } else {
            let mut stored = self
                .keyring
                .find(&request.entry.uuid, &request.setting)
                .await;
            stored.0.retain(|key, _| {
                request.asks_for(key)
                    && !refused(key)
                    && request
                        .flags
                        .get(key)
                        .is_none_or(|flags| flags & NOT_SAVED == 0)
            });
            stored
        };
        let stored = !known.0.is_empty();
        if let Some(user) = &request.user
            && request.asks_for("username")
            && !refused("username")
        {
            known.0.insert("username".to_owned(), user.clone());
        }

        let missing = Wanted {
            fields: request
                .wanted
                .fields
                .iter()
                .filter(|field| !known.0.contains_key(&field.key))
                .cloned()
                .collect(),
            message: request.wanted.message.clone(),
        };
        if !missing.fields.is_empty() {
            if !request.interactive {
                return Err(refuse());
            }
            let rejected = distrusted || missing.fields.iter().any(|field| refused(&field.key));
            let typed = self.ask(request, missing, rejected).await?;
            self.remember(request, &typed);
            known.0.extend(typed.0);
        }
        let mut state = self.state();
        let attempt = state.attempts.entry(request.profile.clone()).or_default();
        attempt.stored |= stored;
        attempt.given.extend(known.0.keys().cloned());
        drop(state);
        Ok(known)
    }

    fn remember(&self, request: &Request, typed: &Secrets) {
        let keep: BTreeMap<String, String> = typed
            .0
            .iter()
            .filter(|(key, secret)| {
                !secret.is_empty() && request.flags.get(*key).copied().is_some_and(agent_keeps)
            })
            .map(|(key, secret)| (key.clone(), secret.clone()))
            .collect();
        if keep.is_empty() {
            return;
        }
        let mut state = self.state();
        let attempt = state.attempts.entry(request.profile.clone()).or_default();
        let (_, kept) = attempt
            .typed
            .entry(request.setting.clone())
            .or_insert_with(|| (request.entry.clone(), Secrets::default()));
        kept.0.extend(keep);
    }

    async fn ask(
        &self,
        request: &Request,
        wanted: Wanted,
        rejected: bool,
    ) -> Result<Secrets, Refusal> {
        let (reply, answer) = oneshot::channel();
        {
            let mut state = self.state();
            let id = request.id;
            if !state.waiting.contains_key(&id) {
                return Err(Refusal::AgentCanceled("the question is over".to_owned()));
            }
            let asked = state.send(AgentEvent::Ask(Prompt {
                id,
                profile: request.profile.clone(),
                uuid: request.entry.uuid.clone(),
                name: request.name.clone(),
                wanted,
                user: request.user.clone(),
                rejected,
            }));
            if !asked {
                return Err(Refusal::NoSecrets("nobody can be asked".to_owned()));
            }
            state.open.insert(id, reply);
        }
        match answer.await {
            Ok(Some(secrets)) => Ok(secrets),
            Ok(None) => Err(Refusal::UserCanceled("the user canceled".to_owned())),
            Err(_) => Err(Refusal::AgentCanceled("the question is over".to_owned())),
        }
    }

    /// Only NetworkManager may ask.
    async fn check(&self, header: &Header<'_>) -> Result<(), Refusal> {
        let owner = bus::owner(&self.bus, NM).await;
        let sender = header.sender().map(UniqueName::as_str);
        if sender.is_some() && sender == owner.as_ref().map(|owner| owner.as_str()) {
            Ok(())
        } else {
            Err(Refusal::NotAuthorized("only for NetworkManager".to_owned()))
        }
    }
}

impl State {
    fn send(&self, event: AgentEvent) -> bool {
        self.events
            .as_ref()
            .is_some_and(|events| events.send(event).is_ok())
    }
}

#[interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
#[allow(clippy::unused_self)]
impl Agent {
    async fn get_secrets(
        &self,
        #[zbus(header)] header: Header<'_>,
        connection: Settings,
        connection_path: OwnedObjectPath,
        setting_name: String,
        hints: Vec<String>,
        flags: u32,
    ) -> Result<Settings, Refusal> {
        self.check(&header).await?;
        let profile = connection_path.to_string();
        let id = {
            let mut state = self.state();
            state.last_id += 1;
            let id = state.last_id;
            state
                .waiting
                .insert(id, (profile.clone(), setting_name.clone()));
            id
        };
        let request = Request::new(id, &connection, profile, setting_name, &hints, flags);
        let secrets = self.secrets(&request).await;
        self.state().waiting.remove(&id);
        Ok(request.reply(&secrets?))
    }

    async fn cancel_get_secrets(
        &self,
        #[zbus(header)] header: Header<'_>,
        connection_path: OwnedObjectPath,
        setting_name: String,
    ) -> Result<(), Refusal> {
        self.check(&header).await?;
        let mut state = self.state();
        let over: Vec<u64> = state
            .waiting
            .iter()
            .filter(|(_, (profile, setting))| {
                profile == connection_path.as_str() && *setting == setting_name
            })
            .map(|(id, _)| *id)
            .collect();
        for id in over {
            state.waiting.remove(&id);
            if state.open.remove(&id).is_some() {
                state.send(AgentEvent::Withdraw(id));
            }
        }
        Ok(())
    }

    /// What the user types is saved once it has proven right, so there is nothing to do here.
    fn save_secrets(&self, connection: Settings, connection_path: OwnedObjectPath) {
        drop((connection, connection_path));
    }

    /// The keyring entries stay with the programs that made them.
    fn delete_secrets(&self, connection: Settings, connection_path: OwnedObjectPath) {
        drop((connection, connection_path));
    }
}

impl Client {
    /// Answers NetworkManager's questions for as long as the bus is there. Those that the
    /// keyring cannot answer go to `events`.
    pub async fn serve_secrets(
        &self,
        events: mpsc::UnboundedSender<AgentEvent>,
    ) -> Result<(), Error> {
        self.agent.state().events = Some(events);
        let serve = async {
            self.system
                .object_server()
                .at(AGENT_PATH, self.agent.clone())
                .await?;
            let mut changes = bus::owner_changes(&self.system, NM).await?;
            let mut running = bus::owner(&self.system, NM).await.is_some();
            let mut pause = REGISTER_AGAIN;
            loop {
                let registered = !running || self.agent.registers().await;
                let message = if registered {
                    changes.next().await
                } else {
                    // It may be starting, with its name taken and the rest still to come.
                    let waited = tokio::time::timeout(pause, changes.next()).await;
                    let Ok(message) = waited else {
                        pause = (pause * 2).min(REGISTER_AT_MOST);
                        continue;
                    };
                    message
                };
                let Some(message) = message else {
                    return zbus::Result::Ok(());
                };
                pause = REGISTER_AGAIN;
                running = message
                    .ok()
                    .and_then(|message| bus::owner_change(&message))
                    .is_some_and(|(_, owner)| owner.is_some());
            }
        };
        serve.await.map_err(|e| bus::error(&e))
    }
}
