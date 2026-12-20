<h1 align="center">COSMIC containers applet</h1>

<p align="center">
  <img src="packaging/icons/hicolor/scalable/apps/dev.samuelba.CosmicContainerApplet.svg" width="96" alt="The applet's icon: a shipping container">
</p>

<p align="center">
  <a href="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml"><img src="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/samuelba/cosmic-applets/releases?q=cosmic-container-applet-v"><img src="https://img.shields.io/github/v/release/samuelba/cosmic-applets?filter=cosmic-container-applet-v*&label=release" alt="Latest release"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/samuelba/cosmic-applets" alt="License"></a>
</p>

A panel applet for the [COSMIC](https://system76.com/cosmic) desktop that lists your
[distroboxes](https://distrobox.it), compose stacks and other containers, from Docker and from
rootless Podman. Start, stop or restart them from the popup, open a shell or their logs in a
terminal, open the ports they publish, and see what each one uses. The applet tells you when a
container crashes.

<p align="center">
  <img src="docs/popup.png" width="720" alt="The popup in the light theme with a running distrobox, a compose stack with an unhealthy service, a crashed container and Docker's disk use, and in the dark theme with the stack unfolded">
</p>

<p align="center">
  <img src="docs/panel.png" width="218" alt="The panel button with four running, with nothing running, in red with a problem and three running, and in amber when no engine answers, then the same without colors">
</p>

## Install

```sh
curl -fsSL https://samuelba.dev/cosmic-container-applet/install.sh | sh
```

The script installs the applet for your user, without sudo, to
`~/.local/bin/cosmic-container-applet`, with its desktop entry and icons. Then add it to the panel:
**COSMIC Settings → Desktop → Panel → Applets → Add applet → Containers**. Run the script again to
update. Uninstall with:

```sh
curl -fsSL https://samuelba.dev/cosmic-container-applet/install.sh | sh -s -- --uninstall
```

When `minisign` or `rsign` is installed, the script checks the release's signature before
installing anything.

### Pop!_OS, Ubuntu and Fedora

Install the `.deb` or `.rpm` from the
[latest release](https://github.com/samuelba/cosmic-applets/releases?q=cosmic-container-applet-v). It adds the
apt or dnf repository all the COSMIC applets share, so your package manager keeps the applet up to
date from then on, and installs the other applets by name (`sudo apt install cosmic-weather-applet`).
To add the repository without downloading a package first:

```sh
# Pop!_OS 24.04, Ubuntu 24.04+
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/cosmic-applets.asc https://samuelba.github.io/cosmic-applets/cosmic-applets.asc
sudo curl -fsSLo /etc/apt/sources.list.d/cosmic-applets.sources https://samuelba.github.io/cosmic-applets/deb/cosmic-applets.sources
sudo apt update && sudo apt install cosmic-container-applet

# Fedora
sudo curl -fsSLo /etc/pki/rpm-gpg/RPM-GPG-KEY-cosmic-applets https://samuelba.github.io/cosmic-applets/cosmic-applets.asc
sudo curl -fsSLo /etc/yum.repos.d/cosmic-applets.repo https://samuelba.github.io/cosmic-applets/rpm/cosmic-applets.repo
sudo dnf install cosmic-container-applet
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
| **Panel** | An icon and how many containers run. It turns red when a container crashed, restarts over and over or fails its health check, and amber when no engine answers. The count and the colors can be turned off. The tooltip says how many run and what is wrong. |
| **Engines** | Docker's socket (`/var/run/docker.sock`, a rootless one or `DOCKER_HOST`) and rootless Podman's (`$XDG_RUNTIME_DIR/podman/podman.sock` or `CONTAINER_HOST`), listed together. When Podman's socket is off, **Start** turns on `podman.socket` for your user. Either engine can be turned off in the settings. |
| **Distroboxes** | Boxes made by distrobox or toolbox. The terminal button runs `distrobox enter` (or `toolbox enter`), which starts a stopped box first. A box unfolds to the apps it exported with `distrobox-export`, to start them from there. |
| **Compose stacks** | The containers of a compose project, under one row. Start and stop act on the whole stack, in the order its `depends_on` needs; it unfolds to its services. |
| **Containers** | Each one with how long it runs, its CPU and memory while the popup is open, or how it ended (stopped, killed, out of memory, failed with code 3). Unfolded: its image, health, published ports as links (`localhost:8080`) or addresses to copy, its addresses on each network, **Restart**, **Logs**, **Pin** and **Hide**. Stopped ones fold under their section. |
| **Disk** | What each engine keeps: images, build cache and volumes. **Clean up** (hover it for a summary) asks first, then removes untagged (dangling) images and, on Docker, the build cache no build uses. On Docker the question says how much build cache that frees. While it runs, a spinner shows under the row. When it finishes it tells you how much it freed, with a desktop notification if the popup is closed. It never removes containers, volumes or tagged images. |
| **Notifications** | When a container stops on its own with a failure, and when it turns unhealthy. Stopping it yourself, from the applet or with `docker stop`, is no crash. |

Shells and logs open in `xdg-terminal-exec` when it is installed, else in the first of COSMIC
Terminal, Ptyxis, GNOME Terminal, Konsole, kitty, Alacritty and foot that is there. The settings
choose another. The commands run without a shell, and only for names Docker accepts.

Docker's socket needs your user in the `docker` group. The applet says so when it is not.

## Build from source

Install Rust (the stable toolchain) and the development files for xkbcommon and Wayland
(`libxkbcommon-devel wayland-devel` on Fedora, `libxkbcommon-dev libwayland-dev` on Debian,
Ubuntu and Pop!_OS). Then build it and install it for your user, to try it in the panel:

```sh
cargo build --release -p cosmic-container-applet
mkdir -p target/bundle
cp -r target/release/cosmic-container-applet cosmic-container-applet/packaging target/bundle/
./cosmic-container-applet/install.sh --from target/bundle --force
```

Run these from the root of the repository.

| Crate | What it holds |
|---|---|
| `cosmic-container-applet` | The panel applet (libcosmic) |
| `cosmic-container-core` | Containers, stacks, exit codes, usage and crash detection, from the engine's answers |
| `cosmic-container-engine` | The Docker Engine API over a Unix socket, which Podman serves too, its event stream, and `podman.socket` over D-Bus |
| `cosmic-applet-update` | Release checks and signed self-updates, shared by the applets (in `common/crates`) |

`cargo test --workspace` runs the tests. They answer with a made-up engine on a Unix socket, so
they never touch your containers. To look at the applet without the panel:

```sh
# The popup and the panel button as pictures, from recorded answers
cargo run -p cosmic-container-applet --example snapshot -- /tmp/container-snapshots
# What this computer's engines say, live; it only reads
cargo run -p cosmic-container-engine --example overview
```

Docker is a trademark of Docker, Inc.; this applet is not affiliated with Docker, Podman or
distrobox.

## License

GPL-3.0-only, see [LICENSE](../LICENSE), like COSMIC's own applets. libcosmic is MPL-2.0.
