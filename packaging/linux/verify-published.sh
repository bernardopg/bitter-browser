#!/bin/sh
# Installs a published release the way users do and checks the result.
# Run as root in a container of the target distribution.
#
# Usage: packaging/linux/verify-published.sh METHOD VERSION [PREVIOUS]
#
# apt-update, dnf-update, zypper-update: install the package of release PREVIOUS, which
#   adds the repository, then update the system and check that the
#   repository took it to VERSION, as a person's machine does (DIST-06.1).
# deb, rpm, pacman, tarball: the one-line installer, then (for the native
#   packages) an update check through the repository the package set up.
# apt-repo, dnf-repo, zypper-repo, pacman-repo: the repository alone, set up by hand as
#   docs/distribution.md describes.
set -eu

method=${1:?usage: verify-published.sh METHOD VERSION}
version=${2:?}
repo=bernardopg/bitter-browser
base=https://github.com/$repo/releases/download/v$version
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=packaging/linux/retry.sh
. "$here/retry.sh"
case $(uname -m) in
    aarch64) pacman_repo=bitter-browser-aarch64 ;;
    *) pacman_repo=bitter-browser ;;
esac

# The documented setup for openSUSE.
add_zypper_repository() {
    rpm --import "$here/bitter-browser-repositories.asc"
    install -Dm644 "$here/bitter-browser-repositories.asc" /etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser
    { cat "$here/bitter-browser.repo"; echo autorefresh=1; } > /etc/zypp/repos.d/bitter-browser.repo
}

case $method in
    apt-update|dnf-update|zypper-update)
        previous=${3:?usage: verify-published.sh $method VERSION PREVIOUS}
        old=https://github.com/$repo/releases/download/v$previous
        if [ "$method" = apt-update ]; then
            apt-get update
            DEBIAN_FRONTEND=noninteractive apt-get install -y curl ca-certificates
            curl -fL --proto =https --tlsv1.2 --retry 3 -o /tmp/previous.deb \
                "$old/bitter-browser_$previous-1_$(dpkg --print-architecture).deb"
            DEBIAN_FRONTEND=noninteractive apt-get install -y /tmp/previous.deb
            test "$(dpkg-query -W -f='${Version}' bitter-browser)" = "$previous-1"
            apt_refresh_site
            retry_site env DEBIAN_FRONTEND=noninteractive apt-get upgrade -y
            test "$(dpkg-query -W -f='${Version}' bitter-browser)" = "$version-1"
        elif [ "$method" = zypper-update ]; then
            # The one RPM of the release for this machine, built on Fedora.
            zypper_install curl
            sum=$(curl -fsSL "$old/bitter-browser-$previous-sha256.txt" |
                grep "  bitter-browser-$previous-1\.[a-z0-9]*\.$(uname -m)\.rpm\$")
            curl -fL --proto =https --tlsv1.2 --retry 3 -o "/tmp/${sum##* }" "$old/${sum##* }"
            (cd /tmp && echo "$sum" | sha256sum -c)
            zypper_install --allow-unsigned-rpm "/tmp/${sum##* }"
            test "$(rpm -q --qf '%{VERSION}' bitter-browser)" = "$previous"
            # Up to 0.9.3 the package did not give zypper the repository.
            if [ -e /etc/zypp/repos.d/bitter-browser.repo ]; then
                rpm --import /etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser
            else
                add_zypper_repository
            fi
            # `dup` is how Tumbleweed updates. Only the packages of this
            # repository: the image can be older than the distribution's.
            # Not `--repo`, which also hides the distribution's packages
            # that a new version can need, as 0.9.4 needs a font.
            retry_site zypper --non-interactive dup --from bitter-browser
            test "$(rpm -q --qf '%{VERSION}' bitter-browser)" = "$version"
        else
            dnf install -y "$old/bitter-browser-$previous-1.fc$(rpm -E %fedora).$(uname -m).rpm"
            test "$(rpm -q --qf '%{VERSION}' bitter-browser)" = "$previous"
            retry_site dnf upgrade -y --refresh bitter-browser < /dev/null
            test "$(rpm -q --qf '%{VERSION}' bitter-browser)" = "$version"
        fi
        test "$(bitter-cli --version)" = "Bitter Browser $version"
        echo "Release $previous updates to $version through $method"
        exit 0
        ;;
esac

case $method in
    deb|apt-repo) apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y curl ca-certificates ;;
    zypper-repo) zypper_install curl ;;
    rpm|dnf-repo) if command -v dnf >/dev/null; then dnf install -y curl; else zypper_install curl; fi ;;
    pacman|pacman-repo) pacman -Syu --noconfirm --needed curl ;;
    # The image has no font, and install.sh stops on a system without one
    # (test-install.sh checks that refusal); a person's system has a font.
    tarball) zypper_install curl tar xz findutils libwebkitgtk-6_0-4 libadwaita-1-0 glib2-tools dejavu-fonts ;;
esac

if [ "$method" = pacman-repo ]; then
    # The documented setup: trust the signing key, then add the repository.
    pacman-key --init
    curl -fsSL "$base/bitter-browser-packages.asc" -o /tmp/key.asc
    fingerprint=$(gpg --show-keys --with-colons /tmp/key.asc | awk -F: '/^fpr/ {print $10; exit}')
    test "$fingerprint" = "$(gpg --show-keys --with-colons "$here/../arch/bitter-browser-packages.asc" | awk -F: '/^fpr/ {print $10; exit}')"
    pacman-key --add /tmp/key.asc
    pacman-key --lsign-key "$fingerprint"
    printf '\n[%s]\nSigLevel = PackageRequired DatabaseRequired\nServer = https://github.com/%s/releases/latest/download\n' "$pacman_repo" "$repo" >> /etc/pacman.conf
    pacman -Syu --noconfirm bitter-browser
    bin=/usr/bin
elif [ "$method" = apt-repo ]; then
    install -Dm644 "$here/bitter-browser-repositories.gpg" /usr/share/keyrings/bitter-browser.gpg
    sed "s/@ARCH@/$(dpkg --print-architecture)/" "$here/bitter-browser.sources.in" \
        > /etc/apt/sources.list.d/bitter-browser.sources
    apt_refresh_site
    retry_site env DEBIAN_FRONTEND=noninteractive apt-get install -y "bitter-browser=$version-1"
    bin=/usr/bin
elif [ "$method" = dnf-repo ]; then
    install -Dm644 "$here/bitter-browser-repositories.asc" /etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser
    install -Dm644 "$here/bitter-browser.repo" /etc/yum.repos.d/bitter-browser.repo
    retry_site dnf install -y "bitter-browser-$version"
    bin=/usr/bin
elif [ "$method" = zypper-repo ]; then
    add_zypper_repository
    retry_site zypper --non-interactive refresh bitter-browser
    zypper_install "bitter-browser = $version"
    bin=/usr/bin
else
    curl -fsSL "$base/install.sh" -o /tmp/install.sh
    # The portable archive installs into /usr/local as root and ~/.local otherwise.
    case $method in
        tarball) if [ "$(id -u)" = 0 ]; then bin=/usr/local/bin; else bin=$HOME/.local/bin; fi ;;
        *) bin=/usr/bin ;;
    esac
    sh /tmp/install.sh --method "$method" --version "$version" --dry-run
    test ! -e "$bin/bitter-ui"
    sh /tmp/install.sh --method "$method" --version "$version"
fi

test "$("$bin/bitter-ui" --version)" = "Bitter Browser $version"
test "$("$bin/bitter-cli" --version)" = "Bitter Browser $version"
echo "Published release $version installs with $method"

# The native packages update through their signed repository.
case $method in
    deb)
        test -f /etc/apt/sources.list.d/bitter-browser.sources
        apt_refresh_site
        apt-cache policy bitter-browser | grep -F "https://browser.bebitterbebetter.com.br/packages/apt/"
        retry_site env DEBIAN_FRONTEND=noninteractive apt-get install -y --reinstall bitter-browser
        ;;
    rpm)
        test -f /etc/yum.repos.d/bitter-browser.repo
        # The installer trusted the key: nothing may ask for it.
        if command -v dnf >/dev/null; then
            retry_site dnf --refresh --repo=bitter-browser -y reinstall bitter-browser < /dev/null
        else
            retry_site zypper --non-interactive refresh --force bitter-browser
            retry_site zypper --non-interactive install --force --from bitter-browser bitter-browser
        fi
        ;;
    pacman)
        pacman -Sy
        pacman -Sl "$pacman_repo" | grep -F "bitter-browser $version-1"
        ;;
esac

case $method in
    deb|rpm|pacman|tarball|flatpak)
    sh /tmp/install.sh --method "$method" --uninstall
    test ! -e "$bin/bitter-ui"
    test ! -e /etc/apt/sources.list.d/bitter-browser.sources
    test ! -e /etc/zypp/repos.d/bitter-browser.repo
    ! grep -q '^\[bitter-browser' /etc/pacman.conf 2>/dev/null
    ;;
esac
