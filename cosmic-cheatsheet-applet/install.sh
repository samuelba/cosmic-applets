#!/bin/sh
# Installs or updates the COSMIC cheat sheet applet for the current user, without sudo:
#
#   curl -fsSL https://samuelba.dev/cosmic-cheatsheet-applet/install.sh | sh
#
# Running it again updates to the latest release. Options (after `sh -s --` when piped):
#   --force            reinstall even when this version is already installed
#   --uninstall        remove the applet; its settings in ~/.config/cosmic stay
#   --from DIR         install the unpacked bundle in DIR instead of downloading a release
# Environment: COSMIC_CHEATSHEET_APPLET_VERSION pins a release (e.g. 0.2.0). COSMIC_CHEATSHEET_APPLET_FORCE=1, COSMIC_CHEATSHEET_APPLET_UNINSTALL=1
# and COSMIC_CHEATSHEET_APPLET_FROM=DIR do the same as the options. COSMIC_CHEATSHEET_APPLET_SHA256 is the tarball's checksum,
# which the applet's updater passes after checking the release's signature.
#
# When minisign or rsign is installed, the download is checked against the release's signed
# SHA256SUMS. Without either, it is checked against the unsigned SHA256SUMS-<arch>.
#
# Files: ~/.local/bin/cosmic-cheatsheet-applet, and the desktop entry, icons and metainfo under
# ~/.local/share. The panel finds the applet through the desktop entry: add it in COSMIC
# Settings, Desktop, Panel, Applets.
set -eu

repo="https://github.com/samuelba/cosmic-applets"
# The repository holds other applets' releases too; this applet's are tagged cosmic-cheatsheet-applet-v<version>.
tag_prefix="cosmic-cheatsheet-applet-v"
app_id="dev.samuelba.CosmicCheatsheetApplet"
# The release key's public half, the same as packaging/minisign.pub and RELEASE_KEY in
# common/crates/cosmic-applet-update/src/verify.rs. Empty until the first signed release.
public_key="RWS9nPJ9+Jg6gMqSWh7mTdfAZsTHB9I8KbsDYAlCgfacQXjXFxM5iBwz"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}/cosmic/$app_id"
binary="$bin_dir/cosmic-cheatsheet-applet"
marker="$data_dir/cosmic-cheatsheet-applet/install-method"
icon_files="scalable/apps/$app_id.svg symbolic/apps/$app_id-symbolic.svg"

force="${COSMIC_CHEATSHEET_APPLET_FORCE:-0}"
uninstall="${COSMIC_CHEATSHEET_APPLET_UNINSTALL:-0}"
from="${COSMIC_CHEATSHEET_APPLET_FROM:-}"
while [ $# -gt 0 ]; do
    case "$1" in
        --force) force=1 ;;
        --uninstall) uninstall=1 ;;
        --from)
            if [ $# -lt 2 ]; then
                echo "cosmic-cheatsheet-applet install: --from needs a folder" >&2
                exit 2
            fi
            from="$2"
            shift
            ;;
        --from=*) from="${1#--from=}" ;;
        -h | --help)
            echo "Usage: install.sh [--force] [--uninstall] [--from DIR]"
            echo "Set COSMIC_CHEATSHEET_APPLET_VERSION to install a specific release."
            exit 0
            ;;
        *)
            echo "cosmic-cheatsheet-applet install: unknown option $1" >&2
            exit 2
            ;;
    esac
    shift
done

say() { printf '%s\n' "$*"; }
die() {
    printf 'cosmic-cheatsheet-applet install: %s\n' "$*" >&2
    exit 1
}
has() { command -v "$1" >/dev/null 2>&1; }

fetch() { # URL FILE
    if has curl; then
        curl -fsSL --proto '=https' --tlsv1.2 -o "$2" "$1"
    elif has wget; then
        wget -q --https-only -O "$2" "$1"
    else
        die "needs curl or wget"
    fi
}

# The highest published release with this applet's tag, among the 100 newest of the repository.
# GitHub lists drafts only to the maintainer, and prereleases would have a suffix.
latest_version() {
    api="https://api.github.com/repos/${repo#https://github.com/}/releases?per_page=100"
    if has curl; then
        releases="$(curl -fsSL --proto '=https' --tlsv1.2 "$api")"
    elif has wget; then
        releases="$(wget -q --https-only -O - "$api")"
    else
        die "needs curl or wget"
    fi || die "cannot list the releases at $api"
    version="$(printf '%s\n' "$releases" |
        grep -o "\"tag_name\": *\"${tag_prefix}[0-9]*\.[0-9]*\.[0-9]*\"" |
        sed "s/.*\"$tag_prefix//; s/\"\$//" | sort -t . -k 1,1n -k 2,2n -k 3,3n | tail -n 1)"
    [ -n "$version" ] || die "cannot find a release tagged $tag_prefix* at $repo/releases"
    printf '%s\n' "$version"
}

installed_version() {
    if [ -f "$marker" ]; then
        sed -n 's/^version=//p' "$marker"
    elif [ -x "$binary" ]; then
        "$binary" --version 2>/dev/null | awk '{ print $2 }'
    fi
}

sha256() {
    if has sha256sum; then
        sha256sum "$1" | awk '{ print $1 }'
    elif has shasum; then
        shasum -a 256 "$1" | awk '{ print $1 }'
    else
        die "needs sha256sum or shasum to check the download"
    fi
}

# Checks SHA256SUMS against SHA256SUMS.minisig: signed by the release key, for this version.
verify_signature() { # DIR
    if has minisign; then
        minisign -V -q -P "$public_key" -m "$1/SHA256SUMS" -x "$1/SHA256SUMS.minisig" >/dev/null
    else
        rsign verify -q -P "$public_key" -x "$1/SHA256SUMS.minisig" "$1/SHA256SUMS" >/dev/null
    fi || die "the checksums of cosmic-cheatsheet-applet $version are not signed by the release key. Nothing was installed."
    comment="$(sed -n 's/^trusted comment: //p' "$1/SHA256SUMS.minisig")"
    [ "$comment" = "cosmic-cheatsheet-applet $version" ] ||
        die "the checksums are signed for \"$comment\", not \"cosmic-cheatsheet-applet $version\". Nothing was installed."
}

# The expected checksum of the tarball, from the signed SHA256SUMS when it can be checked.
expected_sha256() { # DIR BUNDLE
    if [ -n "${COSMIC_CHEATSHEET_APPLET_SHA256:-}" ]; then
        printf '%s\n' "$COSMIC_CHEATSHEET_APPLET_SHA256"
        return 0
    fi
    sums="SHA256SUMS-$arch"
    if [ -n "$public_key" ] && { has minisign || has rsign; }; then
        fetch "$repo/releases/download/$tag_prefix$version/SHA256SUMS" "$1/SHA256SUMS" ||
            die "cannot download the checksums. Nothing was installed."
        fetch "$repo/releases/download/$tag_prefix$version/SHA256SUMS.minisig" "$1/SHA256SUMS.minisig" ||
            die "cannot download the signature. Nothing was installed."
        verify_signature "$1"
        sums="SHA256SUMS"
        say "Signature checked." >&2
    else
        if [ -z "$public_key" ]; then
            say "WARNING: this installer has no release key, so the download is only checked against" >&2
        else
            say "WARNING: install minisign or rsign to check the release's signature; the download is" >&2
        fi
        say "         the checksums published next to it, not against a signature." >&2
        fetch "$repo/releases/download/$tag_prefix$version/$sums" "$1/$sums" ||
            die "cannot download the checksums. Nothing was installed."
    fi
    awk -v name="$2.tar.gz" '$2 == name || $2 == "*" name { print $1 }' "$1/$sums"
}

# The Exec key of a desktop entry. Paths with characters that need escaping are refused.
desktop_exec() {
    case "$1" in
        *[\"\`\$\\%\&\|]*) die "cannot write a desktop entry for $1 (it contains \", \`, \$, \\, %, & or |)" ;;
        *[!A-Za-z0-9/._+-]*) printf '"%s"' "$1" ;;
        *) printf '%s' "$1" ;;
    esac
}

# Other installers may have left an icon cache here, which hides icons it does not list.
refresh_icon_cache() {
    icon_dir="$data_dir/icons/hicolor"
    [ -f "$icon_dir/icon-theme.cache" ] || return 0
    for tool in gtk-update-icon-cache gtk4-update-icon-cache; do
        if has "$tool"; then
            "$tool" -q -f -t "$icon_dir" 2>/dev/null && return 0
        fi
    done
    rm -f -- "$icon_dir/icon-theme.cache"
}

refresh_desktop_entries() {
    if has update-desktop-database; then
        update-desktop-database -q "$data_dir/applications" 2>/dev/null || true
    fi
}

do_uninstall() {
    [ -e "$binary" ] || [ -e "$marker" ] || die "cosmic-cheatsheet-applet is not installed in $bin_dir"
    rm -f -- "$binary" "$marker" \
        "$data_dir/applications/$app_id.desktop" \
        "$data_dir/metainfo/$app_id.metainfo.xml"
    for icon in $icon_files; do
        rm -f -- "$data_dir/icons/hicolor/$icon"
    done
    refresh_icon_cache
    refresh_desktop_entries
    rmdir -- "$data_dir/cosmic-cheatsheet-applet" 2>/dev/null || true
    say "Removed the COSMIC cheat sheet applet. Its settings in $config_dir stay."
    say "If it is still in the panel, remove it there, or log out and back in."
}

[ "$(uname -s)" = Linux ] || die "the COSMIC cheat sheet applet runs on Linux only"

if [ "$uninstall" = 1 ]; then
    do_uninstall
    exit 0
fi

if [ -e /usr/bin/cosmic-cheatsheet-applet ]; then
    die "the applet is installed as a system package (/usr/bin/cosmic-cheatsheet-applet). Update it with your package manager, or remove the package before using this script."
fi

case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) die "there is no build for $(uname -m), only for x86_64 and aarch64" ;;
esac

if [ -n "$from" ]; then
    [ -x "$from/cosmic-cheatsheet-applet" ] || die "$from has no cosmic-cheatsheet-applet binary. Nothing was installed."
    version="$("$from/cosmic-cheatsheet-applet" --version 2>/dev/null | awk '{ print $2 }')" || true
    [ -n "$version" ] || die "$from/cosmic-cheatsheet-applet does not run on this system. Nothing was installed."
elif [ -n "${COSMIC_CHEATSHEET_APPLET_VERSION:-}" ]; then
    version="${COSMIC_CHEATSHEET_APPLET_VERSION#v}"
    case "$version" in
        *[!0-9A-Za-z.+-]*) die "COSMIC_CHEATSHEET_APPLET_VERSION must look like 0.2.0" ;;
    esac
else
    version="$(latest_version)"
fi
previous="$(installed_version || true)"

if [ "$previous" = "$version" ] && [ "$force" != 1 ]; then
    say "cosmic-cheatsheet-applet $version is already installed. Use --force to reinstall it."
    exit 0
fi

if [ -n "$from" ]; then
    src="$from"
    say "Installing cosmic-cheatsheet-applet $version from $from"
else
    tmp="$(mktemp -d)"
    trap 'rm -rf -- "$tmp"' EXIT
    trap 'exit 130' INT TERM

    bundle="cosmic-cheatsheet-applet-$version-$arch-linux"
    say "Downloading cosmic-cheatsheet-applet $version ($arch)"
    fetch "$repo/releases/download/$tag_prefix$version/$bundle.tar.gz" "$tmp/$bundle.tar.gz" ||
        die "cannot download cosmic-cheatsheet-applet $version for $arch. Nothing was installed."
    expected="$(expected_sha256 "$tmp" "$bundle")"
    [ -n "$expected" ] || die "$bundle.tar.gz is missing from the checksums. Nothing was installed."
    [ "$(sha256 "$tmp/$bundle.tar.gz")" = "$expected" ] ||
        die "the download does not match its checksum. Nothing was installed."
    tar -xzf "$tmp/$bundle.tar.gz" -C "$tmp"
    src="$tmp/$bundle"
    [ -x "$src/cosmic-cheatsheet-applet" ] || die "the archive has no cosmic-cheatsheet-applet binary. Nothing was installed."
fi

# Written next to the old binary and renamed over it, so a running applet keeps working.
mkdir -p "$bin_dir"
cp "$src/cosmic-cheatsheet-applet" "$bin_dir/.cosmic-cheatsheet-applet.new"
chmod 755 "$bin_dir/.cosmic-cheatsheet-applet.new"
mv -f "$bin_dir/.cosmic-cheatsheet-applet.new" "$binary"

# The desktop entry names the binary by full path, so it starts even when $bin_dir is not on
# the session's PATH.
exec_path="$(desktop_exec "$binary")"
mkdir -p "$data_dir/applications" "$data_dir/metainfo"
sed "s|^Exec=cosmic-cheatsheet-applet\$|Exec=$exec_path|" "$src/packaging/$app_id.desktop" \
    >"$data_dir/applications/$app_id.desktop"
cp "$src/packaging/$app_id.metainfo.xml" "$data_dir/metainfo/"
for icon in $icon_files; do
    mkdir -p "$data_dir/icons/hicolor/${icon%/*}"
    cp "$src/packaging/icons/hicolor/$icon" "$data_dir/icons/hicolor/$icon"
done
refresh_icon_cache
refresh_desktop_entries

mkdir -p "${marker%/*}"
printf 'method=script\nversion=%s\n' "$version" >"$marker"

if [ -n "$previous" ]; then
    say ""
    if [ "$previous" = "$version" ]; then
        say "Reinstalled cosmic-cheatsheet-applet $version."
    else
        say "Updated cosmic-cheatsheet-applet $previous → $version."
    fi
    # The applet's own updater restarts it. From a shell, the panel starts the new version when
    # the running one exits.
    # pgrep -x would not do: the kernel cuts process names to 15 characters.
    if [ -z "${COSMIC_CHEATSHEET_APPLET_SHA256:-}" ] && has pgrep &&
        pgrep -u "$(id -u)" -f "$binary" >/dev/null 2>&1; then
        say "The panel runs the old version until the applet restarts: pkill -f $binary"
    fi
    exit 0
fi

say ""
say "Installed cosmic-cheatsheet-applet $version to $binary."
say "Add it to the panel in COSMIC Settings: Desktop, Panel, Applets, Add applet, Cheat sheet."
