//! An interface: what is up on it, and the profiles to switch it to.

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, icon, text, text_input, toggler};
use cosmic_network_core::{Choice, Interface, InterfaceKind, Status, is_link_local, speed_text};

use super::{
    El, INDENT, arrow, caption_line, choice, column_filled, connection_icon, indented, named_icon,
    notice, row, two_lines,
};
use crate::app::{App, Busy, Fold, Message, Target, Work};
use crate::icons;

/// The longest value that fits beside its label.
const BESIDE_LABEL: usize = 26;

/// The name of what is up, or else the interface's label, or else its own name.
fn title(interface: &Interface, label: Option<&str>) -> String {
    interface
        .connection
        .as_deref()
        .or(label)
        .unwrap_or(&interface.name)
        .to_owned()
}

/// What was asked for counts already, before NetworkManager starts with it.
fn shown_status(interface: &Interface, busy: Option<&Busy>) -> Status {
    match (interface.status, busy.map(|busy| &busy.work)) {
        (Status::Connected | Status::Connecting, Some(Work::TurnOff)) => Status::Disconnecting,
        (Status::Connected | Status::Disconnected, Some(Work::Connect(_) | Work::TurnOn)) => {
            Status::Connecting
        }
        (status, _) => status,
    }
}

/// The interface's own name is here whenever the title is something else.
fn detail(interface: &Interface, label: Option<&str>, status: Status) -> String {
    let address = interface
        .addresses
        .ip4
        .first()
        .or(interface.addresses.ip6.first());
    let state = match (status, address) {
        (Status::Connected, Some(address)) => address.clone(),
        _ => status.label().to_owned(),
    };
    let connected = interface.connection.is_some();
    let name = (connected || label.is_some()).then(|| interface.name.clone());
    let label = label.filter(|_| connected).map(str::to_owned);
    [label, name, Some(state)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn icon_name(interface: &Interface) -> &'static str {
    match (interface.kind, interface.status) {
        (InterfaceKind::Wired, Status::Connected) => "network-wired-symbolic",
        (InterfaceKind::Wired, Status::Connecting) => "network-wired-acquiring-symbolic",
        (InterfaceKind::Wired, _) => "network-wired-disconnected-symbolic",
        (InterfaceKind::Wifi, Status::Connecting) => "network-wireless-acquiring-symbolic",
        (InterfaceKind::Wifi, _) => interface
            .strength
            .map_or("network-wireless-disconnected-symbolic", icons::signal),
    }
}

/// The profiles to choose from. A Wi-Fi interface offers those of the network in use; the
/// other networks have their own rows.
fn offered(interface: &Interface) -> &[Choice] {
    match interface.kind {
        InterfaceKind::Wired => &interface.profiles,
        InterfaceKind::Wifi => interface
            .networks
            .iter()
            .find(|network| network.active)
            .map_or(&[], |network| &network.saved),
    }
}

/// What the switch of a wired interface does now, or `None` while it can do nothing.
fn switched(interface: &Interface, status: Status) -> Option<Message> {
    let device = interface.device.clone();
    match status {
        status if status.is_on() => Some(Message::Disconnect(device)),
        Status::Disconnected if interface.profiles.iter().any(|profile| profile.usable) => {
            Some(Message::Connect(device))
        }
        _ => None,
    }
}

/// Wi-Fi has its own switch, and without a cable there is nothing to switch.
fn has_switch(interface: &Interface) -> bool {
    interface.kind == InterfaceKind::Wired
        && interface.physical
        && !matches!(interface.status, Status::Unplugged | Status::Unavailable)
}

/// Turns the interface off, and on again.
fn switch_row(interface: &Interface, status: Status) -> El<'static> {
    let message = switched(interface, status);
    padded_control(row(vec![
        widget::space::horizontal().width(INDENT - 8.0).into(),
        text::body("Connected").width(Length::Fill).into(),
        toggler(status.is_on())
            .on_toggle_maybe(message.map(|message| move |_| message.clone()))
            .into(),
    ]))
    .into()
}

pub(super) fn rows<'a>(app: &'a App, interface: &'a Interface) -> Vec<El<'a>> {
    let target = Target::Device(interface.device.clone());
    let fold = Fold::Interface(interface.device.clone());
    let open = app.open.contains(&fold);
    let busy = app.busy.get(&target);
    let status = shown_status(interface, busy);
    let label = app.config.label(&interface.name);
    let mut items = vec![
        menu_button(row(vec![
            connection_icon(icon::from_name(icon_name(interface)).handle(), status),
            two_lines(title(interface, label), detail(interface, label, status)),
            text::caption(speed_text(interface.speed_mbps).unwrap_or_default()).into(),
            arrow(open),
        ]))
        .on_press(Message::Toggle(fold))
        .into(),
    ];
    items.extend(notice(app, &target));
    if !open {
        return items;
    }
    if has_switch(interface) {
        items.push(switch_row(interface, status));
    }
    items.extend(profiles(interface, offered(interface), busy));
    if interface.profiles.is_empty() {
        items.push(indented(caption_line(
            "No profile fits this interface. Add one in the settings.",
        )));
    }
    if interface.status.is_on() && !has_switch(interface) {
        items.push(choice(
            icon::from_name("window-close-symbolic").size(16).handle(),
            "Disconnect".to_owned(),
            None,
            false,
            Some(Message::Disconnect(interface.device.clone())),
        ));
    }
    items.push(label_row(app, interface));
    items.extend(details(interface));
    items
}

/// Where the interface gets a name of the user's own. Enter keeps it; so does folding it.
fn label_row<'a>(app: &'a App, interface: &'a Interface) -> El<'a> {
    let name = interface.name.clone();
    let typed = app
        .label_drafts
        .get(&interface.name)
        .map(String::as_str)
        .or_else(|| app.config.label(&interface.name))
        .unwrap_or_default();
    padded_control(row(vec![
        widget::space::horizontal().width(INDENT - 8.0).into(),
        text::body("Label").into(),
        text_input::text_input(interface.name.as_str(), typed)
            .on_input(move |text| Message::LabelInput(name.clone(), text))
            .on_submit(|_| Message::SaveLabel(interface.name.clone()))
            .width(Length::Fill)
            .into(),
    ]))
    .into()
}

/// The profiles with a check mark on the active one. A click switches to another.
pub(super) fn profiles<'a>(
    interface: &'a Interface,
    choices: &'a [Choice],
    busy: Option<&Busy>,
) -> Vec<El<'a>> {
    choices
        .iter()
        .map(|profile| {
            let coming = busy.is_some_and(|busy| busy.connects(&profile.uuid))
                || profile.active && interface.status == Status::Connecting;
            let chosen = profile.active && interface.status == Status::Connected;
            let detail = if coming {
                Some("Connecting…")
            } else if !profile.usable && !profile.active && interface.status != Status::Unplugged {
                Some("Not available")
            } else {
                None
            };
            let possible = profile.usable && !chosen && !coming;
            choice(
                icons::profile(),
                profile.name.clone(),
                detail,
                chosen && !coming,
                possible.then(|| Message::Switch {
                    device: interface.device.clone(),
                    profile: profile.profile.clone(),
                    uuid: profile.uuid.clone(),
                }),
            )
        })
        .collect()
}

fn details(interface: &Interface) -> Vec<El<'_>> {
    let addresses = &interface.addresses;
    let all = |label: &'static str, values: &[String]| {
        values
            .iter()
            .map(|value| (label, value.clone()))
            .collect::<Vec<_>>()
    };
    let ip6 = addresses.useful_ip6().into_iter().map(|address| {
        let label = if is_link_local(address) {
            "IPv6 (link-local)"
        } else {
            "IPv6 address"
        };
        (label, address.to_owned())
    });
    let hardware = (!interface.hw_address.is_empty()).then(|| interface.hw_address.clone());
    [
        vec![("Interface", interface.name.clone())],
        all("IPv4 address", &addresses.ip4),
        ip6.collect(),
        all("Gateway", addresses.gateway.as_slice()),
        all("DNS server", &addresses.dns),
        all("Hardware address", hardware.as_slice()),
    ]
    .concat()
    .into_iter()
    .map(|(label, value)| detail_row(label, value))
    .collect()
}

/// A value to copy. A long one gets a line of its own under its label.
fn detail_row(label: &'static str, value: String) -> El<'static> {
    let mut parts: Vec<El<'static>> = vec![widget::space::horizontal().width(INDENT - 8.0).into()];
    let shown = text::caption(value.clone())
        .width(Length::Fill)
        .wrapping(Wrapping::WordOrGlyph);
    if value.len() > BESIDE_LABEL {
        parts.push(column_filled(vec![
            text::caption(label).into(),
            shown.into(),
        ]));
    } else {
        parts.push(text::caption(label).into());
        parts.push(shown.align_x(Alignment::End).into());
    }
    parts.push(named_icon("edit-copy-symbolic"));
    menu_button(row(parts))
        .on_press(Message::Copy(value))
        .into()
}

#[cfg(test)]
mod tests {
    use cosmic_network_core::Addresses;

    use super::*;

    fn interface(status: Status, connection: Option<&str>) -> Interface {
        Interface {
            device: "/d".into(),
            name: "eth0".into(),
            kind: InterfaceKind::Wired,
            physical: true,
            status,
            connection: connection.map(str::to_owned),
            profiles: Vec::new(),
            networks: Vec::new(),
            speed_mbps: 0,
            strength: None,
            hw_address: String::new(),
            addresses: Addresses {
                ip4: vec!["192.168.7.2".into()],
                ..Addresses::default()
            },
            primary: false,
        }
    }

    #[test]
    fn a_connected_interface_shows_its_profile_first() {
        let office = interface(Status::Connected, Some("Office"));
        assert_eq!(title(&office, None), "Office");
        assert_eq!(
            detail(&office, None, Status::Connected),
            "eth0 · 192.168.7.2"
        );
        assert_eq!(
            detail(&office, None, Status::Connecting),
            "eth0 · Connecting…"
        );
    }

    #[test]
    fn an_interface_without_a_connection_shows_its_name_once() {
        let unplugged = interface(Status::Unplugged, None);
        assert_eq!(title(&unplugged, None), "eth0");
        assert_eq!(
            detail(&unplugged, None, Status::Unplugged),
            "Cable unplugged"
        );
        assert_eq!(icon_name(&unplugged), "network-wired-disconnected-symbolic");
    }

    #[test]
    fn a_label_takes_the_names_place_and_the_name_stays_beside_it() {
        let office = interface(Status::Connected, Some("Office"));
        let dock = Some("Dock");
        assert_eq!(title(&office, dock), "Office");
        assert_eq!(
            detail(&office, dock, Status::Connected),
            "Dock · eth0 · 192.168.7.2"
        );
        let unplugged = interface(Status::Unplugged, None);
        assert_eq!(title(&unplugged, dock), "Dock");
        assert_eq!(
            detail(&unplugged, dock, Status::Unplugged),
            "eth0 · Cable unplugged"
        );
    }

    fn busy(work: Work) -> Busy {
        Busy { run: 1, work }
    }

    #[test]
    fn what_was_asked_for_shows_at_once() {
        let on = interface(Status::Connected, Some("Office"));
        let off = interface(Status::Disconnected, None);
        let turn_off = busy(Work::TurnOff);
        assert_eq!(shown_status(&on, Some(&turn_off)), Status::Disconnecting);
        assert_eq!(shown_status(&off, Some(&turn_off)), Status::Disconnected);
        for work in [Work::TurnOn, Work::Connect("uuid".into())] {
            assert_eq!(shown_status(&off, Some(&busy(work))), Status::Connecting);
        }
        assert_eq!(shown_status(&on, None), Status::Connected);
    }

    #[test]
    fn the_switch_turns_a_wired_interface_off_and_on() {
        let mut eth0 = interface(Status::Disconnected, None);
        assert!(has_switch(&eth0));
        assert!(switched(&eth0, Status::Disconnected).is_none());
        eth0.profiles.push(Choice {
            profile: "/p".into(),
            uuid: "uuid".into(),
            name: "Office".into(),
            active: false,
            usable: true,
        });
        let on = switched(&eth0, Status::Disconnected);
        assert!(matches!(on, Some(Message::Connect(device)) if device == "/d"));
        for status in [Status::Connecting, Status::Connected] {
            let off = switched(&eth0, status);
            assert!(matches!(off, Some(Message::Disconnect(device)) if device == "/d"));
        }
        assert!(switched(&eth0, Status::Disconnecting).is_none());
    }

    #[test]
    fn only_a_plugged_in_port_has_a_switch() {
        let bridge = Interface {
            physical: false,
            ..interface(Status::Connected, Some("br0"))
        };
        let wifi = Interface {
            kind: InterfaceKind::Wifi,
            ..interface(Status::Connected, Some("Cafe"))
        };
        assert!(!has_switch(&bridge) && !has_switch(&wifi));
        assert!(!has_switch(&interface(Status::Unplugged, None)));
    }
}
