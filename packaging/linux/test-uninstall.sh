#!/bin/sh
# Removes the installation from test-install.sh and checks that nothing of
# the package stays (OPS-01.2). Run as root in a normally confined container.
#
# Usage: packaging/linux/test-uninstall.sh deb|rpm|pacman|tarball VERSION
#
# `scripts/install.sh --uninstall` removes the package, after this script
# added what the installer adds beside it: the repository and its key. What
# may stay is in docs/distribution.md, under "Uninstall".
set -eu
format=${1:?}
version=${2:?}
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
root=$(CDPATH='' cd -- "$here/../.." && pwd)
machine=$(uname -m)
prefix=/usr
case $machine in
    aarch64) pacman_repo=bitter-browser-aarch64 ;;
    *) pacman_repo=bitter-browser ;;
esac
owned=$(mktemp)
found=$(mktemp)
fail() { echo "$*" >&2; exit 1; }

# A person's profile and downloads are not the package's.
profile=/home/bitter-kept/.config/bitter-browser
mkdir -p "$profile"
echo kept > "$profile/profiles.json"

case $format in
    deb) dpkg -L bitter-browser > "$owned" ;;
    rpm)
        rpm -ql bitter-browser > "$owned"
        rpm --import /etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser
        rpm -qa 'gpg-pubkey*' --qf '%{summary}\n' | grep -q 'Bitter Browser' || fail "the RPM key was not imported"
        ;;
    pacman)
        pacman -Qlq bitter-browser > "$owned"
        pacman-key --init
        pacman-key --add "$root/packaging/arch/bitter-browser-packages.asc"
        # A mirror instead of our address, and a repository of the person's
        # own after it, which has to stay.
        cp /etc/pacman.conf /tmp/pacman.conf.expected
        printf '\n[%s]\nSigLevel = PackageRequired\nServer = https://mirror.example/packages\n' "$pacman_repo" >> /etc/pacman.conf
        printf '\n[own]\nServer = https://own.example/packages\n' | tee -a /etc/pacman.conf >> /tmp/pacman.conf.expected
        touch "/var/lib/pacman/sync/$pacman_repo.db"
        ;;
    tarball)
        prefix=/usr/local
        sed "s|^|$prefix/|" "$prefix/share/bitter-browser/installed-files" > "$owned"
        # Where scripts/install.sh keeps it for this moment.
        install -Dm755 "/tmp/bitter-browser-$version-linux-$machine/install.sh" "$prefix/share/bitter-browser/install.sh"
        ;;
    *) echo "unknown format $format" >&2; exit 2 ;;
esac
grep -Fxq "$prefix/bin/bitter-ui" "$owned" || fail "the list of installed files has no bitter-ui"

sh "$root/scripts/install.sh" --method "$format" --uninstall

# Every file of the package is gone. Directories can belong to others.
while IFS= read -r file; do
    if [ -e "$file" ] && [ ! -d "$file" ]; then echo "$file"; fi
done < "$owned" > "$found"
[ ! -s "$found" ] || fail "Files of the package stay: $(cat "$found")"

# Nothing else carries its name: directories, repository, lists, links.
# Left out: the people's directories, what this check brought, and the
# package manager's own cache.
find / \( -path /proc -o -path /sys -o -path /dev -o -path /home -o -path /root -o -path /tmp \
    -o -path /src -o -path /pkgs -o -path /var/cache -o -path /var/log \) -prune \
    -o \( -iname '*bitter-*' -o -iname '*bitterbebetter*' \) -print > "$found"
[ ! -s "$found" ] || fail "The system still has: $(cat "$found")"

case $format in
    deb)
        ! dpkg -s bitter-browser >/dev/null 2>&1 || fail "dpkg still lists the package"
        for name in x-www-browser gnome-www-browser; do
            ! update-alternatives --query "$name" 2>/dev/null | grep -q bitter-ui || fail "$name still offers bitter-ui"
        done
        ;;
    rpm)
        ! rpm -qa 'gpg-pubkey*' --qf '%{summary}\n' | grep 'Bitter Browser' || fail "RPM still trusts the key"
        rpm -qa 'gpg-pubkey*' | grep -q . || fail "the distribution's own key is gone"
        ;;
    pacman)
        [ "$(grep -v '^$' /etc/pacman.conf)" = "$(grep -v '^$' /tmp/pacman.conf.expected)" ] ||
            fail "pacman.conf is not what it was: $(cat /etc/pacman.conf)"
        ! pacman-key --list-keys A22AFBDCDAA14B6958228038CAEA87029C2D9818 >/dev/null 2>&1 || fail "pacman still has the key"
        ;;
esac
[ "$(cat "$profile/profiles.json")" = kept ] || fail "the profile is gone"
echo "Removed cleanly; the profile stays"
