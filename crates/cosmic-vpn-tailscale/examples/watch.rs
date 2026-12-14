//! Prints IPN bus events for a few seconds: `cargo run -p cosmic-vpn-tailscale --example watch`.

use cosmic_vpn_core::Backend as _;
use cosmic_vpn_tailscale::Tailscale;
use futures::StreamExt as _;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut events = Tailscale::default().watch().await.expect("watch");
    let deadline = tokio::time::sleep(std::time::Duration::from_secs(3));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            () = &mut deadline => break,
            event = events.next() => {
                let Some(event) = event else {
                    println!("ended");
                    break;
                };
                println!("{event:?}");
            }
        }
    }
}
