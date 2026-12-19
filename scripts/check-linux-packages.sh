#!/usr/bin/env bash
# Checks that an applet's .deb and .rpm files in a directory (default dist) install it the way
# upgrades and the package managers need it:
#
#   - they carry the repository the applets share under /usr/share/<applet>/repo, mode 0644 (apt
#     reads the key as the unprivileged _apt user), and nothing under /etc: two packages cannot
#     own one file, so their maintainer scripts copy the repository to /etc
#   - they have the maintainer scripts scripts/package.sh renders from packaging/repo/scripts,
#     with no placeholder left
#   - they install /usr/bin/<applet> and the desktop entry the panel finds it by
#   - the rpm provides only the applet
#
#   scripts/check-linux-packages.sh cosmic-vpn-applet [dist]
#
# Needs dpkg-deb and rpm.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

die() {
    printf 'check-linux-packages: %s\n' "$*" >&2
    exit 1
}

[[ $# -ge 1 && $# -le 2 ]] || die "usage: check-linux-packages.sh <applet> [directory]"
applet="$1"
dir="${2:-dist}"
[[ "$applet" =~ ^[a-z0-9-]+$ && -d "$root/$applet/packaging" ]] || die "there is no applet $applet"
entries=("$root/$applet"/packaging/*.desktop)
[[ ${#entries[@]} -eq 1 && -f "${entries[0]}" ]] || die "$applet/packaging needs one desktop entry"
desktop="/usr/share/applications/$(basename "${entries[0]}")"

for tool in dpkg-deb rpm; do
    command -v "$tool" >/dev/null || die "needs $tool"
done
shopt -s nullglob
debs=("$dir"/*.deb)
rpms=("$dir"/*.rpm)
[[ ${#debs[@]} -gt 0 || ${#rpms[@]} -gt 0 ]] || die "no .deb or .rpm in $dir"

templates="/usr/share/$applet/repo"

# Fails unless a maintainer script is there, has no placeholder left and holds what it needs. Only
# loosely, as build-repo.sh checks older releases too: cargo-generate-rpm takes a path it cannot
# find for the script itself.
check_script() {
    local package="$1" name="$2" text="$3" needle="$4"
    [[ -n "$text" ]] || die "$package has no $name script"
    ! grep -q '@[A-Z]*@' <<<"$text" || die "$package: its $name script has a placeholder left"
    grep -qF -- "$needle" <<<"$text" || die "$package: its $name script does not mention $needle"
}

for deb in "${debs[@]}"; do
    listing="$(dpkg-deb --fsys-tarfile "$deb" | tar -tvf -)"
    for file in cosmic-applets.sources cosmic-applets.asc; do
        mode="$(awk -v path=".$templates/$file" '$NF == path { print $1 }' <<<"$listing")"
        [[ "$mode" == -rw-r--r-- ]] || die "$deb: $templates/$file is \"$mode\", not a 0644 file"
    done
    ! grep -qE ' \./etc/(apt|yum\.repos\.d|pki/rpm-gpg)/' <<<"$listing" ||
        die "$deb installs repository files under /etc; its maintainer scripts add them"
    control="$(mktemp -d)"
    dpkg-deb --control "$deb" "$control"
    script() { cat -- "$control/$1" 2>/dev/null || true; }
    check_script "$deb" preinst "$(script preinst)" "/etc/apt/sources.list.d/$applet.sources"
    check_script "$deb" postinst "$(script postinst)" "templates=$templates"
    check_script "$deb" postrm "$(script postrm)" /etc/apt/sources.list.d/cosmic-applets.sources
    rm -rf -- "$control"
    for path in "/usr/bin/$applet" "$desktop"; do
        grep -qE -- " \.$path\$" <<<"$listing" || die "$deb has no $path"
    done
    echo "$deb: ok"
done

for rpm in "${rpms[@]}"; do
    files="$(rpm -qp --qf '[%{FILEMODES:perms} %{FILENAMES}\n]' "$rpm")"
    for file in cosmic-applets.repo cosmic-applets.asc; do
        grep -qxF -- "-rw-r--r-- $templates/$file" <<<"$files" ||
            die "$rpm: $templates/$file is not a 0644 file"
    done
    ! grep -qE ' /etc/(apt|yum\.repos\.d|pki/rpm-gpg)/' <<<"$files" ||
        die "$rpm installs repository files under /etc; its scriptlets add them"
    script() { rpm -qp --qf "%{$1}" "$rpm" | grep -vx '(none)' || true; }
    check_script "$rpm" post "$(script POSTIN)" "templates=$templates"
    check_script "$rpm" postun "$(script POSTUN)" /etc/yum.repos.d/cosmic-applets.repo
    for path in "/usr/bin/$applet" "$desktop"; do
        grep -qE -- " $path\$" <<<"$files" || die "$rpm has no $path"
    done
    unexpected="$(rpm -qp --provides "$rpm" | sed 's/ = .*//' |
        grep -vxE "$applet|$applet\\([a-z0-9_-]+\\)" || true)"
    [[ -z "$unexpected" ]] || die "$rpm provides more than $applet: $unexpected"
    echo "$rpm: ok"
done
