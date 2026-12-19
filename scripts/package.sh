#!/usr/bin/env bash
# Builds an applet's release files for this machine's architecture into dist/: the tarball, the
# .deb and the .rpm, with SHA256SUMS-<arch>. CI runs the same script.
#
#   scripts/package.sh cosmic-vpn-applet
#
# Needs cargo-deb and cargo-generate-rpm. The packages carry the repository the applets share,
# packaging/repo/, and their maintainer scripts, rendered from packaging/repo/scripts, add it, so
# the package manager updates the applet and installs the others. scripts/check-linux-packages.sh
# checks the packages; scripts/sign-release.sh signs the .rpm later.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

die() {
    printf 'package: %s\n' "$*" >&2
    exit 1
}

[[ $# -eq 1 ]] || die "usage: package.sh <applet>, e.g. cosmic-vpn-applet"
applet="$1"
crate="$applet/crates/$applet"
[[ "$applet" =~ ^[a-z0-9-]+$ && -f "$crate/Cargo.toml" ]] || die "there is no applet $applet"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$crate/Cargo.toml" | head -1)"
arch="$(uname -m)"
dist="$root/dist"
stage="$root/target/package"

[[ -f packaging/repo/cosmic-applets.asc ]] || die "no repository key at packaging/repo/cosmic-applets.asc"
for tool in cargo-deb cargo-generate-rpm; do
    command -v "$tool" >/dev/null || die "needs $tool (cargo install --locked $tool)"
done

rm -rf -- "$dist" "$stage"
mkdir -p "$dist" "$stage"
cargo build --release --locked -p "$applet"

echo "== tarball"
bundle="$applet-$version-$arch-linux"
mkdir -p "$stage/$bundle"
cp "target/release/$applet" "$applet/README.md" LICENSE "$stage/$bundle/"
cp -r "$applet/packaging" "$stage/$bundle/packaging"
tar -C "$stage" -czf "$dist/$bundle.tar.gz" "$bundle"

echo "== deb and rpm"
# The Cargo.toml of every applet points its packages' scripts here.
scripts="$stage/scripts"
mkdir -p "$scripts/deb" "$scripts/rpm"
render() {
    sed -e "s/@APPLET@/$applet/g" -e "s/@VERSION@/$version/g" "packaging/repo/scripts/$1" >"$2"
    chmod 755 "$2"
}
for script in preinst postinst postrm; do
    render "$script" "$scripts/deb/$script"
done
for script in post postun; do
    render "$script" "$scripts/rpm/$script"
done
cargo deb -p "$applet" --no-build --output "$dist/"
cargo generate-rpm -p "$crate" --output "$dist/"

(cd "$dist" && sha256sum -- * >"SHA256SUMS-$arch")
ls -l "$dist"
