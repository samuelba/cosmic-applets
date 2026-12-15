#!/usr/bin/env bash
# Builds the apt and dnf repository metadata that GitHub Pages serves, one set per applet, from the
# packages of each applet's last published releases, into site/ (or the directory given):
#
#   <applet>/deb/dists/stable/...   apt metadata     <applet>/rpm/repodata/...   dnf metadata
#   <applet>/install.sh             the installer of the applet's newest release
#
# The packages are not on Pages, so their downloads count against neither its size nor its
# bandwidth limits. Both repositories list them as pool/<tag>/<file>, and samuelba.dev redirects
# /<applet>/{deb,rpm}/pool/* to the release downloads and the rest of /<applet>/ to Pages.
#
# Nothing is signed here. The Repository workflow runs this script when a release is published;
# scripts/publish-repo.sh then checks the metadata and signs it on the maintainer's machine, and
# the Repository deploy workflow puts it on GitHub Pages.
#
# Only releases whose SHA256SUMS are signed by the release key, whose packages add the repository
# and whose rpm packages are signed by the repository key go in, the newest $KEEP (default 3) of
# each applet. An applet without such a release is left out. Needs gh, jq, sha256sum, minisign or
# rsign, apt-ftparchive (apt-utils), createrepo_c, dpkg-deb and rpm.
set -euo pipefail

repo="samuelba/cosmic-applets"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$(realpath -m -- "${1:-$root/site}")"
keep="${KEEP:-3}"

die() {
    printf 'build-repo: %s\n' "$*" >&2
    exit 1
}

for tool in gh jq sha256sum apt-ftparchive createrepo_c dpkg-deb rpm rpmkeys; do
    command -v "$tool" >/dev/null || die "needs $tool"
done
mapfile -t applets < <(jq -r 'keys[]' "$root/.release-please-manifest.json")

# Replaces only an earlier build or an empty directory, never a mistyped path.
if [[ -e "$out" && ! -f "$out/releases.txt" && -n "$(ls -A -- "$out")" ]]; then
    die "$out is neither empty nor an earlier build"
fi
rm -rf -- "$out"
mkdir -p "$out"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
gh release list --repo "$repo" --exclude-drafts --exclude-pre-releases --limit 200 \
    --json tagName --jq '.[].tagName' >"$work/tags"

# Whether every rpm in a directory carries the repository key's signature. --checksig passes an
# unsigned package on its digests alone, so look for the signature itself.
rpms_signed() {
    local rpm checked
    for rpm in "$2"/*.rpm; do
        checked="$(rpmkeys --dbpath "$1" --checksig --verbose "$rpm" || true)"
        grep -qiE 'signature.*: OK$' <<<"$checked" || return 1
    done
}

# Downloads, checks and sorts into $applet_work/{deb,rpm}/pool/<tag>/ the packages of the
# applet's newest good releases, and puts the newest one's install.sh on the site.
collect_packages() {
    local applet="$1" key="$2" tag dir name
    local rpmdb="$applet_work/rpmdb"
    mkdir -p "$applet_work/deb/pool" "$applet_work/rpm/pool" "$rpmdb"
    # Holds only the repository key, so a signature by any other key does not check out.
    rpmkeys --dbpath "$rpmdb" --import "$key"
    while read -r tag <&3; do
        [[ ${#releases[@]} -lt $keep ]] || break
        dir="$applet_work/releases/$tag"
        gh release download "$tag" --repo "$repo" --dir "$dir" \
            --pattern SHA256SUMS --pattern SHA256SUMS.minisig 2>/dev/null || true
        if [[ ! -f "$dir/SHA256SUMS.minisig" ]]; then
            echo "$tag: no signed checksums, left out"
            continue
        fi
        "$root/scripts/verify-sums.sh" "$dir" "$tag"
        # sha256sum lines: the hash, a space, a space or "*", and the name.
        if ! grep -E "^[0-9a-f]{64} [ *]$applet[-_][^/ ]+\.(deb|rpm)\$" "$dir/SHA256SUMS" >"$dir/packages"; then
            echo "$tag: no .deb or .rpm; it and older releases are left out"
            break
        fi
        gh release download "$tag" --repo "$repo" --dir "$dir" --pattern "$applet*.deb" --pattern "$applet*.rpm"
        (cd "$dir" && sha256sum --check --quiet --strict packages) ||
            die "the packages of $tag do not match their signed checksums"
        # Releases before the repository existed would remove it again on a downgrade. The list is
        # newest first, so no older release adds it either: stop before downloading their packages.
        if ! "$root/scripts/check-linux-packages.sh" "$applet" "$dir" >/dev/null 2>&1; then
            echo "$tag: its packages do not add the repository; it and older releases are left out"
            break
        fi
        # dnf checks each package's signature (gpgcheck=1); scripts/sign-rpms.sh signs them.
        if ! rpms_signed "$rpmdb" "$dir"; then
            echo "$tag: its rpm packages are not signed; it and older releases are left out"
            break
        fi
        if [[ ${#releases[@]} -eq 0 ]]; then
            gh release download "$tag" --repo "$repo" --dir "$dir" --pattern install.sh
            grep -E '^[0-9a-f]{64} [ *]install\.sh$' "$dir/SHA256SUMS" >"$dir/installer" ||
                die "$tag has no install.sh in its signed checksums"
            (cd "$dir" && sha256sum --check --quiet --strict installer) ||
                die "the install.sh of $tag does not match its signed checksum"
            cp -- "$dir/install.sh" "$applet_out/install.sh"
        fi
        mkdir -p "$applet_work/deb/pool/$tag" "$applet_work/rpm/pool/$tag"
        while read -r _ name; do
            name="${name#\*}"
            case "$name" in
                *.deb) mv -- "$dir/$name" "$applet_work/deb/pool/$tag/" ;;
                *.rpm) mv -- "$dir/$name" "$applet_work/rpm/pool/$tag/" ;;
            esac
        done <"$dir/packages"
        echo "$tag: $(wc -l <"$dir/packages") packages"
        releases+=("$tag")
    done 3< <(grep -E "^$applet-v[0-9]+\.[0-9]+\.[0-9]+\$" "$work/tags" || true)
}

build_apt() {
    local applet="$1" description="$2"
    (
        cd "$applet_work/deb"
        # SHA256 only, in Release and in Packages: apt trusts the strongest hash listed, and
        # publish-repo.sh checks just this one against the release's signed checksums.
        sha256_only=(-o APT::FTPArchive::MD5=false -o APT::FTPArchive::SHA1=false
            -o APT::FTPArchive::SHA512=false)
        for arch in amd64 arm64; do
            dir="dists/stable/main/binary-$arch"
            mkdir -p "$dir"
            apt-ftparchive "${sha256_only[@]}" --arch "$arch" packages pool >"$dir/Packages"
            gzip -9 --no-name --keep "$dir/Packages"
        done
        apt-ftparchive "${sha256_only[@]}" \
            -o APT::FTPArchive::Release::Origin="$applet" \
            -o APT::FTPArchive::Release::Label="$applet" \
            -o APT::FTPArchive::Release::Suite=stable \
            -o APT::FTPArchive::Release::Codename=stable \
            -o APT::FTPArchive::Release::Architectures="amd64 arm64" \
            -o APT::FTPArchive::Release::Components=main \
            -o APT::FTPArchive::Release::Description="$description" \
            release dists/stable >"$applet_work/Release"
        mv -- "$applet_work/Release" dists/stable/Release
        mkdir -p "$applet_out/deb"
        cp -r -- dists "$applet_out/deb/"
    )
}

all_releases=()
for applet in "${applets[@]}"; do
    echo "== $applet"
    key="$root/$applet/packaging/repo/$applet.asc"
    [[ -f "$key" ]] || die "no repository key at $applet/packaging/repo/$applet.asc"
    applet_work="$work/$applet"
    applet_out="$out/$applet"
    mkdir -p "$applet_out"
    releases=()
    collect_packages "$applet" "$key"
    if [[ ${#releases[@]} -eq 0 ]]; then
        echo "$applet: no published release has signed checksums and adds the repository; left out"
        rm -rf -- "$applet_out"
        continue
    fi
    all_releases+=("${releases[@]}")

    description="$(sed -n 's/^description = "\(.*\)"$/\1/p' "$root/$applet/crates/$applet/Cargo.toml" | head -1)"
    build_apt "$applet" "$description"
    # gzip, so publish-repo.sh reads the metadata with zcat. The locations stay relative to the
    # package directory: pool/<tag>/<file>.
    mkdir -p "$applet_out/rpm"
    createrepo_c --quiet --no-database --general-compress-type=gz \
        --outputdir "$applet_out/rpm" "$applet_work/rpm"

    cp -- "$key" "$applet_out/$applet.asc"
    cp -- "$root/$applet/packaging/repo/index.html" "$applet_out/"
    cp -- "$root/$applet/packaging/repo/$applet.sources" "$applet_out/deb/"
    cp -- "$root/$applet/packaging/repo/$applet.repo" "$applet_out/rpm/"
done
[[ ${#all_releases[@]} -gt 0 ]] || die "no applet has a published release with signed checksums that adds the repository"
# publish-repo.sh checks the metadata against these releases' signed checksums.
printf '%s\n' "${all_releases[@]}" >"$out/releases.txt"
find "$out" -type f | sort
