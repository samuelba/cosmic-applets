<h1 align="center">COSMIC command applet</h1>

<p align="center">
  <img src="packaging/icons/hicolor/scalable/apps/dev.samuelba.CosmicCommandApplet.svg" width="96" alt="The applet's icon: a menu card with a prompt, two rows and a toggle on a green tile">
</p>

<p align="center">
  <a href="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml"><img src="https://github.com/samuelba/cosmic-applets/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/samuelba/cosmic-applets/releases?q=cosmic-command-applet-v"><img src="https://img.shields.io/github/v/release/samuelba/cosmic-applets?filter=cosmic-command-applet-v*&label=release" alt="Latest release"></a>
  <a href="../LICENSE"><img src="https://img.shields.io/github/license/samuelba/cosmic-applets" alt="License"></a>
</p>

A panel applet for the [COSMIC](https://system76.com/cosmic) desktop with a menu you make
yourself. It can hold commands, toggles, folders, web pages, applications and text to copy, with
icons, separators and submenus. Each command shows how it went: a spinner while it runs, then its
exit code, its output and a history of runs. A notification tells you when one fails. The menu
opens from a keyboard shortcut too, and works without the mouse.

<p align="center">
  <img src="docs/popup.png" width="720" alt="The menu in the light theme with a running command, a failed one, two toggles, a submenu and an unfolded group of bookmarks, and in the dark theme the output of the failed command">
</p>

<p align="center">
  <img src="docs/panel.png" width="233" alt="The panel button when idle, while a command runs, in red after one failed, and with the time beside it, then the same without colors">
</p>

## Install

```sh
curl -fsSL https://samuelba.dev/cosmic-command-applet/install.sh | sh
```

The script installs the applet for your user, without sudo, to
`~/.local/bin/cosmic-command-applet`, with its desktop entry and icons. Then add it to the panel:
**COSMIC Settings → Desktop → Panel → Applets → Add applet → Commands**. Run the script again to
update. Uninstall with:

```sh
curl -fsSL https://samuelba.dev/cosmic-command-applet/install.sh | sh -s -- --uninstall
```

When `minisign` or `rsign` is installed, the script checks the release's signature before
installing anything.

### Pop!_OS, Ubuntu and Fedora

Install the `.deb` or `.rpm` from the
[latest release](https://github.com/samuelba/cosmic-applets/releases?q=cosmic-command-applet-v). It adds the
apt or dnf repository all the COSMIC applets share, so your package manager keeps the applet up to
date from then on, and installs the other applets by name (`sudo apt install cosmic-weather-applet`).
To add the repository without downloading a package first:

```sh
# Pop!_OS 24.04, Ubuntu 24.04+
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/cosmic-applets.asc https://samuelba.github.io/cosmic-applets/cosmic-applets.asc
sudo curl -fsSLo /etc/apt/sources.list.d/cosmic-applets.sources https://samuelba.github.io/cosmic-applets/deb/cosmic-applets.sources
sudo apt update && sudo apt install cosmic-command-applet

# Fedora
sudo curl -fsSLo /etc/pki/rpm-gpg/RPM-GPG-KEY-cosmic-applets https://samuelba.github.io/cosmic-applets/cosmic-applets.asc
sudo curl -fsSLo /etc/yum.repos.d/cosmic-applets.repo https://samuelba.github.io/cosmic-applets/rpm/cosmic-applets.repo
sudo dnf install cosmic-command-applet
```

The repository's metadata and the `.rpm` files are signed with the key in
[packaging/repo/cosmic-applets.asc](../packaging/repo/cosmic-applets.asc). To stop updates from
it, set `Enabled: no` in `/etc/apt/sources.list.d/cosmic-applets.sources` or `enabled=0` in
`/etc/yum.repos.d/cosmic-applets.repo`.

### Updates

The applet looks for a newer release every six hours and sends one notification per new version. When
it was installed with the script, the menu offers **Update**. That installs the new version in
place after checking that the release is signed by the release key, and the panel starts it
again. Installed from the `.deb` or `.rpm`, the applet leaves updates to apt or dnf and shows the
command to run. Turn the check off in the applet's settings (the gear in the menu).

### A keyboard shortcut

`cosmic-command-applet --open` opens the menu, or closes it when it is open. To give it a key, go
to **COSMIC Settings → Input Devices → Keyboard → Keyboard shortcuts → Custom shortcuts → Add
shortcut**, and use it as the command:

```sh
~/.local/bin/cosmic-command-applet --open   # installed with the script
cosmic-command-applet --open                # installed from the .deb or .rpm
```

The menu then opens on the screen you are on, by the panel, and takes the keyboard. When the
applet is in more than one panel, one of them answers. When it is in none, a notification says so.

## What it does

| | |
|---|---|
| **Commands** | Run through `/bin/sh -c` (or the shell in the settings or the item) in the background, or in a terminal, which can stay open afterwards with the exit code. A command can ask first, run in a folder, get variables of its own, and stop after a timeout. While it runs, a spinner and a stop button show on its row; stopping it stops what it started too. |
| **How it went** | After a run, its row tells you how it went: *Failed with 2 · 4.3 s*, *Timed out*, *Stopped*. **Output** shows the end of what it printed, with **Copy**, **Run again** and **Run in a terminal**. The history keeps the last 100 runs of every item. |
| **Notifications** | When a command that ran while the menu was closed fails, unless the item says never. When it works too, if the item or the settings ask for it. While the menu is open, the menu shows the result instead. |
| **Open** | A web page (`http`, `https`, `mailto`), a folder or file in its default application, an installed application by its desktop ID, or text to copy to the clipboard. |
| **Toggles** | A switch that runs one command to turn on and another to turn off. Its state comes from a check command (on when it exits with 0), run when the menu opens and every so often while it is open. Without a check, the applet remembers the state. |
| **Live labels** | A command whose first line of output stands next to an item's label, such as the VPN in use. |
| **Menus** | Submenus that open as a page with a way back, or that unfold in place. Separators, with a heading if you like. Items can be hidden without removing them. Icons come from the icon theme or a file, in the theme's color or tinted with the accent, green, amber or red. |
| **Keyboard** | Up and Down (or Tab) move, Enter, Space or Right runs or opens, Left or Backspace goes back, Esc goes back and then closes. 1 to 9 run the first nine rows. Typing anything else finds items at every level of the menu, with the submenus they are in. |
| **Panel** | The applet's icon, or one from the icon theme. A dot while a command runs. It turns red when one failed while the menu was closed, until you open the menu. Beside the icon, some text or the first line of a command's output, such as the time. The tooltip says what runs and what failed last. |
| **Editor** | **Edit the menu** opens a window with the menu as a tree and a form for the item you pick. Add, remove, duplicate, move and indent items, choose icons from the icon theme or applications from a list, and try a command, check or live label before saving. Undo and redo, import and export of a `.toml` file. Ctrl+S saves, Ctrl+Q closes; closing the window saves too. |

The commands run as you, with your `PATH` and `~/.local/bin`, in a session of their own without a
terminal. `/bin/sh -c` does not read `~/.bashrc`: for its functions and aliases, choose the shell
`bash -ic`, in the settings for every command or in the editor for one. Loading `~/.bashrc` can
take a moment, so toggle checks and live labels are quicker with the default. Terminals open in
`xdg-terminal-exec` when it is installed, else in the first of COSMIC Terminal, Ptyxis, GNOME
Terminal, Konsole, kitty, Alacritty and foot that is there. The settings choose another.

## The menu file

The menu is `~/.config/cosmic-command-applet/menu.toml`. The applet writes a starter menu there the
first time, and reloads the menu whenever the file changes, so you can edit it by hand or with the
editor. When the file has a mistake, the menu keeps the last good version and shows the mistake
with its line, and a key it does not know is a warning. The editor writes the file anew, which
loses comments; the file before it is kept as `menu.toml.bak`.

<p align="center">
  <img src="docs/editor.png" width="720" alt="The editor window in the dark theme: the menu as a tree on the left, and on the right the form of a command that failed, with its error, its label, icon, color and tooltip">
</p>

Each `[[item]]` has a `label` and one of `run`, `open`, `toggle`, `items` or `separator`, which
says what it is:

```toml
[[item]]
label = "Projects"
icon = "folder-symbolic"
open = { path = "~/projects" }

[[item]]
label = "Deploy to staging"
icon = "send-to-symbolic"
tooltip = "make deploy in ~/projects/shop"
run = "make deploy"
cwd = "~/projects/shop"
shell = "bash -ic"     # has ~/.bashrc's functions and aliases; the settings' shell when left out
env = { STAGE = "staging" }
timeout = 600          # seconds
notify = "always"      # error (the default), always or never

[[item]]
separator = "Network"  # or true, for a line without a heading

[[item]]
label = "VPN"
icon = "network-vpn-symbolic"
tint = "accent"        # accent, success, warning or destructive
toggle = { on = "nmcli c up work", off = "nmcli c down work", check = "nmcli -t c show --active | grep -q ^work:", every = 10 }
live = { command = "nmcli -t -f NAME c show --active | head -1", every = 30 }

[[item]]
label = "System"
icon = "applications-system-symbolic"

[[item.items]]
label = "Update"
run = "sudo apt update && sudo apt upgrade"
terminal = true
hold = true            # the terminal stays open afterwards

[[item.items]]
label = "Reboot"
run = "systemctl reboot"
confirm = true         # asks first
outcome = "never"      # its row does not say how it went: always (the default), error or never

[[item]]
label = "Bookmarks"
inline = true          # unfolds in place instead of opening a page
items = [
  { label = "Pull requests", open = { url = "https://github.com/pulls" } },
  { label = "Files", open = { app = "com.system76.CosmicFiles" } },
  { label = "Copy my e-mail address", open = { copy = "me@example.com" } },
]
```

| Key | For | What it does |
|---|---|---|
| `label` | every item but separators | The text in the menu |
| `icon` | every item | An icon name from the theme, or a path to an image file (starting with `/` or `~`) |
| `tint` | every item | `accent`, `success`, `warning` or `destructive` |
| `tooltip` | every item | Shown when the pointer rests on the item |
| `hidden` | every item | `true` leaves it out of the menu |
| `id` | every item | Names the item for its history and a remembered toggle state. Made from the label when left out |
| `run` | commands | The command line, run by the shell |
| `cwd`, `env`, `timeout` | commands | Its folder, its variables, and the seconds after which it is stopped |
| `shell` | commands | The shell it runs with instead of the one in the settings, such as `bash -ic` |
| `terminal`, `hold` | commands | Run it in a terminal, and keep the terminal open afterwards |
| `confirm` | commands | Ask before running it |
| `notify` | commands | `error`, `always` or `never` |
| `outcome` | commands | When its row says how it went: `always`, `error` or `never` |
| `open` | open items | One of `url`, `path`, `app` (a desktop ID) or `copy` (text) |
| `toggle` | toggles | `on` and `off` commands, an optional `check` command and how often it runs (`every`, in seconds, 30 by default) |
| `live` | every item | A `command` whose first line of output stands next to the label, and `every` |
| `items`, `inline` | submenus | The items in it, and whether it unfolds in place |
| `separator` | separators | `true`, or a heading |

The history is in `~/.local/state/cosmic-command-applet/history.jsonl`, and the state of toggles
without a check in `toggles.json` next to it. The settings can point the applet at another menu
file.

## Build from source

Install Rust (the stable toolchain) and the development files for xkbcommon and Wayland
(`libxkbcommon-devel wayland-devel` on Fedora, `libxkbcommon-dev libwayland-dev` on Debian,
Ubuntu and Pop!_OS). Then build it and install it for your user, to try it in the panel:

```sh
cargo build --release -p cosmic-command-applet
mkdir -p target/bundle
cp -r target/release/cosmic-command-applet cosmic-command-applet/packaging target/bundle/
./cosmic-command-applet/install.sh --from target/bundle --force
```

Run these from the root of the repository.

| Crate | What it holds |
|---|---|
| `cosmic-command-applet` | The panel applet and the editor window (libcosmic) |
| `cosmic-command-core` | The menu, its file, edits of the tree, finding items, runs and their history |
| `cosmic-command-runner` | Running commands in the background or a terminal, and opening pages, folders and applications |
| `cosmic-applet-terminal` | Finding the terminal and the programs on `PATH`, shared by the applets (in `common/crates`) |
| `cosmic-applet-update` | Release checks and signed self-updates, shared by the applets (in `common/crates`) |

`cargo test --workspace` runs the tests. To look at the applet without the panel:

```sh
# The menu, the panel button, the overlay and the editor as pictures, in light and dark
cargo run -p cosmic-command-applet --example snapshot -- /tmp/command-snapshots
# The editor on a menu file of your choice
cargo run -p cosmic-command-applet -- --edit /tmp/menu.toml
```

## License

GPL-3.0-only, see [LICENSE](../LICENSE), like COSMIC's own applets. libcosmic is MPL-2.0.
