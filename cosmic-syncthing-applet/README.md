<h1 align="center">COSMIC Syncthing applet</h1>

<p align="center">
  <img src="packaging/icons/hicolor/scalable/apps/dev.samuelba.CosmicSyncthingApplet.svg" width="96" alt="The applet's icon: two arrows going round on a folder">
</p>

<p align="center">
  <a href="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml"><img src="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/samuelba/cosmic-applets/releases?q=cosmic-syncthing-applet-v"><img src="https://img.shields.io/github/v/release/samuelba/cosmic-applets?filter=cosmic-syncthing-applet-v*&label=release" alt="Latest release"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/samuelba/cosmic-applets" alt="License"></a>
</p>

A panel applet for the [COSMIC](https://system76.com/cosmic) desktop that shows how
[Syncthing](https://syncthing.net) is doing: its folders, devices and recent changes, on this
computer and on other servers such as a NAS. Folders and devices can be paused, resumed and
rescanned from the popup, and **Web UI** opens Syncthing's own page for everything else.

<p align="center">
  <img src="docs/popup.png" width="720" alt="The popup in the light theme with this computer's folders, one of them with errors and one syncing, and in the dark theme with three servers, one of them unfolded">
</p>

<p align="center">
  <img src="docs/panel.png" width="277" alt="The panel button up to date in green, syncing at 75 % in blue, paused, unreachable in amber and with errors in red, the same without colors, and with one icon for each of three servers">
</p>

## Install

```sh
curl -fsSL https://samuelba.dev/cosmic-syncthing-applet/install.sh | sh
```

The script installs the applet for your user, without sudo, to
`~/.local/bin/cosmic-syncthing-applet`, with its desktop entry and icons. Then add it to the panel:
**COSMIC Settings → Desktop → Panel → Applets → Add applet → Syncthing**. Run the script again to
update. Uninstall with:

```sh
curl -fsSL https://samuelba.dev/cosmic-syncthing-applet/install.sh | sh -s -- --uninstall
```

When `minisign` or `rsign` is installed, the script checks the release's signature before
installing anything.

### Pop!_OS, Ubuntu and Fedora

Install the `.deb` or `.rpm` from the
[latest release](https://github.com/samuelba/cosmic-applets/releases?q=cosmic-syncthing-applet-v).
It adds the applet's apt or dnf repository, so your package manager keeps the applet up to date
from then on. To add the repository without downloading a package first:

```sh
# Pop!_OS 24.04, Ubuntu 24.04+
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/cosmic-syncthing-applet.asc https://samuelba.github.io/cosmic-applets/cosmic-syncthing-applet/cosmic-syncthing-applet.asc
sudo curl -fsSLo /etc/apt/sources.list.d/cosmic-syncthing-applet.sources https://samuelba.github.io/cosmic-applets/cosmic-syncthing-applet/deb/cosmic-syncthing-applet.sources
sudo apt update && sudo apt install cosmic-syncthing-applet

# Fedora
sudo curl -fsSLo /etc/pki/rpm-gpg/RPM-GPG-KEY-cosmic-syncthing-applet https://samuelba.github.io/cosmic-applets/cosmic-syncthing-applet/cosmic-syncthing-applet.asc
sudo curl -fsSLo /etc/yum.repos.d/cosmic-syncthing-applet.repo https://samuelba.github.io/cosmic-applets/cosmic-syncthing-applet/rpm/cosmic-syncthing-applet.repo
sudo dnf install cosmic-syncthing-applet
```

The repositories' metadata and the `.rpm` files are signed with the key in
[packaging/repo/cosmic-syncthing-applet.asc](packaging/repo/cosmic-syncthing-applet.asc). To stop
updates from them, set `Enabled: no` in `/etc/apt/sources.list.d/cosmic-syncthing-applet.sources`
or `enabled=0` in `/etc/yum.repos.d/cosmic-syncthing-applet.repo`.

### Updates

The applet looks for a newer release once a day and sends one notification per new version. When
it was installed with the script, the popup offers **Update**. That installs the new version in
place after checking that the release is signed by the release key, and the panel starts it
again. Installed from the `.deb` or `.rpm`, the applet leaves updates to apt or dnf and shows the
command to run. Turn the check off in the applet's settings (the gear in the popup).

## What it does

| | |
|---|---|
| **Panel** | One icon for the worst state of all servers: up to date, syncing, paused, unreachable or with errors. It is green when everything is up to date, blue while syncing, amber when no device is connected or Syncthing does not answer, and red with errors; the colors can be turned off. In the settings, it can be one icon for each server instead, followed while syncing by the percent done or the speed. The tooltip has a line for each server. |
| **Servers** | This computer's Syncthing is found by itself, from its `config.xml`. Other servers are added in the settings with their address and API key. With several servers, each one folds. |
| **Folders** | Folders with errors come first, then those that sync, with a progress bar. Each can be paused, resumed, rescanned and, on this computer, opened. A folder with errors unfolds to list the files and why. Which folders a server lists is set in the settings, and a switch lists only those that need attention. |
| **Devices** | Whether each device is connected over the LAN, directly or through a relay, and how far it has synced. Each can be paused, and all of a server's devices at once. |
| **Requests** | Devices that want to connect and folders that are offered, with a click to the Web UI to answer them. |
| **Recent changes** | The last files that changed, where and on which device. On this computer, click one to open it. |
| **Service** | When Syncthing runs as the user's `syncthing.service`, it can be started, stopped and restarted from the popup. |
| **Notifications** | When a folder has errors and when a device or folder asks to join. In the settings also when a folder finished syncing and when a device goes offline. |

### API keys and certificates

The API key of a server other than this computer is kept in the keyring (the Secret Service of
GNOME Keyring or KWallet), never in the applet's settings. This computer's key is read from
Syncthing's own `config.xml` each time.

Syncthing's Web UI uses a certificate of its own, which no browser trusts. On this computer the
applet reads it from Syncthing's folder and trusts only that one. For another server, it shows
the certificate's SHA-256 fingerprint and connects only once you trust it; from then on it checks
that the server still shows the same. Compare the fingerprint with the server's:

```sh
openssl x509 -noout -fingerprint -sha256 -in ~/.local/state/syncthing/https-cert.pem
```

## Build from source

Install Rust (the stable toolchain) and the development files for xkbcommon and Wayland
(`libxkbcommon-devel wayland-devel` on Fedora, `libxkbcommon-dev libwayland-dev` on Debian,
Ubuntu and Pop!_OS). Then build it and install it for your user, to try it in the panel:

```sh
cargo build --release -p cosmic-syncthing-applet
mkdir -p target/bundle
cp -r target/release/cosmic-syncthing-applet cosmic-syncthing-applet/packaging target/bundle/
./cosmic-syncthing-applet/install.sh --from target/bundle --force
```

Run these from the root of the repository.

| Crate | What it holds |
|---|---|
| `cosmic-syncthing-applet` | The panel applet (libcosmic) |
| `cosmic-syncthing-core` | A server's state, how Syncthing's events change it, and what it amounts to |
| `cosmic-syncthing-client` | Syncthing's REST API with pinned certificates, its event stream, `config.xml`, and `syncthing.service` over D-Bus |
| `cosmic-applet-secrets` | The Secret Service keyring, shared by the applets (in `common/crates`) |
| `cosmic-applet-update` | Release checks and signed self-updates, shared by the applets (in `common/crates`) |

`cargo test --workspace` runs the tests. They answer with a made-up Syncthing, systemd and keyring,
so they never touch your folders. To look at the applet without the panel:

```sh
# The popup and the panel button as pictures, from recorded answers
cargo run -p cosmic-syncthing-applet --example snapshot -- /tmp/syncthing-snapshots
# What this computer's Syncthing says, live; it only reads
cargo run -p cosmic-syncthing-client --example status
```

Syncthing is a trademark of the Syncthing Foundation; this applet is not affiliated with it.

## License

GPL-3.0-only, see [LICENSE](../LICENSE), like COSMIC's own applets. libcosmic is MPL-2.0.
