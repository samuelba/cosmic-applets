# Changelog

## [0.3.1](https://github.com/samuelba/cosmic-applets/compare/cosmic-network-applet-v0.3.0...cosmic-network-applet-v0.3.1) (2026-12-20)


### Bug Fixes

* **update:** look for a new release every six hours ([7641572](https://github.com/samuelba/cosmic-applets/commit/764157272e1761d453ed9613ce9d3ca3c7f162ab))
* **update:** look for a new release every six hours ([b812ad0](https://github.com/samuelba/cosmic-applets/commit/b812ad045b38c8dc793fe9d0e5e808062925cc06))

## [0.3.0](https://github.com/samuelba/cosmic-applets/compare/cosmic-network-applet-v0.2.1...cosmic-network-applet-v0.3.0) (2026-12-19)


### ⚠ BREAKING CHANGES

* **packaging:** the per-applet repositories at samuelba.dev/<applet>/deb and /rpm are gone. Installing the new .deb or .rpm once replaces the old repository file with the shared one.

### Features

* **packaging:** serve all applets from one apt and dnf repository (@samuelba) ([317fde6](https://github.com/samuelba/cosmic-applets/commit/317fde64545cf10e1ba9f7b421e6c5dc415fdae1))

## [0.2.1](https://github.com/samuelba/cosmic-applets/compare/cosmic-network-applet-v0.2.0...cosmic-network-applet-v0.2.1) (2026-12-18)


### Bug Fixes

* notify about a new release once, not once per panel (@samuelba) ([dadb4b8](https://github.com/samuelba/cosmic-applets/commit/dadb4b8343388ac16bb8002444a94d88d945b6a9))
* restart every panel's applet after an update, not only the updating one (@samuelba) ([5a23bbe](https://github.com/samuelba/cosmic-applets/commit/5a23bbe04610dd929350775a9a7ad7ff054f3268))

## [0.2.0](https://github.com/samuelba/cosmic-applets/compare/cosmic-network-applet-v0.1.1...cosmic-network-applet-v0.2.0) (2026-12-18)


### Features

* **network:** color a connected interface's or VPN's icon in the accent (@samuelba) ([efe2f72](https://github.com/samuelba/cosmic-applets/commit/efe2f72eb6975f4f40d1ca921fbe7ce28b7fbdf6))
* **network:** let interfaces be given labels of their own (@samuelba) ([fd1809a](https://github.com/samuelba/cosmic-applets/commit/fd1809a96b29e32a6e367088fbb13c01b7d928f1))
* **network:** show the Wi-Fi network's name in the panel (@samuelba) ([9e1ab57](https://github.com/samuelba/cosmic-applets/commit/9e1ab57857cd57fcbbf56bba17fbac1049e66190))


### Bug Fixes

* **update:** exit with a failure so the panel restarts the applet (@samuelba) ([d397eb1](https://github.com/samuelba/cosmic-applets/commit/d397eb1435f2c61ddce2a3529e7370cd612da3f2))

## [0.1.1](https://github.com/samuelba/cosmic-applets/compare/cosmic-network-applet-v0.1.0...cosmic-network-applet-v0.1.1) (2026-12-17)


### Bug Fixes

* **network:** show a key for VPNs and a padlock for secured Wi-Fi (@samuelba) ([5a5242c](https://github.com/samuelba/cosmic-applets/commit/5a5242c62502a24913da7362b36338a72f1af7f6))

## 0.1.0 (2026-12-16)


### Features

* **network-core:** tell the applet about the radios and the sign-in page ([69ced2f](https://github.com/samuelba/cosmic-applets/commit/69ced2f033d8a9b30be602f496d37c2a2e532eab))
* **network-core:** work out which profiles, networks and VPNs to show ([71c9c02](https://github.com/samuelba/cosmic-applets/commit/71c9c02b53cc18ff1628b7df06bfb7d7b976d4e9))
* **network-manager:** follow NetworkManager and switch its connections ([5142ad4](https://github.com/samuelba/cosmic-applets/commit/5142ad4631a1af928c34d4a9e78f59d0757dec0c))
* **network:** show a link-local address only when there is no other ([6b5e228](https://github.com/samuelba/cosmic-applets/commit/6b5e228eb0084ce7b4e1404cd05ab9c812450825))
* **network:** show connections in the panel and switch their profiles ([54f4fa2](https://github.com/samuelba/cosmic-applets/commit/54f4fa235581aaa75d37bf95908d3fe19c4ecc90))

## Changelog
