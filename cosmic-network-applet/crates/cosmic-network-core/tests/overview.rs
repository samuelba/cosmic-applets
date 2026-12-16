//! What the popup makes of machines like real ones.

use cosmic_network_core::{
    AccessPoint, Active, ActiveState, Addresses, Connectivity, Device, DeviceKind, DeviceState,
    InterfaceKind, KeyKind, Overview, Profile, ProfileKind, Security, Snapshot, Ssid, Status, fits,
};

fn ethernet(interface: &str, state: DeviceState) -> Device {
    Device {
        path: format!("/dev/{interface}"),
        interface: interface.into(),
        kind: DeviceKind::Ethernet,
        state,
        hw_address: "AA:00:00:00:00:01".into(),
        carrier: Some(state != DeviceState::Unavailable),
        ..Device::default()
    }
}

fn profile(name: &str, kind: ProfileKind) -> Profile {
    Profile {
        path: format!("/set/{name}"),
        uuid: format!("uuid-{name}"),
        name: name.into(),
        kind,
        ..Profile::default()
    }
}

fn active(name: &str, kind: ProfileKind, devices: &[&str]) -> Active {
    Active {
        path: format!("/act/{name}"),
        uuid: format!("uuid-{name}"),
        name: name.into(),
        kind,
        state: ActiveState::Activated,
        profile: format!("/set/{name}"),
        devices: devices.iter().map(|name| format!("/dev/{name}")).collect(),
        ..Active::default()
    }
}

fn point(ssid: &str, bssid: &str, strength: u8, security: Security) -> AccessPoint {
    AccessPoint {
        path: format!("/ap/{bssid}"),
        ssid: Ssid::from(ssid),
        bssid: bssid.into(),
        strength,
        security,
    }
}

fn wifi_profile(name: &str, ssid: &str, key_kind: KeyKind) -> Profile {
    Profile {
        ssid: Some(Ssid::from(ssid)),
        key_kind,
        ..profile(name, ProfileKind::Wifi)
    }
}

fn names(choices: &[cosmic_network_core::Choice]) -> Vec<&str> {
    choices.iter().map(|choice| choice.name.as_str()).collect()
}

/// An adapter with three profiles of its own, as in the settings, next to another interface.
fn workbench() -> Snapshot {
    let mut adapter = ethernet("enp128s20f0u10", DeviceState::Connected);
    adapter.active = Some("/act/Zoom Camera".into());
    adapter.available = vec![
        "/set/Hertzinno".into(),
        "/set/Zoom Camera".into(),
        "/set/zoom initial".into(),
    ];
    let bound = |name: &str| Profile {
        interface: Some("enp128s20f0u10".into()),
        mac_address: Some("aa:00:00:00:00:01".into()),
        ..profile(name, ProfileKind::Ethernet)
    };
    Snapshot {
        running: true,
        devices: vec![ethernet("enp131s0", DeviceState::Disconnected), adapter],
        active: vec![active(
            "Zoom Camera",
            ProfileKind::Ethernet,
            &["enp128s20f0u10"],
        )],
        profiles: vec![
            bound("zoom initial"),
            bound("Zoom Camera"),
            bound("Hertzinno"),
            profile("Anywhere", ProfileKind::Ethernet),
        ],
        ..Snapshot::default()
    }
}

#[test]
fn an_interface_lists_the_profiles_that_fit_it() {
    let overview = Overview::new(&workbench());
    let adapter = overview.interface("/dev/enp128s20f0u10").unwrap();
    assert_eq!(
        names(&adapter.profiles),
        ["Anywhere", "Hertzinno", "Zoom Camera", "zoom initial"]
    );
    let chosen: Vec<bool> = adapter
        .profiles
        .iter()
        .map(|choice| choice.active)
        .collect();
    assert_eq!(chosen, [false, false, true, false]);
    assert!(!adapter.profiles[0].usable && adapter.profiles[1].usable);
    assert_eq!(adapter.connection.as_deref(), Some("Zoom Camera"));

    let other = overview.interface("/dev/enp131s0").unwrap();
    assert_eq!(names(&other.profiles), ["Anywhere"]);
    assert_eq!(other.status, Status::Disconnected);
}

#[test]
fn an_unplugged_interface_still_lists_its_profiles() {
    let mut snapshot = workbench();
    snapshot.devices[1] = ethernet("enp128s20f0u10", DeviceState::Unavailable);
    snapshot.active.clear();
    let overview = Overview::new(&snapshot);
    let adapter = overview.interface("/dev/enp128s20f0u10").unwrap();
    assert_eq!(adapter.status, Status::Unplugged);
    assert_eq!(adapter.profiles.len(), 4);
    assert!(
        adapter
            .profiles
            .iter()
            .all(|choice| !choice.usable && !choice.active)
    );
}

#[test]
fn a_profile_fits_by_type_name_and_hardware() {
    let device = Device {
        permanent_hw_address: "BB:00:00:00:00:02".into(),
        ..ethernet("eth0", DeviceState::Disconnected)
    };
    let any = profile("any", ProfileKind::Ethernet);
    assert!(fits(&any, &device));
    assert!(!fits(&profile("wifi", ProfileKind::Wifi), &device));
    assert!(!fits(&profile("vpn", ProfileKind::Vpn), &device));
    let with = |change: fn(&mut Profile)| {
        let mut profile = any.clone();
        change(&mut profile);
        fits(&profile, &device)
    };
    assert!(with(|profile| profile.interface = Some("eth0".into())));
    assert!(!with(|profile| profile.interface = Some("eth1".into())));
    // A changed address does not hide the hardware.
    assert!(with(
        |profile| profile.mac_address = Some("bb:00:00:00:00:02".into())
    ));
    assert!(!with(
        |profile| profile.mac_address = Some("AA:00:00:00:00:01".into())
    ));
    assert!(!with(
        |profile| profile.mac_denylist = vec!["BB:00:00:00:00:02".into()]
    ));
}

#[test]
fn container_interfaces_stay_out_and_an_uplink_bridge_counts_as_wired() {
    let bridge = |name: &str| Device {
        kind: DeviceKind::Bridge,
        active: Some(format!("/act/{name}")),
        ..ethernet(name, DeviceState::Connected)
    };
    let mut uplink = active("br0", ProfileKind::Other, &["br0"]);
    uplink.addresses.gateway = Some("192.168.1.1".into());
    let snapshot = Snapshot {
        devices: vec![
            Device {
                kind: DeviceKind::Other,
                ..ethernet("veth1", DeviceState::Connected)
            },
            ethernet("eth9", DeviceState::Unmanaged),
            bridge("docker0"),
            bridge("br0"),
        ],
        active: vec![
            active("docker0", ProfileKind::Other, &["docker0"]),
            uplink,
            Active {
                external: true,
                ..active("tailscale0", ProfileKind::Other, &["tailscale0"])
            },
        ],
        ..Snapshot::default()
    };
    let overview = Overview::new(&snapshot);
    assert_eq!(overview.interfaces.len(), 1);
    assert_eq!(overview.interfaces[0].name, "br0");
    assert_eq!(overview.interfaces[0].kind, InterfaceKind::Wired);
    assert!(!overview.interfaces[0].physical);
    assert!(overview.vpns.is_empty());
}

fn cafe() -> Snapshot {
    let radio = Device {
        path: "/dev/wlan0".into(),
        interface: "wlan0".into(),
        kind: DeviceKind::Wifi,
        state: DeviceState::Connected,
        active: Some("/act/Lab".into()),
        active_access_point: Some("/ap/01".into()),
        available: vec!["/set/Lab".into(), "/set/Lab static".into()],
        access_points: vec![
            point("Lab", "01", 40, Security::Psk),
            point("Lab", "02", 90, Security::Sae),
            point("Lab", "03", 99, Security::Open),
            point("Guest", "04", 80, Security::Open),
            point("Home", "05", 20, Security::Psk),
            point("", "06", 70, Security::Psk),
        ],
        ..Device::default()
    };
    Snapshot {
        running: true,
        wifi_enabled: true,
        devices: vec![radio],
        active: vec![active("Lab", ProfileKind::Wifi, &["wlan0"])],
        profiles: vec![
            wifi_profile("Lab static", "Lab", KeyKind::Password),
            wifi_profile("Lab", "Lab", KeyKind::Password),
            wifi_profile("Home", "Home", KeyKind::Password),
            wifi_profile("Away", "Away", KeyKind::Password),
            // The VPN that carries the network's name.
            Profile {
                uuid: "uuid-vpn".into(),
                path: "/set/vpn".into(),
                ..profile("Lab", ProfileKind::Vpn)
            },
        ],
        ..Snapshot::default()
    }
}

#[test]
fn networks_group_their_access_points_and_list_their_profiles() {
    let overview = Overview::new(&cafe());
    let networks = &overview.interfaces[0].networks;
    let shown: Vec<_> = networks
        .iter()
        .map(|network| {
            (
                network.ssid.to_string(),
                network.strength,
                network.active,
                network.saved.len(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("Lab".to_owned(), 40, true, 2),
            ("Home".to_owned(), 20, false, 1),
            // Someone's open network of the same name gets none of the saved profiles.
            ("Lab".to_owned(), 99, false, 0),
            ("Guest".to_owned(), 80, false, 0),
        ]
    );
    assert_eq!(names(&networks[0].saved), ["Lab", "Lab static"]);
    assert!(networks[0].saved[0].active && !networks[0].saved[1].active);
}

#[test]
fn a_vpn_named_like_the_wifi_is_not_mistaken_for_it() {
    let overview = Overview::new(&cafe());
    assert_eq!(overview.interfaces[0].status, Status::Connected);
    assert_eq!(overview.interfaces[0].connection.as_deref(), Some("Lab"));
    assert_eq!(overview.vpns.len(), 1);
    assert_eq!(
        overview.vpn("uuid-vpn").unwrap().status,
        Status::Disconnected
    );
}

#[test]
fn a_profile_for_one_access_point_needs_it_in_range() {
    let mut snapshot = cafe();
    snapshot.profiles[2].bssid = Some("ff".into());
    let home = |snapshot: &Snapshot| {
        Overview::new(snapshot).interfaces[0]
            .networks
            .iter()
            .find(|network| network.ssid == Ssid::from("Home"))
            .unwrap()
            .saved
            .len()
    };
    assert_eq!(home(&snapshot), 0);
    snapshot.profiles[2].bssid = Some("05".into());
    assert_eq!(home(&snapshot), 1);
}

#[test]
fn vpns_follow_their_active_connection() {
    let mut snapshot = Snapshot {
        profiles: vec![
            profile("work", ProfileKind::Vpn),
            profile("Home", ProfileKind::WireGuard),
        ],
        active: vec![Active {
            state: ActiveState::Activating,
            addresses: Addresses {
                ip4: vec!["10.8.0.2".into()],
                ..Addresses::default()
            },
            ..active("work", ProfileKind::Vpn, &["eth0"])
        }],
        primary: Some("/act/work".into()),
        ..Snapshot::default()
    };
    let status = |snapshot: &Snapshot| {
        let overview = Overview::new(snapshot);
        assert_eq!(overview.vpns[0].name, "Home");
        overview.vpns[1].clone()
    };
    let starting = status(&snapshot);
    assert_eq!(starting.status, Status::Connecting);
    assert_eq!(starting.active.as_deref(), Some("/act/work"));
    assert!(starting.primary);
    snapshot.active[0].state = ActiveState::Activated;
    assert_eq!(status(&snapshot).addresses.ip4, ["10.8.0.2"]);
    assert_eq!(status(&snapshot).status, Status::Connected);
    snapshot.active[0].state = ActiveState::Deactivating;
    assert_eq!(status(&snapshot).status, Status::Disconnecting);
    snapshot.active[0].state = ActiveState::Deactivated;
    assert_eq!(status(&snapshot).status, Status::Disconnected);
    assert_eq!(status(&snapshot).active, None);
}

#[test]
fn airplane_mode_means_every_radio_is_off() {
    let mut snapshot = cafe();
    snapshot.wifi_enabled = false;
    assert!(Overview::new(&snapshot).airplane);
    snapshot.bluetooth_enabled = Some(true);
    assert!(!Overview::new(&snapshot).airplane);
    snapshot.bluetooth_enabled = Some(false);
    assert!(Overview::new(&snapshot).airplane);
    snapshot.wifi_enabled = true;
    assert!(!Overview::new(&snapshot).airplane);
    // A machine without radios is never in airplane mode.
    assert!(!Overview::new(&Snapshot::default()).airplane);
}

#[test]
fn a_captive_portal_gives_the_page_to_sign_in_on() {
    let mut snapshot = Snapshot {
        check_page: Some("http://check.example.com".into()),
        connectivity: Connectivity::Full,
        ..cafe()
    };
    assert_eq!(Overview::new(&snapshot).sign_in, None);
    snapshot.connectivity = Connectivity::Portal;
    assert_eq!(
        Overview::new(&snapshot).sign_in.as_deref(),
        Some("http://check.example.com")
    );
}
