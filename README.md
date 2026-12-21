<h1 align="center">COSMIC applets</h1>

<p align="center">
  <img src="docs/icon.svg" width="128" alt="The icon: a panel with three applets, the middle one with its popup open on a ringed planet">
</p>

<p align="center">
  <a href="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml"><img src="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/samuelba/cosmic-applets" alt="License"></a>
</p>

Panel applets for the [COSMIC](https://system76.com/cosmic) desktop. Each one lives in its own
folder and is released, packaged and updated on its own.

| Applet | What it does | Install |
|---|---|---|
| [COSMIC VPN applet](cosmic-vpn-applet) | Tailscale and NetBird side by side: connect, pick an exit node, find a device, send it a file | `curl -fsSL https://samuelba.dev/cosmic-vpn-applet/install.sh \| sh` |
| [COSMIC weather applet](cosmic-weather-applet) | The weather in the panel and its forecast under a moving sky: MeteoSwiss for Switzerland, Open-Meteo for the rest of the world | `curl -fsSL https://samuelba.dev/cosmic-weather-applet/install.sh \| sh` |
| [COSMIC network applet](cosmic-network-applet) | Ethernet, Wi-Fi and VPN side by side: switch an interface's connection profile from the panel, with VPN passwords from the keyring | `curl -fsSL https://samuelba.dev/cosmic-network-applet/install.sh \| sh` |
| [COSMIC Syncthing applet](cosmic-syncthing-applet) | Syncthing's folders and devices on this computer and other servers: pause, resume and rescan from the panel, with API keys in the keyring | `curl -fsSL https://samuelba.dev/cosmic-syncthing-applet/install.sh \| sh` |
| [COSMIC containers applet](cosmic-container-applet) | Distroboxes, compose stacks and containers of Docker and Podman: start, stop, open a shell or the logs, see ports, CPU and memory, and hear when one crashes | `curl -fsSL https://samuelba.dev/cosmic-container-applet/install.sh \| sh` |
| [COSMIC command applet](cosmic-command-applet) | A menu of your own commands, toggles, folders, pages and applications: see how each command went, with its output and a history, hear when one fails, and open the menu from a keyboard shortcut | `curl -fsSL https://samuelba.dev/cosmic-command-applet/install.sh \| sh` |
| [COSMIC cheat sheet applet](cosmic-cheatsheet-applet) | COSMIC's keyboard shortcuts as a cheat sheet: find one by name or by keys, change, add and remove keys with a question before keys are taken, add commands of your own, and keep notes on other apps' shortcuts | `curl -fsSL https://samuelba.dev/cosmic-cheatsheet-applet/install.sh \| sh` |

## Layout

```
<applet>/
  crates/        the applet's Rust crates, members of the workspace in Cargo.toml
  packaging/     desktop entry, metainfo and icons
  install.sh     the per-user installer
  CHANGELOG.md   written by release-please
scripts/         packaging, signing and repository scripts, which take the applet's name or tag
packaging/       minisign.pub, the release key every applet's releases are signed with, and repo/,
                 the apt and dnf repository the applets share and the packages' scripts that add it
```

`cargo test --workspace` tests every applet. release-please releases each applet from the
conventional commits that touch its folder, tagged `<applet>-v<version>`.

## License

GPL-3.0-only, see [LICENSE](LICENSE), like COSMIC's own applets.
