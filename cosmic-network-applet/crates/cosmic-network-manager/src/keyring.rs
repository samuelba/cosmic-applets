//! Connection secrets in the keyring, stored the way nm-applet, GNOME and libnm do, so that
//! what any of them saved works here too.

use std::collections::HashMap;
use std::time::Duration;

use cosmic_network_core::Secrets;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Variant};

use crate::bus::proxy;

const SERVICE: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const DEFAULT_COLLECTION: &str = "/org/freedesktop/secrets/aliases/default";
const SCHEMA: &str = "org.freedesktop.NetworkManager.Connection";
/// What COSMIC Settings stores its own copies under.
const COSMIC_SETTINGS: &str = "com.system76.CosmicSettings.NetworkManager";
/// NetworkManager waits for an answer, so a keyring that hangs counts as empty.
const PATIENCE: Duration = Duration::from_secs(10);

/// Session, parameters, value and content type.
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

#[derive(Debug, Clone)]
pub(crate) struct Keyring(Option<Connection>);

/// What to file a secret under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub uuid: String,
    pub setting: String,
    /// For people who look into their keyring.
    pub title: String,
}

struct Session<'a> {
    bus: &'a Connection,
    path: OwnedObjectPath,
}

impl<'a> Session<'a> {
    async fn open(bus: &'a Connection) -> zbus::Result<Self> {
        let (_, path): (OwnedVariant, OwnedObjectPath) =
            proxy(bus, SERVICE, SERVICE_PATH, "org.freedesktop.Secret.Service")
                .await?
                .call("OpenSession", &("plain", Variant::from("")))
                .await?;
        Ok(Self { bus, path })
    }

    async fn close(self) {
        let closed: zbus::Result<()> = async {
            proxy(
                self.bus,
                SERVICE,
                self.path.as_str(),
                "org.freedesktop.Secret.Session",
            )
            .await?
            .call("Close", &())
            .await
        }
        .await;
        if let Err(e) = closed {
            tracing::debug!("the keyring session stays open: {e}");
        }
    }

    /// The unlocked items with these attributes, by the value of their `name` attribute.
    async fn search(
        &self,
        attributes: HashMap<&str, &str>,
        name: &str,
    ) -> zbus::Result<HashMap<String, String>> {
        let service = proxy(
            self.bus,
            SERVICE,
            SERVICE_PATH,
            "org.freedesktop.Secret.Service",
        )
        .await?;
        let (unlocked, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
            service.call("SearchItems", &(attributes,)).await?;
        if !locked.is_empty() {
            tracing::info!("the keyring is locked");
        }
        if unlocked.is_empty() {
            return Ok(HashMap::new());
        }
        let secrets: HashMap<OwnedObjectPath, Secret> =
            service.call("GetSecrets", &(&unlocked, &self.path)).await?;
        let mut found = HashMap::new();
        for (path, (_, _, value, _)) in secrets {
            let attributes: HashMap<String, String> = proxy(
                self.bus,
                SERVICE,
                path.as_str(),
                "org.freedesktop.Secret.Item",
            )
            .await?
            .get_property("Attributes")
            .await?;
            if let (Some(key), Ok(value)) = (attributes.get(name), String::from_utf8(value)) {
                found.insert(key.clone(), value);
            }
        }
        Ok(found)
    }

    async fn store(&self, entry: &Entry, key: &str, secret: &str) -> zbus::Result<()> {
        let attributes = HashMap::from([
            ("xdg:schema", SCHEMA),
            ("connection-uuid", entry.uuid.as_str()),
            ("setting-name", entry.setting.as_str()),
            ("setting-key", key),
        ]);
        let label = format!("{} ({key})", entry.title);
        let properties = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Variant::from(label)),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Variant::from(attributes),
            ),
        ]);
        let secret = (
            &self.path,
            Vec::<u8>::new(),
            secret.as_bytes(),
            "text/plain",
        );
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = proxy(
            self.bus,
            SERVICE,
            DEFAULT_COLLECTION,
            "org.freedesktop.Secret.Collection",
        )
        .await?
        .call("CreateItem", &(properties, secret, true))
        .await?;
        if prompt.as_str() != "/" {
            tracing::warn!("the keyring is locked, so the secret was not saved");
        }
        Ok(())
    }
}

impl Keyring {
    pub(crate) fn new(session: Option<Connection>) -> Self {
        Self(session)
    }

    /// Everything stored for a profile's setting. Empty when the keyring cannot answer.
    pub(crate) async fn find(&self, uuid: &str, setting: &str) -> Secrets {
        let Some(bus) = &self.0 else {
            return Secrets::default();
        };
        let search = async {
            let session = in_time(Session::open(bus)).await?;
            let found = in_time(find(&session, uuid, setting)).await;
            // The session is closed even when the search took too long.
            let closing = in_time(async {
                session.close().await;
                Ok(())
            });
            closing.await.and(found)
        };
        search.await.unwrap_or_else(|e| {
            tracing::warn!("the keyring did not answer: {e}");
            Secrets::default()
        })
    }

    pub(crate) async fn save(&self, entry: &Entry, secrets: &Secrets) {
        let Some(bus) = &self.0 else {
            return;
        };
        let saved: zbus::Result<()> = async {
            let session = Session::open(bus).await?;
            let mut result = Ok(());
            for (key, secret) in &secrets.0 {
                result = result.and(session.store(entry, key, secret).await);
            }
            session.close().await;
            result
        }
        .await;
        if let Err(e) = saved {
            tracing::warn!("the keyring did not save the secret: {e}");
        }
    }
}

async fn in_time<T>(answer: impl Future<Output = zbus::Result<T>>) -> zbus::Result<T> {
    tokio::time::timeout(PATIENCE, answer)
        .await
        .unwrap_or_else(|_| Err(zbus::Error::Failure("it took too long".to_owned())))
}

async fn find(session: &Session<'_>, uuid: &str, setting: &str) -> zbus::Result<Secrets> {
    let mut found = session
        .search(
            HashMap::from([
                ("application", COSMIC_SETTINGS),
                ("uuid", uuid),
                ("setting_name", setting),
            ]),
            "name",
        )
        .await?;
    // OpenVPN does not reconnect with a user name among the secrets.
    found.remove("username");
    found.extend(
        session
            .search(
                HashMap::from([("connection-uuid", uuid), ("setting-name", setting)]),
                "setting-key",
            )
            .await?,
    );
    Ok(Secrets(found.into_iter().collect()))
}
