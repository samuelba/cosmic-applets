# Changelog

## [0.4.1](https://github.com/samuelba/cosmic-applets/compare/cosmic-weather-applet-v0.4.0...cosmic-weather-applet-v0.4.1) (2026-12-20)


### Bug Fixes

* **update:** look for a new release every six hours ([7641572](https://github.com/samuelba/cosmic-applets/commit/764157272e1761d453ed9613ce9d3ca3c7f162ab))
* **update:** look for a new release every six hours ([b812ad0](https://github.com/samuelba/cosmic-applets/commit/b812ad045b38c8dc793fe9d0e5e808062925cc06))

## [0.4.0](https://github.com/samuelba/cosmic-applets/compare/cosmic-weather-applet-v0.3.1...cosmic-weather-applet-v0.4.0) (2026-12-19)


### ⚠ BREAKING CHANGES

* **packaging:** the per-applet repositories at samuelba.dev/<applet>/deb and /rpm are gone. Installing the new .deb or .rpm once replaces the old repository file with the shared one.

### Features

* **packaging:** serve all applets from one apt and dnf repository (@samuelba) ([317fde6](https://github.com/samuelba/cosmic-applets/commit/317fde64545cf10e1ba9f7b421e6c5dc415fdae1))

## [0.3.1](https://github.com/samuelba/cosmic-applets/compare/cosmic-weather-applet-v0.3.0...cosmic-weather-applet-v0.3.1) (2026-12-18)


### Bug Fixes

* notify about a new release once, not once per panel (@samuelba) ([dadb4b8](https://github.com/samuelba/cosmic-applets/commit/dadb4b8343388ac16bb8002444a94d88d945b6a9))
* restart every panel's applet after an update, not only the updating one (@samuelba) ([5a23bbe](https://github.com/samuelba/cosmic-applets/commit/5a23bbe04610dd929350775a9a7ad7ff054f3268))

## [0.3.0](https://github.com/samuelba/cosmic-applets/compare/cosmic-weather-applet-v0.2.0...cosmic-weather-applet-v0.3.0) (2026-12-18)


### Bug Fixes

* **update:** exit with a failure so the panel restarts the applet (@samuelba) ([d397eb1](https://github.com/samuelba/cosmic-applets/commit/d397eb1435f2c61ddce2a3529e7370cd612da3f2))

## [0.2.0](https://github.com/samuelba/cosmic-applets/compare/cosmic-weather-applet-v0.1.0...cosmic-weather-applet-v0.2.0) (2026-12-17)


### Features

* **weather:** chart the wind and choose the chart's rows (@samuelba) ([3c47575](https://github.com/samuelba/cosmic-applets/commit/3c475755ae1d88ef198558c2fb623f2cced53700))

## 0.1.0 (2026-12-15)


### Features

* **meteoswiss:** read MeteoSwiss's local forecast and its list of points ([650f84b](https://github.com/samuelba/cosmic-applets/commit/650f84b5ca9de56569901d7e12cae849b3b4f3d3))
* **openmeteo:** read Open-Meteo's forecasts and find places by name ([a14af88](https://github.com/samuelba/cosmic-applets/commit/a14af8895e1d2cb74cd8eea0786b2089b873edcb))
* **weather-core:** model forecasts, units and what the providers share ([5da5aea](https://github.com/samuelba/cosmic-applets/commit/5da5aea69735052daa6bdb00998a8254e1f440d8))
* **weather:** choose how many days to show and chart the sunshine ([de063eb](https://github.com/samuelba/cosmic-applets/commit/de063eb4b7e45b19ff1d77e66d124bb156f6e006))
* **weather:** draw coloured icons for every condition, by day and by night ([7544802](https://github.com/samuelba/cosmic-applets/commit/75448024ad4984aa31c21be97b292400e4b7b969))
* **weather:** let a shooting star cross a clear night now and then ([24da317](https://github.com/samuelba/cosmic-applets/commit/24da317240c51dcc173d1a8eefd424ced2a1e96e))
* **weather:** paint a moving sky behind the weather ([6a1d04c](https://github.com/samuelba/cosmic-applets/commit/6a1d04cefa3882468fc377f671cf2f3e2d9e05f5))
* **weather:** show the weather in the panel and its forecast in a popup ([43ef3f7](https://github.com/samuelba/cosmic-applets/commit/43ef3f71897b17f9674a9c95ed3d93b44a18acc3))
* **weather:** switch places with arrows and dots on the sky ([fc11dbb](https://github.com/samuelba/cosmic-applets/commit/fc11dbb2a7c5381b1401a1f811a4b447fd63dc66))


### Bug Fixes

* brace the tag prefix in the installers ([7b39f04](https://github.com/samuelba/cosmic-applets/commit/7b39f04c2df48dff99578bd5d2277389c3e841a6))
* **weather:** draw the sunrise and sunset as large as the other details ([27711cc](https://github.com/samuelba/cosmic-applets/commit/27711cc69df72869465627a97779906b2b0920b2))

## Changelog
