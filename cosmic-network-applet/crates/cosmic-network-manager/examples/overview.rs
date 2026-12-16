//! Prints what the applet would show on this machine. It only reads.
//!
//! `cargo run -p cosmic-network-manager --example overview`

use cosmic_network_core::{Overview, panel, speed_text};
use cosmic_network_manager::Client;

#[tokio::main]
async fn main() -> Result<(), cosmic_network_core::Error> {
    let started = std::time::Instant::now();
    let mut watch = Client::connect().await?.watch().await?;
    let Some(snapshot) = watch.next().await else {
        return Ok(());
    };
    let overview = Overview::new(&snapshot);
    println!("read in {:?}", started.elapsed());
    println!("panel: {:?}", panel::glyphs(&overview));
    for interface in &overview.interfaces {
        println!(
            "{} {:?} {} {} {} {}",
            interface.name,
            interface.kind,
            interface.status.label(),
            interface.connection.as_deref().unwrap_or("-"),
            speed_text(interface.speed_mbps).unwrap_or_default(),
            interface.addresses.ip4.join(" "),
        );
        for choice in &interface.profiles {
            println!(
                "    {} {}{}",
                if choice.active { "*" } else { " " },
                choice.name,
                if choice.usable { "" } else { " (not now)" },
            );
        }
        println!("    {} Wi-Fi networks", interface.networks.len());
    }
    for vpn in &overview.vpns {
        println!("VPN {} {}", vpn.name, vpn.status.label());
    }
    Ok(())
}
