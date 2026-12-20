# Changelog

## [0.2.1](https://github.com/samuelba/cosmic-applets/compare/cosmic-syncthing-applet-v0.2.0...cosmic-syncthing-applet-v0.2.1) (2026-12-20)


### Bug Fixes

* notify once about what all panels see, not once per panel ([4ea8765](https://github.com/samuelba/cosmic-applets/commit/4ea876546b334bfb1677730c95ac5bfe89c85334))
* **syncthing:** clear folder errors once Syncthing reports none ([5355475](https://github.com/samuelba/cosmic-applets/commit/53554751c6610f29221716cf1b7c7829be9d918b))
* **update:** look for a new release every six hours ([7641572](https://github.com/samuelba/cosmic-applets/commit/764157272e1761d453ed9613ce9d3ca3c7f162ab))
* **update:** look for a new release every six hours ([b812ad0](https://github.com/samuelba/cosmic-applets/commit/b812ad045b38c8dc793fe9d0e5e808062925cc06))

## [0.2.0](https://github.com/samuelba/cosmic-applets/compare/cosmic-syncthing-applet-v0.1.0...cosmic-syncthing-applet-v0.2.0) (2026-12-19)


### ⚠ BREAKING CHANGES

* **packaging:** the per-applet repositories at samuelba.dev/<applet>/deb and /rpm are gone. Installing the new .deb or .rpm once replaces the old repository file with the shared one.

### Features

* **packaging:** serve all applets from one apt and dnf repository (@samuelba) ([317fde6](https://github.com/samuelba/cosmic-applets/commit/317fde64545cf10e1ba9f7b421e6c5dc415fdae1))

## 0.1.0 (2026-12-19)


### Features

* **syncthing:** color the panel icons by status (@samuelba) ([b081c16](https://github.com/samuelba/cosmic-applets/commit/b081c16818fa3e55b1b01678714148fd34fdeb76))
* **syncthing:** read the status of Syncthing servers (@samuelba) ([4b8488b](https://github.com/samuelba/cosmic-applets/commit/4b8488b2e63be1a35e7afc6326e9e67c185e3b58))
* **syncthing:** show Syncthing servers in the panel and popup (@samuelba) ([5ed1332](https://github.com/samuelba/cosmic-applets/commit/5ed1332fce58eb00176a98236a6c8b39e83e2f6d))


### Bug Fixes

* **syncthing:** keep paused folders in alphabetical order (@samuelba) ([326efec](https://github.com/samuelba/cosmic-applets/commit/326efec4352f6822033a367767395de6c6523e21))
* **syncthing:** keep the folder list when a folder is paused (@samuelba) ([a5ca69d](https://github.com/samuelba/cosmic-applets/commit/a5ca69de986a787f6a4fd8baa9d7949644e52532))
* **syncthing:** share new servers' keys with the applets of other panels (@samuelba) ([2d1c388](https://github.com/samuelba/cosmic-applets/commit/2d1c388536e0c574886ac594052fa2552cc48be3))
* **syncthing:** trust this computer's Syncthing over HTTPS (@samuelba) ([8850b1d](https://github.com/samuelba/cosmic-applets/commit/8850b1d28b91594a7699267c1a469d051a44fd83))

## Changelog
