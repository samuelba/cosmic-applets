//! Which icons the panel shows: one for each kind of connection that is up.

use std::collections::BTreeMap;

use crate::overview::{Interface, InterfaceKind, Overview, Status};
use crate::snapshot::Connectivity;

/// How a connection is doing, from worst to best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Link {
    Connecting,
    /// Connected, but the internet cannot be reached through it.
    NoInternet,
    Up,
}

/// The Wi-Fi signal, as the icon themes draw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Weak,
    Ok,
    Good,
    Excellent,
}

impl From<u8> for Signal {
    fn from(strength: u8) -> Self {
        match strength {
            0..25 => Self::Weak,
            25..50 => Self::Ok,
            50..75 => Self::Good,
            _ => Self::Excellent,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Wired(Link),
    Wifi(Signal, Link),
    Vpn(Link),
    Airplane,
    Disconnected,
}

fn link(overview: &Overview, status: Status, primary: bool) -> Option<Link> {
    match status {
        Status::Connecting => Some(Link::Connecting),
        Status::Connected
            if primary
                && matches!(
                    overview.connectivity,
                    Connectivity::None | Connectivity::Portal | Connectivity::Limited
                ) =>
        {
            Some(Link::NoInternet)
        }
        Status::Connected => Some(Link::Up),
        _ => None,
    }
}

fn best(overview: &Overview, kind: InterfaceKind) -> Option<(Link, &Interface)> {
    overview
        .interfaces
        .iter()
        .filter(|interface| interface.kind == kind)
        .filter_map(|interface| {
            link(overview, interface.status, interface.primary).map(|link| (link, interface))
        })
        .max_by_key(|(link, interface)| (*link, interface.strength))
}

/// The panel's icons, in order. Never empty.
pub fn glyphs(overview: &Overview) -> Vec<Glyph> {
    let wired = best(overview, InterfaceKind::Wired).map(|(link, _)| Glyph::Wired(link));
    let wifi = best(overview, InterfaceKind::Wifi).map(|(link, interface)| {
        Glyph::Wifi(Signal::from(interface.strength.unwrap_or_default()), link)
    });
    let vpn = overview
        .vpns
        .iter()
        .filter_map(|vpn| link(overview, vpn.status, vpn.primary))
        .max()
        .map(Glyph::Vpn);
    let glyphs: Vec<Glyph> = [wired, wifi, vpn].into_iter().flatten().collect();
    if !glyphs.is_empty() {
        return glyphs;
    }
    vec![if overview.airplane {
        Glyph::Airplane
    } else {
        Glyph::Disconnected
    }]
}

/// The name of the Wi-Fi network that the panel's Wi-Fi icon stands for.
pub fn wifi_name(overview: &Overview) -> Option<&str> {
    best(overview, InterfaceKind::Wifi).and_then(|(_, interface)| interface.connection.as_deref())
}

/// One line for each connection that is up, with its address. An interface without a
/// connection name goes by its label from `labels`, keyed by interface name, or else its own name.
pub fn tooltip(overview: &Overview, labels: &BTreeMap<String, String>) -> String {
    let interfaces = overview.interfaces.iter().map(|interface| {
        (
            interface.status,
            interface
                .connection
                .as_ref()
                .or_else(|| labels.get(&interface.name))
                .unwrap_or(&interface.name),
            &interface.addresses,
        )
    });
    let vpns = overview
        .vpns
        .iter()
        .map(|vpn| (vpn.status, &vpn.name, &vpn.addresses));
    let lines: Vec<String> = interfaces
        .chain(vpns)
        .filter(|(status, ..)| status.is_on())
        .map(|(status, name, addresses)| {
            let detail = match (status, addresses.ip4.first().or(addresses.ip6.first())) {
                (Status::Connected, Some(address)) => address,
                _ => status.label(),
            };
            format!("{name}: {detail}")
        })
        .collect();
    if !lines.is_empty() {
        lines.join("\n")
    } else if !overview.running {
        "NetworkManager is not running".to_owned()
    } else if overview.airplane {
        "Airplane mode".to_owned()
    } else {
        "Not connected".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overview::Vpn;
    use crate::snapshot::Addresses;

    fn interface(kind: InterfaceKind, status: Status) -> Interface {
        Interface {
            device: "/d".into(),
            name: "eth0".into(),
            kind,
            physical: true,
            status,
            connection: Some("Office".into()),
            profiles: Vec::new(),
            networks: Vec::new(),
            speed_mbps: 0,
            strength: (kind == InterfaceKind::Wifi).then_some(60),
            hw_address: String::new(),
            addresses: Addresses {
                ip4: vec!["10.0.0.2".into()],
                ..Addresses::default()
            },
            primary: false,
        }
    }

    fn vpn(status: Status) -> Vpn {
        Vpn {
            profile: "/p".into(),
            uuid: "u".into(),
            name: "Lab".into(),
            status,
            active: None,
            addresses: Addresses::default(),
            primary: false,
        }
    }

    fn overview(interfaces: Vec<Interface>, vpns: Vec<Vpn>) -> Overview {
        Overview {
            running: true,
            connectivity: Connectivity::Full,
            interfaces,
            vpns,
            ..Overview::default()
        }
    }

    #[test]
    fn there_is_one_icon_for_each_kind_that_is_up() {
        let all = overview(
            vec![
                interface(InterfaceKind::Wired, Status::Connected),
                interface(InterfaceKind::Wired, Status::Unplugged),
                interface(InterfaceKind::Wifi, Status::Connected),
            ],
            vec![vpn(Status::Connected), vpn(Status::Disconnected)],
        );
        assert_eq!(
            glyphs(&all),
            [
                Glyph::Wired(Link::Up),
                Glyph::Wifi(Signal::Good, Link::Up),
                Glyph::Vpn(Link::Up)
            ]
        );
        let wifi = overview(
            vec![
                interface(InterfaceKind::Wired, Status::Unplugged),
                interface(InterfaceKind::Wifi, Status::Connected),
            ],
            vec![vpn(Status::Disconnected)],
        );
        assert_eq!(glyphs(&wifi), [Glyph::Wifi(Signal::Good, Link::Up)]);
    }

    #[test]
    fn the_wifi_name_is_that_of_the_network_in_the_icon() {
        let mut two = overview(
            vec![
                interface(InterfaceKind::Wired, Status::Connected),
                interface(InterfaceKind::Wifi, Status::Connecting),
                interface(InterfaceKind::Wifi, Status::Connected),
            ],
            Vec::new(),
        );
        two.interfaces[1].connection = Some("Cafe".into());
        two.interfaces[2].connection = Some("Home".into());
        assert_eq!(wifi_name(&two), Some("Home"));
        two.interfaces.truncate(2);
        assert_eq!(wifi_name(&two), Some("Cafe"));
        two.interfaces[1].status = Status::Disconnected;
        assert_eq!(wifi_name(&two), None);
    }

    #[test]
    fn nothing_up_still_shows_an_icon() {
        let mut none = overview(Vec::new(), Vec::new());
        assert_eq!(glyphs(&none), [Glyph::Disconnected]);
        assert_eq!(tooltip(&none, &BTreeMap::new()), "Not connected");
        none.airplane = true;
        assert_eq!(glyphs(&none), [Glyph::Airplane]);
        assert_eq!(tooltip(&none, &BTreeMap::new()), "Airplane mode");
        none.running = false;
        assert_eq!(
            tooltip(&none, &BTreeMap::new()),
            "NetworkManager is not running"
        );
    }

    #[test]
    fn only_the_connection_with_the_default_route_lacks_internet() {
        let mut limited = overview(
            vec![
                interface(InterfaceKind::Wired, Status::Connected),
                interface(InterfaceKind::Wifi, Status::Connected),
            ],
            Vec::new(),
        );
        limited.connectivity = Connectivity::Portal;
        limited.interfaces[1].primary = true;
        assert_eq!(
            glyphs(&limited),
            [
                Glyph::Wired(Link::Up),
                Glyph::Wifi(Signal::Good, Link::NoInternet)
            ]
        );
    }

    #[test]
    fn a_working_connection_hides_one_that_is_starting() {
        let mut two = overview(
            vec![
                interface(InterfaceKind::Wired, Status::Connecting),
                interface(InterfaceKind::Wired, Status::Connected),
            ],
            vec![vpn(Status::Connecting)],
        );
        assert_eq!(
            glyphs(&two),
            [Glyph::Wired(Link::Up), Glyph::Vpn(Link::Connecting)]
        );
        assert_eq!(
            tooltip(&two, &BTreeMap::new()),
            "Office: Connecting…\nOffice: 10.0.0.2\nLab: Connecting…"
        );
        two.interfaces.truncate(1);
        assert_eq!(glyphs(&two)[0], Glyph::Wired(Link::Connecting));
    }

    #[test]
    fn an_interface_without_a_connection_name_goes_by_its_label() {
        let mut one = overview(
            vec![interface(InterfaceKind::Wired, Status::Connected)],
            Vec::new(),
        );
        one.interfaces[0].connection = None;
        assert_eq!(tooltip(&one, &BTreeMap::new()), "eth0: 10.0.0.2");
        let labels = BTreeMap::from([("eth0".to_owned(), "Dock".to_owned())]);
        assert_eq!(tooltip(&one, &labels), "Dock: 10.0.0.2");
        one.interfaces[0].connection = Some("Office".into());
        assert_eq!(tooltip(&one, &labels), "Office: 10.0.0.2");
    }

    #[test]
    fn signals_have_four_steps() {
        assert_eq!(Signal::from(0), Signal::Weak);
        assert_eq!(Signal::from(25), Signal::Ok);
        assert_eq!(Signal::from(74), Signal::Good);
        assert_eq!(Signal::from(100), Signal::Excellent);
    }
}
