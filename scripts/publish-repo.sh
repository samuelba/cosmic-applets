#!/usr/bin/env bash
# Signs the apt and dnf repository the applets share, which a Repository workflow run built, with
# the repository key, which stays on this machine, and has the Repository deploy workflow put it on
# GitHub Pages. scripts/sign-release.sh runs it after publishing a release. Run it by hand to
# retry, or after starting the Repository workflow by hand:
#
#   scripts/publish-repo.sh cosmic-vpn-applet-v0.3.0   # the run that publishing it started
#   scripts/publish-repo.sh 12345678901                # that run
#   scripts/publish-repo.sh site/                      # a local build-repo.sh build: signs it, no deploy
#
# Nothing CI made is signed unchecked. The repository holds only metadata; the packages stay on
# the GitHub releases, listed as pool/<tag>/<file>. The script fetches the metadata and the
# signed SHA256SUMS of every release in it, and refuses unless every package the metadata lists is
# an applet's, with the name and hash the release key signed for one of that applet's tags, and
# carries only the fields the applet's packages have: its version and architecture from the signed
# file name, and dependencies on system libraries and the packages listed for it below alone, so
# nothing can conflict with, replace or obsolete another package. apt and dnf check each package they
# download against the signed metadata, so they only ever install those. Each applet's install.sh
# must be the one its newest release signed.
#
# Needs gh (logged in), gpg and gpgv, jq, sha256sum, and minisign or rsign. Signs with the key
# $COSMIC_APPLETS_REPO_KEY names, or else the one in packaging/repo/cosmic-applets.asc.
set -euo pipefail

repo="samuelba/cosmic-applets"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

die() {
    printf 'publish-repo: %s\n' "$*" >&2
    exit 1
}

[[ $# -eq 1 ]] || die "usage: publish-repo.sh <tag or run id>, e.g. cosmic-vpn-applet-v0.3.0"
for tool in gh gpg gpgv jq sha256sum; do
    command -v "$tool" >/dev/null || die "needs $tool"
done
mapfile -t known < <(jq -r 'keys[]' "$root/.release-please-manifest.json")

work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
trap 'exit 130' INT TERM
site="$work/site"
sha256() { sha256sum <"$1" | cut -d' ' -f1; }

# The package besides system libraries that an applet's Cargo.toml makes its deb and rpm depend on,
# and the one they recommend. pairs reads them by name.
# shellcheck disable=SC2034
declare -A deb_depends=([cosmic-network-applet]=network-manager)
# shellcheck disable=SC2034
declare -A rpm_requires=([cosmic-network-applet]=NetworkManager)
# shellcheck disable=SC2034
declare -A recommends=([cosmic-syncthing-applet]=syncthing [cosmic-container-applet]=distrobox)
# "<applet>=<package> ..." for awk.
pairs() {
    local -n map="$1"
    local applet
    for applet in "${!map[@]}"; do
        printf '%s=%s ' "$applet" "${map[$applet]}"
    done
}

# --- The run --------------------------------------------------------------------------------

tag=""
run=""
local_build=""
if [[ -d "$1" ]]; then
    local_build="$(realpath -- "$1")"
    mkdir -p "$site"
    (cd "$local_build" && find . \! -type d \! -name InRelease \! -name Release.gpg \
        \! -name repomd.xml.asc -printf '%P\0' | xargs -0 cp --parents -t "$site" --)
elif [[ "$1" =~ ^[0-9]+$ ]]; then
    run="$1"
else
    tag="$1"
    # Publishing the release starts the run; it can take a moment to show up.
    for _ in $(seq 30); do
        run="$(gh run list --repo "$repo" --workflow repo.yml --event release --branch "$tag" \
            --limit 1 --json databaseId --jq '.[0].databaseId // empty')"
        [[ -n "$run" ]] && break
        sleep 2
    done
    [[ -n "$run" ]] || die "no Repository run for $tag; start one with: gh workflow run repo.yml"
fi
if [[ -n "$run" ]]; then
    [[ "$(gh run view "$run" --repo "$repo" --json workflowName --jq .workflowName)" == Repository ]] ||
        die "run $run is not a Repository run"
    echo "== waiting for run $run"
    gh run watch "$run" --repo "$repo" --exit-status >/dev/null || die "run $run failed"
    gh run download "$run" --repo "$repo" --name repo --dir "$site"
fi

# --- The applets and releases in it, and what their signed checksums allow ------------------

# "<sha256> <tag>/<name>" for every package the release key signed.
allowed="$work/allowed"
: >"$allowed"
mapfile -t releases <"$site/releases.txt"
[[ ${#releases[@]} -gt 0 ]] || die "the repository holds no release"
applets=()
for release in "${releases[@]}"; do
    applet="${release%-v*}"
    [[ "$release" =~ ^[a-z0-9-]+-v[0-9]+\.[0-9]+\.[0-9]+$ ]] &&
        printf '%s\n' "${known[@]}" | grep -qxF -- "$applet" ||
        die "\"$release\" is not a release tag of an applet"
    dir="$work/sums/$release"
    gh release download "$release" --repo "$repo" --dir "$dir" \
        --pattern SHA256SUMS --pattern SHA256SUMS.minisig
    "$root/scripts/verify-sums.sh" "$dir" "$release"
    sed -nE "s#^([0-9a-f]{64}) [ *]($applet[-_][^/ ]+\.(deb|rpm))\$#\1 $release/\2#p" \
        "$dir/SHA256SUMS" >>"$allowed"
    # build-repo.sh lists each applet's releases newest first: the first one's install.sh is on
    # the site.
    if ! printf '%s\n' "${applets[@]}" | grep -qxF -- "$applet"; then
        applets+=("$applet")
        installer="$(sed -nE 's#^([0-9a-f]{64}) [ *]install\.sh$#\1#p' "$dir/SHA256SUMS")"
        [[ -n "$installer" && -f "$site/$applet/install.sh" &&
            "$(sha256 "$site/$applet/install.sh")" == "$installer" ]] ||
            die "$applet/install.sh is not the one $release signed"
    fi
done
if [[ -n "$tag" ]] && ! printf '%s\n' "${releases[@]}" | grep -qxF -- "$tag"; then
    die "the repository does not hold $tag"
fi

# Fails unless every "<sha256> <tag>/<name>" line on stdin is a signed package.
only_signed() {
    local what="$1" hash name count=0
    while read -r hash name; do
        [[ "$hash" != - ]] || die "$what has $name"
        grep -qxF -- "$hash $name" "$allowed" ||
            die "$what lists $name ($hash), which no release signed"
        count=$((count + 1))
    done
    [[ $count -gt 0 ]] || die "$what lists no package"
}

# --- Every file is one that is expected -----------------------------------------------------

while read -r file; do
    case "$file" in
        releases.txt | index.html | cosmic-applets.asc | deb/cosmic-applets.sources | rpm/cosmic-applets.repo) continue ;;
    esac
    if [[ "$file" =~ ^([a-z0-9-]+)/install\.sh$ ]]; then
        printf '%s\n' "${applets[@]}" | grep -qxF -- "${BASH_REMATCH[1]}" || die "unexpected file $file"
        continue
    fi
    expected='^(deb/dists/stable/Release|deb/dists/stable/main/binary-(amd64|arm64)/Packages(\.gz)?'
    expected+='|rpm/repodata/repomd\.xml|rpm/repodata/[0-9a-f]{64}-(primary|filelists|other)\.xml\.gz)$'
    [[ "$file" =~ $expected ]] || die "unexpected file $file"
done < <(cd "$site" && find . \! -type d -printf '%P\n')
for pair in cosmic-applets.asc:cosmic-applets.asc index.html:index.html \
    deb/cosmic-applets.sources:cosmic-applets.sources rpm/cosmic-applets.repo:cosmic-applets.repo; do
    cmp -s -- "$site/${pair%%:*}" "$root/packaging/repo/${pair#*:}" ||
        die "${pair%%:*} is not packaging/repo/${pair#*:}"
done

# --- apt ------------------------------------------------------------------------------------

check_apt() {
    local dists="$site/deb/dists/stable" line hash path arch packages
    echo "== checking the apt repository"
    # Release: plain fields, then the SHA256 of each index. apt trusts the strongest hash listed,
    # so no other hash may be there.
    while IFS= read -r line; do
        case "$line" in
            "SHA256:") ;;
            " "*)
                read -r hash _ path <<<"$line"
                [[ "$path" =~ ^main/binary-(amd64|arm64)/Packages(\.gz)?$ ]] ||
                    die "Release lists an unexpected file $path"
                [[ "$(sha256 "$dists/$path")" == "$hash" ]] || die "Release has the wrong hash for $path"
                ;;
            Origin:* | Label:* | Suite:* | Codename:* | Date:* | Architectures:* | Components:* | Description:*) ;;
            *) die "Release has an unexpected line: $line" ;;
        esac
    done <"$dists/Release"
    for arch in amd64 arm64; do
        packages="$dists/main/binary-$arch/Packages"
        zcat -- "$packages.gz" | cmp -s - "$packages" || die "Packages.gz for $arch is not Packages"
        [[ -s "$packages" ]] || continue
        # One "<sha256> <tag>/<name>" per stanza that has only the fields cargo-deb and
        # apt-ftparchive write, for an applet at the version and architecture its signed file name
        # says. Depends holds the system libraries cargo-deb found and the applet's deb_depends,
        # Recommends only the applet's recommends.
        awk -v RS= -F '\n' -v want="$arch" -v known="${applets[*]}" \
            -v depends="$(pairs deb_depends)" -v recommends="$(pairs recommends)" '
            function map(text, into,    count, list, i, kv) {
                count = split(text, list, " ")
                for (i = 1; i <= count; i++) { split(list[i], kv, "="); into[kv[1]] = kv[2] }
            }
            BEGIN {
                count = split(known, list, " ")
                for (i = 1; i <= count; i++) applet[list[i]] = 1
                map(depends, extra); map(recommends, weak)
            }
            {
                ok = 1; field = ""; package = ""; version = ""; arch = ""; file = ""; hash = ""
                needs = ""; wants = ""
                delete seen
                for (i = 1; i <= NF; i++) {
                    line = $i
                    if (line ~ /^ /) { if (field != "Description") ok = 0; continue }
                    colon = index(line, ": ")
                    if (colon == 0) { ok = 0; continue }
                    field = substr(line, 1, colon - 1); value = substr(line, colon + 2)
                    if (seen[field]++) ok = 0
                    if (field == "Package") package = value
                    else if (field == "Version") version = value
                    else if (field == "Architecture") arch = value
                    else if (field == "Filename") file = value
                    else if (field == "SHA256") hash = value
                    else if (field == "Depends") needs = value
                    else if (field == "Recommends") wants = value
                    else if (field !~ /^(Priority|Section|Maintainer|Installed-Size|Size|Homepage|Description)$/) ok = 0
                }
                if (!(package in applet) || arch != want || hash == "") ok = 0
                count = split(needs, list, ", ")
                for (j = 1; j <= count; j++)
                    if ((extra[package] == "" || list[j] != extra[package]) && list[j] !~ /^lib[a-z0-9.+-]+( \(>= [0-9][0-9A-Za-z.+~-]*\))?$/) ok = 0
                if (wants != "" && wants != weak[package]) ok = 0
                if (file != "pool/" package "-v" version "/" package "_" version "_" arch ".deb") ok = 0
                if (ok) print hash, substr(file, 6)
                else print "-", "an unexpected stanza (number " NR ")"
            }' "$packages" | only_signed "the $arch Packages"
    done
}

# --- dnf ------------------------------------------------------------------------------------

check_dnf() {
    local repodata="$site/rpm/repodata" primary="" type hash href
    echo "== checking the dnf repository"
    ! grep -q 'xml:base' "$repodata/repomd.xml" || die "repomd.xml points elsewhere (xml:base)"
    # "<type> <sha256> <file>" for each metadata file repomd.xml lists.
    awk '
        /<data type="/ {
            match($0, /type="[^"]*"/); type = substr($0, RSTART + 6, RLENGTH - 7); hash = "-"; href = "-"
        }
        /<checksum type="sha256">/ { if (match($0, />[0-9a-f]+</)) hash = substr($0, RSTART + 1, RLENGTH - 2) }
        /<location href="/ { match($0, /href="[^"]*"/); href = substr($0, RSTART + 6, RLENGTH - 7) }
        /<\/data>/ { print type, hash, href }
    ' "$repodata/repomd.xml" >"$work/repomd"
    [[ "$(grep -c '<data ' "$repodata/repomd.xml")" == "$(wc -l <"$work/repomd")" ]] ||
        die "repomd.xml is not in the expected form"
    while read -r type hash href; do
        [[ "$type" =~ ^(primary|filelists|other)$ ]] || die "repomd.xml lists unexpected $type data"
        [[ "$href" =~ ^repodata/[0-9a-f]{64}-$type\.xml\.gz$ ]] || die "repomd.xml lists $href"
        [[ "$(sha256 "$site/rpm/$href")" == "$hash" ]] || die "repomd.xml has the wrong hash for $href"
        [[ "$type" == primary ]] && primary="$site/rpm/$href"
    done <"$work/repomd"
    [[ -n "$primary" ]] || die "repomd.xml lists no primary data"
    zcat -- "$primary" >"$work/primary.xml"
    ! grep -q 'xml:base' "$work/primary.xml" || die "the primary data points elsewhere (xml:base)"
    # One "<sha256> <tag>/<name>" per package: dnf downloads pool/<tag>/<name> and checks <sha256>.
    # Each package may hold only the elements createrepo_c writes for an applet: its own name and
    # version from the signed file name, provides of the applet alone, requires of system
    # libraries and the applet's rpm_requires alone, recommends of the applet's recommends alone,
    # and no conflicts, obsoletes or other weak dependencies. The checks that need the name wait
    # for the end of the package.
    awk -v known="${applets[*]}" -v requires="$(pairs rpm_requires)" -v recommends="$(pairs recommends)" '
        function map(text, into,    count, list, i, kv) {
            count = split(text, list, " ")
            for (i = 1; i <= count; i++) { split(list[i], kv, "="); into[kv[1]] = kv[2] }
        }
        function attr(line, key) {
            if (match(line, " " key "=\"[^\"]*\"")) return substr(line, RSTART + length(key) + 3, RLENGTH - length(key) - 4)
            return ""
        }
        function text(line) {
            if (match(line, />[^<]*</)) return substr(line, RSTART + 1, RLENGTH - 2)
            return ""
        }
        BEGIN {
            count = split(known, list, " ")
            for (i = 1; i <= count; i++) applet[list[i]] = 1
            map(requires, extra); map(recommends, weak)
            system_requires = "^(/bin/sh|rtld\\(GNU_HASH\\)|(ld-linux|lib)[A-Za-z0-9_.+-]*\\.so\\.[0-9.]+(\\([A-Za-z0-9_.]*\\))?(\\(64bit\\))?)$"
        }
        /<package type="rpm">/ {
            inside = 1; ok = 1; section = ""; name = ""; arch = ""; epoch = ""; ver = ""; rel = ""
            hash = "-"; file = "an unreadable package"; entries = 0; files = 0; next
        }
        inside && /<\/package>/ {
            if (!(name in applet) || epoch != "0" || file != "pool/" name "-v" ver "/" name "-" ver "-" rel "." arch ".rpm") ok = 0
            provides = "^(" name "|" name "\\([a-z0-9_-]+\\))$"
            for (i = 1; i <= entries; i++) {
                if (kind[i] == "rpm:provides") { if (entry[i] !~ provides) ok = 0 }
                else if (kind[i] == "rpm:requires") { if ((extra[name] == "" || entry[i] != extra[name]) && entry[i] !~ system_requires) ok = 0 }
                else if (kind[i] == "rpm:recommends") { if (weak[name] == "" || entry[i] != weak[name]) ok = 0 }
                else ok = 0
            }
            for (i = 1; i <= files; i++) if (index(tolower(path[i]), name) == 0) ok = 0
            if (ok) print hash, substr(file, 6)
            else print "-", "an unexpected entry for " file
            inside = 0; next
        }
        !inside { next }
        # Lines without a tag continue a description.
        !match($0, /<\/?[a-z:-]+/) { next }
        {
            tag = substr($0, RSTART + 1, RLENGTH - 1); closing = sub(/^\//, "", tag)
            if (tag == "name") name = text($0)
            else if (tag == "arch") arch = text($0)
            else if (tag == "version") { epoch = attr($0, "epoch"); ver = attr($0, "ver"); rel = attr($0, "rel") }
            else if (tag == "checksum") {
                if ($0 ~ /pkgid="YES"/ && match($0, />[0-9a-f]+</)) hash = substr($0, RSTART + 1, RLENGTH - 2)
                else ok = 0
            }
            else if (tag == "location") {
                if (match($0, /<location href="pool\/[a-z0-9-]+-v[0-9.]+\/[^"\/]+\.rpm"\/>/)) file = substr($0, RSTART + 16, RLENGTH - 19)
                else ok = 0
            }
            else if (tag ~ /^rpm:(provides|requires|recommends|conflicts|obsoletes|suggests|supplements|enhances)$/) section = closing ? "" : tag
            else if (tag == "rpm:entry") { entries++; kind[entries] = section; entry[entries] = attr($0, "name") }
            else if (tag == "file") { files++; path[files] = $0 }
            else if (tag !~ /^(summary|description|packager|url|time|size|format|rpm:license|rpm:vendor|rpm:group|rpm:buildhost|rpm:sourcerpm|rpm:header-range)$/) ok = 0
        }
    ' "$work/primary.xml" >"$work/primary"
    [[ "$(grep -c '<package ' "$work/primary.xml")" == "$(wc -l <"$work/primary")" ]] ||
        die "the primary data is not in the expected form"
    only_signed "the primary data" <"$work/primary"
    cut -d' ' -f2 "$work/primary" >"$work/rpms"
}

check_apt
check_dnf

# --- Signing --------------------------------------------------------------------------------

echo
echo "Releases: ${releases[*]}"
echo "Packages:"
cat "$site"/deb/dists/stable/main/binary-*/Packages | sed -n 's|^Filename: pool/|  |p'
sed 's/^/  /' "$work/rpms"
key_file=packaging/repo/cosmic-applets.asc
fingerprint="$(gpg --show-keys --with-colons "$root/$key_file" | awk -F: '$1 == "fpr" { print $10; exit }')"
key="${COSMIC_APPLETS_REPO_KEY:-$fingerprint}"
printf 'Sign the repository with %s and deploy it? [y/N] ' "$key"
read -r answer
[[ "$answer" == y ]] || die "nothing was signed"

dists="$site/deb/dists/stable"
repodata="$site/rpm/repodata"
sign() { gpg --yes --quiet --local-user "$key" --digest-algo SHA512 "$@"; }
sign --clearsign --output "$dists/InRelease" "$dists/Release"
sign --armor --detach-sign --output "$dists/Release.gpg" "$dists/Release"
sign --armor --detach-sign --output "$repodata/repomd.xml.asc" "$repodata/repomd.xml"
# The signatures must be by the key the packages ship, not just any key gpg has.
gpg --dearmor <"$root/$key_file" >"$work/keyring.gpg"
check() { gpgv --quiet --keyring "$work/keyring.gpg" "$@" 2>/dev/null; }
check "$dists/InRelease" || die "InRelease is not signed by $key_file"
check "$dists/Release.gpg" "$dists/Release" || die "Release.gpg is not signed by $key_file"
check "$repodata/repomd.xml.asc" "$repodata/repomd.xml" || die "repomd.xml.asc is not signed by $key_file"
signatures="$(jq -nc \
    --rawfile in_release "$dists/InRelease" \
    --rawfile release_signature "$dists/Release.gpg" \
    --rawfile repomd_signature "$repodata/repomd.xml.asc" \
    '{in_release: $in_release, release_signature: $release_signature, repomd_signature: $repomd_signature}')"
if [[ -n "$local_build" ]]; then
    cp -- "$dists/InRelease" "$dists/Release.gpg" "$local_build/deb/dists/stable/"
    cp -- "$repodata/repomd.xml.asc" "$local_build/rpm/repodata/"
fi

# --- Deploying ------------------------------------------------------------------------------

if [[ -n "$local_build" ]]; then
    echo "Signed $local_build; a local build is not deployed."
    exit 0
fi

# Run ids only grow: the deploy is the first run after the newest one so far.
newest="$(gh run list --repo "$repo" --workflow repo-deploy.yml --limit 1 --json databaseId \
    --jq '.[0].databaseId // 0')"
gh workflow run repo-deploy.yml --repo "$repo" --ref main -f run="$run" -f signatures="$signatures"
deploy=""
for _ in $(seq 30); do
    deploy="$(gh run list --repo "$repo" --workflow repo-deploy.yml --event workflow_dispatch \
        --limit 5 --json databaseId --jq "[.[] | select(.databaseId > $newest)] | last | .databaseId // empty")"
    [[ -n "$deploy" ]] && break
    sleep 2
done
if [[ -z "$deploy" ]]; then
    echo "Started the deploy; follow it with: gh run list --repo $repo --workflow repo-deploy.yml"
    exit 0
fi
echo "== waiting for the deploy, run $deploy"
gh run watch "$deploy" --repo "$repo" --exit-status >/dev/null || die "the deploy (run $deploy) failed"
echo "Deployed the repository to https://samuelba.github.io/cosmic-applets/ (served at https://samuelba.dev/cosmic-applets/deb and /rpm)."
