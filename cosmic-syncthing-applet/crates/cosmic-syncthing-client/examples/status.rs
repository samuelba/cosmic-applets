//! Follows a live Syncthing and prints what the applet would know, without changing anything:
//!
//! ```sh
//! cargo run -p cosmic-syncthing-client --example status                    # this user's Syncthing
//! SYNCTHING_URL=https://nas:8384 SYNCTHING_API_KEY=… SYNCTHING_PIN=AB:CD:… \
//!   cargo run -p cosmic-syncthing-client --example status
//! ```

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cosmic_syncthing_client::{Endpoint, Server, discover, follow};
use cosmic_syncthing_core::{ServerState, Update, format};
use futures::StreamExt as _;

fn print(state: &ServerState) {
    println!("{} · {}", state.version, state.summary(&[]));
    for folder in state.listed_folders(&[], false) {
        let progress = folder
            .progress()
            .map(|done| format!(" {:.0} %", done * 100.0))
            .unwrap_or_default();
        let shown = if folder.paused {
            "Paused"
        } else {
            folder.summary.state.label()
        };
        let errors = if folder.has_errors() { " (errors)" } else { "" };
        println!("  folder {:<24} {shown}{progress}{errors}", folder.name());
    }
    for device in state.listed_devices() {
        let route = device
            .connection
            .as_ref()
            .map_or("offline", |connection| connection.route().label());
        println!("  device {:<24} {route}", device.name());
    }
    println!(
        "  ↓ {} ↑ {}",
        format::rate(state.rates.down),
        format::rate(state.rates.up)
    );
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let given = (
        std::env::var("SYNCTHING_URL"),
        std::env::var("SYNCTHING_API_KEY"),
    );
    let (url, key, pin) = if let (Ok(url), Ok(key)) = given {
        (url, key, std::env::var("SYNCTHING_PIN").ok())
    } else {
        let local = discover::discover().ok_or("no Syncthing config found for this user")?;
        println!("using {}", local.config.display());
        (local.url, local.api_key, local.cert_sha256)
    };
    let server = Server::new(Endpoint::parse(&url)?, &key, pin.as_deref());
    let mut updates = Box::pin(follow(server, Arc::new(AtomicBool::new(true))));
    let mut state = ServerState::default();
    while let Some(update) = updates.next().await {
        let whole = matches!(update, Update::Snapshot(_) | Update::Down(_));
        if !whole {
            println!("{update:?}");
        }
        state = state.apply(update);
        if whole {
            print(&state);
        }
    }
    Ok(())
}
