//! Passwords: from the keyring when it has them, from the user when it does not, and never
//! saved before they have proven right.

mod support;

use std::time::Duration;

use cosmic_network_core::{Error, Secrets};
use cosmic_network_manager::{AgentEvent, Client, Prompt, Watch};
use support::{AGENT, Bus, Keyring, Nm, Outcome, eventually, profile, values};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use zbus::ObjectPath;

struct Desk {
    bus: Bus,
    nm: Nm,
    keyring: Keyring,
    client: Client,
    events: UnboundedReceiver<AgentEvent>,
}

impl Desk {
    /// A desktop where the applet runs, with one VPN.
    async fn new(password_flags: &str) -> Self {
        let bus = Bus::start().await;
        let nm = Nm::start(&bus).await;
        let keyring = Keyring::start(&bus).await;
        nm.vpn("Work", password_flags).await;
        *nm.outcome.lock().await = Outcome::NeedsPassword("right");
        let client = bus.client().await;
        let (sender, events) = unbounded_channel();
        let serving = client.clone();
        tokio::spawn(async move { serving.serve_secrets(sender).await });
        eventually("the agent registers", || async {
            !nm.agents.lock().await.is_empty()
        })
        .await;
        let watch = client.watch().await.unwrap();
        tokio::spawn(follow(watch));
        Self {
            bus,
            nm,
            keyring,
            client,
            events,
        }
    }

    fn connect(&self) -> tokio::task::JoinHandle<Result<(), Error>> {
        let client = self.client.clone();
        tokio::spawn(async move { client.activate(&profile("Work"), None).await })
    }

    async fn asked(&mut self) -> Prompt {
        match self.event().await {
            AgentEvent::Ask(prompt) => prompt,
            AgentEvent::Withdraw(id) => panic!("{id} was withdrawn"),
        }
    }

    async fn event(&mut self) -> AgentEvent {
        tokio::time::timeout(Duration::from_secs(5), self.events.recv())
            .await
            .expect("nothing was asked")
            .unwrap()
    }

    fn answer(&self, prompt: &Prompt, password: &str) {
        self.client
            .answer(prompt.id, Some(Secrets::from([("password", password)])));
    }
}

async fn follow(mut watch: Watch) {
    while watch.next().await.is_some() {}
}

#[tokio::test]
async fn a_stored_password_connects_without_a_question() {
    let mut desk = Desk::new("1").await;
    desk.keyring.put_password("uuid-Work", "right").await;
    desk.connect().await.unwrap().unwrap();
    assert!(desk.events.try_recv().is_err());
}

#[tokio::test]
async fn a_missing_password_is_asked_for_and_saved_once_it_works() {
    let mut desk = Desk::new("1").await;
    let connecting = desk.connect();
    let prompt = desk.asked().await;
    assert_eq!((prompt.name.as_str(), prompt.rejected), ("Work", false));
    assert_eq!(prompt.uuid, "uuid-Work");
    assert_eq!(prompt.user.as_deref(), Some("sam"));
    assert_eq!(prompt.wanted.fields.len(), 1);
    assert!(desk.keyring.secrets().await.is_empty());
    desk.answer(&prompt, "right");
    connecting.await.unwrap().unwrap();
    let keyring = &desk.keyring;
    eventually("the password is saved", || async {
        keyring.secrets().await == ["right"]
    })
    .await;
    let items = keyring.items.lock().await;
    assert_eq!(items[0].0["connection-uuid"], "uuid-Work");
    assert_eq!(items[0].0["setting-key"], "password");
}

#[tokio::test]
async fn a_password_from_cosmic_settings_counts_too() {
    let mut desk = Desk::new("1").await;
    let stored = |name, secret| {
        let keyring = desk.keyring.clone();
        async move {
            let attributes = [
                ("application", "com.system76.CosmicSettings.NetworkManager"),
                ("uuid", "uuid-Work"),
                ("setting_name", "vpn"),
                ("name", name),
            ];
            keyring.put(&attributes, secret).await;
        }
    };
    stored("password", "right").await;
    stored("username", "sam").await;
    let given = desk.nm.ask(&profile("Work"), "vpn", &[], 0).await.unwrap();
    assert_eq!(given.len(), 1);
    assert_eq!(given["password"], "right");
    assert!(desk.events.try_recv().is_err());
}

#[tokio::test]
async fn a_wrong_stored_password_leads_to_a_question_and_is_replaced() {
    let mut desk = Desk::new("1").await;
    desk.keyring.put_password("uuid-Work", "old").await;
    let connecting = desk.connect();
    let prompt = desk.asked().await;
    assert!(prompt.rejected);
    assert_eq!(prompt.wanted.message.as_deref(), Some("Enter password"));
    desk.answer(&prompt, "right");
    connecting.await.unwrap().unwrap();
    let keyring = &desk.keyring;
    eventually("the password is replaced", || async {
        keyring.secrets().await == ["right"]
    })
    .await;
}

#[tokio::test]
async fn a_wrong_typed_password_is_never_saved() {
    let mut desk = Desk::new("1").await;
    let connecting = desk.connect();
    let first = desk.asked().await;
    desk.answer(&first, "wrong");
    let second = desk.asked().await;
    assert!(!first.rejected && second.rejected);
    desk.client.answer(second.id, None);
    let error = connecting.await.unwrap().unwrap_err();
    assert!(matches!(error, Error::Activation { .. }));
    assert_eq!(
        desk.nm.refusals.lock().await.last().unwrap(),
        &format!("{AGENT}.UserCanceled")
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(desk.keyring.secrets().await.is_empty());
}

#[tokio::test]
async fn a_refused_login_is_not_taken_from_the_keyring_again() {
    let mut desk = Desk::new("1").await;
    desk.keyring.put_password("uuid-Work", "old").await;
    *desk.nm.outcome.lock().await = Outcome::Fails(10, None);
    desk.connect().await.unwrap().unwrap_err();

    *desk.nm.outcome.lock().await = Outcome::NeedsPassword("right");
    let connecting = desk.connect();
    let prompt = desk.asked().await;
    assert!(prompt.rejected);
    desk.answer(&prompt, "right");
    connecting.await.unwrap().unwrap();

    // It proved right, so from now on the keyring is trusted again.
    let keyring = &desk.keyring;
    eventually("the password is replaced", || async {
        keyring.secrets().await == ["right"]
    })
    .await;
    let nm = &desk.nm;
    eventually("the keyring is trusted", || async {
        nm.ask(&profile("Work"), "vpn", &[], 0).await.is_some()
    })
    .await;
}

#[tokio::test]
async fn a_password_to_ask_for_every_time_is_neither_saved_nor_looked_up() {
    let mut desk = Desk::new("2").await;
    desk.keyring.put_password("uuid-Work", "stale").await;
    let connecting = desk.connect();
    let prompt = desk.asked().await;
    assert!(!prompt.rejected);
    desk.answer(&prompt, "right");
    connecting.await.unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(desk.keyring.secrets().await, ["stale"]);
}

#[tokio::test]
async fn a_locked_keyring_counts_as_empty() {
    let mut desk = Desk::new("1").await;
    desk.keyring.put_password("uuid-Work", "right").await;
    *desk.keyring.locked.lock().await = true;
    let connecting = desk.connect();
    let prompt = desk.asked().await;
    assert!(!prompt.rejected);
    desk.answer(&prompt, "right");
    connecting.await.unwrap().unwrap();
}

#[tokio::test]
async fn a_question_ends_when_networkmanager_gives_up() {
    let mut desk = Desk::new("1").await;
    let nm = desk.nm.clone();
    let asking =
        tokio::spawn(async move { nm.ask(&profile("Work"), "vpn", &["password"], 0x1).await });
    let prompt = desk.asked().await;
    desk.nm.cancel(&profile("Work"), "vpn").await;
    assert!(matches!(desk.event().await, AgentEvent::Withdraw(id) if id == prompt.id));
    assert_eq!(asking.await.unwrap(), None);
    assert_eq!(
        desk.nm.refusals.lock().await.as_slice(),
        [format!("{AGENT}.AgentCanceled")]
    );
    // Too late, and nobody minds.
    desk.answer(&prompt, "right");
}

#[tokio::test]
async fn a_one_time_code_and_a_known_user_name_go_with_the_question() {
    let mut desk = Desk::new("1").await;
    desk.keyring.put_password("uuid-Work", "right").await;
    let nm = desk.nm.clone();
    let asking = tokio::spawn(async move {
        let hints = [
            "username",
            "password",
            "x-dynamic-challenge-echo:challenge-response",
            "x-vpn-message:Code from your phone",
        ];
        nm.ask(&profile("Work"), "vpn", &hints, 0x1).await
    });
    let prompt = desk.asked().await;
    let fields: Vec<_> = prompt
        .wanted
        .fields
        .iter()
        .map(|field| (field.key.as_str(), field.hidden))
        .collect();
    assert_eq!(fields, [("challenge-response", false)]);
    desk.client.answer(
        prompt.id,
        Some(Secrets::from([("challenge-response", "123456")])),
    );
    let given = asking.await.unwrap().unwrap();
    assert_eq!(given["username"], "sam");
    assert_eq!(given["password"], "right");
    assert_eq!(given["challenge-response"], "123456");
}

#[tokio::test]
async fn a_wifi_password_that_failed_is_asked_for_anew() {
    const SECURITY: &str = "802-11-wireless-security";
    let mut desk = Desk::new("1").await;
    desk.nm
        .profile(
            "Home",
            "802-11-wireless",
            vec![(SECURITY, values([("psk-flags", 1_u32.into())]))],
        )
        .await;
    desk.keyring
        .put(
            &[
                ("connection-uuid", "uuid-Home"),
                ("setting-name", SECURITY),
                ("setting-key", "psk"),
            ],
            "stored one",
        )
        .await;
    let home = profile("Home");
    let given = desk.nm.ask(&home, SECURITY, &["psk"], 0x1).await.unwrap();
    assert_eq!(given["psk"], "stored one");
    // Connecting again later is no sign that it was wrong.
    let given = desk.nm.ask(&home, SECURITY, &["psk"], 0x1).await.unwrap();
    assert_eq!(given["psk"], "stored one");

    let nm = desk.nm.clone();
    let asking = tokio::spawn(async move { nm.ask(&home, SECURITY, &["psk"], 0x3).await });
    let prompt = desk.asked().await;
    assert!(prompt.rejected);
    assert_eq!(prompt.wanted.fields[0].label, "Wi-Fi password");
    desk.client
        .answer(prompt.id, Some(Secrets::from([("psk", "new one")])));
    assert_eq!(asking.await.unwrap().unwrap()["psk"], "new one");
}

#[tokio::test]
async fn only_networkmanager_gets_an_answer() {
    let desk = Desk::new("1").await;
    desk.keyring.put_password("uuid-Work", "right").await;
    let agent = desk.nm.agents.lock().await[0].clone();
    let stranger = desk.bus.connect().await;
    let work = profile("Work");
    let connection = support::Settings::from([(
        "connection".to_owned(),
        values([("uuid", "uuid-Work".into())]),
    )]);
    let asked = stranger
        .call_method(
            Some(agent.as_str()),
            "/org/freedesktop/NetworkManager/SecretAgent",
            Some(AGENT),
            "GetSecrets",
            &(
                connection,
                ObjectPath::try_from(work.as_str()).unwrap(),
                "vpn",
                Vec::<String>::new(),
                0_u32,
            ),
        )
        .await;
    match asked {
        Err(zbus::Error::MethodError(name, ..)) => {
            assert_eq!(name.as_str(), format!("{AGENT}.NotAuthorized"));
        }
        other => panic!("{other:?}"),
    }
    assert!(desk.keyring.service.calls().await.is_empty());
}

#[tokio::test]
async fn it_registers_again_after_a_restart() {
    let desk = Desk::new("1").await;
    let nm = &desk.nm;
    nm.service.stop().await;
    nm.service.start_again().await;
    eventually("the agent registers again", || async {
        nm.agents.lock().await.len() == 2
    })
    .await;
}

#[tokio::test]
async fn a_wireguard_peer_key_is_left_to_others() {
    let mut desk = Desk::new("1").await;
    desk.nm.profile("Tunnel", "wireguard", Vec::new()).await;
    let hints = ["peers.abc.preshared-key"];
    let given = desk
        .nm
        .ask(&profile("Tunnel"), "wireguard", &hints, 0x1)
        .await;
    assert_eq!(given, None);
    assert!(desk.events.try_recv().is_err());
}

#[tokio::test]
async fn each_password_is_saved_under_its_own_setting() {
    const SECURITY: &str = "802-11-wireless-security";
    let mut desk = Desk::new("1").await;
    desk.nm
        .profile(
            "Home",
            "802-11-wireless",
            vec![
                (SECURITY, values([("psk-flags", 1_u32.into())])),
                ("802-1x", values([("password-flags", 1_u32.into())])),
            ],
        )
        .await;
    let home = profile("Home");
    for (setting, key) in [(SECURITY, "psk"), ("802-1x", "password")] {
        let (nm, home) = (desk.nm.clone(), home.clone());
        let asking = tokio::spawn(async move { nm.ask(&home, setting, &[key], 0x3).await });
        let prompt = desk.asked().await;
        desk.client
            .answer(prompt.id, Some(Secrets::from([(key, setting)])));
        asking.await.unwrap().unwrap();
    }
    let active = desk.nm.active(&home, "/").await;
    desk.nm.up(&active, "/").await;
    let keyring = &desk.keyring;
    eventually("both are saved", || async {
        keyring.secrets().await.len() == 2
    })
    .await;
    for (attributes, secret) in keyring.items.lock().await.iter() {
        assert_eq!(&attributes["setting-name"], secret);
    }
}

#[tokio::test]
async fn a_password_typed_for_another_program_is_forgotten_when_it_fails() {
    let mut desk = Desk::new("1").await;
    let work = profile("Work");
    let active = desk.nm.active(&work, "/").await;
    let (nm, asked) = (desk.nm.clone(), work.clone());
    let asking = tokio::spawn(async move { nm.ask(&asked, "vpn", &[], 0x1).await });
    let prompt = desk.asked().await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    desk.answer(&prompt, "wrong");
    asking.await.unwrap().unwrap();
    desk.nm.end(&active, 9).await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Another agent may answer the next time.
    let active = desk.nm.active(&work, "/").await;
    desk.nm.up(&active, "/").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(desk.keyring.secrets().await.is_empty());
}

#[tokio::test]
async fn nobody_is_asked_once_networkmanager_gave_up() {
    let mut desk = Desk::new("1").await;
    let work = profile("Work");
    // The keyring is slow, and NetworkManager gives up meanwhile.
    let busy = desk.keyring.items.clone().lock_owned().await;
    let (nm, asked) = (desk.nm.clone(), work.clone());
    let asking = tokio::spawn(async move { nm.ask(&asked, "vpn", &[], 0x1).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    desk.nm.cancel(&work, "vpn").await;
    drop(busy);
    assert!(asking.await.unwrap().is_none());
    assert!(desk.events.try_recv().is_err());
}

#[tokio::test]
async fn a_canceled_question_says_nothing_about_the_stored_password() {
    let mut desk = Desk::new("1").await;
    desk.keyring.put_password("uuid-Work", "right").await;
    // What a one-time code that was not typed ends with.
    *desk.nm.outcome.lock().await = Outcome::Fails(9, None);
    desk.connect().await.unwrap().unwrap_err();
    let given = desk.nm.ask(&profile("Work"), "vpn", &[], 0).await;
    assert_eq!(given.unwrap()["password"], "right");
    assert!(desk.events.try_recv().is_err());
}

#[tokio::test]
async fn a_refused_stored_password_is_not_tried_twice_even_after_a_cancel() {
    let mut desk = Desk::new("1").await;
    desk.keyring.put_password("uuid-Work", "old").await;
    let connecting = desk.connect();
    let prompt = desk.asked().await;
    desk.client.answer(prompt.id, None);
    connecting.await.unwrap().unwrap_err();
    let given = desk.nm.ask(&profile("Work"), "vpn", &[], 0).await;
    assert!(given.is_none());
}

#[tokio::test]
async fn it_registers_once_networkmanager_is_ready() {
    let bus = Bus::start().await;
    let nm = Nm::start(&bus).await;
    *nm.outcome.lock().await = Outcome::Refused("AgentManager.NotReady");
    let client = bus.client().await;
    let (sender, _events) = unbounded_channel();
    tokio::spawn(async move { client.serve_secrets(sender).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(nm.agents.lock().await.is_empty());
    *nm.outcome.lock().await = Outcome::Up;
    eventually("the agent registers", || async {
        !nm.agents.lock().await.is_empty()
    })
    .await;
}
