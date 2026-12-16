//! Following NetworkManager without asking it again and again.

mod support;

use std::time::Duration;

use cosmic_network_core::{DeviceState, Overview, Status};
use support::{
    ACCESS_POINT, ADAPTER, Bus, DEVICE, IP4, NM_PATH, Nm, PROFILE, bluez, device, object, objects,
    profile, until, values,
};

const POINT: &str = "/org/freedesktop/NetworkManager/AccessPoint/1";

#[tokio::test]
async fn the_first_snapshot_has_everything() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.wired("eth0", 30).await;
    nm.wifi("wlan0", "Lab").await;
    nm.profile("Office", "802-3-ethernet", Vec::new()).await;
    nm.vpn("Lab", "1").await;
    let mut watch = bus.client().await.watch().await.unwrap();

    let snapshot = watch.next().await.unwrap();
    assert!(snapshot.running && snapshot.wifi_enabled && !snapshot.wwan_enabled);
    assert_eq!(snapshot.bluetooth_enabled, None);
    assert_eq!(snapshot.devices.len(), 2);
    assert_eq!(snapshot.devices[0].speed_mbps, 1000);
    assert_eq!(snapshot.devices[1].speed_mbps, 866);
    assert_eq!(snapshot.devices[1].access_points[0].ssid.to_string(), "Lab");
    let names: Vec<_> = snapshot.profiles.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Lab", "Office"]);
}

#[tokio::test]
async fn signals_keep_it_current_without_a_call() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.wired("eth0", 20).await;
    nm.wifi("wlan0", "Lab").await;
    nm.profile("Office", "802-3-ethernet", Vec::new()).await;
    let mut watch = bus.client().await.watch().await.unwrap();
    watch.next().await.unwrap();
    nm.service.forget_calls().await;

    for strength in [40_u8, 50, 60] {
        nm.service
            .set(POINT, ACCESS_POINT, values([("Strength", strength.into())]))
            .await;
    }
    let snapshot = until(&mut watch, |snapshot| {
        snapshot.devices[1].access_points[0].strength == 60
    })
    .await;
    assert_eq!(snapshot.devices[0].state, DeviceState::Unavailable);

    // The cable goes in and the profile comes up with an address.
    nm.service
        .add(
            "/org/freedesktop/NetworkManager/IP4Config/1",
            [(
                IP4,
                values([
                    (
                        "AddressData",
                        vec![values([("address", "192.168.7.2".into())])].into(),
                    ),
                    ("Gateway", "192.168.7.1".into()),
                    (
                        "NameserverData",
                        vec![values([("address", "192.168.7.1".into())])].into(),
                    ),
                ]),
            )],
        )
        .await;
    let active = nm.active(&profile("Office"), &device("eth0")).await;
    nm.service
        .set(
            &active,
            support::ACTIVE,
            values([(
                "Ip4Config",
                object("/org/freedesktop/NetworkManager/IP4Config/1"),
            )]),
        )
        .await;
    nm.up(&active, &device("eth0")).await;
    nm.service
        .set(
            NM_PATH,
            support::NM,
            values([("PrimaryConnection", object(&active))]),
        )
        .await;
    let snapshot = until(&mut watch, |snapshot| snapshot.primary.is_some()).await;
    let overview = Overview::new(&snapshot);
    let wired = overview.interface(&device("eth0")).unwrap();
    assert_eq!(wired.status, Status::Connected);
    assert_eq!(wired.addresses.ip4, ["192.168.7.2"]);
    assert_eq!(wired.addresses.gateway.as_deref(), Some("192.168.7.1"));
    assert_eq!(wired.addresses.dns, ["192.168.7.1"]);
    assert!(wired.primary && wired.profiles[0].active);

    nm.end(&active, 2).await;
    until(&mut watch, |snapshot| snapshot.active.is_empty()).await;
    assert_eq!(nm.service.calls().await, Vec::<String>::new());
}

#[tokio::test]
async fn a_changed_profile_is_read_again_and_no_other() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.profile("Office", "802-3-ethernet", Vec::new()).await;
    nm.profile("Home", "802-3-ethernet", Vec::new()).await;
    let mut watch = bus.client().await.watch().await.unwrap();
    watch.next().await.unwrap();
    nm.service.forget_calls().await;

    nm.rename("Office", "Desk").await;
    until(&mut watch, |snapshot| {
        snapshot.profiles.iter().any(|p| p.name == "Desk")
    })
    .await;
    assert_eq!(
        nm.service.calls().await,
        [format!("GetSettings {}", profile("Office"))]
    );

    nm.profile("New", "802-3-ethernet", Vec::new()).await;
    until(&mut watch, |snapshot| snapshot.profiles.len() == 3).await;
    nm.service.remove(&profile("New")).await;
    until(&mut watch, |snapshot| snapshot.profiles.len() == 2).await;
}

#[tokio::test]
async fn a_profile_of_another_user_is_left_out() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.profile("Office", "802-3-ethernet", Vec::new()).await;
    nm.service
        .add(&profile("theirs"), [(PROFILE, values([]))])
        .await;
    let mut watch = bus.client().await.watch().await.unwrap();
    let snapshot = watch.next().await.unwrap();
    assert!(snapshot.running);
    assert_eq!(snapshot.profiles.len(), 1);
}

#[tokio::test]
async fn it_survives_a_restart_of_networkmanager() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.wired("eth0", 30).await;
    let mut watch = bus.client().await.watch().await.unwrap();
    assert!(watch.next().await.unwrap().running);

    nm.service.stop().await;
    let gone = until(&mut watch, |snapshot| !snapshot.running).await;
    assert!(gone.devices.is_empty());

    nm.wired("eth1", 30).await;
    nm.service.start_again().await;
    let back = until(&mut watch, |snapshot| snapshot.running).await;
    assert_eq!(back.devices.len(), 2);
}

#[tokio::test]
async fn without_networkmanager_it_says_so() {
    let bus = Bus::start().await;
    let mut watch = bus.client().await.watch().await.unwrap();
    assert!(!watch.next().await.unwrap().running);
}

#[tokio::test]
async fn only_networkmanager_is_believed() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.wired("eth0", 30).await;
    let client = bus.client().await;
    let mut watch = client.watch().await.unwrap();
    watch.next().await.unwrap();

    let stranger = bus.connect().await;
    stranger
        .emit_signal(
            None::<&str>,
            device("eth0").as_str(),
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(
                DEVICE,
                values([("State", 100_u32.into())]),
                Vec::<String>::new(),
            ),
        )
        .await
        .unwrap();
    let next = tokio::time::timeout(Duration::from_millis(300), watch.next()).await;
    assert!(next.is_err());
}

#[tokio::test]
async fn bluetooth_counts_for_airplane_mode() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.wifi("wlan0", "Lab").await;
    let adapter = bluez(&bus, true).await;
    let mut watch = bus.client().await.watch().await.unwrap();
    assert_eq!(watch.next().await.unwrap().bluetooth_enabled, Some(true));

    adapter
        .set(
            "/org/bluez/hci0",
            ADAPTER,
            values([("Powered", false.into())]),
        )
        .await;
    let snapshot = until(&mut watch, |snapshot| {
        snapshot.bluetooth_enabled == Some(false)
    })
    .await;
    assert!(!Overview::new(&snapshot).airplane);
}

#[tokio::test]
async fn the_profiles_that_would_come_up_are_marked() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.wired("eth0", 30).await;
    nm.profile("Office", "802-3-ethernet", Vec::new()).await;
    let mut watch = bus.client().await.watch().await.unwrap();
    let usable = |snapshot: &cosmic_network_core::Snapshot| {
        Overview::new(snapshot).interfaces[0].profiles[0].usable
    };
    assert!(!usable(&watch.next().await.unwrap()));
    nm.service
        .set(
            &device("eth0"),
            DEVICE,
            values([("AvailableConnections", objects(&[&profile("Office")]))]),
        )
        .await;
    until(&mut watch, usable).await;
}
