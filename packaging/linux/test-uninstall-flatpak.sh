#!/bin/sh
# Removes the installed Flatpak and checks that nothing of the application
# stays, except the person's data (OPS-01.2). Run as the user it is
# installed for; it does remove the installation, so not on a desktop where
# you use it, unless FLATPAK_USER_DIR and HOME name others.
set -eu
app_id=br.com.bebitterbebetter.browser.Bitter
root=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
# The headless session has an XDG_DATA_HOME of its own, where Flatpak would
# look for the user's installation and find none.
export FLATPAK_USER_DIR="${FLATPAK_USER_DIR:-$HOME/.local/share/flatpak}"
installation=$FLATPAK_USER_DIR
data=$HOME/.var/app/$app_id
fail() { echo "$*" >&2; exit 1; }

flatpak info --user "$app_id" >/dev/null || fail "the Flatpak is not installed"
[ -e "$installation/exports/share/applications/$app_id.desktop" ] || fail "no menu entry in $installation"
mkdir -p "$data/config/bitter-browser"
echo kept > "$data/config/bitter-browser/uninstall-check"

sh "$root/scripts/install.sh" --method flatpak --uninstall

! flatpak list --user --all --columns=ref | grep -F "$app_id" || fail "Flatpak still lists the application"
# The bundle made a remote of its own for its origin.
! flatpak remotes --user --show-disabled --columns=name | grep -i bitter || fail "a remote stays"
left=$(find "$installation/app" "$installation/runtime" "$installation/exports" "$installation/overrides" \
    -iname "*$app_id*" 2>/dev/null || true)
[ -z "$left" ] || fail "The installation still has: $left"
[ "$(cat "$data/config/bitter-browser/uninstall-check")" = kept ] || fail "the profile is gone"
rm "$data/config/bitter-browser/uninstall-check"
echo "Removed cleanly; $data stays"
