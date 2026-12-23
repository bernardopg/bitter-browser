#!/bin/sh
# Checks that a bundle installs on a system that never had the browser, that
# `flatpak update` takes an installed bundle to the next one from a signed
# repository (DIST-06.3), and that nothing unsigned gets in.
#
# Usage: packaging/linux/test-flatpak-update.sh OLD_BUNDLE NEW_BUNDLE
#
# A key made for this run signs a repository on a loopback port, built by
# the script that builds the published one. The installations are temporary
# directories and hold the application only, without its runtime, so
# nothing here starts the browser. Needs flatpak, ostree, GnuPG and Python.
set -eu

old=$(realpath "${1:?usage: test-flatpak-update.sh OLD_BUNDLE NEW_BUNDLE}")
new=$(realpath "${2:?usage: test-flatpak-update.sh OLD_BUNDLE NEW_BUNDLE}")
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
app_id=br.com.bebitterbebetter.browser.Bitter
export LC_ALL=C.UTF-8
work=$(mktemp -d)
server=
# shellcheck disable=SC2329  # called by the EXIT trap
cleanup() {
    [ -z "$server" ] || kill "$server" 2>/dev/null || true
    gpgconf --homedir "$work/gnupg" --kill gpg-agent 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
fail() { echo "$*" >&2; exit 1; }

# With a passphrase in gpg.conf, as publish-repositories.sh has it.
export GNUPGHOME="$work/gnupg"
mkdir -m 700 "$GNUPGHOME"
printf 'test' > "$GNUPGHOME/passphrase"
printf 'pinentry-mode loopback\npassphrase-file %s\n' "$GNUPGHOME/passphrase" > "$GNUPGHOME/gpg.conf"
new_key() {
    gpg --batch --quiet --quick-generate-key "$1 <$1@example.invalid>" ed25519 sign never
    gpg --batch --list-keys --with-colons "$1@example.invalid" | awk -F: '/^fpr/ {print $10; exit}'
}
key=$(new_key good)
other=$(new_key other)
gpg --batch --export "$key" > "$work/key.gpg"

mkdir "$work/www"
python3 -u -c '
import functools, http.server, sys
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=sys.argv[1])
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
print(server.server_port)
server.serve_forever()' "$work/www" > "$work/port" 2> "$work/http.log" &
server=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -s "$work/port" ] && break; sleep 0.5; done
url=http://127.0.0.1:$(cat "$work/port")/flatpak/

# publish BUNDLE KEY: puts a repository with BUNDLE on the server.
publish() {
    rm -rf "$work/next" "$work/www/flatpak"
    mkdir "$work/next"
    sh "$here/build-flatpak-repository.sh" "$work/next/flatpak" "$2" "$url" "$1" > "$work/build.log" 2>&1 ||
        fail "$(cat "$work/build.log")"
    mv "$work/next/flatpak" "$work/next/bitter-browser.flatpakref" "$work/www/"
}
use() { export FLATPAK_USER_DIR="$work/$1"; }
install_app() { flatpak install --user -y --noninteractive --no-deps "$@" >/dev/null; }
update() { flatpak update --user -y --noninteractive --no-deps 2>&1; }
installed() { flatpak info --user --show-commit "$app_id"; }
commit_of() { ostree rev-parse --repo="$work/www/flatpak" "app/$app_id/$(flatpak --default-arch)/master"; }
signed_only() {
    ! flatpak remotes --user --columns=options | grep -q no-gpg-verify || fail "$1: updates are not checked against the key"
}

# The new bundle as the release makes it, on a system without the browser.
# The release of 0.9.4 published one that only installed over an older one.
use unsigned-bundle
cp "$new" "$work/release.flatpak"
if install_app "$work/release.flatpak" 2> "$work/unsigned"; then
    fail "a bundle that names a key was installed without a signature"
fi
grep -q 'no signatures found' "$work/unsigned" || fail "$(cat "$work/unsigned")"
BITTER_TEST_BUNDLE_KEY="$key" BITTER_TEST_BUNDLE_URL="$url" \
    sh "$here/sign-flatpak-bundle.sh" "$work/release.flatpak" > "$work/sign.log" 2>&1 || fail "$(cat "$work/sign.log")"
use fresh
install_app "$work/release.flatpak"
signed_only "a new installation"
echo "The signed bundle installs on a system without the browser"
new=$work/release.flatpak

# The older bundle as one that names the repository, as the releases do.
publish "$old" "$key"
old_commit=$(commit_of)
flatpak build-bundle --repo-url="$url" --gpg-keys="$work/key.gpg" "$work/www/flatpak" "$work/old.flatpak" "$app_id"
flatpak build-bundle "$work/www/flatpak" "$work/plain.flatpak" "$app_id"

use bundle
install_app "$work/old.flatpak"
[ "$(installed)" = "$old_commit" ] || fail "the older bundle is not installed"
signed_only "an installed bundle"

# Someone else's signature changes nothing.
publish "$new" "$other"
new_commit=$(commit_of)
[ "$new_commit" != "$old_commit" ] || fail "both bundles hold the same commit"
update > "$work/refused" || true
[ "$(installed)" = "$old_commit" ] || fail "an update signed with another key was installed"

publish "$new" "$key"
flatpak build-bundle --repo-url="$url" --gpg-keys="$work/key.gpg" "$work/www/flatpak" "$work/new.flatpak" "$app_id"
update
[ "$(installed)" = "$new_commit" ] || fail "flatpak update did not install the new version"
echo "flatpak update took the installed bundle to the new version"

# From the .flatpakref.
use ref
install_app "${url%flatpak/}bitter-browser.flatpakref"
[ "$(installed)" = "$new_commit" ] || fail "the .flatpakref did not install the new version"
signed_only "an install from the .flatpakref"
flatpak uninstall --user -y --noninteractive "$app_id" >/dev/null
[ -z "$(flatpak remotes --user --columns=name)" ] || fail "the repository stays after the uninstall"
echo "The .flatpakref installs the new version"

# A bundle without a repository, as up to 0.9.3, replaced by one with it:
# Flatpak keeps the signature check off, and install.sh turns it on.
use replaced
install_app "$work/plain.flatpak"
install_app --or-update "$work/new.flatpak"
origin=$(flatpak info --user --show-origin "$app_id")
flatpak remote-modify --user --gpg-verify "$origin"
signed_only "a replaced bundle"
flatpak remote-ls --user "$origin" | grep -q "$app_id" || fail "the repository cannot be read with the check on"
echo "A replaced bundle updates from the signed repository"
