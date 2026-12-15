#!/usr/bin/env bash
# Prints, as `tags=<JSON>` for $GITHUB_OUTPUT, the draft releases that release-please made for
# the versions in .release-please-manifest.json and that have no files yet:
#
#   tags=[{"applet":"cosmic-vpn-applet","tag":"cosmic-vpn-applet-v0.2.0"}]
#
# The Release workflow builds and attaches the files of those. release-please reports a release
# by its outputs only for a package at the repository's root, so this asks GitHub instead. A draft
# that already has files is left alone: scripts/sign-release.sh may be signing them. Needs gh and
# jq.
set -euo pipefail

repo="${GITHUB_REPOSITORY:-samuelba/cosmic-applets}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

drafts=()
while read -r applet version; do
    tag="$applet-v$version"
    files="$(gh release view "$tag" --repo "$repo" --json isDraft,assets \
        --jq 'if .isDraft then .assets | length else "published" end' 2>/dev/null || echo none)"
    if [[ "$files" == 0 ]]; then
        drafts+=("$tag")
    fi
done < <(jq -r 'to_entries[] | "\(.key) \(.value)"' "$root/.release-please-manifest.json")

printf 'tags=%s\n' "$(printf '%s\n' "${drafts[@]}" |
    jq -Rnc '[inputs | select(length > 0) | {applet: sub("-v[0-9.]+$"; ""), tag: .}]')"
