<h1 align="center">COSMIC network applet</h1>

<p align="center">
  <img src="packaging/icons/hicolor/scalable/apps/dev.samuelba.CosmicNetworkApplet.svg" width="96" alt="The applet's icon: a Wi-Fi wave over an Ethernet port">
</p>

<p align="center">
  <a href="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml"><img src="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/samuelba/cosmic-applets/releases?q=cosmic-network-applet-v"><img src="https://img.shields.io/github/v/release/samuelba/cosmic-applets?filter=cosmic-network-applet-v*&label=release" alt="Latest release"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/samuelba/cosmic-applets" alt="License"></a>
</p>

A panel applet for the [COSMIC](https://system76.com/cosmic) desktop that switches the connection
profile of an interface right from the popup, without a trip to the settings. The panel shows
Ethernet, Wi-Fi and VPN side by side, each only while it is up.

It works with NetworkManager and takes the place of COSMIC's own network applet.

<p align="center">
  <img src="docs/popup.png" width="720" alt="The popup in the light theme with Ethernet, Wi-Fi and a VPN connected, and in the dark theme with the profiles and addresses of the Ethernet interface unfolded">
</p>

<p align="center">
  <img src="docs/panel.png" width="366" alt="The panel button with Ethernet, Wi-Fi and VPN up, with Ethernet and Wi-Fi, with only Ethernet, with only Wi-Fi, and with nothing connected">
</p>

## Install

```sh
curl -fsSL https://samuelba.dev/cosmic-network-applet/install.sh | sh
```

The script installs the applet for your user, without sudo, to
`~/.local/bin/cosmic-network-applet`, with its desktop entry and icons. Then add it to the panel:
**COSMIC Settings → Desktop → Panel → Applets → Add applet → Network Profiles**. You can remove
COSMIC's own **Network** there; the two also work next to each other. Run the script again to
update. Uninstall with:

```sh
curl -fsSL https://samuelba.dev/cosmic-network-applet/install.sh | sh -s -- --uninstall
```

When `minisign` or `rsign` is installed, the script checks the release's signature before
installing anything.

### Pop!_OS, Ubuntu and Fedora

Install the `.deb` or `.rpm` from the
[latest release](https://github.com/samuelba/cosmic-applets/releases?q=cosmic-network-applet-v).
It adds the applet's apt or dnf repository, so your package manager keeps the applet up to date
from then on. To add the repository without downloading a package first:

```sh
# Pop!_OS 24.04, Ubuntu 24.04+
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/cosmic-network-applet.asc https://samuelba.github.io/cosmic-applets/cosmic-network-applet/cosmic-network-applet.asc
sudo curl -fsSLo /etc/apt/sources.list.d/cosmic-network-applet.sources https://samuelba.github.io/cosmic-applets/cosmic-network-applet/deb/cosmic-network-applet.sources
sudo apt update && sudo apt install cosmic-network-applet

# Fedora
sudo curl -fsSLo /etc/pki/rpm-gpg/RPM-GPG-KEY-cosmic-network-applet https://samuelba.github.io/cosmic-applets/cosmic-network-applet/cosmic-network-applet.asc
sudo curl -fsSLo /etc/yum.repos.d/cosmic-network-applet.repo https://samuelba.github.io/cosmic-applets/cosmic-network-applet/rpm/cosmic-network-applet.repo
sudo dnf install cosmic-network-applet
```

The repositories' metadata and the `.rpm` files are signed with the key in
[packaging/repo/cosmic-network-applet.asc](packaging/repo/cosmic-network-applet.asc). To stop
updates from them, set `Enabled: no` in `/etc/apt/sources.list.d/cosmic-network-applet.sources`
or `enabled=0` in `/etc/yum.repos.d/cosmic-network-applet.repo`.

### Updates

The applet looks for a newer release once a day and sends one notification per new version. When
it was installed with the script, the popup offers **Update**. That installs the new version in
place after checking that the release is signed by the release key, and the panel starts it
again. Installed from the `.deb` or `.rpm`, the applet leaves updates to apt or dnf and shows the
command to run. Turn the check off in the applet's settings (the gear in the popup).

## What it does

| | |
|---|---|
| **Panel** | An icon for Ethernet, for Wi-Fi with its signal strength and for the VPN, each only while it is up. They also show when a connection is coming up or has no internet. The tooltip names every connection with its address. In the settings, the Wi-Fi network's name can be shown after its icon. |
| **Profiles** | Click an interface to see the profiles that fit it, and click one to switch. With the cable unplugged they are listed, but greyed out. If a switch fails, the popup says why. An unfolded Ethernet port also has a switch that turns it off, and on again with the profile used last. |
| **Details** | The link speed and the IP address at a glance; unfolded also the IPv6 address, the gateway, the DNS servers, the hardware address and the interface's own name. Click one to copy it. |
| **Labels** | Give an interface a name of your own, such as "Dock" for `enp0s31f6`: unfold it, type the label and press Enter. The label takes the interface name's place, and the interface name stays beside it. Clear the field to remove the label. |
| **Wi-Fi** | The networks you have a profile for come first, then the others by signal. A network with several profiles unfolds to choose one. New networks can be open, WPA2, WPA3 or enterprise with a user name and a password (PEAP). |
| **VPN** | A switch for each VPN and WireGuard profile in NetworkManager. Tailscale and NetBird have [their own applet](../cosmic-vpn-applet). |
| **Airplane mode** | Turns the radios off. Switched off again, it turns on only those that were on before. |
| **Sign-in pages** | When a network wants you to sign in first, the popup has a button that opens its page. |

### VPN passwords

When NetworkManager needs a VPN's password, the applet looks for it in the keyring first, where
COSMIC Settings, GNOME and `nm-applet` keep it. It asks you only when there is none or when the
VPN refuses it. A password you type is saved in the keyring once the VPN has connected, unless
the profile says to ask every time.

The applet never deletes a saved profile. It only removes one that it created itself for a new
Wi-Fi network, when that login fails.

### Where it differs from COSMIC's applet

* It switches profiles in the popup.
* It tells connections apart by their id, so a Wi-Fi network named like a VPN is not shown as the
  VPN ([#1679](https://github.com/pop-os/cosmic-applets/issues/1679)).
* It follows NetworkManager's signals instead of asking again and again, so it is idle while
  nothing changes ([#1573](https://github.com/pop-os/cosmic-applets/issues/1573)).
* It hides the virtual interfaces of Docker and others
  ([#1572](https://github.com/pop-os/cosmic-applets/issues/1572)), and shows a bridge, bond or VLAN
  when it carries your traffic
  ([#1680](https://github.com/pop-os/cosmic-applets/issues/1680)).

Mobile broadband, hotspots, hidden networks and editing profiles are left to COSMIC Settings for
now; **Network settings…** opens it. See [BACKLOG.md](BACKLOG.md).

## Build from source

Install Rust (the stable toolchain) and the development files for xkbcommon and Wayland
(`libxkbcommon-devel wayland-devel` on Fedora, `libxkbcommon-dev libwayland-dev` on Debian,
Ubuntu and Pop!_OS). Then build it and install it for your user, to try it in the panel:

```sh
cargo build --release -p cosmic-network-applet
mkdir -p target/bundle
cp -r target/release/cosmic-network-applet cosmic-network-applet/packaging target/bundle/
./cosmic-network-applet/install.sh --from target/bundle --force
```

Run these from the root of the repository.

| Crate | What it holds |
|---|---|
| `cosmic-network-applet` | The panel applet (libcosmic) |
| `cosmic-network-core` | What the applet shows: which profile fits which interface, the networks, the VPNs, the panel's icons |
| `cosmic-network-manager` | NetworkManager over D-Bus: its state, its actions, and the agent that answers for passwords with the keyring |
| `cosmic-applet-update` | Release checks and signed self-updates, shared by the applets (in `common/crates`) |

`cargo test --workspace` runs the tests. They start a private `dbus-daemon` with a made-up
NetworkManager and keyring on it, so they never touch your connections. To look at the applet
without the panel:

```sh
# The popup and the panel button as pictures, with made-up connections
cargo run -p cosmic-network-applet --example snapshot -- /tmp/network-snapshots
# What the applet would show for this machine; it only reads
cargo run -p cosmic-network-manager --example overview
```

## License

GPL-3.0-only, see [LICENSE](../LICENSE), like COSMIC's own applets. libcosmic is MPL-2.0.
