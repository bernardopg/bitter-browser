#!/bin/sh
# Signs Flatpak bundles in place and installs each one from nothing.
#
# Usage: packaging/linux/sign-flatpak-bundle.sh BUNDLE...
#
# A bundle that names a repository and its key is refused by a new
# installation unless its own commit has a signature of that key: "GPG
# verification enabled, but no signatures found". The bundles of 0.9.4 had
# none. Run this before the checksums of a release are written. It also
# corrects the checksum in the .flatpak-build.txt beside each bundle.
#
# Reads REPOSITORY_GPG_PRIVATE_KEY, REPOSITORY_GPG_FINGERPRINT and
# REPOSITORY_GPG_PASSPHRASE from the environment. test-flatpak-update.sh
# gives its own key and address in BITTER_TEST_BUNDLE_KEY (a fingerprint in
# GNUPGHOME) and BITTER_TEST_BUNDLE_URL. Needs flatpak, ostree and GnuPG.
set -eu

[ $# -gt 0 ] || { echo "usage: sign-flatpak-bundle.sh BUNDLE..." >&2; exit 2; }
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
app_id=br.com.bebitterbebetter.browser.Bitter
umask 077
work=$(mktemp -d)
key=${BITTER_TEST_BUNDLE_KEY:-}
url=${BITTER_TEST_BUNDLE_URL:-https://browser.bebitterbebetter.com.br/packages/flatpak/}
# shellcheck disable=SC2329  # called by the EXIT trap
cleanup() {
    [ -n "${BITTER_TEST_BUNDLE_KEY:-}" ] || gpgconf --homedir "$work/gnupg" --kill gpg-agent 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
if [ -z "$key" ]; then
    # shellcheck source=packaging/linux/repository-key.sh
    . "$here/repository-key.sh"
    import_repository_key "$work/gnupg" "$here/bitter-browser-repositories.asc"
    key=$REPOSITORY_GPG_FINGERPRINT
fi
gpg --batch --export "$key" > "$work/key.gpg"

for bundle in "$@"; do
    repo=$work/repo
    rm -rf "$repo" "$work/installed"
    ostree init --repo="$repo" --mode=archive-z2
    flatpak build-import-bundle --gpg-sign="$key" --gpg-homedir="$GNUPGHOME" "$repo" "$bundle"
    ref=$(ostree refs --repo="$repo" --list app)
    arch=$(printf '%s\n' "$ref" | sed -n "s|^app/$app_id/\\([a-z0-9_]*\\)/master\$|\\1|p")
    [ -n "$arch" ] || { echo "$bundle does not hold one $app_id: $ref" >&2; exit 1; }
    flatpak build-bundle "$repo" "$work/signed.flatpak" "$app_id" --arch="$arch" \
        --repo-url="$url" --gpg-keys="$work/key.gpg" \
        --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo

    # The application alone, without its runtime: nothing is started.
    FLATPAK_USER_DIR="$work/installed" flatpak install --user -y --noninteractive --no-deps \
        --arch="$arch" "$work/signed.flatpak"
    commit=$(FLATPAK_USER_DIR="$work/installed" flatpak info --user --arch="$arch" --show-commit "$app_id")
    [ "$commit" = "$(ostree rev-parse --repo="$repo" "$ref")" ] || { echo "$bundle: another commit was installed" >&2; exit 1; }

    cat "$work/signed.flatpak" > "$bundle"
    record=${bundle%.flatpak}.flatpak-build.txt
    if [ -f "$record" ]; then
        sum=$(sha256sum < "$bundle")
        sed -i "s/^bundle sha256: .*/bundle sha256: ${sum%% *}/" "$record"
        grep -Fxq "bundle sha256: ${sum%% *}" "$record"
    fi
    echo "Signed $bundle ($arch); a new installation accepts it"
done
