//! Names on the bus, and what the modules share to use them.

use std::collections::HashMap;
use std::num::NonZeroUsize;

use cosmic_network_core::Error;
use zbus::message::{Message, Type};
use zbus::names::OwnedUniqueName;
use zbus::proxy::CacheProperties;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, Proxy, fdo};

pub(crate) const NM: &str = "org.freedesktop.NetworkManager";
pub(crate) const NM_PATH: &str = "/org/freedesktop/NetworkManager";
pub(crate) const BLUEZ: &str = "org.bluez";

pub(crate) type Properties = HashMap<String, OwnedVariant>;
/// A connection profile as NetworkManager sends it.
pub(crate) type Settings = HashMap<String, Properties>;

/// A proxy for calls only: it subscribes to nothing.
pub(crate) async fn proxy<'a>(
    bus: &Connection,
    service: &'a str,
    path: &'a str,
    interface: &'a str,
) -> zbus::Result<Proxy<'a>> {
    zbus::proxy::Builder::new(bus)
        .destination(service)
        .path(path)
        .interface(interface)
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

/// Who answers to `service` now. Asking starts nothing.
pub(crate) async fn owner(bus: &Connection, service: &str) -> Option<OwnedUniqueName> {
    let name = service.try_into().ok()?;
    let bus = fdo::DBusProxy::new(bus).await.ok()?;
    bus.get_name_owner(name).await.ok()
}

/// The bus's word that `service` started or stopped.
pub(crate) async fn owner_changes(bus: &Connection, service: &str) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .add_arg(service)
        .build()?;
    MessageStream::for_match_rule(rule, bus, queue(16)).await
}

/// The service and its new owner, if this is the bus's word about one.
pub(crate) fn owner_change(message: &Message) -> Option<(String, Option<OwnedUniqueName>)> {
    let header = message.header();
    if header.sender()?.as_str() != "org.freedesktop.DBus"
        || header.member()?.as_str() != "NameOwnerChanged"
    {
        return None;
    }
    let (name, _, new): (String, String, String) = message.body().deserialize().ok()?;
    Some((name, OwnedUniqueName::try_from(new).ok()))
}

/// How many messages may wait. A full queue holds up the whole connection.
pub(crate) fn queue(size: usize) -> Option<NonZeroUsize> {
    NonZeroUsize::new(size)
}

pub(crate) fn get<T: TryFrom<OwnedVariant>>(values: &Properties, key: &str) -> Option<T> {
    values.get(key)?.try_clone().ok()?.try_into().ok()
}

pub(crate) fn error(error: &zbus::Error) -> Error {
    match error {
        zbus::Error::FDO(error) => match &**error {
            fdo::Error::ServiceUnknown(_)
            | fdo::Error::NameHasNoOwner(_)
            | fdo::Error::NoReply(_)
            | fdo::Error::Disconnected(_) => Error::NotRunning,
            fdo::Error::AccessDenied(_)
            | fdo::Error::AuthFailed(_)
            | fdo::Error::InteractiveAuthorizationRequired(_) => Error::Denied,
            other => Error::Failed(other.to_string()),
        },
        zbus::Error::MethodError(name, _, _) if name.ends_with(".PermissionDenied") => {
            Error::Denied
        }
        zbus::Error::MethodError(name, message, _) => {
            Error::Failed(message.clone().unwrap_or_else(|| name.to_string()))
        }
        other => Error::Failed(other.to_string()),
    }
}
