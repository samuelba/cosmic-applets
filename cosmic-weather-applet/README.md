<h1 align="center">COSMIC weather applet</h1>

<p align="center">
  <img src="packaging/icons/hicolor/scalable/apps/dev.samuelba.CosmicWeatherApplet.svg" width="96" alt="The applet's icon: the sun behind a cloud">
</p>

<p align="center">
  <a href="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml"><img src="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/samuelba/cosmic-applets/releases?q=cosmic-weather-applet-v"><img src="https://img.shields.io/github/v/release/samuelba/cosmic-applets?filter=cosmic-weather-applet-v*&label=release" alt="Latest release"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/samuelba/cosmic-applets" alt="License"></a>
</p>

A panel applet for the [COSMIC](https://system76.com/cosmic) desktop that shows the weather. The
panel shows what you choose: the temperature, the chance of rain, the wind, the next sunrise.
Click it for the hours and the days ahead, under a sky that looks like the one outside.

Places in Switzerland get [MeteoSwiss](https://www.meteoswiss.admin.ch)'s local forecast, the one
behind its website and app. The rest of the world gets [Open-Meteo](https://open-meteo.com)'s.

<p align="center">
  <img src="docs/popup.png" width="880" alt="The popup in the light and the dark theme: the weather of the moment over its sky, an hourly chart, the days ahead and the day's details">
</p>

<p align="center">
  <img src="docs/skies.png" width="880" alt="Six of the popup's skies: fair-weather clouds, a clear night with the moon, dusk, a thunderstorm, snow at night and high clouds">
</p>

## Install

```sh
curl -fsSL https://samuelba.dev/cosmic-weather-applet/install.sh | sh
```

The script installs the applet for your user, without sudo, to
`~/.local/bin/cosmic-weather-applet`, with its desktop entry and icons. Then add it to the panel:
**COSMIC Settings → Desktop → Panel → Applets → Add applet → Weather**. Run the script again to
update. Uninstall with:

```sh
curl -fsSL https://samuelba.dev/cosmic-weather-applet/install.sh | sh -s -- --uninstall
```

When `minisign` or `rsign` is installed, the script checks the release's signature before
installing anything.

Open the popup and search for a place to add your first one.

### Pop!_OS, Ubuntu and Fedora

Install the `.deb` or `.rpm` from the
[latest release](https://github.com/samuelba/cosmic-applets/releases?q=cosmic-weather-applet-v).
It adds the applet's apt or dnf repository, so your package manager keeps the applet up to date
from then on. To add the repository without downloading a package first:

```sh
# Pop!_OS 24.04, Ubuntu 24.04+
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/cosmic-weather-applet.asc https://samuelba.github.io/cosmic-applets/cosmic-weather-applet/cosmic-weather-applet.asc
sudo curl -fsSLo /etc/apt/sources.list.d/cosmic-weather-applet.sources https://samuelba.github.io/cosmic-applets/cosmic-weather-applet/deb/cosmic-weather-applet.sources
sudo apt update && sudo apt install cosmic-weather-applet

# Fedora
sudo curl -fsSLo /etc/pki/rpm-gpg/RPM-GPG-KEY-cosmic-weather-applet https://samuelba.github.io/cosmic-applets/cosmic-weather-applet/cosmic-weather-applet.asc
sudo curl -fsSLo /etc/yum.repos.d/cosmic-weather-applet.repo https://samuelba.github.io/cosmic-applets/cosmic-weather-applet/rpm/cosmic-weather-applet.repo
sudo dnf install cosmic-weather-applet
```

The repositories' metadata and the `.rpm` files are signed with the key in
[packaging/repo/cosmic-weather-applet.asc](packaging/repo/cosmic-weather-applet.asc). To stop
updates from them, set `Enabled: no` in `/etc/apt/sources.list.d/cosmic-weather-applet.sources`
or `enabled=0` in `/etc/yum.repos.d/cosmic-weather-applet.repo`.

### Updates

The applet looks for a newer release once a day and sends one notification per new version. When
it was installed with the script, the popup offers **Update**. That installs the new version in
place after checking that the release is signed by the release key, and the panel starts it
again. Installed from the `.deb` or `.rpm`, the applet leaves updates to apt or dnf and shows the
command to run. Turn the check off in the applet's settings (the gear in the popup).

## What it shows

| | |
|---|---|
| **Panel** | The weather's icon and the temperature, and whatever else you switch on: the weather in words, the day's high and low, the chance of rain, the amount of rain, the wind, the gusts, the next sunrise or sunset, the felt temperature. You choose their order. A vertical panel shows the icon and the temperature. |
| **Now** | The temperature, the weather in words and the day's high and low, over the sky of the moment. |
| **Warnings** | MeteoSwiss's warnings for the place, with their level and until when they hold. |
| **Hours** | A chart of the chosen day: the weather and the wind every three hours, the minutes of sunshine in each hour, the temperature, the precipitation with the range it may fall in, and the chance of it. Night is shaded. The chart is as tall on a dry day as on a wet one. |
| **Days** | The days ahead, as many as you choose up to what the source forecasts, each with its weather, its precipitation and a bar from its low to its high. Click a day to see its hours and details. |
| **Details** | Wind and gusts, precipitation, sunrise and sunset, hours of sunshine, and the humidity and UV index where the source has them. |

### The sky

The top of the popup is painted from the weather: the sky's colour from the height of the sun,
the sun or the moon in its phase, twinkling stars and now and then a shooting star, clouds that
drift with the wind, fog, rain, snow and lightning. A clear day has nothing that moves. It moves only while the popup is open. **Moving sky** in the settings makes it stand
still.

### Settings

The gear in the popup opens them.

* **Places.** Search by name, or by postal code for Switzerland, and add as many as you like.
  The arrows and dots at the top right of the popup switch between them.
* **Source.** *Automatic* uses MeteoSwiss in Switzerland and Open-Meteo elsewhere. You can force
  either one.
* **Days ahead.** From 3 to 16 days, as far as the source goes: MeteoSwiss forecasts 6 days,
  Open-Meteo 16.
* **Chart.** Show or hide the wind and the sunshine in the chart of the hours.
* **Units.** °C or °F; km/h, m/s, mph, knots or Beaufort; mm or inches; a 24-hour clock or not.
  The first place you add sets them by its country.
* **Refresh.** How often the forecast is fetched, from every 5 minutes to every hour. A source
  that says how long its forecast holds is not asked earlier.

## Where the weather comes from

The applet needs no account and no key. To fetch a forecast it sends the place to the source:
the id of the MeteoSwiss point, or the coordinates. The last forecast of each place is kept in
`~/.cache/cosmic-weather-applet`, so the panel fills at login and when you are offline.

| Source | Used for | Terms |
|---|---|---|
| [MeteoSwiss](https://www.meteoswiss.admin.ch) | The local forecast and the warnings for Swiss places, from the service behind MeteoSwiss's own app, and the list of places from its [open data](https://opendatadocs.meteoswiss.ch/). | Source: MeteoSwiss. |
| [Open-Meteo](https://open-meteo.com) | The forecast for the rest of the world, and finding places by name. | Free for non-commercial use, up to 10,000 requests a day; data under [CC BY 4.0](https://open-meteo.com/en/license). |

MeteoSwiss does not document the service behind its app, so it may change without notice. When
it does not answer, the applet shows MeteoSwiss's ICON-CH model through Open-Meteo instead, and
says so in the popup.

## Build from source

Install Rust (the stable toolchain) and the development files for xkbcommon and Wayland
(`libxkbcommon-devel wayland-devel` on Fedora, `libxkbcommon-dev libwayland-dev` on Debian,
Ubuntu and Pop!_OS). Then build it and install it for your user, to try it in the panel:

```sh
cargo build --release -p cosmic-weather-applet
mkdir -p target/bundle
cp -r target/release/cosmic-weather-applet cosmic-weather-applet/packaging target/bundle/
./cosmic-weather-applet/install.sh --from target/bundle --force
```

Run these from the root of the repository.

| Crate | What it holds |
|---|---|
| `cosmic-weather-applet` | The panel applet (libcosmic), with the sky's painter in `src/scene` |
| `cosmic-weather-core` | The forecast the applet shows, units, and the `Provider` trait both sources implement |
| `cosmic-weather-meteoswiss` | MeteoSwiss's local forecast and its list of places |
| `cosmic-weather-openmeteo` | Open-Meteo's forecast and its search for places |
| `cosmic-applet-update` | Release checks and signed self-updates, shared by the applets (in `common/crates`) |

`cargo test --workspace` runs the tests. They run against recorded answers, so they need no
network. To look at the applet without the panel:

```sh
# The popup and the panel button as pictures, from recorded forecasts
cargo run -p cosmic-weather-applet --example snapshot -- /tmp/weather-snapshots
# Every sky as a picture, and how long painting takes
cargo run --release -p cosmic-weather-applet --example skies -- /tmp/weather-skies
# What the sources say right now
cargo run -p cosmic-weather-meteoswiss --example forecast -- 8052
cargo run -p cosmic-weather-openmeteo --example forecast -- "New York"
```

`COSMIC_WEATHER_DEMO=heavy-snow,night` makes the applet show that weather whatever the forecast
says, to see a sky that is not outside today.

The icons are drawn in `design/icons`: `parts.svg` holds the sun, the moon, the clouds and what
falls from them, and `compose.py` puts them together into the icons in the applet's `icons`
folder.

## License

GPL-3.0-only, see [LICENSE](../LICENSE), like COSMIC's own applets. libcosmic is MPL-2.0.
