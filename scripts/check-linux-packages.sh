#!/usr/bin/env bash
# Checks that an applet's .deb and .rpm files in a directory (default dist) install it the way
# upgrades and the package managers need it:
#
#   - the repository file and key are conffiles (deb) or %config(noreplace) (rpm), so an upgrade
#     keeps a user's `Enabled: no` or `enabled=0`
#   - both are mode 0644: apt reads the key as the unprivileged _apt user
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

for deb in "${debs[@]}"; do
    conffiles="$(dpkg-deb --info "$deb" conffiles 2>/dev/null || true)"
    for path in "/etc/apt/sources.list.d/$applet.sources" "/etc/apt/keyrings/$applet.asc"; do
        grep -qxF -- "$path" <<<"$conffiles" || die "$deb: $path is not a conffile"
        mode="$(dpkg-deb --fsys-tarfile "$deb" | tar -tvf - ".$path" | cut -c1-10)"
        [[ "$mode" == -rw-r--r-- ]] || die "$deb: $path has mode $mode, not -rw-r--r--"
    done
    contents="$(dpkg-deb --fsys-tarfile "$deb" | tar -tf -)"
    for path in "/usr/bin/$applet" "$desktop"; do
        grep -qxF ".$path" <<<"$contents" || die "$deb has no $path"
    done
    echo "$deb: ok"
done

for rpm in "${rpms[@]}"; do
    files="$(rpm -qp --qf '[%{FILEMODES:perms} %{FILEFLAGS:fflags} %{FILENAMES}\n]' "$rpm")"
    for path in "/etc/yum.repos.d/$applet.repo" "/etc/pki/rpm-gpg/RPM-GPG-KEY-$applet"; do
        line="$(grep -F -- " $path" <<<"$files" || true)"
        [[ "$line" == "-rw-r--r-- cn $path" ]] ||
            die "$rpm: $path is \"$line\", not a 0644 %config(noreplace) file"
    done
    for path in "/usr/bin/$applet" "$desktop"; do
        grep -qE -- " $path\$" <<<"$files" || die "$rpm has no $path"
    done
    unexpected="$(rpm -qp --provides "$rpm" | sed 's/ = .*//' |
        grep -vxE "$applet|$applet\\([a-z0-9_-]+\\)|config\\($applet\\)" || true)"
    [[ -z "$unexpected" ]] || die "$rpm provides more than $applet: $unexpected"
    echo "$rpm: ok"
done
