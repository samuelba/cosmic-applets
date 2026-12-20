<h1 align="center">COSMIC VPN applet</h1>

<p align="center">
  <img src="packaging/icons/hicolor/scalable/apps/dev.samuelba.CosmicVpnApplet.svg" width="96" alt="The applet's icon: a shield with a check mark">
</p>

<p align="center">
  <a href="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml"><img src="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/samuelba/cosmic-applets/releases?q=cosmic-vpn-applet-v"><img src="https://img.shields.io/github/v/release/samuelba/cosmic-applets?filter=cosmic-vpn-applet-v*&label=release" alt="Latest release"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/samuelba/cosmic-applets" alt="License"></a>
</p>

A panel applet for the [COSMIC](https://system76.com/cosmic) desktop that puts
[Tailscale](https://tailscale.com) and [NetBird](https://netbird.io) side by side. One icon in the
panel shows whether you are connected. Click it to connect, pick an exit node, find a device and
copy its address, or send it a file.

<p align="center">
  <img src="docs/popup.png" width="720" alt="The popup in the light and the dark theme: Tailscale with its devices unfolded, each with its address and how it is reached, and NetBird below it, both connected">
</p>

<p align="center">
  <img src="docs/sections.png" width="880" alt="Three more views of the popup: choosing an exit node, switching NetBird's networks on and off, and Taildrop with two received files and the devices to send to">
</p>

## Install

```sh
curl -fsSL https://samuelba.dev/cosmic-vpn-applet/install.sh | sh
```

The script installs the applet for your user, without sudo, to `~/.local/bin/cosmic-vpn-applet`,
with its desktop entry and icons. Then add it to the panel: **COSMIC Settings → Desktop → Panel →
Applets → Add applet → VPN**. Run the script again to update. Uninstall with:

```sh
curl -fsSL https://samuelba.dev/cosmic-vpn-applet/install.sh | sh -s -- --uninstall
```

When `minisign` or `rsign` is installed, the script checks the release's signature before
installing anything.

The applet talks to the VPN daemons, so install Tailscale or NetBird, or both, first. It shows a
section for each one it finds.

### Pop!_OS, Ubuntu and Fedora

Install the `.deb` or `.rpm` from the
[latest release](https://github.com/samuelba/cosmic-applets/releases?q=cosmic-vpn-applet-v). It adds the
apt or dnf repository all the COSMIC applets share, so your package manager keeps the applet up to
date from then on, and installs the other applets by name (`sudo apt install cosmic-weather-applet`).
To add the repository without downloading a package first:

```sh
# Pop!_OS 24.04, Ubuntu 24.04+
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/cosmic-applets.asc https://samuelba.github.io/cosmic-applets/cosmic-applets.asc
sudo curl -fsSLo /etc/apt/sources.list.d/cosmic-applets.sources https://samuelba.github.io/cosmic-applets/deb/cosmic-applets.sources
sudo apt update && sudo apt install cosmic-vpn-applet

# Fedora
sudo curl -fsSLo /etc/pki/rpm-gpg/RPM-GPG-KEY-cosmic-applets https://samuelba.github.io/cosmic-applets/cosmic-applets.asc
sudo curl -fsSLo /etc/yum.repos.d/cosmic-applets.repo https://samuelba.github.io/cosmic-applets/rpm/cosmic-applets.repo
sudo dnf install cosmic-vpn-applet
```

The repository's metadata and the `.rpm` files are signed with the key in
[packaging/repo/cosmic-applets.asc](../packaging/repo/cosmic-applets.asc). To stop updates from
it, set `Enabled: no` in `/etc/apt/sources.list.d/cosmic-applets.sources` or `enabled=0` in
`/etc/yum.repos.d/cosmic-applets.repo`.

### Updates

The applet looks for a newer release every six hours and sends one notification per new version. When
it was installed with the script, the popup offers **Update**. That installs the new version in
place after checking that the release is signed by the release key, and the panel starts it
again. Installed from the `.deb` or `.rpm`, the applet leaves updates to apt or dnf and shows the
command to run. Turn the check off in the applet's settings (the gear in the popup).

## What it does

| | |
|---|---|
| **Connect** | A switch for each VPN, and **Sign in** when the VPN needs it. Signing in opens the browser. |
| **This device** | Its VPN address; click to copy it. |
| **Exit nodes** | Route all traffic through another device, or none. For Tailscale, choose whether the local network stays reachable. |
| **Networks** | NetBird's networks and routes, each with a switch. |
| **Devices** | Every peer with its address, operating system and whether it is online. Online ones come first. Click one to copy its address. |
| **Accounts and profiles** | Switch Tailscale accounts or NetBird profiles when you have more than one. |
| **Options** | Tailscale: use subnet routes, use the tailnet's DNS, allow SSH to this device, block incoming connections. NetBird: the same four, plus blocking the local network and lazy connections. |
| **Taildrop** | Send files to your devices, and save the ones they send you. A notification tells you when files arrive. They are saved to your Downloads folder, or another one you choose. |

### Tailscale

The applet reads Tailscale's state as any user can. Changing it (connecting, switching exit nodes
or accounts, Taildrop) needs you to be Tailscale's *operator*. When you are not, the popup says so
and offers **Fix**, which runs:

```sh
pkexec tailscale set --operator=$USER
```

### NetBird

The applet talks to the NetBird daemon over `/var/run/netbird.sock`, as the NetBird client does.
It is built against the API of NetBird 0.85. With an older daemon that lacks a call, profiles for
example, the popup says the daemon is too old for it. A NetBird setting takes effect when NetBird
reconnects, so changing one while connected reconnects.

## Build from source

Install Rust (the stable toolchain) and the development files for xkbcommon and Wayland
(`libxkbcommon-devel wayland-devel` on Fedora, `libxkbcommon-dev libwayland-dev` on Debian,
Ubuntu and Pop!_OS). Then build it and install it for your user, to try it in the panel:

```sh
cargo build --release -p cosmic-vpn-applet
mkdir -p target/bundle
cp -r target/release/cosmic-vpn-applet cosmic-vpn-applet/packaging target/bundle/
./cosmic-vpn-applet/install.sh --from target/bundle --force
```

Run these from the root of the repository.

| Crate | What it holds |
|---|---|
| `cosmic-vpn-applet` | The panel applet (libcosmic) |
| `cosmic-vpn-core` | The model the applet shows, and the `Backend` trait both VPNs implement |
| `cosmic-vpn-tailscale` | Tailscale, over tailscaled's LocalAPI socket, with Taildrop |
| `cosmic-vpn-netbird` | NetBird, over the daemon's gRPC socket |
| `cosmic-applet-update` | Release checks and signed self-updates, shared by the applets (in `common/crates`) |

`cargo test --workspace` runs the tests. They run against fake daemons, so neither VPN has to be
installed. `cargo run -p cosmic-vpn-tailscale --example status` prints what the applet would show
for the Tailscale on this machine. To look at the applet without the panel or a VPN:

```sh
# The popup's pages as pictures, with made-up devices
cargo run -p cosmic-vpn-applet --example snapshot -- /tmp/vpn-snapshots
```

## License

GPL-3.0-only, see [LICENSE](../LICENSE), like COSMIC's own applets. libcosmic is MPL-2.0.
`crates/cosmic-vpn-netbird/proto/daemon.proto` is from [NetBird](https://github.com/netbirdio/netbird)
(BSD-3-Clause).
