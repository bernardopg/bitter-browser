#!/bin/sh
# Makes a signed OSTree repository from Flatpak bundles (DIST-06.3), from
# which `flatpak update` takes installed copies to this version.
#
# Usage: packaging/linux/build-flatpak-repository.sh OUTPUT_DIR FINGERPRINT URL BUNDLE...
#
# OUTPUT_DIR (it must not exist yet) becomes the repository that URL serves,
# and OUTPUT_DIR/../bitter-browser.flatpakref the file that installs from
# it. The secret key is in GNUPGHOME. Needs flatpak, ostree and GnuPG.
set -eu

usage='usage: build-flatpak-repository.sh OUTPUT_DIR FINGERPRINT URL BUNDLE...'
output=${1:?$usage}
key=${2:?$usage}
url=${3:?$usage}
shift 3
[ $# -gt 0 ] || { echo "$usage" >&2; exit 2; }
app_id=br.com.bebitterbebetter.browser.Bitter
branch=master
gnupg=${GNUPGHOME:-$HOME/.gnupg}
test ! -e "$output" || { echo "Output already exists: $output" >&2; exit 1; }

# One commit for each architecture, the one of the bundle, signed here.
ostree init --repo="$output" --mode=archive-z2
for bundle in "$@"; do
    flatpak build-import-bundle --gpg-sign="$key" --gpg-homedir="$gnupg" "$output" "$bundle"
done
refs=$(ostree refs --repo="$output" --list "app/$app_id")
[ "$(printf '%s\n' "$refs" | grep -Ec "^app/$app_id/(x86_64|aarch64)/$branch\$")" -eq $# ] &&
    [ "$(ostree refs --repo="$output" | wc -l)" -eq $# ] || {
    echo "The bundles are not one $app_id for each architecture:" >&2
    ostree refs --repo="$output" >&2
    exit 1
}

# A delta makes the application one download instead of one for each file.
flatpak build-update-repo --generate-static-deltas --title="Bitter Browser" \
    --homepage=https://browser.bebitterbebetter.com.br/ --default-branch="$branch" \
    --gpg-sign="$key" --gpg-homedir="$gnupg" "$output"
# For writers only; nobody writes to the published copy.
rm -rf "$output/.lock" "$output/tmp"

cat > "$(dirname -- "$output")/bitter-browser.flatpakref" <<EOF
[Flatpak Ref]
Title=Bitter Browser
Name=$app_id
Branch=$branch
Url=$url
Homepage=https://browser.bebitterbebetter.com.br/
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
IsRuntime=false
GPGKey=$(gpg --batch --export "$key" | base64 -w0)
EOF
