//! Switching profiles, joining networks and turning radios on and off.

mod support;

use std::time::Duration;

use cosmic_network_core::{Error, Radios, Security, Ssid};
use cosmic_network_manager::{Login, NewNetwork};
use support::{Bus, Nm, Outcome, bluez, device, profile};

async fn office(bus: &Bus) -> Nm {
    let nm = Nm::start(bus).await;
    nm.wired("eth0", 100).await;
    nm.profile("Office", "802-3-ethernet", Vec::new()).await;
    nm.profile("Camera", "802-3-ethernet", Vec::new()).await;
    nm
}

fn message(error: &Error) -> String {
    error.to_string()
}

#[tokio::test]
async fn switching_a_profile_activates_it_on_its_interface() {
    let bus = Bus::start().await;
    let nm = office(&bus).await;
    let client = bus.client().await;
    let mut watch = client.watch().await.unwrap();
    client
        .activate(&profile("Camera"), Some(&device("eth0")))
        .await
        .unwrap();
    let snapshot = support::until(&mut watch, |snapshot| !snapshot.active.is_empty()).await;
    assert_eq!(snapshot.active[0].profile, profile("Camera"));
    assert_eq!(snapshot.active[0].devices, [device("eth0")]);
    assert_eq!(
        nm.service
            .calls()
            .await
            .iter()
            .filter(|call| call.starts_with("ActivateConnection"))
            .count(),
        1
    );
}

#[tokio::test]
async fn an_interface_turned_on_gets_the_profile_networkmanager_chooses() {
    let bus = Bus::start().await;
    let nm = office(&bus).await;
    let client = bus.client().await;
    let mut watch = client.watch().await.unwrap();
    client.connect_device(&device("eth0")).await.unwrap();
    let snapshot = support::until(&mut watch, |snapshot| !snapshot.active.is_empty()).await;
    assert_eq!(snapshot.active[0].profile, profile("Camera"));
    assert_eq!(snapshot.active[0].devices, [device("eth0")]);

    *nm.outcome.lock().await = Outcome::Fails(3, Some(15));
    let error = client.connect_device(&device("eth0")).await.unwrap_err();
    assert_eq!(message(&error), "The network gave no IP address.");
}

#[tokio::test]
async fn a_failed_switch_gives_the_devices_reason() {
    let bus = Bus::start().await;
    let nm = office(&bus).await;
    *nm.outcome.lock().await = Outcome::Fails(3, Some(15));
    let error = bus
        .client()
        .await
        .activate(&profile("Camera"), Some(&device("eth0")))
        .await
        .unwrap_err();
    assert_eq!(message(&error), "The network gave no IP address.");
}

#[tokio::test]
async fn choosing_another_profile_meanwhile_is_no_failure() {
    let bus = Bus::start().await;
    let nm = office(&bus).await;
    *nm.outcome.lock().await = Outcome::Fails(3, Some(60));
    let result = bus
        .client()
        .await
        .activate(&profile("Camera"), Some(&device("eth0")))
        .await;
    assert_eq!(result, Err(Error::Replaced));
}

#[tokio::test]
async fn a_vpn_gives_its_own_reason() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.vpn("Work", "0").await;
    *nm.outcome.lock().await = Outcome::Fails(10, None);
    let error = bus
        .client()
        .await
        .activate(&profile("Work"), None)
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Activation { login: true, .. }));
}

#[tokio::test]
async fn refusals_say_who_refused() {
    let bus = Bus::start().await;
    let nm = office(&bus).await;
    let client = bus.client().await;
    let switch = || async {
        client
            .activate(&profile("Camera"), Some(&device("eth0")))
            .await
    };
    *nm.outcome.lock().await = Outcome::Refused("PermissionDenied");
    assert_eq!(switch().await, Err(Error::Denied));
    *nm.outcome.lock().await = Outcome::Refused("UnknownDevice");
    assert_eq!(switch().await, Err(Error::Failed("not allowed".into())));
    nm.service.stop().await;
    assert_eq!(switch().await, Err(Error::NotRunning));
}

#[tokio::test]
async fn it_does_not_wait_for_a_networkmanager_that_is_gone() {
    let bus = Bus::start().await;
    let nm = office(&bus).await;
    *nm.outcome.lock().await = Outcome::Hangs;
    let client = bus.client().await;
    let (camera, eth0) = (profile("Camera"), device("eth0"));
    let (result, ()) = tokio::join!(client.activate(&camera, Some(&eth0)), async {
        support::eventually("the activation starts", || async {
            nm.service
                .calls()
                .await
                .iter()
                .any(|call| call.starts_with("ActivateConnection"))
        })
        .await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        nm.service.stop().await;
    });
    assert_eq!(result, Err(Error::NotRunning));
}

fn cafe() -> NewNetwork {
    NewNetwork {
        device: device("wlan0"),
        access_point: "/org/freedesktop/NetworkManager/AccessPoint/1".into(),
        ssid: Ssid::from("Cafe"),
        security: Security::Psk,
        login: Login::Password("hunter2hunter2".into()),
    }
}

#[tokio::test]
async fn a_new_network_keeps_its_profile_once_it_is_up() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.wifi("wlan0", "Cafe").await;
    bus.client().await.join(&cafe()).await.unwrap();
    assert!(nm.service.has(&profile("Cafe")).await);
}

#[tokio::test]
async fn a_failed_attempt_takes_only_its_own_profile_away() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.wifi("wlan0", "Cafe").await;
    nm.profile("Saved", "802-11-wireless", Vec::new()).await;
    *nm.outcome.lock().await = Outcome::Fails(3, Some(8));
    let client = bus.client().await;

    let error = client.join(&cafe()).await.unwrap_err();
    assert!(matches!(error, Error::Activation { login: true, .. }));
    assert!(!nm.service.has(&profile("Cafe")).await);

    // A saved one stays, however it fails.
    client
        .activate(&profile("Saved"), Some(&device("wlan0")))
        .await
        .unwrap_err();
    assert!(nm.service.has(&profile("Saved")).await);
    let deleted: Vec<_> = nm
        .service
        .calls()
        .await
        .into_iter()
        .filter(|call| call.starts_with("Delete"))
        .collect();
    assert_eq!(deleted, [format!("Delete {}", profile("Cafe"))]);
}

#[tokio::test]
async fn interfaces_and_vpns_go_down_by_their_own_calls() {
    let bus = Bus::start().await;
    let nm = office(&bus).await;
    nm.wifi("wlan0", "Cafe").await;
    nm.vpn("Work", "0").await;
    let active = nm.active(&profile("Work"), &device("eth0")).await;
    let client = bus.client().await;
    client.disconnect(&device("eth0")).await.unwrap();
    client.deactivate(&active).await.unwrap();
    client.scan(&device("wlan0")).await;
    support::eventually("the VPN is down", || async {
        !nm.service.has(&active).await
    })
    .await;
    let calls = nm.service.calls().await;
    for call in [
        format!("Disconnect {}", device("eth0")),
        "DeactivateConnection /org/freedesktop/NetworkManager".to_owned(),
        format!("RequestScan {}", device("wlan0")),
    ] {
        assert!(calls.contains(&call), "{call}");
    }
}

#[tokio::test]
async fn radios_switch_one_by_one() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    nm.wifi("wlan0", "Cafe").await;
    let _adapter = bluez(&bus, true).await;
    let client = bus.client().await;
    let mut watch = client.watch().await.unwrap();
    watch.next().await.unwrap();

    let off = Radios {
        wifi: Some(false),
        wwan: None,
        bluetooth: Some(false),
    };
    client.set_radios(off).await.unwrap();
    let snapshot = support::until(&mut watch, |snapshot| {
        !snapshot.wifi_enabled && snapshot.bluetooth_enabled == Some(false)
    })
    .await;
    assert!(cosmic_network_core::Overview::new(&snapshot).airplane);

    client
        .set_radios(Radios {
            wifi: Some(true),
            ..Radios::default()
        })
        .await
        .unwrap();
    let snapshot = support::until(&mut watch, |snapshot| snapshot.wifi_enabled).await;
    assert_eq!(snapshot.bluetooth_enabled, Some(false));
}
