# COSMIC applets

[![CI](https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml/badge.svg)](https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml)
[![License](https://img.shields.io/github/license/samuelba/cosmic-applets)](LICENSE)

Panel applets for the [COSMIC](https://system76.com/cosmic) desktop. Each one lives in its own
folder and is released, packaged and updated on its own.

| Applet | What it does | Install |
|---|---|---|
| [COSMIC VPN applet](cosmic-vpn-applet) | Tailscale and NetBird side by side: connect, pick an exit node, find a device, send it a file | `curl -fsSL https://samuelba.dev/cosmic-vpn-applet/install.sh \| sh` |
| [COSMIC weather applet](cosmic-weather-applet) | The weather in the panel and its forecast under a moving sky: MeteoSwiss for Switzerland, Open-Meteo for the rest of the world | `curl -fsSL https://samuelba.dev/cosmic-weather-applet/install.sh \| sh` |

## Layout

```
<applet>/
  crates/        the applet's Rust crates, members of the workspace in Cargo.toml
  packaging/     desktop entry, metainfo, icons, and the apt and dnf repository files
  install.sh     the per-user installer
  CHANGELOG.md   written by release-please
scripts/         packaging, signing and repository scripts, which take the applet's name or tag
packaging/       minisign.pub, the release key every applet's releases are signed with
```

`cargo test --workspace` tests every applet. release-please releases each applet from the
conventional commits that touch its folder, tagged `<applet>-v<version>`.

## License

GPL-3.0-only, see [LICENSE](LICENSE), like COSMIC's own applets.
