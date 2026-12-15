//! Prints a summary of the live Tailscale status: `cargo run -p cosmic-vpn-tailscale --example status`.

use cosmic_vpn_core::Backend as _;
use cosmic_vpn_tailscale::Tailscale;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let tailscale = Tailscale::default();
    println!("installed: {}", tailscale.installed());
    match tailscale.status().await {
        Ok(status) => {
            println!("connection: {:?}", status.connection);
            println!("version: {:?}", status.version);
            println!(
                "peers: {} ({} online)",
                status.peers.len(),
                status.online_peers()
            );
            println!("exit nodes: {}", status.exit_nodes.len());
            println!("profiles: {}", status.profiles.len());
            println!("toggles: {:?}", status.toggles);
            println!("warnings: {}", status.warnings.len());
            println!("limited: {:?}", status.limited);
        }
        Err(error) => println!("error: {error:?}"),
    }
}
