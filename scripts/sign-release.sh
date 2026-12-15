#!/bin/sh
# Signs an applet's draft release with the release key, which stays on this machine, and
# publishes it:
#
#   scripts/sign-release.sh cosmic-vpn-applet-v0.2.0
#
# CI builds the files and attaches them to the draft. This script downloads them, checks that
# the tag is on main, that install.sh is the applet's tagged one and that the packages are there.
# It signs the .rpm files with the repository key, then writes SHA256SUMS over every file, signs it
# as SHA256SUMS.minisig (trusted comment "<applet> <version>"), uploads them and publishes the
# release. The applet's updater accepts only releases signed this way. Then scripts/publish-repo.sh
# signs the apt and dnf repositories CI builds for the release.
#
# Needs gh (logged in), git, sha256sum and minisign or rsign (rsign2), and for the rpm packages
# and the repositories rpmsign (rpm-sign) and gpg with the repository key (see sign-rpms.sh and
# publish-repo.sh). The key is read from $COSMIC_APPLETS_SIGNING_KEY, or else
# ~/.minisign/cosmic-vpn-applet.key, which signs every applet's releases. rsign asks for the key's
# password; set COSMIC_APPLETS_SIGNING_PASSWORDLESS=1 for a key without one.
set -eu

repo="samuelba/cosmic-applets"
root="$(cd "$(dirname "$0")/.." && pwd)"
public_key="$root/packaging/minisign.pub"
key="${COSMIC_APPLETS_SIGNING_KEY:-$HOME/.minisign/cosmic-vpn-applet.key}"

die() {
    printf 'sign-release: %s\n' "$*" >&2
    exit 1
}
has() { command -v "$1" >/dev/null 2>&1; }

[ $# -eq 1 ] || die "usage: sign-release.sh <tag>, e.g. cosmic-vpn-applet-v0.2.0"
tag="$1"
applet="${tag%-v*}"
version="${tag##*-v}"
case "$applet" in
    "" | *[!a-z0-9-]*) die "\"$tag\" is not a release tag like cosmic-vpn-applet-v0.2.0" ;;
esac
case "$version" in
    "" | *[!0-9.]*) die "\"$tag\" is not a release tag like cosmic-vpn-applet-v0.2.0" ;;
esac
[ -f "$root/$applet/install.sh" ] || die "there is no applet $applet"
[ -f "$key" ] || die "no secret key at $key"
has gh || die "needs gh"
has minisign || has rsign || die "needs minisign or rsign"

[ "$(gh release view "$tag" --repo "$repo" --json isDraft --jq .isDraft)" = true ] ||
    die "$tag is not a draft release"

git -C "$root" fetch --quiet origin main "refs/tags/$tag:refs/tags/$tag"
git -C "$root" merge-base --is-ancestor "$tag" FETCH_HEAD ||
    die "$tag is not on origin/main"

work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
trap 'exit 130' INT TERM

gh release download "$tag" --repo "$repo" --dir "$work"
rm -f -- "$work/SHA256SUMS" "$work/SHA256SUMS.minisig"
git -C "$root" show "$tag:$applet/install.sh" | cmp -s - "$work/install.sh" ||
    die "the release's install.sh is not $applet/install.sh in $tag"
for name in "${applet}_${version}_amd64.deb" "${applet}_${version}_arm64.deb" \
    "$applet-$version-1.x86_64.rpm" "$applet-$version-1.aarch64.rpm"; do
    [ -f "$work/$name" ] || die "$name is missing from the draft. Has the release workflow finished?"
done

# Signing changes the rpm files, so it comes before the checksums, and they are uploaded again.
"$root/scripts/sign-rpms.sh" "$applet" "$work" || die "the rpm packages are not signed"

(cd "$work" && sha256sum -- * >SHA256SUMS)
cat "$work/SHA256SUMS"
printf 'Sign and publish %s with these files? [y/N] ' "$tag"
read -r answer
[ "$answer" = y ] || die "nothing was signed"

comment="$applet $version"
if has minisign; then
    minisign -S -s "$key" -m "$work/SHA256SUMS" -t "$comment"
    minisign -V -p "$public_key" -m "$work/SHA256SUMS"
else
    rsign sign ${COSMIC_APPLETS_SIGNING_PASSWORDLESS:+-W} -s "$key" -t "$comment" -x "$work/SHA256SUMS.minisig" "$work/SHA256SUMS"
    rsign verify -p "$public_key" -x "$work/SHA256SUMS.minisig" "$work/SHA256SUMS"
fi

gh release upload "$tag" "$work"/*.rpm "$work/SHA256SUMS" "$work/SHA256SUMS.minisig" --clobber --repo "$repo"
gh release edit "$tag" --draft=false --repo "$repo"
printf 'Published %s.\n' "$tag"

# Publishing started the Repository workflow; sign what it builds and deploy it.
"$root/scripts/publish-repo.sh" "$tag" ||
    die "the release is published, but the apt and dnf repositories are not; retry with: scripts/publish-repo.sh $tag"

