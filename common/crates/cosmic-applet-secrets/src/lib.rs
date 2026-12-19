//! Keeps secrets in the desktop's keyring (GNOME Keyring, `KWallet` or any other that speaks the
//! Secret Service API), filed under attributes. A locked keyring is asked to unlock, which lets
//! it prompt for the password.

use std::collections::HashMap;
use std::time::Duration;

use futures::StreamExt as _;
use zbus::message::Type;
use zbus::proxy::CacheProperties;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Proxy, Variant};

const SERVICE: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE_INTERFACE: &str = "org.freedesktop.Secret.Service";
const DEFAULT_COLLECTION: &str = "/org/freedesktop/secrets/aliases/default";
/// A keyring that hangs counts as none.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long the user may take to type the keyring's password.
const PROMPT_PATIENCE: Duration = Duration::from_secs(120);

/// Session, parameters, value and content type.
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("There is no keyring.")]
    NoKeyring,
    #[error("The keyring stayed locked.")]
    Locked,
    #[error("The keyring did not answer: {0}")]
    Bus(String),
}

impl From<zbus::Error> for Error {
    fn from(error: zbus::Error) -> Self {
        Self::Bus(error.to_string())
    }
}

/// What a secret is filed under, e.g. `[("xdg:schema", "dev.example.App"), ("server", "nas")]`.
pub type Attributes<'a> = &'a [(&'a str, &'a str)];

#[derive(Debug, Clone)]
pub struct Keyring {
    bus: Option<Connection>,
}

impl Keyring {
    /// The keyring on the session bus, or none when there is no session bus.
    pub async fn session() -> Self {
        let bus = Connection::session()
            .await
            .inspect_err(|error| tracing::warn!(%error, "no session bus for the keyring"))
            .ok();
        Self { bus }
    }

    pub fn new(bus: Option<Connection>) -> Self {
        Self { bus }
    }

    /// The secret filed under `attributes`, if there is one.
    pub async fn find(&self, attributes: Attributes<'_>) -> Result<Option<String>, Error> {
        let bus = self.bus()?;
        let service = proxy(bus, SERVICE_PATH, SERVICE_INTERFACE).await?;
        let (mut unlocked, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
            in_time(service.call("SearchItems", &(map(attributes),))).await?;
        if unlocked.is_empty() && !locked.is_empty() {
            unlocked = unlock(bus, &service, locked).await?;
        }
        let Some(item) = unlocked.into_iter().next() else {
            return Ok(None);
        };
        let session = open_session(&service).await?;
        let secrets: zbus::Result<HashMap<OwnedObjectPath, Secret>> =
            in_time(service.call("GetSecrets", &(vec![&item], &session))).await;
        close_session(bus, &session).await;
        let secret = secrets?
            .remove(&item)
            .map(|(_, _, value, _)| String::from_utf8_lossy(&value).into_owned());
        Ok(secret)
    }

    /// Files `secret` under `attributes`, in place of what was filed there.
    pub async fn store(
        &self,
        label: &str,
        attributes: Attributes<'_>,
        secret: &str,
    ) -> Result<(), Error> {
        let bus = self.bus()?;
        let service = proxy(bus, SERVICE_PATH, SERVICE_INTERFACE).await?;
        let session = open_session(&service).await?;
        let properties = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Variant::from(label)),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Variant::from(map(attributes)),
            ),
        ]);
        let value = (&session, Vec::<u8>::new(), secret.as_bytes(), "text/plain");
        let collection =
            proxy(bus, DEFAULT_COLLECTION, "org.freedesktop.Secret.Collection").await?;
        let created: zbus::Result<(OwnedObjectPath, OwnedObjectPath)> =
            in_time(collection.call("CreateItem", &(properties, value, true))).await;
        close_session(bus, &session).await;
        let (_, prompt) = created?;
        if prompt.as_str() != "/" && complete(bus, &prompt).await?.is_none() {
            return Err(Error::Locked);
        }
        Ok(())
    }

    /// Removes everything filed under `attributes`.
    pub async fn delete(&self, attributes: Attributes<'_>) -> Result<(), Error> {
        let bus = self.bus()?;
        let service = proxy(bus, SERVICE_PATH, SERVICE_INTERFACE).await?;
        let (unlocked, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
            in_time(service.call("SearchItems", &(map(attributes),))).await?;
        let mut items = unlocked;
        if !locked.is_empty() {
            items.extend(unlock(bus, &service, locked).await?);
        }
        for item in items {
            let prompt: OwnedObjectPath = in_time(
                proxy(bus, item.as_str(), "org.freedesktop.Secret.Item")
                    .await?
                    .call("Delete", &()),
            )
            .await?;
            if prompt.as_str() != "/" {
                complete(bus, &prompt).await?;
            }
        }
        Ok(())
    }

    fn bus(&self) -> Result<&Connection, Error> {
        self.bus.as_ref().ok_or(Error::NoKeyring)
    }
}

fn map(attributes: Attributes<'_>) -> HashMap<&str, &str> {
    attributes.iter().copied().collect()
}

async fn proxy<'a>(bus: &Connection, path: &'a str, interface: &'a str) -> zbus::Result<Proxy<'a>> {
    zbus::proxy::Builder::new(bus)
        .destination(SERVICE)
        .path(path)
        .interface(interface)
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

async fn in_time<T>(answer: impl Future<Output = zbus::Result<T>>) -> zbus::Result<T> {
    tokio::time::timeout(PATIENCE, answer)
        .await
        .unwrap_or_else(|_| Err(zbus::Error::Failure("it took too long".to_owned())))
}

async fn open_session(service: &Proxy<'_>) -> Result<OwnedObjectPath, Error> {
    let (_, session): (OwnedVariant, OwnedObjectPath) =
        in_time(service.call("OpenSession", &("plain", Variant::from("")))).await?;
    Ok(session)
}

async fn close_session(bus: &Connection, session: &OwnedObjectPath) {
    let closed: zbus::Result<()> = async {
        in_time(
            proxy(bus, session.as_str(), "org.freedesktop.Secret.Session")
                .await?
                .call("Close", &()),
        )
        .await
    }
    .await;
    if let Err(error) = closed {
        tracing::debug!(%error, "the keyring session stays open");
    }
}

/// Asks the keyring to unlock `items`: the items that are unlocked afterwards.
async fn unlock(
    bus: &Connection,
    service: &Proxy<'_>,
    items: Vec<OwnedObjectPath>,
) -> Result<Vec<OwnedObjectPath>, Error> {
    let (mut unlocked, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
        in_time(service.call("Unlock", &(&items,))).await?;
    if prompt.as_str() != "/" {
        let result = complete(bus, &prompt).await?.ok_or(Error::Locked)?;
        let more: Vec<OwnedObjectPath> = result.try_into().unwrap_or_default();
        unlocked.extend(more);
    }
    if unlocked.is_empty() {
        return Err(Error::Locked);
    }
    Ok(unlocked)
}

/// Shows a prompt and waits for the user: its result, or `None` when it was dismissed.
async fn complete(
    bus: &Connection,
    prompt: &OwnedObjectPath,
) -> Result<Option<OwnedVariant>, Error> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.Secret.Prompt")
        .member("Completed")
        .path(prompt.as_str())
        .build()?;
    let mut completed = MessageStream::for_match_rule(rule, bus, None).await?;
    in_time(
        proxy(bus, prompt.as_str(), "org.freedesktop.Secret.Prompt")
            .await?
            .call::<_, _, ()>("Prompt", &("",)),
    )
    .await?;
    let signal = tokio::time::timeout(PROMPT_PATIENCE, completed.next())
        .await
        .map_err(|_| Error::Locked)?
        .ok_or(Error::Locked)??;
    let (dismissed, result): (bool, OwnedVariant) = signal.body().deserialize()?;
    Ok((!dismissed).then_some(result))
}
