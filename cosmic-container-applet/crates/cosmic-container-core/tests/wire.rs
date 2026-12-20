//! The engines' answers, as fixtures in their shapes, turned into the model.

use cosmic_container_core::wire::{self, Df, Inspect, Listed, Stats};
use cosmic_container_core::{
    Action, Container, Disk, Endpoint, Engine, Event, Exit, Health, Kind, Port, Sample, Size,
    State, Watchdog,
};

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn inspect(engine: Engine, name: &str) -> Container {
    let inspect: Inspect = wire::parse(name, fixture(name).as_bytes()).unwrap();
    Container::from_inspect(engine, inspect)
}

#[test]
fn a_compose_service_has_its_ports_addresses_and_health() {
    let web = inspect(Engine::Docker, "inspect_web.json");
    assert_eq!(web.name, "shop-web-1");
    assert_eq!(web.image, "nginx:1.29-alpine");
    assert_eq!(
        web.kind,
        Kind::Compose {
            project: "shop".into(),
            service: "web".into(),
            depends_on: vec!["db".into(), "cache".into()]
        }
    );
    assert_eq!(web.project(), Some("shop"));
    assert_eq!(web.service().unwrap().0, "web");
    assert_eq!(web.state, State::Running);
    assert_eq!(web.health, Health::Unhealthy);
    assert!(web.is_up() && web.is_unhealthy());
    assert_eq!(web.started.unwrap().as_second(), 1_797_698_402);
    assert_eq!(
        web.ports,
        [
            Port {
                private: 80,
                protocol: "tcp".into(),
                public: Some(8080),
                host: None
            },
            Port {
                private: 443,
                protocol: "tcp".into(),
                public: Some(8443),
                host: Some("localhost".into())
            },
            Port {
                private: 9000,
                protocol: "udp".into(),
                public: None,
                host: None
            },
        ]
    );
    let ips: Vec<_> = web.addresses.iter().map(|a| a.ip.as_str()).collect();
    assert_eq!(ips, ["172.21.0.2", "fd00::2"]);
    assert_eq!(web.addresses[0].network, "shop_default");
    assert_eq!(
        web.endpoints(),
        [
            Endpoint {
                address: "localhost:8080".into(),
                url: Some("http://localhost:8080/".into())
            },
            Endpoint {
                address: "localhost:8443".into(),
                url: Some("https://localhost:8443/".into())
            },
        ]
    );
}

#[test]
fn a_stopped_container_has_no_health() {
    let text = fixture("inspect_web.json").replace("\"running\"", "\"exited\"");
    let inspect: Inspect = wire::parse("stopped", text.as_bytes()).unwrap();
    let web = Container::from_inspect(Engine::Docker, inspect);
    assert_eq!(web.state, State::Exited);
    assert_eq!(web.health, Health::None);
    assert!(!web.is_unhealthy());
}

#[test]
fn database_ports_are_copied_not_opened() {
    let mut web = inspect(Engine::Docker, "inspect_web.json");
    web.ports[0].private = 3306;
    let endpoints = web.endpoints();
    assert_eq!(endpoints[0].address, "localhost:8080");
    assert_eq!(endpoints[0].url, None);
    assert!(endpoints[1].url.is_some());
}

#[test]
fn ports_that_are_only_exposed_link_to_the_containers_address() {
    let mut web = inspect(Engine::Docker, "inspect_web.json");
    for port in &mut web.ports {
        port.public = None;
    }
    let urls: Vec<_> = web.endpoints().into_iter().filter_map(|e| e.url).collect();
    assert_eq!(urls, ["http://172.21.0.2:80/", "https://172.21.0.2:443/"]);
    web.addresses.clear();
    assert!(web.endpoints().is_empty());
    web.state = State::Exited;
    assert!(web.endpoints().is_empty());
}

#[test]
fn a_distrobox_on_the_host_network_has_no_address() {
    let dev = inspect(Engine::Docker, "inspect_box.json");
    assert_eq!(dev.name, "dev-box");
    assert_eq!(dev.kind, Kind::Distrobox);
    assert!(dev.kind.is_box());
    assert_eq!(dev.state, State::Exited);
    assert_eq!(dev.health, Health::None);
    assert_eq!(
        dev.exit,
        Exit {
            code: 143,
            oom: false,
            error: String::new()
        }
    );
    assert!(dev.addresses.is_empty() && dev.ports.is_empty());
    assert!(dev.finished.is_some());
}

#[test]
fn podmans_never_is_no_time() {
    let toolbox = inspect(Engine::Podman, "inspect_podman_created.json");
    assert_eq!(toolbox.kind, Kind::Toolbox);
    assert_eq!(toolbox.state, State::Created);
    assert!(!toolbox.is_up());
    assert_eq!((toolbox.started, toolbox.finished), (None, None));
    assert!(toolbox.created.is_some());
    assert_eq!(toolbox.engine, Engine::Podman);
}

#[test]
fn the_list_gives_the_ids_to_inspect() {
    let listed: Vec<Listed> = wire::parse("list", fixture("containers.json").as_bytes()).unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed[1].id.starts_with("f00d"));
    assert!(wire::parse::<Vec<Listed>>("list", b"{").is_err());
}

fn events() -> Vec<Option<Event>> {
    fixture("events.jsonl")
        .lines()
        .map(|line| {
            let event: wire::Event = wire::parse("event", line.as_bytes()).unwrap();
            Event::from_wire(&event)
        })
        .collect()
}

#[test]
fn events_of_containers_are_understood() {
    let events = events();
    assert_eq!(events[0], None);
    let actions: Vec<Action> = events.iter().flatten().map(|e| e.action.clone()).collect();
    assert_eq!(
        actions,
        [
            Action::Start,
            Action::Other,
            Action::Health(Health::Unhealthy),
            Action::Kill,
            Action::Die { code: Some(143) },
            Action::Destroy,
            Action::Die { code: Some(3) },
            Action::Health(Health::Healthy),
        ]
    );
    let start = events[1].as_ref().unwrap();
    assert_eq!(
        (start.id.as_str(), start.name.as_str()),
        ("a1b2", "shop-web-1")
    );
    assert_eq!(start.time, 1_797_698_402);
    assert!(start.action.changes_container());
    assert!(!Action::Other.changes_container());
}

#[test]
fn the_watchdog_reads_a_stop_and_a_crash_from_the_events() {
    let mut dog = Watchdog::default();
    let notices: Vec<_> = events()
        .into_iter()
        .flatten()
        .filter_map(|event| dog.event(&event))
        .map(|notice| notice.summary())
        .collect();
    assert_eq!(
        notices,
        [
            "shop-web-1 is unhealthy",
            "toolbox-fedora stopped unexpectedly"
        ]
    );
}

#[test]
fn a_reading_leaves_out_the_page_cache() {
    let stats: Stats = wire::parse("stats", fixture("stats.json").as_bytes()).unwrap();
    let sample = Sample::from_stats(&stats);
    assert_eq!(sample.cpus, 24);
    assert_eq!(sample.memory, 82_071_552 - 53_116_928);
    assert_eq!(sample.memory_limit, 67_004_497_920);
    assert_eq!(sample.cpu_total, 2_344_543_000);
}

#[test]
fn docker_tells_its_own_totals() {
    let df: Df = wire::parse("df", fixture("df_docker.json").as_bytes()).unwrap();
    let disk = Disk::from_df(&df);
    assert_eq!(
        disk.images,
        Size {
            count: 64,
            total: 144_950_016_170,
            reclaimable: 79_454_464_887
        }
    );
    assert_eq!(disk.build_cache.total, 157_336_192_141);
    assert_eq!(disk.volumes.count, 51);
    assert_eq!(disk.containers.reclaimable, 4_518_350_848);
    assert_eq!(
        disk.total(),
        144_950_016_170 + 4_540_227_584 + 7_255_729_974 + 157_336_192_141
    );
}

#[test]
fn podmans_totals_are_added_up() {
    let df: Df = wire::parse("df", fixture("df_podman.json").as_bytes()).unwrap();
    let disk = Disk::from_df(&df);
    assert_eq!(
        disk.images,
        Size {
            count: 2,
            total: 5_450_917_317,
            reclaimable: 981_876_646
        }
    );
    assert_eq!(
        disk.containers,
        Size {
            count: 2,
            total: 1_500,
            reclaimable: 500
        }
    );
    assert_eq!(
        disk.volumes,
        Size {
            count: 3,
            total: 1_000,
            reclaimable: 300
        }
    );
    assert_eq!(disk.build_cache, Size::default());
}

#[test]
fn totals_without_layer_sizes_add_up_images_and_unshared_cache() {
    let disk = Disk::from_df(&Df {
        images: Some(vec![wire::DfImage {
            containers: 0,
            size: 10,
            shared_size: 4,
        }]),
        build_cache: Some(vec![
            wire::DfCache {
                size: 5,
                in_use: true,
                shared: false,
            },
            wire::DfCache {
                size: 7,
                in_use: false,
                shared: false,
            },
            wire::DfCache {
                size: 100,
                in_use: false,
                shared: true,
            },
        ]),
        ..Df::default()
    });
    assert_eq!(disk.images.total, 10);
    assert_eq!(disk.images.reclaimable, 6);
    assert_eq!(
        disk.build_cache,
        Size {
            count: 3,
            total: 12,
            reclaimable: 7
        }
    );
}

#[test]
fn engines_name_their_programs() {
    assert_eq!(Engine::Docker.program(), "docker");
    assert_eq!(Engine::Podman.name(), "Podman");
    assert_eq!(Engine::ALL.len(), 2);
}
