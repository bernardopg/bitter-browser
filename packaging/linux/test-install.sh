#!/bin/sh
# Installs a built package on the running distribution, checks the installed
# files and the version, then removes it again. Run as root in a container.
#
# Usage: packaging/linux/test-install.sh deb|rpm|pacman|tarball VERSION PKG_DIR
#
# With BITTER_KEEP_FOR_PROBE=1 it stops after the checks, leaves the package
# installed and adds what the sandbox probe needs: a display without a
# screen, a session bus and a user that is not root, `probe`.
# packaging/linux/probe-in-container.sh uses this as its first step.
set -eu

format=${1:?usage: test-install.sh FORMAT VERSION PKG_DIR}
version=${2:?}
pkgs=$(realpath "${3:?}")
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=packaging/linux/retry.sh
. "$here/retry.sh"
# Minimal images (Fedora Rawhide) have no cmp; coreutils is always there.
same() { [ "$(sha256sum < "$1")" = "$(sha256sum < "$2")" ]; }
app_id=br.com.bebitterbebetter.browser.Bitter
prefix=/usr
machine=$(uname -m)

case $format in
    deb)
        export DEBIAN_FRONTEND=noninteractive
        # Development images (Linux Mint) can list a retired repository; the
        # distribution's own archives are enough for the dependencies.
        apt-get update || echo "Some repositories could not be updated; continuing"
        arch=$(dpkg --print-architecture)
        apt-get install -y --no-install-recommends "$pkgs/bitter-browser_${version}-1_${arch}.deb"
        test -s /etc/ssl/certs/ca-certificates.crt
        update-alternatives --query x-www-browser | grep -Fx 'Value: /usr/bin/bitter-ui'
        # The package adds its signed update repository for this architecture.
        grep -Fx "URIs: https://browser.bebitterbebetter.com.br/packages/apt/$arch/" \
            /etc/apt/sources.list.d/bitter-browser.sources
        same /usr/share/keyrings/bitter-browser.gpg "$here/bitter-browser-repositories.gpg"
        ;;
    rpm)
        # openSUSE's image has no find, which test-uninstall.sh needs too.
        command -v find >/dev/null || zypper_install findutils
        rpm=$(find "$pkgs" -name "bitter-browser-$version-1.*.$machine.rpm" | head -n 1)
        test -n "$rpm"
        if command -v dnf >/dev/null; then
            dnf install -y "$rpm"
        else
            zypper_install --allow-unsigned-rpm "$rpm"
            # The package gives zypper the repository and its key.
            grep -Fx 'baseurl=https://browser.bebitterbebetter.com.br/packages/rpm/' /etc/zypp/repos.d/bitter-browser.repo
            grep -Fx 'autorefresh=1' /etc/zypp/repos.d/bitter-browser.repo
            # As install.sh does: until then every refresh fails or asks.
            rpm --import /etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser
        fi
        grep -Fx 'baseurl=https://browser.bebitterbebetter.com.br/packages/rpm/' /etc/yum.repos.d/bitter-browser.repo
        same /etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser "$here/bitter-browser-repositories.asc"
        ;;
    pacman)
        pacman -Syu --noconfirm
        pacman -U --noconfirm "$pkgs/pkg/bitter-browser-$version-1-$machine.pkg.tar.zst"
        ;;
    tarball)
        zypper_install libwebkitgtk-6_0-4 libadwaita-1-0 tar xz findutils glib2-tools
        tar -xJf "$pkgs/bitter-browser-$version-linux-$machine.tar.xz" -C /tmp
        # This image has no font: the installer must say so and stop, and
        # install once there is one.
        if [ -z "$(fc-list : family 2>/dev/null)" ]; then
            if "/tmp/bitter-browser-$version-linux-$machine/install.sh" 2> /tmp/no-font; then
                echo "install.sh installed on a system without a font" >&2; exit 1
            fi
            grep -q '^No font is installed' /tmp/no-font
            zypper_install dejavu-fonts
        fi
        "/tmp/bitter-browser-$version-linux-$machine/install.sh"
        prefix=/usr/local
        ;;
    *) echo "unknown format $format" >&2; exit 2 ;;
esac

test "$("$prefix/bin/bitter-ui" --version)" = "Bitter Browser $version"
test "$("$prefix/bin/bitter-cli" --version)" = "Bitter Browser $version"
for file in \
    "share/applications/$app_id.desktop" \
    "share/metainfo/$app_id.metainfo.xml" \
    "share/icons/hicolor/scalable/apps/$app_id.svg" \
    "share/icons/hicolor/128x128/apps/$app_id.png" \
    "share/glib-2.0/schemas/$app_id.gschema.xml" \
    "share/xfce4/helpers/bitter-browser.desktop"
do
    test -f "$prefix/$file" || { echo "not installed: $prefix/$file" >&2; exit 1; }
done
grep -q '^MimeType=.*x-scheme-handler/https;' "$prefix/share/applications/$app_id.desktop"
echo "Bitter Browser $version installed correctly as $format"

if [ "${BITTER_KEEP_FOR_PROBE:-0}" = 1 ]; then
    # Each distribution names these packages its own way. `gapplication`
    # (GLib) ends the browser.
    case $format in
        deb) apt-get install -y --no-install-recommends python3 xvfb xauth dbus-daemon libglib2.0-bin ;;
        # zypper without the repository the package just added: this check
        # runs before a release is published and must not need the website,
        # which did not answer a runner during the release of 0.9.4. dnf
        # skips a repository that does not answer.
        rpm) if command -v dnf >/dev/null; then
                dnf install -y python3 xorg-x11-server-Xvfb xorg-x11-xauth dbus-daemon glib2 shadow-utils
            else
                mv /etc/zypp/repos.d/bitter-browser.repo /tmp/bitter-browser.repo
                zypper_install python3 xvfb-run xauth dbus-1-daemon glib2-tools shadow
                mv /tmp/bitter-browser.repo /etc/zypp/repos.d/bitter-browser.repo
            fi ;;
        pacman) pacman -S --noconfirm --needed python xorg-server-xvfb xorg-xauth dbus glib2 ;;
        tarball) zypper_install python3 xvfb-run xauth dbus-1-daemon glib2-tools shadow ;;
    esac
    id probe >/dev/null 2>&1 || useradd --create-home probe
    echo "Left installed for the sandbox probe, with the user probe"
    exit 0
fi

exec sh "$here/test-uninstall.sh" "$format" "$version"
