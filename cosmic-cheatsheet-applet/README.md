<h1 align="center">COSMIC cheat sheet applet</h1>

<p align="center">
  <img src="packaging/icons/hicolor/scalable/apps/dev.samuelba.CosmicCheatsheetApplet.svg" width="96" alt="The applet's icon: a key cap beside three list lines on a rose tile">
</p>

<p align="center">
  <a href="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml"><img src="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/samuelba/cosmic-applets/releases?q=cosmic-cheatsheet-applet-v"><img src="https://img.shields.io/github/v/release/samuelba/cosmic-applets?filter=cosmic-cheatsheet-applet-v*&label=release" alt="Latest release"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/samuelba/cosmic-applets" alt="License"></a>
</p>

A panel applet for the [COSMIC](https://system76.com/cosmic) desktop with a cheat sheet of the
keyboard shortcuts that apply on your computer: COSMIC's own, the ones you changed, your custom
commands, and notes of your own about the shortcuts of other apps. Find one by its name, even with
a typo, or by its keys. Change, add and remove keys right there, with a question before keys are
taken from another shortcut. The sheet follows changes made in COSMIC Settings as they happen.

<p align="center">
  <img src="docs/popup.png" width="720" alt="In the light theme, a search for the keys Super+Shift lists the shortcuts that use them, with Super and Shift lit in their key caps. In the dark theme, a search for terminal lights up the word in Open a terminal, which is unfolded and its keys are being changed to Super+Q, which Close the window uses, with Cancel and Replace">
</p>

<p align="center">
  <img src="docs/panel.png" width="108" alt="The panel button, a key cap beside a list, in the light and the dark theme">
</p>

## Install

```sh
curl -fsSL https://samuelba.dev/cosmic-cheatsheet-applet/install.sh | sh
```

The script installs the applet for your user, without sudo, to
`~/.local/bin/cosmic-cheatsheet-applet`, with its desktop entry and icons. Then add it to the
panel: **COSMIC Settings → Desktop → Panel → Applets → Add applet → Cheat sheet**. Run the script
again to update. Uninstall with:

```sh
curl -fsSL https://samuelba.dev/cosmic-cheatsheet-applet/install.sh | sh -s -- --uninstall
```

When `minisign` or `rsign` is installed, the script checks the release's signature before
installing anything.

### Pop!_OS, Ubuntu and Fedora

Install the `.deb` or `.rpm` from the
[latest release](https://github.com/samuelba/cosmic-applets/releases?q=cosmic-cheatsheet-applet-v).
It adds the apt or dnf repository all the COSMIC applets share, so your package manager keeps the
applet up to date from then on, and installs the other applets by name
(`sudo apt install cosmic-weather-applet`). To add the repository without downloading a package
first:

```sh
# Pop!_OS 24.04, Ubuntu 24.04+
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/cosmic-applets.asc https://samuelba.github.io/cosmic-applets/cosmic-applets.asc
sudo curl -fsSLo /etc/apt/sources.list.d/cosmic-applets.sources https://samuelba.github.io/cosmic-applets/deb/cosmic-applets.sources
sudo apt update && sudo apt install cosmic-cheatsheet-applet

# Fedora
sudo curl -fsSLo /etc/pki/rpm-gpg/RPM-GPG-KEY-cosmic-applets https://samuelba.github.io/cosmic-applets/cosmic-applets.asc
sudo curl -fsSLo /etc/yum.repos.d/cosmic-applets.repo https://samuelba.github.io/cosmic-applets/rpm/cosmic-applets.repo
sudo dnf install cosmic-cheatsheet-applet
```

The repository's metadata and the `.rpm` files are signed with the key in
[packaging/repo/cosmic-applets.asc](../packaging/repo/cosmic-applets.asc). To stop updates from
it, set `Enabled: no` in `/etc/apt/sources.list.d/cosmic-applets.sources` or `enabled=0` in
`/etc/yum.repos.d/cosmic-applets.repo`.

### Updates

The applet looks for a newer release every six hours and sends one notification per new version.
When it was installed with the script, the sheet offers **Update**. That installs the new version
in place after checking that the release is signed by the release key, and the panel starts it
again. Installed from the `.deb` or `.rpm`, the applet leaves updates to apt or dnf and shows the
command to run. Turn the check off in the applet's settings (the gear at the bottom of the sheet).

### A keyboard shortcut

`cosmic-cheatsheet-applet --open` opens the sheet, or closes it when it is open. To give it a key,
use **New shortcut…** at the end of the sheet's Custom section, or **COSMIC Settings → Input
Devices → Keyboard → Keyboard shortcuts → Custom shortcuts → Add shortcut**, with the command:

```sh
~/.local/bin/cosmic-cheatsheet-applet --open   # installed with the script
cosmic-cheatsheet-applet --open                # installed from the .deb or .rpm
```

The sheet then opens on the screen you are on, by the panel, and takes the keyboard. When the
applet is in more than one panel, one of them answers. When it is in none, a notification says so.

## What it does

| | |
|---|---|
| **Sheet** | Every shortcut COSMIC has, in the sections and with the names COSMIC Settings uses: Navigate, Move windows, Manage windows, Window tiling, System, Accessibility and Custom. Each row shows its keys as key caps, and a dot when you changed them. Sections can be hidden in the settings. |
| **Search** | Type in the field at the top. A shortcut is found by its name, its section and what a command runs, with a typo or two (`trmnl` finds *Open a terminal*). Keys such as `Super+Shift` find every shortcut that uses them, and keys nothing uses say so: *Super+Ctrl+K is free.* `Win`, `Meta`, `Control` and `Esc` work too. What matched lights up in the accent colour: the letters of a name, and the key caps. A shortcut with several keys shows the ones that matched. |
| **Change** | Click a shortcut, or press Enter on it, to see all its keys. The pencil changes keys, the minus removes them, **Add keys** adds more, **Reset** brings back COSMIC's. A removed default stays listed, faded, to bind again. When the keys belong to another shortcut, the sheet asks before it takes them. |
| **Your commands** | **New shortcut…** at the end of Custom runs a command of your choice from keys of your choice, as COSMIC Settings' custom shortcuts do. **Delete** removes one again. |
| **Notes** | Shortcuts of other apps, for the sheet only: an app, what the keys do, and the keys, such as `Ctrl+Shift+T`. Commas separate alternatives and spaces separate steps (`Ctrl+K Ctrl+S`). They are listed by app, below COSMIC's. |
| **Keyboard** | From the search, Up and Down (or Tab) move, Enter unfolds the row, Esc clears the search, then folds the row, then goes back, then closes. |

Keys are typed, such as `Super+Shift+T`, `Ctrl+Alt+Delete` or `Super` on its own, and taken with
Enter. Pressing them would not work: COSMIC runs its own shortcuts before an applet sees the keys,
and an applet cannot hold them back as COSMIC Settings does.

### What it changes

Only your own shortcuts: `~/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom`, the
same file COSMIC Settings writes, which COSMIC applies at once. A change made in either shows in
the other. COSMIC's defaults stay as they are, so **Reset** always brings them back. Removing a
default writes `Disable` for its keys, as COSMIC Settings does. Your notes and the applet's
settings are kept in `~/.config/cosmic/dev.samuelba.CosmicCheatsheetApplet`.

## Build from source

Install Rust (the stable toolchain) and the development files for xkbcommon and Wayland
(`libxkbcommon-devel wayland-devel` on Fedora, `libxkbcommon-dev libwayland-dev` on Debian,
Ubuntu and Pop!_OS). Then build it and install it for your user, to try it in the panel:

```sh
cargo build --release -p cosmic-cheatsheet-applet
mkdir -p target/bundle
cp -r target/release/cosmic-cheatsheet-applet cosmic-cheatsheet-applet/packaging target/bundle/
./cosmic-cheatsheet-applet/install.sh --from target/bundle --force
```

Run these from the root of the repository.

| Crate | What it holds |
|---|---|
| `cosmic-cheatsheet-applet` | The panel applet (libcosmic) |
| `cosmic-cheatsheet-core` | The sheet's entries, their names and sections, the search, and the edits of your shortcuts |
| `cosmic-applet-update` | Release checks and signed self-updates, shared by the applets (in `common/crates`) |

The shortcuts are read and written with `cosmic-settings-config` from cosmic-settings-daemon, the
crate COSMIC Settings uses. `cargo test --workspace` runs the tests. To look at the applet without
the panel:

```sh
# The sheet, searches, a shortcut being changed, the settings, the notes and a new shortcut, as
# pictures in light and dark
cargo run -p cosmic-cheatsheet-applet --example snapshot -- /tmp/cheatsheet-snapshots
```

## License

GPL-3.0-only, see [LICENSE](../LICENSE), like COSMIC's own applets. The sections and names of the
shortcuts follow COSMIC Settings (GPL-3.0-only). libcosmic and cosmic-settings-config are MPL-2.0.
