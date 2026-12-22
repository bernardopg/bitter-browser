#!/bin/sh
# Builds and checks the Arch Linux packages and prepares the AUR recipes.
# Run as root in an archlinux:base-devel container, or on aarch64 in the
# Arch Linux ARM image of alarm-image.sh.
#
# Usage: packaging/arch/build-arch.sh VERSION SOURCE_ARCHIVE BINARY_DIR OUT_DIR
#
# OUT_DIR receives:
#   aur/<pkgname>/{PKGBUILD,.SRCINFO}  recipes with the real checksums, for the AUR
#   pkg/*.pkg.tar.zst                  the packages built from those recipes,
#                                      for the machine this runs on
# BINARY_DIR holds the portable archives of both architectures: the -bin
# recipe names the checksum of each.
# The archives are the release assets; makepkg uses the local copies, so the
# recipes are built and checked before anything is published.
set -eu

version=${1:?usage: build-arch.sh VERSION SOURCE_ARCHIVE BINARY_DIR OUT_DIR}
source_archive=$(realpath "${2:?}")
binaries=$(realpath "${3:?}")
out=$(realpath -m "${4:?}")
root=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
machine=$(uname -m)
# Arch Linux ARM still makes .pkg.tar.xz by default; the releases have one format.
export PKGEXT=.pkg.tar.zst

pacman -Syu --noconfirm --needed base-devel git namcap sudo
id builder >/dev/null 2>&1 || useradd --create-home builder
printf 'builder ALL=(root) NOPASSWD: /usr/bin/pacman\n' > /etc/sudoers.d/builder
chmod 0440 /etc/sudoers.d/builder
mkdir -p "$out/aur" "$out/pkg"

# prepare NAME RECIPE [ARCHIVE CHECKSUM_FIELD]...: copies a recipe, pins the
# version and each archive's checksum, and puts the archives where makepkg
# finds them.
prepare() {
    name=$1 recipe=$2
    shift 2
    dir=/home/builder/$name
    rm -rf "$dir"
    mkdir -p "$dir"
    cp "$recipe" "$dir/PKGBUILD"
    sed -i "s/^pkgver=.*/pkgver=$version/; s/^pkgrel=.*/pkgrel=1/" "$dir/PKGBUILD"
    while [ $# -gt 0 ]; do
        archive=$1 field=$2
        shift 2
        sum=$(sha256sum "$archive" | cut -d' ' -f1)
        sed -i "s/^$field=('SKIP')\$/$field=('$sum')/" "$dir/PKGBUILD"
        grep -q "^$field=('$sum')\$" "$dir/PKGBUILD"
        cp "$archive" "$dir/"
    done
    chown -R builder: "$dir"
}

build() {
    dir=/home/builder/$1
    shift
    (cd "$dir" && runuser -u builder -- makepkg --syncdeps --noconfirm --cleanbuild "$@")
    namcap "$dir/PKGBUILD"
    for package in "$dir"/*.pkg.tar.zst; do
        # makepkg's separate debug package is not published.
        case $package in *-debug-*) continue ;; esac
        namcap "$package"
        cp "$package" "$out/pkg/"
    done
}

publish_recipe() {
    dir=/home/builder/$1
    mkdir -p "$out/aur/$1"
    cp "$dir/PKGBUILD" "$out/aur/$1/"
    (cd "$dir" && runuser -u builder -- makepkg --printsrcinfo) > "$out/aur/$1/.SRCINFO"
}

prepare bitter-browser "$root/packaging/arch/PKGBUILD" "$source_archive" sha256sums
build bitter-browser
publish_recipe bitter-browser

prepare bitter-browser-bin "$root/packaging/arch-bin/PKGBUILD" \
    "$binaries/bitter-browser-$version-linux-x86_64.tar.xz" sha256sums_x86_64 \
    "$binaries/bitter-browser-$version-linux-aarch64.tar.xz" sha256sums_aarch64
build bitter-browser-bin
publish_recipe bitter-browser-bin

# The -git recipe builds whatever main holds when a user installs it; only
# its metadata is checked here.
prepare bitter-browser-git "$root/PKGBUILD"
sed -i "s/^pkgver=.*/pkgver=$version.r0.g${GIT_COMMIT:-0000000}/" /home/builder/bitter-browser-git/PKGBUILD
namcap /home/builder/bitter-browser-git/PKGBUILD
publish_recipe bitter-browser-git

# Smoke test: the native package installs and starts on Arch Linux.
pacman -U --noconfirm "$out/pkg/bitter-browser-$version-1-$machine.pkg.tar.zst"
bitter-ui --version
bitter-cli --version
pacman -R --noconfirm bitter-browser
pacman -U --noconfirm "$out/pkg/bitter-browser-bin-$version-1-$machine.pkg.tar.zst"
bitter-ui --version
pacman -R --noconfirm bitter-browser-bin
ls -la "$out/pkg" "$out/aur"/*
