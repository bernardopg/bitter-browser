#!/bin/sh
# Builds the signed APT, RPM and Flatpak repositories of a published release and
# uploads them to https://browser.bebitterbebetter.com.br/packages/.
#
# Usage: packaging/linux/publish-repositories.sh VERSION [--assets DIR] [--output DIR] [--no-upload]
#
# --assets DIR  use release assets already downloaded to DIR (the .deb, .rpm
#               and .flatpak files and bitter-browser-VERSION-sha256.txt); without
#               it, the script downloads them with gh and checks their build
#               provenance attestations.
# --output DIR  keep the built tree in DIR (it must not exist yet).
# --no-upload   build and check the tree, but do not upload it.
#
# Reads from the environment or from .env:
#   REPOSITORY_GPG_PRIVATE_KEY, REPOSITORY_GPG_FINGERPRINT and, if the key
#   has one, REPOSITORY_GPG_PASSPHRASE;
#   for the upload, SITE_SSH_HOST, SITE_SSH_PORT, SITE_SSH_USER,
#   SITE_SSH_KEY_PATH, SITE_REMOTE_DIR and optionally SITE_SSH_KNOWN_HOSTS.
# Needs GnuPG, apt-ftparchive (apt-utils), dpkg-deb, createrepo_c, rpm,
# rpmsign, flatpak, ostree and rsync: run it on Debian or Ubuntu.
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
root=$(CDPATH='' cd -- "$here/../.." && pwd)
repo=bernardopg/bitter-browser
public_key=$here/bitter-browser-repositories.asc

version=${1:?usage: publish-repositories.sh VERSION [--assets DIR] [--output DIR] [--no-upload]}
shift
printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || { echo "Not a version: $version" >&2; exit 2; }
assets='' output='' upload=1
while [ $# -gt 0 ]; do
    case $1 in
        --assets) assets=${2:?}; shift 2 ;;
        --output) output=${2:?}; shift 2 ;;
        --no-upload) upload=0; shift ;;
        *) echo "Unknown option: $1" >&2; exit 2 ;;
    esac
done

if [ -f "$root/.env" ]; then
    set -a
    # shellcheck disable=SC1091
    . "$root/.env"
    set +a
fi
: "${REPOSITORY_GPG_PRIVATE_KEY:?}" "${REPOSITORY_GPG_FINGERPRINT:?}"
if [ "$upload" = 1 ]; then
    : "${SITE_SSH_HOST:?}" "${SITE_SSH_PORT:?}" "${SITE_SSH_USER:?}" "${SITE_SSH_KEY_PATH:?}" "${SITE_REMOTE_DIR:?}"
fi

umask 077
work=$(mktemp -d)
trap 'gpgconf --homedir "$work/gnupg" --kill gpg-agent 2>/dev/null || true; rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

# The key that signs must be the one the packages trust.
expected=$(gpg --batch --show-keys --with-colons "$public_key" | awk -F: '/^fpr/ {print $10; exit}')
[ "$REPOSITORY_GPG_FINGERPRINT" = "$expected" ] || {
    echo "REPOSITORY_GPG_FINGERPRINT is not the key in $public_key ($expected)" >&2
    exit 1
}
export GNUPGHOME="$work/gnupg"
mkdir -m700 "$GNUPGHOME"
if [ -n "${REPOSITORY_GPG_PASSPHRASE:-}" ]; then
    # Every gpg call, including the one rpmsign makes, reads gpg.conf.
    printf '%s' "$REPOSITORY_GPG_PASSPHRASE" > "$GNUPGHOME/passphrase"
    printf 'pinentry-mode loopback\npassphrase-file %s\n' "$GNUPGHOME/passphrase" > "$GNUPGHOME/gpg.conf"
fi
printf '%s\n' "$REPOSITORY_GPG_PRIVATE_KEY" | gpg --batch --quiet --import
gpg --batch --list-secret-keys "$REPOSITORY_GPG_FINGERPRINT" >/dev/null

if [ -z "$assets" ]; then
    assets=$work/assets
    mkdir "$assets"
    gh release download "v$version" --repo "$repo" --dir "$assets" \
        --pattern '*.deb' --pattern '*.x86_64.rpm' --pattern '*.aarch64.rpm' --pattern '*.flatpak' \
        --pattern "bitter-browser-$version-sha256.txt"
    for package in "$assets"/*.deb "$assets"/*.rpm "$assets"/*.flatpak; do
        gh attestation verify "$package" --repo "$repo" >/dev/null
    done
fi

tree=${output:-$work/packages}
sh "$here/build-update-repositories.sh" "$version" "$assets" "$tree" "$REPOSITORY_GPG_FINGERPRINT"

# Check the tree the way the clients will.
gpg --batch --dearmor < "$public_key" > "$work/trusted.gpg"
for release in "$tree"/apt/*/InRelease; do
    gpgv --keyring "$work/trusted.gpg" "$release"
    gpgv --keyring "$work/trusted.gpg" "${release%/*}/Release.gpg" "${release%/*}/Release"
done
gpgv --keyring "$work/trusted.gpg" "$tree/rpm/repodata/repomd.xml.asc" "$tree/rpm/repodata/repomd.xml"
# OSTree's signatures are not files for gpgv: pull from the tree instead, with
# the summary and every commit checked against the key.
ostree init --repo="$work/client" --mode=archive-z2
ostree remote add --repo="$work/client" --gpg-import="$work/trusted.gpg" \
    --set=gpg-verify=true --set=gpg-verify-summary=true \
    check "file://$(realpath "$tree")/flatpak"
ostree refs --repo="$tree/flatpak" --list app | while read -r ref; do
    ostree pull --repo="$work/client" check "$ref"
done
cmp "$tree/bitter-browser-repositories.gpg" "$here/bitter-browser-repositories.gpg"
echo "Built and checked the repositories of $version"
[ "$upload" = 1 ] || exit 0

known=${SITE_SSH_KNOWN_HOSTS:-$HOME/.ssh/known_hosts}
ssh_cmd="ssh -p $SITE_SSH_PORT -i $SITE_SSH_KEY_PATH -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=$known"
remote=$SITE_SSH_USER@$SITE_SSH_HOST
packages=$SITE_REMOTE_DIR/packages
sync() {
    rsync -rlt --perms --chmod=D755,F644 --checksum --delete-after --delay-updates --itemize-changes \
        -e "$ssh_cmd" "$@"
}
# A copy of each release stays under snapshots/ to roll back to.
$ssh_cmd "$remote" "mkdir -p '$packages/snapshots'"
sync "$tree/" "$remote:$packages/snapshots/$version/"
# --delay-updates puts every new file in place at the end, so a client
# never sees an index that names a package not uploaded yet.
sync --exclude='/snapshots/' "$tree/" "$remote:$packages/"
# Keep the last three snapshots.
$ssh_cmd "$remote" "cd '$packages/snapshots' && ls -1 | grep -E '^[0-9]+\.[0-9]+\.[0-9]+\$' | sort -V | head -n -3 | while read -r old; do rm -rf -- \"\$old\"; done"

# What the clients download must be what was built.
base=https://browser.bebitterbebetter.com.br/packages
for release in "$tree"/apt/*/InRelease; do
    arch=${release%/InRelease}
    arch=${arch##*/}
    curl -fsSL "$base/apt/$arch/InRelease" | cmp - "$release"
done
curl -fsSL "$base/rpm/repodata/repomd.xml" | cmp - "$tree/rpm/repodata/repomd.xml"
curl -fsSL "$base/flatpak/summary" | cmp - "$tree/flatpak/summary"
curl -fsSL "$base/bitter-browser.flatpakref" | cmp - "$tree/bitter-browser.flatpakref"
echo "Published the repositories of $version at $base/"
