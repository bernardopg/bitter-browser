#!/bin/sh
# Run in a normally confined container, on the installation from test-install.sh.
set -eu
format=${1:?}
version=${2:?}
machine=$(uname -m)
prefix=/usr
case $format in
    deb) apt-get remove -y bitter-browser ;;
    rpm) dnf remove -y bitter-browser ;;
    pacman) pacman -R --noconfirm bitter-browser ;;
    tarball) prefix=/usr/local; "/tmp/bitter-browser-$version-linux-$machine/install.sh" --uninstall ;;
    *) echo "unknown format $format" >&2; exit 2 ;;
esac
if test -e "$prefix/bin/bitter-ui"; then echo "bitter-ui is still installed" >&2; exit 1; fi
for file in /etc/apt/sources.list.d/bitter-browser.sources /etc/yum.repos.d/bitter-browser.repo; do
    if test -e "$file"; then echo "$file is still there" >&2; exit 1; fi
done
echo "Removed cleanly"
