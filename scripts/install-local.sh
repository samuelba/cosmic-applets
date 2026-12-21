#!/usr/bin/env bash
# Builds applets from this checkout and installs them for the current user, to try them in the
# panel. Then stops the running copy, so the panel starts the new binary.
#
#   scripts/install-local.sh network            # or cosmic-network-applet
#   scripts/install-local.sh network vpn weather
#
# It installs with the applet's own install.sh --from, so the files land where a release puts
# them: ~/.local/bin and ~/.local/share. A release installed later replaces the build.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

die() {
    printf 'install-local: %s\n' "$*" >&2
    exit 1
}

[[ $# -ge 1 ]] || die "usage: install-local.sh <applet>..., e.g. network, vpn, weather, syncthing, container, command or cheatsheet"

applets=()
for name in "$@"; do
    applet="$name"
    [[ "$applet" == cosmic-*-applet ]] || applet="cosmic-$name-applet"
    [[ "$applet" =~ ^[a-z0-9-]+$ && -f "$applet/crates/$applet/Cargo.toml" ]] ||
        die "there is no applet $name"
    applets+=("$applet")
done

packages=()
for applet in "${applets[@]}"; do
    packages+=(-p "$applet")
done
cargo build --release "${packages[@]}"

bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
for applet in "${applets[@]}"; do
    # A folder of its own, so no other applet's packaging files end up in it.
    bundle="$root/target/bundle-local/$applet"
    rm -rf "$bundle"
    mkdir -p "$bundle"
    cp target/release/"$applet" "$bundle/"
    cp -r "$applet/packaging" "$bundle/"
    "./$applet/install.sh" --from "$bundle" --force

    # pkill -x would not do: the kernel cuts process names to 15 characters.
    if pkill -u "$(id -u)" -f "$bin_dir/$applet"; then
        printf 'install-local: stopped the old %s; the panel starts the new one\n' "$applet"
    else
        printf 'install-local: %s was not running; add it in COSMIC Settings → Desktop → Panel → Applets\n' "$applet"
    fi
done
