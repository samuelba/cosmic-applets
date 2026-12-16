//! The network applet's model, without any I/O.
//!
//! A [`Snapshot`] is what NetworkManager says. An [`Overview`] is what the popup shows of it:
//! each interface with the profiles that fit it, the Wi-Fi networks in range and the VPNs.
//! [`panel`] picks the icons for the panel.

mod failure;
mod overview;
pub mod panel;
mod secrets;
mod snapshot;

pub use failure::{Error, LOGIN_FAILED, explain};
pub use overview::{
    Choice, Interface, InterfaceKind, Network, Overview, Radios, Status, Vpn, fits, speed_text,
};
pub use secrets::{Field, Secrets, Wanted, agent_keeps, is_wifi_password, wanted};
pub use snapshot::{
    AccessPoint, Active, ActiveState, Addresses, Connectivity, Device, DeviceKind, DeviceState,
    KeyKind, Profile, ProfileKind, Security, Snapshot, Ssid, is_link_local,
};
