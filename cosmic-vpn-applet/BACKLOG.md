# Backlog

* [ ] Translations. libcosmic applets use fluent (`i18n-embed`); every string is in `view.rs` and
  `app.rs`.
* [ ] More VPNs behind the same `Backend` trait: WireGuard and OpenVPN connections from
  NetworkManager, ZeroTier, Headscale-specific bits.
* [ ] Tailscale: Mullvad exit nodes grouped by country, Funnel and Serve status, the
  `tailscale ping` latency of a peer.
* [ ] NetBird: the SSH and posture-check details of a peer, and a way to add a profile.
* [ ] Taildrop: drag and drop onto the popup, once COSMIC applets take drops.
* [ ] Flathub. The applet needs the two daemon sockets, so it needs `--filesystem` access to
  `/var/run/tailscale` and `/var/run/netbird.sock`.
