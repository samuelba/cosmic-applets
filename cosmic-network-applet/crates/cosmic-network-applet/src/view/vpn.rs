//! The VPN and WireGuard profiles, each with a switch.

use cosmic::applet::padded_control;
use cosmic::widget::toggler;
use cosmic_network_core::panel::Link;
use cosmic_network_core::{Overview, Status, Vpn};

use super::{El, connection_icon, line, list, notice, row, two_lines};
use crate::app::{App, Message, Target};
use crate::icons;

pub(super) fn section<'a>(app: &'a App, overview: &'a Overview) -> Vec<El<'a>> {
    if overview.vpns.is_empty() {
        return Vec::new();
    }
    let rows = overview
        .vpns
        .iter()
        .flat_map(|vpn| rows(app, vpn))
        .collect();
    vec![line(), list(rows)]
}

fn detail(vpn: &Vpn, status: Status) -> String {
    match (status, vpn.addresses.ip4.first()) {
        (Status::Connected, Some(address)) => address.clone(),
        _ => status.label().to_owned(),
    }
}

fn rows<'a>(app: &'a App, vpn: &'a Vpn) -> Vec<El<'a>> {
    let target = Target::Vpn(vpn.uuid.clone());
    let busy = app.busy.contains_key(&target);
    let status = if busy && vpn.status == Status::Disconnected {
        Status::Connecting
    } else {
        vpn.status
    };
    // A VPN that is coming up can be stopped, once there is something to stop.
    let possible = !busy || vpn.active.is_some();
    let uuid = vpn.uuid.clone();
    let switch = toggler(status.is_on())
        .on_toggle_maybe(possible.then_some(move |on| Message::SetVpn(uuid.clone(), on)));
    let mut items = vec![
        padded_control(row(vec![
            connection_icon(icons::vpn(Link::Up), status),
            two_lines(vpn.name.clone(), detail(vpn, status)),
            switch.into(),
        ]))
        .into(),
    ];
    items.extend(notice(app, &target));
    items
}
