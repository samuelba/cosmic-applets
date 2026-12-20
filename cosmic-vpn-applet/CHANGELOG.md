# Changelog

## [0.4.1](https://github.com/samuelba/cosmic-applets/compare/cosmic-vpn-applet-v0.4.0...cosmic-vpn-applet-v0.4.1) (2026-12-20)


### Bug Fixes

* notify once about what all panels see, not once per panel ([4ea8765](https://github.com/samuelba/cosmic-applets/commit/4ea876546b334bfb1677730c95ac5bfe89c85334))
* **update:** look for a new release every six hours ([7641572](https://github.com/samuelba/cosmic-applets/commit/764157272e1761d453ed9613ce9d3ca3c7f162ab))
* **update:** look for a new release every six hours ([b812ad0](https://github.com/samuelba/cosmic-applets/commit/b812ad045b38c8dc793fe9d0e5e808062925cc06))

## [0.4.0](https://github.com/samuelba/cosmic-applets/compare/cosmic-vpn-applet-v0.3.1...cosmic-vpn-applet-v0.4.0) (2026-12-19)


### ⚠ BREAKING CHANGES

* **packaging:** the per-applet repositories at samuelba.dev/<applet>/deb and /rpm are gone. Installing the new .deb or .rpm once replaces the old repository file with the shared one.

### Features

* **packaging:** serve all applets from one apt and dnf repository (@samuelba) ([317fde6](https://github.com/samuelba/cosmic-applets/commit/317fde64545cf10e1ba9f7b421e6c5dc415fdae1))

## [0.3.1](https://github.com/samuelba/cosmic-applets/compare/cosmic-vpn-applet-v0.3.0...cosmic-vpn-applet-v0.3.1) (2026-12-18)


### Bug Fixes

* notify about a new release once, not once per panel (@samuelba) ([dadb4b8](https://github.com/samuelba/cosmic-applets/commit/dadb4b8343388ac16bb8002444a94d88d945b6a9))
* restart every panel's applet after an update, not only the updating one (@samuelba) ([5a23bbe](https://github.com/samuelba/cosmic-applets/commit/5a23bbe04610dd929350775a9a7ad7ff054f3268))

## [0.3.0](https://github.com/samuelba/cosmic-applets/compare/cosmic-vpn-applet-v0.2.0...cosmic-vpn-applet-v0.3.0) (2026-12-18)


### Features

* **vpn:** match the icon to the other applets (@samuelba) ([4a2ebd9](https://github.com/samuelba/cosmic-applets/commit/4a2ebd9519d0487b7d71b619d9afc68e122c0ed8))


### Bug Fixes

* **update:** exit with a failure so the panel restarts the applet (@samuelba) ([d397eb1](https://github.com/samuelba/cosmic-applets/commit/d397eb1435f2c61ddce2a3529e7370cd612da3f2))

## [0.2.0](https://github.com/samuelba/cosmic-applets/compare/cosmic-vpn-applet-v0.1.0...cosmic-vpn-applet-v0.2.0) (2026-12-15)


### Bug Fixes

* brace the tag prefix in the installers (@samuelba) ([7b39f04](https://github.com/samuelba/cosmic-applets/commit/7b39f04c2df48dff99578bd5d2277389c3e841a6))
* **update:** look for the applet's own releases, tagged cosmic-vpn-applet-v&lt;version&gt; (@samuelba) ([73ecdde](https://github.com/samuelba/cosmic-applets/commit/73ecdde13fc9e8fa9764ef53e48a29267cb2f99b))

## 0.1.0 (2026-12-14)


### Features

* **applet:** print the version with --version (@samuelba) ([af0749d](https://github.com/samuelba/cosmic-vpn-applet/commit/af0749d81abe0bc75fd095ffe3c4d556182c3ec2))
* **applet:** show Tailscale and NetBird in one panel applet (@samuelba) ([4fd9b12](https://github.com/samuelba/cosmic-vpn-applet/commit/4fd9b122ab9691778c35991fb710ee54793bfb44))
* **core:** add the VPN model and backend trait (@samuelba) ([ed9c49c](https://github.com/samuelba/cosmic-vpn-applet/commit/ed9c49cfb6083e247c9dea3d6a0ae985946bb66a))
* install with a script, or as a deb or rpm that keeps itself updated (@samuelba) ([da8f9ad](https://github.com/samuelba/cosmic-vpn-applet/commit/da8f9adec3a94d150aaf4d96a3191b30a549b7b7))
* **netbird:** talk to the NetBird daemon over gRPC (@samuelba) ([e0da17a](https://github.com/samuelba/cosmic-vpn-applet/commit/e0da17a413da398db81397a97b79ea77382899f2))
* **tailscale:** talk to tailscaled over the LocalAPI, with Taildrop (@samuelba) ([ab0afae](https://github.com/samuelba/cosmic-vpn-applet/commit/ab0afae15fd0322de0a22b585163918e6a11a159))
* **update:** check for releases and update script installs (@samuelba) ([6ef67bc](https://github.com/samuelba/cosmic-vpn-applet/commit/6ef67bcc264dcd9d8b1f1083384a2f7b76f6cdc4))

## Changelog
