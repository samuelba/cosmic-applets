//! Wi-Fi: the switch, the network in use, those with a profile and the others.

use cosmic::applet::menu_button;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::text;
use cosmic_network_core::{Interface, InterfaceKind, KeyKind, Network, Overview, Status};

use super::{
    El, OnToggle, arrow, caption_line, column, idle, interface, line, list, named_icon, row,
    secrets, toggle_line,
};
use crate::app::{App, Fold, Message, Target};
use crate::icons;

pub(super) fn section<'a>(app: &'a App, overview: &'a Overview) -> Vec<El<'a>> {
    if !overview.has_wifi {
        return Vec::new();
    }
    let possible = idle(app, &Target::Radios) && overview.wifi_hardware_enabled;
    let mut items = vec![
        line(),
        toggle_line(
            "Wi-Fi",
            overview.wifi_enabled && overview.wifi_hardware_enabled,
            possible.then(|| -> OnToggle<'a> { Box::new(Message::SetWifi) }),
        ),
    ];
    if !overview.wifi_hardware_enabled {
        items.push(caption_line("A switch on this computer turned Wi-Fi off."));
        return items;
    }
    if !overview.wifi_enabled {
        return items;
    }
    let radios: Vec<_> = overview
        .interfaces
        .iter()
        .filter(|interface| interface.kind == InterfaceKind::Wifi)
        .collect();
    for radio in &radios {
        if radio.connection.is_some() || radios.len() > 1 {
            items.extend(interface::rows(app, radio));
        } else {
            items.extend(super::notice(app, &Target::Device(radio.device.clone())));
        }
        items.extend(networks(app, radio));
    }
    items
}

fn networks<'a>(app: &'a App, radio: &'a Interface) -> Vec<El<'a>> {
    let (known, others): (Vec<_>, Vec<_>) = radio
        .networks
        .iter()
        .filter(|network| !network.active)
        .partition(|network| !network.saved.is_empty());
    if radio.networks.is_empty() {
        return vec![caption_line("Looking for networks…")];
    }
    let mut items: Vec<El<'a>> = known
        .into_iter()
        .flat_map(|network| network_rows(app, radio, network))
        .collect();
    if others.is_empty() {
        return items;
    }
    let fold = Fold::Others(radio.device.clone());
    let open = app.open.contains(&fold);
    items.push(
        menu_button(row(vec![
            text::body("Other networks").into(),
            text::caption(others.len().to_string())
                .width(Length::Fill)
                .align_x(Alignment::End)
                .into(),
            arrow(open),
        ]))
        .on_press(Message::Toggle(fold))
        .into(),
    );
    if open {
        let joining = others.iter().copied().find(|network| {
            app.join
                .as_ref()
                .is_some_and(|form| form.is_for(&radio.device, network))
        });
        // A login is too tall for the list, so it has the place for itself.
        items.push(match joining {
            Some(network) => column(network_rows(app, radio, network)),
            None => list(
                others
                    .into_iter()
                    .flat_map(|network| network_rows(app, radio, network))
                    .collect(),
            ),
        });
    }
    items
}

fn network_rows<'a>(app: &'a App, radio: &'a Interface, network: &'a Network) -> Vec<El<'a>> {
    let key_kind = network.security.key_kind();
    let busy = app.busy.get(&Target::Device(radio.device.clone()));
    let coming = busy.is_some_and(|busy| {
        network
            .saved
            .iter()
            .any(|profile| busy.connects(&profile.uuid))
            || network.saved.is_empty() && busy.connects(&network.ssid.to_string())
    }) || radio.status == Status::Connecting
        && network.saved.iter().any(|profile| profile.active);
    let fold = Fold::Network(radio.device.clone(), network.ssid.clone(), key_kind);
    let open = app.open.contains(&fold);
    let several = network.saved.len() > 1;
    let message = match network.saved.as_slice() {
        [] => Message::Join(radio.device.clone(), Box::new(network.clone())),
        [profile] => Message::Switch {
            device: radio.device.clone(),
            profile: profile.profile.clone(),
            uuid: profile.uuid.clone(),
        },
        _ => Message::Toggle(fold),
    };
    let mut parts = vec![
        named_icon(icons::signal(network.strength)),
        text::body(network.ssid.to_string())
            .width(Length::Fill)
            .into(),
    ];
    if coming {
        parts.push(text::caption("Connecting…").into());
    }
    if key_kind != KeyKind::Open {
        parts.push(named_icon("network-wireless-encrypted-symbolic"));
    }
    if several {
        parts.push(arrow(open));
    }
    let mut items: Vec<El<'a>> = vec![
        menu_button(row(parts))
            .on_press_maybe((!coming || several).then_some(message))
            .into(),
    ];
    if several && open {
        items.extend(interface::profiles(radio, &network.saved, busy));
    }
    if let Some(form) = app
        .join
        .as_ref()
        .filter(|form| form.is_for(&radio.device, network))
    {
        items.push(secrets::join(form));
    }
    items
}
