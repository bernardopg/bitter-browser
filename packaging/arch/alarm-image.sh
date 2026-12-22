#!/bin/sh
# Makes a container image of Arch Linux ARM, for the jobs that build and
# check the aarch64 package (DIST-07.1). Run on an aarch64 Debian or Ubuntu
# with Docker and sudo, as a CI runner is.
#
# Usage: packaging/arch/alarm-image.sh TAG
#
# Arch Linux ARM publishes no container image, and packages for people are
# not built in someone else's. The image is made here from the
# distribution's own packages: pacman checks each one against the key of
# the Arch Linux ARM build system, archlinuxarm-builder.asc, whose
# fingerprint is the one on https://archlinuxarm.org/about/package-signing.
set -eu

tag=${1:?usage: alarm-image.sh TAG}
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=packaging/linux/retry.sh
. "$here/../linux/retry.sh"
key=68B3537F39A313B3E574D06777193F152BDBE6A6

[ "$(uname -m)" = aarch64 ] || { echo "Arch Linux ARM's packages need an aarch64 machine" >&2; exit 1; }
if ! command -v pacstrap >/dev/null; then
    retry sudo apt-get update
    retry sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        arch-install-scripts pacman-package-manager gnupg
fi

work=$(mktemp -d)
# shellcheck disable=SC2329  # called by the EXIT trap
cleanup() {
    docker rm -f "bitter-alarm-$$" >/dev/null 2>&1 || true
    docker rmi "bitter-alarm-$$" >/dev/null 2>&1 || true
    sudo rm -rf --one-file-system "$work"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

mkdir -m 700 "$work/gnupg"
mkdir "$work/cache"
# systemd-tmpfiles refuses to work below a root that a person owns.
sudo install -d -m 755 -o root -g root "$work/root"
gpg --homedir "$work/gnupg" --batch --import "$here/archlinuxarm-builder.asc"
echo "$key:6:" | gpg --homedir "$work/gnupg" --batch --import-ownertrust
sudo chown -R root: "$work/gnupg"

# The first server picks a mirror nearby; the others are for when it fails.
cat > "$work/pacman.conf" <<EOF
[options]
Architecture = aarch64
CacheDir = $work/cache
GPGDir = $work/gnupg
SigLevel = Required DatabaseOptional TrustedOnly
ParallelDownloads = 5
$(for name in core extra alarm; do
    echo "[$name]"
    for host in mirror de3.mirror fl.us.mirror; do
        echo "Server = http://$host.archlinuxarm.org/aarch64/\$repo"
    done
done)
EOF

retry sudo pacstrap -C "$work/pacman.conf" -G -M "$work/root" base archlinuxarm-keyring

# Docker forbids the Landlock rules of pacman's downloads. Arch's own image
# has the same setting; the signature checks are not affected.
sudo sed -i 's/^#\{0,1\}DisableSandboxFilesystem$/DisableSandboxFilesystem/' "$work/root/etc/pacman.conf"
sudo grep -qx DisableSandboxFilesystem "$work/root/etc/pacman.conf"

sudo tar -C "$work/root" --numeric-owner --xattrs -c . | docker import - "bitter-alarm-$$" >/dev/null
# pacman in the image trusts the distribution's key, as an installed system.
docker run --name "bitter-alarm-$$" "bitter-alarm-$$" \
    sh -c 'pacman-key --init && pacman-key --populate archlinuxarm'
docker commit --change 'CMD ["/usr/bin/bash"]' --change 'ENV LANG=C.UTF-8' "bitter-alarm-$$" "$tag" >/dev/null
docker run --rm "$tag" sh -c '. /etc/os-release && echo "$PRETTY_NAME, $(uname -m), $(pacman -Q | wc -l) packages"'
