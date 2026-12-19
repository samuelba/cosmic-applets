//! Lists what each engine on this computer has, as the applet sees it. Only reads.
//!
//! `cargo run -p cosmic-container-engine --example overview`

use cosmic_container_core::{Container, Health, exit, format, group};
use cosmic_container_engine::{Api, discover};
use jiff::Timestamp;

fn line(container: &Container, now: Timestamp) -> String {
    let when = if container.is_up() {
        container
            .started
            .map(|started| format!("up {}", format::span(started, now)))
            .unwrap_or_default()
    } else {
        let ended = container
            .finished
            .map(|finished| format!(" {}", format::ago(finished, now)))
            .unwrap_or_default();
        format!("{}{ended}", exit::describe(&container.exit))
    };
    let mut parts = vec![
        format!("{:<28}", container.name),
        format!("{:?}", container.state),
        when,
    ];
    if container.health != Health::None {
        parts.push(format!("{:?}", container.health));
    }
    let endpoints: Vec<_> = container
        .endpoints()
        .into_iter()
        .map(|endpoint| endpoint.url.unwrap_or(endpoint.address))
        .collect();
    if !endpoints.is_empty() {
        parts.push(endpoints.join(" "));
    }
    let ips: Vec<_> = container.addresses.iter().map(|a| a.ip.as_str()).collect();
    if !ips.is_empty() {
        parts.push(format!("ip {}", ips.join(", ")));
    }
    parts.join("  ")
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let now = Timestamp::now();
    for found in discover::sockets() {
        let name = found.engine.name();
        println!("== {name} at {}", found.socket.display());
        if !found.installed {
            println!("   not installed");
            continue;
        }
        let api = Api::new(found.engine, found.socket);
        let (version, containers) = match (api.version().await, api.containers().await) {
            (Ok(version), Ok(containers)) => (version, containers),
            (Err(error), _) | (_, Err(error)) => {
                println!("   {error}");
                continue;
            }
        };
        println!("   version {version}");
        let grouped = group(&containers, &[]);
        println!("-- boxes");
        for container in &grouped.boxes {
            println!("   {}", line(container, now));
        }
        for stack in &grouped.stacks {
            println!("-- stack {} ({})", stack.project, stack.summary());
            for container in &stack.members {
                println!("   {}", line(container, now));
            }
        }
        println!("-- others");
        for container in &grouped.others {
            println!("   {}", line(container, now));
        }
        match api.samples().await {
            Ok(samples) => {
                for (id, sample) in samples {
                    let name = containers
                        .iter()
                        .find(|c| c.id == id)
                        .map_or(id.as_str(), |c| c.name.as_str());
                    println!("   {name:<28}  memory {}", format::bytes(sample.memory));
                }
            }
            Err(error) => println!("   no readings: {error}"),
        }
        match api.disk().await {
            Ok(disk) => println!(
                "   disk: images {} ({} unused), build cache {}, volumes {}",
                format::bytes(disk.images.total),
                format::bytes(disk.images.reclaimable),
                format::bytes(disk.build_cache.total),
                format::bytes(disk.volumes.total)
            ),
            Err(error) => println!("   no disk usage: {error}"),
        }
    }
}
